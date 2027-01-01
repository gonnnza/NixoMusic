use std::path::PathBuf;

use crate::model::{DomainError, TrackMetadata};

/// Origen de audio; extensible en specs futuras (002/003).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackSource {
    LocalPath(PathBuf),
}

/// Contrato de lectura de metadata. Nunca modifica el archivo de origen.
pub trait MetadataProvider: Send + Sync {
    fn name(&self) -> &'static str;
    fn read(&self, source: &TrackSource) -> Result<TrackMetadata, DomainError>;
}

/// Contrato reservado para proveedores de audio (definido en 001, sin impl de red).
pub trait AudioProvider: Send + Sync {
    fn name(&self) -> &'static str;
}

pub trait PlaybackOutput {
    fn finished(&self) -> bool;
    fn failed(&self) -> bool;
    fn failure_message(&self) -> Option<&'static str> {
        None
    }
    fn buffering(&self) -> bool {
        false
    }
    fn paused(&self) -> bool;
    fn pause(&self, paused: bool);
    fn volume(&self, volume: u8);
    fn position_secs(&self) -> u64;
}
