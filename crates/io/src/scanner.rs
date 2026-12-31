use std::path::{Path, PathBuf};

use nixomusic_core::DomainError;
use walkdir::WalkDir;

const SUPPORTED_EXTENSIONS: [&str; 11] = [
    "mp3", "flac", "ogg", "opus", "m4a", "mp4", "aac", "wav", "ape", "aif", "aiff",
];

pub fn is_supported_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| SUPPORTED_EXTENSIONS.contains(&ext.to_lowercase().as_str()))
}

/// Descubre archivos de audio bajo `roots`, sin seguir symlinks y respetando
/// `excluded` (prefijos de ruta normalizados).
pub fn discover_audio(
    roots: &[PathBuf],
    excluded: &[PathBuf],
) -> Result<Vec<PathBuf>, DomainError> {
    let mut found = Vec::new();
    let mut seen = std::collections::HashSet::new();

    let excluded_norm: Vec<String> = excluded
        .iter()
        .map(|p| {
            p.to_string_lossy()
                .replace('\\', "/")
                .trim_end_matches('/')
                .to_lowercase()
        })
        .collect();

    for root in roots {
        if !root.exists() {
            return Err(DomainError::ConfigError(format!(
                "scan path does not exist: {}",
                root.display()
            )));
        }
        for entry in WalkDir::new(root).follow_links(false).into_iter() {
            let entry = entry.map_err(|err| {
                DomainError::StorageError(format!("walk error at {}: {err}", root.display()))
            })?;
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let norm = path
                .to_string_lossy()
                .replace('\\', "/")
                .trim_end_matches('/')
                .to_lowercase();
            if excluded_norm
                .iter()
                .any(|prefix| norm == *prefix || norm.starts_with(&format!("{prefix}/")))
            {
                continue;
            }
            if is_supported_audio(path) && seen.insert(norm) {
                found.push(path.to_path_buf());
            }
        }
    }
    found.sort();
    Ok(found)
}
