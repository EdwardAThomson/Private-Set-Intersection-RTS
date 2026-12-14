//! One player's machine.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use psi::derive::{self, Role};
use psi::{Receiver, Sender, PACKET_OVERHEAD};
use sim::kinds::Kind;
use sim::map::Map;
use sim::side::{footprint, Order, Record, Shot, Side};
use sim::{Cell, SIGHT_EVERY, TICKS_PER_TURN};

use crate::wire::{self, Message, RECORD_BYTES};
use crate::{Error, Settings};

/// Where a half is in its turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// Waiting for the other half's last turn message.
    Start,
    /// In a sight test: whether this half has yet answered the other's ask, and seen the answer to its own.
    Sight { answered: bool, seen: bool },
    /// Ready to run the turn's ticks.
    Play,
}

/// An ask that is waiting for its answer.
struct Asked {
    receiver: Receiver,
    /// The block each element of the ask stood for, in the order sent; `None` for padding.
    blocks: Vec<Option<(i32, i32)>>,
    sight: BTreeSet<Cell>,
}

/// What a sight test showed a half: every record it could open. With blocks larger than a tile this can hold
/// tiles just outside its sight, which the half's own game does not take in.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Seen {
    pub records: BTreeMap<Cell, Record>,
}

/// What a hacked client does that an honest one does not. Every field left as it starts is honest play.
///
/// This is here so that the cheats can be played for real, in tests and for show, and the audit seen to catch
/// each one. Nothing sets it but [`Half::hack`].
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Hack {
    /// Tiles to ask about besides those in sight, and to take in as if they were.
    pub peek: Vec<Cell>,
    /// Units and buildings of its own to leave out of its answers, by id.
    pub hide: Vec<u32>,
    /// A record to give for a tile in place of the true one.
    pub decoy: Option<(Cell, Record)>,
    /// A shot to add to each turn's shots.
    pub phantom: Option<Shot>,
    /// Take no damage from the other side's shots.
    pub shrug: bool,
    /// Money from nowhere, each turn.
    pub mint: i32,
    /// Never say that it has lost.
    pub deny: bool,
}

/// The cheats that have a name, for the commands and the page that play them.
pub const CHEATS: [&str; 7] = ["peek", "hide", "decoy", "phantom", "shrug", "mint", "deny"];

impl Hack {
    /// The hacked client called `name` (one of [`CHEATS`]) for the player whose side this is, as that side
    /// stands now: it looks at the other player's start, hides what it has at this moment, and so on.
    pub fn named(name: &str, side: &Side) -> Option<Hack> {
        let me = side.player;
        let (own, other) = (side.map().starts[me], side.map().starts[1 - me]);
        let near = |c: Cell, reach: i32| {
            (-reach..=reach).flat_map(move |dy| (-reach..=reach).map(move |dx| Cell::new(c.x + dx, c.y + dy)))
        };
        // Six tiles from the other start, on this player's side of it.
        let toward = |from: i32, to: i32| if to >= from { 6 } else { -6 };
        Some(match name {
            "peek" => Hack { peek: near(other, 6).collect(), ..Hack::default() },
            "hide" => Hack { hide: side.entities().map(|e| e.id).collect(), ..Hack::default() },
            "decoy" => {
                let record = Record { unit: Some((9999, Kind::Tank, 300)), ..Record::default() };
                Hack { decoy: Some((Cell::new(own.x - 2, own.y), record)), ..Hack::default() }
            }
            "phantom" => {
                let from = Cell::new(other.x + toward(other.x, own.x), other.y + toward(other.y, own.y));
                let shot = Shot { shooter: 9999, kind: Kind::Artillery, from, at: other, target: None };
                Hack { phantom: Some(shot), ..Hack::default() }
            }
            "shrug" => Hack { shrug: true, ..Hack::default() },
            "mint" => Hack { mint: 200, ..Hack::default() },
            "deny" => Hack { deny: true, ..Hack::default() },
            _ => return None,
        })
    }
}

/// One player's machine: its own side of the game, its master key, and nothing of the other side but what the
/// other side's messages gave it.
///
/// A turn goes [`Half::start_turn`], then on a sight turn [`Half::answer`] and [`Half::see`] in either order,
/// then [`Half::end_turn`].
pub struct Half {
    side: Side,
    master: [u8; 32],
    settings: Settings,
    turn: u32,
    stage: Stage,
    asked: Option<Asked>,
    /// Whether the other half has said that it has lost.
    won: bool,
    hack: Hack,
}

impl Half {
    pub fn new(map: Arc<Map>, player: usize, master: [u8; 32], settings: Settings) -> Half {
        Half::from_side(Side::new(map, player), master, settings)
    }

    /// A half that takes up a side as it stands, at the start of turn 0: for a match that does not begin from
    /// the usual start.
    pub fn from_side(side: Side, master: [u8; 32], settings: Settings) -> Half {
        Half { side, master, settings, turn: 0, stage: Stage::Start, asked: None, won: false, hack: Hack::default() }
    }

    /// This half's own game. It holds of the other side only what sight tests and shots have shown.
    pub fn side(&self) -> &Side {
        &self.side
    }

    pub fn turn(&self) -> u32 {
        self.turn
    }

    /// Whether the other half has said that it has lost its last building.
    pub fn won(&self) -> bool {
        self.won
    }

    /// Whether this half has lost its last building.
    pub fn lost(&self) -> bool {
        self.side.defeated()
    }

    /// Makes this a hacked client from now on.
    pub fn hack(&mut self, hack: Hack) {
        self.hack = hack;
    }

    fn other(&self) -> u8 {
        1 - self.side.player as u8
    }

    fn seed(&self) -> [u8; 32] {
        derive::turn_seed(&self.master, self.turn as u64)
    }

    /// Starts a turn with the other half's message from the end of the last one (`None` only at turn 0): its
    /// shots land. On a sight turn, returns this half's ask.
    pub fn start_turn(&mut self, last: Option<&[u8]>) -> Result<Option<Vec<u8>>, Error> {
        if self.stage != Stage::Start {
            return Err(Error::Message("a turn is already under way"));
        }
        match (self.turn, last) {
            (0, None) => {}
            (0, Some(_)) => return Err(Error::Message("nothing comes before the first turn")),
            (_, None) => return Err(Error::Message("the last turn's message is missing")),
            (_, Some(bytes)) => {
                let Message::Turn { turn, player, lost, shots, .. } = Message::decode(bytes)? else {
                    return Err(Error::Message("not a turn message"));
                };
                if turn + 1 != self.turn || player != self.other() {
                    return Err(Error::Message("a turn message for another turn, or from the wrong player"));
                }
                let map = self.side.map();
                if shots.iter().any(|s| !map.inside(s.from) || !map.inside(s.at)) {
                    return Err(Error::Message("a shot from or at a place off the map"));
                }
                self.won |= lost;
                if !self.hack.shrug {
                    self.side.begin_turn(&shots);
                }
            }
        }
        if !self.turn.is_multiple_of(SIGHT_EVERY) {
            self.stage = Stage::Play;
            return Ok(None);
        }

        let mut sight = self.side.sight();
        sight.extend(self.hack.peek.iter().filter(|c| self.side.map().inside(**c)));
        let blocks: BTreeSet<(i32, i32)> = sight.iter().map(|c| self.settings.block_of(*c)).collect();
        let named: BTreeMap<String, (i32, i32)> = blocks.iter().map(|b| (self.settings.element(*b), *b)).collect();
        let room = self.settings.sight_room;
        let (seed, me) = (self.seed(), self.side.player as u8);
        let elements: Vec<String> = named.keys().cloned().collect();
        let padded = derive::pad(&elements, room, &derive::subseed(&seed, 0, me, Role::Padding))
            .ok_or(Error::NoRoom { blocks: elements.len(), room })?;
        let (receiver, blinded) = Receiver::start(&padded, derive::receiver_scalars(room, &seed, 0, me));
        let blocks = padded.iter().map(|element| named.get(element).copied()).collect();
        self.asked = Some(Asked { receiver, blocks, sight });
        self.stage = Stage::Sight { answered: false, seen: false };
        Ok(Some(Message::Ask { turn: self.turn, player: me, blinded }.encode()))
    }

    /// Answers the other half's ask: a sealed packet for every block this half has something on, and the
    /// asker's points multiplied. This half learns nothing from doing so.
    pub fn answer(&mut self, ask: &[u8]) -> Result<Vec<u8>, Error> {
        let Stage::Sight { answered: false, seen } = self.stage else {
            return Err(Error::Message("no ask is due"));
        };
        let Message::Ask { turn, player, blinded } = Message::decode(ask)? else {
            return Err(Error::Message("not an ask"));
        };
        if turn != self.turn || player != self.other() {
            return Err(Error::Message("an ask for another turn, or from the wrong player"));
        }
        if blinded.len() != self.settings.sight_room {
            return Err(Error::Message("an ask of the wrong size"));
        }

        // Every block with anything of this side's on it, each with the records of all its tiles.
        let mut records = self.side.records();
        records.retain(|_, record| {
            record.unit = record.unit.filter(|unit| !self.hack.hide.contains(&unit.0));
            record.building = record.building.filter(|building| !self.hack.hide.contains(&building.0));
            *record != Record::default()
        });
        records.extend(self.hack.decoy);
        let held: BTreeSet<(i32, i32)> = records.keys().map(|c| self.settings.block_of(*c)).collect();
        let mut payloads: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for block in held {
            let mut payload = Vec::with_capacity(self.settings.payload_len());
            for tile in self.settings.tiles(block) {
                payload.extend_from_slice(&wire::pack(&records.get(&tile).copied().unwrap_or_default()));
            }
            payloads.insert(self.settings.element(block), payload);
        }
        let room = self.settings.held_room;
        let (seed, asker) = (self.seed(), self.other());
        let elements: Vec<String> = payloads.keys().cloned().collect();
        let padded = derive::pad(&elements, room, &derive::subseed(&seed, 0, asker, Role::Padding))
            .ok_or(Error::NoRoom { blocks: elements.len(), room })?;
        // Padding gets a packet like any other. Nobody can open it, and it cannot be told from a real one.
        let nothing = vec![0u8; self.settings.payload_len()];
        let payloads: Vec<&[u8]> =
            padded.iter().map(|element| payloads.get(element).map_or(nothing.as_slice(), Vec::as_slice)).collect();
        let (sender, sealed) = Sender::start_sealed(&padded, &payloads, derive::sender_scalar(&seed, 0, asker))
            .map_err(Error::Exchange)?;
        let transformed = sender.answer(&blinded).map_err(Error::Exchange)?;
        self.stage = Stage::Sight { answered: true, seen };
        Ok(Message::Answer { turn: self.turn, player: self.side.player as u8, sealed, transformed }.encode())
    }

    /// Takes the answer to this half's ask: opens the packets of the blocks both hold, and shows this half's
    /// side what stands in its sight.
    pub fn see(&mut self, answer: &[u8]) -> Result<Seen, Error> {
        let Stage::Sight { answered, seen: false } = self.stage else {
            return Err(Error::Message("no answer is due"));
        };
        let Message::Answer { turn, player, sealed, transformed } = Message::decode(answer)? else {
            return Err(Error::Message("not an answer"));
        };
        if turn != self.turn || player != self.other() {
            return Err(Error::Message("an answer for another turn, or from the wrong player"));
        }
        let packet = self.settings.payload_len() + PACKET_OVERHEAD;
        if sealed.len() != self.settings.held_room
            || sealed.iter().any(|s| s.packet.len() != packet)
            || transformed.len() != self.settings.sight_room
        {
            return Err(Error::Message("an answer of the wrong size"));
        }
        let Some(asked) = self.asked.take() else {
            return Err(Error::Message("no answer is due"));
        };

        let map = self.side.map();
        let mut seen = Seen::default();
        for opened in asked.receiver.open(&sealed, &transformed).map_err(Error::Exchange)? {
            // Padding matches nothing but by a chance of one in 2^64; if it ever did, there is nothing to read.
            let Some(block) = asked.blocks[opened.index] else { continue };
            for (tile, bytes) in self.settings.tiles(block).zip(opened.payload.chunks(RECORD_BYTES)) {
                let record = wire::unpack(bytes).ok_or(Error::Message("a packet no honest half writes"))?;
                if record == Record::default() {
                    continue;
                }
                let stands_here = record
                    .building
                    .is_none_or(|(_, kind, _, origin)| map.inside(origin) && footprint(kind, origin).contains(&tile));
                if !map.inside(tile) || !stands_here {
                    return Err(Error::Message("a packet that puts a thing where it cannot be"));
                }
                seen.records.insert(tile, record);
            }
        }
        self.side.observe(&asked.sight, &seen.records);
        self.stage = Stage::Sight { answered, seen: true };
        Ok(seen)
    }

    /// Runs the turn's ticks, one list of orders for each, and returns the turn message: a salted hash of this
    /// half's whole state, whether it has lost, and the shots it fired.
    pub fn end_turn(&mut self, orders: &[Vec<Order>]) -> Result<Vec<u8>, Error> {
        if !matches!(self.stage, Stage::Play | Stage::Sight { answered: true, seen: true }) {
            return Err(Error::Message("the turn's sight test is not finished"));
        }
        if orders.len() != TICKS_PER_TURN as usize {
            return Err(Error::Message("orders for the wrong number of ticks"));
        }
        self.side.money += self.hack.mint;
        let mut shots = Vec::new();
        for orders in orders {
            shots.extend(self.side.tick(orders));
        }
        shots.extend(self.hack.phantom);
        let lost = self.side.defeated() && !self.hack.deny;
        let state = state_hash(&self.master, self.turn, &self.side);
        let message = Message::Turn { turn: self.turn, player: self.side.player as u8, state, lost, shots };
        self.turn += 1;
        self.stage = Stage::Start;
        Ok(message.encode())
    }
}

/// What a half commits to at the end of a turn: a hash of its side's whole state, salted from its master key so
/// that nothing can be learnt from it by trying states. With the key, anyone can check it.
pub fn state_hash(master: &[u8; 32], turn: u32, side: &Side) -> [u8; 32] {
    let seed = derive::turn_seed(master, turn as u64);
    let mut hasher = blake3::Hasher::new_derive_key("psi-rts-state-v1");
    hasher.update(&derive::subseed(&seed, 0, side.player as u8, Role::Salt));
    hasher.update(&side.encode());
    *hasher.finalize().as_bytes()
}
