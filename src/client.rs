use crate::{
    error::{Error, Result},
    protocol::*,
};
use std::{
    io::BufRead,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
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
        if matches!(request, Request::MicrophoneStatus) {
            return self.request_until(request, Instant::now() + Duration::from_millis(100));
        }
        // Leave room for one lighting command already on the service thread.
        let timeout = HOST_CONTROL_BUDGET
            + match &request {
                Request::SetHostControl { .. } => HOST_CONTROL_BUDGET + Duration::from_secs(2),
                Request::SelectOnboardProfile { .. } => {
                    crate::devices::onboard::SELECT_BUDGET + Duration::from_secs(1)
                }
                Request::ApplyOnboardProfile { .. } | Request::SetOnboardProfileEnabled { .. } => {
                    crate::devices::onboard::WRITE_BUDGET + Duration::from_secs(1)
                }
                _ => APPLY_DEVICE_WINDOW + Duration::from_secs(1),
            };
        self.request_until(request, Instant::now() + timeout)
    }
    fn request_until(&self, request: Request, deadline: Instant) -> Result<Response> {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let bootstrap = request.is_bootstrap();
        let version = if bootstrap { 1 } else { VERSION };
        let body = serde_json::to_vec(&WireRequest {
            client_version: Some(BUILD_VERSION.into()),
            deadline_monotonic_ns: if bootstrap {
                None
            } else {
                Some(WireRequest::deadline_at(deadline)?)
            },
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
        Self::decode_reply(&bytes, id, version, bootstrap)
    }
    fn decode_reply(bytes: &[u8], id: u64, version: u32, bootstrap: bool) -> Result<Response> {
        let response: WireResponse = serde_json::from_slice(bytes)?;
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
    pub(crate) fn camera_preview(
        &self,
        device_id: &str,
        session_id: uuid::Uuid,
        selection: crate::camera::native::PreviewSelection,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<(crate::camera::preview::SessionDescriptor, i32)> {
        use crate::camera::transport::{DeadlineIo, nonblocking};
        use std::io::{BufReader, Write};
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let request = WireRequest {
            client_version: Some(BUILD_VERSION.into()),
            deadline_monotonic_ns: Some(WireRequest::deadline_at(deadline)?),
            version: VERSION,
            id,
            request: Request::StartCameraPreview {
                device_id: device_id.into(),
                session_id,
                selection,
            },
        };
        let body = serde_json::to_vec(&request)?;
        if body.len() > MAX_MESSAGE {
            return Err(Error::Protocol("Request exceeds service size limit".into()));
        }
        let (mut stream, peer) = upgrade::io::connect_cancellable(
            &self.state_dir.join("service.sock"),
            deadline,
            cancel,
        )?;
        nonblocking(&stream)?;
        let mut io = DeadlineIo::new(&mut stream, cancel, Some(deadline));
        io.write_all(&body)?;
        io.write_all(b"\n")?;
        let bytes = read_message(BufReader::new(&mut io))?;
        let response = Self::decode_reply(&bytes, id, VERSION, false)?;
        if cancel.load(Ordering::Acquire) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::ConnectionAborted,
                "Camera preview cancelled",
            )
            .into());
        }
        if Instant::now() >= deadline {
            return Err(Error::Timeout);
        }
        let Response::CameraPreviewSession(descriptor) = response else {
            return Err(Error::Protocol("Unexpected camera preview response".into()));
        };
        if descriptor.device_id != device_id
            || descriptor.session_id != session_id
            || !descriptor.socket_name.starts_with("logilux-preview-")
            || descriptor.socket_name.len() > 107
            || descriptor.socket_name.as_bytes().contains(&0)
        {
            return Err(Error::Protocol(
                "Camera preview identity does not match the request".into(),
            ));
        }
        Ok((descriptor, peer.pid))
    }
}
pub(crate) fn read_message(reader: impl BufRead) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut limited = reader.take((MAX_MESSAGE + 1) as u64);
    limited.read_until(b'\n', &mut bytes)?;
    finish_message(bytes)
}

pub(crate) fn finish_message(mut bytes: Vec<u8>) -> Result<Vec<u8>> {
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
        let client = Client::new(t.path());
        let (finished, result) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_millis(60);
            let _ = finished.send(client.request_until(Request::Snapshot, deadline));
        });
        // Keep the queue full while waiting for the actual timeout. A test
        // watchdog detects a blocked connect without using a scheduler benchmark.
        let result = result
            .recv_timeout(Duration::from_secs(3))
            .expect("client did not return while the listen backlog was full");
        assert!(matches!(result, Err(Error::Timeout)), "{result:?}");
        worker.join().unwrap();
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
