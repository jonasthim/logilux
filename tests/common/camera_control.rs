//! Generated control-process fixture shared by owned-helper and service tests.
use std::{path::PathBuf, process::Command, sync::OnceLock};
pub fn fixture() -> PathBuf {
    static FIXTURE: OnceLock<tempfile::TempDir> = OnceLock::new();
    FIXTURE
        .get_or_init(|| {
            let dir = tempfile::tempdir().unwrap();
            let compiler = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
            let result = Command::new(compiler)
                .args([
                    "--edition=2024",
                    "tests/fixtures/camera_control_process.rs",
                    "-o",
                ])
                .arg(dir.path().join("producer"))
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            dir
        })
        .path()
        .join("producer")
}
