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

    for root in roots {
        if !root.exists() {
            return Err(DomainError::ConfigError(format!(
                "scan path does not exist: {}",
                root.display()
            )));
        }
        for entry in WalkDir::new(root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| {
                !excluded
                    .iter()
                    .any(|prefix| entry.path().starts_with(prefix))
            })
        {
            let entry = entry.map_err(|err| {
                DomainError::StorageError(format!("walk error at {}: {err}", root.display()))
            })?;
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            if is_supported_audio(path) && seen.insert(path.to_path_buf()) {
                found.push(path.to_path_buf());
            }
        }
    }
    found.sort();
    Ok(found)
}
