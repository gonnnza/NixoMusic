mod common;

use std::{fs, process::Command};

#[test]
fn inspect_and_scan_leave_source_audio_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let library = dir.path().join("library");
    fs::create_dir(&library).unwrap();
    let audio =
        common::fixtures::write_tagged_mp3(&library, "song.mp3", &[("TIT2", "Original")], 1);
    let original = fs::read(&audio).unwrap();
    let modified = fs::metadata(&audio).unwrap().modified().unwrap();
    let bin = env!("CARGO_BIN_EXE_nixomusic");
    for (command, path) in [("inspect", audio.as_path()), ("scan", library.as_path())] {
        let out = Command::new(bin)
            .arg("--data-dir")
            .arg(dir.path().join("data"))
            .arg(command)
            .arg(path)
            .args(["--format", "json"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(fs::read(&audio).unwrap(), original);
        assert_eq!(fs::metadata(&audio).unwrap().modified().unwrap(), modified);
    }
    assert_eq!(fs::read_dir(library).unwrap().count(), 1);
}
