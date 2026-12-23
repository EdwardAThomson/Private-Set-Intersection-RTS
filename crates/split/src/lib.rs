//! Split state: the game as two halves, each running one side and learning of the other only through messages.
//!
//! [`sim::game::Game`] holds both sides in one place and works out directly what each sees. Here nothing holds
//! both. A [`Half`] is one player's machine: its own [`sim::side::Side`], its master key, and nothing of the
//! other side but the bytes that side sent. Each turn the two halves exchange:
//!
//! 1. On a sight turn, an **ask** each: the cells the half can see, blinded, padded to a fixed count.
//! 2. An **answer** to each ask: a tag and a sealed packet for every cell the answering half has something on,
//!    padded to a fixed count and sorted by tag, and the asker's blinded cells multiplied by the answerer's
//!    secret number.
//! 3. At the end of the turn, a **turn** message each: a salted hash of the half's whole state, and the shots
//!    it fired.
//!
//! The asker can open exactly the packets of the cells both hold, which is Private Set Intersection ([`psi`]).
//! The answerer cannot tell which those were, or which cells were asked about. Every message of one kind is the
//! same length whatever is in it, but for the list of shots, which is public.
//!
//! Every secret comes from the half's master key by [`psi::derive`], so that a referee given the key after the
//! game can recompute every byte the half should have sent. That is the [`audit`]: each player signs what it
//! sends ([`Seat`]), the signed record of a match is kept, and afterwards both players show their master keys
//! and their orders. The audit plays both sides again and names the first message that an honest machine would
//! not have sent. [`Duel`] is two seats in one program, passing each other's bytes; over a network the same
//! bytes go through a socket.

pub mod audit;
mod duel;
mod half;
pub mod save;
pub mod sign;
pub mod wire;

pub use duel::{Duel, Sent};
pub use half::{Hack, Half, Seen, CHEATS};
pub use sign::{Keys, Seat};

use sim::Cell;

/// What the two players agree on before a match, besides the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Sight is tested on blocks of `block` by `block` tiles: 1 for tiles. With blocks, a packet holds every
    /// tile of its block, so a dishonest asker can learn of things up to `block - 1` tiles beyond its sight.
    pub block: i32,
    /// How many blocks an ask always holds. A half that sees more cannot play at these settings.
    pub sight_room: usize,
    /// How many blocks an answer always holds.
    pub held_room: usize,
}

impl Settings {
    /// Exact sight, tile by tile: what a desktop with a few cores affords (`docs/speed.md`).
    pub const TILES: Settings = Settings { block: 1, sight_room: 1024, held_room: 128 };
    /// Sight on 2 by 2 blocks: about a third of the work, for one thread in a browser.
    pub const BLOCKS: Settings = Settings { block: 2, sight_room: 320, held_room: 96 };

    /// The block a tile is in.
    pub fn block_of(&self, cell: Cell) -> (i32, i32) {
        (cell.x.div_euclid(self.block), cell.y.div_euclid(self.block))
    }

    /// The name both halves give a block in an exchange, in the C++ library's form for a cell at a level.
    pub fn element(&self, block: (i32, i32)) -> String {
        format!("L{}:{} {}", self.block, block.0, block.1)
    }

    /// The tiles of a block, row by row: the order of the records in its packet.
    pub fn tiles(&self, block: (i32, i32)) -> impl Iterator<Item = Cell> {
        let size = self.block;
        (0..size * size).map(move |i| Cell::new(block.0 * size + i % size, block.1 * size + i / size))
    }

    /// The length of every packet's payload.
    pub fn payload_len(&self) -> usize {
        (self.block * self.block) as usize * wire::RECORD_BYTES
    }
}

/// Why a half stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The other half's message cannot be read, or is not the one due now. Says what was wrong.
    Message(&'static str),
    /// The other half's answer failed inside the exchange: a point off the curve, or a packet that matched and
    /// did not open.
    Exchange(psi::Error),
    /// The message is not signed by the other player for this match.
    Signature,
    /// The other player's greeting cannot be read, or is for another match.
    Hello(&'static str),
    /// This half sees, or holds, more blocks than the settings have room for.
    NoRoom { blocks: usize, room: usize },
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Message(what) => write!(f, "bad message: {what}"),
            Error::Signature => write!(f, "not signed by the other player for this match"),
            Error::Hello(what) => write!(f, "bad greeting: {what}"),
            Error::Exchange(error) => write!(f, "the exchange failed: {error:?}"),
            Error::NoRoom { blocks, room } => write!(f, "{blocks} blocks, and the match has room for {room}"),
        }
    }
}

impl std::error::Error for Error {}
