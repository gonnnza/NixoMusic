//! Proveedor de YouTube Music respaldado por `yt-dlp`.
//!
//! A diferencia del cliente InnerTube nativo, este módulo no implementa la
//! API privada ni la evasión de bot-detection: delega la búsqueda en una
//! instalación de `yt-dlp` del sistema. La descarga la realiza el adaptador
//! externo de la CLI.

use std::path::{Path, PathBuf};
use std::process::Command;

use nixomusic_core::{
    DomainError,
    online_metadata::{Candidate, RemoteMetadataProvider},
};
use serde_json::Value;

const PROVIDER: &str = "ytmusic";

pub struct YtDlp {
    executable: PathBuf,
}

impl Default for YtDlp {
    fn default() -> Self {
        let executable = std::env::var_os("NIXOMUSIC_YTDLP")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("yt-dlp"));
        Self { executable }
    }
}

impl YtDlp {
    pub fn with_executable(executable: impl Into<PathBuf>) -> Self {
        Self {
            executable: executable.into(),
        }
    }

    fn run_search(&self, query: &str, limit: u8) -> Result<String, DomainError> {
        let target = format!("ytmsearch{limit}:{query}");
        let output = Command::new(&self.executable)
            .args([
                "--dump-json",
                "--flat-playlist",
                "--ignore-errors",
                "--no-warnings",
                "--no-progress",
                &target,
            ])
            .output()
            .map_err(|error| {
                if error.kind() == std::io::ErrorKind::NotFound {
                    DomainError::ConfigError(
                        "yt-dlp no está instalado o NIXOMUSIC_YTDLP no apunta al ejecutable"
                            .to_string(),
                    )
                } else {
                    DomainError::ProviderError {
                        provider: PROVIDER,
                        message: "no se pudo ejecutar yt-dlp",
                    }
                }
            })?;
        if !output.status.success() && output.stdout.is_empty() {
            return Err(DomainError::ProviderError {
                provider: PROVIDER,
                message: "yt-dlp no pudo completar la búsqueda",
            });
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

impl RemoteMetadataProvider for YtDlp {
    fn search(&self, query: &str, limit: u8) -> Result<Vec<Candidate>, DomainError> {
        if query.trim().is_empty() || query.chars().count() > 240 {
            return Err(DomainError::ConfigError(
                "la consulta debe tener entre 1 y 240 caracteres".into(),
            ));
        }
        let stdout = self.run_search(query, limit)?;
        let mut tracks = Vec::new();
        for line in stdout.lines() {
            let line = line.trim();
            if line.is_empty() || !line.starts_with('{') {
                continue;
            }
            let Ok(value) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let Some(id) = value.get("id").and_then(Value::as_str) else {
                continue;
            };
            let Some(title) = value.get("title").and_then(Value::as_str) else {
                continue;
            };
            let artist = value
                .get("artist")
                .or_else(|| value.get("uploader"))
                .or_else(|| value.get("channel"))
                .and_then(Value::as_str)
                .map(str::to_owned);
            let album = value
                .get("album")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let duration = value
                .get("duration")
                .and_then(|duration| duration.as_f64())
                .map(|seconds| seconds.round().min(f64::from(u32::MAX)) as u32);
            tracks.push(Candidate {
                provider: PROVIDER,
                id: id.to_owned(),
                title: title.to_owned(),
                artists: artist.into_iter().collect(),
                albums: album.into_iter().collect(),
                duration_secs: duration,
                channel: value
                    .get("channel")
                    .or_else(|| value.get("uploader"))
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            });
        }
        Ok(tracks)
    }
}

/// Valida de forma laxa un enlace que entiende un descargador externo.
/// A diferencia de la descarga interna, acepta páginas con query (YouTube).
pub fn validate_external_url(raw: &str) -> Result<&str, DomainError> {
    let trimmed = raw.trim();
    let ok = (trimmed.starts_with("https://") || trimmed.starts_with("http://"))
        && trimmed.len() < 4096
        && !trimmed.chars().any(char::is_whitespace);
    ok.then_some(trimmed).ok_or_else(|| {
        DomainError::ConfigError("el enlace externo debe ser una URL http(s) sin espacios".into())
    })
}

/// Argumentos recomendados cuando el ejecutable es yt-dlp.
pub fn audio_args(executable: &Path) -> Vec<&'static str> {
    let is_ytdlp = executable
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.contains("yt-dlp") || name.contains("yt_dlp"));
    if is_ytdlp {
        vec![
            "-x",
            "--audio-format",
            "mp3",
            "--embed-metadata",
            "--no-playlist",
        ]
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    #[cfg(unix)]
    #[test]
    fn parses_youtube_music_json_lines() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("yt-dlp");
        std::fs::write(
            &script,
            r#"#!/bin/sh
for a in "$@"; do
  case "$a" in
    ytmsearch*)
      printf '%s\n' '{"id":"abc","title":"Cancion Demo","artist":"Artista","album":"Album","duration":225}'
      printf '%s\n' '{"id":"def","title":"Segunda","uploader":"Canal","duration":61}'
      exit 0;;
  esac
done
exit 1
"#,
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();

        let provider = YtDlp::with_executable(&script);
        let tracks = provider.search("demo", 5).unwrap();
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].id, "abc");
        assert_eq!(tracks[0].artists, ["Artista"]);
        assert_eq!(tracks[0].albums, ["Album"]);
        assert_eq!(tracks[0].duration_secs, Some(225));
        assert_eq!(tracks[1].channel.as_deref(), Some("Canal"));
    }

    #[test]
    fn external_url_allows_youtube_watch_pages() {
        assert!(validate_external_url("https://youtube.com/watch?v=abc&list=x").is_ok());
        assert!(validate_external_url("not a url").is_err());
    }

    #[test]
    fn ytdlp_gets_audio_extraction_flags() {
        assert!(audio_args(Path::new("/usr/bin/yt-dlp")).contains(&"-x"));
        assert!(audio_args(Path::new("/opt/receiver")).is_empty());
    }
}
