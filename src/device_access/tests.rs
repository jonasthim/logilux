use super::*;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
};
fn root() -> tempfile::TempDir {
    tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap()
}
fn put(root: &std::path::Path, path: &str, content: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}
fn uid() -> u32 {
    unsafe { libc::geteuid() }
}
fn native_claim_files(root: &Path) {
    put(root, "usr/bin/logilux", "native claim program");
    fs::set_permissions(
        root.join("usr/bin/logilux"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    fs::create_dir_all(root.join("usr/libexec")).unwrap();
    symlink("../bin/logilux", root.join(CLAIM_PROGRAM)).unwrap();
    for (name, value) in [CLAIM_SOCKET, CLAIM_SERVICE] {
        put(root, &format!("usr/lib/systemd/system/{name}"), value);
    }
}
#[test]
fn solaar_access_does_not_count_as_logilux_installation() {
    let root = root();
    put(
        root.path(),
        "usr/lib/udev/rules.d/42-logitech-unify-permissions.rules",
        "TAG+=\"uaccess\"\n",
    );
    assert!(!status_at(root.path(), uid()).policy_installed);
    install_files(root.path(), uid(), &b"claim program"[..]).unwrap();
    let first = status_at(root.path(), uid());
    assert!(first.policy_installed && first.module_load_configured);
    assert_eq!(
        fs::read(root.path().join(CLAIM_PROGRAM)).unwrap(),
        b"claim program"
    );
    assert_eq!(
        fs::metadata(root.path().join(CLAIM_PROGRAM))
            .unwrap()
            .mode()
            & 0o777,
        0o755
    );
    for (name, value) in [CLAIM_SOCKET, CLAIM_SERVICE] {
        assert_eq!(
            fs::read_to_string(root.path().join("etc/systemd/system").join(name)).unwrap(),
            value
        );
    }
    install_files(root.path(), uid(), &b"claim program"[..]).unwrap();
    assert_eq!(
        fs::read_to_string(root.path().join("etc/modules-load.d/logilux.conf")).unwrap(),
        "# Logilux macro playback\nuinput\n"
    );
    assert!(
        root.path()
            .join("usr/lib/udev/rules.d/42-logitech-unify-permissions.rules")
            .exists()
    );
}
#[test]
fn current_native_policy_needs_no_local_file_and_admin_mask_is_respected() {
    let root = root();
    put(root.path(), "usr/lib/udev/rules.d/60-logilux.rules", RULES);
    native_claim_files(root.path());
    put(root.path(), "usr/lib/modules-load.d/logilux.conf", MODULES);
    install_files(root.path(), uid(), &b"claim program"[..]).unwrap();
    assert!(!root.path().join("etc/udev").exists());
    assert!(!root.path().join("etc/systemd").exists());
    fs::create_dir_all(root.path().join("etc/udev/rules.d")).unwrap();
    symlink(
        "/dev/null",
        root.path().join("etc/udev/rules.d/60-logilux.rules"),
    )
    .unwrap();
    let status = status_at(root.path(), uid());
    assert!(!status.policy_installed && status.blocked);
    assert!(
        status.message.contains("60-logilux.rules"),
        "{}",
        status.message
    );
    assert!(install_files(root.path(), uid(), &b"claim program"[..]).is_err());
    assert!(
        fs::symlink_metadata(root.path().join("etc/udev/rules.d/60-logilux.rules"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(
        !root
            .path()
            .join("etc/udev/rules.d/60-logilux-local.rules")
            .exists()
    );
}
#[test]
fn writable_parent_and_symlink_cannot_redirect_privileged_install() {
    let root = root();
    let outside = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("etc")).unwrap();
    symlink(outside.path(), root.path().join("etc/udev")).unwrap();
    assert!(install_files(root.path(), uid(), &b"claim program"[..]).is_err());
    assert!(fs::read_dir(outside.path()).unwrap().next().is_none());
    fs::remove_file(root.path().join("etc/udev")).unwrap();
    fs::set_permissions(root.path().join("etc"), fs::Permissions::from_mode(0o777)).unwrap();
    assert!(install_files(root.path(), uid(), &b"claim program"[..]).is_err());
    assert!(!root.path().join("etc/udev").exists());
}
#[test]
fn local_policy_target_symlink_is_preserved_instead_of_followed() {
    let root = root();
    put(root.path(), "untouched", "keep me");
    fs::create_dir_all(root.path().join("etc/udev/rules.d")).unwrap();
    symlink(
        root.path().join("untouched"),
        root.path().join("etc/udev/rules.d/60-logilux.rules"),
    )
    .unwrap();
    assert!(install_files(root.path(), uid(), &b"claim program"[..]).is_err());
    assert_eq!(
        fs::read_to_string(root.path().join("untouched")).unwrap(),
        "keep me"
    );
}
#[test]
fn outdated_portable_policy_is_replaced_atomically_with_private_ownership() {
    let root = root();
    put(
        root.path(),
        "etc/udev/rules.d/60-logilux.rules",
        PREVIOUS_RULES,
    );
    assert!(!status_at(root.path(), uid()).policy_installed);
    install_files(root.path(), uid(), &b"claim program"[..]).unwrap();
    let path = root.path().join("etc/udev/rules.d/60-logilux.rules");
    assert_eq!(fs::read_to_string(&path).unwrap(), RULES);
    assert_eq!(
        fs::metadata(path).unwrap().permissions().mode() & 0o777,
        0o644
    );
}

#[test]
fn cancelled_authentication_reports_retry_without_treating_it_as_installed() {
    use std::process::{Command, Stdio};
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", "printf 'authentication rejected' >&2; exit 126"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let error = authenticated_setup(command).unwrap_err().to_string();
    assert!(error.contains("cancelled or failed") && error.contains("authentication rejected"));
}

#[test]
fn restrictive_installer_umask_keeps_new_policy_directories_readable() {
    const KEY: &str = "LOGILUX_DEVICE_ACCESS_TEST_ROOT";
    if let Some(root) = std::env::var_os(KEY) {
        unsafe {
            libc::umask(0o077);
        }
        install_files(std::path::Path::new(&root), uid(), &b"claim program"[..]).unwrap();
        return;
    }
    let root = root();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "device_access::tests::restrictive_installer_umask_keeps_new_policy_directories_readable"])
        .env(KEY, root.path()).output().unwrap();
    assert!(
        status.status.success(),
        "{}",
        String::from_utf8_lossy(&status.stderr)
    );
    for directory in ["etc", "etc/udev", "etc/udev/rules.d", "etc/modules-load.d"] {
        assert_eq!(
            fs::metadata(root.path().join(directory))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o755,
            "{directory}"
        );
    }
    assert_eq!(
        fs::metadata(root.path()).unwrap().permissions().mode() & 0o777,
        0o700,
        "existing parent must remain private"
    );
}

#[test]
fn portable_install_cannot_shadow_regular_administrator_rules() {
    for directory in ["etc", "run", "usr/local/lib"] {
        let root = root();
        let path = format!("{directory}/udev/rules.d/60-logilux.rules");
        put(root.path(), &path, "# Administrator disables this grant\n");
        assert!(
            install_files(root.path(), uid(), &b"claim program"[..]).is_err(),
            "{directory} override was bypassed"
        );
        assert_eq!(
            fs::read_to_string(root.path().join(path)).unwrap(),
            "# Administrator disables this grant\n"
        );
    }
}
#[test]
fn native_mask_after_portable_install_has_no_other_policy_basename_to_bypass_it() {
    let root = root();
    install_files(root.path(), uid(), &b"claim program"[..]).unwrap();
    let rule = root.path().join("etc/udev/rules.d/60-logilux.rules");
    assert!(
        rule.is_file(),
        "portable policy must use the native basename"
    );
    fs::remove_file(&rule).unwrap();
    symlink("/dev/null", &rule).unwrap();
    assert!(status_at(root.path(), uid()).blocked);
    assert!(
        !root
            .path()
            .join("etc/udev/rules.d/60-logilux-local.rules")
            .exists()
    );
}

#[test]
fn native_activation_respects_effective_module_mask_before_any_tools() {
    let root = root();
    put(root.path(), "usr/lib/udev/rules.d/60-logilux.rules", RULES);
    native_claim_files(root.path());
    put(root.path(), "usr/lib/modules-load.d/logilux.conf", MODULES);
    fs::create_dir_all(root.path().join("etc/modules-load.d")).unwrap();
    symlink(
        "/dev/null",
        root.path().join("etc/modules-load.d/logilux.conf"),
    )
    .unwrap();
    let mut called = false;
    assert!(
        activate_at(root.path(), uid(), || {
            called = true;
            vec![]
        })
        .is_err()
    );
    assert!(
        !called,
        "masked module configuration reached privileged activation"
    );
}

#[test]
fn native_upgrade_advances_only_an_exact_known_portable_revision() {
    for revision in [PREVIOUS_RULES, V2_RULES, V3_RULES] {
        let root = root();
        put(root.path(), "etc/udev/rules.d/60-logilux.rules", revision);
        put(root.path(), "usr/lib/udev/rules.d/60-logilux.rules", RULES);
        native_claim_files(root.path());
        put(root.path(), "usr/lib/modules-load.d/logilux.conf", MODULES);
        assert!(!status_at(root.path(), uid()).policy_installed);
        let report = activate_at(root.path(), uid(), Vec::new).unwrap();
        assert!(report.status.installed());
        assert_eq!(
            fs::read_to_string(root.path().join("etc/udev/rules.d/60-logilux.rules")).unwrap(),
            RULES
        );
    }
}
