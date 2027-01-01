use std::{
    sync::mpsc::{RecvTimeoutError, Sender, channel},
    thread,
    time::Duration,
};

use nixomusic_app::playback::{Control, PlaybackSession, Snapshot};
use nixomusic_io::playback::LocalPlayback;
use tokio::sync::watch;

use super::system_volume::{SystemVolume, Volume};

enum Message {
    Control(Control),
    Quit,
}

pub(super) struct AudioWorker {
    tx: Sender<Message>,
    pub state: watch::Receiver<AudioState>,
    thread: Option<thread::JoinHandle<()>>,
}

#[derive(Clone, Default)]
pub(super) struct AudioState {
    pub playback: Snapshot,
    pub system_volume: Option<Volume>,
}

impl AudioWorker {
    pub fn start() -> std::io::Result<Self> {
        let (tx, rx) = channel();
        let (snapshots, state) = watch::channel(AudioState::default());
        let thread = thread::Builder::new()
            .name("nixomusic-audio".into())
            .spawn(move || {
                let mut session = PlaybackSession::new(LocalPlayback::start);
                let mut system_volume = SystemVolume::new();
                loop {
                    system_volume.refresh();
                    if system_volume.current().is_some() && session.snapshot().volume != 100 {
                        // La salida ya se atenúa en el mezclador del sistema.
                        session.control(Control::Volume(100));
                    }
                    snapshots.send_if_modified(|previous| {
                        let current = system_volume.current();
                        if previous.playback == *session.snapshot()
                            && previous.system_volume == current
                        {
                            return false;
                        }
                        previous.playback = session.snapshot().clone();
                        previous.system_volume = current;
                        true
                    });
                    match rx.recv_timeout(Duration::from_millis(150)) {
                        Ok(Message::Control(command)) => {
                            if !system_volume.control(&command) {
                                session.control(command);
                            }
                        }
                        Ok(Message::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                        Err(RecvTimeoutError::Timeout) => {}
                    }
                    session.tick();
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
