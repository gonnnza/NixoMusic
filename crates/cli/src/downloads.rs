use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use nixomusic_catalog::downloads::{Download, DownloadIndex, DownloadSong};
use nixomusic_core::DomainError;
use nixomusic_io::{
    Config,
    downloads::{
        Url, already_published, publish, safe_name_char, transfer, transfer_youtube, validate_name,
        validate_source, write_tags, write_tags_with_cover, youtube_video_id,
    },
    innertube::{InnertubeTrack, load_cover_jpeg},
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
            remove(&root, &index, *id)?;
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

fn remove_if_present(path: &Path) -> Result<(), DomainError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(storage(error)),
    }
}

pub fn remove(root: &Path, index: &DownloadIndex, id: i64) -> Result<(), DomainError> {
    index.get(id)?;
    let folder = root.join(id.to_string());
    fs::create_dir_all(&folder).map_err(storage)?;
    let _lock = lock_job(&folder)?;
    let item = index.get(id)?;
    validate_name(&item.name)?;
    let target = destination(root, &item);
    if item
        .song
        .as_ref()
        .is_some_and(|song| song.thumbnail.is_some())
    {
        if item.state == "complete" || already_published(&folder.join("audio.part"), &target) {
            remove_if_present(&target.with_extension("jpg"))?;
        }
        remove_if_present(&folder.join("cover.part"))?;
    }
    remove_if_present(&target)?;
    remove_if_present(&folder.join("audio.part"))?;
    index.remove(id)
}

pub fn enqueue_songs(
    index: &mut DownloadIndex,
    tracks: &[InnertubeTrack],
) -> Result<Vec<i64>, DomainError> {
    let songs = tracks
        .iter()
        .map(song_download)
        .collect::<Result<Vec<_>, _>>()?;
    index.enqueue_song_batch(&songs)
}

fn song_download(track: &InnertubeTrack) -> Result<(String, String, DownloadSong), DomainError> {
    youtube_video_id(&track.url)
        .ok_or_else(|| DomainError::ConfigError("URL de YouTube Music inválida".into()))?;
    let song = DownloadSong {
        title: song_text(&track.title).unwrap_or_else(|| "Canción".into()),
        artist: song_text(&track.artists.join(", ")),
        artists: track
            .artists
            .iter()
            .filter_map(|artist| song_text(artist))
            .collect(),
        album: track.album.as_deref().and_then(song_text),
        album_id: track.album_id.clone(),
        thumbnail: track.thumbnail.clone(),
    };
    let name = song_filename(&song);
    validate_name(&name)?;
    Ok((name, track.url.clone(), song))
}

fn prefix(value: &str, max_bytes: usize) -> &str {
    let mut end = value.len().min(max_bytes);
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    &value[..end]
}

fn song_text(text: &str) -> Option<String> {
    let text: String = text
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect();
    let text = prefix(text.trim(), 1024).trim_end();
    (!text.is_empty()).then(|| text.to_owned())
}

fn name_part(text: &str, max_bytes: usize) -> String {
    let safe: String = text
        .chars()
        .map(|ch| if safe_name_char(ch) { ch } else { ' ' })
        .collect();
    let words = safe.split_whitespace().collect::<Vec<_>>().join(" ");
    prefix(words.trim_start_matches(['.', ' ']), max_bytes)
        .trim_end_matches(['.', ' '])
        .to_owned()
}

fn song_filename(song: &DownloadSong) -> String {
    // Cada descarga tiene su propia carpeta: no hace falta un ID en el nombre.
    let artist = song
        .artist
        .as_deref()
        .map_or_else(String::new, |value| name_part(value, 72));
    let title = name_part(&song.title, 165 - artist.len() - 3);
    let title = if title.is_empty() { "Canción" } else { &title };
    let name = if artist.is_empty() {
        format!("{title}.mp3")
    } else {
        format!("{artist} - {title}.mp3")
    };
    if validate_name(&name).is_ok() {
        name
    } else {
        format!("Canción - {name}")
    }
}

pub fn display_name(download: &Download) -> &str {
    if download.song.is_some() {
        download.name.strip_suffix(".mp3").unwrap_or(&download.name)
    } else {
        &download.name
    }
}

pub fn resume(root: &Path, index: &DownloadIndex, id: i64) -> Result<Download, DomainError> {
    resume_until(root, index, id, || false)
}

pub fn resume_until(
    root: &Path,
    index: &DownloadIndex,
    id: i64,
    cancelled: impl Fn() -> bool,
) -> Result<Download, DomainError> {
    let initial = index.get(id)?;
    let direct_url = if youtube_video_id(&initial.url).is_some() {
        None
    } else {
        Some(validate_source(&initial.url)?)
    };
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
    resume_locked(index, &current, &part, &target, direct_url, cancelled)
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

/// Guarda el mismo JPEG que se incrustó en el MP3, sin sobrescribir una imagen existente.
/// Devuelve la ruta solo si esta llamada publicó el archivo.
fn save_cover(target: &Path, jpeg: &[u8]) -> Result<Option<PathBuf>, DomainError> {
    let destination = target.with_extension("jpg");
    let part = target.with_file_name("cover.part");
    remove_if_present(&part)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&part)
        .map_err(storage)?;
    let result = (|| {
        file.write_all(jpeg).map_err(storage)?;
        file.sync_all().map_err(storage)?;
        drop(file);
        match fs::hard_link(&part, &destination) {
            Ok(()) => Ok(Some(destination)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                // Permite retomar si la portada se publicó justo antes de una interrupción.
                let mut existing = Vec::new();
                fs::File::open(&destination)
                    .map_err(storage)?
                    .take(jpeg.len() as u64 + 1)
                    .read_to_end(&mut existing)
                    .map_err(storage)?;
                if existing != jpeg {
                    return Err(storage("ya existe una imagen distinta; no se sobrescribió"));
                }
                Ok(None)
            }
            Err(error) => Err(storage(error)),
        }
    })();
    let _ = fs::remove_file(&part);
    result
}

fn resume_locked(
    index: &DownloadIndex,
    current: &Download,
    part: &Path,
    target: &Path,
    direct_url: Option<Url>,
    cancelled: impl Fn() -> bool,
) -> Result<Download, DomainError> {
    let id = current.id;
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
    if cancelled() {
        return index.finish(id, "paused", None);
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
        let is_youtube = direct_url.is_none();
        let completed = if let Some(url) = direct_url {
            transfer(url, &mut file, validator, |progress| {
                index.progress(
                    id,
                    progress.bytes as i64,
                    Some(progress.total as i64),
                    progress.etag,
                )?;
                Ok(!cancelled() && !index.get(id)?.pause_requested)
            })?
        } else {
            let mut previous = None;
            transfer_youtube(&current.url, &file, |bytes| {
                if previous != Some(bytes) {
                    index.progress(id, bytes as i64, None, None)?;
                    previous = Some(bytes);
                }
                Ok(!cancelled() && !index.get(id)?.pause_requested)
            })?
        };
        file.sync_all().map_err(storage)?;
        drop(file);
        if !completed || cancelled() || index.get(id)?.pause_requested {
            return index.finish(id, "paused", None);
        }
        let cover = if let Some(song) = &current.song {
            let cover = song.thumbnail.as_deref().and_then(load_cover_jpeg);
            if cancelled() || index.get(id)?.pause_requested {
                return index.finish(id, "paused", None);
            }
            write_tags_with_cover(
                part,
                Some(&song.title),
                song.artist.as_deref(),
                song.album.as_deref(),
                cover.as_deref(),
            )?;
            cover
        } else {
            None
        };
        if cancelled() || index.get(id)?.pause_requested {
            return index.finish(id, "paused", None);
        }
        if is_youtube {
            let bytes = fs::metadata(part).map_err(storage)?.len() as i64;
            index.progress(id, bytes, Some(bytes), None)?;
        }
        let published_cover = cover
            .as_deref()
            .map(|jpeg| save_cover(target, jpeg))
            .transpose()?
            .flatten();
        if let Err(error) = publish(part, target) {
            if let Some(path) = published_cover {
                let _ = fs::remove_file(path);
            }
            return Err(error);
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn song_cover_is_saved_next_to_audio_and_removed_with_the_download() {
        let root = tempfile::tempdir().unwrap();
        let index = DownloadIndex::open(root.path()).unwrap();
        let item = index
            .enqueue_song(
                "Artista - Canción.mp3",
                "https://music.youtube.com/watch?v=wU26xVT_vBU",
                &DownloadSong {
                    title: "Canción".into(),
                    artist: Some("Artista".into()),
                    artists: vec!["Artista".into()],
                    album: None,
                    album_id: None,
                    thumbnail: Some("https://i.ytimg.com/vi/wU26xVT_vBU/hqdefault.jpg".into()),
                },
            )
            .unwrap();
        let target = destination(root.path(), &item);
        fs::create_dir(target.parent().unwrap()).unwrap();
        fs::write(&target, b"audio").unwrap();

        let jpeg = b"\xff\xd8\xff\xe0test\xff\xd9";
        let cover = save_cover(&target, jpeg).unwrap().unwrap();
        assert_eq!(cover.file_name().unwrap(), "Artista - Canción.jpg");
        assert_eq!(fs::read(&cover).unwrap(), jpeg);
        assert_eq!(save_cover(&target, jpeg).unwrap(), None);
        assert!(save_cover(&target, b"another image").is_err());
        assert_eq!(fs::read(&cover).unwrap(), jpeg);
        assert!(!target.with_file_name("cover.part").exists());

        index.finish(item.id, "complete", None).unwrap();
        remove(root.path(), &index, item.id).unwrap();
        assert!(!target.exists() && !cover.exists());
    }

    #[test]
    fn removal_respects_the_transfer_lock_and_deletes_only_the_selected_download() {
        let root = tempfile::tempdir().unwrap();
        let index = DownloadIndex::open(root.path()).unwrap();
        let first = index
            .enqueue("one.mp3", "https://example.org/a.mp3")
            .unwrap();
        let other = index
            .enqueue("two.mp3", "https://example.org/b.mp3")
            .unwrap();
        let target = destination(root.path(), &first);
        let folder = target.parent().unwrap();
        fs::create_dir(folder).unwrap();
        let part = folder.join("audio.part");
        fs::write(&target, b"audio").unwrap();
        fs::write(&part, b"partial").unwrap();
        let lock = lock_job(folder).unwrap();
        assert!(remove(root.path(), &index, first.id).is_err());
        assert!(target.is_file() && part.is_file());
        drop(lock);

        remove(root.path(), &index, first.id).unwrap();
        assert!(!target.exists() && !part.exists());
        assert_eq!(index.list().unwrap()[0].id, other.id);
    }

    #[test]
    fn song_downloads_use_only_a_safe_artist_and_title_in_the_filename() {
        let root = tempfile::tempdir().unwrap();
        let mut index = DownloadIndex::open(root.path()).unwrap();
        let track = InnertubeTrack {
            title: "Canción / acústica".into(),
            artists: vec!["Björk".into(), "José González".into()],
            artist_refs: vec![],
            video_id: "wU26xVT_vBU".into(),
            url: "https://music.youtube.com/watch?v=wU26xVT_vBU".into(),
            album: None,
            album_id: None,
            duration_secs: None,
            thumbnail: None,
        };
        let ids = enqueue_songs(&mut index, std::slice::from_ref(&track)).unwrap();
        let queued = index.get(ids[0]).unwrap();
        assert_eq!(queued.name, "Björk, José González - Canción acústica.mp3");
        assert_eq!(queued.song.unwrap().title, "Canción / acústica");
        assert!(!queued.name.contains(&track.video_id));
    }
}
