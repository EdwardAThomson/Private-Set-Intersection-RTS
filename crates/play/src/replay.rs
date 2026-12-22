//! A match played again from its record: both players' orders, tick by tick, in the full game.
//!
//! After a match each player shows its orders, and the rules are the same for everyone, so anyone with the
//! saved files can see all of it. The view is either one player's own, fog and all, or that player's with the
//! fog lifted: the same side, shown every tile and everything on it.

use std::collections::BTreeSet;
use std::path::Path;

use sim::game::Game;
use sim::map::Map;
use sim::side::{Order, Side};
use sim::{Cell, TICKS_PER_TURN};
use split::audit::{Reveal, Shown, Transcript};
use split::Settings;

use crate::score::Outcome;

/// What the keys do to a replay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Pause,
    /// Sit at a player's seat: 0 or 1.
    Seat(usize),
    /// Lift the fog, or let it fall again.
    Fog,
    Faster,
    Slower,
}

pub struct Replay {
    game: Game,
    orders: [Vec<Vec<Order>>; 2],
    pub settings: Settings,
    pub seat: usize,
    pub lifted: bool,
    pub paused: bool,
    /// Turns played for each turn's time: 1, 2, 4 or 8.
    pub speed: u32,
}

impl Replay {
    pub fn new(map: Map, orders: [Vec<Vec<Order>>; 2], settings: Settings) -> Replay {
        Replay { game: Game::new(map), orders, settings, seat: 0, lifted: true, paused: false, speed: 1 }
    }

    /// A replay from the files a match saves: the record, and what each player showed.
    pub fn load(directory: &Path) -> Result<Replay, String> {
        let read = |file: &str| {
            std::fs::read(directory.join(file)).map_err(|error| format!("{}: {error}", directory.join(file).display()))
        };
        let transcript = Transcript::decode(&read("transcript.bin")?).map_err(|error| error.to_string())?;
        let greetings = transcript.greetings()?;
        let mut orders = [Vec::new(), Vec::new()];
        for (player, orders) in orders.iter_mut().enumerate() {
            let bytes = read(&format!("reveal{player}.bin"))
                .map_err(|why| format!("{why} (a player who showed no orders cannot be replayed)"))?;
            let reveal = Reveal::decode(&bytes).map_err(|error| error.to_string())?;
            if split::sign::master_commitment(&reveal.master) != greetings[player].master {
                return Err(format!("reveal{player}.bin does not match the key promised for this match"));
            }
            // Older and local saves may have only the unsigned reveal.
            let name = format!("shown{player}.bin");
            match std::fs::read(directory.join(&name)) {
                Ok(bytes) => {
                    let shown = Shown::decode(&bytes).map_err(|error| error.to_string())?;
                    if shown.player as usize != player || shown.reveal != reveal || !shown.signed_for(&transcript) {
                        return Err(format!("{name} does not authenticate this player's reveal"));
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(format!("{name}: {error}")),
            }
            *orders = reveal.orders;
        }
        Ok(Replay::new(transcript.map, orders, transcript.settings))
    }

    /// The number of the turn about to be played, and how many the record holds.
    pub fn turns(&self) -> (u32, u32) {
        let ticks = self.orders[0].len().min(self.orders[1].len()) as u32;
        (self.game.tick / TICKS_PER_TURN, ticks / TICKS_PER_TURN)
    }

    pub fn ended(&self) -> bool {
        let (at, of) = self.turns();
        at >= of || self.game.over()
    }

    /// Plays one turn. Nothing happens at the end of the record.
    pub fn turn(&mut self) {
        if self.ended() {
            return;
        }
        for _ in 0..TICKS_PER_TURN {
            let tick = self.game.tick as usize;
            self.game.step([&self.orders[0][tick], &self.orders[1][tick]]);
        }
    }

    pub fn control(&mut self, control: Control) {
        match control {
            Control::Pause => self.paused = !self.paused,
            Control::Seat(seat) => self.seat = seat.min(1),
            Control::Fog => self.lifted = !self.lifted,
            Control::Faster => self.speed = (self.speed * 2).min(8),
            Control::Slower => self.speed = (self.speed / 2).max(1),
        }
    }

    /// The side to draw: the seat's own, or the same shown every tile and what the other player has on it.
    pub fn view(&self) -> Side {
        let mut side = self.game.sides[self.seat].clone();
        if self.lifted {
            let map = side.map_arc();
            let all: BTreeSet<Cell> =
                (0..map.height).flat_map(|y| (0..map.width).map(move |x| Cell::new(x, y))).collect();
            side.observe(&all, &self.game.sides[1 - self.seat].records());
        }
        side
    }

    /// How the match ended for the seat, once it has.
    pub fn outcome(&self) -> Option<Outcome> {
        let lost = [self.game.sides[self.seat].defeated(), self.game.sides[1 - self.seat].defeated()];
        match lost {
            [true, true] => Some(Outcome::Draw),
            [true, false] => Some(Outcome::Lost),
            [false, true] => Some(Outcome::Won),
            [false, false] => None,
        }
    }

    /// A line for the top of the picture: where the replay is and what the keys do.
    pub fn caption(&self) -> String {
        let (at, of) = self.turns();
        let seconds = at * TICKS_PER_TURN / 10;
        format!(
            "REPLAY  {}:{:02} OF {}:{:02}  PLAYER {}  {}  {}    SPACE: PAUSE  1 2: SEAT  F: FOG  + -: SPEED",
            seconds / 60,
            seconds % 60,
            of * TICKS_PER_TURN / 600,
            of * TICKS_PER_TURN / 10 % 60,
            self.seat + 1,
            if self.lifted { "FOG LIFTED" } else { "AS THE PLAYER SAW IT" },
            if self.paused { "PAUSED".to_string() } else { format!("SPEED {}", self.speed) },
        )
    }
}
