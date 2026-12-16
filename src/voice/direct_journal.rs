//! Recovery records for microphone effects owned by the service.
use super::DirectCleanup;
use crate::{
    capture::SourceTarget,
    dsp::VoiceConfig,
    error::{Error, Result},
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::Read,
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
};
use uuid::Uuid;

pub const RECOVERY_SOCKET_ENV: &str = "LOGILUX_DIRECT_MICROPHONE_RECOVERY_SOCKET";
pub const STATE_ENV: &str = "LOGILUX_DIRECT_MICROPHONE_STATE";
const RECORD_LIMIT: u64 = 64 * 1024;

#[derive(Deserialize, Serialize)]
pub struct Record {
    pub source: SourceTarget,
    pub graph: Uuid,
    pub server_cookie: u32,
    pub socket: PathBuf,
    pub peer: Option<PipeWirePeer>,
    pub config: VoiceConfig,
    #[serde(default)]
    pub receipt_required: bool,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct PipeWirePeer {
    boot: Uuid,
    namespace: PathBuf,
    pid: u32,
    start: u64,
}

fn boot_identity() -> Option<Uuid> {
    Uuid::try_parse(
        fs::read_to_string("/proc/sys/kernel/random/boot_id")
            .ok()?
            .trim(),
    )
    .ok()
}

fn pid_namespace() -> Option<PathBuf> {
    fs::read_link("/proc/self/ns/pid").ok()
}

fn process_identity(pid: u32) -> std::io::Result<(u8, u64)> {
    let stat = fs::read(format!("/proc/{pid}/stat"))?;
    // The command name can contain spaces and parentheses. The remaining
    // fields start at field 3, and field 22 is the start time in clock ticks.
    let fields = stat.rsplit(|byte| *byte == b')').next().unwrap_or_default();
    let mut fields = fields
        .split(u8::is_ascii_whitespace)
        .filter(|field| !field.is_empty());
    let state = fields.next().and_then(|field| field.first()).copied();
    let start = fields
        .nth(18)
        .and_then(|value| std::str::from_utf8(value).ok())
        .and_then(|value| value.parse::<u64>().ok());
    state
        .zip(start)
        .ok_or_else(|| std::io::Error::other("Invalid PipeWire peer identity"))
}

impl PipeWirePeer {
    pub fn capture(pid: u32) -> Option<Self> {
        if pid <= 1 {
            return None;
        }
        let (_, start) = process_identity(pid).ok()?;
        let executable = fs::read_link(format!("/proc/{pid}/exe")).ok()?;
        // Socket activation can report the listener's creator. Only a PipeWire
        // daemon is useful as proof that this remote can no longer own a graph.
        if executable.file_name() != Some(std::ffi::OsStr::new("pipewire"))
            || process_identity(pid).ok()?.1 != start
        {
            return None;
        }
        Some(Self {
            boot: boot_identity()?,
            namespace: pid_namespace()?,
            pid,
            start,
        })
    }

    pub(crate) fn retired(&self) -> bool {
        if boot_identity().is_some_and(|boot| boot != self.boot) {
            return true;
        }
        if boot_identity() != Some(self.boot) || pid_namespace().as_ref() != Some(&self.namespace) {
            return false;
        }
        match process_identity(self.pid) {
            Ok((state, start)) => start != self.start || matches!(state, b'Z' | b'X'),
            Err(error) => error.kind() == std::io::ErrorKind::NotFound,
        }
    }
}

pub fn valid_socket(path: &Path) -> bool {
    path.is_absolute()
        || path.as_os_str().as_bytes().starts_with(b"@") && path.as_os_str().len() > 1
}

fn file_name(graph: Uuid) -> String {
    format!("direct-mic-{}.json", graph.simple())
}

impl Record {
    pub fn write(&self, state: &Path) -> Result<()> {
        let mut temporary = tempfile::NamedTempFile::new_in(state)?;
        serde_json::to_writer(temporary.as_file_mut(), self)?;
        temporary.as_file().sync_all()?;
        temporary
            .persist_noclobber(state.join(file_name(self.graph)))
            .map_err(|error| error.error)?;
        File::open(state)?.sync_all()?;
        Ok(())
    }
}

pub fn remove(state: &Path, graph: Uuid) -> Result<()> {
    match fs::remove_file(state.join(file_name(graph))) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

pub(crate) fn find(state: &Path, graph: Uuid) -> Result<Option<Record>> {
    match read(&state.join(file_name(graph)), graph) {
        Ok(record) => Ok(Some(record)),
        Err(Error::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn read(path: &Path, graph: Uuid) -> Result<Record> {
    let invalid = || Error::Protocol("Invalid direct microphone recovery record".into());
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file()
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.mode() & 0o077 != 0
        || metadata.len() > RECORD_LIMIT
    {
        return Err(invalid());
    }
    let record: Record = serde_json::from_reader(file.take(RECORD_LIMIT))?;
    if record.graph != graph || graph.is_nil() || !valid_socket(&record.socket) {
        return Err(invalid());
    }
    Ok(record)
}

pub(crate) fn load(state: &Path, helper: &Path) -> Result<(Vec<DirectCleanup>, Vec<String>)> {
    let mut pending = Vec::new();
    let mut errors = Vec::new();
    for entry in fs::read_dir(state)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(id) = name
            .to_str()
            .and_then(|name| name.strip_prefix("direct-mic-")?.strip_suffix(".json"))
        else {
            continue;
        };
        if pending.len() >= 16 {
            errors.push("More microphone recovery records remain".into());
            break;
        }
        let record = Uuid::try_parse(id)
            .map_err(|_| Error::Protocol("Invalid recovery record filename".into()))
            .and_then(|graph| {
                if name != std::ffi::OsStr::new(&file_name(graph)) {
                    return Err(Error::Protocol(
                        "Noncanonical recovery record filename".into(),
                    ));
                }
                read(&entry.path(), graph)
            });
        match record {
            Ok(record) => pending.push(DirectCleanup {
                helper: helper.to_owned(),
                source: record.source,
                graph: record.graph,
                server_cookie: Some(record.server_cookie),
                config: record.config,
                receipt_required: record.receipt_required,
                journal: Some(state.to_owned()),
            }),
            Err(error) if errors.len() < 8 => {
                errors.push(format!("{}: {error}", name.to_string_lossy()))
            }
            Err(_) => (),
        }
    }
    Ok((pending, errors))
}
