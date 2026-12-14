use crate::error::{Error, Result};
use std::{
    io::{self, Write},
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};

const REPLY_TIMEOUT: Duration = Duration::from_secs(2);

pub(super) enum WriteProgress {
    Waiting,
    Partial,
    Complete,
}

pub(super) struct ReplyFrame {
    stream: UnixStream,
    bytes: Vec<u8>,
    sent: usize,
    blocked_until: Option<Instant>,
}

impl ReplyFrame {
    pub(super) fn new(stream: UnixStream, bytes: Vec<u8>) -> Result<Self> {
        stream.set_nonblocking(true)?;
        Ok(Self {
            stream,
            bytes,
            sent: 0,
            blocked_until: None,
        })
    }

    pub(super) fn send(&mut self) -> Result<WriteProgress> {
        match self.stream.write(&self.bytes[self.sent..]) {
            Ok(0) => Err(io::Error::from(io::ErrorKind::WriteZero).into()),
            Ok(n) => {
                self.sent += n;
                self.blocked_until = None;
                Ok(if self.sent == self.bytes.len() {
                    WriteProgress::Complete
                } else {
                    WriteProgress::Partial
                })
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => Ok(WriteProgress::Waiting),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                let now = Instant::now();
                let deadline = self.blocked_until.get_or_insert(now + REPLY_TIMEOUT);
                if now >= *deadline {
                    Err(Error::Timeout)
                } else {
                    Ok(WriteProgress::Waiting)
                }
            }
            Err(error) => Err(error.into()),
        }
    }

    pub(super) fn finish_shutdown(mut self) -> Result<()> {
        self.stream.set_nonblocking(false)?;
        self.stream.set_write_timeout(Some(REPLY_TIMEOUT))?;
        self.stream.write_all(&self.bytes[self.sent..])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn backpressured_reply() -> (UnixStream, ReplyFrame) {
        let (client, stream) = UnixStream::pair().unwrap();
        rustix::net::sockopt::set_socket_send_buffer_size(&stream, 4096).unwrap();
        let mut frame = ReplyFrame::new(stream, vec![b'a'; 1024 * 1024]).unwrap();
        assert!(matches!(frame.send().unwrap(), WriteProgress::Partial));
        assert!(matches!(frame.send().unwrap(), WriteProgress::Waiting));
        assert!(frame.blocked_until.is_some());
        (client, frame)
    }

    #[test]
    fn a_reply_expires_when_its_reader_remains_backpressured() {
        let (mut client, mut frame) = backpressured_reply();
        frame.blocked_until = Some(Instant::now());
        assert!(matches!(frame.send(), Err(Error::Timeout)));
        let sent = frame.sent;
        drop(frame);

        let mut received = Vec::new();
        client.read_to_end(&mut received).unwrap();
        assert_eq!(received.len(), sent);
    }

    #[test]
    fn a_reply_keeps_its_position_when_the_reader_resumes() {
        let (mut client, mut frame) = backpressured_reply();
        frame.blocked_until = Some(Instant::now());
        let sent = frame.sent;
        client.read_exact(&mut vec![0; sent]).unwrap();

        assert!(matches!(frame.send().unwrap(), WriteProgress::Partial));
        assert!(frame.sent > sent);
        assert!(frame.blocked_until.is_none());
    }
}
