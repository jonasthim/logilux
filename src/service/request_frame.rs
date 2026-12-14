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
    deadline: Option<Instant>,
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
            deadline: None,
        })
    }

    pub(super) fn into_stream(self) -> UnixStream {
        self.reader.into_inner()
    }

    pub(super) fn receive(&mut self) -> Option<Result<Vec<u8>>> {
        let remaining = MAX_MESSAGE + 1 - self.buffer.len();
        let mut reader = (&mut self.reader).take(remaining as u64);
        let result = reader.read_until(b'\n', &mut self.buffer);
        let now = Instant::now();
        if self.deadline.is_some_and(|deadline| now >= deadline) {
            return Some(Err(Error::Timeout));
        }
        match result {
            Ok(_) => Some(finish_message(std::mem::take(&mut self.buffer))),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                // A request already buffered behind a serial command still gets its
                // first read. Start the window once this stream needs more bytes.
                self.deadline.get_or_insert(now + REQUEST_TIMEOUT);
                None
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

        frame.deadline = Some(Instant::now());
        client.write_all(b"second").unwrap();
        assert!(matches!(frame.receive(), Some(Err(Error::Timeout))));
    }
    #[test]
    fn completing_a_partial_frame_after_its_deadline_does_not_dispatch_it() {
        let (mut client, stream) = UnixStream::pair().unwrap();
        let mut frame = RequestFrame::new(stream).unwrap();
        client.write_all(b"first").unwrap();
        assert!(frame.receive().is_none());

        frame.deadline = Some(Instant::now());
        client.write_all(b"second\n").unwrap();
        assert!(matches!(frame.receive(), Some(Err(Error::Timeout))));
    }
}
