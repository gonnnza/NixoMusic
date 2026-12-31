use std::process::Command;

use serde_json::Value;

#[test]
fn queue_and_pause_persist_independently_of_catalog() {
    let temp = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_nixomusic"))
            .arg("--data-dir")
            .arg(temp.path())
            .args(["--format", "json", "download"])
            .args(args)
            .output()
            .unwrap()
    };
    let invalid = run(&[
        "add",
        "https://example.org/a.wav?secret=abc",
        "--name",
        "a.wav",
    ]);
    assert_eq!(invalid.status.code(), Some(2));
    assert!(!String::from_utf8_lossy(&invalid.stderr).contains("secret"));
    let created = run(&["add", "https://example.org/a.wav", "--name", "a.wav"]);
    assert!(created.status.success());
    let created: Value = serde_json::from_slice(&created.stdout).unwrap();
    assert_eq!(created["state"], "queued");
    assert!(created.get("url").is_none());
    let id = created["id"].as_i64().unwrap().to_string();
    assert!(run(&["pause", &id]).status.success());
    let listed = run(&["list"]);
    let listed: Value = serde_json::from_slice(&listed.stdout).unwrap();
    assert_eq!(listed[0]["state"], "paused");
    assert!(temp.path().join("downloads/downloads.db").is_file());
    assert!(!temp.path().join("catalog.db").exists());
    let folder = temp.path().join("downloads").join(&id);
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("keep.txt"), b"not owned").unwrap();
    std::fs::write(folder.join("audio.part"), b"partial").unwrap();
    assert!(run(&["remove", &id]).status.success());
    assert!(!folder.join("audio.part").exists());
    assert!(folder.join("keep.txt").is_file());
    let empty: Value = serde_json::from_slice(&run(&["list"]).stdout).unwrap();
    assert_eq!(empty, serde_json::json!([]));
}

#[cfg(unix)]
#[test]
fn external_adapter_passes_exactly_one_url_and_omits_youtube_key() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let temp = tempfile::tempdir().unwrap();
    let executable = temp.path().join("receiver");
    fs::write(&executable, "#!/bin/sh\n[ \"$#\" = 2 ] && [ \"$1\" = -- ] && [ \"$2\" = 'https://example.org/a.flac' ] && [ -z \"${NIXOMUSIC_YOUTUBE_API_KEY+x}\" ] && touch invoked\n").unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
    let config = temp.path().join("config.toml");
    fs::write(
        &config,
        format!("external_downloader = '{}'\n", executable.display()),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_nixomusic"))
        .env("NIXOMUSIC_YOUTUBE_API_KEY", "unused-test-placeholder")
        .arg("--config")
        .arg(config)
        .arg("--data-dir")
        .arg(temp.path())
        .args([
            "download",
            "external",
            "https://example.org/a.flac",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(temp.path().join("downloads/external/invoked").is_file());
}
