use std::{
    fs::File,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use nixomusic_core::{DomainError, ports::PlaybackOutput};
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player};

/// Mantiene vivo el dispositivo mientras se reproduce la pista.
pub struct LocalPlayback {
    player: Player,
    _output: MixerDeviceSink,
    failed: Arc<AtomicBool>,
}

impl PlaybackOutput for LocalPlayback {
    fn finished(&self) -> bool {
        self.is_finished()
    }
    fn failed(&self) -> bool {
        self.has_failed()
    }
    fn paused(&self) -> bool {
        self.is_paused()
    }
    fn pause(&self, paused: bool) {
        self.set_paused(paused);
    }
    fn volume(&self, volume: u8) {
        self.set_volume(volume);
    }
    fn position_secs(&self) -> u64 {
        self.position().as_secs()
    }
}

impl LocalPlayback {
    pub fn start(path: &Path) -> Result<Self, DomainError> {
        let source = decode(path)?;
        let failed = Arc::new(AtomicBool::new(false));
        let callback = Arc::clone(&failed);
        let mut output = DeviceSinkBuilder::from_default_device()
            .and_then(|builder| {
                builder
                    .with_error_callback(move |_| callback.store(true, Ordering::Relaxed))
                    .open_sink_or_fallback()
            })
            .map_err(|error| {
                DomainError::StorageError(format!("no se pudo abrir la salida de audio: {error}"))
            })?;
        output.log_on_drop(false);
        let player = Player::connect_new(output.mixer());
        player.append(source);
        Ok(Self {
            player,
            _output: output,
            failed,
        })
    }

    pub fn is_finished(&self) -> bool {
        self.player.empty()
    }

    pub fn has_failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }

    pub fn is_paused(&self) -> bool {
        self.player.is_paused()
    }

    pub fn set_paused(&self, paused: bool) {
        if paused {
            self.player.pause();
        } else {
            self.player.play();
        }
    }

    pub fn set_volume(&self, volume: u8) {
        self.player.set_volume(f32::from(volume) / 100.0);
    }

    pub fn position(&self) -> Duration {
        self.player.get_pos()
    }
}

fn decode(path: &Path) -> Result<Decoder<std::io::BufReader<File>>, DomainError> {
    let file = File::open(path).map_err(|error| DomainError::ReadError {
        path: path.to_owned(),
        source: Box::new(error),
    })?;
    Decoder::try_from(file).map_err(|error| DomainError::ParseError {
        path: path.to_owned(),
        source: Box::new(error),
    })
}
