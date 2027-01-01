mod audio;
mod autoplay;
mod graphics;
mod i18n;
mod mouse;
mod recommendations;
mod state;
mod system_volume;
mod theme;
mod views;

use std::{
    ffi::OsStr,
    io::{self, Stdout},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    },
    time::Duration,
};

use crossterm::{
    cursor::Show,
    event::{
        DisableMouseCapture, EnableMouseCapture, Event, EventStream, KeyCode, KeyEvent,
        KeyEventKind, KeyModifiers, MediaKeyCode,
    },
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use futures_util::StreamExt;
use nixomusic_app::{
    playback::Control,
    usecases::{
        info::get_track_info,
        list::list_tracks,
        scan::{ScanOptions, ScanUseCase},
    },
};
use nixomusic_catalog::{
    CatalogDb, ScanStats, TrackDetail, TrackFilter, TrackSummary,
    downloads::{Download, DownloadIndex},
};
use nixomusic_core::{DomainError, queue::QueueEntry};
use nixomusic_io::{
    Config, LocalFileMetadataProvider,
    innertube::{Cover, Innertube, InnertubeTrack, load_cover},
};
use ratatui::{Terminal, backend::CrosstermBackend};
use tokio::task::{JoinHandle, spawn_blocking};

use state::{
    AlbumViewState, ArtistPane, ArtistProfileState, Browse, DownloadDraft, Overlay, Page, Search,
    State, local_entry, online_entry,
};
use theme::Theme;

pub(crate) fn should_launch(stdin: bool, stdout: bool, no_color: Option<&OsStr>) -> bool {
    stdin && stdout && no_color != Some(OsStr::new("1"))
}

struct Screen {
    #[cfg(unix)]
    enhanced_keys: bool,
}

impl Screen {
    fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        let mut screen = Self {
            #[cfg(unix)]
            enhanced_keys: false,
        };
        execute!(io::stdout(), EnterAlternateScreen, EnableMouseCapture)?;
        #[cfg(unix)]
        if has_media_key_protocol() {
            use crossterm::event::{KeyboardEnhancementFlags, PushKeyboardEnhancementFlags};
            screen.enhanced_keys = execute!(
                io::stdout(),
                PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
            )
            .is_ok();
        }
        Ok(screen)
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        #[cfg(unix)]
        if self.enhanced_keys {
            let _ = execute!(io::stdout(), crossterm::event::PopKeyboardEnhancementFlags);
        }
        let _ = disable_raw_mode();
        let _ = execute!(
            io::stdout(),
            DisableMouseCapture,
            LeaveAlternateScreen,
            Show
        );
    }
}

#[cfg(unix)]
fn has_media_key_protocol() -> bool {
    let term = std::env::var("TERM").unwrap_or_default();
    term.starts_with("xterm-kitty")
        || term.starts_with("xterm-ghostty")
        || term.starts_with("foot")
        || matches!(
            std::env::var("TERM_PROGRAM").as_deref(),
            Ok("WezTerm" | "ghostty")
        )
}

#[derive(Default)]
struct ScanProgress {
    cancelled: AtomicBool,
    done: AtomicUsize,
    total: AtomicUsize,
}

enum ResultView {
    Library(Vec<TrackSummary>, Option<ScanStats>),
    Details(Option<Box<TrackDetail>>),
    Downloads(Vec<Download>, Option<&'static str>),
    SongQueued(i64, Vec<Download>),
    SongsQueued(usize, Vec<Download>),
    Artist(
        nixomusic_io::innertube::ArtistRef,
        Result<nixomusic_io::innertube::ArtistProfile, DomainError>,
    ),
}

enum SearchUpdate {
    Page(Vec<InnertubeTrack>),
    Done(Result<(), DomainError>),
}

const SEARCH_LIMIT: u8 = 100;

type Job = JoinHandle<Result<ResultView, DomainError>>;

struct ActiveDownload {
    id: i64,
    cancelled: Arc<AtomicBool>,
    receiver: tokio::sync::oneshot::Receiver<Result<Download, DomainError>>,
}

fn load(db: &CatalogDb) -> Result<Vec<TrackSummary>, DomainError> {
    list_tracks(db, &TrackFilter::default())
}

pub(crate) async fn run(
    config_path: Option<PathBuf>,
    data_dir: Option<PathBuf>,
) -> Result<(), DomainError> {
    let (config, db, data_root, theme, language) = spawn_blocking(move || {
        let config = Config::load(config_path.as_deref())?;
        let data_root = config.data_directory(data_dir.as_deref())?;
        let db = CatalogDb::open(&data_root.join("catalog.db"))?;
        let theme = Theme::load(&data_root);
        let language = i18n::Language::load(&data_root);
        Ok::<_, DomainError>((Arc::new(config), Arc::new(db), data_root, theme, language))
    })
    .await
    .map_err(ui_error)??;
    let screen = Screen::enter().map_err(ui_error)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout())).map_err(ui_error)?;
    let result = event_loop(&mut terminal, config, db, data_root, theme, language).await;
    drop(terminal);
    drop(screen);
    result
}

async fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    config: Arc<Config>,
    db: Arc<CatalogDb>,
    data_root: PathBuf,
    theme: Theme,
    language: i18n::Language,
) -> Result<(), DomainError> {
    let download_root = data_root.join("downloads");
    let mut graphics = graphics::Graphics::detect();
    let mut state = State {
        theme,
        language,
        native_covers: graphics.is_some(),
        message: i18n::tr(language, "Cargando catálogo…", "Loading catalog…").into(),
        settings: vec![
            ("Catálogo".into(), db.path().display().to_string()),
            ("Descargas".into(), download_root.display().to_string()),
            (
                "Duración mínima".into(),
                format!("{} s", config.min_duration_secs),
            ),
            (
                "Carpetas incluidas".into(),
                config
                    .included_paths
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            (
                "Carpetas excluidas".into(),
                config
                    .excluded_paths
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            (
                "Descargador externo".into(),
                config
                    .external_downloader
                    .as_ref()
                    .map_or("Sin configurar".into(), |p| p.display().to_string()),
            ),
            (
                "Clave YouTube".into(),
                if std::env::var_os("NIXOMUSIC_YOUTUBE_API_KEY")
                    .is_some_and(|value| !value.is_empty())
                {
                    "Configurada"
                } else {
                    "Sin configurar"
                }
                .into(),
            ),
        ],
        ..State::default()
    };
    state.show_page(Page::Recommendations);
    let initial_db = Arc::clone(&db);
    let mut job: Option<Job> = Some(spawn_blocking(move || {
        Ok(ResultView::Library(load(&initial_db)?, None))
    }));
    let mut search_job: Option<tokio::sync::mpsc::UnboundedReceiver<SearchUpdate>> = None;
    let mut recommendations_job = None::<JoinHandle<Result<Vec<InnertubeTrack>, DomainError>>>;
    let mut cover_job: Option<JoinHandle<(String, Option<Cover>)>> = None;
    let mut autoplay_job: Option<(u64, JoinHandle<Vec<QueueEntry>>)> = None;
    let mut lyrics_job: Option<(
        String,
        JoinHandle<(String, Result<Option<String>, DomainError>)>,
    )> = None;
    let mut handled_autoplay = None;
    let mut album_job: Option<(
        String,
        tokio::task::JoinHandle<(
            nixomusic_io::innertube::Album,
            Result<Vec<nixomusic_io::innertube::InnertubeTrack>, DomainError>,
        )>,
    )> = None;
    let mut artist_job: Option<(
        String,
        JoinHandle<(
            nixomusic_io::innertube::ArtistRef,
            Result<nixomusic_io::innertube::ArtistProfile, DomainError>,
        )>,
    )> = None;
    let mut progress: Option<Arc<ScanProgress>> = None;
    let mut events = EventStream::new();
    let mut tick = tokio::time::interval(Duration::from_millis(60));
    let mut audio = audio::AudioWorker::start().map_err(ui_error)?;
    let mut audio_connected = true;
    let mut started_download: Option<ActiveDownload> = None;
    let mut refresh_downloads = tokio::time::interval(Duration::from_millis(500));
    let mut dirty = true;
    let mut mouse = mouse::Mouse::default();
    let result = loop {
        if artist_job.is_none() {
            if let Some(ArtistProfileState::Loading(artist)) = &state.artist_profile {
                let artist = artist.clone();
                let id = artist.id.clone();
                artist_job = Some((
                    id,
                    spawn_blocking(move || {
                        let result =
                            Innertube::new().and_then(|client| client.artist_profile(&artist));
                        (artist, result)
                    }),
                ));
            }
        }
        if album_job.is_none() {
            if let Some(state::AlbumViewState::Loading(album)) = &state.album_view {
                let album = album.clone();
                let id = album.id.clone();
                album_job = Some((
                    id,
                    spawn_blocking(move || {
                        let result = Innertube::new().and_then(|client| client.album_songs(&album));
                        (album, result)
                    }),
                ));
            }
        }
        if lyrics_job.is_none() {
            let need = state.info_panel.as_ref().and_then(|p| {
                if p.lyrics.is_none() && !p.lyrics_loading {
                    p.lyrics_track.as_ref().map(|t| t.video_id.clone())
                } else {
                    None
                }
            });
            if let Some(video_id) = need {
                if let Some(panel) = state.info_panel.as_mut() {
                    panel.lyrics_loading = true;
                }
                let vid = video_id.clone();
                lyrics_job = Some((
                    video_id,
                    spawn_blocking(move || {
                        let res =
                            nixomusic_io::innertube::Innertube::new().and_then(|c| c.lyrics(&vid));
                        (vid, res)
                    }),
                ));
            }
        }
        if let Some(request) = state.playback.autoplay_request
            && handled_autoplay != Some(request)
            && let Some(seed) = state
                .playback
                .current
                .and_then(|index| state.playback.queue.get(index))
        {
            if !seed.is_streaming {
                handled_autoplay = Some(request);
                let entries = autoplay::local(&state.tracks, seed, &state.playback.queue);
                if entries.is_empty() {
                    state.message = "No hay más canciones locales para continuar.".into();
                }
                audio.send(Control::FillAutoplay { request, entries });
                dirty = true;
            } else if autoplay_job.is_none() {
                handled_autoplay = Some(request);
                let seed = seed.clone();
                let queue = Arc::clone(&state.playback.queue);
                autoplay_job = Some((
                    request,
                    spawn_blocking(move || autoplay::online(&seed, &queue)),
                ));
            }
        }
        if recommendations_job.is_none()
            && state.refresh_recommendations
            && state.showing_recommendations()
        {
            state.refresh_recommendations = false;
            let root = download_root.clone();
            recommendations_job = Some(spawn_blocking(move || recommendations::load(&root)));
        }
        if !state.search.as_ref().is_some_and(Search::receiving) {
            search_job = None;
        }
        if job.as_ref().is_some_and(JoinHandle::is_finished) {
            let completed = job.take().unwrap().await;
            progress = None;
            match completed.map_err(ui_error).and_then(|result| result) {
                Ok(ResultView::Library(tracks, stats)) => {
                    state.replace_tracks(tracks);
                    state.message = match stats {
                        Some(stats) => format!(
                            "{} nuevas · {} actualizadas · {} errores",
                            stats.inserted,
                            stats.updated,
                            stats.errors.len()
                        ),
                        None => String::new(),
                    };
                }
                Ok(ResultView::Details(Some(detail)))
                    if !state.queue_open
                        && !state.downloads_open
                        && !state.settings_open
                        && state.search.is_none()
                        && state
                            .selected_track()
                            .is_some_and(|track| track.id == detail.summary.id) =>
                {
                    state.details = Some(*detail);
                    state.details_offset = 0;
                    state.message.clear();
                }
                Ok(ResultView::Details(Some(_))) => {}
                Ok(ResultView::Details(None)) => {
                    state.message = "La pista ya no está en el catálogo.".into()
                }
                Ok(ResultView::Downloads(downloads, message)) => {
                    if let Some(message) = message {
                        state.message = message.into();
                        state.invalidate_recommendations();
                    }
                    state.download_selection = state
                        .download_selection
                        .min(downloads.len().saturating_sub(1));
                    state.downloads = downloads;
                }
                Ok(ResultView::SongQueued(id, downloads)) => {
                    state.download_selection =
                        downloads.iter().position(|item| item.id == id).unwrap_or(0);
                    state.downloads = downloads;
                    state.message = "MP3 en cola · 2. Descargas".into();
                    if started_download.is_none() {
                        match start_download(download_root.clone(), id) {
                            Ok(active) => {
                                state.message = "Descargando MP3… · 2. Descargas".into();
                                started_download = Some(active);
                            }
                            Err(error) => state.message = ui_error(error).to_string(),
                        }
                    }
                }
                Ok(ResultView::SongsQueued(count, downloads)) => {
                    state.downloads = downloads;
                    state.message = if count == 0 {
                        "No había canciones nuevas para descargar.".into()
                    } else {
                        format!("{count} canciones en cola · 2. Descargas")
                    };
                    state.invalidate_recommendations();
                    if started_download.is_none() {
                        if let Some(id) = state
                            .downloads
                            .iter()
                            .find(|d| d.state == "queued" || d.state == "paused")
                            .map(|d| d.id)
                        {
                            match start_download(download_root.clone(), id) {
                                Ok(active) => {
                                    if count > 0 {
                                        state.message = format!(
                                            "Descargando {count} canciones… · 2. Descargas"
                                        );
                                    }
                                    started_download = Some(active);
                                }
                                Err(error) => state.message = ui_error(error).to_string(),
                            }
                        }
                    }
                }
                Ok(ResultView::Artist(requested, result)) => {
                    let same = state.artist_profile.as_ref().is_some_and(|p| {
                        p.artist().id == requested.id || p.artist().name == requested.name
                    });
                    if same {
                        state.artist_profile = Some(match result {
                            Ok(profile) => ArtistProfileState::Ready {
                                profile,
                                pane: ArtistPane::Songs,
                                song: 0,
                                album: 0,
                            },
                            Err(error) => ArtistProfileState::Failed {
                                artist: requested,
                                error,
                            },
                        });
                    }
                }
                Err(error) => state.message = error.to_string(),
            }
            dirty = true;
        }
        if artist_job
            .as_ref()
            .is_some_and(|(_, handle)| handle.is_finished())
        {
            let (_, handle) = artist_job.take().unwrap();
            match handle.await {
                Ok((artist, result)) => {
                    let same = state.artist_profile.as_ref().is_some_and(|p| {
                        p.artist().id == artist.id || p.artist().name == artist.name
                    });
                    if same {
                        state.artist_profile = Some(match result {
                            Ok(profile) => ArtistProfileState::Ready {
                                profile,
                                pane: ArtistPane::Songs,
                                song: 0,
                                album: 0,
                            },
                            Err(error) => ArtistProfileState::Failed { artist, error },
                        });
                        dirty = true;
                    }
                }
                Err(error) => {
                    state.message = ui_error(error).to_string();
                    dirty = true;
                }
            }
        }
        if lyrics_job
            .as_ref()
            .is_some_and(|(_, handle)| handle.is_finished())
        {
            let (video_id, handle) = lyrics_job.take().unwrap();
            let no_lyrics = state
                .tr("No hay letra disponible.", "No lyrics available.")
                .to_string();
            if let Some(panel) = state.info_panel.as_mut() {
                if panel
                    .lyrics_track
                    .as_ref()
                    .is_some_and(|t| t.video_id == video_id)
                {
                    panel.lyrics_loading = false;
                    panel.lyrics = Some(match handle.await {
                        Ok((_, Ok(Some(text)))) => Ok(text),
                        Ok((_, Ok(None))) => Err(no_lyrics),
                        Ok((_, Err(e))) => Err(e.to_string()),
                        Err(e) => Err(e.to_string()),
                    });
                    dirty = true;
                }
            }
        }
        if album_job
            .as_ref()
            .is_some_and(|(_, handle)| handle.is_finished())
        {
            let (_, handle) = album_job.take().unwrap();
            match handle.await {
                Ok((album, result)) => {
                    let same = state
                        .album_view
                        .as_ref()
                        .is_some_and(|v| v.album().id == album.id);
                    if same {
                        state.album_view = Some(match result {
                            Ok(tracks) => state::AlbumViewState::Ready {
                                album,
                                tracks,
                                selected: 0,
                            },
                            Err(error) => state::AlbumViewState::Failed { album, error },
                        });
                        dirty = true;
                    }
                }
                Err(error) => {
                    state.message = ui_error(error).to_string();
                    dirty = true;
                }
            }
        }
        if cover_job.is_none() {
            let wanted = state
                .online_list()
                .and_then(Search::selected_track)
                .and_then(|track| track.thumbnail.clone())
                .or_else(|| match &state.album_view {
                    Some(state::AlbumViewState::Ready { album, .. }) => album.thumbnail.clone(),
                    Some(state::AlbumViewState::Loading(album)) => album.thumbnail.clone(),
                    _ => None,
                })
                .or_else(|| state.info_panel.as_ref().and_then(|p| p.thumbnail.clone()));
            if let Some(url) = wanted.filter(|url| !state.covers.contains_key(url)) {
                let native = state.native_covers;
                cover_job = Some(spawn_blocking(move || {
                    let cover = load_cover(&url, native);
                    (url, cover)
                }));
            }
        }
        if let Some(active) = &mut started_download {
            match active.receiver.try_recv() {
                Ok(result) => {
                    if result.as_ref().is_ok_and(|entry| entry.state == "complete") {
                        state.invalidate_recommendations();
                    }
                    state.message = match result {
                        Ok(download) => format!("Descarga {}: {}", download.id, download.state),
                        Err(error) => error.to_string(),
                    };
                    started_download = None;
                    dirty = true;
                }
                Err(tokio::sync::oneshot::error::TryRecvError::Closed) => {
                    started_download = None;
                    state.message = "El proceso de descarga se cerró.".into();
                    dirty = true;
                }
                Err(tokio::sync::oneshot::error::TryRecvError::Empty) => {}
            }
        }
        if dirty {
            let counts = progress
                .as_ref()
                .map(|p| (p.done.load(Relaxed), p.total.load(Relaxed)));
            if let Err(error) =
                terminal.draw(|frame| mouse.hits = views::draw(frame, &state, counts))
            {
                break Err(ui_error(error));
            }
            if let Some(graphics) = &mut graphics
                && let Err(error) = graphics.sync(mouse.hits.inline_cover.as_ref())
            {
                break Err(ui_error(error));
            }
            dirty = false;
        }
        let event = tokio::select! {
            event = events.next() => event,
            update = async { search_job.as_mut().unwrap().recv().await }, if search_job.is_some() => {
                match update {
                    Some(SearchUpdate::Page(page)) => accept_search_page(&mut state, page),
                    finish => {
                        search_job = None;
                        let result = match finish {
                            Some(SearchUpdate::Done(result)) => result,
                            _ => Err(ui_error("se cerró la búsqueda")),
                        };
                        finish_search(&mut state, result);
                    }
                }
                dirty = true;
                continue;
            }
            completed = async { recommendations_job.as_mut().unwrap().await }, if recommendations_job.is_some() => {
                recommendations_job = None;
                if state.recommendations.is_some() && !state.refresh_recommendations {
                    state.update_recommendations(completed.map_err(ui_error).and_then(|result| result));
                    dirty = true;
                }
                continue;
            }
            completed = async { cover_job.as_mut().unwrap().await }, if cover_job.is_some() => {
                cover_job = None;
                if let Ok((url, cover)) = completed {
                    let limit = if state.native_covers { 12 } else { 64 };
                    if state.covers.len() >= limit
                        && let Some(old) = state.covers.keys().next().cloned()
                    {
                        state.covers.remove(&old);
                    }
                    state.covers.insert(url, cover);
                    dirty = true;
                }
                continue;
            }
            completed = async { (&mut autoplay_job.as_mut().unwrap().1).await }, if autoplay_job.is_some() => {
                let (request, _) = autoplay_job.take().unwrap();
                if state.playback.autoplay_request == Some(request) {
                    let entries = completed.unwrap_or_default();
                    if entries.is_empty() {
                        state.message = "No se encontraron más canciones para continuar.".into();
                    }
                    audio.send(Control::FillAutoplay { request, entries });
                }
                dirty = true;
                continue;
            }
            change = audio.state.changed(), if audio_connected => {
                if change.is_ok() {
                    let now = audio.state.borrow_and_update().clone();
                    if let Some(error) = &now.playback.error {
                        state.message = error.clone();
                    } else if state.playback.error.is_some() {
                        state.message.clear();
                    }
                    state.system_volume = now.system_volume;
                    state.update_playback(now.playback);
                } else {
                    audio_connected = false;
                    state.message = "El servicio de audio no está disponible.".into();
                }
                dirty = true;
                continue;
            }
            _ = tick.tick() => {
                dirty = progress.is_some();
                continue;
            }
            _ = refresh_downloads.tick() => {
                if state.downloads_open && state.delete_confirmation.is_none() && job.is_none() {
                    job = Some(read_downloads(download_root.clone()));
                }
                continue;
            }
        };
        let Some(event) = event else {
            break Ok(());
        };
        let key = match event {
            Ok(Event::Key(key)) if key.kind != KeyEventKind::Release => {
                mouse.clear_click();
                key
            }
            Ok(Event::Mouse(event)) => match mouse.handle(&mut state, event) {
                mouse::Response::Key(KeyCode::Char(ch @ ('s' | 'S' | '1' | '2' | '4'))) => {
                    open_page(&mut state, tab_page(ch).unwrap(), &mut job, &download_root);
                    dirty = true;
                    continue;
                }
                mouse::Response::Key(KeyCode::Char('3' | '5' | 't')) => {
                    toggle_themes(&mut state);
                    dirty = true;
                    continue;
                }
                mouse::Response::Key(code) => KeyEvent::new(code, KeyModifiers::NONE),
                mouse::Response::Selected => {
                    dirty = true;
                    continue;
                }
                mouse::Response::Scroll(delta) => {
                    if let Some(Overlay::Help(offset)) = &mut state.overlay {
                        *offset = (usize::from(*offset).saturating_add_signed(delta))
                            .min(views::help_rows(state.language).len().saturating_sub(1))
                            as u16;
                    } else if state.overlay.is_none() {
                        move_in_view(&mut state, delta);
                    }
                    dirty = true;
                    continue;
                }
                mouse::Response::Ignored => continue,
            },
            Ok(Event::Resize(..)) => {
                mouse.clear_click();
                if let Some(graphics) = &mut graphics
                    && let Err(error) = graphics.clear()
                {
                    break Err(ui_error(error));
                }
                dirty = true;
                continue;
            }
            Ok(_) => continue,
            Err(error) => break Err(ui_error(error)),
        };
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            break Ok(());
        }
        dirty = true;
        if let Some(command) = function_playback(key.code) {
            if !audio.send(command) {
                state.message = "El servicio de audio no está disponible.".into();
            }
            continue;
        }
        if let KeyCode::F(number) = key.code {
            if let Some(page) = page_shortcut(number) {
                open_page(&mut state, page, &mut job, &download_root);
                continue;
            }
        }
        if matches!(key.code, KeyCode::Char('3' | 't' | '5'))
            && !matches!(state.search, Some(Search::Editing(_)))
            && state.draft.is_none()
            && state.download_draft.is_none()
        {
            toggle_themes(&mut state);
            continue;
        }
        if matches!(state.overlay, Some(Overlay::Themes(_)))
            && let KeyCode::Char(ch) = key.code
            && let Some(page) = tab_page(ch)
        {
            open_page(&mut state, page, &mut job, &download_root);
            continue;
        }
        if let Some(overlay) = &mut state.overlay {
            match (overlay, key.code) {
                (_, KeyCode::Esc | KeyCode::Backspace | KeyCode::Char('?')) => {
                    state.overlay = None;
                }
                (Overlay::Themes(index), KeyCode::Up | KeyCode::Char('k')) => {
                    *index = index.saturating_sub(1);
                }
                (Overlay::Themes(index), KeyCode::Down | KeyCode::Char('j')) => {
                    *index = (*index + 1).min(Theme::ALL.len() - 1);
                }
                (Overlay::Themes(index), KeyCode::Enter) => {
                    let theme = Theme::ALL[*index];
                    state.theme = theme;
                    state.overlay = None;
                    let root = data_root.clone();
                    state.message = match spawn_blocking(move || theme.save(&root)).await {
                        Ok(Ok(())) => format!("Tema guardado: {}", theme.name()),
                        Ok(Err(error)) => format!("Tema aplicado, no se pudo guardar: {error}"),
                        Err(error) => format!("Tema aplicado, no se pudo guardar: {error}"),
                    };
                }
                (Overlay::Help(offset), KeyCode::Up | KeyCode::Char('k')) => {
                    *offset = offset.saturating_sub(1);
                }
                (Overlay::Help(offset), KeyCode::Down | KeyCode::Char('j')) => {
                    *offset = (*offset + 1)
                        .min(views::help_rows(state.language).len().saturating_sub(1) as u16);
                }
                _ => {}
            }
            continue;
        }
        if state.download_confirmation.is_some() {
            match key.code {
                KeyCode::Esc => state.download_confirmation = None,
                KeyCode::Enter if job.is_some() => {
                    state.message = "Esperá a que termine la operación actual.".into();
                }
                KeyCode::Enter => {
                    let track = state.download_confirmation.take().unwrap();
                    let root = download_root.clone();
                    job = Some(spawn_blocking(move || {
                        let mut index = DownloadIndex::open(&root)?;
                        let ids = crate::downloads::enqueue_songs(&mut index, &[track])?;
                        let id = ids.into_iter().next().unwrap_or(0);
                        Ok(ResultView::SongQueued(id, index.list()?))
                    }));
                }
                _ => {}
            }
            continue;
        }
        if let Some((id, _)) = &state.delete_confirmation {
            match key.code {
                KeyCode::Esc => state.delete_confirmation = None,
                KeyCode::Enter if *id < 0 => {
                    state.delete_confirmation = None;
                }
                KeyCode::Enter
                    if started_download
                        .as_ref()
                        .is_some_and(|active| active.id == *id) =>
                {
                    state.delete_confirmation = None;
                    state.message = "Pausá la descarga antes de eliminarla.".into();
                }
                KeyCode::Enter if job.is_none() => {
                    let (id, _) = state.delete_confirmation.take().unwrap();
                    let root = download_root.clone();
                    state.message = "Eliminando descarga…".into();
                    job = Some(spawn_blocking(move || {
                        let index = DownloadIndex::open(&root)?;
                        crate::downloads::remove(&root, &index, id)?;
                        Ok(ResultView::Downloads(
                            index.list()?,
                            Some("Descarga eliminada."),
                        ))
                    }));
                }
                _ => {}
            }
            continue;
        }
        if let Some(draft) = &mut state.download_draft {
            match key.code {
                KeyCode::Esc => state.download_draft = None,
                KeyCode::Backspace => {
                    draft.text_mut().pop();
                }
                KeyCode::Char(ch)
                    if !ch.is_control() && !key.modifiers.contains(KeyModifiers::CONTROL) =>
                {
                    if draft.text_mut().len() < 4096 {
                        draft.text_mut().push(ch);
                    }
                }
                KeyCode::Enter => match state.download_draft.take().unwrap() {
                    DownloadDraft::Url(raw) => {
                        match nixomusic_io::downloads::validate_source(raw.trim()) {
                            Ok(url) => {
                                state.download_draft = Some(DownloadDraft::Name {
                                    url: url.to_string(),
                                    name: String::new(),
                                })
                            }
                            Err(error) => state.message = error.to_string(),
                        }
                    }
                    DownloadDraft::Name { url, name } => {
                        if job.is_some() {
                            state.download_draft = Some(DownloadDraft::Name { url, name });
                        } else if let Err(error) = nixomusic_io::downloads::validate_name(&name) {
                            state.message = error.to_string();
                        } else {
                            let root = download_root.clone();
                            job = Some(spawn_blocking(move || {
                                let index = DownloadIndex::open(&root)?;
                                index.enqueue(&name, &url)?;
                                Ok(ResultView::Downloads(index.list()?, None))
                            }));
                        }
                    }
                },
                _ => {}
            }
            continue;
        }
        if let Some(draft) = &mut state.draft {
            match key.code {
                KeyCode::Esc => state.draft = None,
                KeyCode::Enter => {
                    state.filter = state.draft.take().unwrap_or_default();
                    state.refilter();
                }
                KeyCode::Backspace => {
                    draft.pop();
                }
                KeyCode::Char(ch)
                    if !ch.is_control() && !key.modifiers.contains(KeyModifiers::CONTROL) =>
                {
                    draft.push(ch)
                }
                _ => {}
            }
            continue;
        }
        if let Some(Search::Editing(query)) = &mut state.search {
            match key.code {
                KeyCode::Esc => {
                    state.search = None;
                    state.message.clear();
                }
                KeyCode::Backspace => {
                    query.pop();
                }
                KeyCode::Char(ch)
                    if !ch.is_control()
                        && !key.modifiers.contains(KeyModifiers::CONTROL)
                        && query.chars().count() < 240 =>
                {
                    query.push(ch);
                }
                KeyCode::Enter if query.trim().is_empty() => {
                    state.message = "Escribí un artista o una canción.".into();
                }
                KeyCode::Enter if search_job.is_some() => {
                    state.message = "Esperá a que termine la consulta anterior.".into();
                }
                KeyCode::Enter => {
                    let query = query.trim().to_owned();
                    state.search = Some(Search::Pending(query.clone()));
                    state.message.clear();
                    let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
                    search_job = Some(receiver);
                    spawn_blocking(move || {
                        let result = Innertube::new().and_then(|provider| {
                            provider.search_song_pages(&query, SEARCH_LIMIT, |page| {
                                sender.send(SearchUpdate::Page(page)).is_ok()
                            })
                        });
                        let _ = sender.send(SearchUpdate::Done(result));
                    });
                }
                _ => {}
            }
            continue;
        }
        if key.code == KeyCode::Char('q') {
            break Ok(());
        }
        match key.code {
            KeyCode::Char('s' | 'S') => {
                state.edit_search();
                continue;
            }
            KeyCode::Char(ch @ ('1' | '2' | '3' | '4')) => {
                open_page(&mut state, tab_page(ch).unwrap(), &mut job, &download_root);
                continue;
            }
            KeyCode::Char('5' | 't') => {
                toggle_themes(&mut state);
                continue;
            }
            KeyCode::Char('?') => {
                state.overlay = Some(Overlay::Help(0));
                continue;
            }
            _ => {}
        }
        if state.info_panel.is_some() {
            match key.code {
                KeyCode::Esc | KeyCode::Backspace | KeyCode::Char('i') => {
                    state.info_panel = None;
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    if let Some(p) = state.info_panel.as_mut() {
                        p.offset = p.offset.saturating_sub(1);
                    }
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    if let Some(p) = state.info_panel.as_mut() {
                        p.offset = p.offset.saturating_add(1);
                    }
                }
                KeyCode::Char('y') => {
                    let no_lyrics = state
                        .tr(
                            "Letra no disponible para esta pista.",
                            "Lyrics not available for this track.",
                        )
                        .to_string();
                    if let Some(panel) = state.info_panel.as_mut() {
                        if panel.lyrics.is_none() && !panel.lyrics_loading {
                            if let Some(track) = panel.lyrics_track.clone() {
                                panel.lyrics_loading = true;
                                let video_id = track.video_id.clone();
                                lyrics_job = Some((
                                    video_id.clone(),
                                    spawn_blocking(move || {
                                        let res = nixomusic_io::innertube::Innertube::new()
                                            .and_then(|c| c.lyrics(&video_id));
                                        (video_id, res)
                                    }),
                                ));
                            } else {
                                panel.lyrics = Some(Err(no_lyrics));
                            }
                        }
                    }
                }
                _ => {}
            }
            continue;
        }
        if state.album_view.is_some() {
            if handle_album_key(&mut state, key.code, &mut job, &download_root, &audio) {
                continue;
            }
        }
        if state.artist_profile.is_some() {
            if handle_artist_key(&mut state, key.code, &mut job, &download_root, &audio) {
                continue;
            }
        }
        if let Some(command) = playback_control(&state, key.code) {
            let added = match &command {
                Control::Add(entry) => Some(format!("En cola: {}", entry.title)),
                _ => None,
            };
            if !audio.send(command) {
                state.message = "El servicio de audio no está disponible.".into();
            } else if let Some(message) = added {
                state.message = message;
            }
            continue;
        }
        if let Some(delta) = selection_delta(key.code, || {
            terminal.size().map_or(10, |size| {
                isize::try_from(size.height.saturating_sub(6).max(1)).unwrap_or(isize::MAX)
            })
        }) {
            move_in_view(&mut state, delta);
            continue;
        }
        if state.showing_recommendations() && key.code == KeyCode::Char('r') {
            state.invalidate_recommendations();
            continue;
        }
        if state.online_list().is_some() && state.artist_profile.is_none() {
            match key.code {
                KeyCode::Esc => {
                    state.search = None;
                    state.message.clear();
                }
                KeyCode::Char('d') => {
                    state.download_confirmation = state
                        .online_list()
                        .and_then(Search::selected_track)
                        .cloned();
                    state.message.clear();
                }
                KeyCode::Char('o') => {
                    if let Some(artist) = state.selected_artist_ref() {
                        state.open_artist(artist);
                    } else {
                        state.message = "Esta canción no tiene un artista disponible.".into();
                    }
                }
                KeyCode::Char('i') => {
                    if let Some(track) = state
                        .online_list()
                        .and_then(Search::selected_track)
                        .cloned()
                    {
                        state.info_panel =
                            Some(state::InfoPanel::from_track(&track, state.language));
                    }
                }
                _ => {}
            }
            continue;
        }
        if state.settings_open {
            match key.code {
                KeyCode::Char('b') => state.show_page(Page::Library(Browse::Tracks)),
                KeyCode::Char('l') | KeyCode::Enter => {
                    state.language = state.language.next();
                    let lang = state.language;
                    let root = data_root.clone();
                    state.message = match spawn_blocking(move || lang.save(&root)).await {
                        Ok(Ok(())) => {
                            format!("{}: {}", i18n::tr(lang, "Idioma", "Language"), lang.label())
                        }
                        Ok(Err(e)) => e.to_string(),
                        Err(e) => e.to_string(),
                    };
                }
                KeyCode::Esc | KeyCode::Backspace => state.settings_open = false,
                _ => {}
            }
            continue;
        }
        if state.downloads_open {
            let selected = state.selected_download_row();
            match key.code {
                KeyCode::Esc | KeyCode::Backspace => state.downloads_open = false,
                KeyCode::Tab | KeyCode::Char('v') => {
                    state.download_view = state.download_view.next();
                    state.download_selection = 0;
                    state.message = format!("Descargas: {}", state.download_view.label());
                }
                KeyCode::Char('a') => {
                    state.download_draft = Some(DownloadDraft::Url(String::new()))
                }
                KeyCode::Char('r') if started_download.is_none() => {
                    if let Some(row) = selected.as_ref() {
                        if let Some(id) = row.ids.iter().copied().find(|id| {
                            state
                                .downloads
                                .iter()
                                .any(|d| d.id == *id && d.state != "complete")
                        }) {
                            match start_download(download_root.clone(), id) {
                                Ok(active) => started_download = Some(active),
                                Err(error) => state.message = error.to_string(),
                            }
                        }
                    }
                }
                KeyCode::Char('x') if job.is_none() => {
                    if let Some(row) = selected.as_ref() {
                        let ids = row.ids.clone();
                        let root = download_root.clone();
                        job = Some(spawn_blocking(move || {
                            let index = DownloadIndex::open(&root)?;
                            for id in ids {
                                let _ = index.request_pause(id);
                            }
                            Ok(ResultView::Downloads(index.list()?, None))
                        }));
                    }
                }
                KeyCode::Delete => {
                    if let Some(row) = selected {
                        if row.ids.len() == 1 {
                            state.delete_confirmation = Some((row.ids[0], row.label));
                        } else {
                            // delete first as representative by cycling through confirm flow not ideal; store special
                            state.delete_confirmation = Some((-1, row.label));
                            state.message =
                                "Eliminá desde la vista Canciones para borrar una por una.".into();
                        }
                    }
                }
                KeyCode::Enter | KeyCode::Char('p') => {
                    if let Some(row) = selected {
                        if let Some(id) = row.download_id.or_else(|| {
                            row.ids.iter().copied().find(|id| {
                                state
                                    .downloads
                                    .iter()
                                    .any(|d| d.id == *id && d.state == "complete")
                            })
                        }) {
                            if let Some(download) = state.downloads.iter().find(|d| d.id == id) {
                                let command = play_download_entry(download, &download_root);
                                if let Some(command) = command {
                                    audio.send(command);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
            continue;
        }
        if state.queue_open {
            match key.code {
                KeyCode::Esc | KeyCode::Backspace => state.queue_open = false,
                _ => {}
            }
            continue;
        }
        if state.details.is_some() {
            match key.code {
                KeyCode::Esc | KeyCode::Backspace => state.details = None,
                _ => {}
            }
            continue;
        }
        match key.code {
            KeyCode::Left | KeyCode::Char('h') if state.browse != Browse::Tracks => {
                state.group_focused = true;
            }
            KeyCode::Right | KeyCode::Char('l') => state.group_focused = false,
            KeyCode::Enter if state.group_focused => state.group_focused = false,
            KeyCode::Char('/') => state.draft = Some(state.filter.clone()),
            KeyCode::Enter if job.is_none() => {
                if let Some(track) = state.selected_track() {
                    let id = track.id.clone();
                    let db = Arc::clone(&db);
                    state.message = "Cargando detalles…".into();
                    job = Some(spawn_blocking(move || {
                        Ok(ResultView::Details(
                            get_track_info(&*db, &id)?.map(Box::new),
                        ))
                    }));
                }
            }
            KeyCode::Char('r') if job.is_none() => {
                let counts = Arc::new(ScanProgress::default());
                progress = Some(Arc::clone(&counts));
                let config = Arc::clone(&config);
                let db = Arc::clone(&db);
                job = Some(spawn_blocking(move || {
                    let stats = ScanUseCase::new(&LocalFileMetadataProvider, &*db)
                        .run_with_progress(
                            ScanOptions {
                                roots: &[],
                                config: &config,
                                extra_excludes: &[],
                                extra_min_duration: None,
                                dry_run: false,
                            },
                            |done, total| {
                                counts.total.store(total, Relaxed);
                                counts.done.store(done, Relaxed);
                                !counts.cancelled.load(Relaxed)
                            },
                        )?;
                    Ok(ResultView::Library(load(&db)?, Some(stats)))
                }));
            }
            _ => {}
        }
    };
    if let Some(progress) = progress {
        progress.cancelled.store(true, Relaxed);
    }
    if let Some(ActiveDownload {
        id,
        cancelled,
        receiver,
    }) = started_download
    {
        cancelled.store(true, Relaxed);
        // Persistir la intención de pausa incluso si la lectura HTTPS no respondió aún.
        let _ =
            spawn_blocking(move || DownloadIndex::open(&download_root)?.request_pause(id)).await;
        let _ = tokio::time::timeout(Duration::from_secs(1), receiver).await;
    }
    result
}

fn read_downloads(root: PathBuf) -> Job {
    spawn_blocking(move || {
        Ok(ResultView::Downloads(
            DownloadIndex::open(&root)?.list()?,
            None,
        ))
    })
}

fn accept_search_page(state: &mut State, page: Vec<InnertubeTrack>) {
    match &mut state.search {
        Some(Search::Pending(query)) => {
            state.search = Some(Search::Complete {
                query: std::mem::take(query),
                result: Ok(page),
                selected: 0,
                loading: true,
            });
        }
        Some(Search::Complete {
            result: Ok(tracks),
            loading: true,
            ..
        }) => tracks.extend(page),
        _ => {}
    }
}

fn finish_search(state: &mut State, result: Result<(), DomainError>) {
    match &mut state.search {
        Some(Search::Pending(query)) => {
            state.search = Some(Search::Complete {
                query: std::mem::take(query),
                result: result.map(|()| Vec::new()),
                selected: 0,
                loading: false,
            });
        }
        Some(Search::Complete { loading, .. }) => {
            *loading = false;
            if let Err(error) = result {
                state.message = format!("Resultados parciales: {error}");
            }
        }
        _ => {}
    }
}

fn tab_page(ch: char) -> Option<Page> {
    Some(match ch {
        's' | 'S' => Page::Search,
        '1' => Page::Recommendations,
        '2' => Page::Downloads,
        '4' => Page::Settings,
        _ => return None,
    })
}

fn page_shortcut(number: u8) -> Option<Page> {
    Some(match number {
        1 => Page::Recommendations,
        2 => Page::Library(Browse::Artists),
        3 => Page::Library(Browse::Albums),
        4 => Page::Queue,
        _ => return None,
    })
}

fn open_page(
    state: &mut State,
    page: Page,
    job: &mut Option<Job>,
    download_root: &std::path::Path,
) {
    state.show_page(page);
    if page == Page::Downloads && job.is_none() {
        *job = Some(read_downloads(download_root.to_owned()));
    }
}

fn toggle_themes(state: &mut State) {
    state.overlay = Some(Overlay::Themes(match state.overlay {
        Some(Overlay::Themes(index)) => index,
        _ => state.theme.index(),
    }));
}

fn selection_delta(key: KeyCode, page: impl FnOnce() -> isize) -> Option<isize> {
    Some(match key {
        KeyCode::Up | KeyCode::Char('k') => -1,
        KeyCode::Down | KeyCode::Char('j') => 1,
        KeyCode::PageUp => -page(),
        KeyCode::PageDown => page(),
        KeyCode::Home => isize::MIN,
        KeyCode::End => isize::MAX,
        _ => return None,
    })
}

fn move_in_view(state: &mut State, delta: isize) {
    let bounded = |index: usize, len: usize| {
        index
            .saturating_add_signed(delta)
            .min(len.saturating_sub(1))
    };
    if let Some(search) = state.online_list_mut() {
        search.move_selection(delta);
    } else if state.settings_open {
        // Vista de solo lectura, sin selección.
    } else if state.downloads_open {
        state.download_selection = bounded(state.download_selection, state.downloads.len());
    } else if state.queue_open {
        state.queue_selection = bounded(state.queue_selection, state.playback.queue.len());
    } else if state.details.is_some() {
        state.details_offset =
            u16::try_from(usize::from(state.details_offset).saturating_add_signed(delta))
                .unwrap_or(u16::MAX);
    } else {
        state.move_selection(delta);
    }
}

fn function_playback(key: KeyCode) -> Option<Control> {
    Some(match key {
        KeyCode::F(7 | 9) | KeyCode::Media(MediaKeyCode::PlayPause) => Control::Toggle,
        KeyCode::F(8 | 10) | KeyCode::Media(MediaKeyCode::TrackNext) => Control::Next,
        KeyCode::F(5 | 11) | KeyCode::Media(MediaKeyCode::TrackPrevious) => Control::Previous,
        KeyCode::F(6 | 12) | KeyCode::Media(MediaKeyCode::Stop) => Control::Stop,
        KeyCode::Media(MediaKeyCode::Play) => Control::Resume,
        KeyCode::Media(MediaKeyCode::Pause) => Control::Pause,
        KeyCode::Media(MediaKeyCode::RaiseVolume) => Control::Volume(5),
        KeyCode::Media(MediaKeyCode::LowerVolume) => Control::Volume(-5),
        KeyCode::Media(MediaKeyCode::MuteVolume) => Control::ToggleMute,
        _ => return None,
    })
}

fn start_download(root: PathBuf, id: i64) -> std::io::Result<ActiveDownload> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let cancelled = Arc::new(AtomicBool::new(false));
    let stop = Arc::clone(&cancelled);
    std::thread::Builder::new()
        .name("nixomusic-download".into())
        .spawn(move || {
            let result = DownloadIndex::open(&root).and_then(|index| {
                crate::downloads::resume_until(&root, &index, id, || stop.load(Relaxed))
            });
            let _ = sender.send(result);
        })?;
    Ok(ActiveDownload {
        id,
        cancelled,
        receiver,
    })
}

fn play_download_entry(selected: &Download, root: &std::path::Path) -> Option<Control> {
    if selected.state != "complete" {
        return None;
    }
    Some(Control::PlayList {
        selected: 0,
        entries: vec![QueueEntry {
            is_streaming: false,
            title: crate::downloads::display_name(selected).into(),
            artists: selected
                .song
                .as_ref()
                .and_then(|song| song.artist.as_deref())
                .map(|artist| artist.split(", ").map(str::to_owned).collect())
                .unwrap_or_default(),
            path: crate::downloads::destination(root, selected),
            duration_secs: 0,
        }],
    })
}

fn play_download(state: &State, root: &std::path::Path) -> Option<Control> {
    let selected = state.downloads.get(state.download_selection)?;
    if selected.state != "complete" {
        return None;
    }
    let as_entry = |download: &Download| QueueEntry {
        is_streaming: false,
        title: crate::downloads::display_name(download).into(),
        artists: download
            .song
            .as_ref()
            .and_then(|song| song.artist.as_deref())
            .map(|artist| artist.split(", ").map(str::to_owned).collect())
            .unwrap_or_default(),
        path: crate::downloads::destination(root, download),
        duration_secs: 0,
    };
    let completed = state
        .downloads
        .iter()
        .filter(|download| download.state == "complete");
    Some(Control::PlayList {
        selected: completed
            .clone()
            .position(|download| download.id == selected.id)?,
        entries: completed.map(as_entry).collect(),
    })
}

fn playback_control(state: &State, key: KeyCode) -> Option<Control> {
    match key {
        KeyCode::Char(' ') => Some(Control::Toggle),
        KeyCode::Char('n') => Some(Control::Next),
        KeyCode::Char('N') => Some(Control::Previous),
        KeyCode::Char('X') => Some(Control::Stop),
        KeyCode::Char('m') => Some(Control::CycleMode),
        KeyCode::Char('z') => Some(Control::ToggleShuffle),
        KeyCode::Char('+') | KeyCode::Char('.') => Some(Control::Volume(5)),
        KeyCode::Char('-') => Some(Control::Volume(-5)),
        _ if state.online_list().is_some() => match key {
            KeyCode::Char('a') => Some(Control::Add(state.online_list()?.selected_entry()?)),
            KeyCode::Enter | KeyCode::Char('p') => {
                let results = state.online_list()?;
                let tracks = results.tracks()?;
                (!tracks.is_empty()).then(|| Control::PlayList {
                    entries: tracks.iter().map(online_entry).collect(),
                    selected: results.index(),
                })
            }
            _ => None,
        },
        _ if state.queue_open => match key {
            KeyCode::Delete | KeyCode::Char('d') => Some(Control::Remove(state.queue_selection)),
            KeyCode::Enter | KeyCode::Char('p') => Some(Control::Select(state.queue_selection)),
            _ => None,
        },
        KeyCode::Char(key @ ('a' | 'p'))
            if !state.downloads_open
                && !state.settings_open
                && (!state.group_focused || state.details.is_some()) =>
        {
            let track = state
                .details
                .as_ref()
                .map(|data| &data.summary)
                .or_else(|| state.selected_track())?;
            Some(if key == 'a' {
                Control::Add(local_entry(track))
            } else {
                let entries = state.visible.iter().map(|&index| &state.tracks[index]);
                let selected = entries.clone().position(|item| item.id == track.id);
                if let Some(selected) = selected {
                    Control::PlayList {
                        entries: entries.map(local_entry).collect(),
                        selected,
                    }
                } else {
                    Control::Play(local_entry(track))
                }
            })
        }
        _ => None,
    }
}

fn handle_album_key(
    state: &mut State,
    key: KeyCode,
    job: &mut Option<Job>,
    download_root: &std::path::Path,
    audio: &audio::AudioWorker,
) -> bool {
    let Some(view) = state.album_view.as_mut() else {
        return false;
    };
    match key {
        KeyCode::Esc | KeyCode::Backspace => {
            state.album_view = None;
            true
        }
        KeyCode::Up | KeyCode::Char('k') => {
            if let AlbumViewState::Ready {
                tracks, selected, ..
            } = view
            {
                if !tracks.is_empty() {
                    *selected = selected.saturating_sub(1);
                }
            }
            true
        }
        KeyCode::Down | KeyCode::Char('j') => {
            if let AlbumViewState::Ready {
                tracks, selected, ..
            } = view
            {
                if !tracks.is_empty() {
                    *selected = (*selected + 1).min(tracks.len() - 1);
                }
            }
            true
        }
        KeyCode::Enter | KeyCode::Char('p') => {
            if let AlbumViewState::Ready {
                tracks, selected, ..
            } = view
            {
                if let Some(track) = tracks.get(*selected) {
                    let _ = audio.send(Control::PlayList {
                        entries: tracks.iter().map(online_entry).collect(),
                        selected: *selected,
                    });
                    state.message = format!("Reproduciendo: {}", track.title);
                }
            }
            true
        }
        KeyCode::Char('a') => {
            if let AlbumViewState::Ready {
                tracks, selected, ..
            } = view
            {
                if let Some(track) = tracks.get(*selected) {
                    let _ = audio.send(Control::Add(online_entry(track)));
                    state.message = format!("En cola: {}", track.title);
                }
            }
            true
        }
        KeyCode::Char('d') => {
            if job.is_some() {
                state.message = "Ya hay una operación en curso.".into();
                return true;
            }
            let Some(AlbumViewState::Ready {
                tracks, selected, ..
            }) = state.album_view.as_ref()
            else {
                return true;
            };
            if let Some(track) = tracks.get(*selected).cloned() {
                let root = download_root.to_path_buf();
                *job = Some(spawn_blocking(move || {
                    let mut index = DownloadIndex::open(&root)?;
                    let ids = crate::downloads::enqueue_songs(&mut index, &[track])?;
                    Ok(ResultView::SongsQueued(ids.len(), index.list()?))
                }));
            }
            true
        }
        KeyCode::Char('D') => {
            if job.is_some() {
                state.message = "Ya hay una operación en curso.".into();
                return true;
            }
            let Some(AlbumViewState::Ready { tracks, .. }) = state.album_view.as_ref() else {
                return true;
            };
            let tracks = tracks.clone();
            let root = download_root.to_path_buf();
            *job = Some(spawn_blocking(move || {
                let mut index = DownloadIndex::open(&root)?;
                let ids = crate::downloads::enqueue_songs(&mut index, &tracks)?;
                Ok(ResultView::SongsQueued(ids.len(), index.list()?))
            }));
            true
        }
        KeyCode::Char('i') => {
            if let Some(AlbumViewState::Ready {
                tracks, selected, ..
            }) = state.album_view.as_ref()
            {
                if let Some(track) = tracks.get(*selected).cloned() {
                    state.info_panel = Some(state::InfoPanel::from_track(&track, state.language));
                }
            }
            true
        }
        _ => false,
    }
}

fn handle_artist_key(
    state: &mut State,
    key: KeyCode,
    job: &mut Option<Job>,
    download_root: &std::path::Path,
    audio: &audio::AudioWorker,
) -> bool {
    let Some(profile_state) = state.artist_profile.as_mut() else {
        return false;
    };
    match key {
        KeyCode::Esc | KeyCode::Backspace => {
            state.artist_profile = None;
            true
        }
        KeyCode::Tab | KeyCode::Char('v') => {
            if let ArtistProfileState::Ready { pane, .. } = profile_state {
                *pane = match pane {
                    ArtistPane::Songs => ArtistPane::Albums,
                    ArtistPane::Albums => ArtistPane::Songs,
                };
            }
            true
        }
        KeyCode::Up | KeyCode::Char('k') => {
            move_artist(profile_state, -1);
            true
        }
        KeyCode::Down | KeyCode::Char('j') => {
            move_artist(profile_state, 1);
            true
        }
        KeyCode::Enter | KeyCode::Char('p') => {
            if let ArtistProfileState::Ready {
                profile,
                pane,
                song,
                album,
            } = profile_state
            {
                if *pane == ArtistPane::Songs {
                    if let Some(track) = profile.songs.get(*song) {
                        let _ = audio.send(Control::PlayList {
                            entries: profile.songs.iter().map(online_entry).collect(),
                            selected: *song,
                        });
                        state.message = format!("Reproduciendo: {}", track.title);
                    }
                } else if let Some(selected) = profile.albums.get(*album).cloned() {
                    state.open_album(selected);
                }
            }
            true
        }
        KeyCode::Char('a') => {
            if let ArtistProfileState::Ready {
                profile,
                pane,
                song,
                ..
            } = profile_state
            {
                if *pane == ArtistPane::Songs {
                    if let Some(track) = profile.songs.get(*song) {
                        let _ = audio.send(Control::Add(online_entry(track)));
                        state.message = format!("En cola: {}", track.title);
                    }
                }
            }
            true
        }
        KeyCode::Char('d') => {
            if job.is_some() {
                state.message = "Ya hay una operación en curso.".into();
                return true;
            }
            let Some(ArtistProfileState::Ready {
                profile,
                pane,
                song,
                album,
            }) = state.artist_profile.as_ref()
            else {
                return true;
            };
            let root = download_root.to_path_buf();
            match pane {
                ArtistPane::Songs => {
                    if let Some(track) = profile.songs.get(*song).cloned() {
                        let _ = *album;
                        *job = Some(spawn_blocking(move || {
                            let mut index = DownloadIndex::open(&root)?;
                            let ids = crate::downloads::enqueue_songs(&mut index, &[track])?;
                            let downloads = index.list()?;
                            Ok(ResultView::SongsQueued(ids.len(), downloads))
                        }));
                    }
                }
                ArtistPane::Albums => {
                    if let Some(album) = profile.albums.get(*album).cloned() {
                        let artist = profile.artist.clone();
                        *job = Some(spawn_blocking(move || {
                            let client = Innertube::new()?;
                            let tracks = client.album_songs(&album)?;
                            let mut index = DownloadIndex::open(&root)?;
                            let ids = crate::downloads::enqueue_songs(&mut index, &tracks)?;
                            let downloads = index.list()?;
                            let _ = artist;
                            Ok(ResultView::SongsQueued(ids.len(), downloads))
                        }));
                    }
                }
            }
            true
        }
        KeyCode::Char('D') => {
            if job.is_some() {
                state.message = "Ya hay una operación en curso.".into();
                return true;
            }
            let tracks = match state.artist_profile.as_ref() {
                Some(ArtistProfileState::Ready { profile, .. }) => profile.songs.clone(),
                _ => return true,
            };
            let root = download_root.to_path_buf();
            *job = Some(spawn_blocking(move || {
                let mut index = DownloadIndex::open(&root)?;
                let ids = crate::downloads::enqueue_songs(&mut index, &tracks)?;
                Ok(ResultView::SongsQueued(ids.len(), index.list()?))
            }));
            true
        }
        KeyCode::Char('A') => {
            if job.is_some() {
                state.message = "Ya hay una operación en curso.".into();
                return true;
            }
            let profile = match state.artist_profile.as_ref() {
                Some(ArtistProfileState::Ready { profile, .. }) => profile.clone(),
                _ => return true,
            };
            let root = download_root.to_path_buf();
            *job = Some(spawn_blocking(move || {
                let client = Innertube::new()?;
                let tracks = client.artist_catalog(profile)?;
                let mut index = DownloadIndex::open(&root)?;
                let ids = crate::downloads::enqueue_songs(&mut index, &tracks)?;
                Ok(ResultView::SongsQueued(ids.len(), index.list()?))
            }));
            true
        }
        KeyCode::Char('i') => {
            if let Some(ArtistProfileState::Ready {
                profile,
                pane,
                song,
                ..
            }) = state.artist_profile.as_ref()
            {
                if *pane == ArtistPane::Songs {
                    if let Some(track) = profile.songs.get(*song).cloned() {
                        state.info_panel =
                            Some(state::InfoPanel::from_track(&track, state.language));
                    }
                }
            }
            true
        }
        _ => false,
    }
}

fn move_artist(profile: &mut ArtistProfileState, delta: isize) {
    let ArtistProfileState::Ready {
        profile,
        pane,
        song,
        album,
    } = profile
    else {
        return;
    };
    match pane {
        ArtistPane::Songs => {
            let len = profile.songs.len();
            if len > 0 {
                *song = song.saturating_add_signed(delta).min(len - 1);
            }
        }
        ArtistPane::Albums => {
            let len = profile.albums.len();
            if len > 0 {
                *album = album.saturating_add_signed(delta).min(len - 1);
            }
        }
    }
}

fn ui_error(error: impl std::fmt::Display) -> DomainError {
    DomainError::StorageError(format!("terminal: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_both_terminals_and_honors_no_color_fallback() {
        assert!(should_launch(true, true, None));
        assert!(!should_launch(true, true, Some(OsStr::new("1"))));
        assert!(!should_launch(true, false, None));
        assert!(!should_launch(false, true, None));
    }

    #[test]
    fn search_shortcut_does_not_stop_playback() {
        let state = State::default();
        assert!(playback_control(&state, KeyCode::Char('s')).is_none());
        assert!(playback_control(&state, KeyCode::Char('S')).is_none());
        assert!(matches!(
            playback_control(&state, KeyCode::Char('X')),
            Some(Control::Stop)
        ));
    }

    #[test]
    fn playback_keys_work_as_function_keys_and_media_events() {
        for key in [KeyCode::F(5), KeyCode::Media(MediaKeyCode::TrackPrevious)] {
            assert!(matches!(function_playback(key), Some(Control::Previous)));
        }
        for key in [KeyCode::F(6), KeyCode::Media(MediaKeyCode::Stop)] {
            assert!(matches!(function_playback(key), Some(Control::Stop)));
        }
        for key in [KeyCode::F(7), KeyCode::Media(MediaKeyCode::PlayPause)] {
            assert!(matches!(function_playback(key), Some(Control::Toggle)));
        }
        for key in [KeyCode::F(8), KeyCode::Media(MediaKeyCode::TrackNext)] {
            assert!(matches!(function_playback(key), Some(Control::Next)));
        }
    }

    #[test]
    fn recommendations_can_be_played_and_keep_selection_across_tabs() {
        let mut state = State::default();
        state.show_page(tab_page('1').unwrap());
        assert!(state.refresh_recommendations && state.showing_recommendations());
        state.update_recommendations(Ok(["Primera", "Segunda"]
            .map(|title| InnertubeTrack {
                video_id: title.into(),
                title: title.into(),
                artists: vec!["Artista".into()],
                artist_refs: vec![],
                album: None,
                album_id: None,
                duration_secs: None,
                thumbnail: None,
                url: "https://music.youtube.com/watch?v=wU26xVT_vBU".into(),
            })
            .into()));
        assert!(state.online_list().unwrap().result_count() > 1);
        move_in_view(&mut state, 1);
        assert!(matches!(
            playback_control(&state, KeyCode::Enter),
            Some(Control::PlayList { entries, selected: 1 })
                if entries[1].is_streaming && entries[1].title == "Segunda"
        ));
        state.show_page(Page::Downloads);
        assert!(state.online_list().is_none());
        state.show_page(Page::Recommendations);
        assert_eq!(state.online_list().unwrap().index(), 1);
    }

    #[test]
    fn tab_shortcuts_close_search_without_resetting_the_local_filter() {
        let mut state = State {
            filter: "solo local".into(),
            search: Some(Search::Editing("consulta".into())),
            ..State::default()
        };
        state.show_page(page_shortcut(4).unwrap());
        assert!(state.queue_open);
        assert!(state.search.is_none());
        assert_eq!(state.filter, "solo local");
        state.show_page(page_shortcut(2).unwrap());
        assert!(!state.queue_open);
        assert!(state.browse == Browse::Artists);
        assert!(matches!(
            function_playback(KeyCode::F(9)),
            Some(Control::Toggle)
        ));
        assert!(matches!(
            function_playback(KeyCode::Media(MediaKeyCode::TrackNext)),
            Some(Control::Next)
        ));
    }

    #[test]
    fn search_and_settings_tabs_open() {
        let mut state = State::default();
        state.show_page(tab_page('s').unwrap());
        assert!(matches!(state.search, Some(Search::Editing(_))));
        state.show_page(tab_page('4').unwrap());
        assert!(state.search.is_none());
        assert!(state.settings_open);
    }

    #[test]
    fn search_results_send_streaming_entries_to_the_queue() {
        let url = "https://music.youtube.com/watch?v=wU26xVT_vBU";
        let state = State {
            filter: "filtro local".into(),
            group_focused: true,
            queue_open: true,
            search: Some(Search::Complete {
                query: "Daft Punk".into(),
                result: Ok(vec![InnertubeTrack {
                    video_id: "wU26xVT_vBU".into(),
                    title: "One More Time".into(),
                    artists: vec!["Daft Punk".into()],
                    artist_refs: vec![],
                    album: None,
                    album_id: None,
                    duration_secs: Some(321),
                    thumbnail: None,
                    url: url.into(),
                }]),
                selected: 0,
                loading: false,
            }),
            ..State::default()
        };
        let Some(Control::Add(entry)) = playback_control(&state, KeyCode::Char('a')) else {
            panic!("no se añadió el resultado seleccionado");
        };
        assert!(entry.is_streaming);
        assert_eq!(entry.path, PathBuf::from(url));
        assert_eq!(entry.duration_secs, 321);
        assert!(matches!(
            playback_control(&state, KeyCode::Enter),
            Some(Control::PlayList { entries, selected: 0 }) if entries[0].is_streaming
        ));
        assert!(playback_control(&state, KeyCode::Delete).is_none());
        assert_eq!(state.filter, "filtro local");
    }
}
