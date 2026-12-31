use std::{collections::HashSet, path::PathBuf};

use nixomusic_core::DomainError;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FormatInfo {
    pub mime_type: String,
    pub codecs: Option<String>,
    pub bitrate: Option<u32>,
    pub sample_rate: Option<u32>,
    pub content_length: u64,
    pub loudness_db: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TrackSummary {
    pub id: String,
    pub path: String,
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub year: Option<u16>,
    pub duration_secs: u32,
    pub missing_tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TrackDetail {
    pub summary: TrackSummary,
    pub album_artist: Option<String>,
    pub track_number: Option<u16>,
    pub disc_number: Option<u16>,
    pub size_bytes: u64,
    pub date_modified: i64,
    pub is_local: bool,
    pub date_added: String,
    pub artwork_path: Option<String>,
    pub fingerprint: String,
    pub format: Option<FormatInfo>,
}

#[derive(Debug, Clone, Default)]
pub struct TrackFilter {
    pub artist: Option<String>,
    pub album: Option<String>,
    pub title: Option<String>,
    pub missing: Option<String>,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
    pub sort: String,
}

/// Registro listo para persistencia, ya normalizado por `core`.
#[derive(Debug, Clone)]
pub struct ScannedTrack {
    pub id: String,
    pub path: PathBuf,
    pub title: String,
    pub title_norm: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub year: Option<u16>,
    pub track_number: Option<u16>,
    pub disc_number: Option<u16>,
    pub duration_secs: u32,
    pub size_bytes: u64,
    pub date_modified: i64,
    pub missing_tags: Vec<String>,
    pub fingerprint: String,
    pub format: FormatInfo,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ScanStats {
    pub scanned: usize,
    pub inserted: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub removed: usize,
    pub errors: Vec<ScanError>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScanError {
    pub path: String,
    pub code: String,
    pub message: String,
}

pub trait CatalogRepository: Send + Sync {
    fn upsert_scanned(&self, tracks: &[ScannedTrack]) -> Result<ScanStats, DomainError>;
    fn prune_missing(&self, roots: &[PathBuf], excluded: &[PathBuf]) -> Result<usize, DomainError>;
    fn list_tracks(&self, filter: &TrackFilter) -> Result<Vec<TrackSummary>, DomainError>;
    fn get_track(&self, id_or_path: &str) -> Result<Option<TrackDetail>, DomainError>;
    fn resolve_alias(&self, path: &str) -> Result<Option<String>, DomainError>;
    /// Conserva el ID por ruta vigente o al reconocer un renombrado no ambiguo.
    /// Para archivos nuevos devuelve un ID libre.
    fn resolve_existing(
        &self,
        track: &ScannedTrack,
        claimed: &HashSet<String>,
    ) -> Result<String, DomainError>;
}
