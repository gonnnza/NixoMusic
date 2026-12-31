use std::path::Path;

use nixomusic_app::usecases::audit::AuditReport;
use nixomusic_catalog::{ScanStats, TrackDetail, TrackSummary};
use nixomusic_core::TrackMetadata;
use nixomusic_io::local_metadata::ArtworkInfo;
use serde::Serialize;

use crate::args::OutputFormat;

pub fn print_document(
    format: OutputFormat,
    value: &impl Serialize,
) -> Result<(), serde_json::Error> {
    let rendered = match format {
        OutputFormat::Human | OutputFormat::Json => serde_json::to_string_pretty(value)?,
        OutputFormat::Jsonl => serde_json::to_string(value)?,
    };
    println!("{rendered}");
    Ok(())
}

pub fn print_audit(format: OutputFormat, report: &AuditReport) -> Result<(), serde_json::Error> {
    if format == OutputFormat::Human {
        println!(
            "Checked: {} | issues: {}",
            report.checked,
            report.issues.len()
        );
        for issue in &report.issues {
            println!("{} | {} | {}", issue.code, issue.path, issue.message);
        }
        Ok(())
    } else {
        print_document(format, report)
    }
}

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
    size_bytes: u64,
    missing_tags: Vec<&'a str>,
    format: FormatOutput<'a>,
    artwork: Option<&'a ArtworkInfo>,
}

fn to_output<'a>(
    path: &Path,
    metadata: &'a TrackMetadata,
    artwork: Option<&'a ArtworkInfo>,
) -> InspectOutput<'a> {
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
        size_bytes: props.content_length,
        missing_tags: metadata.missing_tags.iter().map(|t| t.as_str()).collect(),
        format: FormatOutput {
            mime_type: &props.mime_type,
            codecs: props.codecs.as_deref(),
            bitrate: props.bitrate,
            sample_rate: props.sample_rate,
            content_length: props.content_length,
        },
        artwork,
    }
}

pub fn print_inspect(
    format: OutputFormat,
    path: &Path,
    metadata: &TrackMetadata,
    artwork: Option<&ArtworkInfo>,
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
            if let Some(artwork) = artwork {
                println!(
                    "Portada:  {} ({} B)",
                    artwork.path.display(),
                    artwork.size_bytes
                );
            }
            if !metadata.missing_tags.is_empty() {
                let tags: Vec<&str> = metadata.missing_tags.iter().map(|t| t.as_str()).collect();
                println!("Missing: {}", tags.join(", "));
            }
            Ok(())
        }
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&to_output(path, metadata, artwork))?
            );
            Ok(())
        }
        OutputFormat::Jsonl => {
            println!(
                "{}",
                serde_json::to_string(&to_output(path, metadata, artwork))?
            );
            Ok(())
        }
    }
}

pub fn print_scan(format: OutputFormat, stats: &ScanStats) -> Result<(), serde_json::Error> {
    match format {
        OutputFormat::Human => {
            println!(
                "Scanned: {} | inserted: {} | updated: {} | unchanged: {} | removed: {} | errors: {}",
                stats.scanned,
                stats.inserted,
                stats.updated,
                stats.unchanged,
                stats.removed,
                stats.errors.len()
            );
            for err in &stats.errors {
                eprintln!("  {} {}: {}", err.code, err.path, err.message);
            }
            Ok(())
        }
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(stats)?);
            Ok(())
        }
        OutputFormat::Jsonl => {
            println!("{}", serde_json::to_string(stats)?);
            Ok(())
        }
    }
}

pub fn print_list(format: OutputFormat, tracks: &[TrackSummary]) -> Result<(), serde_json::Error> {
    match format {
        OutputFormat::Human => {
            for track in tracks {
                println!(
                    "{} | {} | {} | {} | {} | {}s",
                    track.id,
                    track.title,
                    track.artists.join("; "),
                    track.album.as_deref().unwrap_or("-"),
                    track.year.map_or("-".to_string(), |y| y.to_string()),
                    track.duration_secs
                );
            }
            Ok(())
        }
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(tracks)?);
            Ok(())
        }
        OutputFormat::Jsonl => {
            for track in tracks {
                println!("{}", serde_json::to_string(track)?);
            }
            Ok(())
        }
    }
}

#[derive(Serialize)]
struct InfoOutput<'a> {
    #[serde(flatten)]
    summary: &'a TrackSummary,
    album_artist: Option<&'a String>,
    track_number: Option<u16>,
    disc_number: Option<u16>,
    size_bytes: u64,
    date_modified: i64,
    is_local: bool,
    date_added: &'a str,
    artwork_path: Option<&'a String>,
    fingerprint: &'a str,
    format: Option<&'a nixomusic_catalog::FormatInfo>,
}

pub(crate) fn info_document(detail: &TrackDetail) -> impl Serialize + '_ {
    InfoOutput {
        summary: &detail.summary,
        album_artist: detail.album_artist.as_ref(),
        track_number: detail.track_number,
        disc_number: detail.disc_number,
        size_bytes: detail.size_bytes,
        date_modified: detail.date_modified,
        is_local: detail.is_local,
        date_added: &detail.date_added,
        artwork_path: detail.artwork_path.as_ref(),
        fingerprint: &detail.fingerprint,
        format: detail.format.as_ref(),
    }
}

pub fn print_info(format: OutputFormat, detail: &TrackDetail) -> Result<(), serde_json::Error> {
    let output = info_document(detail);
    match format {
        OutputFormat::Human => {
            println!("Title:    {}", detail.summary.title);
            println!("Artists:  {}", detail.summary.artists.join("; "));
            println!(
                "Album:    {}",
                detail.summary.album.as_deref().unwrap_or("-")
            );
            println!(
                "Year:     {}",
                detail
                    .summary
                    .year
                    .map_or("-".to_string(), |y| y.to_string())
            );
            println!("Duration: {} s", detail.summary.duration_secs);
            println!("ID:       {}", detail.summary.id);
            println!("Path:     {}", detail.summary.path);
            if let Some(fmt) = &detail.format {
                println!(
                    "Format:   {} ({})",
                    fmt.mime_type,
                    fmt.codecs.as_deref().unwrap_or("-")
                );
            }
            Ok(())
        }
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(&output)?);
            Ok(())
        }
        OutputFormat::Jsonl => {
            println!("{}", serde_json::to_string(&output)?);
            Ok(())
        }
    }
}
