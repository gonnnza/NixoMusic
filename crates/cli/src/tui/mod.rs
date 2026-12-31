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
    event::{Event, EventStream, KeyCode, KeyEventKind, KeyModifiers},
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
use nixomusic_catalog::{CatalogDb, ScanStats, TrackDetail, TrackFilter, TrackSummary};
use nixomusic_core::{DomainError, queue::QueueEntry};
use nixomusic_io::{Config, LocalFileMetadataProvider};
use ratatui::{Terminal, backend::CrosstermBackend};
use tokio::task::{JoinHandle, spawn_blocking};

use state::{Browse, State};

pub(crate) fn should_launch(stdin: bool, stdout: bool, no_color: Option<&OsStr>) -> bool {
    stdin && stdout && no_color != Some(OsStr::new("1"))
}

struct Screen;

impl Screen {
    fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        let screen = Self;
        execute!(io::stdout(), EnterAlternateScreen)?;
        Ok(screen)
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, Show);
    }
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
}

type Job = JoinHandle<Result<ResultView, DomainError>>;

fn load(db: &CatalogDb) -> Result<Vec<TrackSummary>, DomainError> {
    list_tracks(db, &TrackFilter::default())
}

pub(crate) async fn run(
    config_path: Option<PathBuf>,
    data_dir: Option<PathBuf>,
) -> Result<(), DomainError> {
    let (config, db) = spawn_blocking(move || {
        let config = Config::load(config_path.as_deref())?;
        let db_path = config.database_path(data_dir.as_deref())?;
        Ok::<_, DomainError>((Arc::new(config), Arc::new(CatalogDb::open(&db_path)?)))
    })
    .await
    .map_err(ui_error)??;
    let screen = Screen::enter().map_err(ui_error)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout())).map_err(ui_error)?;
    let result = event_loop(&mut terminal, config, db).await;
    drop(terminal);
    drop(screen);
    result
}

async fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    config: Arc<Config>,
    db: Arc<CatalogDb>,
) -> Result<(), DomainError> {
    let mut state = State {
        message: "Cargando catálogo…".into(),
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
                Err(error) => state.message = error.to_string(),
            }
            dirty = true;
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
            state.queue_open = !state.queue_open;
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
    result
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
        KeyCode::Char(key @ ('a' | 'p')) if !state.group_focused || state.details.is_some() => {
            let track = state
                .details
                .as_ref()
                .map(|data| &data.summary)
                .or_else(|| state.selected_track())?;
            let entry = QueueEntry {
                title: track.title.clone(),
                path: PathBuf::from(&track.path),
                duration_secs: track.duration_secs,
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
