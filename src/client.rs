use crate::{
    error::{Error, Result},
    protocol::*,
};
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
pub struct Client {
    pub state_dir: PathBuf,
}
impl Client {
    pub fn new(path: &Path) -> Self {
        Self {
            state_dir: path.into(),
        }
    }
    pub fn request(&self, request: Request) -> Result<Response> {
        let mut stream = UnixStream::connect(self.state_dir.join("service.sock"))?;
        stream.set_read_timeout(Some(Duration::from_secs(8)))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let bootstrap = request.is_bootstrap();
        let version = if bootstrap { 1 } else { VERSION };
        let body = serde_json::to_vec(&WireRequest {
            client_version: Some(BUILD_VERSION.into()),
            version,
            id,
            request,
        })?;
        if body.len() > MAX_MESSAGE {
            return Err(Error::Protocol("Request exceeds service size limit".into()));
        }
        stream.write_all(&body)?;
        stream.write_all(b"\n")?;
        let bytes = read_message(BufReader::new(stream))?;
        let response: WireResponse = serde_json::from_slice(&bytes)?;
        if response.version != version
            || (!bootstrap && response.service_version.as_deref() != Some(BUILD_VERSION))
        {
            return Err(Error::ServiceBuild {
                protocol_version: response.version,
                build_version: response.service_version,
            });
        }
        if response.id != id {
            return Err(Error::Protocol("Service response identity mismatch".into()));
        }
        response.result.map_err(|e| Error::Remote {
            kind: e.kind,
            message: e.message,
        })
    }
}
pub(crate) fn read_message(reader: impl BufRead) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut limited = reader.take((MAX_MESSAGE + 1) as u64);
    limited.read_until(b'\n', &mut bytes)?;
    if bytes.len() > MAX_MESSAGE || bytes.last() != Some(&b'\n') {
        return Err(Error::Protocol(
            "Incomplete or oversized service message".into(),
        ));
    }
    bytes.pop();
    Ok(bytes)
}

pub mod upgrade;
pub use upgrade::ensure_service;
