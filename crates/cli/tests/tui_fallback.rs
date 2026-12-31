use std::process::Command;

#[test]
fn redirected_terminal_shows_help_without_opening_the_catalog() {
    for no_color in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let mut command = Command::new(env!("CARGO_BIN_EXE_nixomusic"));
        command.args(["--data-dir"]).arg(&data);
        if no_color {
            command.env("NO_COLOR", "1");
        } else {
            command.env_remove("NO_COLOR");
        }
        let output = command.output().unwrap();
        assert!(output.status.success());
        assert!(output.stderr.is_empty());
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.contains("Usage:") && text.contains("inspect"));
        assert!(!text.contains('\x1b'));
        assert!(!data.exists());
    }
}
