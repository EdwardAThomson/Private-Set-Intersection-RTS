//! Watching one side live: a player's machine shows its own half of the game, turn by turn, to whoever
//! connects to watch.
//!
//! A watcher sees what that player sees and no more, because that is all the player's machine holds. It is
//! still the player's to give: a watcher who sits with the other player is a friend telling what they see,
//! which no cryptography stops. Nothing a watcher sends is read.

use std::io;
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use sim::map::Map;
use sim::side::Side;

use crate::frame::{self, Kind};
use crate::line::Line;
use crate::seat::Setup;
use crate::Stop;

/// The player's end: the watchers connected so far, and the door for more.
pub struct Watchers {
    listener: TcpListener,
    setup: Vec<u8>,
    streams: Vec<TcpStream>,
}

impl Watchers {
    /// Opens the door at `address`. Watchers are told the match's map and settings as they arrive.
    pub fn listen(address: &str, setup: &Setup) -> io::Result<Watchers> {
        let listener = TcpListener::bind(address)?;
        listener.set_nonblocking(true)?;
        Ok(Watchers { listener, setup: setup.encode(), streams: Vec::new() })
    }

    pub fn address(&self) -> io::Result<std::net::SocketAddr> {
        self.listener.local_addr()
    }

    pub fn count(&self) -> usize {
        self.streams.len()
    }

    /// Lets in whoever has come, and shows every watcher the side as it stands, with `state` (a number the
    /// player's program chooses, for how the match stands). A watcher that cannot keep up is let go: the match
    /// never waits for one.
    pub fn show(&mut self, side: &Side, state: u8) {
        while let Ok((mut stream, _)) = self.listener.accept() {
            let ready = stream.set_nonblocking(false).is_ok()
                && stream.set_nodelay(true).is_ok()
                && stream.set_write_timeout(Some(Duration::from_millis(250))).is_ok()
                && frame::write(&mut stream, Kind::Setup, &self.setup).is_ok();
            if ready && self.streams.len() < 16 {
                self.streams.push(stream);
            }
        }
        let mut view = vec![state];
        view.extend_from_slice(&side.encode());
        self.streams.retain_mut(|stream| frame::write(stream, Kind::View, &view).is_ok());
    }
}

/// A watcher's end.
pub struct Watching {
    line: Line,
    pub setup: Setup,
    map: Arc<Map>,
}

impl Watching {
    pub fn join(stream: TcpStream) -> Result<Watching, Stop> {
        let mut line = Line::new(stream).map_err(|error| Stop::Gone(error.to_string()))?;
        let setup = Setup::decode(&line.take(Kind::Setup, Duration::from_secs(10))?)?;
        let map = Arc::new(setup.map.clone());
        Ok(Watching { line, setup, map })
    }

    /// The player's side after its next turn, and the state its program gave with it.
    pub fn next(&mut self, limit: Duration) -> Result<(Side, u8), Stop> {
        let view = self.line.take(Kind::View, limit)?;
        let (state, bytes) = view.split_first().ok_or_else(|| Stop::Wrong("an empty view".to_string()))?;
        let side = Side::decode(Arc::clone(&self.map), bytes)
            .ok_or_else(|| Stop::Wrong("a view that is no side of this game".to_string()))?;
        Ok((side, *state))
    }
}
