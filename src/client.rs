use crate::{
    error::{Error, Result},
    protocol::*,
};
use std::{
    io::BufRead,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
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
        self.request_until(request, Instant::now() + Duration::from_secs(8))
    }
    fn request_until(&self, request: Request, deadline: Instant) -> Result<Response> {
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
        let (mut stream, _) = upgrade::io::connect(&self.state_dir.join("service.sock"), deadline)?;
        upgrade::io::write_until(&mut stream, &body, deadline)?;
        upgrade::io::write_until(&mut stream, b"\n", deadline)?;
        let bytes = upgrade::read_reply(&mut stream, deadline)?;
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

#[cfg(test)]
mod deadline_tests {
    use super::*;
    use std::io::{BufReader, Write};
    use std::os::unix::net::UnixStream;
    use std::{
        os::{
            fd::AsRawFd,
            unix::{fs::PermissionsExt, net::UnixListener},
        },
        time::Instant,
    };
    fn listener() -> (tempfile::TempDir, UnixListener) {
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join("service.sock");
        let listener = UnixListener::bind(&path).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
        (t, listener)
    }
    #[test]
    fn ordinary_client_deadline_includes_full_unix_listen_backlog() {
        let (t, listener) = listener();
        assert_eq!(unsafe { libc::listen(listener.as_raw_fd(), 0) }, 0);
        let _queued = UnixStream::connect(t.path().join("service.sock")).unwrap();
        let start = Instant::now();
        let result = Client::new(t.path())
            .request_until(Request::Snapshot, start + Duration::from_millis(60));
        assert!(result.is_err());
        assert!(start.elapsed() < Duration::from_millis(200));
    }
    #[test]
    fn ordinary_client_partial_reply_cannot_renew_its_deadline() {
        let (t, listener) = listener();
        let server = std::thread::spawn(move || {
            let (mut peer, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(&peer).read_line(&mut line).unwrap();
            for _ in 0..15 {
                if peer.write_all(b" ").is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        let start = Instant::now();
        let result = Client::new(t.path())
            .request_until(Request::Snapshot, start + Duration::from_millis(60));
        let elapsed = start.elapsed();
        server.join().unwrap();
        assert!(result.is_err());
        assert!(elapsed < Duration::from_millis(200));
    }
}
