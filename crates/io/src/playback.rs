mod streaming;

use std::{
    fs::File,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use nixomusic_core::{DomainError, ports::PlaybackOutput, queue::QueueEntry};
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player};

/// Mantiene vivos la fuente y el dispositivo mientras se reproduce la pista.
pub struct LocalPlayback {
    player: Player,
    _output: MixerDeviceSink,
    failed: Arc<AtomicBool>,
    stream: Option<streaming::Stream>,
}

impl LocalPlayback {
    pub fn is_finished(&self) -> bool {
        self.player.empty() && self.stream.as_ref().is_none_or(streaming::Stream::finished)
    }

    pub fn has_failed(&self) -> bool {
        self.failure_message().is_some()
    }

    pub fn failure_message(&self) -> Option<&'static str> {
        if self.failed.load(Ordering::Relaxed) {
            Some("Se perdió la salida de audio.")
        } else {
            self.stream
                .as_ref()
                .and_then(|stream| stream.failure_message(self.is_paused()))
        }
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

    pub fn start(entry: &QueueEntry) -> Result<Self, DomainError> {
        // Validar el archivo local antes de abrir la salida de audio.
        let local = if entry.is_streaming {
            None
        } else {
            Some(decode(&entry.path)?)
        };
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
        let stream = if let Some(source) = local {
            player.append(source);
            None
        } else {
            let (stream, source) = streaming::Stream::open(&entry.path.to_string_lossy())?;
            player.append(source);
            Some(stream)
        };
        Ok(Self {
            player,
            _output: output,
            failed,
            stream,
        })
    }
}

impl PlaybackOutput for LocalPlayback {
    fn finished(&self) -> bool {
        self.is_finished()
    }
    fn failed(&self) -> bool {
        self.has_failed()
    }
    fn failure_message(&self) -> Option<&'static str> {
        LocalPlayback::failure_message(self)
    }
    fn buffering(&self) -> bool {
        self.stream
            .as_ref()
            .is_some_and(streaming::Stream::buffering)
    }
    fn paused(&self) -> bool {
        self.is_paused()
    }
    fn pause(&self, paused: bool) {
        self.set_paused(paused);
    }
    fn volume(&self, volume: u8) {
        self.player.set_volume(f32::from(volume) / 100.0);
    }
    fn position_secs(&self) -> u64 {
        self.stream.as_ref().map_or_else(
            || self.player.get_pos().as_secs(),
            streaming::Stream::position_secs,
        )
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
