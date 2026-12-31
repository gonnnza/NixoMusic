use std::{
    fs::OpenOptions,
    io::Write,
    path::{Path, PathBuf},
};

use lofty::config::ParseOptions;
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey};
use nixomusic_core::{
    AudioProperties, DomainError, MetadataProvider, MissingTag, TrackMetadata, TrackSource,
    clean_tag, normalize::parse_number, normalize::parse_year,
};
use serde::Serialize;

#[derive(Serialize)]
pub struct ArtworkInfo {
    pub mime_type: Option<String>,
    pub size_bytes: usize,
    pub path: PathBuf,
}

/// Copia solo la carátula embebida y nunca abre el audio para escritura.
pub fn extract_artwork(audio: &Path, output: &Path) -> Result<Option<ArtworkInfo>, DomainError> {
    let tagged = Probe::open(audio)
        .map_err(|error| read_err(audio, error))?
        .options(
            ParseOptions::new()
                .read_properties(false)
                .read_cover_art(true),
        )
        .read()
        .map_err(|error| parse_err(audio, error))?;
    let pictures = tagged.tags().iter().flat_map(|tag| tag.pictures());
    let picture = pictures
        .clone()
        .find(|picture| picture.pic_type() == lofty::picture::PictureType::CoverFront)
        .or_else(|| pictures.into_iter().next());
    let Some(picture) = picture else {
        return Ok(None);
    };
    if picture.data().len() > 16 * 1024 * 1024 {
        return Err(DomainError::StorageError(
            "la carátula embebida supera 16 MiB".into(),
        ));
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .map_err(|error| {
            DomainError::StorageError(format!("no se pudo crear {}: {error}", output.display()))
        })?;
    file.write_all(picture.data())
        .map_err(|error| DomainError::StorageError(error.to_string()))?;
    Ok(Some(ArtworkInfo {
        mime_type: picture.mime_type().map(|mime| mime.as_str().to_owned()),
        size_bytes: picture.data().len(),
        path: output.to_path_buf(),
    }))
}

/// Proveedor local de metadata basado en `lofty`; nunca escribe en el archivo.
#[derive(Debug, Default, Clone, Copy)]
pub struct LocalFileMetadataProvider;

impl MetadataProvider for LocalFileMetadataProvider {
    fn name(&self) -> &'static str {
        "local-file"
    }

    fn read(&self, source: &TrackSource) -> Result<TrackMetadata, DomainError> {
        let TrackSource::LocalPath(path) = source;
        let options = ParseOptions::new().read_cover_art(false);
        let tagged = Probe::open(path)
            .map_err(|err| read_err(path, err))?
            .options(options)
            .read()
            .map_err(|err| parse_err(path, err))?;

        let file_props = tagged.properties();
        let properties = AudioProperties {
            mime_type: mime_type(tagged.file_type()),
            codecs: codecs(tagged.file_type()),
            bitrate: file_props.overall_bitrate(),
            sample_rate: file_props.sample_rate(),
            content_length: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
            duration_secs: u32::try_from(file_props.duration().as_secs()).unwrap_or(u32::MAX),
        };

        let tag = tagged.primary_tag();
        let title = tag.and_then(|t| t.title()).and_then(|v| clean_tag(&v));
        let artist = tag.and_then(|t| t.artist()).and_then(|v| clean_tag(&v));
        let album = tag.and_then(|t| t.album()).and_then(|v| clean_tag(&v));
        let album_artist = tag
            .and_then(|t| t.get_string(ItemKey::AlbumArtist))
            .and_then(clean_tag);

        let track_number = tag
            .and_then(|t| t.track())
            .and_then(|v| u16::try_from(v).ok())
            .filter(|v| *v > 0)
            .or_else(|| {
                tag.and_then(|t| t.get_string(ItemKey::TrackNumber))
                    .and_then(|s| parse_number(Some(s)))
            });
        let disc_number = tag
            .and_then(|t| t.disk())
            .and_then(|v| u16::try_from(v).ok())
            .filter(|v| *v > 0)
            .or_else(|| {
                tag.and_then(|t| t.get_string(ItemKey::DiscNumber))
                    .and_then(|s| parse_number(Some(s)))
            });
        let year = tag
            .and_then(|t| t.date())
            .and_then(|d| (1..=9999).contains(&d.year).then_some(d.year))
            .or_else(|| {
                tag.and_then(|t| t.get_string(ItemKey::Year))
                    .and_then(|s| parse_year(Some(s)))
            });

        let mut missing_tags = Vec::new();
        if title.is_none() {
            missing_tags.push(MissingTag::Title);
        }
        if artist.is_none() {
            missing_tags.push(MissingTag::Artist);
        }
        if album.is_none() {
            missing_tags.push(MissingTag::Album);
        }
        if properties.duration_secs == 0 {
            missing_tags.push(MissingTag::ZeroDuration);
        }

        Ok(TrackMetadata {
            title,
            artist,
            album_artist,
            album,
            track_number,
            disc_number,
            year,
            properties,
            missing_tags,
        })
    }
}

fn mime_type(file_type: FileType) -> String {
    let mime = match file_type {
        FileType::Mpeg => "audio/mpeg",
        FileType::Flac => "audio/flac",
        FileType::Mp4 => "audio/mp4",
        FileType::Opus => "audio/opus",
        FileType::Vorbis => "audio/ogg",
        FileType::Wav => "audio/wav",
        FileType::Aac => "audio/aac",
        FileType::Aiff => "audio/aiff",
        FileType::Ape => "audio/ape",
        _ => "application/octet-stream",
    };
    mime.to_string()
}

fn codecs(file_type: FileType) -> Option<String> {
    let codec = match file_type {
        FileType::Mpeg => "MP3",
        FileType::Flac => "FLAC",
        FileType::Mp4 => "AAC",
        FileType::Opus => "Opus",
        FileType::Vorbis => "Vorbis",
        FileType::Wav => "PCM",
        FileType::Aac => "AAC",
        FileType::Aiff => "PCM",
        FileType::Ape => "APE",
        _ => return None,
    };
    Some(codec.to_string())
}

fn read_err(path: &Path, err: lofty::error::FileParseError) -> DomainError {
    DomainError::ReadError {
        path: path.to_path_buf(),
        source: Box::new(err),
    }
}

fn parse_err(path: &Path, err: lofty::error::FileParseError) -> DomainError {
    DomainError::ParseError {
        path: path.to_path_buf(),
        source: Box::new(err),
    }
}
