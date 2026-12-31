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
