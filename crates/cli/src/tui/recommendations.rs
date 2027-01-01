use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::Path,
    thread,
};

use nixomusic_catalog::downloads::{Download, DownloadIndex};
use nixomusic_core::{DomainError, MetadataProvider, TrackSource, normalize_text};
use nixomusic_io::{
    LocalFileMetadataProvider,
    downloads::{validate_name, youtube_video_id},
    innertube::{Innertube, InnertubeTrack},
};

pub(super) const TITLE: &str = "Canciones recomendadas";
const LIMIT: usize = 20;
const MAX_ARTISTS: usize = 4;

fn load_taste(root: &Path) -> Result<Taste, DomainError> {
    let mut taste = Taste::default();
    for item in DownloadIndex::open(root)?.list()? {
        if item.state != "complete" {
            continue;
        }
        if let Some(id) = youtube_video_id(&item.url) {
            taste.ids.insert(id.to_owned());
        }
        if let Some(song) = &item.song {
            taste.record(item.id, Some(&song.title), song.artist.as_deref());
        } else if let Some((title, artist)) = read_tags(root, &item) {
            taste.record(item.id, title.as_deref(), artist.as_deref());
        }
    }
    Ok(taste)
}

pub(super) fn load(root: &Path) -> Result<Vec<InnertubeTrack>, DomainError> {
    let taste = load_taste(root)?;
    let artists = taste.favorite_artists();
    let provider = Innertube::new().ok();
    let groups = thread::scope(|scope| {
        let Some(provider) = provider.as_ref() else {
            return Vec::new();
        };
        let jobs = artists
            .iter()
            .map(|artist| {
                scope.spawn(move || provider.search_songs(artist, 45).unwrap_or_default())
            })
            .collect::<Vec<_>>();
        jobs.into_iter()
            .map(|job| job.join().unwrap_or_default())
            .collect()
    });
    let mut selected = select(taste, artists, groups);
    if selected.len() < LIMIT
        && let Some(provider) = provider
    {
        let extra = provider.search_songs("éxitos pop rock indie soul en español e inglés", 60);
        if let Ok(extra) = extra {
            selected.extend(extra);
        }
    }
    Ok(selected.finish())
}

fn read_tags(root: &Path, item: &Download) -> Option<(Option<String>, Option<String>)> {
    validate_name(&item.name).ok()?;
    let source = TrackSource::LocalPath(crate::downloads::destination(root, item));
    let metadata = LocalFileMetadataProvider.read(&source).ok()?;
    Some((metadata.title, metadata.artist))
}

fn artist_keys(value: &str) -> impl Iterator<Item = String> {
    let full = normalize_text(value);
    let mut parts = full.clone().unwrap_or_default();
    for separator in [
        " feat. ",
        " featuring ",
        " con ",
        " y ",
        " and ",
        " & ",
        ", ",
    ] {
        parts = parts.replace(separator, "\n");
    }
    let keys: Vec<_> = parts.split('\n').filter_map(normalize_text).collect();
    full.into_iter().chain(keys)
}

fn title_key(value: &str) -> Option<String> {
    let title = normalize_text(value)?;
    for (index, _) in title.match_indices(['(', '[', '–', '—', '-']) {
        let qualifier = &title[index..];
        if [
            "edit", "remaster", "version", "versión", "remix", " mix", "live", "en vivo", "feat.",
        ]
        .iter()
        .any(|variant| qualifier.contains(variant))
        {
            return normalize_text(&title[..index]);
        }
    }
    Some(title)
}

#[derive(Default)]
struct Taste {
    ids: HashSet<String>,
    songs: HashMap<String, HashSet<String>>,
    artists: HashMap<String, (String, usize, i64)>,
}

impl Taste {
    fn record(&mut self, id: i64, title: Option<&str>, artist: Option<&str>) {
        let Some(artist) = artist else { return };
        if let Some(title) = title.and_then(title_key) {
            self.songs
                .entry(title)
                .or_default()
                .extend(artist_keys(artist));
        }
        // Las descargas de NixoMusic guardan las colaboraciones separadas por coma.
        for artist in artist.split(", ").take(4) {
            if let Some(key) = normalize_text(artist) {
                let stat = self.artists.entry(key).or_insert((artist.into(), 0, id));
                stat.1 += 1;
                stat.2 = stat.2.max(id);
            }
        }
    }

    fn favorite_artists(&self) -> Vec<String> {
        let mut ranked = self.artists.values().collect::<Vec<_>>();
        ranked.sort_unstable_by_key(|(name, count, id)| (std::cmp::Reverse((*count, *id)), name));
        ranked
            .into_iter()
            .take(MAX_ARTISTS)
            .map(|(name, _, _)| name.clone())
            .collect()
    }
}

struct Selection {
    used: Taste,
    tracks: Vec<InnertubeTrack>,
}

impl Selection {
    fn push(&mut self, track: InnertubeTrack) -> bool {
        if self.len() == LIMIT || self.used.ids.contains(&track.video_id) {
            return false;
        }
        if let Some(title) = title_key(&track.title) {
            let artists = self.used.songs.entry(title).or_default();
            let keys = track
                .artists
                .iter()
                .flat_map(|artist| artist_keys(artist))
                .collect::<Vec<_>>();
            if keys.iter().any(|key| artists.contains(key)) {
                return false;
            }
            artists.extend(keys);
        }
        self.used.ids.insert(track.video_id.clone());
        self.tracks.push(track);
        true
    }

    fn extend(&mut self, tracks: impl IntoIterator<Item = InnertubeTrack>) {
        for track in tracks {
            if self.len() == LIMIT {
                break;
            }
            self.push(track);
        }
    }

    fn len(&self) -> usize {
        self.tracks.len()
    }

    fn finish(self) -> Vec<InnertubeTrack> {
        self.tracks
    }
}

fn select(taste: Taste, artists: Vec<String>, groups: Vec<Vec<InnertubeTrack>>) -> Selection {
    let mut selection = Selection {
        used: taste,
        tracks: Vec::new(),
    };
    let matches = |track: &InnertubeTrack, artist: &str| {
        normalize_text(artist).is_some_and(|key| {
            track
                .artists
                .iter()
                .flat_map(|artist| artist_keys(artist))
                .any(|other| other == key)
        })
    };
    let fallback = curated();
    // Una canción por artista en cada vuelta evita que el primer artista domine la lista.
    let mut groups = artists
        .iter()
        .enumerate()
        .map(|(index, artist)| {
            groups
                .get(index)
                .into_iter()
                .flatten()
                .chain(&fallback)
                .filter(|track| matches(track, artist))
                .cloned()
                .collect::<VecDeque<_>>()
        })
        .collect::<Vec<_>>();
    while selection.len() < LIMIT && groups.iter().any(|group| !group.is_empty()) {
        for group in &mut groups {
            while selection.len() < LIMIT {
                let Some(track) = group.pop_front() else {
                    break;
                };
                if selection.push(track) {
                    break;
                }
            }
        }
    }
    selection.extend(fallback);
    selection
}

fn curated() -> Vec<InnertubeTrack> {
    // Lista de respaldo intercalada, también disponible si falla la consulta de artistas.
    const PICKS: &[(&str, &str, &str, u64)] = &[
        (
            "One More Time (Radio Edit)",
            "Daft Punk",
            "wU26xVT_vBU",
            321,
        ),
        ("Dreams", "Fleetwood Mac", "Qfwzx97zvyc", 255),
        ("Bitter Sweet Symphony", "The Verve", "JnRw8bXVbPI", 358),
        ("Take Five", "Dave Brubeck", "ryA6eHZNnXY", 325),
        ("Army Of Me", "Björk", "PkakXTo26Sg", 235),
        ("Just Like Heaven", "The Cure", "e7v51klIPaQ", 212),
        ("Feel Good Inc.", "Gorillaz", "NxxjLD2pmlk", 223),
        ("Back To Black", "Amy Winehouse", "rbBbQ-jldvQ", 241),
        ("Creep", "Radiohead", "9RfVp-GhKfs", 239),
        (
            "En la Ciudad de la Furia",
            "Soda Stereo",
            "vo7jBHB66q4",
            346,
        ),
        ("Hasta la Raíz", "Natalia Lafourcade", "FlfHCsIiRKo", 222),
        ("Part-Time Lover", "Stevie Wonder", "bgmMpT_m-t4", 255),
        ("Teardrop", "Massive Attack", "Tb0MC0jFv6M", 331),
        ("Feeling Good", "Nina Simone", "BNMKGYiJpvg", 174),
        ("Around the World", "Daft Punk", "Jb6gcoR266U", 430),
        (
            "The Chain (2004 Remaster)",
            "Fleetwood Mac",
            "FhgFtXESdPk",
            270,
        ),
        ("Friday I'm In Love", "The Cure", "_1RYVmLFaK8", 216),
        ("Clint Eastwood", "Gorillaz", "I7yqFVEvdY0", 341),
        ("You Know I'm No Good", "Amy Winehouse", "Pr3g9TPPuH4", 257),
        ("Let Down", "Radiohead", "ZVgHPSyEIqk", 300),
        (
            "De Música Ligera (Remasterizado 2007)",
            "Soda Stereo",
            "sWft4cMiwXQ",
            213,
        ),
        ("Amarte Duele", "Natalia Lafourcade", "EIRq8x_6gpU", 246),
        ("Isn't She Lovely", "Stevie Wonder", "oE56g61mW44", 200),
        ("Angel", "Massive Attack", "66A_3uwuZ_I", 383),
        ("Sinnerman", "Nina Simone", "xP7XuE1Fw9s", 622),
        (
            "Instant Crush (feat. Julian Casablancas)",
            "Daft Punk",
            "khnokW3Mw24",
            338,
        ),
        (
            "There's More To Life Than This (Non Toilet)",
            "Björk",
            "uvAswCDZ7-M",
            228,
        ),
        ("Lovesong", "The Cure", "9NbeL4FtcN0", 207),
        ("DARE", "Gorillaz", "SZP0NFRKBbs", 245),
        ("Rehab", "Amy Winehouse", "t2TKqJ2FXGM", 214),
        ("Lotus Flower", "Radiohead", "HgMAwBZ2M3w", 301),
        ("Prófugos", "Soda Stereo", "nUXZe6hOm8c", 321),
        ("O Pato (El Pato)", "Natalia Lafourcade", "1QhupVmptgg", 133),
        (
            "I Just Called To Say I Love You",
            "Stevie Wonder",
            "djHiBp5oRnY",
            377,
        ),
        (
            "Be Thankful For What You've Got",
            "Massive Attack",
            "um06u9Zg8ww",
            250,
        ),
        (
            "Good Bait (2013 - Remaster)",
            "Nina Simone",
            "OOR7bI5_-Do",
            328,
        ),
    ];
    PICKS
        .iter()
        .map(|&(title, artist, id, duration)| InnertubeTrack {
            title: title.into(),
            artists: vec![artist.into()],
            artist_refs: vec![],
            album: None,
            album_id: None,
            video_id: id.into(),
            duration_secs: Some(duration),
            thumbnail: Some(format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg")),
            url: format!("https://music.youtube.com/watch?v={id}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nixomusic_catalog::downloads::DownloadSong;

    fn track(id: &str, title: &str, artist: &str) -> InnertubeTrack {
        InnertubeTrack {
            video_id: id.into(),
            title: title.into(),
            artists: vec![artist.into()],
            artist_refs: vec![],
            album: None,
            album_id: None,
            duration_secs: None,
            thumbnail: None,
            url: format!("https://music.youtube.com/watch?v={id}"),
        }
    }

    #[test]
    fn complete_downloads_influence_recommendations_but_pending_downloads_do_not() {
        let root = tempfile::tempdir().unwrap();
        let index = DownloadIndex::open(root.path()).unwrap();
        for (artist, video_id, status) in [
            ("Daft Punk", "wU26xVT_vBU", "complete"),
            ("Björk", "PkakXTo26Sg", "queued"),
        ] {
            let entry = index
                .enqueue_song(
                    "track.mp3",
                    &format!("https://music.youtube.com/watch?v={video_id}"),
                    &DownloadSong {
                        title: "Tema".into(),
                        artist: Some(artist.into()),
                        artists: vec![artist.into()],
                        album: None,
                        album_id: None,
                        thumbnail: None,
                    },
                )
                .unwrap();
            index.finish(entry.id, status, None).unwrap();
        }
        let taste = load_taste(root.path()).unwrap();
        assert_eq!(taste.favorite_artists(), ["Daft Punk"]);
        assert!(taste.ids.contains("wU26xVT_vBU"));
        assert!(!taste.ids.contains("PkakXTo26Sg"));
    }

    #[test]
    fn prioritizes_other_songs_by_favorite_artists_and_skips_duplicates() {
        let mut taste = Taste::default();
        taste.ids.insert("stored-video".into());
        taste.record(1, Some("One More Time (Radio Edit)"), Some("Daft Punk"));
        taste.record(2, Some("Creep"), Some("Radiohead"));
        let favorites = taste.favorite_artists();
        let groups = vec![
            vec![
                track("other", "Unrelated", "Other"),
                track("alt-creep", "Creep (Live)", "Radiohead"),
                track("radiohead", "No Surprises", "Radiohead"),
            ],
            vec![
                track("stored-video", "Changed title", "Daft Punk"),
                track("alt-omt", "One More Time", "Daft Punk y Romanthony"),
                track("daft", "Digital Love", "Daft Punk"),
                track("alt-digital", "Digital Love (Remastered)", "Daft Punk"),
            ],
        ];
        let tracks = select(taste, favorites, groups).finish();
        assert_eq!(tracks.len(), LIMIT);
        assert_eq!(tracks[0].video_id, "radiohead");
        assert_eq!(tracks[1].video_id, "daft");
        assert!(
            !tracks.iter().any(|track| track.video_id.starts_with("alt-")
                || matches!(
                    track.video_id.as_str(),
                    "other" | "stored-video" | "wU26xVT_vBU" | "9RfVp-GhKfs"
                ))
        );
    }

    #[test]
    fn new_users_have_twenty_unique_recommendations_without_network() {
        let tracks = select(Taste::default(), Vec::new(), Vec::new()).finish();
        assert_eq!(tracks.len(), LIMIT);
        assert_eq!(
            tracks
                .iter()
                .map(|song| &song.video_id)
                .collect::<HashSet<_>>()
                .len(),
            LIMIT
        );
    }
}
