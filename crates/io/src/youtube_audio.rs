use std::process::{Child, Command, Stdio};

use nixomusic_core::DomainError;

pub(crate) fn video_id(url: &str) -> Option<&str> {
    [
        "https://music.youtube.com/watch?v=",
        "https://www.youtube.com/watch?v=",
    ]
    .iter()
    .find_map(|prefix| url.strip_prefix(prefix))
    .filter(|id| {
        id.len() == 11
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    })
}

pub(crate) fn downloader(url: &str) -> Result<Command, DomainError> {
    if video_id(url).is_none() {
        return Err(DomainError::ConfigError(
            "URL de YouTube Music inválida".into(),
        ));
    }
    let mut command = Command::new(
        std::env::var_os("NIXOMUSIC_YTDLP")
            .filter(|path| !path.is_empty())
            .unwrap_or_else(|| "yt-dlp".into()),
    );
    command.stdin(Stdio::null()).args([
        "--ignore-config",
        "--no-playlist",
        "--quiet",
        "--no-progress",
        "--socket-timeout",
        "8",
        "--retries",
        "2",
        "--fragment-retries",
        "2",
        "--abort-on-unavailable-fragments",
        "-f",
        "bestaudio/best",
        "-o",
        "-",
        "--",
        url,
    ]);
    Ok(command)
}

pub(crate) fn ffmpeg() -> Command {
    let mut command = Command::new("ffmpeg");
    command.args([
        "-nostdin",
        "-hide_banner",
        "-loglevel",
        "error",
        "-protocol_whitelist",
        "pipe",
        "-i",
        "pipe:0",
        "-map",
        "0:a:0",
        "-vn",
    ]);
    command
}

pub(crate) struct Pipeline {
    download: Process,
    decode: Process,
}

impl Pipeline {
    pub(crate) fn spawn(
        mut downloader: Command,
        mut decoder: Command,
        output: Stdio,
    ) -> Result<Self, DomainError> {
        let mut download = Process::spawn(downloader.stdout(Stdio::piped()), "yt-dlp")?;
        decoder.stdin(download.child.stdout.take().expect("stdout configurado"));
        let decode = Process::spawn(decoder.stdout(output), "ffmpeg")?;
        Ok(Self { download, decode })
    }

    #[cfg(feature = "playback")]
    pub(crate) fn take_stdout(&mut self) -> std::process::ChildStdout {
        self.decode.child.stdout.take().expect("stdout configurado")
    }

    pub(crate) fn outcome(&mut self) -> Option<Result<(), &'static str>> {
        let download = self.download.status();
        let decode = self.decode.status();
        match (download, decode) {
            // Si FFmpeg cerró primero, yt-dlp también puede fallar por el pipe roto.
            (None | Some(true), Some(false)) => {
                Some(Err("FFmpeg no pudo decodificar el audio recibido."))
            }
            (Some(false), _) => Some(Err("yt-dlp no pudo recibir el audio de YouTube Music.")),
            (Some(true), Some(true)) => Some(Ok(())),
            _ => None,
        }
    }
}

struct Process {
    child: Child,
    status: Option<bool>,
}

impl Process {
    fn spawn(command: &mut Command, name: &str) -> Result<Self, DomainError> {
        let child = command.stderr(Stdio::null()).spawn().map_err(|error| {
            DomainError::StorageError(format!("no se pudo ejecutar {name}: {error}"))
        })?;
        Ok(Self {
            child,
            status: None,
        })
    }

    fn status(&mut self) -> Option<bool> {
        if self.status.is_none() {
            self.status = match self.child.try_wait() {
                Ok(status) => status.map(|status| status.success()),
                Err(_) => Some(false),
            };
        }
        self.status
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
