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

pub(crate) fn install() -> io::Result<()> {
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
    install_under(&data.join("gnome-shell/extensions"))
}

fn install_under(root: &Path) -> io::Result<()> {
    fs::create_dir_all(root)?;
    let target = root.join(UUID);
    match fs::symlink_metadata(&target) {
        Ok(_) => return verify_existing(&target),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }

    let stage = tempfile::Builder::new()
        .prefix(".logilux-")
        .tempdir_in(root)?;
    for (name, bytes) in FILES {
        fs::write(stage.path().join(name), bytes)?;
    }
    match fs::rename(stage.path(), &target) {
        Ok(()) => Ok(()),
        Err(error) if matches!(error.raw_os_error(), Some(libc::EEXIST | libc::ENOTEMPTY)) => {
            verify_existing(&target)
        }
        Err(error) => Err(error),
    }
}

fn verify_existing(target: &Path) -> io::Result<()> {
    if fs::symlink_metadata(target)?.is_dir()
        && FILES.into_iter().all(|(name, bytes)| {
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
        install_under(&data).unwrap();
        install_under(&data).unwrap();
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
    fn setup_preserves_a_replaced_or_edited_extension() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join(UUID);
        let foreign = root.path().join("foreign");
        fs::create_dir(&foreign).unwrap();
        symlink(&foreign, &target).unwrap();
        assert_eq!(
            install_under(root.path()).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert!(fs::read_dir(&foreign).unwrap().next().is_none());
        fs::remove_file(&target).unwrap();
        install_under(root.path()).unwrap();
        let edited = target.join("extension.js");
        fs::write(&edited, "my extension").unwrap();
        assert_eq!(
            install_under(root.path()).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read_to_string(edited).unwrap(), "my extension");
    }
}
