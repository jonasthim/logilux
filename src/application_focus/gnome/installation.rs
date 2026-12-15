use std::{
    fs, io,
    path::{Path, PathBuf},
};

const UUID: &str = "logilux-app-profiles@jonasthim.github.io";
const FILES: [(&str, &[u8]); 2] = [
    (
        "extension.js",
        include_bytes!("../../../assets/gnome-focus/extension.js"),
    ),
    (
        "metadata.json",
        include_bytes!("../../../assets/gnome-focus/metadata.json"),
    ),
];

const TEXT_UUID: &str = "logilux-text-macros@jonasthim.github.io";
const TEXT_FILES: [(&str, &[u8]); 2] = [
    (
        "extension.js",
        include_bytes!("../../../assets/gnome-macros/extension.js"),
    ),
    (
        "metadata.json",
        include_bytes!("../../../assets/gnome-macros/metadata.json"),
    ),
];

pub(crate) fn install() -> io::Result<()> {
    install_under(&extension_root()?, UUID, &FILES)
}

pub(crate) fn install_text() -> io::Result<()> {
    install_under(&extension_root()?, TEXT_UUID, &TEXT_FILES)
}

fn extension_root() -> io::Result<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .map(|home| home.join(".local/share"))
        })
        .ok_or_else(|| io::Error::other("The user data directory is unavailable"))?;
    Ok(data.join("gnome-shell/extensions"))
}

fn install_under(root: &Path, uuid: &str, files: &[(&str, &[u8])]) -> io::Result<()> {
    fs::create_dir_all(root)?;
    let target = root.join(uuid);
    match fs::symlink_metadata(&target) {
        Ok(_) => return verify_existing(&target, files),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }

    let stage = tempfile::Builder::new()
        .prefix(".logilux-")
        .tempdir_in(root)?;
    for (name, bytes) in files {
        fs::write(stage.path().join(name), bytes)?;
    }
    match fs::rename(stage.path(), &target) {
        Ok(()) => Ok(()),
        Err(error) if matches!(error.raw_os_error(), Some(libc::EEXIST | libc::ENOTEMPTY)) => {
            verify_existing(&target, files)
        }
        Err(error) => Err(error),
    }
}

fn verify_existing(target: &Path, files: &[(&str, &[u8])]) -> io::Result<()> {
    if fs::symlink_metadata(target)?.is_dir()
        && files.iter().all(|&(name, bytes)| {
            let path = target.join(name);
            fs::symlink_metadata(&path)
                .is_ok_and(|meta| meta.is_file() && meta.len() == bytes.len() as u64)
                && fs::read(path).is_ok_and(|current| current == bytes)
        })
    {
        return Ok(());
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "A different Logilux extension is installed. Remove it in Extensions before installing this copy.",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn bundled_extension_installs_atomically_and_can_be_installed_again() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("extensions");
        install_under(&data, UUID, &FILES).unwrap();
        install_under(&data, UUID, &FILES).unwrap();
        let target = data.join(UUID);
        for (name, bytes) in FILES {
            assert_eq!(fs::read(target.join(name)).unwrap(), bytes);
        }
        let metadata: serde_json::Value =
            serde_json::from_slice(&fs::read(target.join("metadata.json")).unwrap()).unwrap();
        assert_eq!(metadata["uuid"], UUID);
        assert_eq!(fs::read_dir(data).unwrap().count(), 1);
    }

    #[test]
    fn macro_setup_preserves_the_installed_focus_integration() {
        let root = tempfile::tempdir().unwrap();
        install_under(root.path(), UUID, &FILES).unwrap();
        install_under(root.path(), TEXT_UUID, &TEXT_FILES).unwrap();
        install_under(root.path(), TEXT_UUID, &TEXT_FILES).unwrap();
        verify_existing(&root.path().join(UUID), &FILES).unwrap();
        verify_existing(&root.path().join(TEXT_UUID), &TEXT_FILES).unwrap();
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
    }

    #[test]
    fn setup_preserves_a_replaced_or_edited_extension() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join(UUID);
        let foreign = root.path().join("foreign");
        fs::create_dir(&foreign).unwrap();
        symlink(&foreign, &target).unwrap();
        assert_eq!(
            install_under(root.path(), UUID, &FILES).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert!(fs::read_dir(&foreign).unwrap().next().is_none());
        fs::remove_file(&target).unwrap();
        install_under(root.path(), UUID, &FILES).unwrap();
        let edited = target.join("extension.js");
        fs::write(&edited, "my extension").unwrap();
        assert_eq!(
            install_under(root.path(), UUID, &FILES).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read_to_string(edited).unwrap(), "my extension");
    }
}
