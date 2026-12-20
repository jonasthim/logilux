//! An owned virtual output plus fake USB/card paths for service association QA.
use std::{
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    process::Command,
};
pub const DEVICE_ID: &str =
    "046d:0af7:usb-path:6c6f67696c75782d71612d68656164736574:devices/usb-test/1-1";
pub struct Platform {
    root: tempfile::TempDir,
    pub sink: String,
    module: String,
    pipe: Option<PathBuf>,
}
impl Platform {
    pub fn new() -> Self {
        Self::with_sink(None)
    }

    #[allow(dead_code)]
    pub fn new_with_pipe_sink(pipe: &Path) -> Self {
        Self::with_sink(Some(pipe.to_owned()))
    }

    fn with_sink(pipe: Option<PathBuf>) -> Self {
        assert_eq!(std::env::var("LOGILUX_PRIVATE_AUDIO").as_deref(), Ok("1"));
        let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap();
        assert!(runtime.starts_with("/tmp/logilux-audio-qa-"));
        let root = tempfile::tempdir_in(runtime).unwrap();
        let usb = root.path().join("devices/usb-test/1-1");
        let interface = usb.join("1-1:1.0");
        let hid = interface.join("hid-device");
        fs::create_dir_all(&hid).unwrap();
        fs::write(usb.join("idVendor"), "046d\n").unwrap();
        fs::write(usb.join("idProduct"), "0af7\n").unwrap();
        fs::write(hid.join("uevent"),"HID_ID=0003:0000046D:00000AF7\nHID_UNIQ=logilux-qa-headset\nHID_PHYS=usb-test/input0\n").unwrap();
        fs::write(hid.join("report_descriptor"), [0x85, 0x51]).unwrap();
        for (class, path) in [
            ("class/hidraw/hidraw700", hid),
            ("class/sound/card0", interface),
        ] {
            let entry = root.path().join(class);
            fs::create_dir_all(&entry).unwrap();
            symlink(path, entry.join("device")).unwrap();
        }
        let (discovered, connections) = logilux::devices::discover_with_connections(root.path());
        assert_eq!(discovered.len(), 1);
        assert_eq!(discovered[0].id, DEVICE_ID);
        let sink = format!("logilux_qa_associated_{}", uuid::Uuid::new_v4().simple());
        let module = Self::load_sink(&sink, pipe.as_deref());
        let platform = Self {
            root,
            sink,
            module,
            pipe,
        };
        let inventory =
            logilux::audio::sinks_for_devices(platform.sysfs(), &discovered, &connections).unwrap();
        assert_eq!(
            inventory
                .iter()
                .find(|row| row.name == platform.sink)
                .unwrap()
                .device_id
                .as_deref(),
            Some(DEVICE_ID)
        );
        platform
    }
    fn load_sink(sink: &str, pipe: Option<&Path>) -> String {
        // Keep the baseline as the automatic output in fallback tests. Direct
        // tests retain the original priorities for explicit stream moves.
        let priority = if std::env::var("LOGILUX_PRIVATE_EQ_LEASES").as_deref() == Ok("1") {
            0
        } else {
            -300
        };
        let mut command = Command::new("pactl");
        command.args([
            "load-module",
            if pipe.is_some() {
                "module-pipe-sink"
            } else {
                "module-null-sink"
            },
        ]);
        if let Some(pipe) = pipe {
            command
                .arg(format!("file={}", pipe.display()))
                .args(["format=s16le", "rate=48000"]);
        }
        let result = command.args([
            &format!("sink_name={sink}"),
            "channels=2",
            "channel_map=front-left,front-right",
            &format!("sink_properties=\"device.api=alsa api.alsa.pcm.card=0 device.bus=usb node.virtual=false priority.session={priority}\""),
        ]).output().unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        String::from_utf8(result.stdout).unwrap().trim().to_owned()
    }

    pub fn replace_output(&mut self) {
        let reply = Command::new("pactl")
            .args(["unload-module", &self.module])
            .output()
            .unwrap();
        assert!(
            reply.status.success(),
            "{}",
            String::from_utf8_lossy(&reply.stderr)
        );
        self.module = Self::load_sink(&self.sink, self.pipe.as_deref());
    }

    pub fn sysfs(&self) -> &Path {
        self.root.path()
    }
    pub fn sysfs_path(&self) -> PathBuf {
        self.root.path().to_owned()
    }
}
impl Drop for Platform {
    fn drop(&mut self) {
        let _ = Command::new("pactl")
            .args(["unload-module", &self.module])
            .output();
    }
}
