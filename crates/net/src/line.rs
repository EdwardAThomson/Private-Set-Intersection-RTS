//! A connection to the other machine: frames out, and frames in with a limit on the wait.

use std::io;
use std::net::{Shutdown, TcpStream};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::Duration;

use crate::frame::{self, Kind};
use crate::Stop;

/// One end of a connection. A thread of its own reads what arrives, so that both machines may send at once
/// without either waiting on the other to read, and so that a wait can end by the clock.
pub struct Line {
    stream: TcpStream,
    arrived: Receiver<io::Result<(Kind, Vec<u8>)>>,
    /// The bytes this end has sent, frames' heads and all.
    pub sent: u64,
}

impl Line {
    pub fn new(stream: TcpStream) -> io::Result<Line> {
        stream.set_nodelay(true)?;
        let mut from = stream.try_clone()?;
        let (send, arrived) = channel();
        std::thread::spawn(move || loop {
            let frame = frame::read(&mut from);
            let failed = frame.is_err();
            if send.send(frame).is_err() || failed {
                break;
            }
        });
        Ok(Line { stream, arrived, sent: 0 })
    }

    pub fn send(&mut self, kind: Kind, bytes: &[u8]) -> Result<(), Stop> {
        frame::write(&mut self.stream, kind, bytes).map_err(|error| Stop::Gone(error.to_string()))?;
        self.sent += 5 + bytes.len() as u64;
        Ok(())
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
