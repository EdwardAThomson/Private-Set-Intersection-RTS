//! Two machines: the match of [`split`] with a connection between the two seats.
//!
//! Nothing new is said between the players here. The asks, answers and turn messages are the signed bytes a
//! [`split::Seat`] makes, each in a [`frame`]; before them the host says which map and settings it means to
//! play, and after the last turn each player shows its master key and orders, so that each machine can run the
//! audit on the spot.
//!
//! What a connection adds is waiting. A player who will lose can stop answering, so each wait has a limit, and
//! a machine that waits past it stops the match and claims it. That claim is the one thing here that cannot be
//! proved to anyone else: a record shows what was signed, not what was never sent.

pub mod frame;
mod line;
mod seat;
mod watch;

pub use line::Line;
pub use seat::{Match, Setup};
pub use watch::{Watchers, Watching};

use split::Keys;

/// Why a match stopped before its end.
#[derive(Debug)]
pub enum Stop {
    /// The other machine sent nothing within the time limit.
    Silent,
    /// The connection closed or failed.
    Gone(String),
    /// The other machine sent something that is not this game's way of speaking: the wrong kind of frame, or a
    /// setup that cannot be played.
    Wrong(String),
    /// A message that the match cannot take: not signed by the other player, not what the turn calls for, or
    /// more than the match has room for.
    Match(split::Error),
}

impl std::fmt::Display for Stop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Stop::Silent => write!(f, "the other player did not answer in time"),
            Stop::Gone(why) => write!(f, "the connection was lost: {why}"),
            Stop::Wrong(why) => write!(f, "the other machine broke the connection's rules: {why}"),
            Stop::Match(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for Stop {}

impl From<split::Error> for Stop {
    fn from(error: split::Error) -> Stop {
        Stop::Match(error)
    }
}

/// A player's keys for one match under a name that lasts: the signing key is the one kept in the file at
/// `path`, made and written there the first time, and the master key is new. A judge knows a player by the
/// public half of the signing key, so whoever has this file is that player.
pub fn lasting_keys(path: &std::path::Path) -> std::io::Result<Keys> {
    let mut keys = random_keys();
    match std::fs::read(path) {
        Ok(bytes) => {
            keys.signing = bytes.as_slice().try_into().map_err(|_| {
                std::io::Error::new(std::io::ErrorKind::InvalidData, "not a key file: it is not 32 bytes long")
            })?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            std::io::Write::write_all(&mut options.open(path)?, &keys.signing)?;
        }
        Err(error) => return Err(error),
    }
    Ok(keys)
}

/// A player's two secrets for one match, from the machine's own source of randomness.
pub fn random_keys() -> Keys {
    let mut bytes = [0u8; 64];
    getrandom::fill(&mut bytes).expect("this machine has no source of randomness");
    let (master, signing) = bytes.split_at(32);
    Keys { master: master.try_into().expect("32 bytes"), signing: signing.try_into().expect("32 bytes") }
}
