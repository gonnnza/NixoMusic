use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use nixomusic_core::DomainError;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub included_paths: Vec<PathBuf>,
    pub excluded_paths: Vec<PathBuf>,
    pub min_duration_secs: u32,
    pub data_dir: Option<PathBuf>,
    pub external_downloader: Option<PathBuf>,
}

impl Config {
    pub fn default_config_path() -> Option<PathBuf> {
        dirs::config_dir().map(|dir| dir.join("nixomusic").join("config.toml"))
    }

    pub fn default_data_dir() -> Option<PathBuf> {
        dirs::data_dir().map(|dir| dir.join("nixomusic"))
    }

    pub fn load(path: Option<&Path>) -> Result<Self, DomainError> {
        let resolved = match path {
            Some(p) => Some(p.to_path_buf()),
            None => Self::default_config_path().filter(|p| p.is_file()),
        };
        let Some(path) = resolved else {
            return Ok(Self::default());
        };
        if !path.exists() {
            return Err(DomainError::ConfigError(format!(
                "config file not found: {}",
                path.display()
            )));
        }
        let text = fs::read_to_string(&path).map_err(|err| {
            DomainError::ConfigError(format!("cannot read {}: {err}", path.display()))
        })?;
        toml::from_str(&text).map_err(|err| {
            DomainError::ConfigError(format!("invalid TOML in {}: {err}", path.display()))
        })
    }

    /// Escribe la configuración de ejemplo; devuelve `false` si ya existía.
    pub fn save_example(&self, path: &Path) -> Result<bool, DomainError> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|err| {
                DomainError::ConfigError(format!("cannot create {}: {err}", parent.display()))
            })?;
        }
        let text = toml::to_string_pretty(self)
            .map_err(|err| DomainError::ConfigError(format!("cannot serialize config: {err}")))?;
        let mut file = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
        {
            Ok(file) => file,
            Err(err) if err.kind() == ErrorKind::AlreadyExists => return Ok(false),
            Err(err) => {
                return Err(DomainError::ConfigError(format!(
                    "cannot create {}: {err}",
                    path.display()
                )));
            }
        };
        file.write_all(text.as_bytes()).map_err(|err| {
            DomainError::ConfigError(format!("cannot write {}: {err}", path.display()))
        })?;
        Ok(true)
    }

    pub fn database_path(&self, data_dir_override: Option<&Path>) -> Result<PathBuf, DomainError> {
        self.data_directory(data_dir_override)
            .map(|dir| dir.join("catalog.db"))
    }

    pub fn data_directory(&self, data_dir_override: Option<&Path>) -> Result<PathBuf, DomainError> {
        data_dir_override
            .map(PathBuf::from)
            .or_else(|| self.data_dir.clone())
            .or_else(Self::default_data_dir)
            .ok_or_else(|| {
                DomainError::ConfigError(
                    "cannot determine data directory; pass --data-dir".to_string(),
                )
            })
    }

    pub fn is_excluded(&self, path: &Path) -> bool {
        let normalized = normalize_path(path);
        self.excluded_paths.iter().any(|excluded| {
            let prefix = normalize_path(excluded);
            normalized == prefix || normalized.starts_with(&format!("{prefix}/"))
        })
    }
}

fn normalize_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}
