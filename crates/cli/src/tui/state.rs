use nixomusic_catalog::{TrackDetail, TrackSummary};
use nixomusic_core::normalize_text;

#[derive(Default)]
pub(super) struct State {
    pub tracks: Vec<TrackSummary>,
    pub visible: Vec<usize>,
    pub selected: Option<usize>,
    pub filter: String,
    pub draft: Option<String>,
    pub details: Option<TrackDetail>,
    pub details_offset: u16,
    pub message: String,
}

impl State {
    pub fn selected_track(&self) -> Option<&TrackSummary> {
        self.selected.map(|index| &self.tracks[self.visible[index]])
    }

    pub fn refilter(&mut self) {
        let selected_id = self.selected_track().map(|track| track.id.clone());
        self.apply_filter(selected_id.as_deref());
    }

    pub fn replace_tracks(&mut self, tracks: Vec<TrackSummary>) {
        let selected_id = self.selected_track().map(|track| track.id.clone());
        self.tracks = tracks;
        self.apply_filter(selected_id.as_deref());
    }

    fn apply_filter(&mut self, selected_id: Option<&str>) {
        let query = normalize_text(&self.filter).unwrap_or_default();
        self.visible = self
            .tracks
            .iter()
            .enumerate()
            .filter_map(|(index, track)| {
                let matches = query.is_empty()
                    || std::iter::once(track.title.as_str())
                        .chain(track.album.as_deref())
                        .chain(track.artists.iter().map(String::as_str))
                        .any(|value| normalize_text(value).is_some_and(|v| v.contains(&query)));
                matches.then_some(index)
            })
            .collect();
        self.selected = if self.visible.is_empty() {
            None
        } else {
            Some(
                self.visible
                    .iter()
                    .position(|&index| Some(self.tracks[index].id.as_str()) == selected_id)
                    .unwrap_or(0),
            )
        };
    }

    pub fn move_selection(&mut self, delta: isize) {
        if let Some(index) = &mut self.selected {
            *index = index
                .saturating_add_signed(delta)
                .min(self.visible.len() - 1);
        }
    }
}

pub(super) fn detail_fields(
    detail: &TrackDetail,
) -> Result<serde_json::Map<String, serde_json::Value>, serde_json::Error> {
    // Un solo contrato de campos para la vista y `info --format json`.
    serde_json::from_value(serde_json::to_value(crate::output::info_document(detail))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nixomusic_catalog::FormatInfo;

    fn track(id: &str, title: &str, artist: &str) -> TrackSummary {
        TrackSummary {
            id: id.into(),
            path: format!("/{id}.mp3"),
            title: title.into(),
            artists: vec![artist.into()],
            album: Some("Álbum".into()),
            year: Some(2024),
            duration_secs: 3,
            missing_tags: Vec::new(),
        }
    }

    #[test]
    fn filter_searches_titles_and_artists_and_handles_no_matches() {
        let mut state = State::default();
        state.replace_tracks(vec![
            track("a", "Canción", "Ana"),
            track("b", "Otra", "Beto"),
        ]);
        state.move_selection(1);
        assert_eq!(state.selected_track().unwrap().id, "b");
        state.filter = "CANCIO\u{301}N".into();
        state.refilter();
        assert_eq!(state.selected_track().unwrap().id, "a");
        state.filter = "beto".into();
        state.refilter();
        assert_eq!(state.selected_track().unwrap().id, "b");
        state.filter = "missing".into();
        state.refilter();
        state.move_selection(1);
        assert!(state.selected_track().is_none());
    }

    #[test]
    fn details_include_all_cli_fields_including_nested_format() {
        let detail = TrackDetail {
            summary: track("a", "Canción", "Ana"),
            album_artist: Some("Ana".into()),
            track_number: Some(1),
            disc_number: None,
            size_bytes: 100,
            date_modified: 1,
            is_local: true,
            date_added: "2024-01-01T00:00:00Z".into(),
            artwork_path: None,
            fingerprint: "key".into(),
            format: Some(FormatInfo {
                mime_type: "audio/mpeg".into(),
                codecs: Some("MP3".into()),
                bitrate: Some(128),
                sample_rate: Some(44_100),
                content_length: 100,
                loudness_db: None,
            }),
        };
        let document = serde_json::to_value(crate::output::info_document(&detail)).unwrap();
        let fields = detail_fields(&detail).unwrap();
        assert_eq!(serde_json::Value::Object(fields.clone()), document);
        assert_eq!(fields["format"]["sample_rate"], 44_100);
        assert_eq!(fields["album_artist"], "Ana");
    }
}
