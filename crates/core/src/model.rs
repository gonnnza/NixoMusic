use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Propiedades técnicas derivadas del contenedor de audio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioProperties {
    pub mime_type: String,
    pub codecs: Option<String>,
    pub bitrate: Option<u32>,
    pub sample_rate: Option<u32>,
    pub content_length: u64,
    pub duration_secs: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MissingTag {
    Title,
    Artist,
    Album,
    ZeroDuration,
}

impl MissingTag {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Title => "missing_title",
            Self::Artist => "missing_artist",
            Self::Album => "missing_album",
            Self::ZeroDuration => "zero_duration",
        }
    }
}

/// Metadata normalizada de una pista, sin IO ni dependencia de proveedor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, thiserror::Error)]
pub enum DomainError {
    #[error("cannot read audio file {path}: {source}")]
    ReadError {
        path: PathBuf,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    #[error("cannot parse audio metadata for {path}: {source}")]
    ParseError {
        path: PathBuf,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    #[error("storage error: {0}")]
    StorageError(String),
    #[error("configuration error: {0}")]
    ConfigError(String),
    #[error("database schema version is newer than this binary; upgrade NixoMusic")]
    DbVersionAhead,
    #[error("{provider}: {message}")]
    ProviderError {
        provider: &'static str,
        message: &'static str,
    },
}

impl DomainError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::ReadError { .. } => "READ_ERROR",
            Self::ParseError { .. } => "PARSE_ERROR",
            Self::StorageError(_) => "STORAGE_ERROR",
            Self::ConfigError(_) => "CONFIG_INVALID",
            Self::DbVersionAhead => "DB_VERSION_AHEAD",
            Self::ProviderError { .. } => "PROVIDER_ERROR",
        }
    }

    pub fn exit_code(&self) -> i32 {
        match self {
            Self::ReadError { .. } | Self::ParseError { .. } | Self::StorageError(_) => 3,
            Self::ConfigError(_) => 2,
            Self::DbVersionAhead => 4,
            Self::ProviderError { .. } => 5,
        }
    }

    pub fn path(&self) -> Option<&PathBuf> {
        match self {
            Self::ReadError { path, .. } | Self::ParseError { path, .. } => Some(path),
            _ => None,
        }
    }
}
