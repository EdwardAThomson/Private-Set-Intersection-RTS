//! The rules of the game.
//!
//! A [`side::Side`] is one player's own game: its units, buildings and money, and what it knows of the enemy. It
//! holds nothing of the enemy that its player has not been shown. It moves on by two things only: its player's
//! orders, and what the other side sends it, which is shots ([`side::Shot`]) and what stands on the cells it can
//! see ([`side::Record`]). So two machines can each run one side and stay in step by passing those two things
//! across, and a referee holding both players' orders can run both and check every message.
//!
//! [`game::Game`] is that referee's view: both sides in one place, passing each other exactly what the protocol
//! would, with the sight worked out directly. Tests play it; the audit replays it.
//!
//! Everything here is integer maths in a fixed order: no floating point, no clock, no randomness, no collection
//! whose order can differ between runs. The same orders give the same bytes on every machine.
//!
//! Time is in ticks of a tenth of a second. A turn is [`TICKS_PER_TURN`] ticks: shots cross between the sides at
//! the start of a turn. Every [`SIGHT_EVERY`] turns each side is shown what stands in its sight.

pub mod bot;
pub mod game;
pub mod kinds;
pub mod map;
pub mod mapgen;
pub mod path;
pub mod side;

/// Ticks in a turn. Shots made during a turn reach the other side at the start of the next.
pub const TICKS_PER_TURN: u32 = 2;
/// Turns between sight tests.
pub const SIGHT_EVERY: u32 = 2;

/// A tile of the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[repr(C)]
pub struct Cell {
    pub x: i32,
    pub y: i32,
}

impl Cell {
    pub const fn new(x: i32, y: i32) -> Cell {
        Cell { x, y }
    }

    /// The squared straight-line distance to another tile.
    pub fn dist2(self, other: Cell) -> i32 {
        let (dx, dy) = (self.x - other.x, self.y - other.y);
        dx * dx + dy * dy
    }

    /// The distance in king's moves: the larger of the two differences.
    pub fn steps(self, other: Cell) -> i32 {
        (self.x - other.x).abs().max((self.y - other.y).abs())
    }
}

/// Whether a squared distance is within a radius, drawn as a disc with the usual one-tile rounding of the edge
/// (`d2 <= r*r + r`), so a radius of 1 takes in the four neighbours and a radius of 0 only the tile itself.
pub fn within(d2: i32, radius: i32) -> bool {
    d2 <= radius * radius + radius
}
