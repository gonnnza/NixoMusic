use serde::Serialize;

use crate::{DomainError, normalize_text};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Candidate {
    pub provider: &'static str,
    pub id: String,
    pub title: String,
    pub artists: Vec<String>,
    pub albums: Vec<String>,
    pub duration_secs: Option<u32>,
    pub channel: Option<String>,
}

pub trait RemoteMetadataProvider {
    fn search(&self, query: &str, limit: u8) -> Result<Vec<Candidate>, DomainError>;
}

/// Solo sugiere coincidencias si hay evidencia de título, artista y duración.
/// Un canal de YouTube no equivale a un crédito de artista.
pub fn matches_track(
    candidate: &Candidate,
    title: &str,
    artists: &[String],
    album: Option<&str>,
    duration: u32,
) -> bool {
    let expected_title = normalize_text(title);
    let expected_artists = artists
        .iter()
        .filter_map(|artist| normalize_text(artist))
        .collect::<Vec<_>>();
    expected_title.is_some()
        && normalize_text(&candidate.title) == expected_title
        && !expected_artists.is_empty()
        && candidate
            .artists
            .iter()
            .filter_map(|artist| normalize_text(artist))
            .eq(expected_artists)
        && album.and_then(normalize_text).is_none_or(|album| {
            candidate
                .albums
                .iter()
                .any(|value| normalize_text(value).as_deref() == Some(&album))
        })
        && duration > 0
        && candidate
            .duration_secs
            .is_some_and(|value| value > 0 && value.abs_diff(duration) <= 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_real_artist_credit_and_duration() {
        let mut candidate = Candidate {
            provider: "musicbrainz",
            id: "1".into(),
            title: "Canción".into(),
            artists: vec!["Artista".into()],
            albums: vec!["Álbum".into()],
            duration_secs: Some(103),
            channel: None,
        };
        let artist = vec!["artista".into()];
        assert!(matches_track(
            &candidate,
            "CANCIO\u{301}N",
            &artist,
            Some("ÁLBUM"),
            100
        ));
        assert!(!matches_track(
            &candidate,
            "Canción",
            &artist,
            Some("Otro álbum"),
            100
        ));
        assert!(!matches_track(&candidate, "Canción", &artist, None, 99));
        candidate.channel = Some("Artista".into());
        candidate.artists.clear();
        assert!(!matches_track(&candidate, "Canción", &artist, None, 100));
    }
}
