use std::{io::Read, time::Duration};

use nixomusic_core::{
    DomainError,
    online_metadata::{Candidate, RemoteMetadataProvider},
};
use reqwest::{
    blocking::{Client, RequestBuilder},
    header::HeaderValue,
    redirect::Policy,
};
use serde::Deserialize;

const MAX_RESPONSE_BYTES: u64 = 2 * 1024 * 1024;
const MB: &str = "musicbrainz";
const YT: &str = "youtube";

fn provider_error(provider: &'static str, message: &'static str) -> DomainError {
    DomainError::ProviderError { provider, message }
}

fn client(provider: &'static str) -> Result<Client, DomainError> {
    Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(12))
        .user_agent(concat!(
            "NixoMusic/",
            env!("CARGO_PKG_VERSION"),
            " (https://github.com/gonnnza/NixoMusic)"
        ))
        .build()
        .map_err(|_| provider_error(provider, "no se pudo iniciar el cliente HTTPS"))
}

fn get<T: serde::de::DeserializeOwned>(
    provider: &'static str,
    request: RequestBuilder,
) -> Result<T, DomainError> {
    let response = request.send().map_err(|error| {
        provider_error(
            provider,
            if error.is_timeout() {
                "tiempo de espera agotado"
            } else {
                "falló la conexión HTTPS"
            },
        )
    })?;
    match response.status().as_u16() {
        200 => {}
        401 | 403 => {
            return Err(provider_error(
                provider,
                "acceso rechazado; revisá credenciales, permisos y cuota",
            ));
        }
        429 | 503 => {
            return Err(provider_error(
                provider,
                "servicio ocupado o límite de consultas; intentá más tarde",
            ));
        }
        _ => return Err(provider_error(provider, "respuesta HTTP inesperada")),
    }
    let mut bytes = Vec::new();
    response
        .take(MAX_RESPONSE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| provider_error(provider, "no se pudo leer la respuesta"))?;
    if bytes.len() as u64 > MAX_RESPONSE_BYTES {
        return Err(provider_error(provider, "respuesta demasiado grande"));
    }
    serde_json::from_slice(&bytes)
        .map_err(|_| provider_error(provider, "respuesta con formato inesperado"))
}

pub struct MusicBrainz(Client);

impl MusicBrainz {
    pub fn new() -> Result<Self, DomainError> {
        client(MB).map(Self)
    }
}

#[derive(Deserialize)]
struct Recordings {
    recordings: Vec<Recording>,
}

#[derive(Deserialize)]
struct Recording {
    id: String,
    title: String,
    length: Option<u32>,
    #[serde(default, rename = "artist-credit")]
    artists: Vec<Credit>,
    #[serde(default)]
    releases: Vec<Release>,
}

#[derive(Deserialize)]
struct Credit {
    name: String,
}

#[derive(Deserialize)]
struct Release {
    title: String,
}

impl From<Recording> for Candidate {
    fn from(recording: Recording) -> Self {
        let mut albums: Vec<_> = recording
            .releases
            .into_iter()
            .map(|release| release.title)
            .collect();
        albums.sort();
        albums.dedup();
        Self {
            provider: MB,
            id: recording.id,
            title: recording.title,
            artists: recording
                .artists
                .into_iter()
                .map(|credit| credit.name)
                .collect(),
            albums,
            duration_secs: recording.length.map(|ms| ms / 1_000),
            channel: None,
        }
    }
}

impl RemoteMetadataProvider for MusicBrainz {
    fn search(&self, query: &str, limit: u8) -> Result<Vec<Candidate>, DomainError> {
        // Texto libre. Escapar sintaxis Lucene evita interpretar nombres como operadores.
        let phrase = format!("\"{}\"", query.replace('\\', "\\\\").replace('"', "\\\""));
        let limit = limit.to_string();
        let result: Recordings = get(
            MB,
            self.0
                .get("https://musicbrainz.org/ws/2/recording")
                .query(&[
                    ("query", phrase.as_str()),
                    ("fmt", "json"),
                    ("limit", limit.as_str()),
                ]),
        )?;
        Ok(result.recordings.into_iter().map(Into::into).collect())
    }
}

pub struct YouTube {
    client: Client,
    key: HeaderValue,
}

impl YouTube {
    pub fn from_env() -> Result<Self, DomainError> {
        let key = std::env::var("NIXOMUSIC_YOUTUBE_API_KEY")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| provider_error(YT, "configurá NIXOMUSIC_YOUTUBE_API_KEY"))?;
        let mut key = HeaderValue::from_str(key.trim())
            .map_err(|_| provider_error(YT, "la clave de API no es válida"))?;
        key.set_sensitive(true);
        Ok(Self {
            client: client(YT)?,
            key,
        })
    }

    fn request(&self, resource: &str) -> RequestBuilder {
        self.client
            .get(format!("https://www.googleapis.com/youtube/v3/{resource}"))
            .header("x-goog-api-key", self.key.clone())
    }
}

#[derive(Deserialize)]
struct Items<T> {
    items: Vec<T>,
}

#[derive(Deserialize)]
struct SearchItem {
    id: VideoId,
}

#[derive(Deserialize)]
struct VideoId {
    #[serde(rename = "videoId")]
    video: String,
}

#[derive(Deserialize)]
struct Video {
    id: String,
    snippet: Snippet,
    #[serde(rename = "contentDetails")]
    details: ContentDetails,
}

#[derive(Deserialize)]
struct Snippet {
    title: String,
    #[serde(rename = "channelTitle")]
    channel: String,
}

#[derive(Deserialize)]
struct ContentDetails {
    duration: String,
}

impl From<Video> for Candidate {
    fn from(video: Video) -> Self {
        Self {
            provider: YT,
            id: video.id,
            title: video.snippet.title,
            artists: Vec::new(),
            albums: Vec::new(),
            channel: Some(video.snippet.channel),
            duration_secs: parse_duration(&video.details.duration),
        }
    }
}

impl RemoteMetadataProvider for YouTube {
    fn search(&self, query: &str, limit: u8) -> Result<Vec<Candidate>, DomainError> {
        let limit = limit.to_string();
        let hits: Items<SearchItem> = get(
            YT,
            self.request("search").query(&[
                ("part", "id"),
                ("type", "video"),
                ("q", query),
                ("maxResults", limit.as_str()),
            ]),
        )?;
        let mut ids = Vec::new();
        ids.extend(hits.items.into_iter().map(|hit| hit.id.video));
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let joined = ids.join(",");
        let videos: Items<Video> = get(
            YT,
            self.request("videos")
                .query(&[("part", "snippet,contentDetails"), ("id", joined.as_str())]),
        )?;
        let mut by_id: std::collections::HashMap<_, _> = videos
            .items
            .into_iter()
            .map(|video| (video.id.clone(), video))
            .collect();
        Ok(ids
            .iter()
            .filter_map(|id| by_id.remove(id))
            .map(Into::into)
            .collect())
    }
}

fn parse_duration(raw: &str) -> Option<u32> {
    let mut total = 0u32;
    let mut number: Option<u32> = None;
    let mut is_time = false;
    let mut last = 5;
    let mut found = false;
    for ch in raw.strip_prefix('P')?.chars() {
        if let Some(digit) = ch.to_digit(10) {
            number = Some(number.unwrap_or(0).checked_mul(10)?.checked_add(digit)?);
            continue;
        }
        if ch == 'T' && !is_time && number.is_none() {
            is_time = true;
            continue;
        }
        let (rank, factor) = match (is_time, ch) {
            (false, 'D') => (4, 86_400),
            (true, 'H') => (3, 3_600),
            (true, 'M') => (2, 60),
            (true, 'S') => (1, 1),
            _ => return None,
        };
        if rank >= last {
            return None;
        }
        last = rank;
        total = total.checked_add(number.take()?.checked_mul(factor)?)?;
        found = true;
    }
    (found && number.is_none() && !raw.ends_with('T')).then_some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn musicbrainz_uses_actual_credits_and_release_titles() {
        let input = r#"{"id":"abc","title":"Pista","length":60234,"artist-credit":[{"name":"Banda"}],"releases":[{"title":"Álbum"},{"title":"Álbum"}]}"#;
        let candidate: Candidate = serde_json::from_str::<Recording>(input).unwrap().into();
        assert_eq!(candidate.artists, ["Banda"]);
        assert_eq!(candidate.albums, ["Álbum"]);
        assert_eq!(candidate.duration_secs, Some(60));
    }

    #[test]
    fn youtube_channel_is_not_an_artist() {
        let input = r#"{"id":"abc","snippet":{"title":"Pista","channelTitle":"Canal"},"contentDetails":{"duration":"PT1H3M9S"}}"#;
        let candidate: Candidate = serde_json::from_str::<Video>(input).unwrap().into();
        assert_eq!(candidate.channel.as_deref(), Some("Canal"));
        assert!(candidate.artists.is_empty());
        assert_eq!(candidate.duration_secs, Some(3_789));
        for (raw, expected) in [
            ("P1DT1S", Some(86_401)),
            ("PT0S", Some(0)),
            ("P", None),
            ("PT1S1H", None),
            ("PT9999999999H", None),
        ] {
            assert_eq!(parse_duration(raw), expected);
        }
    }
}
