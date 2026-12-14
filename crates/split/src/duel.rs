//! Two seats in one program, each handed the other's signed bytes and nothing else.

use std::sync::Arc;

use sim::map::Map;
use sim::side::{Order, Side};

use crate::audit::{Report, Reveal, Shown, Transcript};
use crate::half::Seen;
use crate::sign::{Entry, Keys, Seat};
use crate::{Error, Settings};

/// How much has gone between the seats, in bytes, by kind of message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Sent {
    pub asks: u64,
    pub answers: u64,
    pub turns: u64,
    pub messages: u64,
}

impl Sent {
    pub fn bytes(&self) -> u64 {
        self.asks + self.answers + self.turns
    }
}

/// A match between two seats. It does what a network would: carries each seat's messages to the other, in
/// order. It also keeps the record of the match, and what each player would show for the audit.
pub struct Duel {
    pub seats: [Seat; 2],
    settings: Settings,
    keys: [Keys; 2],
    /// Each seat's turn message from the end of the last turn.
    last: [Option<Vec<u8>>; 2],
    pub sent: Sent,
    entries: Vec<Entry>,
    orders: [Vec<Vec<Order>>; 2],
    fingerprint: blake3::Hasher,
}

impl Duel {
    pub fn new(map: Map, keys: [Keys; 2], settings: Settings) -> Duel {
        let map = Arc::new(map);
        Duel::from_sides([Side::new(Arc::clone(&map), 0), Side::new(map, 1)], keys, settings)
    }

    /// A match that begins from two sides as they stand.
    pub fn from_sides(sides: [Side; 2], keys: [Keys; 2], settings: Settings) -> Duel {
        let [first, second] = sides;
        let mut seats = [Seat::from_side(first, keys[0], settings), Seat::from_side(second, keys[1], settings)];
        let hellos = [seats[0].hello().to_vec(), seats[1].hello().to_vec()];
        for player in 0..2 {
            seats[player].meet(&hellos[1 - player]).expect("two seats made for the same match");
        }
        Duel {
            seats,
            settings,
            keys,
            last: [None, None],
            sent: Sent::default(),
            entries: Vec::new(),
            orders: [Vec::new(), Vec::new()],
            fingerprint: blake3::Hasher::new(),
        }
    }

    fn carry(&mut self, signed: &[u8]) {
        self.fingerprint.update(&(signed.len() as u64).to_le_bytes());
        self.fingerprint.update(signed);
        self.entries.extend(Entry::of(signed));
        self.sent.messages += 1;
    }

    /// One turn, with each player's orders for each of its ticks. On a sight turn, returns what each half was
    /// able to open.
    pub fn turn(&mut self, orders: [&[Vec<Order>]; 2]) -> Result<Option<[Seen; 2]>, Error> {
        let last = std::mem::take(&mut self.last);
        let asks = [self.seats[0].start_turn(last[1].as_deref())?, self.seats[1].start_turn(last[0].as_deref())?];
        let seen = match asks {
            [Some(first), Some(second)] => {
                for ask in [&first, &second] {
                    self.carry(ask);
                    self.sent.asks += ask.len() as u64;
                }
                let answers = [self.seats[1].answer(&first)?, self.seats[0].answer(&second)?];
                for answer in &answers {
                    self.carry(answer);
                    self.sent.answers += answer.len() as u64;
                }
                Some([self.seats[0].see(&answers[0])?, self.seats[1].see(&answers[1])?])
            }
            _ => None,
        };
        for (player, orders) in orders.iter().enumerate() {
            let message = self.seats[player].end_turn(orders)?;
            self.carry(&message);
            self.sent.turns += message.len() as u64;
            self.last[player] = Some(message);
            self.orders[player].extend(orders.iter().cloned());
        }
        Ok(seen)
    }

    /// The number of the turn about to be played.
    pub fn turn_number(&self) -> u32 {
        self.seats[0].half().turn()
    }

    /// Whether either player has lost its last building.
    pub fn over(&self) -> bool {
        self.seats.iter().any(|seat| seat.half().lost())
    }

    /// The record of the match so far.
    pub fn transcript(&self) -> Transcript {
        Transcript {
            map: self.seats[0].side().map().clone(),
            settings: self.settings,
            hellos: [self.seats[0].hello().to_vec(), self.seats[1].hello().to_vec()],
            entries: self.entries.clone(),
        }
    }

    /// What each player shows after the match: its master key and its orders.
    pub fn reveals(&self) -> [Reveal; 2] {
        [0, 1].map(|player| Reveal { master: self.keys[player].master, orders: self.orders[player].clone() })
    }

    /// What each player shows, under its signature: what a judge is handed.
    pub fn shown(&self) -> [Shown; 2] {
        let reveals = self.reveals();
        [0, 1].map(|player| Shown {
            player: player as u8,
            signature: self.seats[player].sign_reveal(&reveals[player].encode()).expect("the seats have met"),
            reveal: reveals[player].clone(),
        })
    }

    /// The match as it is reported to a judge, with both players showing.
    pub fn report(&self) -> Report {
        Report { transcript: self.transcript(), shown: self.shown().to_vec() }
    }

    /// A hash of every byte carried so far, in order.
    pub fn fingerprint(&self) -> [u8; 32] {
        *self.fingerprint.finalize().as_bytes()
    }
}
