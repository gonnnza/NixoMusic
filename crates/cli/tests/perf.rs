mod common;

use std::{process::Command, time::Instant};

use common::fixtures::write_tagged_mp3;
use serde_json::Value;

#[test]
#[ignore = "benchmark de escaneo; ejecutar en release sobre un filesystem local"]
fn scan_5000_tracks() {
    let temp = tempfile::tempdir().unwrap();
    let music = temp.path().join("music");
    std::fs::create_dir(&music).unwrap();
    for n in 0..5_000 {
        let title = format!("Pista {n:05}");
        write_tagged_mp3(
            &music,
            &format!("{n:05}.mp3"),
            &[
                ("TIT2", &title),
                ("TPE1", "Benchmark"),
                ("TALB", "Benchmark"),
            ],
            1,
        );
    }
    let mut command = Command::new(env!("CARGO_BIN_EXE_nixomusic"));
    command
        .arg("--data-dir")
        .arg(temp.path().join("data"))
        .arg("scan")
        .arg(music)
        .args(["--format", "json"]);
    let start = Instant::now();
    let out = command.output().unwrap();
    let elapsed = start.elapsed();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let summary: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(summary["inserted"], 5_000);
    assert_eq!(summary["errors"], serde_json::json!([]));
    let repeated = command.output().unwrap();
    assert!(repeated.status.success());
    let repeat: Value = serde_json::from_slice(&repeated.stdout).unwrap();
    assert_eq!(repeat["unchanged"], 5_000);
    assert_eq!(repeat["updated"], 0);
    assert_eq!(repeat["inserted"], 0);
    assert_eq!(repeat["removed"], 0);
    println!(
        "SC-001 | 5000 pistas: {:.3} s (meta < 10 s)",
        elapsed.as_secs_f64()
    );
}
