mod common;

use std::process::Command;

use common::fixtures::write_tagged_mp3;
use serde_json::Value;
use tempfile::TempDir;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_nixomusic")
}

#[test]
fn downloaded_mp3_accepts_artist_title_and_embedded_front_cover_before_publication() {
    use lofty::{
        config::ParseOptions,
        file::{BoundTaggedFile, TaggedFileExt},
        picture::PictureType,
        tag::Accessor,
    };
    let dir = TempDir::new().unwrap();
    let source = write_tagged_mp3(dir.path(), "source.mp3", &[("TIT2", "Before")], 3);
    let part = dir.path().join("audio.part");
    std::fs::rename(source, &part).unwrap();
    // Una imagen PNG RGB válida, de 1 × 1 píxel.
    let png = [
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2,
        0, 0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 16, 10, 171, 0, 0,
        1, 94, 0, 225, 240, 24, 162, 249, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];
    nixomusic_io::downloads::write_tags_with_cover(
        &part,
        Some("Canción"),
        Some("Intérprete"),
        Some("Álbum"),
        Some(&png),
    )
    .unwrap();
    let audio = BoundTaggedFile::read_from(std::fs::File::open(part).unwrap(), ParseOptions::new())
        .unwrap();
    let tag = audio.primary_tag().unwrap();
    assert_eq!(tag.title().as_deref(), Some("Canción"));
    assert_eq!(tag.artist().as_deref(), Some("Intérprete"));
    assert_eq!(tag.pictures()[0].pic_type(), PictureType::CoverFront);
    assert_eq!(tag.pictures()[0].data(), png);
}

#[test]
fn inspect_can_extract_cover_without_overwriting_or_altering_audio() {
    use lofty::{
        config::{ParseOptions, WriteOptions},
        file::{BoundTaggedFile, TaggedFileExt},
        picture::{MimeType, Picture, PictureType},
    };
    let dir = TempDir::new().unwrap();
    let audio = write_tagged_mp3(dir.path(), "cover.mp3", &[("TIT2", "Song")], 3);
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&audio)
        .unwrap();
    let mut tagged = BoundTaggedFile::read_from(file, ParseOptions::new()).unwrap();
    let picture = b"\xff\xd8\xff\xd9";
    tagged.primary_tag_mut().unwrap().push_picture(
        Picture::unchecked(picture.to_vec())
            .mime_type(MimeType::Jpeg)
            .pic_type(PictureType::CoverFront)
            .build(),
    );
    tagged.save(WriteOptions::default()).unwrap();
    drop(tagged);
    let original = std::fs::read(&audio).unwrap();
    let dest = dir.path().join("cover.jpg");
    let run = || {
        Command::new(bin())
            .arg("inspect")
            .arg(&audio)
            .arg("--artwork-out")
            .arg(&dest)
            .args(["--format", "json"])
            .output()
            .unwrap()
    };
    let output = run();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let json: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["artwork"]["mime_type"], "image/jpeg");
    assert_eq!(std::fs::read(&dest).unwrap(), picture);
    assert_eq!(run().status.code(), Some(3));
    assert_eq!(std::fs::read(&audio).unwrap(), original);
}

#[test]
fn inspect_returns_exact_json_without_creating_db() {
    let dir = TempDir::new().unwrap();
    let data_dir = dir.path().join("data");
    let mp3 = write_tagged_mp3(
        dir.path(),
        "song.mp3",
        &[
            ("TIT2", "Cafe del Mar"),
            ("TPE1", "Energy 52"),
            ("TALB", "Cafe del Mar Vol. 1"),
            ("TPE2", "Energy 52"),
            ("TRCK", "3/12"),
            ("TPOS", "1/2"),
            ("TYER", "1998"),
        ],
        3,
    );

    let output = Command::new(bin())
        .args([
            "--data-dir",
            data_dir.to_str().unwrap(),
            "inspect",
            mp3.to_str().unwrap(),
            "--format",
            "json",
        ])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let json: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["title"], "Cafe del Mar");
    assert_eq!(json["artist"], "Energy 52");
    assert_eq!(json["album"], "Cafe del Mar Vol. 1");
    assert_eq!(json["album_artist"], "Energy 52");
    assert_eq!(json["track_number"], 3);
    assert_eq!(json["disc_number"], 1);
    assert_eq!(json["year"], 1998);
    assert_eq!(json["duration_secs"], 3);
    assert_eq!(json["missing_tags"], serde_json::json!([]));
    assert_eq!(json["format"]["mime_type"], "audio/mpeg");
    assert!(!data_dir.join("catalog.db").exists());
}

#[test]
fn inspect_corrupt_returns_error_json_and_exit_3() {
    let dir = TempDir::new().unwrap();
    let bad = dir.path().join("corrupt.mp3");
    std::fs::write(&bad, b"this is not an audio file").unwrap();

    let output = Command::new(bin())
        .args(["inspect", bad.to_str().unwrap(), "--format", "json"])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(3));
    assert!(output.stdout.is_empty());
    let json: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert!(matches!(
        json["error"]["code"].as_str(),
        Some("READ_ERROR" | "PARSE_ERROR")
    ));
    assert_eq!(json["error"]["path"], bad.to_str().unwrap());
}
