use std::{
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom, Write},
    path::Path,
    process::Stdio,
    thread,
    time::{Duration, Instant},
};

use crate::youtube_audio::{Pipeline, downloader, ffmpeg};
use lofty::{
    config::{ParseOptions, WriteOptions},
    file::{BoundTaggedFile, FileType, TaggedFileExt},
    picture::{Picture, PictureType},
    probe::Probe,
    tag::{Accessor, Tag},
};
use nixomusic_core::DomainError;
pub use reqwest::Url;
use reqwest::{
    blocking::Client,
    header::{
        ACCEPT_ENCODING, CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_RANGE, ETAG, HeaderMap,
        IF_RANGE, RANGE,
    },
    redirect::Policy,
};

const MAX_AUDIO_BYTES: u64 = 1024 * 1024 * 1024;
const CHECKPOINT_BYTES: u64 = 256 * 1024;
const FORMATS: &[&str] = &["mp3", "wav", "flac", "m4a", "ogg", "opus"];

pub fn youtube_video_id(url: &str) -> Option<&str> {
    crate::youtube_audio::video_id(url)
}

/// Extrae un MP3 a un archivo parcial. Al pausar una página de YouTube, el
/// próximo intento comienza de cero: no hay un recurso MP3 fijo para reanudar.
pub fn transfer_youtube(
    url: &str,
    file: &File,
    mut checkpoint: impl FnMut(u64) -> Result<bool, DomainError>,
) -> Result<bool, DomainError> {
    if !checkpoint(0)? {
        return Ok(false);
    }
    file.set_len(0).map_err(storage)?;
    let mut encoder = ffmpeg();
    encoder.args(["-c:a", "libmp3lame", "-q:a", "2", "-f", "mp3", "pipe:1"]);
    let mut destination = file.try_clone().map_err(storage)?;
    destination.rewind().map_err(storage)?;
    let output = Stdio::from(destination);
    let mut pipeline = Pipeline::spawn(downloader(url)?, encoder, output)?;
    let mut last_size = 0;
    let mut last_progress = Instant::now();
    loop {
        let size = file.metadata().map_err(storage)?.len();
        if size > MAX_AUDIO_BYTES {
            return Err(storage("la descarga excede el límite de 1 GiB"));
        }
        if !checkpoint(size)? {
            return Ok(false);
        }
        if let Some(result) = pipeline.outcome() {
            result.map_err(storage)?;
            let final_size = file.metadata().map_err(storage)?.len();
            if final_size == 0 || final_size > MAX_AUDIO_BYTES {
                return Err(storage("la descarga no produjo un MP3 de tamaño válido"));
            }
            return checkpoint(final_size);
        }
        if size != last_size {
            last_size = size;
            last_progress = Instant::now();
        } else if last_progress.elapsed() >= Duration::from_secs(45) {
            return Err(storage("la descarga no recibió audio durante 45 segundos"));
        }
        thread::sleep(Duration::from_millis(200));
    }
}

pub fn validate_source(raw: &str) -> Result<Url, DomainError> {
    let url = Url::parse(raw).map_err(|_| config("URL inválida"))?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(config(
            "se requiere una URL directa HTTPS sin credenciales, parámetros ni fragmento",
        ));
    }
    Ok(url)
}

pub fn safe_name_char(ch: char) -> bool {
    !ch.is_control()
        && !matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
            | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

pub fn validate_name(name: &str) -> Result<(), DomainError> {
    let extension = Path::new(name).extension().and_then(|x| x.to_str());
    let safe = !name.is_empty()
        && name.len() <= 180
        && name.trim() == name
        && !name.starts_with('.')
        && name.chars().all(safe_name_char);
    let reserved_windows = matches!(
        name.split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_ascii_uppercase()
            .as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "COM¹"
            | "COM²"
            | "COM³"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
            | "LPT¹"
            | "LPT²"
            | "LPT³"
    );
    if !safe || reserved_windows || !extension.is_some_and(|ext| FORMATS.contains(&ext)) {
        return Err(config(
            "indicá un nombre simple, por ejemplo cancion.flac, cancion.mp3 o cancion.wav",
        ));
    }
    Ok(())
}

pub struct Progress<'a> {
    pub bytes: u64,
    pub total: u64,
    pub etag: Option<&'a str>,
}

#[derive(Debug, PartialEq, Eq)]
struct TransferPlan {
    offset: u64,
    total: u64,
    etag: Option<String>,
}

/// Devuelve `true` si finalizó y `false` si la pausa fue solicitada.
pub fn transfer(
    url: Url,
    file: &mut File,
    saved_etag: Option<&str>,
    checkpoint: impl FnMut(Progress<'_>) -> Result<bool, DomainError>,
) -> Result<bool, DomainError> {
    let client = Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(600))
        .user_agent(concat!("NixoMusic/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| network("no se pudo inicializar el cliente"))?;
    transfer_with_client(&client, url, file, saved_etag, checkpoint)
}

fn transfer_with_client(
    client: &Client,
    url: Url,
    file: &mut File,
    saved_etag: Option<&str>,
    mut checkpoint: impl FnMut(Progress<'_>) -> Result<bool, DomainError>,
) -> Result<bool, DomainError> {
    let size = file.metadata().map_err(storage)?.len();
    let resume = saved_etag.filter(|etag| size > 0 && size < MAX_AUDIO_BYTES && is_strong(etag));
    let mut request = client.get(url).header(ACCEPT_ENCODING, "identity");
    if let Some(etag) = resume {
        request = request
            .header(RANGE, format!("bytes={size}-"))
            .header(IF_RANGE, etag);
    }
    let mut response = request
        .send()
        .map_err(|_| network("no se pudo abrir la URL de audio"))?;
    let plan = plan_response(response.status().as_u16(), response.headers(), size, resume)?;
    if plan.offset == 0 {
        file.set_len(0).map_err(storage)?;
    }
    file.seek(SeekFrom::Start(plan.offset)).map_err(storage)?;
    copy_audio(&mut response, file, &plan, &mut checkpoint)
}

fn copy_audio(
    source: &mut impl Read,
    destination: &mut impl Write,
    plan: &TransferPlan,
    checkpoint: &mut impl FnMut(Progress<'_>) -> Result<bool, DomainError>,
) -> Result<bool, DomainError> {
    let mut bytes = plan.offset;
    let report = |bytes| Progress {
        bytes,
        total: plan.total,
        etag: plan.etag.as_deref(),
    };
    if !checkpoint(report(bytes))? {
        return Ok(false);
    }
    let mut previous = bytes;
    let mut buffer = [0u8; 32 * 1024];
    loop {
        let read = match source.read(&mut buffer) {
            Ok(n) => n,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => {
                checkpoint(report(bytes))?;
                return Err(network("transferencia interrumpida; usá download resume"));
            }
        };
        if read == 0 {
            break;
        }
        if bytes + read as u64 > plan.total {
            return Err(network("el servidor envió más bytes que los declarados"));
        }
        destination.write_all(&buffer[..read]).map_err(storage)?;
        bytes += read as u64;
        if bytes - previous >= CHECKPOINT_BYTES {
            if !checkpoint(report(bytes))? {
                return Ok(false);
            }
            previous = bytes;
        }
    }
    let active = checkpoint(report(bytes))?;
    if bytes != plan.total && active {
        return Err(network("archivo incompleto; usá download resume"));
    }
    Ok(active)
}

fn plan_response(
    status: u16,
    headers: &HeaderMap,
    size: u64,
    resume: Option<&str>,
) -> Result<TransferPlan, DomainError> {
    if headers
        .get(CONTENT_ENCODING)
        .is_some_and(|encoding| encoding != "identity")
    {
        return Err(network(
            "el servidor aplicó una codificación no compatible con reanudación",
        ));
    }
    let length = headers
        .get(CONTENT_LENGTH)
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|&n| (1..=MAX_AUDIO_BYTES).contains(&n))
        .ok_or_else(|| network("se requiere Content-Length entre 1 B y 1 GiB"))?;
    let etag = headers
        .get(ETAG)
        .and_then(|h| h.to_str().ok())
        .filter(|etag| is_strong(etag));
    let (offset, total) = match status {
        200 => (0, length),
        206 if etag.is_some() && etag == resume => {
            let (start, end, total) = headers
                .get(CONTENT_RANGE)
                .and_then(|h| h.to_str().ok())
                .and_then(parse_range)
                .ok_or_else(|| network("Content-Range inválido"))?;
            if start != size
                || total > MAX_AUDIO_BYTES
                || end.checked_add(1) != Some(total)
                || total.checked_sub(start) != Some(length)
            {
                return Err(network(
                    "el rango recibido no coincide con la descarga pendiente",
                ));
            }
            (size, total)
        }
        _ => {
            return Err(network(
                "el servidor rechazó la URL o el rango; usá una URL directa autorizada",
            ));
        }
    };
    Ok(TransferPlan {
        offset,
        total,
        etag: etag.map(str::to_string),
    })
}

fn is_strong(etag: &str) -> bool {
    etag.len() >= 2 && etag.starts_with('"') && etag.ends_with('"')
}

fn parse_range(value: &str) -> Option<(u64, u64, u64)> {
    let (range, total) = value.strip_prefix("bytes ")?.split_once('/')?;
    let (start, end) = range.split_once('-')?;
    Some((start.parse().ok()?, end.parse().ok()?, total.parse().ok()?))
}

pub fn publish(part: &Path, destination: &Path) -> Result<(), DomainError> {
    let expected = FileType::from_path(destination)
        .ok_or_else(|| config("extensión de audio no reconocida"))?;
    let source = File::open(part).map_err(storage)?;
    let tagged = Probe::new(BufReader::new(source))
        .options(ParseOptions::new().read_tags(false).read_cover_art(false))
        .guess_file_type()
        .map_err(storage)?
        .read()
        .map_err(|_| network("el archivo recibido no es audio válido"))?;
    if expected != tagged.file_type() {
        return Err(network("el formato recibido no coincide con la extensión"));
    }
    std::fs::hard_link(part, destination).map_err(storage)
}

pub fn already_published(part: &Path, destination: &Path) -> bool {
    same_file::is_same_file(part, destination).unwrap_or(false)
}

pub fn write_tags(
    path: &Path,
    title: Option<&str>,
    artist: Option<&str>,
    album: Option<&str>,
) -> Result<(), DomainError> {
    write_tags_with_cover(path, title, artist, album, None)
}

pub fn write_tags_with_cover(
    path: &Path,
    title: Option<&str>,
    artist: Option<&str>,
    album: Option<&str>,
    cover: Option<&[u8]>,
) -> Result<(), DomainError> {
    let fields = [title, artist, album];
    if (fields.iter().all(Option::is_none) && cover.is_none())
        || fields.iter().flatten().any(|value| {
            value.trim().is_empty() || value.len() > 1024 || value.chars().any(char::is_control)
        })
    {
        return Err(config(
            "indicá al menos un tag de texto entre 1 y 1024 bytes",
        ));
    }
    let picture = cover
        .map(|mut bytes| Picture::from_reader(&mut bytes).map_err(storage))
        .transpose()?;
    let folder = path
        .parent()
        .ok_or_else(|| config("ruta de audio inválida"))?;
    let mut temporary = tempfile::NamedTempFile::new_in(folder).map_err(storage)?;
    std::io::copy(&mut File::open(path).map_err(storage)?, &mut temporary).map_err(storage)?;
    temporary.as_file_mut().rewind().map_err(storage)?;
    {
        let mut audio = BoundTaggedFile::read_from(temporary.as_file_mut(), ParseOptions::new())
            .map_err(storage)?;
        if audio.primary_tag().is_none() {
            let tag = Tag::new(audio.primary_tag_type());
            audio.insert_tag(tag);
        }
        let tag = audio
            .primary_tag_mut()
            .ok_or_else(|| config("ese formato no permite editar tags"))?;
        if let Some(title) = title {
            tag.set_title(title.into());
        }
        if let Some(artist) = artist {
            tag.set_artist(artist.into());
        }
        if let Some(album) = album {
            tag.set_album(album.into());
        }
        if let Some(mut picture) = picture {
            picture.set_pic_type(PictureType::CoverFront);
            tag.remove_picture_type(PictureType::CoverFront);
            tag.push_picture(picture);
        }
        audio.save(WriteOptions::default()).map_err(storage)?;
    }
    temporary.as_file().sync_all().map_err(storage)?;
    temporary.persist(path).map_err(|err| storage(err.error))?;
    Ok(())
}

fn config(message: &str) -> DomainError {
    DomainError::ConfigError(message.into())
}

fn network(message: &'static str) -> DomainError {
    DomainError::ProviderError {
        provider: "descarga HTTPS",
        message,
    }
}

fn storage(err: impl std::fmt::Display) -> DomainError {
    DomainError::StorageError(err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unsafe_names_and_sources() {
        for name in [
            "../track.mp3",
            "folder/track.mp3",
            "folder\\track.mp3",
            "track:stream.mp3",
            "NUL.mp3",
            "COM¹ .mp3",
            "html.txt",
            ".hidden.flac",
        ] {
            assert!(validate_name(name).is_err());
        }
        assert!(validate_name("mi-track_2.flac").is_ok());
        assert!(validate_name("Intérprete - Canción.mp3").is_ok());
        assert!(validate_source("https://example.org/track.flac").is_ok());
        for url in [
            "https://a:b@example.org/a.flac",
            "file:///music/a.flac",
            "https://example.org/a?secret=1",
        ] {
            assert!(validate_source(url).is_err());
        }
    }

    #[test]
    fn range_requires_matching_strong_validator_and_exact_offset() {
        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_LENGTH, "6".parse().unwrap());
        headers.insert(CONTENT_RANGE, "bytes 4-9/10".parse().unwrap());
        headers.insert(ETAG, "\"v1\"".parse().unwrap());
        let plan = plan_response(206, &headers, 4, Some("\"v1\"")).unwrap();
        assert_eq!((plan.offset, plan.total), (4, 10));
        assert!(plan_response(206, &headers, 3, Some("\"v1\"")).is_err());
        assert!(plan_response(206, &headers, 4, Some("\"v2\"")).is_err());
        assert_eq!(
            plan_response(200, &headers, 4, Some("\"v2\""))
                .unwrap()
                .offset,
            0
        );
    }

    #[test]
    fn can_pause_then_resume_from_exact_byte() {
        let data = vec![9; (CHECKPOINT_BYTES * 2) as usize];
        let mut output = Vec::new();
        let mut plan = TransferPlan {
            offset: 0,
            total: data.len() as u64,
            etag: Some("\"v1\"".into()),
        };
        assert!(
            !copy_audio(&mut data.as_slice(), &mut output, &plan, &mut |p| Ok(p
                .bytes
                < CHECKPOINT_BYTES))
            .unwrap()
        );
        plan.offset = output.len() as u64;
        assert_eq!(plan.offset, CHECKPOINT_BYTES);
        assert!(
            copy_audio(
                &mut &data[plan.offset as usize..],
                &mut output,
                &plan,
                &mut |_| Ok(true)
            )
            .unwrap()
        );
        assert_eq!(output, data);
    }

    #[test]
    fn http_transfer_resumes_after_disconnection_and_preserves_tags() {
        use nixomusic_core::{MetadataProvider, TrackSource};
        use std::{io::BufRead, net::TcpListener, thread};

        let samples = 800_000u32;
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + samples).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        for value in [16u32, 0x0001_0001, 8000, 8000, 0x0008_0001] {
            wav.extend_from_slice(&value.to_le_bytes());
        }
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&samples.to_le_bytes());
        wav.resize(44 + samples as usize, 128);
        let payload = wav.clone();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = Url::parse(&format!(
            "http://{}/sample.wav",
            listener.local_addr().unwrap()
        ))
        .unwrap();
        let total = payload.len();
        let halfway = total / 2;
        let serve = thread::spawn(move || {
            for index in 0..2 {
                let (mut socket, _) = listener.accept().unwrap();
                let mut headers = String::new();
                let mut reader = BufReader::new(&mut socket);
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                    headers.push_str(&line.to_ascii_lowercase());
                }
                if index == 0 {
                    write!(socket, "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nETag: \"fixture\"\r\nConnection: close\r\n\r\n").unwrap();
                    socket.write_all(&payload[..halfway]).unwrap();
                } else {
                    assert!(headers.contains(&format!("range: bytes={halfway}-")));
                    assert!(headers.contains("if-range: \"fixture\""));
                    write!(socket, "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {halfway}-{}/{total}\r\nETag: \"fixture\"\r\nConnection: close\r\n\r\n", total-halfway, total-1).unwrap();
                    socket.write_all(&payload[halfway..]).unwrap();
                }
            }
        });
        let client = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let partial = dir.path().join("audio.part");
        let mut file = std::fs::OpenOptions::new()
            .create_new(true)
            .read(true)
            .write(true)
            .open(&partial)
            .unwrap();
        assert!(transfer_with_client(&client, url.clone(), &mut file, None, |_| Ok(true)).is_err());
        assert_eq!(file.metadata().unwrap().len(), halfway as u64);
        assert!(
            transfer_with_client(&client, url, &mut file, Some("\"fixture\""), |_| Ok(true))
                .unwrap()
        );
        serve.join().unwrap();
        drop(file);
        let completed = dir.path().join("sample.wav");
        publish(&partial, &completed).unwrap();
        assert_eq!(std::fs::read(&completed).unwrap(), wav);
        assert!(publish(&partial, &completed).is_err());
        write_tags(&completed, Some("Test track"), Some("Test artist"), None).unwrap();
        let metadata = crate::LocalFileMetadataProvider
            .read(&TrackSource::LocalPath(completed))
            .unwrap();
        assert_eq!(metadata.title.as_deref(), Some("Test track"));
        assert_eq!(metadata.artist.as_deref(), Some("Test artist"));
        assert_eq!(std::fs::read(partial).unwrap(), wav);
    }
}
