mod audio;
mod state;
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
    event::{Event, EventStream, KeyCode, KeyEventKind, KeyModifiers, MediaKeyCode},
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
use nixomusic_io::{Config, LocalFileMetadataProvider};
use ratatui::{Terminal, backend::CrosstermBackend};
use tokio::task::{JoinHandle, spawn_blocking};

use state::{Browse, DownloadDraft, State};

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
        execute!(io::stdout(), EnterAlternateScreen)?;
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
    Downloads(Vec<Download>),
}

type Job = JoinHandle<Result<ResultView, DomainError>>;

fn load(db: &CatalogDb) -> Result<Vec<TrackSummary>, DomainError> {
    list_tracks(db, &TrackFilter::default())
}

pub(crate) async fn run(
    config_path: Option<PathBuf>,
    data_dir: Option<PathBuf>,
) -> Result<(), DomainError> {
    let (config, db, download_root) = spawn_blocking(move || {
        let config = Config::load(config_path.as_deref())?;
        let db_path = config.database_path(data_dir.as_deref())?;
        let download_root = config
            .data_directory(data_dir.as_deref())?
            .join("downloads");
        Ok::<_, DomainError>((
            Arc::new(config),
            Arc::new(CatalogDb::open(&db_path)?),
            download_root,
        ))
    })
    .await
    .map_err(ui_error)??;
    let screen = Screen::enter().map_err(ui_error)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout())).map_err(ui_error)?;
    let result = event_loop(&mut terminal, config, db, download_root).await;
    drop(terminal);
    drop(screen);
    result
}

async fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    config: Arc<Config>,
    db: Arc<CatalogDb>,
    download_root: PathBuf,
) -> Result<(), DomainError> {
    let mut state = State {
        message: "Cargando catálogo…".into(),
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
    let initial_db = Arc::clone(&db);
    let mut job: Option<Job> = Some(spawn_blocking(move || {
        Ok(ResultView::Library(load(&initial_db)?, None))
    }));
    let mut progress: Option<Arc<ScanProgress>> = None;
    let mut events = EventStream::new();
    let mut tick = tokio::time::interval(Duration::from_millis(60));
    let mut audio = audio::AudioWorker::start().map_err(ui_error)?;
    let mut audio_connected = true;
    let mut started_download: Option<(
        i64,
        tokio::sync::oneshot::Receiver<Result<Download, DomainError>>,
    )> = None;
    let mut refresh_downloads = tokio::time::interval(Duration::from_millis(500));
    let mut dirty = true;
    let result = loop {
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
                        None => format!("{} pistas", state.tracks.len()),
                    };
                }
                Ok(ResultView::Details(Some(detail))) => {
                    state.details = Some(*detail);
                    state.details_offset = 0;
                    state.message.clear();
                }
                Ok(ResultView::Details(None)) => {
                    state.message = "La pista ya no está en el catálogo.".into()
                }
                Ok(ResultView::Downloads(downloads)) => {
                    state.download_selection = state
                        .download_selection
                        .min(downloads.len().saturating_sub(1));
                    state.downloads = downloads;
                }
                Err(error) => state.message = error.to_string(),
            }
            dirty = true;
        }
        if let Some((_, receiver)) = &mut started_download {
            match receiver.try_recv() {
                Ok(result) => {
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
            if let Err(error) = terminal.draw(|frame| views::draw(frame, &state, counts)) {
                break Err(ui_error(error));
            }
            dirty = false;
        }
        let event = tokio::select! {
            event = events.next() => event,
            change = audio.state.changed(), if audio_connected => {
                if change.is_ok() {
                    let playback = audio.state.borrow_and_update().clone();
                    if let Some(error) = &playback.error {
                        state.message = error.clone();
                    } else if state.playback.error.is_some() {
                        state.message.clear();
                    }
                    state.update_playback(playback);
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
                if state.downloads_open && job.is_none() {
                    job = Some(read_downloads(download_root.clone()));
                }
                continue;
            }
        };
        let Some(event) = event else {
            break Ok(());
        };
        let key = match event {
            Ok(Event::Key(key)) if key.kind != KeyEventKind::Release => key,
            Ok(Event::Resize(..)) => {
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
                                Ok(ResultView::Downloads(index.list()?))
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
        if key.code == KeyCode::Char('q') {
            break Ok(());
        }
        if let Some(command) = playback_control(&state, key.code) {
            if !audio.send(command) {
                state.message = "El servicio de audio no está disponible.".into();
            }
            continue;
        }
        if key.code == KeyCode::Char('4') {
            state.details = None;
            state.downloads_open = false;
            state.settings_open = false;
            state.queue_open = !state.queue_open;
            continue;
        }
        if key.code == KeyCode::Char('5') {
            state.details = None;
            state.queue_open = false;
            state.settings_open = false;
            state.downloads_open = !state.downloads_open;
            if state.downloads_open && job.is_none() {
                job = Some(read_downloads(download_root.clone()));
            }
            continue;
        }
        if key.code == KeyCode::Char('6') {
            state.details = None;
            state.queue_open = false;
            state.downloads_open = false;
            state.settings_open = !state.settings_open;
            continue;
        }
        if state.settings_open {
            match key.code {
                KeyCode::Esc | KeyCode::Backspace => state.settings_open = false,
                KeyCode::Char('1') => state.set_browse(Browse::Tracks),
                KeyCode::Char('2') => state.set_browse(Browse::Artists),
                KeyCode::Char('3') => state.set_browse(Browse::Albums),
                _ => {}
            }
            continue;
        }
        if state.downloads_open {
            let selected = state.downloads.get(state.download_selection);
            match key.code {
                KeyCode::Esc | KeyCode::Backspace => state.downloads_open = false,
                KeyCode::Char('1') => state.set_browse(Browse::Tracks),
                KeyCode::Char('2') => state.set_browse(Browse::Artists),
                KeyCode::Char('3') => state.set_browse(Browse::Albums),
                KeyCode::Up | KeyCode::Char('k') => {
                    state.download_selection = state.download_selection.saturating_sub(1)
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    state.download_selection =
                        (state.download_selection + 1).min(state.downloads.len().saturating_sub(1))
                }
                KeyCode::Char('a') => {
                    state.download_draft = Some(DownloadDraft::Url(String::new()))
                }
                KeyCode::Char('r') if started_download.is_none() => {
                    if let Some(download) = selected.filter(|entry| entry.state != "complete") {
                        match start_download(download_root.clone(), download.id) {
                            Ok(receiver) => started_download = Some((download.id, receiver)),
                            Err(error) => state.message = error.to_string(),
                        }
                    }
                }
                KeyCode::Char('x') if job.is_none() => {
                    if let Some(download) = selected {
                        let id = download.id;
                        let root = download_root.clone();
                        job = Some(spawn_blocking(move || {
                            let index = DownloadIndex::open(&root)?;
                            index.request_pause(id)?;
                            Ok(ResultView::Downloads(index.list()?))
                        }));
                    }
                }
                KeyCode::Enter => {
                    if let Some(download) = selected.filter(|entry| entry.state == "complete") {
                        let path = crate::downloads::destination(&download_root, download);
                        audio.send(Control::Play(QueueEntry {
                            title: download.name.clone(),
                            path,
                            duration_secs: 0,
                            is_streaming: false,
                        }));
                    }
                }
                _ => {}
            }
            continue;
        }
        if state.queue_open {
            match key.code {
                KeyCode::Esc | KeyCode::Backspace => state.queue_open = false,
                KeyCode::Char('1') => state.set_browse(Browse::Tracks),
                KeyCode::Char('2') => state.set_browse(Browse::Artists),
                KeyCode::Char('3') => state.set_browse(Browse::Albums),
                KeyCode::Up | KeyCode::Char('k') => {
                    state.queue_selection = state.queue_selection.saturating_sub(1)
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    state.queue_selection = (state.queue_selection + 1)
                        .min(state.playback.queue.len().saturating_sub(1));
                }
                _ => {}
            }
            continue;
        }
        if state.details.is_some() {
            match key.code {
                KeyCode::Esc | KeyCode::Backspace => state.details = None,
                KeyCode::Up | KeyCode::Char('k') => {
                    state.details_offset = state.details_offset.saturating_sub(1)
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    state.details_offset = state.details_offset.saturating_add(1)
                }
                _ => {}
            }
            continue;
        }
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => state.move_selection(-1),
            KeyCode::Down | KeyCode::Char('j') => state.move_selection(1),
            KeyCode::Char('1') => state.set_browse(Browse::Tracks),
            KeyCode::Char('2') => state.set_browse(Browse::Artists),
            KeyCode::Char('3') => state.set_browse(Browse::Albums),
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
    if let Some((id, _)) = started_download {
        // Persistir la intención de pausa incluso si la lectura HTTPS no respondió aún.
        let _ =
            spawn_blocking(move || DownloadIndex::open(&download_root)?.request_pause(id)).await;
    }
    result
}

fn read_downloads(root: PathBuf) -> Job {
    spawn_blocking(move || Ok(ResultView::Downloads(DownloadIndex::open(&root)?.list()?)))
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

fn start_download(
    root: PathBuf,
    id: i64,
) -> std::io::Result<tokio::sync::oneshot::Receiver<Result<Download, DomainError>>> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    std::thread::Builder::new()
        .name("nixomusic-download".into())
        .spawn(move || {
            let result = DownloadIndex::open(&root)
                .and_then(|index| crate::downloads::resume(&root, &index, id));
            let _ = sender.send(result);
        })?;
    Ok(receiver)
}

fn playback_control(state: &State, key: KeyCode) -> Option<Control> {
    match key {
        KeyCode::Char(' ') => Some(Control::Toggle),
        KeyCode::Char('n') => Some(Control::Next),
        KeyCode::Char('N') => Some(Control::Previous),
        KeyCode::Char('s') => Some(Control::Stop),
        KeyCode::Char('+') => Some(Control::Volume(5)),
        KeyCode::Char('-') => Some(Control::Volume(-5)),
        KeyCode::Delete | KeyCode::Char('d') if state.queue_open => {
            Some(Control::Remove(state.queue_selection))
        }
        KeyCode::Enter | KeyCode::Char('p') if state.queue_open => {
            Some(Control::Select(state.queue_selection))
        }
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
            let entry = QueueEntry {
                title: track.title.clone(),
                path: PathBuf::from(&track.path),
                duration_secs: track.duration_secs,
                is_streaming: false,
            };
            Some(if key == 'a' {
                Control::Add(entry)
            } else {
                Control::Play(entry)
            })
        }
        _ => None,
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
}
