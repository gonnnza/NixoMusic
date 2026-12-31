use std::{
    fs::{self, OpenOptions},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use nixomusic_catalog::downloads::{Download, DownloadIndex};
use nixomusic_core::DomainError;
use nixomusic_io::{
    Config,
    downloads::{
        Url, already_published, publish, transfer, validate_name, validate_source, write_tags,
    },
    ytdlp::{audio_args, validate_external_url},
};

use crate::{
    args::{Cli, DownloadAction},
    output,
};

pub fn dispatch(cli: &Cli, action: &DownloadAction) -> Result<i32, DomainError> {
    let config = Config::load(cli.config.as_deref())?;
    let root = config
        .data_directory(cli.data_dir.as_deref())?
        .join("downloads");
    if let DownloadAction::External { url } = action {
        let success = run_external(&config, &root.join("external"), url)?;
        output::print_document(cli.format, &serde_json::json!({"success": success}))
            .map_err(storage)?;
        return Ok(if success { 0 } else { 5 });
    }
    if let DownloadAction::Add { name, url } = action {
        validate_name(name)?;
        let url = validate_source(url)?;
        let result = DownloadIndex::open(&root)?.enqueue(name, url.as_str())?;
        output::print_document(cli.format, &result).map_err(storage)?;
        return Ok(0);
    }
    let index = DownloadIndex::open(&root)?;
    let value = match action {
        DownloadAction::List => serde_json::to_value(index.list()?).map_err(storage)?,
        DownloadAction::Pause { id } => {
            serde_json::to_value(index.request_pause(*id)?).map_err(storage)?
        }
        DownloadAction::Remove { id } => {
            let item = index.get(*id)?;
            validate_name(&item.name)?;
            let folder = root.join(id.to_string());
            fs::create_dir_all(&folder).map_err(storage)?;
            let _lock = lock_job(&folder)?;
            for name in [&item.name, "audio.part"] {
                let path = folder.join(name);
                match fs::remove_file(path) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => return Err(storage(error)),
                }
            }
            index.remove(*id)?;
            serde_json::json!({"removed": id})
        }
        DownloadAction::Resume { id } => {
            let result = resume(&root, &index, *id)?;
            let path = (result.state == "complete").then(|| destination(&root, &result));
            serde_json::json!({"download": result, "path": path})
        }
        DownloadAction::Tag {
            id,
            title,
            artist,
            album,
        } => {
            let entry = index.get(*id)?;
            if entry.state != "complete" {
                return Err(DomainError::ConfigError(
                    "solo se etiquetan descargas completas".into(),
                ));
            }
            validate_name(&entry.name)?;
            let path = destination(&root, &entry);
            let _lock = lock_job(
                path.parent()
                    .ok_or_else(|| DomainError::ConfigError("destino inválido".into()))?,
            )?;
            write_tags(&path, title.as_deref(), artist.as_deref(), album.as_deref())?;
            serde_json::json!({"id": id, "path": path, "tagged": true})
        }
        DownloadAction::Add { .. } | DownloadAction::External { .. } => unreachable!(),
    };
    output::print_document(cli.format, &value).map_err(storage)?;
    Ok(0)
}

pub fn destination(root: &Path, download: &Download) -> PathBuf {
    root.join(download.id.to_string()).join(&download.name)
}

pub fn resume(root: &Path, index: &DownloadIndex, id: i64) -> Result<Download, DomainError> {
    let initial = index.get(id)?;
    let url = validate_source(&initial.url)?;
    validate_name(&initial.name)?;
    let job_dir = root.join(id.to_string());
    fs::create_dir_all(&job_dir).map_err(storage)?;
    let _lock = lock_job(&job_dir)?;
    let current = index.get(id)?;
    let part = job_dir.join("audio.part");
    let target = destination(root, &current);
    if current.state == "complete" {
        if !target.is_file() {
            return Err(DomainError::StorageError(
                "el archivo completado ya no existe".into(),
            ));
        }
        return Ok(current);
    }
    resume_locked(index, id, &current, &part, &target, url)
}

fn lock_job(job_dir: &Path) -> Result<fs::File, DomainError> {
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(job_dir.join("transfer.lock"))
        .map_err(storage)?;
    lock.try_lock()
        .map_err(|_| DomainError::StorageError("otra sesión controla esta descarga".into()))?;
    Ok(lock)
}

fn resume_locked(
    index: &DownloadIndex,
    id: i64,
    current: &Download,
    part: &Path,
    target: &Path,
    url: Url,
) -> Result<Download, DomainError> {
    // Una interrupción entre publicar y registrar el estado no fuerza otra descarga.
    if already_published(part, target) {
        let result = index.finish(id, "complete", None)?;
        let _ = fs::remove_file(part);
        return Ok(result);
    }
    if target.exists() {
        return Err(DomainError::StorageError(
            "ya existe un archivo en el destino; no se sobrescribió".into(),
        ));
    }
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(part)
        .map_err(storage)?;
    index.start(id)?;
    let download = (|| {
        let size = file.metadata().map_err(storage)?.len();
        let validator = current
            .etag
            .as_deref()
            .filter(|_| current.total.is_none_or(|total| size < total as u64));
        let completed = transfer(url, &mut file, validator, |progress| {
            index.progress(
                id,
                progress.bytes as i64,
                Some(progress.total as i64),
                progress.etag,
            )?;
            Ok(!index.get(id)?.pause_requested)
        })?;
        file.sync_all().map_err(storage)?;
        drop(file);
        if !completed || index.get(id)?.pause_requested {
            return index.finish(id, "paused", None);
        }
        publish(part, target)?;
        let result = index.finish(id, "complete", None)?;
        let _ = fs::remove_file(part);
        Ok(result)
    })();
    if let Err(ref error) = download {
        let _ = index.finish(id, "failed", Some(&error.to_string()));
    }
    download
}

fn run_external(config: &Config, directory: &Path, raw: &str) -> Result<bool, DomainError> {
    // El descargador externo (p. ej. yt-dlp) recibe páginas con query; la
    // validación estricta de URL directa aplica solo a la descarga interna.
    let url = validate_external_url(raw)?;
    let executable = config
        .external_downloader
        .as_deref()
        .filter(|p| p.is_absolute() && p.is_file())
        .ok_or_else(|| {
            DomainError::ConfigError(
                "configurá external_downloader con la ruta absoluta a un ejecutable de confianza"
                    .into(),
            )
        })?;
    // En Windows un .bat/.cmd reintroduce cmd.exe; aceptar solo binarios.
    if cfg!(windows)
        && !executable
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
    {
        return Err(DomainError::ConfigError(
            "el descargador de Windows debe ser un binario .exe".into(),
        ));
    }
    fs::create_dir_all(directory).map_err(storage)?;
    let mut command = Command::new(executable);
    command
        .current_dir(directory)
        .env_remove("NIXOMUSIC_YOUTUBE_API_KEY")
        .args(audio_args(executable))
        .arg("--")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
        .status()
        .map(|status| status.success())
        .map_err(storage)
}

fn storage(err: impl std::fmt::Display) -> DomainError {
    DomainError::StorageError(err.to_string())
}
