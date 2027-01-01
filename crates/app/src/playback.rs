use std::sync::Arc;

use nixomusic_core::{
    DomainError,
    ports::PlaybackOutput,
    queue::{PlaybackQueue, QueueEntry},
};

#[derive(Debug)]
pub enum Control {
    Add(QueueEntry),
    Play(QueueEntry),
    Select(usize),
    Remove(usize),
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
pub enum Status {
    #[default]
    Stopped,
    Buffering,
    Playing,
    Paused,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub queue: Arc<[QueueEntry]>,
    pub current: Option<usize>,
    pub status: Status,
    pub position: u64,
    pub volume: u8,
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
            error: None,
        }
    }
}

pub struct PlaybackSession<O> {
    queue: PlaybackQueue,
    snapshot: Snapshot,
    output: Option<O>,
    remembered_volume: u8,
    start: fn(&QueueEntry) -> Result<O, DomainError>,
}

impl<O: PlaybackOutput> PlaybackSession<O> {
    pub fn new(start: fn(&QueueEntry) -> Result<O, DomainError>) -> Self {
        Self {
            queue: PlaybackQueue::default(),
            snapshot: Snapshot::default(),
            output: None,
            remembered_volume: Snapshot::default().volume,
            start,
        }
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn control(&mut self, control: Control) {
        match control {
            Control::Add(entry) => {
                self.queue.push(entry);
                self.refresh_queue();
            }
            Control::Play(entry) => {
                let index = self.queue.push(entry);
                self.refresh_queue();
                self.play(index);
            }
            Control::Select(index) => self.play(index),
            Control::Remove(index) => {
                if self.queue.remove(index) {
                    self.refresh_queue();
                }
            }
            Control::Toggle => {
                self.set_paused(self.output.as_ref().is_some_and(|output| !output.paused()));
            }
            Control::Pause => self.set_paused(true),
            Control::Resume => self.set_paused(false),
            Control::Next => self.advance(),
            Control::Previous => {
                if let Some(index) = self.queue.current() {
                    self.play(index.saturating_sub(1));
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
        } else if !paused
            && let Some(index) = self.queue.current().or_else(|| self.queue.next_index())
        {
            self.play(index);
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
                self.fail(
                    output
                        .failure_message()
                        .unwrap_or("Se perdió la salida de audio.")
                        .into(),
                );
            } else if output.finished() {
                self.advance();
            } else {
                self.snapshot.position = output.position_secs();
                self.snapshot.status = active_status(output);
            }
        }
    }

    fn refresh_queue(&mut self) {
        self.snapshot.queue = Arc::from(self.queue.entries());
        self.snapshot.current = self.queue.current();
    }

    fn advance(&mut self) {
        if let Some(index) = self.queue.next_index() {
            self.play(index);
        } else {
            self.stop();
        }
    }

    fn play(&mut self, index: usize) {
        if !self.queue.select(index) {
            return;
        }
        self.stop();
        self.snapshot.current = Some(index);
        let entry = &self.queue.entries()[index];
        match (self.start)(entry) {
            Ok(output) => {
                output.volume(self.snapshot.volume);
                self.snapshot.status = active_status(&output);
                self.output = Some(output);
            }
            Err(error) => self.fail(error.to_string()),
        }
    }

    fn stop(&mut self) {
        self.output = None;
        self.snapshot.status = Status::Stopped;
        self.snapshot.error = None;
        self.snapshot.position = 0;
    }

    fn fail(&mut self, error: String) {
        self.stop();
        self.snapshot.status = Status::Failed;
        self.snapshot.error = Some(error);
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
        assert_eq!(player.snapshot().status, Status::Failed);
        player.control(Control::Next);
        assert_eq!(player.snapshot().status, Status::Playing);
        player.output.as_ref().unwrap().failed.set(true);
        player.tick();
        assert_eq!(player.snapshot().status, Status::Failed);
        assert_eq!(player.snapshot().queue.len(), 2);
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
}
