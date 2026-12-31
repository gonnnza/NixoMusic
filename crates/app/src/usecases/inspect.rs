use std::path::Path;

use nixomusic_core::{DomainError, MetadataProvider, TrackMetadata, TrackSource};

/// Lee la metadata de un archivo sin abrir ni crear la base de datos (US1).
pub struct InspectUseCase<'a> {
    provider: &'a dyn MetadataProvider,
}

impl<'a> InspectUseCase<'a> {
    pub fn new(provider: &'a dyn MetadataProvider) -> Self {
        Self { provider }
    }

    pub fn run(&self, path: &Path) -> Result<TrackMetadata, DomainError> {
        self.provider
            .read(&TrackSource::LocalPath(path.to_path_buf()))
    }
}
