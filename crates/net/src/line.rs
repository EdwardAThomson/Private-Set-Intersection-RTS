//! A connection to the other machine: frames out, and frames in with a limit on the wait.

use std::io::{self, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use crate::frame::{self, Kind};
use crate::Stop;

/// A socket timeout applies to one write. A short write must not give the rest of the frame a fresh limit.
struct Writer<'a> {
    stream: &'a mut TcpStream,
    deadline: Instant,
}

impl Write for Writer<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.stream.set_write_timeout(Some(left))?;
        self.stream.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

/// One end of a connection. A thread of its own reads what arrives, so that both machines may send at once
/// without either waiting on the other to read, and so that a wait can end by the clock.
pub struct Line {
    stream: TcpStream,
    write_limit: Duration,
    arrived: Receiver<io::Result<(Kind, Vec<u8>)>>,
    /// The bytes this end has sent, frames' heads and all.
    pub sent: u64,
}

impl Line {
    pub fn new(stream: TcpStream) -> io::Result<Line> {
        stream.set_nodelay(true)?;
        let mut from = stream.try_clone()?;
        let write_limit = stream.write_timeout()?.unwrap_or(Duration::from_secs(10));
        // At most one frame queued and one being read, each bounded by frame::LIMIT.
        let (send, arrived) = sync_channel(1);
        std::thread::spawn(move || loop {
            let frame = frame::read(&mut from);
            let failed = frame.is_err();
            if send.send(frame).is_err() || failed {
                break;
            }
        });
        Ok(Line { stream, write_limit, arrived, sent: 0 })
    }

    /// Send one frame within the original socket write timeout, or ten seconds if none was set.
    /// A failed write can leave a partial frame, so the connection must then be dropped.
    pub fn send(&mut self, kind: Kind, bytes: &[u8]) -> Result<(), Stop> {
        self.send_until(kind, bytes, Instant::now() + self.write_limit)
    }

    pub(crate) fn send_until(&mut self, kind: Kind, bytes: &[u8], deadline: Instant) -> Result<(), Stop> {
        frame::write(&mut Writer { stream: &mut self.stream, deadline }, kind, bytes).map_err(|error| {
            match error.kind() {
                io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => Stop::Silent,
                _ => Stop::Gone(error.to_string()),
            }
        })?;
        self.sent += 5 + bytes.len() as u64;
        Ok(())
    }

    /// Both directions of an exchange share the same deadline, even when frames arrive in advance.
    pub(crate) fn exchange(&mut self, kind: Kind, bytes: &[u8], deadline: Instant) -> Result<Vec<u8>, Stop> {
        self.send_until(kind, bytes, deadline)?;
        let left = deadline.checked_duration_since(Instant::now()).ok_or(Stop::Silent)?;
        self.take(kind, left)
    }

    /// The next frame, which must be of `kind`, waiting no longer than `limit` for it.
    pub fn take(&mut self, kind: Kind, limit: Duration) -> Result<Vec<u8>, Stop> {
        match self.arrived.recv_timeout(limit) {
            Ok(Ok((got, bytes))) if got == kind => Ok(bytes),
            Ok(Ok((got, _))) => Err(Stop::Wrong(format!("sent {got:?} where {kind:?} was due"))),
            Ok(Err(error)) if error.kind() == io::ErrorKind::InvalidData => Err(Stop::Wrong(error.to_string())),
            Ok(Err(error)) => Err(Stop::Gone(error.to_string())),
            Err(RecvTimeoutError::Timeout) => Err(Stop::Silent),
            Err(RecvTimeoutError::Disconnected) => Err(Stop::Gone("the connection is closed".to_string())),
        }
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        // Ends the reading thread too.
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_expired_deadline_sends_nothing() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut line = Line::new(TcpStream::connect(listener.local_addr().unwrap()).unwrap()).unwrap();
        let (_peer, _) = listener.accept().unwrap();
        assert!(matches!(line.send_until(Kind::Turn, &[1], Instant::now()), Err(Stop::Silent)));
        assert_eq!(line.sent, 0);
    }
}
