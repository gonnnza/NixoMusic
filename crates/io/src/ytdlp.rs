//! Proveedor de YouTube Music respaldado por `yt-dlp`.
//!
//! A diferencia del cliente InnerTube nativo, este módulo no implementa la
//! API privada ni la evasión de bot-detection: delega la búsqueda en una
//! instalación de `yt-dlp` del sistema. La descarga la realiza el adaptador
//! externo de la CLI. El flujo completo es: búsqueda InnerTube → player
//! (yt-dlp gestiona PO tokens internamente) → streamingData → descarga.
//!
//! Los PO tokens generados por el núcleo Blood se adjuntan a las peticiones
//! player a través del provider `botguard_provider.mjs` (sidecar Node); yt-dlp
//! los usa internamente al procesar la URL del player.

use std::path::{Path, PathBuf};
use std::process::Command;

use nixomusic_core::{
    DomainError,
    online_metadata::{Candidate, RemoteMetadataProvider},
};
use serde_json::Value;

const MUSIC_SEARCH_BASE: &str = "https://music.youtube.com/search?q=";

/// Percent-encoding RFC 3986 de la consulta; los bytes UTF-8 se codifican como
/// secuencias `%XX`, por lo que los acentos viajan correctamente.
pub(crate) fn percent_encode_query(query: &str) -> String {
    let mut encoded = String::with_capacity(query.len());
    for byte in query.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char);
            }
            b' ' => encoded.push_str("%20"),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// URL de búsqueda de YouTube Music (usando la versión actual de yt-dlp que
/// eliminó el prefijo `ytmsearchN:`). El query se percent-encodea para que
/// los caracteres especiales y acentos viajan bien.
pub(crate) fn music_search_url(query: &str) -> String {
    format!("{MUSIC_SEARCH_BASE}{}", percent_encode_query(query.trim()))
}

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
        // Las versiones actuales de yt-dlp eliminaron el prefijo `ytmsearchN:`;
        // la búsqueda de YouTube Music se expresa como URL /search?q=... y el
        // extractor `youtube:music:search_url` la resuelve. Sin `--flat-playlist`
        // las entradas incluyen artista/álbum/duración.
        let url = music_search_url(query);
        let playlist_end = limit.to_string();
        let output = Command::new(&self.executable)
            .args([
                "--dump-json",
                "--ignore-errors",
                "--no-warnings",
                "--no-progress",
                "--playlist-end",
                &playlist_end,
                &url,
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

    /// Construye el cuerpo JSON que se enviaría al endpoint `player` de YouTube Music,
    /// incluyendo los PO tokens de video y sesión si están disponibles.
    ///
    /// Este método es útil para depuración o para pasarle al sidecar Node que ejecuta
    /// BotGuard. En un flujo real, yt-dlp procesaría este cuerpo (o la URL resultante)
    /// usando su lógica interna de firma y verificación de BotGuard.
    pub fn build_player_body(
        video_id: &str,
        video_po_token: Option<&str>,
        session_po_token: Option<&str>,
    ) -> String {
        let po = video_po_token
            .map(|t| serde_json::json!({ "poToken": t }).to_string())
            .unwrap_or_else(|| serde_json::json!(null).to_string());
        let sp = session_po_token
            .map(|t| serde_json::json!({ "sessionPoToken": t }).to_string())
            .unwrap_or_else(|| serde_json::json!(null).to_string());
        serde_json::to_string(&serde_json::json!({
            "videoId": video_id,
            "context": {
                "client": {
                    "clientName": "WEB_REMIX",
                    "clientVersion": "1.20250310.01.00",
                    "hl": "es",
                    "gl": "US",
                    "platform": "DESKTOP",
                    "userAgent": "Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0"
                }
            },
            "continuationKey": null,
            "autoplay": false,
            "poToken": po,
            "sessionPoToken": sp
        })).unwrap()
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
    *music.youtube.com/search*)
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

    #[test]
    fn music_search_url_percent_encodes_query() {
        let url = music_search_url("Daft Punk");
        assert_eq!(url, "https://music.youtube.com/search?q=Daft%20Punk");
        let accented = music_search_url("Café");
        assert!(accented.starts_with("https://music.youtube.com/search?q=Caf%C3%A9"));
    }
}
