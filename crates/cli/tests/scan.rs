mod common;

use std::process::Command;

use common::fixtures::write_tagged_mp3;
use serde_json::Value;
use tempfile::TempDir;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_nixomusic")
}

fn run(data: &TempDir, args: &[&str]) -> (i32, String, String) {
    let mut cmd = Command::new(bin());
    cmd.arg("--data-dir").arg(data.path().join("data"));
    cmd.args(args);
    let output = cmd.output().unwrap();
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
    )
}

fn create_library(dir: &TempDir) -> String {
    let library = dir.path().join("library");
    std::fs::create_dir_all(&library).unwrap();
    write_tagged_mp3(
        &library,
        "a.mp3",
        &[
            ("TIT2", "Cafe del Mar"),
            ("TPE1", "Energy 52"),
            ("TALB", "Vol. 1"),
        ],
        3,
    );
    write_tagged_mp3(
        &library,
        "b.mp3",
        &[
            ("TIT2", "Second Song"),
            ("TPE1", "Other Artist"),
            ("TALB", "Vol. 2"),
        ],
        3,
    );
    write_tagged_mp3(
        &library,
        "c.mp3",
        &[
            ("TIT2", "Third Song"),
            ("TPE1", "Energy 52"),
            ("TALB", "Vol. 3"),
        ],
        3,
    );
    std::fs::write(library.join("notes.txt"), b"ignore me").unwrap();
    library.to_str().unwrap().to_string()
}

#[test]
fn scan_is_idempotent_and_list_info_work() {
    let dir = TempDir::new().unwrap();
    let library = create_library(&dir);

    let (code, out, err) = run(&dir, &["scan", &library, "--format", "json"]);
    assert_eq!(code, 0, "stderr: {err}");
    let json: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(json["scanned"], 3);
    assert_eq!(json["inserted"], 3);
    assert_eq!(json["unchanged"], 0);
    assert_eq!(json["errors"], serde_json::json!([]));

    let (code, out, err) = run(&dir, &["scan", &library, "--format", "json"]);
    assert_eq!(code, 0, "stderr: {err}");
    let json: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(json["inserted"], 0);
    assert_eq!(json["updated"], 0);
    assert_eq!(json["unchanged"], 3);

    let (code, out, err) = run(
        &dir,
        &["list", "--artist", "Energy 52", "--format", "jsonl"],
    );
    assert_eq!(code, 0, "stderr: {err}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2);
    let first: Value = serde_json::from_str(lines[0]).unwrap();
    let id = first["id"].as_str().unwrap().to_string();
    assert_eq!(first["artists"], serde_json::json!(["Energy 52"]));

    let (code, out, err) = run(&dir, &["info", &id, "--format", "json"]);
    assert_eq!(code, 0, "stderr: {err}");
    let detail: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(detail["id"], id);
    assert_eq!(detail["format"]["mime_type"], "audio/mpeg");
    assert_eq!(detail["duration_secs"], 3);
}

#[test]
fn rename_preserves_track_id_via_alias() {
    let dir = TempDir::new().unwrap();
    let library = create_library(&dir);

    let (_, out, _) = run(&dir, &["scan", &library, "--format", "json"]);
    assert_eq!(serde_json::from_str::<Value>(&out).unwrap()["inserted"], 3);
    let (_, out, _) = run(
        &dir,
        &["list", "--title", "Cafe del Mar", "--format", "jsonl"],
    );
    let before: Value = serde_json::from_str(out.lines().next().unwrap()).unwrap();
    let id = before["id"].as_str().unwrap().to_string();

    let old = format!("{library}/a.mp3");
    let new = format!("{library}/a_renamed.mp3");
    std::fs::rename(&old, &new).unwrap();

    let (code, out, err) = run(&dir, &["scan", &library, "--format", "json"]);
    assert_eq!(code, 0, "stderr: {err}");
    let json: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(json["inserted"], 0);
    assert_eq!(json["updated"], 1);
    assert_eq!(json["removed"], 0);

    let (_, out, _) = run(
        &dir,
        &["list", "--title", "Cafe del Mar", "--format", "jsonl"],
    );
    let after: Value = serde_json::from_str(out.lines().next().unwrap()).unwrap();
    assert_eq!(after["id"], id);
    assert_eq!(
        after["path"],
        std::fs::canonicalize(new).unwrap().to_str().unwrap()
    );
}

#[test]
fn partial_scan_does_not_remove_tracks_from_other_roots() {
    let dir = TempDir::new().unwrap();
    let library = create_library(&dir);
    let other = dir.path().join("other");
    std::fs::create_dir(&other).unwrap();
    write_tagged_mp3(&other, "other.mp3", &[("TIT2", "Other")], 3);
    let other = other.to_str().unwrap();
    assert_eq!(run(&dir, &["scan", &library]).0, 0);
    assert_eq!(run(&dir, &["scan", other]).0, 0);
    std::fs::remove_file(std::path::Path::new(&library).join("b.mp3")).unwrap();
    let (code, out, err) = run(&dir, &["scan", &library, "--format", "json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(serde_json::from_str::<Value>(&out).unwrap()["removed"], 1);
    let (code, out, err) = run(&dir, &["list", "--format", "json"]);
    assert_eq!(code, 0, "{err}");
    let list: Vec<Value> = serde_json::from_str(&out).unwrap();
    assert_eq!(list.len(), 3);
    assert!(list.iter().any(|row| row["title"] == "Other"));
}
