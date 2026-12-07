use std::{
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
struct Daemon(Child);
impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
#[test]
fn shipping_cli_creates_and_reloads_profile_without_database_seeding() {
    let t = tempfile::tempdir().unwrap();
    let state = t.path().join("state");
    let binary = env!("CARGO_BIN_EXE_ghub-linux");
    let mut daemon = Daemon(
        Command::new(binary)
            .arg("daemon")
            .arg("--state-dir")
            .arg(&state)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(3);
    while !state.join("service.sock").exists() {
        assert!(Instant::now() < deadline, "daemon did not start");
        assert!(daemon.0.try_wait().unwrap().is_none());
        std::thread::sleep(Duration::from_millis(10));
    }
    let call = |args: &[&str]| {
        Command::new(binary)
            .args(args)
            .arg("--state-dir")
            .arg(&state)
            .output()
            .unwrap()
    };
    let empty = call(&["profiles", "list"]);
    assert!(
        empty.status.success(),
        "{}",
        String::from_utf8_lossy(&empty.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<Vec<serde_json::Value>>(&empty.stdout)
            .unwrap()
            .len(),
        0
    );
    let created = call(&["profiles", "create", "Desktop"]);
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );
    let profiles: Vec<serde_json::Value> = serde_json::from_slice(&created.stdout).unwrap();
    assert_eq!(profiles[0]["name"], "Desktop");
    let id = profiles[0]["id"].as_str().unwrap();
    let exported = call(&["profiles", "export", id]);
    assert!(exported.status.success());
    let data: serde_json::Value = serde_json::from_slice(&exported.stdout).unwrap();
    assert_eq!(data["id"], id);
    assert_eq!(data["revision"], 1);
    let listed = call(&["profiles", "list"]);
    assert!(listed.status.success());
    let reloaded: Vec<serde_json::Value> = serde_json::from_slice(&listed.stdout).unwrap();
    assert_eq!(reloaded[0]["id"], id);
    let stop = call(&["stop"]);
    assert!(stop.status.success());
    assert!(daemon.0.wait().unwrap().success());
}
