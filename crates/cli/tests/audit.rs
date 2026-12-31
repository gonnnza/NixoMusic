mod common;

use std::process::Command;

use common::fixtures::write_tagged_mp3;
use serde_json::Value;
use tempfile::TempDir;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_nixomusic")
}

#[test]
fn audit_reports_missing_tags_and_possible_duplicates() {
    let dir = TempDir::new().unwrap();
    let data = dir.path().join("data");
    let library = dir.path().join("library");
    std::fs::create_dir_all(&library).unwrap();
    write_tagged_mp3(
        &library,
        "a.mp3",
        &[("TIT2", "Same Song"), ("TPE1", "Artist"), ("TALB", "Album")],
        3,
    );
    write_tagged_mp3(
        &library,
        "b.mp3",
        &[("TIT2", "Same Song"), ("TPE1", "Artist"), ("TALB", "Album")],
        6,
    );
    // Sin artista ni álbum
    write_tagged_mp3(&library, "c.mp3", &[("TIT2", "No Tags")], 3);
    write_tagged_mp3(&library, "d.mp3", &[], 0);

    let scan = Command::new(bin())
        .args([
            "--data-dir",
            data.to_str().unwrap(),
            "scan",
            library.to_str().unwrap(),
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(scan.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&scan.stdout).unwrap()["inserted"],
        4
    );

    let out = Command::new(bin())
        .args([
            "--data-dir",
            data.to_str().unwrap(),
            "audit",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["checked"], 4);
    let codes: Vec<&str> = json["issues"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["code"].as_str())
        .collect();
    assert!(codes.contains(&"missing_artist"));
    assert!(codes.contains(&"missing_album"));
    assert!(codes.contains(&"missing_title"));
    assert!(codes.contains(&"zero_duration"));
    assert!(codes.contains(&"possible_duplicate"));

    let strict = Command::new(bin())
        .args([
            "--data-dir",
            data.to_str().unwrap(),
            "audit",
            "--fail-on-issues",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert_eq!(strict.status.code(), Some(1));
    assert!(strict.stderr.is_empty());
}
