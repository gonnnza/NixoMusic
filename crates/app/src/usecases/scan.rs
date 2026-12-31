use std::time::UNIX_EPOCH;
use std::{collections::HashSet, path::PathBuf};

use nixomusic_catalog::{CatalogRepository, FormatInfo, ScanError, ScanStats, ScannedTrack};
use nixomusic_core::{DomainError, MetadataProvider, TrackSource, identity, normalize_text};
use nixomusic_io::{Config, discover_audio};

pub struct ScanUseCase<'a> {
    provider: &'a dyn MetadataProvider,
    catalog: &'a dyn CatalogRepository,
}

pub struct ScanOptions<'a> {
    pub roots: &'a [PathBuf],
    pub config: &'a Config,
    pub extra_excludes: &'a [PathBuf],
    pub extra_min_duration: Option<u32>,
    pub dry_run: bool,
}

impl<'a> ScanUseCase<'a> {
    pub fn new(provider: &'a dyn MetadataProvider, catalog: &'a dyn CatalogRepository) -> Self {
        Self { provider, catalog }
    }

    pub fn run(&self, options: ScanOptions<'_>) -> Result<ScanStats, DomainError> {
        self.run_with_progress(options, |_, _| true)
    }

    /// El observador recibe el número de archivos procesados y puede cancelar
    /// el escaneo antes de escribir al catálogo.
    pub fn run_with_progress(
        &self,
        options: ScanOptions<'_>,
        progress: impl Fn(usize, usize) -> bool,
    ) -> Result<ScanStats, DomainError> {
        let roots = if options.roots.is_empty() {
            &options.config.included_paths
        } else {
            options.roots
        };
        if roots.is_empty() {
            return Err(DomainError::ConfigError(
                "no scan paths provided; pass PATH or set included_paths in config.toml"
                    .to_string(),
            ));
        }
        let mut excluded = options.config.excluded_paths.clone();
        excluded.extend(options.extra_excludes.iter().cloned());
        let min_duration = options
            .extra_min_duration
            .unwrap_or(options.config.min_duration_secs);

        let roots = roots
            .iter()
            .map(|p| {
                p.canonicalize().map_err(|err| {
                    DomainError::ConfigError(format!("cannot resolve {}: {err}", p.display()))
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let excluded: Vec<_> = excluded
            .into_iter()
            .map(|p| p.canonicalize().unwrap_or(p))
            .collect();
        let discovered = discover_audio(&roots, &excluded)?;
        let mut scanned = Vec::with_capacity(discovered.len());
        let mut errors = Vec::new();
        let mut claimed = HashSet::new();

        let total = discovered.len();
        let check_progress = |processed| {
            if progress(processed, total) {
                Ok(())
            } else {
                Err(DomainError::StorageError("scan cancelled".into()))
            }
        };
        for (processed, path) in discovered.iter().enumerate() {
            check_progress(processed)?;
            let metadata = match self.provider.read(&TrackSource::LocalPath(path.clone())) {
                Ok(m) => m,
                Err(err) => {
                    errors.push(ScanError {
                        path: path.display().to_string(),
                        code: err.code().to_string(),
                        message: err.to_string(),
                    });
                    continue;
                }
            };
            if metadata.properties.duration_secs < min_duration {
                continue;
            }
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let title = metadata.title.unwrap_or(stem.clone());
            let title_norm =
                normalize_text(&title).unwrap_or_else(|| title.to_lowercase().trim().to_string());
            let artists: Vec<String> = metadata
                .artist
                .map(|a| {
                    a.split(';')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let artist_norm = artists
                .iter()
                .filter_map(|a| normalize_text(a))
                .collect::<Vec<_>>()
                .join("; ");
            let album_norm = metadata
                .album
                .as_deref()
                .and_then(normalize_text)
                .unwrap_or_default();
            let date_modified = std::fs::metadata(path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs() as i64);

            let mut candidate = ScannedTrack {
                id: identity::track_id(path),
                path: path.clone(),
                title,
                title_norm: title_norm.clone(),
                artists,
                album: metadata.album,
                year: metadata.year,
                track_number: metadata.track_number,
                disc_number: metadata.disc_number,
                duration_secs: metadata.properties.duration_secs,
                size_bytes: metadata.properties.content_length,
                date_modified,
                missing_tags: metadata
                    .missing_tags
                    .iter()
                    .map(|t| t.as_str().to_string())
                    .collect(),
                fingerprint: identity::fingerprint(&title_norm, &artist_norm, &album_norm),
                format: FormatInfo {
                    mime_type: metadata.properties.mime_type,
                    codecs: metadata.properties.codecs,
                    bitrate: metadata.properties.bitrate,
                    sample_rate: metadata.properties.sample_rate,
                    content_length: metadata.properties.content_length,
                    loudness_db: None,
                },
            };
            candidate.id = self.catalog.resolve_existing(&candidate, &claimed)?;
            claimed.insert(candidate.id.clone());
            scanned.push(candidate);
        }

        check_progress(total)?;
        if options.dry_run {
            return Ok(ScanStats {
                scanned: scanned.len(),
                inserted: scanned.len(),
                errors,
                ..ScanStats::default()
            });
        }

        let mut stats = self.catalog.upsert_scanned(&scanned)?;
        stats.removed = self.catalog.prune_missing(&roots, &excluded)?;
        stats.errors = errors;
        Ok(stats)
    }
}
