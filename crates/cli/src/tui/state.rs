use std::collections::{BTreeMap, HashMap};

use super::i18n::Language;
use super::theme::{Palette, Theme};
use nixomusic_app::playback::Snapshot;
use nixomusic_catalog::{TrackDetail, TrackSummary, downloads::Download};
use nixomusic_core::normalize_text;
use nixomusic_core::{DomainError, queue::QueueEntry};
use nixomusic_io::innertube::{Album, ArtistProfile, ArtistRef, Cover, InnertubeTrack};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Browse {
    #[default]
    Tracks,
    Artists,
    Albums,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    Recommendations,
    Search,
    Library(Browse),
    Queue,
    Downloads,
    Settings,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum DownloadView {
    #[default]
    Songs,
    Albums,
    Artists,
}

impl DownloadView {
    pub fn label(self) -> &'static str {
        match self {
            Self::Songs => "Canciones",
            Self::Albums => "Álbumes",
            Self::Artists => "Artistas",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Songs => Self::Albums,
            Self::Albums => Self::Artists,
            Self::Artists => Self::Songs,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum ArtistPane {
    #[default]
    Songs,
    Albums,
}

pub(super) enum ArtistProfileState {
    Loading(ArtistRef),
    Ready {
        profile: ArtistProfile,
        pane: ArtistPane,
        song: usize,
        album: usize,
    },
    Failed {
        artist: ArtistRef,
        error: DomainError,
    },
}

pub(super) enum AlbumViewState {
    Loading(Album),
    Ready {
        album: Album,
        tracks: Vec<InnertubeTrack>,
        selected: usize,
    },
    Failed {
        album: Album,
        error: DomainError,
    },
}

#[derive(Clone)]
pub(super) struct InfoPanel {
    pub title: String,
    pub lines: Vec<(String, String)>,
    pub thumbnail: Option<String>,
    pub lyrics: Option<Result<String, String>>,
    pub lyrics_loading: bool,
    pub lyrics_track: Option<InnertubeTrack>,
    pub offset: u16,
}

impl AlbumViewState {
    pub fn album(&self) -> &Album {
        match self {
            Self::Loading(album) | Self::Failed { album, .. } => album,
            Self::Ready { album, .. } => album,
        }
    }
}

impl ArtistProfileState {
    pub fn artist(&self) -> &ArtistRef {
        match self {
            Self::Loading(artist) | Self::Failed { artist, .. } => artist,
            Self::Ready { profile, .. } => &profile.artist,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Overlay {
    Themes(usize),
    Help(u16),
}

pub(super) struct CoverSize(u16);

impl Default for CoverSize {
    fn default() -> Self {
        Self(60)
    }
}

impl CoverSize {
    pub fn side(&self, max: u16) -> u16 {
        (max * self.0 / 100).clamp(16.min(max), max) & !1
    }

    pub fn set_side(&mut self, side: u16, max: u16) {
        self.0 = (side.min(max) * 100).div_ceil(max);
    }

    pub fn toggle(&mut self, at_max: bool) {
        *self = if at_max { Self::default() } else { Self(100) };
    }
}

pub(super) enum DownloadDraft {
    Url(String),
    Name { url: String, name: String },
}

pub(super) enum Search {
    Editing(String),
    Pending(String),
    Complete {
        query: String,
        result: Result<Vec<InnertubeTrack>, DomainError>,
        selected: usize,
        loading: bool,
    },
}

impl Search {
    pub fn index(&self) -> usize {
        match self {
            Self::Complete { selected, .. } => *selected,
            _ => 0,
        }
    }

    pub fn result_count(&self) -> usize {
        match self {
            Self::Complete {
                result: Ok(tracks), ..
            } => tracks.len(),
            _ => 0,
        }
    }

    pub fn receiving(&self) -> bool {
        matches!(
            self,
            Self::Pending(_) | Self::Complete { loading: true, .. }
        )
    }

    pub fn move_selection(&mut self, delta: isize) {
        if let Self::Complete {
            result: Ok(tracks),
            selected,
            ..
        } = self
        {
            *selected = selected
                .saturating_add_signed(delta)
                .min(tracks.len().saturating_sub(1));
        }
    }

    pub fn select(&mut self, index: usize) {
        if let Self::Complete {
            result: Ok(tracks),
            selected,
            ..
        } = self
            && index < tracks.len()
        {
            *selected = index;
        }
    }

    pub fn selected_track(&self) -> Option<&InnertubeTrack> {
        self.tracks()?.get(self.index())
    }

    pub fn tracks(&self) -> Option<&[InnertubeTrack]> {
        let Self::Complete {
            result: Ok(tracks), ..
        } = self
        else {
            return None;
        };
        Some(tracks)
    }

    pub fn selected_entry(&self) -> Option<QueueEntry> {
        self.selected_track().map(online_entry)
    }
}

pub(super) fn online_entry(track: &InnertubeTrack) -> QueueEntry {
    QueueEntry {
        title: track.title.clone(),
        artists: track.artists.clone(),
        path: track.url.clone().into(),
        duration_secs: track
            .duration_secs
            .map_or(0, |secs| u32::try_from(secs).unwrap_or(u32::MAX)),
        is_streaming: true,
    }
}

#[derive(Clone)]
pub(super) struct DownloadRow {
    pub label: String,
    pub state: String,
    pub error: Option<String>,
    pub download_id: Option<i64>,
    pub ids: Vec<i64>,
}

impl State {
    pub fn download_rows(&self) -> Vec<DownloadRow> {
        match self.download_view {
            DownloadView::Songs => self
                .downloads
                .iter()
                .map(|d| DownloadRow {
                    label: crate::downloads::display_name(d).into(),
                    state: d.state.clone(),
                    error: d.error.clone(),
                    download_id: Some(d.id),
                    ids: vec![d.id],
                })
                .collect(),
            DownloadView::Albums => {
                let mut groups: BTreeMap<String, DownloadRow> = BTreeMap::new();
                for d in &self.downloads {
                    let name = d
                        .song
                        .as_ref()
                        .and_then(|s| s.album.clone())
                        .or_else(|| {
                            d.song.as_ref().and_then(|s| {
                                s.title
                                    .rsplit_once(" - ")
                                    .map(|_| "Álbum desconocido".to_string())
                            })
                        })
                        .unwrap_or_else(|| "Sin álbum".into());
                    let artist = d
                        .song
                        .as_ref()
                        .and_then(|s| s.artist.clone())
                        .unwrap_or_default();
                    let key = format!("{}\0{}", name.to_lowercase(), artist.to_lowercase());
                    let row = groups.entry(key).or_insert_with(|| DownloadRow {
                        label: if artist.is_empty() {
                            name.clone()
                        } else {
                            format!("{artist} — {name}")
                        },
                        state: d.state.clone(),
                        error: None,
                        download_id: None,
                        ids: Vec::new(),
                    });
                    row.ids.push(d.id);
                    row.state = merge_state(&row.state, &d.state);
                }
                groups.into_values().collect()
            }
            DownloadView::Artists => {
                let mut groups: BTreeMap<String, DownloadRow> = BTreeMap::new();
                for d in &self.downloads {
                    let name = d
                        .song
                        .as_ref()
                        .and_then(|s| s.artist.clone())
                        .unwrap_or_else(|| "Artista desconocido".into());
                    let key = name.to_lowercase();
                    let row = groups.entry(key).or_insert_with(|| DownloadRow {
                        label: name.clone(),
                        state: d.state.clone(),
                        error: None,
                        download_id: None,
                        ids: Vec::new(),
                    });
                    row.ids.push(d.id);
                    row.state = merge_state(&row.state, &d.state);
                }
                groups.into_values().collect()
            }
        }
    }

    pub fn selected_download_row(&self) -> Option<DownloadRow> {
        let rows = self.download_rows();
        rows.get(self.download_selection).cloned()
    }
}

fn merge_state(current: &str, next: &str) -> String {
    let rank = |s: &str| match s {
        "running" => 0,
        "queued" => 1,
        "paused" => 2,
        "failed" => 3,
        "complete" => 4,
        _ => 5,
    };
    if rank(next) < rank(current) {
        next.into()
    } else {
        current.into()
    }
}

pub(super) fn local_entry(track: &TrackSummary) -> QueueEntry {
    QueueEntry {
        title: track.title.clone(),
        artists: track.artists.clone(),
        path: track.path.clone().into(),
        duration_secs: track.duration_secs,
        is_streaming: false,
    }
}

impl DownloadDraft {
    pub fn text_mut(&mut self) -> &mut String {
        match self {
            Self::Url(text) => text,
            Self::Name { name, .. } => name,
        }
    }
}

impl Browse {
    pub fn label(self) -> &'static str {
        match self {
            Self::Tracks => "Biblioteca",
            Self::Artists => "Artistas",
            Self::Albums => "Álbumes",
        }
    }

    fn values(self, track: &TrackSummary) -> &[String] {
        match self {
            Self::Tracks => &[],
            Self::Artists => &track.artists,
            Self::Albums => track.album.as_slice(),
        }
    }
}

#[derive(Default)]
pub(super) struct State {
    pub theme: Theme,
    pub overlay: Option<Overlay>,
    pub tracks: Vec<TrackSummary>,
    pub visible: Vec<usize>,
    pub selected: Option<usize>,
    pub filter: String,
    pub draft: Option<String>,
    pub search: Option<Search>,
    pub recommendations: Option<Search>,
    pub refresh_recommendations: bool,
    pub covers: HashMap<String, Option<Cover>>,
    pub native_covers: bool,
    pub cover_size: CoverSize,
    pub download_confirmation: Option<InnertubeTrack>,
    pub delete_confirmation: Option<(i64, String)>,
    pub details: Option<TrackDetail>,
    pub details_offset: u16,
    pub message: String,
    pub browse: Browse,
    pub groups: Vec<(String, String)>,
    pub group: usize,
    pub group_focused: bool,
    pub playback: Snapshot,
    pub system_volume: Option<super::system_volume::Volume>,
    pub queue_open: bool,
    pub queue_selection: usize,
    pub downloads_open: bool,
    pub downloads: Vec<Download>,
    pub download_selection: usize,
    pub download_view: DownloadView,
    pub download_draft: Option<DownloadDraft>,
    pub settings_open: bool,
    pub settings: Vec<(String, String)>,
    pub artist_profile: Option<ArtistProfileState>,
    pub album_view: Option<AlbumViewState>,
    pub info_panel: Option<InfoPanel>,
    pub language: Language,
}

impl InfoPanel {
    pub fn from_track(track: &InnertubeTrack, lang: super::i18n::Language) -> Self {
        use super::i18n::tr;
        let mut lines = vec![
            (tr(lang, "Título", "Title").into(), track.title.clone()),
            (
                tr(lang, "Artistas", "Artists").into(),
                if track.artists.is_empty() {
                    "-".into()
                } else {
                    track.artists.join(", ")
                },
            ),
        ];
        if let Some(album) = &track.album {
            lines.push((tr(lang, "Álbum", "Album").into(), album.clone()));
        }
        if let Some(secs) = track.duration_secs {
            lines.push((
                tr(lang, "Duración", "Duration").into(),
                format!("{}:{:02}", secs / 60, secs % 60),
            ));
        }
        lines.push((
            tr(lang, "Video ID", "Video ID").into(),
            track.video_id.clone(),
        ));
        lines.push((tr(lang, "URL", "URL").into(), track.url.clone()));
        Self {
            title: track.title.clone(),
            lines,
            thumbnail: track.thumbnail.clone(),
            lyrics: None,
            lyrics_loading: false,
            lyrics_track: Some(track.clone()),
            offset: 0,
        }
    }
}

impl State {
    pub fn tr(&self, es: &'static str, en: &'static str) -> &'static str {
        super::i18n::tr(self.language, es, en)
    }

    pub fn palette(&self) -> Palette {
        match self.overlay {
            Some(Overlay::Themes(index)) => Theme::ALL[index],
            _ => self.theme,
        }
        .palette()
    }

    pub fn show_page(&mut self, page: Page) {
        self.overlay = None;
        self.details = None;
        self.draft = None;
        self.download_draft = None;
        self.download_confirmation = None;
        self.delete_confirmation = None;
        self.artist_profile = None;
        self.album_view = None;
        self.info_panel = None;
        if page == Page::Search {
            self.edit_search();
            return;
        }
        self.search = None;
        match page {
            Page::Library(mode) => {
                self.recommendations = None;
                self.set_browse(mode);
            }
            page => {
                if page == Page::Recommendations && self.recommendations.is_none() {
                    self.recommendations =
                        Some(Search::Pending(super::recommendations::TITLE.into()));
                    self.refresh_recommendations = true;
                }
                self.queue_open = matches!(page, Page::Queue);
                self.downloads_open = matches!(page, Page::Downloads);
                self.settings_open = matches!(page, Page::Settings);
            }
        }
    }

    pub fn open_artist(&mut self, artist: ArtistRef) {
        self.artist_profile = Some(ArtistProfileState::Loading(artist));
        self.album_view = None;
        self.message.clear();
    }

    pub fn open_album(&mut self, album: Album) {
        self.album_view = Some(AlbumViewState::Loading(album));
        self.message.clear();
    }

    pub fn selected_artist_ref(&self) -> Option<ArtistRef> {
        let track = self.online_list()?.selected_track()?;
        track.artist_refs.first().cloned().or_else(|| {
            let name = track.artists.first()?.trim();
            (!name.is_empty()).then(|| ArtistRef {
                id: String::new(),
                name: name.into(),
            })
        })
    }

    pub fn artist_ready(&self) -> Option<&ArtistProfile> {
        match self.artist_profile.as_ref()? {
            ArtistProfileState::Ready { profile, .. } => Some(profile),
            _ => None,
        }
    }

    pub fn artist_ready_mut(&mut self) -> Option<&mut ArtistProfileState> {
        match self.artist_profile.as_mut()? {
            ready @ ArtistProfileState::Ready { .. } => Some(ready),
            _ => None,
        }
    }

    pub fn invalidate_recommendations(&mut self) {
        if self.recommendations.is_some() {
            self.recommendations = Some(Search::Pending(super::recommendations::TITLE.into()));
            self.refresh_recommendations = true;
        }
    }

    pub fn update_recommendations(&mut self, result: Result<Vec<InnertubeTrack>, DomainError>) {
        self.recommendations = Some(Search::Complete {
            query: super::recommendations::TITLE.into(),
            result,
            selected: 0,
            loading: false,
        });
    }

    pub fn showing_recommendations(&self) -> bool {
        self.search.is_none()
            && self.recommendations.is_some()
            && !self.settings_open
            && !self.downloads_open
            && !self.queue_open
    }

    pub fn online_list(&self) -> Option<&Search> {
        if self.showing_recommendations() {
            self.recommendations.as_ref()
        } else {
            self.search.as_ref()
        }
    }

    pub fn online_list_mut(&mut self) -> Option<&mut Search> {
        if self.showing_recommendations() {
            self.recommendations.as_mut()
        } else {
            self.search.as_mut()
        }
    }

    pub fn edit_search(&mut self) {
        self.overlay = None;
        let query = match self.search.take() {
            None => String::new(),
            Some(
                Search::Editing(query) | Search::Pending(query) | Search::Complete { query, .. },
            ) => query,
        };
        self.search = Some(Search::Editing(query));
        self.message.clear();
    }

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
        self.rebuild_groups();
        self.apply_filter(selected_id.as_deref());
    }

    pub fn set_browse(&mut self, mode: Browse) {
        self.queue_open = false;
        self.downloads_open = false;
        self.settings_open = false;
        self.browse = mode;
        self.group = 0;
        self.groups.clear();
        self.group_focused = mode != Browse::Tracks;
        self.rebuild_groups();
        self.refilter();
    }

    pub fn update_playback(&mut self, playback: Snapshot) {
        self.queue_selection = self
            .queue_selection
            .min(playback.queue.len().saturating_sub(1));
        self.playback = playback;
    }

    fn rebuild_groups(&mut self) {
        let previous = self
            .group
            .checked_sub(1)
            .and_then(|index| self.groups.get(index))
            .map(|(key, _)| key.clone());
        let mut groups = BTreeMap::new();
        for value in self
            .tracks
            .iter()
            .flat_map(|track| self.browse.values(track))
        {
            if let Some(key) = normalize_text(value) {
                groups.entry(key).or_insert_with(|| value.clone());
            }
        }
        self.groups = groups.into_iter().collect();
        self.group = previous
            .and_then(|key| {
                self.groups
                    .iter()
                    .position(|(candidate, _)| *candidate == key)
            })
            .map_or(0, |index| index + 1);
    }

    fn apply_filter(&mut self, selected_id: Option<&str>) {
        let query = normalize_text(&self.filter).unwrap_or_default();
        let group_key = self
            .group
            .checked_sub(1)
            .and_then(|index| self.groups.get(index))
            .map(|(key, _)| key.as_str());
        self.visible = self
            .tracks
            .iter()
            .enumerate()
            .filter_map(|(index, track)| {
                if let Some(key) = group_key
                    && !self
                        .browse
                        .values(track)
                        .iter()
                        .any(|value| normalize_text(value).as_deref() == Some(key))
                {
                    return None;
                }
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
        if self.group_focused {
            let next = self
                .group
                .saturating_add_signed(delta)
                .min(self.groups.len());
            if next != self.group {
                self.group = next;
                self.refilter();
            }
            return;
        }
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
    fn grouped_navigation_composes_with_search_and_keeps_group_on_refresh() {
        let mut state = State::default();
        let mut other = track("b", "Otra", "Beto");
        other.album = Some("Segundo".into());
        let tracks = vec![track("a", "Canción", "Ana"), other];
        state.replace_tracks(tracks.clone());
        state.set_browse(Browse::Artists);
        state.move_selection(2);
        assert_eq!(state.selected_track().unwrap().id, "b");
        state.replace_tracks(tracks);
        assert_eq!(state.groups[state.group - 1].1, "Beto");
        state.filter = "canción".into();
        state.refilter();
        assert!(state.selected_track().is_none());
        state.set_browse(Browse::Albums);
        let album = state
            .groups
            .iter()
            .position(|(_, name)| name == "Álbum")
            .unwrap();
        state.move_selection((album + 1) as isize);
        assert_eq!(state.selected_track().unwrap().id, "a");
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
