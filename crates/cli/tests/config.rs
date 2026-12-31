mod common;

use std::process::Command;

use common::fixtures::write_tagged_mp3;
use serde_json::Value;
use tempfile::TempDir;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_nixomusic")
}

#[test]
fn config_controls_min_duration_and_init_does_not_overwrite() {
    let dir = TempDir::new().unwrap();
    let data = dir.path().join("data");
    let library = dir.path().join("library");
    std::fs::create_dir_all(&library).unwrap();
    write_tagged_mp3(&library, "a.mp3", &[("TIT2", "Long")], 3);
    write_tagged_mp3(&library, "b.mp3", &[("TIT2", "Short")], 1);

    let config_path = dir.path().join("config.toml");
    std::fs::write(
        &config_path,
        "min_duration_secs = 2\nincluded_paths = []\nexcluded_paths = []\ndata_dir = 'ignored-data-dir'\n",
    )
    .unwrap();

    let scan = Command::new(bin())
        .args([
            "--config",
            config_path.to_str().unwrap(),
            "--data-dir",
            data.to_str().unwrap(),
            "scan",
            library.to_str().unwrap(),
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(
        scan.status.success(),
        "{}",
        String::from_utf8_lossy(&scan.stderr)
    );
    let json: Value = serde_json::from_slice(&scan.stdout).unwrap();
    assert_eq!(json["scanned"], 1);
    assert_eq!(json["inserted"], 1);
    assert!(data.join("catalog.db").is_file());

    let show = Command::new(bin())
        .args([
            "--config",
            config_path.to_str().unwrap(),
            "--data-dir",
            data.to_str().unwrap(),
            "config",
            "show",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert_eq!(show.status.code(), Some(0));
    let shown: Value = serde_json::from_slice(&show.stdout).unwrap();
    assert_eq!(shown["min_duration_secs"], 2);
    assert_eq!(shown["data_dir"], data.to_str().unwrap());

    let init = Command::new(bin())
        .args(["--config", config_path.to_str().unwrap(), "config", "init"])
        .output()
        .unwrap();
    assert_eq!(init.status.code(), Some(0));
    assert!(
        std::fs::read_to_string(&config_path)
            .unwrap()
            .contains("min_duration_secs = 2")
    );
    let new_config = dir.path().join("new/config.toml");
    let result = Command::new(bin())
        .args([
            "config",
            "init",
            "--config",
            new_config.to_str().unwrap(),
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert!(result.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&result.stdout).unwrap()["created"],
        true
    );
    assert!(new_config.is_file());
}
