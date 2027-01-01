//! Cliente nativo de búsqueda de YouTube Music (InnerTube / WEB_REMIX).
//!
//! Alcance de esta rama: **descubrimiento de metadatos** (búsqueda de pistas,
//! artistas y álbumes). No implementa PO tokens, BotGuard ni resolución de
//! streams; la reproducción/descarga de audio no forma parte de este módulo.

use std::{
    collections::HashSet,
    io::{Cursor, Read},
    sync::Arc,
    time::Duration,
};

use nixomusic_core::{
    DomainError,
    online_metadata::{Candidate, RemoteMetadataProvider},
};
use reqwest::{
    Url,
    blocking::Client,
    header::{ACCEPT_LANGUAGE, CONTENT_TYPE, ORIGIN, REFERER, USER_AGENT},
};
use serde::Serialize;
use serde_json::{Value, json};

mod library;
pub use library::{Album, ArtistProfile, ArtistRef};

const ENDPOINT: &str = "https://music.youtube.com/youtubei/v1/search?prettyPrint=false";
const DEFAULT_CLIENT_VERSION: &str = "1.20250310.01.00";
// Filtro «Canciones»; la búsqueda general también devuelve tarjetas y artistas.
const SONGS_FILTER: &str = "EgWKAQIIAWoKEAkQChAFEAMQBA%3D%3D";
const BROWSER_UA: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0";

pub const COVER_SIDE: usize = 192;
pub struct Cover {
    pub cells: Vec<[u8; 3]>,
    pub png: Option<Arc<[u8]>>,
}
const MAX_COVER_BYTES: u64 = 1024 * 1024;
const NATIVE_COVER_SIDE: u32 = 768;

/// Prioriza una imagen de mayor resolución y conserva la miniatura como respaldo.
pub fn load_cover(raw: &str, native: bool) -> Option<Cover> {
    let image = load_cover_image(raw, native)?;
    Some(Cover {
        cells: terminal_cover(&image),
        png: native.then(|| native_cover(&image)).flatten(),
    })
}

/// Portada para etiquetas de audio, sin la reducción a píxeles de la TUI.
pub fn load_cover_jpeg(raw: &str) -> Option<Vec<u8>> {
    let image = load_cover_image(raw, false)?;
    let image = if image.width().max(image.height()) > 512 {
        image.resize(512, 512, image::imageops::FilterType::Lanczos3)
    } else {
        image
    };
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 90)
        .encode_image(&image)
        .ok()?;
    Some(bytes)
}

fn load_cover_image(raw: &str, native: bool) -> Option<image::DynamicImage> {
    let url = cover_url(raw)?;
    let client = Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(4))
        .build()
        .ok()?;
    let preferred = native
        .then(|| larger_cover_url(&url, NATIVE_COVER_SIDE))
        .flatten();
    let standard = larger_cover_url(&url, 512);
    preferred
        .iter()
        .cloned()
        .chain(standard.filter(|standard| preferred.as_ref() != Some(standard)))
        .find_map(|larger| fetch_cover(&client, larger))
        .or_else(|| fetch_cover(&client, url))
}

fn fetch_cover(client: &Client, url: Url) -> Option<image::DynamicImage> {
    let response = client.get(url).send().ok()?;
    if !response.status().is_success()
        || response
            .content_length()
            .is_some_and(|len| len > MAX_COVER_BYTES)
    {
        return None;
    }
    let mut bytes = Vec::new();
    response
        .take(MAX_COVER_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_COVER_BYTES {
        return None;
    }
    decode_cover_image(&bytes)
}

fn larger_cover_url(url: &Url, target: u32) -> Option<Url> {
    let path = url.path();
    let mut larger = url.clone();
    match url.host_str()? {
        "yt3.googleusercontent.com" | "lh3.googleusercontent.com" | "yt3.ggpht.com" => {
            let (resource, options) = path.rsplit_once('=')?;
            let mut parts = options.split('-');
            let width = parts.next()?.strip_prefix('w')?.parse::<u32>().ok()?;
            let height = parts.next()?.strip_prefix('h')?.parse::<u32>().ok()?;
            if width.min(height) >= target {
                return None;
            }
            larger.set_path(&format!("{resource}=w{target}-h{target}-l90-rj"));
        }
        "i.ytimg.com" => {
            let (video, file) = path.strip_prefix("/vi/")?.split_once('/')?;
            if video.len() != 11
                || !video
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            {
                return None;
            }
            let thumbnail = match (target > 512, file) {
                (true, "default.jpg" | "mqdefault.jpg" | "hqdefault.jpg" | "sddefault.jpg") => {
                    "maxresdefault.jpg"
                }
                (false, "default.jpg" | "mqdefault.jpg") => "hqdefault.jpg",
                _ => return None,
            };
            larger.set_path(&format!("/vi/{video}/{thumbnail}"));
            larger.set_query(None);
        }
        _ => return None,
    }
    Some(larger)
}

fn cover_url(raw: &str) -> Option<Url> {
    let url = Url::parse(raw).ok()?;
    (url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && matches!(
            url.host_str(),
            Some(
                "i.ytimg.com"
                    | "yt3.googleusercontent.com"
                    | "lh3.googleusercontent.com"
                    | "yt3.ggpht.com"
            )
        ))
    .then_some(url)
}

fn decode_cover_image(bytes: &[u8]) -> Option<image::DynamicImage> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(16 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().ok()
}

fn terminal_cover(image: &image::DynamicImage) -> Vec<[u8; 3]> {
    let scaled = image.resize_to_fill(
        COVER_SIDE as u32,
        COVER_SIDE as u32,
        image::imageops::FilterType::Lanczos3,
    );
    scaled.into_rgb8().pixels().map(|pixel| pixel.0).collect()
}

fn native_cover(image: &image::DynamicImage) -> Option<Arc<[u8]>> {
    use image::ImageEncoder;

    // Recorte centrado sin escalar por encima de la resolución de origen.
    let side = image.width().min(image.height()).min(NATIVE_COVER_SIDE);
    let square = image
        .resize_to_fill(side, side, image::imageops::FilterType::Lanczos3)
        .into_rgb8();
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(square.as_raw(), side, side, image::ExtendedColorType::Rgb8)
        .ok()?;
    Some(Arc::from(png))
}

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
    pub artist_refs: Vec<ArtistRef>,
    pub album: Option<String>,
    pub album_id: Option<String>,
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
        let mut tracks = Vec::new();
        let result = self.search_song_pages(query, limit, |page| {
            tracks.extend(page);
            true
        });
        if tracks.is_empty() {
            result?;
        }
        Ok(tracks)
    }

    /// Publica los resultados por página. `false` cancela la consulta.
    pub fn search_song_pages(
        &self,
        query: &str,
        limit: u8,
        mut on_page: impl FnMut(Vec<InnertubeTrack>) -> bool,
    ) -> Result<(), DomainError> {
        if query.trim().is_empty() || query.chars().count() > 240 {
            return Err(DomainError::ConfigError(
                "la consulta debe tener entre 1 y 240 caracteres".into(),
            ));
        }
        if limit == 0 {
            return Ok(());
        }
        let context = self.context();
        let first = self.request(
            ENDPOINT,
            &json!({
                "context": &context,
                "query": query,
                "params": SONGS_FILTER
            }),
        )?;
        collect_pages(first, usize::from(limit), &mut on_page, |token| {
            self.request(
                ENDPOINT,
                &json!({ "context": &context, "continuation": opaque_param(token) }),
            )
        })
    }

    fn context(&self) -> Value {
        json!({
                "client": {
                    "clientName": "WEB_REMIX",
                    "clientVersion": self.client_version,
                    "hl": self.hl,
                    "gl": self.gl,
                    "platform": "DESKTOP",
                    "userAgent": BROWSER_UA
                }
        })
    }

    fn request(&self, endpoint: &'static str, body: &Value) -> Result<Value, DomainError> {
        let body_bytes = serde_json::to_vec(body)
            .map_err(|_| error("no se pudo preparar la consulta InnerTube"))?;
        let response = self
            .http
            .post(endpoint)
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
        const MAX_RESPONSE: u64 = 8 * 1024 * 1024;
        let mut bytes = Vec::new();
        response
            .take(MAX_RESPONSE + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| error("no se pudo leer la respuesta InnerTube"))?;
        if bytes.len() as u64 > MAX_RESPONSE {
            return Err(error(
                "la respuesta de InnerTube supera el límite permitido",
            ));
        }
        serde_json::from_slice(&bytes)
            .map_err(|_| error("respuesta InnerTube con formato inesperado"))
    }
}

fn opaque_param(value: &str) -> String {
    value
        .replace("%3D", "=")
        .replace("%2B", "+")
        .replace("%2F", "/")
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
    text(column_node(renderer, index)?)
}

fn column_node(renderer: &Value, index: usize) -> Option<&Value> {
    renderer
        .get("flexColumns")?
        .as_array()?
        .get(index)?
        .get("musicResponsiveListItemFlexColumnRenderer")?
        .get("text")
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
    let (metadata, inline_duration) = second
        .rsplit_once('•')
        .filter(|(_, last)| last.contains(':'))
        .and_then(|(metadata, last)| Some((metadata, Some(parse_duration(last)?))))
        .unwrap_or((&second, None));
    let (mut artists, mut album) = split_second_column(metadata);
    let artist_refs = column_node(renderer, 1).map_or_else(Vec::new, library::artist_links);
    if !artist_refs.is_empty() {
        artists = artist_refs
            .iter()
            .map(|artist| artist.name.clone())
            .collect();
    }
    let album_link = column_node(renderer, 1).and_then(library::album_link);
    if let Some((_, name)) = &album_link {
        album = Some(name.clone());
    }
    let duration = fixed_column_text(renderer)
        .and_then(|value| parse_duration(&value))
        .or(inline_duration);
    let thumbnail = renderer
        .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
        .or_else(|| renderer.pointer("/thumbnail/thumbnails"))
        .and_then(Value::as_array)
        .and_then(|thumbs| {
            thumbs.iter().max_by_key(|thumb| {
                let width = thumb.get("width").and_then(Value::as_u64).unwrap_or(0);
                let height = thumb.get("height").and_then(Value::as_u64).unwrap_or(0);
                width.saturating_mul(height)
            })
        })
        .and_then(|thumb| thumb.get("url"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    Some(InnertubeTrack {
        url: format!("https://music.youtube.com/watch?v={video_id}"),
        video_id,
        title,
        artists,
        artist_refs,
        album,
        album_id: album_link.map(|(id, _)| id),
        duration_secs: duration,
        thumbnail,
    })
}

fn parse_search(payload: &Value) -> (Vec<InnertubeTrack>, Option<&str>) {
    let mut shelves = Vec::new();
    if let Some(shelf) = payload.pointer("/continuationContents/musicShelfContinuation") {
        shelves.push(shelf);
    }
    let tabs = payload
        .pointer("/contents/tabbedSearchResultsRenderer/tabs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    for tab in tabs {
        let Some(sections) = tab
            .pointer("/tabRenderer/content/sectionListRenderer/contents")
            .and_then(Value::as_array)
        else {
            continue;
        };
        shelves.extend(
            sections
                .iter()
                .filter_map(|section| section.get("musicShelfRenderer")),
        );
    }
    let tracks = shelves
        .iter()
        .filter_map(|shelf| shelf.get("contents")?.as_array())
        .flatten()
        .filter_map(|item| parse_renderer(item.get("musicResponsiveListItemRenderer")?))
        .collect();
    let next = shelves
        .iter()
        .find_map(|shelf| {
            shelf
                .get("continuations")?
                .as_array()?
                .iter()
                .find_map(|entry| {
                    entry
                        .pointer("/nextContinuationData/continuation")?
                        .as_str()
                })
        })
        .filter(|token| !token.is_empty() && token.len() <= 4096);
    (tracks, next)
}

fn collect_pages(
    mut payload: Value,
    limit: usize,
    on_page: &mut impl FnMut(Vec<InnertubeTrack>) -> bool,
    mut fetch: impl FnMut(&str) -> Result<Value, DomainError>,
) -> Result<(), DomainError> {
    let mut ids = HashSet::new();
    let mut tokens = HashSet::new();
    let mut remaining = limit;
    const MAX_PAGES: usize = 15;
    for page_number in 1..=MAX_PAGES {
        let (page, next) = parse_search(&payload);
        let tracks: Vec<_> = page
            .into_iter()
            .filter(|track| ids.insert(track.video_id.clone()))
            .take(remaining)
            .collect();
        remaining -= tracks.len();
        if !tracks.is_empty() && !on_page(tracks) {
            break;
        }
        let Some(token) = next.filter(|_| remaining > 0 && page_number < MAX_PAGES) else {
            break;
        };
        if !tokens.insert(token.to_owned()) {
            break;
        }
        payload = fetch(token)?;
    }
    Ok(())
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
        let (tracks, _) = parse_search(&payload);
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

    #[test]
    fn parses_duration_in_song_search_subtitle() {
        let mut payload: Value = serde_json::from_str(FIXTURE).unwrap();
        let renderer = payload.pointer_mut(
            "/contents/tabbedSearchResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents/0/musicShelfRenderer/contents/0/musicResponsiveListItemRenderer",
        ).unwrap();
        renderer.as_object_mut().unwrap().remove("fixedColumns");
        renderer["flexColumns"][1]["musicResponsiveListItemFlexColumnRenderer"]["text"]["runs"]
            [0]["text"] = json!("Artista Uno • Álbum Demo • 5:21");
        let (tracks, _) = parse_search(&payload);
        assert_eq!(tracks[0].duration_secs, Some(321));
        assert_eq!(tracks[0].album.as_deref(), Some("Álbum Demo"));
    }

    #[test]
    fn covers_are_restricted_to_known_https_hosts() {
        assert!(cover_url("https://yt3.googleusercontent.com/album=w120-h120").is_some());
        assert!(cover_url("https://yt3.googleusercontent.com.example.org/album").is_none());
        assert!(cover_url("http://i.ytimg.com/album").is_none());
        assert!(cover_url("https://user@i.ytimg.com/album").is_none());
    }

    #[test]
    fn prefers_larger_cover_variants_on_the_known_cdns() {
        let album = cover_url("https://yt3.googleusercontent.com/album=w120-h120-l90-rj").unwrap();
        assert_eq!(
            larger_cover_url(&album, 512).unwrap().as_str(),
            "https://yt3.googleusercontent.com/album=w512-h512-l90-rj"
        );
        let video = cover_url("https://i.ytimg.com/vi/wU26xVT_vBU/default.jpg?sqp=small").unwrap();
        assert_eq!(
            larger_cover_url(&video, 512).unwrap().as_str(),
            "https://i.ytimg.com/vi/wU26xVT_vBU/hqdefault.jpg"
        );
        let high_res = cover_url("https://lh3.googleusercontent.com/album=w640-h640").unwrap();
        assert!(larger_cover_url(&high_res, 512).is_none());
        let unknown_format = cover_url("https://lh3.googleusercontent.com/album=foo").unwrap();
        assert!(larger_cover_url(&unknown_format, 512).is_none());
        assert!(
            larger_cover_url(&album, NATIVE_COVER_SIDE)
                .unwrap()
                .path()
                .ends_with("w768-h768-l90-rj")
        );
        assert!(
            larger_cover_url(&video, NATIVE_COVER_SIDE)
                .unwrap()
                .path()
                .ends_with("/maxresdefault.jpg")
        );
    }

    #[test]
    fn fetches_multiple_pages_until_a_hundred_unique_songs() {
        let mut initial: Value = serde_json::from_str(FIXTURE).unwrap();
        let shelf = initial.pointer_mut(
            "/contents/tabbedSearchResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents/0/musicShelfRenderer",
        ).unwrap();
        let sample = shelf["contents"][0].clone();
        let page = |begin: usize| {
            (begin..begin + 20)
                .map(|index| {
                    let mut item = sample.clone();
                    item["musicResponsiveListItemRenderer"]["playlistItemData"]["videoId"] =
                        json!(index.to_string());
                    item
                })
                .collect::<Vec<_>>()
        };
        shelf["contents"] = json!(page(0));
        shelf["continuations"] = json!([{ "nextContinuationData": { "continuation": "19" } }]);
        let mut tracks = Vec::new();
        let mut requests = 0;
        collect_pages(
            initial,
            100,
            &mut |page| {
                tracks.extend(page);
                true
            },
            |token| {
                requests += 1;
                let begin: usize = token.parse().unwrap();
                let next = (begin + 19).to_string();
                Ok(
                    json!({ "continuationContents": { "musicShelfContinuation": {
                        "contents": page(begin),
                        "continuations": [{ "nextContinuationData": { "continuation": next } }]
                    }}}),
                )
            },
        )
        .unwrap();
        assert_eq!(requests, 5);
        assert_eq!(tracks.len(), 100);
        assert_eq!(tracks.last().unwrap().video_id, "99");
    }

    #[test]
    fn decodes_a_small_cover_and_resizes_for_the_terminal() {
        let mut bytes = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(16, 12, image::Rgb([8, 9, 10])))
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        let cover = terminal_cover(&decode_cover_image(bytes.get_ref()).unwrap());
        assert_eq!(cover.len(), COVER_SIDE * COVER_SIDE);
        assert!(cover.iter().all(|pixel| *pixel == [8, 9, 10]));
        assert!(decode_cover_image(b"not an image").is_none());
    }

    #[test]
    fn native_cover_keeps_more_detail_without_upscaling_small_images() {
        for (input, output) in [(1280, 768), (256, 256)] {
            let image = image::DynamicImage::new_rgb8(input, input);
            let png = native_cover(&image).unwrap();
            let decoded = decode_cover_image(&png).unwrap();
            assert_eq!((decoded.width(), decoded.height()), (output, output));
        }
    }
}
