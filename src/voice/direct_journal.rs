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
    os::unix::fs::{MetadataExt, OpenOptionsExt},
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
    pub config: VoiceConfig,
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
    if record.graph != graph || graph.is_nil() || !record.socket.is_absolute() {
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
            .and_then(|graph| read(&entry.path(), graph));
        match record {
            Ok(record) => pending.push(DirectCleanup {
                helper: helper.to_owned(),
                source: record.source,
                graph: record.graph,
                server_cookie: Some(record.server_cookie),
                config: record.config,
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
