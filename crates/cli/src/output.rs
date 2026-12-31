use std::path::Path;

use nixomusic_core::TrackMetadata;
use serde::Serialize;

use crate::args::OutputFormat;

#[derive(Serialize)]
struct FormatOutput<'a> {
    mime_type: &'a str,
    codecs: Option<&'a str>,
    bitrate: Option<u32>,
    sample_rate: Option<u32>,
    content_length: u64,
}

/// Forma exacta del contrato `contracts/cli.md` para `inspect`.
#[derive(Serialize)]
struct InspectOutput<'a> {
    path: String,
    title: Option<&'a str>,
    artist: Option<&'a str>,
    album_artist: Option<&'a str>,
    album: Option<&'a str>,
    track_number: Option<u16>,
    disc_number: Option<u16>,
    year: Option<u16>,
    duration_secs: u32,
    missing_tags: Vec<&'a str>,
    format: FormatOutput<'a>,
    artwork: Option<String>,
}

fn to_output<'a>(path: &Path, metadata: &'a TrackMetadata) -> InspectOutput<'a> {
    let props = &metadata.properties;
    InspectOutput {
        path: path.display().to_string(),
        title: metadata.title.as_deref(),
        artist: metadata.artist.as_deref(),
        album_artist: metadata.album_artist.as_deref(),
        album: metadata.album.as_deref(),
        track_number: metadata.track_number,
        disc_number: metadata.disc_number,
        year: metadata.year,
        duration_secs: props.duration_secs,
        missing_tags: metadata.missing_tags.iter().map(|t| t.as_str()).collect(),
        format: FormatOutput {
            mime_type: &props.mime_type,
            codecs: props.codecs.as_deref(),
            bitrate: props.bitrate,
            sample_rate: props.sample_rate,
            content_length: props.content_length,
        },
        artwork: None,
    }
}

pub fn print_inspect(
    format: OutputFormat,
    path: &Path,
    metadata: &TrackMetadata,
) -> Result<(), serde_json::Error> {
    match format {
        OutputFormat::Human => {
            println!("Path:    {}", path.display());
            println!("Title:   {}", metadata.title.as_deref().unwrap_or("-"));
            println!("Artist:  {}", metadata.artist.as_deref().unwrap_or("-"));
            println!("Album:   {}", metadata.album.as_deref().unwrap_or("-"));
            println!(
                "Year:    {}",
                metadata.year.map_or("-".to_string(), |y| y.to_string())
            );
            println!(
                "Track:   {}",
                metadata
                    .track_number
                    .map_or("-".to_string(), |n| n.to_string())
            );
            println!(
                "Disc:    {}",
                metadata
                    .disc_number
                    .map_or("-".to_string(), |n| n.to_string())
            );
            println!("Duration: {} s", metadata.properties.duration_secs);
            println!("Format:  {}", metadata.properties.mime_type);
            if !metadata.missing_tags.is_empty() {
                let tags: Vec<&str> = metadata.missing_tags.iter().map(|t| t.as_str()).collect();
                println!("Missing: {}", tags.join(", "));
            }
            Ok(())
        }
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&to_output(path, metadata))?
            );
            Ok(())
        }
        OutputFormat::Jsonl => {
            println!("{}", serde_json::to_string(&to_output(path, metadata))?);
            Ok(())
        }
    }
}
