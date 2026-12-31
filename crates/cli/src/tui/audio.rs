use std::{
    sync::mpsc::{RecvTimeoutError, Sender, channel},
    thread,
    time::Duration,
};

use nixomusic_app::playback::{Control, PlaybackSession, Snapshot};
use nixomusic_io::playback::LocalPlayback;
use tokio::sync::watch;

enum Message {
    Control(Control),
    Quit,
}

pub(super) struct AudioWorker {
    tx: Sender<Message>,
    pub state: watch::Receiver<Snapshot>,
    thread: Option<thread::JoinHandle<()>>,
}

impl AudioWorker {
    pub fn start() -> std::io::Result<Self> {
        let (tx, rx) = channel();
        let (snapshots, state) = watch::channel(Snapshot::default());
        let thread = thread::Builder::new()
            .name("nixomusic-audio".into())
            .spawn(move || {
                let mut session = PlaybackSession::new(LocalPlayback::start);
                loop {
                    match rx.recv_timeout(Duration::from_millis(150)) {
                        Ok(Message::Control(command)) => session.control(command),
                        Ok(Message::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                        Err(RecvTimeoutError::Timeout) => {}
                    }
                    session.tick();
                    snapshots.send_if_modified(|previous| {
                        if previous == session.snapshot() {
                            return false;
                        }
                        *previous = session.snapshot().clone();
                        true
                    });
                }
            })?;
        Ok(Self {
            tx,
            state,
            thread: Some(thread),
        })
    }

    pub fn send(&self, command: Control) -> bool {
        self.tx.send(Message::Control(command)).is_ok()
    }
}

impl Drop for AudioWorker {
    fn drop(&mut self) {
        let _ = self.tx.send(Message::Quit);
        if let Some(worker) = self.thread.take() {
            let _ = worker.join();
        }
    }
}
