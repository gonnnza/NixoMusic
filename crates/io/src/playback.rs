use std::{fs::File, path::Path};

use nixomusic_core::DomainError;
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player};

/// Mantiene vivo el dispositivo mientras se reproduce la pista.
pub struct LocalPlayback {
    player: Player,
    _output: MixerDeviceSink,
}

impl LocalPlayback {
    pub fn start(path: &Path) -> Result<Self, DomainError> {
        let source = decode(path)?;
        let mut output = DeviceSinkBuilder::open_default_sink().map_err(|error| {
            DomainError::StorageError(format!("no se pudo abrir la salida de audio: {error}"))
        })?;
        output.log_on_drop(false);
        let player = Player::connect_new(output.mixer());
        player.append(source);
        Ok(Self {
            player,
            _output: output,
        })
    }

    pub fn is_finished(&self) -> bool {
        self.player.empty()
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
