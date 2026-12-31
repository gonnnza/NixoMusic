//! Cliente nativo de búsqueda de YouTube Music (InnerTube / WEB_REMIX).
//!
//! Alcance de esta rama: **descubrimiento de metadatos** (búsqueda de pistas,
//! artistas y álbumes). No implementa PO tokens, BotGuard ni resolución de
//! streams; la reproducción/descarga de audio no forma parte de este módulo.

use std::time::Duration;

use nixomusic_core::{
    DomainError,
    online_metadata::{Candidate, RemoteMetadataProvider},
};
use reqwest::{
    blocking::Client,
    header::{ACCEPT_LANGUAGE, CONTENT_TYPE, ORIGIN, REFERER, USER_AGENT},
};
use serde::Serialize;
use serde_json::{Value, json};

const ENDPOINT: &str = "https://music.youtube.com/youtubei/v1/search?prettyPrint=false";
const DEFAULT_CLIENT_VERSION: &str = "1.20250310.01.00";
const BROWSER_UA: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0";

fn error(message: &'static str) -> DomainError {
    DomainError::ProviderError {
        provider: "innertube",
        message,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InnertubeTrack {
    pub video_id: String,
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub duration_secs: Option<u64>,
    pub thumbnail: Option<String>,
    pub url: String,
}

pub struct Innertube {
    http: Client,
    client_version: String,
    hl: String,
    gl: String,
}

impl Innertube {
    pub fn new() -> Result<Self, DomainError> {
        let http = Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|_| error("no se pudo iniciar el cliente HTTPS"))?;
        let client_version = std::env::var("NIXOMUSIC_INNERTUBE_VERSION")
            .unwrap_or_else(|_| DEFAULT_CLIENT_VERSION.into());
        let hl = std::env::var("NIXOMUSIC_INNERTUBE_HL").unwrap_or_else(|_| "es".into());
        let gl = std::env::var("NIXOMUSIC_INNERTUBE_GL").unwrap_or_else(|_| "US".into());
        Ok(Self {
            http,
            client_version,
            hl,
            gl,
        })
    }

    pub fn search_songs(&self, query: &str, limit: u8) -> Result<Vec<InnertubeTrack>, DomainError> {
        if query.trim().is_empty() || query.chars().count() > 240 {
            return Err(DomainError::ConfigError(
                "la consulta debe tener entre 1 y 240 caracteres".into(),
            ));
        }
        let body = json!({
            "context": {
                "client": {
                    "clientName": "WEB_REMIX",
                    "clientVersion": self.client_version,
                    "hl": self.hl,
                    "gl": self.gl,
                    "platform": "DESKTOP",
                    "userAgent": BROWSER_UA
                }
            },
            "query": query
        });
        let body_bytes = serde_json::to_vec(&body)
            .map_err(|_| error("no se pudo preparar la consulta InnerTube"))?;
        let response = self
            .http
            .post(ENDPOINT)
            .header(CONTENT_TYPE, "application/json")
            .header(USER_AGENT, BROWSER_UA)
            .header(ACCEPT_LANGUAGE, format!("{},en;q=0.8", self.hl))
            .header(ORIGIN, "https://music.youtube.com")
            .header(REFERER, "https://music.youtube.com/")
            .body(body_bytes)
            .send()
            .map_err(|_| error("no se pudo contactar YouTube Music"))?;

        let status = response.status().as_u16();
        if status == 401 || status == 403 {
            return Err(error("YouTube Music rechazó la consulta (sesión o cuota)"));
        }
        if status == 429 || status == 503 {
            return Err(error("YouTube Music está ocupado; intentá más tarde"));
        }
        if !(200..300).contains(&status) {
            return Err(error("respuesta inesperada de InnerTube"));
        }
        let bytes = response
            .bytes()
            .map_err(|_| error("no se pudo leer la respuesta InnerTube"))?;
        let payload: Value = serde_json::from_slice(&bytes)
            .map_err(|_| error("respuesta InnerTube con formato inesperado"))?;
        Ok(parse_search(&payload)
            .into_iter()
            .take(limit as usize)
            .collect())
    }
}

impl RemoteMetadataProvider for Innertube {
    fn search(&self, query: &str, limit: u8) -> Result<Vec<Candidate>, DomainError> {
        Ok(self
            .search_songs(query, limit)?
            .into_iter()
            .map(|track| Candidate {
                provider: "innertube",
                id: track.video_id,
                title: track.title,
                artists: track.artists,
                albums: track.album.into_iter().collect(),
                duration_secs: track
                    .duration_secs
                    .map(|value| value.min(u64::from(u32::MAX)) as u32),
                channel: None,
            })
            .collect())
    }
}

// ---------- parseo defensivo del JSON de InnerTube ----------

fn text(node: &Value) -> Option<String> {
    if let Some(s) = node.get("simpleText").and_then(Value::as_str) {
        let trimmed = s.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_owned());
        }
    }
    let runs = node.get("runs")?.as_array()?;
    let joined: String = runs
        .iter()
        .filter_map(|run| run.get("text").and_then(Value::as_str))
        .collect();
    let trimmed = joined.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn column_text(renderer: &Value, index: usize) -> Option<String> {
    let column = renderer
        .get("flexColumns")?
        .as_array()?
        .get(index)?
        .get("musicResponsiveListItemFlexColumnRenderer")?
        .get("text")?;
    text(column)
}

fn fixed_column_text(renderer: &Value) -> Option<String> {
    let column = renderer
        .get("fixedColumns")?
        .as_array()?
        .first()?
        .get("musicResponsiveListItemFixedColumnRenderer")?
        .get("text")?;
    text(column)
}

fn split_second_column(value: &str) -> (Vec<String>, Option<String>) {
    let parts: Vec<String> = value
        .split('•')
        .map(|part| part.trim().to_owned())
        .filter(|part| !part.is_empty())
        .collect();
    let artist = parts.first().cloned().unwrap_or_default();
    let album = parts.get(1).cloned();
    let artists = artist
        .split([',', '&'])
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .collect();
    (artists, album)
}

fn parse_duration(value: &str) -> Option<u64> {
    let mut total = 0u64;
    for segment in value.trim().split(':') {
        let number: u64 = segment.parse().ok()?;
        total = total.checked_mul(60)?.checked_add(number)?;
    }
    (total > 0).then_some(total)
}

fn parse_renderer(renderer: &Value) -> Option<InnertubeTrack> {
    let video_id = renderer
        .pointer("/playlistItemData/videoId")
        .or_else(|| renderer.pointer("/navigationEndpoint/watchEndpoint/videoId"))
        .and_then(Value::as_str)?
        .to_owned();
    let title = column_text(renderer, 0)?;
    let second = column_text(renderer, 1).unwrap_or_default();
    let (artists, album) = split_second_column(&second);
    let duration = fixed_column_text(renderer).and_then(|value| parse_duration(&value));
    let thumbnail = renderer
        .pointer("/thumbnail/thumbnails")
        .and_then(Value::as_array)
        .and_then(|thumbs| thumbs.last())
        .and_then(|thumb| thumb.get("url"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    Some(InnertubeTrack {
        url: format!("https://music.youtube.com/watch?v={video_id}"),
        video_id,
        title,
        artists,
        album,
        duration_secs: duration,
        thumbnail,
    })
}

pub(crate) fn parse_search(payload: &Value) -> Vec<InnertubeTrack> {
    let mut tracks = Vec::new();
    let Some(tabs) = payload
        .pointer("/contents/tabbedSearchResultsRenderer/tabs")
        .and_then(Value::as_array)
    else {
        return tracks;
    };
    for tab in tabs {
        let Some(sections) = tab
            .pointer("/tabRenderer/content/sectionListRenderer/contents")
            .and_then(Value::as_array)
        else {
            continue;
        };
        for section in sections {
            let Some(contents) = section
                .pointer("/musicShelfRenderer/contents")
                .and_then(Value::as_array)
            else {
                continue;
            };
            for item in contents {
                if let Some(renderer) = item.get("musicResponsiveListItemRenderer")
                    && let Some(track) = parse_renderer(renderer)
                {
                    tracks.push(track);
                }
            }
        }
    }
    tracks
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"{
      "contents": { "tabbedSearchResultsRenderer": { "tabs": [ {
        "tabRenderer": { "content": { "sectionListRenderer": { "contents": [
          { "musicShelfRenderer": { "contents": [
            { "musicResponsiveListItemRenderer": {
              "playlistItemData": { "videoId": "abc123" },
              "thumbnail": { "thumbnails": [ { "url": "https://img/1.jpg" }, { "url": "https://img/2.jpg" } ] },
              "flexColumns": [
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [ { "text": "Canción Demo" } ] } } },
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [ { "text": "Artista Uno • Álbum Demo" } ] } } }
              ],
              "fixedColumns": [
                { "musicResponsiveListItemFixedColumnRenderer": { "text": { "simpleText": "3:45" } } }
              ]
            }}
          ]}}
        ]}}
      }}]}}
    }"#;

    #[test]
    fn parses_song_shelf_like_archivetune() {
        let payload: Value = serde_json::from_str(FIXTURE).unwrap();
        let tracks = parse_search(&payload);
        assert_eq!(tracks.len(), 1);
        let track = &tracks[0];
        assert_eq!(track.video_id, "abc123");
        assert_eq!(track.title, "Canción Demo");
        assert_eq!(track.artists, ["Artista Uno"]);
        assert_eq!(track.album.as_deref(), Some("Álbum Demo"));
        assert_eq!(track.duration_secs, Some(225));
        assert_eq!(track.thumbnail.as_deref(), Some("https://img/2.jpg"));
        assert_eq!(track.url, "https://music.youtube.com/watch?v=abc123");
    }

    #[test]
    fn duration_and_second_column_are_defensive() {
        assert_eq!(parse_duration("1:02:03"), Some(3723));
        assert_eq!(parse_duration("bad"), None);
        let (artists, album) = split_second_column("A & B • Single • 2024");
        assert_eq!(artists, ["A", "B"]);
        assert_eq!(album.as_deref(), Some("Single"));
    }
}
