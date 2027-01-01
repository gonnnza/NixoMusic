use std::{collections::HashSet, sync::Arc};

use nixomusic_core::{
    DomainError,
    ports::PlaybackOutput,
    queue::{PlaybackQueue, QueueEntry},
};

#[derive(Debug)]
pub enum Control {
    Add(QueueEntry),
    Play(QueueEntry),
    PlayList {
        entries: Vec<QueueEntry>,
        selected: usize,
    },
    Select(usize),
    Remove(usize),
    CycleMode,
    ToggleShuffle,
    FillAutoplay {
        request: u64,
        entries: Vec<QueueEntry>,
    },
    Toggle,
    Pause,
    Resume,
    Next,
    Previous,
    Volume(i8),
    ToggleMute,
    Stop,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlaybackMode {
    Single,
    #[default]
    Playlist,
    Autoplay,
}

impl PlaybackMode {
    fn next(self) -> Self {
        match self {
            Self::Single => Self::Playlist,
            Self::Playlist => Self::Autoplay,
            Self::Autoplay => Self::Single,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Single => "Una canción",
            Self::Playlist => "Lista",
            Self::Autoplay => "Continua",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Stopped,
    Buffering,
    Playing,
    Paused,
    Retrying,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub queue: Arc<[QueueEntry]>,
    pub current: Option<usize>,
    pub status: Status,
    pub position: u64,
    pub volume: u8,
    pub mode: PlaybackMode,
    pub shuffle: bool,
    pub autoplay_request: Option<u64>,
    pub error: Option<String>,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            queue: Arc::from([]),
            current: None,
            status: Status::Stopped,
            position: 0,
            volume: 75,
            mode: PlaybackMode::default(),
            shuffle: false,
            autoplay_request: None,
            error: None,
        }
    }
}

/// Mantiene el orden visible de la cola y solo cambia el orden de reproducción.
#[derive(Default)]
struct Shuffle {
    remaining: Vec<usize>,
    back: Vec<usize>,
    forward: Vec<usize>,
}

impl Shuffle {
    fn reset(&mut self, len: usize, current: Option<usize>) {
        self.remaining = (0..len).filter(|index| Some(*index) != current).collect();
        self.back.clear();
        self.forward.clear();
    }

    fn select(&mut self, current: Option<usize>, next: usize) {
        if let Some(current) = current.filter(|index| *index != next) {
            self.back.push(current);
        }
        self.remaining.retain(|index| *index != next);
        self.forward.clear();
    }

    fn next(&mut self, current: Option<usize>) -> Option<usize> {
        let next = self.forward.pop().or_else(|| {
            (!self.remaining.is_empty()).then(|| {
                self.remaining
                    .swap_remove(rand::random_range(0..self.remaining.len()))
            })
        })?;
        if let Some(current) = current {
            self.back.push(current);
        }
        Some(next)
    }

    fn previous(&mut self, current: usize) -> Option<usize> {
        let previous = self.back.pop()?;
        self.forward.push(current);
        Some(previous)
    }

    fn remove(&mut self, removed: usize) {
        for indexes in [&mut self.remaining, &mut self.back, &mut self.forward] {
            indexes.retain(|index| *index != removed);
            for index in indexes.iter_mut().filter(|index| **index > removed) {
                *index -= 1;
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Retry {
    index: usize,
    ticks_left: u8,
    attempt: u8,
}

pub struct PlaybackSession<O> {
    queue: PlaybackQueue,
    snapshot: Snapshot,
    output: Option<O>,
    remembered_volume: u8,
    order: Shuffle,
    autoplay_serial: u64,
    retry: Option<Retry>,
    start: fn(&QueueEntry) -> Result<O, DomainError>,
}

impl<O: PlaybackOutput> PlaybackSession<O> {
    pub fn new(start: fn(&QueueEntry) -> Result<O, DomainError>) -> Self {
        Self {
            queue: PlaybackQueue::default(),
            snapshot: Snapshot::default(),
            output: None,
            remembered_volume: Snapshot::default().volume,
            order: Shuffle::default(),
            autoplay_serial: 0,
            retry: None,
            start,
        }
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn control(&mut self, control: Control) {
        match control {
            Control::Add(entry) => {
                let index = self.add(entry);
                self.refresh_queue();
                if self.snapshot.autoplay_request.is_some() {
                    self.select(index);
                }
            }
            Control::Play(entry) => {
                let index = self.add(entry);
                self.refresh_queue();
                self.select(index);
            }
            Control::PlayList { entries, selected } => {
                if selected >= entries.len() {
                    return;
                }
                if self.snapshot.mode == PlaybackMode::Single {
                    let index = self.add(entries.into_iter().nth(selected).unwrap());
                    self.refresh_queue();
                    self.select(index);
                } else {
                    self.queue.replace(entries);
                    self.order.reset(self.queue.entries().len(), Some(selected));
                    self.refresh_queue();
                    self.play(selected);
                }
            }
            Control::Select(index) => self.select(index),
            Control::Remove(index) => {
                if self.queue.remove(index) {
                    self.order.remove(index);
                    self.refresh_queue();
                }
            }
            Control::CycleMode => {
                self.snapshot.mode = self.snapshot.mode.next();
                self.snapshot.autoplay_request = None;
            }
            Control::ToggleShuffle => {
                self.snapshot.shuffle = !self.snapshot.shuffle;
                self.order
                    .reset(self.queue.entries().len(), self.queue.current());
            }
            Control::FillAutoplay { request, entries } => self.fill_autoplay(request, entries),
            Control::Toggle => {
                self.set_paused(self.output.as_ref().is_some_and(|output| !output.paused()));
            }
            Control::Pause => self.set_paused(true),
            Control::Resume => self.set_paused(false),
            Control::Next => self.advance(),
            Control::Previous => {
                if let Some(index) = self.queue.current() {
                    let previous = if self.snapshot.shuffle {
                        self.order.previous(index).unwrap_or(index)
                    } else {
                        index.saturating_sub(1)
                    };
                    self.play(previous);
                }
            }
            Control::Volume(delta) => {
                self.set_volume(self.snapshot.volume.saturating_add_signed(delta).min(100));
            }
            Control::ToggleMute => self.set_volume(if self.snapshot.volume == 0 {
                self.remembered_volume
            } else {
                0
            }),
            Control::Stop => self.stop(),
        }
    }

    fn set_paused(&mut self, paused: bool) {
        if let Some(output) = &self.output {
            output.pause(paused);
            self.snapshot.status = active_status(output);
            return;
        }
        if paused {
            if self.retry.is_some() {
                self.retry = None;
                self.snapshot.status = Status::Paused;
            }
            return;
        }
        if let Some(retry) = self.retry.take() {
            self.start_current(retry.index, retry.attempt);
        } else if self.snapshot.autoplay_request.is_none()
            && let Some(index) = self.queue.current().or_else(|| self.queue.next_index())
        {
            self.select(index);
        }
    }

    fn set_volume(&mut self, volume: u8) {
        self.snapshot.volume = volume;
        if volume != 0 {
            self.remembered_volume = volume;
        }
        if let Some(output) = &self.output {
            output.volume(volume);
        }
    }

    pub fn tick(&mut self) {
        if let Some(output) = &self.output {
            if output.failed() {
                let message = output
                    .failure_message()
                    .unwrap_or("Se perdió la salida de audio.")
                    .to_owned();
                let index = self.snapshot.current;
                self.output = None;
                if let Some(index) = index {
                    self.schedule_retry(index, 0, message);
                } else {
                    self.fail(None, message);
                }
            } else if output.finished() {
                if self.snapshot.mode == PlaybackMode::Single {
                    self.stop();
                } else {
                    self.advance();
                }
            } else {
                self.snapshot.position = output.position_secs();
                self.snapshot.status = active_status(output);
            }
            return;
        }

        if let Some(retry) = self.retry.as_mut() {
            retry.ticks_left = retry.ticks_left.saturating_sub(1);
            if retry.ticks_left == 0 {
                let index = retry.index;
                let attempt = retry.attempt;
                self.retry = None;
                self.start_current(index, attempt);
            }
        }
    }

    fn refresh_queue(&mut self) {
        self.snapshot.queue = Arc::from(self.queue.entries());
        self.snapshot.current = self.queue.current();
    }

    fn advance(&mut self) {
        let next = if self.snapshot.shuffle {
            self.order.next(self.queue.current())
        } else {
            self.queue.next_index()
        };
        if let Some(index) = next {
            self.play(index);
        } else if self.snapshot.mode == PlaybackMode::Autoplay && self.queue.current().is_some() {
            if self.snapshot.autoplay_request.is_none() {
                self.stop();
                self.autoplay_serial = self.autoplay_serial.wrapping_add(1);
                self.snapshot.autoplay_request = Some(self.autoplay_serial);
            }
        } else {
            self.stop();
        }
    }

    fn add(&mut self, entry: QueueEntry) -> usize {
        let index = self.queue.push(entry);
        if self.snapshot.shuffle {
            self.order.remaining.push(index);
        }
        index
    }

    fn select(&mut self, index: usize) {
        if self.queue.entry(index).is_none() {
            return;
        }
        if self.snapshot.shuffle {
            self.order.select(self.queue.current(), index);
        }
        self.play(index);
    }

    fn fill_autoplay(&mut self, request: u64, entries: Vec<QueueEntry>) {
        if self.snapshot.autoplay_request != Some(request) {
            return;
        }
        self.snapshot.autoplay_request = None;
        let first = self.queue.entries().len();
        let mut seen: HashSet<_> = self
            .queue
            .entries()
            .iter()
            .map(|entry| entry.path.clone())
            .collect();
        for entry in entries {
            if seen.insert(entry.path.clone()) {
                self.add(entry);
            }
        }
        if self.queue.entries().len() > first {
            self.refresh_queue();
            if self.snapshot.shuffle {
                self.advance();
            } else {
                self.play(first);
            }
        }
    }

    fn play(&mut self, index: usize) {
        if !self.queue.select(index) {
            return;
        }
        self.stop_output();
        self.snapshot.current = Some(index);
        self.snapshot.error = None;
        self.snapshot.position = 0;
        self.snapshot.autoplay_request = None;
        self.retry = None;
        self.start_current(index, 0);
    }

    fn start_current(&mut self, index: usize, attempt: u8) {
        let Some(entry) = self.queue.entries().get(index).cloned() else {
            self.fail(None, "La pista ya no está en la cola.".into());
            return;
        };
        match (self.start)(&entry) {
            Ok(output) => {
                output.volume(self.snapshot.volume);
                self.snapshot.status = active_status(&output);
                self.snapshot.error = None;
                self.output = Some(output);
                self.retry = None;
            }
            Err(error) => self.schedule_retry(index, attempt, error.to_string()),
        }
    }

    fn schedule_retry(&mut self, index: usize, attempt: u8, error: String) {
        self.output = None;
        self.snapshot.current = Some(index);
        self.snapshot.position = 0;
        let next_attempt = attempt.saturating_add(1);
        let wait = retry_ticks(next_attempt);
        self.snapshot.status = Status::Retrying;
        self.snapshot.error = Some(format!(
            "{error} Reintentando ({next_attempt}) en {} s…",
            (wait as u64 + 3) / 4
        ));
        self.retry = Some(Retry {
            index,
            ticks_left: wait,
            attempt: next_attempt,
        });
    }

    fn stop_output(&mut self) {
        self.output = None;
    }

    fn stop(&mut self) {
        self.output = None;
        self.retry = None;
        self.snapshot.status = Status::Stopped;
        self.snapshot.error = None;
        self.snapshot.position = 0;
        self.snapshot.autoplay_request = None;
    }

    fn fail(&mut self, index: Option<usize>, error: String) {
        self.output = None;
        self.retry = None;
        self.snapshot.current = index.or(self.snapshot.current);
        self.snapshot.status = Status::Failed;
        self.snapshot.error = Some(error);
        self.snapshot.position = 0;
        self.snapshot.autoplay_request = None;
    }
}

fn active_status(output: &impl PlaybackOutput) -> Status {
    if output.paused() {
        Status::Paused
    } else if output.buffering() {
        Status::Buffering
    } else {
        Status::Playing
    }
}

fn retry_ticks(attempt: u8) -> u8 {
    match attempt {
        0 | 1 => 4,
        2 => 8,
        3 => 16,
        _ => 20,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Default)]
    struct Simulated {
        finished: Cell<bool>,
        paused: Cell<bool>,
        failed: Cell<bool>,
        buffering: Cell<bool>,
        volume: Cell<u8>,
    }

    impl PlaybackOutput for Simulated {
        fn finished(&self) -> bool {
            self.finished.get()
        }
        fn failed(&self) -> bool {
            self.failed.get()
        }
        fn buffering(&self) -> bool {
            self.buffering.get()
        }
        fn paused(&self) -> bool {
            self.paused.get()
        }
        fn pause(&self, value: bool) {
            self.paused.set(value);
        }
        fn volume(&self, value: u8) {
            self.volume.set(value);
        }
        fn position_secs(&self) -> u64 {
            2
        }
    }

    fn entry(title: &str) -> QueueEntry {
        QueueEntry {
            path: title.into(),
            title: title.into(),
            artists: vec![],
            duration_secs: 5,
            is_streaming: false,
        }
    }

    fn start(entry: &QueueEntry) -> Result<Simulated, DomainError> {
        if entry.is_streaming {
            // Para streaming, simulamos que funciona siempre
            Ok(Simulated::default())
        } else if entry.path == std::path::Path::new("missing") {
            return Err(DomainError::StorageError("archivo no disponible".into()));
        } else {
            Ok(Simulated::default())
        }
    }

    #[test]
    fn pause_resume_volume_and_eof_follow_queue() {
        let mut player = PlaybackSession::new(start);
        for name in ["uno", "dos", "tres"] {
            player.control(Control::Add(entry(name)));
        }
        player.control(Control::Remove(1));
        player.control(Control::Toggle);
        assert_eq!(player.snapshot().status, Status::Playing);
        player.control(Control::Toggle);
        assert!(player.output.as_ref().unwrap().paused.get());
        assert_eq!(player.snapshot().status, Status::Paused);
        player.control(Control::Toggle);
        player.control(Control::Volume(50));
        assert_eq!(player.output.as_ref().unwrap().volume.get(), 100);
        player.tick();
        assert_eq!(player.snapshot().position, 2);
        player.output.as_ref().unwrap().finished.set(true);
        player.tick();
        assert_eq!(player.snapshot().current, Some(1));
        assert_eq!(player.snapshot().queue[1].title, "tres");
        player.output.as_ref().unwrap().finished.set(true);
        player.tick();
        assert_eq!(player.snapshot().status, Status::Stopped);
        player.control(Control::Previous);
        assert_eq!(player.snapshot().current, Some(0));
    }

    #[test]
    fn failed_file_or_device_does_not_destroy_the_queue() {
        let mut player = PlaybackSession::new(start);
        player.control(Control::Add(entry("missing")));
        player.control(Control::Add(entry("good")));
        player.control(Control::Toggle);
        assert_eq!(player.snapshot().status, Status::Retrying);
        assert!(
            player
                .snapshot()
                .error
                .as_deref()
                .unwrap_or_default()
                .contains("Reintentando")
        );
        player.control(Control::Next);
        assert_eq!(player.snapshot().status, Status::Playing);
        player.output.as_ref().unwrap().failed.set(true);
        player.tick();
        assert_eq!(player.snapshot().status, Status::Retrying);
        assert_eq!(player.snapshot().queue.len(), 2);
    }

    #[test]
    fn retries_playback_until_start_succeeds() {
        fn flaky(entry: &QueueEntry) -> Result<Simulated, DomainError> {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static ATTEMPTS: AtomicUsize = AtomicUsize::new(0);
            if entry.path == std::path::Path::new("flaky-once") {
                let n = ATTEMPTS.fetch_add(1, Ordering::Relaxed);
                if n == 0 {
                    return Err(DomainError::StorageError("red inestable".into()));
                }
            }
            Ok(Simulated::default())
        }

        let mut player = PlaybackSession::new(flaky);
        player.control(Control::Play(entry("flaky-once")));
        assert_eq!(player.snapshot().status, Status::Retrying);

        for _ in 0..3 {
            player.tick();
        }
        assert_eq!(player.snapshot().status, Status::Retrying);

        player.tick();
        assert_eq!(player.snapshot().status, Status::Playing);
        assert!(player.snapshot().error.is_none());
    }

    #[test]
    fn reports_buffering_without_overriding_pause() {
        let mut player = PlaybackSession::new(start);
        player.control(Control::Play(entry("stream")));
        player.output.as_ref().unwrap().buffering.set(true);
        player.tick();
        assert_eq!(player.snapshot().status, Status::Buffering);
        player.control(Control::Toggle);
        player.tick();
        assert_eq!(player.snapshot().status, Status::Paused);
        player.control(Control::Toggle);
        assert_eq!(player.snapshot().status, Status::Buffering);
        player.output.as_ref().unwrap().buffering.set(false);
        player.tick();
        assert_eq!(player.snapshot().status, Status::Playing);
    }

    #[test]
    fn dedicated_multimedia_controls_do_not_toggle_pause_or_forget_volume() {
        let mut player = PlaybackSession::new(start);
        player.control(Control::Add(entry("track")));
        player.control(Control::Resume);
        player.control(Control::Resume);
        assert_eq!(player.snapshot().status, Status::Playing);
        player.control(Control::Pause);
        player.control(Control::Pause);
        assert_eq!(player.snapshot().status, Status::Paused);
        player.control(Control::Volume(-20));
        player.control(Control::ToggleMute);
        assert_eq!(player.snapshot().volume, 0);
        player.control(Control::ToggleMute);
        assert_eq!(player.snapshot().volume, 55);
    }

    #[test]
    fn single_mode_stops_at_eof_but_manual_next_still_works() {
        let mut player = PlaybackSession::new(start);
        player.control(Control::CycleMode);
        player.control(Control::CycleMode);
        assert_eq!(player.snapshot().mode, PlaybackMode::Single);
        player.control(Control::Play(entry("uno")));
        player.control(Control::Add(entry("dos")));
        player.output.as_ref().unwrap().finished.set(true);
        player.tick();
        assert_eq!(player.snapshot().status, Status::Stopped);
        assert_eq!(player.snapshot().current, Some(0));
        player.control(Control::Next);
        assert_eq!(player.snapshot().current, Some(1));
    }

    #[test]
    fn autoplay_requests_more_at_the_end_and_ignores_duplicates_and_stale_replies() {
        let mut player = PlaybackSession::new(start);
        player.control(Control::CycleMode);
        player.control(Control::Play(entry("uno")));
        player.output.as_ref().unwrap().finished.set(true);
        player.tick();
        let request = player.snapshot().autoplay_request.unwrap();
        player.control(Control::FillAutoplay {
            request,
            entries: vec![entry("uno"), entry("dos"), entry("dos")],
        });
        assert_eq!(player.snapshot().current, Some(1));
        assert_eq!(player.snapshot().queue.len(), 2);
        assert_eq!(player.snapshot().status, Status::Playing);

        player.output.as_ref().unwrap().finished.set(true);
        player.tick();
        let request = player.snapshot().autoplay_request.unwrap();
        player.control(Control::Stop);
        player.control(Control::FillAutoplay {
            request,
            entries: vec![entry("tres")],
        });
        assert_eq!(player.snapshot().queue.len(), 2);
        assert_eq!(player.snapshot().status, Status::Stopped);
    }

    #[test]
    fn shuffle_plays_each_entry_once_even_after_removal_and_keeps_the_previous_track() {
        let mut player = PlaybackSession::new(start);
        player.control(Control::ToggleShuffle);
        player.control(Control::PlayList {
            entries: ["uno", "dos", "tres", "cuatro", "cinco"].map(entry).into(),
            selected: 2,
        });
        player.control(Control::Remove(0));
        let mut heard = vec!["tres".to_owned()];
        player.control(Control::Next);
        let next = player.snapshot().current.unwrap();
        player.control(Control::Previous);
        assert_eq!(
            player.snapshot().queue[player.snapshot().current.unwrap()].title,
            "tres"
        );
        player.control(Control::Next);
        assert_eq!(player.snapshot().current, Some(next));
        loop {
            let snapshot = player.snapshot();
            if snapshot.status == Status::Stopped {
                break;
            }
            let title = &snapshot.queue[snapshot.current.unwrap()].title;
            assert!(!heard.contains(title));
            heard.push(title.clone());
            player.control(Control::Next);
        }
        heard.sort_unstable();
        assert_eq!(heard, ["cinco", "cuatro", "dos", "tres"]);
    }
}
