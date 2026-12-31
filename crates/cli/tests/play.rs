use std::{fs, process::Command};

#[test]
fn playback_rejects_corrupt_audio_without_opening_catalog_or_device() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("invalid.wav");
    fs::write(&path, b"invalid audio").unwrap();
    let data = dir.path().join("data");
    let result = Command::new(env!("CARGO_BIN_EXE_nixomusic"))
        .arg("--data-dir")
        .arg(&data)
        .arg("play")
        .arg(&path)
        .args(["--format", "json"])
        .output()
        .unwrap();
    assert_eq!(
        result.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(result.stdout.is_empty());
    let json: serde_json::Value = serde_json::from_slice(&result.stderr).unwrap();
    assert_eq!(json["error"]["code"], "PARSE_ERROR");
    assert_eq!(json["error"]["path"], path.to_str().unwrap());
    assert!(!data.exists());
}
