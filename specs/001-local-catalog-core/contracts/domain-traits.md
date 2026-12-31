# Contract: Traits de Dominio (001)

**Principio I (Library-First)**: los traits se definen en `nixomusic-core`, sin dependencias de IO, SQLite ni red. Los adaptadores implementan estos traits.

```rust
pub struct AudioProperties {
    pub mime_type: String,
    pub codecs: Option<String>,
    pub bitrate: Option<u32>,
    pub sample_rate: Option<u32>,
    pub content_length: u64,
    pub duration_secs: u32,
}

pub struct TrackMetadata {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album_artist: Option<String>,
    pub album: Option<String>,
    pub track_number: Option<u16>,
    pub disc_number: Option<u16>,
    pub year: Option<u16>,
    pub properties: AudioProperties,
    pub missing_tags: Vec<MissingTag>,
}

pub enum MissingTag { Title, Artist, Album, ZeroDuration }

pub trait MetadataProvider: Send + Sync {
    fn name(&self) -> &'static str;
    fn read(&self, source: &TrackSource) -> Result<TrackMetadata, DomainError>;
}

pub enum TrackSource { LocalPath(std::path::PathBuf) } // extensible en 002/003

pub trait AudioProvider: Send + Sync {
    fn name(&self) -> &'static str;
    // Sin implementación de red en 001: el trait reserva el contrato para 002/003.
}
```

**Implementación en `001`**: `LocalFileMetadataProvider` (adaptador `io`) usa `lofty 0.26.0` y traduce errores a `DomainError::ReadError { path, source }` / `DomainError::ParseError { path, source }`.

**Reglas del contrato**:
- `read()` es puro en lectura: nunca modifica el archivo (FR-010).
- Los valores centinela (`<unknown>`, etc.) se convierten en `None` antes de salir del provider.
- `properties.duration_secs == 0` añade `MissingTag::ZeroDuration` y jamás produce pánico.
- `DomainError` implementa `std::error::Error` vía `thiserror`; el mapping a JSON de `contracts/cli.md` ocurre solo en la capa binaria.
