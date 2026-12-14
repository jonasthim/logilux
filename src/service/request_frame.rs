use crate::{
    client::finish_message,
    error::{Error, Result},
    protocol::MAX_MESSAGE,
};
use std::{
    io::{self, BufRead, BufReader, Read},
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};

const REQUEST_TIMEOUT: Duration = Duration::from_millis(500);

pub(super) struct RequestFrame {
    reader: BufReader<UnixStream>,
    buffer: Vec<u8>,
    deadline: Instant,
}

impl RequestFrame {
    pub(super) fn new(stream: UnixStream) -> Result<Self> {
        let peer = rustix::net::sockopt::socket_peercred(&stream).map_err(io::Error::from)?;
        if peer.uid.as_raw() != unsafe { libc::geteuid() } {
            return Err(Error::Unavailable(
                "Service peer belongs to a different user".into(),
            ));
        }
        stream.set_nonblocking(true)?;
        Ok(Self {
            reader: BufReader::new(stream),
            buffer: Vec::new(),
            deadline: Instant::now() + REQUEST_TIMEOUT,
        })
    }

    pub(super) fn into_stream(self) -> UnixStream {
        self.reader.into_inner()
    }

    pub(super) fn receive(&mut self) -> Option<Result<Vec<u8>>> {
        let remaining = MAX_MESSAGE + 1 - self.buffer.len();
        let mut reader = (&mut self.reader).take(remaining as u64);
        match reader.read_until(b'\n', &mut self.buffer) {
            Ok(_) => Some(finish_message(std::mem::take(&mut self.buffer))),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                if Instant::now() >= self.deadline {
                    Some(Err(Error::Timeout))
                } else {
                    None
                }
            }
            Err(error) => Some(Err(error.into())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn more_bytes_do_not_extend_an_incomplete_requests_deadline() {
        let (mut client, stream) = UnixStream::pair().unwrap();
        let mut frame = RequestFrame::new(stream).unwrap();
        client.write_all(b"first").unwrap();
        assert!(frame.receive().is_none());

        frame.deadline = Instant::now();
        client.write_all(b"second").unwrap();
        assert!(matches!(frame.receive(), Some(Err(Error::Timeout))));
    }
}
