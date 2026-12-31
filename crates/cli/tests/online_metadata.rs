use std::process::Command;

#[test]
fn youtube_without_key_fails_without_creating_catalog() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let output = Command::new(env!("CARGO_BIN_EXE_nixomusic"))
        .env_remove("NIXOMUSIC_YOUTUBE_API_KEY")
        .arg("--data-dir")
        .arg(&data)
        .args(["metadata", "search", "youtube", "Test", "--format", "json"])
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(5),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty());
    let error: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(error["error"]["code"], "PROVIDER_ERROR");
    assert!(!data.exists());
}
