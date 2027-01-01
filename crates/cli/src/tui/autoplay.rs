use std::{collections::HashSet, ffi::OsStr};

use nixomusic_catalog::TrackSummary;
use nixomusic_core::{normalize_text, queue::QueueEntry};
use nixomusic_io::innertube::Innertube;

use super::state::{local_entry, online_entry};

const BATCH: usize = 20;

fn related_artists(artists: &[String], seed: &HashSet<String>) -> bool {
    artists
        .iter()
        .filter_map(|artist| normalize_text(artist))
        .any(|artist| seed.contains(&artist))
}

fn artist_keys(seed: &QueueEntry) -> HashSet<String> {
    seed.artists
        .iter()
        .filter_map(|artist| normalize_text(artist))
        .collect()
}

pub(super) fn local(
    tracks: &[TrackSummary],
    seed: &QueueEntry,
    queue: &[QueueEntry],
) -> Vec<QueueEntry> {
    let artists = artist_keys(seed);
    let mut seen: HashSet<_> = queue.iter().map(|entry| entry.path.as_os_str()).collect();
    let mut related = Vec::new();
    let mut other = Vec::new();
    for track in tracks {
        if !seen.insert(OsStr::new(&track.path)) {
            continue;
        }
        if related_artists(&track.artists, &artists) {
            related.push(local_entry(track));
            if related.len() == BATCH {
                break;
            }
        } else if other.len() < BATCH {
            other.push(local_entry(track));
        }
    }
    related.into_iter().chain(other).take(BATCH).collect()
}

pub(super) fn online(seed: &QueueEntry, queue: &[QueueEntry]) -> Vec<QueueEntry> {
    let query = seed.artists.first().unwrap_or(&seed.title);
    let Ok(provider) = Innertube::new() else {
        return Vec::new();
    };
    let artists = artist_keys(seed);
    let seen: HashSet<_> = queue.iter().map(|entry| entry.path.as_os_str()).collect();
    let mut results = provider.search_songs(query, 50).unwrap_or_default();
    results.retain(|track| !seen.contains(OsStr::new(&track.url)));
    results.sort_by_key(|track| !related_artists(&track.artists, &artists));
    results.iter().take(BATCH).map(online_entry).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str, artist: &str) -> TrackSummary {
        TrackSummary {
            title: title.into(),
            artists: vec![artist.into()],
            id: title.into(),
            path: format!("{title}.mp3"),
            album: None,
            year: None,
            duration_secs: 150,
            missing_tags: Vec::new(),
        }
    }

    #[test]
    fn local_autoplay_prioritizes_the_artist_and_excludes_queued_files() {
        let tracks = [
            track("Otra", "Diferente"),
            track("La actual", "Artista"),
            track("La próxima", "ARTISTA"),
        ];
        let seed = local_entry(&tracks[1]);
        let results = local(&tracks, &seed, std::slice::from_ref(&seed));
        assert_eq!(
            results
                .iter()
                .map(|track| track.title.as_str())
                .collect::<Vec<_>>(),
            ["La próxima", "Otra"]
        );
    }
}
