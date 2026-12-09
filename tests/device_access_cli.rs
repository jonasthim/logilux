use std::process::Command;
fn command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_logilux"));
    command.env_remove("HOME").env_remove("XDG_STATE_HOME");
    command
}
#[test]
fn policy_status_works_without_a_user_state_directory_or_service() {
    let output = command()
        .args(["device-access", "status"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(value["policy_installed"].is_boolean());
    assert!(value["module_load_configured"].is_boolean());
    assert!(value["message"].is_string());
}
#[test]
fn non_root_cannot_install_or_activate_policy_directly() {
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    for action in ["install-system", "activate-system"] {
        let output = command().args(["device-access", action]).output().unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("administrator authentication"));
    }
}
#[test]
fn privileged_helper_rejects_all_destination_and_content_arguments() {
    let output = command()
        .args(["device-access", "install-system", "--root", "/tmp"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("device-access status | setup | install-system | activate-system")
    );
}
