use std::{collections::HashSet, thread};

use nixomusic_core::DomainError;
use serde::Serialize;
use serde_json::{Value, json};

use super::{Innertube, InnertubeTrack, error, opaque_param, parse_renderer, text};

const BROWSE: &str = "https://music.youtube.com/youtubei/v1/browse?prettyPrint=false";
const MAX_PAGES: usize = 80;
const MAX_RELEASES: usize = 240;
const MAX_SONGS: usize = 4000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ArtistRef {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Album {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub thumbnail: Option<String>,
    params: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ArtistProfile {
    pub artist: ArtistRef,
    pub songs: Vec<InnertubeTrack>,
    pub albums: Vec<Album>,
}

impl Innertube {
    pub fn resolve_artist(&self, name: &str) -> Result<ArtistRef, DomainError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(error("no se pudo identificar al artista"));
        }
        let tracks = self.search_songs(name, 10)?;
        let found = tracks
            .iter()
            .find_map(|track| {
                track
                    .artist_refs
                    .iter()
                    .find(|a| a.id.starts_with("UC"))
                    .cloned()
            })
            .or_else(|| {
                tracks.into_iter().find_map(|track| {
                    track
                        .artist_refs
                        .into_iter()
                        .find(|a| a.id.starts_with("UC"))
                })
            });
        found.ok_or_else(|| error("no se encontró el perfil del artista"))
    }

    pub fn artist_profile(&self, artist: &ArtistRef) -> Result<ArtistProfile, DomainError> {
        if !artist.id.starts_with("UC") {
            return Err(error(
                "el resultado no tiene un perfil de artista disponible",
            ));
        }
        let payload = self.browse(&artist.id, None)?;
        let mut artist = artist.clone();
        if let Some(name) = [
            "musicImmersiveHeaderRenderer",
            "musicVisualHeaderRenderer",
            "musicHeaderRenderer",
        ]
        .into_iter()
        .find_map(|key| {
            named(&payload["header"], key)
                .first()
                .and_then(|header| text(&header["title"]))
        }) {
            artist.name = name;
        }
        let shelves = named(&payload["contents"], "musicShelfRenderer");
        let shelf = shelves
            .iter()
            .find(|shelf| {
                browse_endpoint(&shelf["bottomEndpoint"]["browseEndpoint"])
                    .is_some_and(|(id, _)| id.starts_with("VL"))
            })
            .or_else(|| shelves.first());
        let mut songs = shelf.map_or_else(Vec::new, |shelf| parse_songs(items(&shelf["contents"])));
        if let Some((id, params)) =
            shelf.and_then(|shelf| browse_endpoint(&shelf["bottomEndpoint"]["browseEndpoint"]))
            && id.starts_with("VL")
        {
            let more = self.browse(id, params)?;
            songs.extend(self.browse_songs(more)?);
        }
        let mut albums = Vec::new();
        let mut discographies = HashSet::new();
        for shelf in named(&payload["contents"], "musicCarouselShelfRenderer") {
            let listed = parse_albums(items(&shelf["contents"]), &artist.name);
            if listed.is_empty() {
                continue;
            }
            albums.extend(listed);
            for endpoint in named(&shelf["header"], "browseEndpoint") {
                if let Some((id, params)) = browse_endpoint(endpoint)
                    && id.starts_with("MPAD")
                    && discographies.insert((id, params))
                {
                    let page = self.browse(id, params)?;
                    albums.extend(self.browse_albums(page, &artist.name)?);
                }
            }
        }
        unique_songs(&mut songs);
        let mut seen = HashSet::new();
        albums.retain(|album| seen.insert(album.id.clone()));
        if albums.len() > MAX_RELEASES {
            return Err(error("la discografía supera el límite de publicaciones"));
        }
        Ok(ArtistProfile {
            artist,
            songs,
            albums,
        })
    }

    pub fn album_songs(&self, album: &Album) -> Result<Vec<InnertubeTrack>, DomainError> {
        if !album.id.starts_with("MPRE") {
            return Err(error("álbum de YouTube Music inválido"));
        }
        let page = self.browse(&album.id, album.params.as_deref())?;
        let mut songs = self.browse_songs(page)?;
        for song in &mut songs {
            song.album = Some(album.title.clone());
            song.album_id = Some(album.id.clone());
            if song.thumbnail.is_none() {
                song.thumbnail = album.thumbnail.clone();
            }
            if song.artists.is_empty() {
                song.artists.push(album.artist.clone());
            }
        }
        Ok(songs)
    }

    /// Incluye las publicaciones listadas en la discografía además de la lista de canciones.
    pub fn artist_catalog(
        &self,
        mut profile: ArtistProfile,
    ) -> Result<Vec<InnertubeTrack>, DomainError> {
        for batch in profile.albums.chunks(4) {
            let songs = thread::scope(|scope| {
                let jobs: Vec<_> = batch
                    .iter()
                    .map(|album| scope.spawn(move || self.album_songs(album)))
                    .collect();
                jobs.into_iter()
                    .map(|job| job.join().map_err(|_| error("no se pudo leer un álbum"))?)
                    .collect::<Result<Vec<_>, _>>()
            })?;
            profile.songs.extend(songs.into_iter().flatten());
            unique_songs(&mut profile.songs);
            if profile.songs.len() > MAX_SONGS {
                return Err(error(
                    "el catálogo supera el límite de canciones de una descarga",
                ));
            }
        }
        Ok(profile.songs)
    }

    fn browse(&self, id: &str, params: Option<&str>) -> Result<Value, DomainError> {
        if !valid_id(id) {
            return Err(error("perfil o publicación de YouTube Music inválidos"));
        }
        let mut body = json!({"context": self.context(), "browseId": id});
        if let Some(params) = params {
            body["params"] = json!(params);
        }
        self.request(BROWSE, &body)
    }

    fn browse_songs(&self, page: Value) -> Result<Vec<InnertubeTrack>, DomainError> {
        let mut songs = self.collect_browse(page, |page| {
            browse_items(page, &["musicPlaylistShelfRenderer", "musicShelfRenderer"])
                .map(parse_songs)
        })?;
        unique_songs(&mut songs);
        if songs.len() > MAX_SONGS {
            return Err(error("la lista de canciones supera el límite permitido"));
        }
        Ok(songs)
    }

    fn browse_albums(&self, page: Value, artist: &str) -> Result<Vec<Album>, DomainError> {
        self.collect_browse(page, |page| {
            browse_items(page, &["gridRenderer"]).map(|items| parse_albums(items, artist))
        })
    }

    fn collect_browse<T>(
        &self,
        page: Value,
        parse: impl Fn(&Value) -> Option<Vec<T>>,
    ) -> Result<Vec<T>, DomainError> {
        collect_pages(page, parse, |token| {
            self.request(
                BROWSE,
                &json!({"context": self.context(), "continuation": opaque_param(token)}),
            )
        })
    }
}

fn collect_pages<T>(
    mut page: Value,
    parse: impl Fn(&Value) -> Option<Vec<T>>,
    mut fetch: impl FnMut(&str) -> Result<Value, DomainError>,
) -> Result<Vec<T>, DomainError> {
    let mut results = Vec::new();
    let mut seen = HashSet::new();
    for count in 1..=MAX_PAGES {
        let parsed =
            parse(&page).ok_or_else(|| error("no se pudo leer la lista de YouTube Music"))?;
        results.extend(parsed);
        let Some(token) = next_token(&page) else {
            return Ok(results);
        };
        if count == MAX_PAGES || !seen.insert(token.to_owned()) {
            return Err(error("la lista de YouTube Music no se pudo completar"));
        }
        page = fetch(token)?;
    }
    unreachable!()
}

fn unique_songs(songs: &mut Vec<InnertubeTrack>) {
    // Preferir la entrada del álbum cuando la lista del artista no incluye ese tag.
    let mut indexes = std::collections::HashMap::new();
    let mut unique: Vec<InnertubeTrack> = Vec::with_capacity(songs.len());
    for song in songs.drain(..) {
        if let Some(&index) = indexes.get(&song.video_id) {
            if unique
                .get(index)
                .is_some_and(|old: &InnertubeTrack| old.album_id.is_none())
                && song.album_id.is_some()
            {
                unique[index] = song;
            }
        } else {
            indexes.insert(song.video_id.clone(), unique.len());
            unique.push(song);
        }
    }
    *songs = unique;
}

fn browse_items<'a>(payload: &'a Value, renderers: &[&str]) -> Option<&'a [Value]> {
    let fields = &payload["contents"];
    for renderer in renderers {
        if let Some(shelf) = named(fields, renderer).first() {
            return Some(items(shelf.get("contents").unwrap_or(&shelf["items"])));
        }
    }
    for key in [
        "appendContinuationItemsAction",
        "reloadContinuationItemsCommand",
    ] {
        if let Some(continuation) = named(payload, key).first() {
            return Some(items(&continuation["continuationItems"]));
        }
    }
    for renderer in [
        "musicPlaylistShelfContinuation",
        "musicShelfContinuation",
        "gridContinuation",
    ] {
        if let Some(shelf) = payload["continuationContents"].get(renderer) {
            return Some(items(shelf.get("contents").unwrap_or(&shelf["items"])));
        }
    }
    None
}

fn next_token(payload: &Value) -> Option<&str> {
    named(payload, "continuationItemRenderer")
        .into_iter()
        .find_map(|entry| {
            entry
                .pointer("/continuationEndpoint/continuationCommand/token")?
                .as_str()
        })
        .or_else(|| {
            named(payload, "nextContinuationData")
                .into_iter()
                .find_map(|entry| entry["continuation"].as_str())
        })
        .filter(|token| !token.is_empty() && token.len() <= 4096)
}

fn parse_songs(items: &[Value]) -> Vec<InnertubeTrack> {
    items
        .iter()
        .filter_map(|item| parse_renderer(item.get("musicResponsiveListItemRenderer")?))
        .filter(|song| song.video_id.len() == 11 && valid_id(&song.video_id))
        .collect()
}

fn parse_albums(items: &[Value], artist: &str) -> Vec<Album> {
    items
        .iter()
        .filter_map(|row| {
            let item = row.get("musicTwoRowItemRenderer")?;
            let (id, params) =
                browse_endpoint(item.pointer("/navigationEndpoint/browseEndpoint")?)?;
            if !id.starts_with("MPRE") {
                return None;
            }
            let title = text(&item["title"])?;
            let thumbnail = items_ref(
                item.pointer("/thumbnailRenderer/musicThumbnailRenderer/thumbnail/thumbnails"),
            )
            .iter()
            .rev()
            .find_map(|item| item["url"].as_str())
            .map(str::to_owned);
            Some(Album {
                id: id.into(),
                params: params.map(str::to_owned),
                title,
                artist: artist.into(),
                thumbnail,
            })
        })
        .collect()
}

fn items_ref(node: Option<&Value>) -> &[Value] {
    node.map(items).unwrap_or_default()
}

fn items(node: &Value) -> &[Value] {
    node.as_array().map(Vec::as_slice).unwrap_or_default()
}

pub(super) fn artist_links(node: &Value) -> Vec<ArtistRef> {
    let mut seen = HashSet::new();
    items(&node["runs"])
        .iter()
        .filter_map(|run| {
            let (id, _) = browse_endpoint(run.pointer("/navigationEndpoint/browseEndpoint")?)?;
            (id.starts_with("UC") && seen.insert(id)).then_some(ArtistRef {
                id: id.into(),
                name: run["text"].as_str()?.trim().into(),
            })
        })
        .collect()
}

pub(super) fn album_link(node: &Value) -> Option<(String, String)> {
    items(&node["runs"]).iter().find_map(|run| {
        let (id, _) = browse_endpoint(run.pointer("/navigationEndpoint/browseEndpoint")?)?;
        id.starts_with("MPRE")
            .then_some((id.into(), run["text"].as_str()?.trim().into()))
    })
}

fn browse_endpoint(node: &Value) -> Option<(&str, Option<&str>)> {
    let id = node["browseId"].as_str()?;
    valid_id(id).then_some((
        id,
        node["params"].as_str().filter(|param| param.len() <= 4096),
    ))
}

impl Innertube {
    pub fn lyrics(&self, video_id: &str) -> Result<Option<String>, DomainError> {
        if !valid_id(video_id) {
            return Err(error("identificador de canción inválido"));
        }
        let next = self.request(
            "https://music.youtube.com/youtubei/v1/next?prettyPrint=false",
            &json!({
                "context": self.context(),
                "videoId": video_id,
                "isAudioOnly": true,
            }),
        )?;
        let browse_id = named(&next, "browseEndpoint").into_iter().find_map(|ep| {
            let (id, _) = browse_endpoint(ep)?;
            id.starts_with("MPLY").then(|| id.to_owned())
        });
        let Some(browse_id) = browse_id else {
            return Ok(None);
        };
        let page = self.browse(&browse_id, None)?;
        // common locations
        for key in ["musicDescriptionShelfRenderer", "descriptionShelfRenderer"] {
            if let Some(node) = named(&page, key).first() {
                if let Some(text) = text(&node["description"]) {
                    let t = text.trim();
                    if !t.is_empty() {
                        return Ok(Some(t.to_owned()));
                    }
                }
            }
        }
        // lyrics runs
        for node in named(&page, "runs") {
            // not ideal, skip
            let _ = node;
        }
        // try extracting plain text from lyrics renderer
        if let Some(node) = named(&page, "lyrics").first() {
            if let Some(text) = node.as_str() {
                let t = text.trim();
                if !t.is_empty() {
                    return Ok(Some(t.to_owned()));
                }
            }
        }
        // fallback: find any description-like long text
        let mut out = String::new();
        fn collect_text(v: &Value, out: &mut String) {
            match v {
                Value::Object(m) => {
                    if let Some(t) = m
                        .get("lyrics")
                        .and_then(|x| x.get("runs"))
                        .and_then(|x| x.as_array())
                    {
                        for run in t {
                            if let Some(s) = run.get("text").and_then(|x| x.as_str()) {
                                out.push_str(s);
                            }
                        }
                    }
                    for (k, val) in m {
                        if k == "footer" || k == "trackingParams" {
                            continue;
                        }
                        collect_text(val, out);
                    }
                }
                Value::Array(a) => {
                    for x in a {
                        collect_text(x, out);
                    }
                }
                _ => {}
            }
        }
        collect_text(&page, &mut out);
        let out = out.trim().to_string();
        if out.is_empty() {
            Ok(None)
        } else {
            Ok(Some(out))
        }
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn named<'a>(node: &'a Value, name: &str) -> Vec<&'a Value> {
    fn visit<'a>(node: &'a Value, name: &str, result: &mut Vec<&'a Value>) {
        match node {
            Value::Object(map) => {
                if let Some(subtree) = map.get(name) {
                    result.push(subtree);
                }
                map.values()
                    .for_each(|subtree| visit(subtree, name, result));
            }
            Value::Array(array) => array
                .iter()
                .for_each(|subtree| visit(subtree, name, result)),
            _ => {}
        }
    }
    let mut result = Vec::new();
    visit(node, name, &mut result);
    result
}
