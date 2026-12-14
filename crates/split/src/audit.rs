//! The audit: after a match, anyone holding its record can tell whether both players played honestly.
//!
//! The record ([`Transcript`]) is the map, the settings, both greetings, and for every message sent its hash and
//! its sender's signature. After the match each player shows its master key and its orders ([`Reveal`]). The
//! audit then plays both honest machines again from the start, works out every message each should have sent,
//! and compares its hash with the one that was signed. Up to the first difference both machines were fed
//! exactly what honest play feeds them, so the first message that differs was sent by a machine that was not
//! playing honestly: the verdict names the player, the turn and the message.
//!
//! Whatever the cheat was (asking about tiles out of sight, hiding units, a false packet, a shot from nowhere,
//! shrugging off damage, money from nowhere), it shows as a message an honest machine would not have sent.

use sim::map::Map;
use sim::side::{Order, Side};
use sim::{SIGHT_EVERY, TICKS_PER_TURN};

use crate::half::Half;
use crate::sign::{map_hash, master_commitment, match_id, reveal_signed_by, Entry, Hello, SIGNATURE_BYTES};
use crate::wire::{self, Reader};
use crate::{Error, Settings};

const TRANSCRIPT_MAGIC: &[u8] = b"psi-rts transcript v1\n";
const REVEAL_MAGIC: &[u8] = b"psi-rts reveal v1\n";
const SHOWN_MAGIC: &[u8] = b"psi-rts shown v1\n";
const REPORT_MAGIC: &[u8] = b"psi-rts report v1\n";

/// The record of a match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transcript {
    pub map: Map,
    pub settings: Settings,
    pub hellos: [Vec<u8>; 2],
    /// Every message in the order sent. Within a turn: the first player's ask, the second's, the second's
    /// answer, the first's, then the first player's turn message and the second's.
    pub entries: Vec<Entry>,
}

/// What a player shows after a match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reveal {
    pub master: [u8; 32],
    /// The player's orders, tick by tick.
    pub orders: Vec<Vec<Order>>,
}

/// What a player shows after a match, under its signature, so that it can be handed on: to a judge, by either
/// player. Without the signature the other player could hand a judge the right key with other orders, and the
/// audit would blame the player whose orders they were said to be.
///
/// ```text
/// "psi-rts shown v1\n", player u8, signature 64, then the player's key and orders as a `Reveal` writes them
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub player: u8,
    pub reveal: Reveal,
    pub signature: [u8; SIGNATURE_BYTES],
}

/// A match as it is reported to a judge: the record, and what either or both players showed. Anyone may hand
/// one in, since everything in it that counts is signed by the player it counts against.
///
/// ```text
/// "psi-rts report v1\n", the record's length u32, the record, how many players showed u8 (0 to 2),
/// then for each: length u32, and what the player showed as a `Shown` writes it
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub transcript: Transcript,
    pub shown: Vec<Shown>,
}

/// A kind of message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Sent {
    Ask = 0,
    Answer = 1,
    Turn = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Every message in the record is the one an honest machine sends. `lost` says who announced defeat.
    Honest { turns: u32, lost: [bool; 2] },
    /// The first message an honest machine would not have sent, signed by `player`.
    Fraud { player: usize, turn: u32, message: Sent },
    /// The master key a player showed is not the one it was held to before the match.
    WrongKey { player: usize },
    /// An entry of the record is not signed by the player who should have sent it, so the record proves
    /// nothing from there on, against either player.
    BadSignature { entry: usize },
    /// The record's greetings cannot be read, or are not for this map and these settings.
    BadRecord(&'static str),
    /// An honest machine ran out of room at this turn: the match's settings were too small for it.
    NoRoom { player: usize, turn: u32 },
}

impl std::fmt::Display for Verdict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Verdict::Honest { turns, lost: [false, false] } => {
                write!(f, "honest: {turns} turns, and neither player has lost")
            }
            Verdict::Honest { turns, lost: [true, true] } => write!(f, "honest: {turns} turns, and both lost at once"),
            Verdict::Honest { turns, lost } => {
                write!(f, "honest: {turns} turns, and player {} won", if lost[0] { 1 } else { 0 })
            }
            Verdict::Fraud { player, turn, message } => {
                let message = match message {
                    Sent::Ask => "ask (what it said it could see)",
                    Sent::Answer => "answer (what it said it had there)",
                    Sent::Turn => "turn message (its state, its shots, whether it had lost)",
                };
                write!(f, "fraud: player {player}, turn {turn}, in its {message}")
            }
            Verdict::WrongKey { player } => {
                write!(f, "player {player} showed a master key that is not the one promised")
            }
            Verdict::BadSignature { entry } => write!(f, "entry {entry} of the record is not signed by its sender"),
            Verdict::BadRecord(what) => write!(f, "the record cannot be used: {what}"),
            Verdict::NoRoom { player, turn } => {
                write!(f, "player {player} ran out of room at turn {turn}: the settings were too small")
            }
        }
    }
}

/// Audits a match that began from the usual start on the record's map.
pub fn audit(transcript: &Transcript, reveals: &[Reveal; 2]) -> Verdict {
    let map = std::sync::Arc::new(transcript.map.clone());
    audit_from([Side::new(map.clone(), 0), Side::new(map, 1)], transcript, reveals)
}

/// Audits a match that began from two sides as they stood.
pub fn audit_from(sides: [Side; 2], transcript: &Transcript, reveals: &[Reveal; 2]) -> Verdict {
    let settings = transcript.settings;
    let mut publics = [[0u8; 32]; 2];
    for player in 0..2 {
        let Ok(hello) = Hello::read(&transcript.hellos[player]) else {
            return Verdict::BadRecord("a greeting cannot be read, or is not signed");
        };
        if hello.player as usize != player || hello.settings != settings || hello.map != map_hash(&transcript.map) {
            return Verdict::BadRecord("a greeting is for another seat, map or settings");
        }
        if hello.master != master_commitment(&reveals[player].master) {
            return Verdict::WrongKey { player };
        }
        publics[player] = hello.public;
    }
    let id = match_id([&transcript.hellos[0], &transcript.hellos[1]]);

    let [first, second] = sides;
    let mut halves =
        [Half::from_side(first, reveals[0].master, settings), Half::from_side(second, reveals[1].master, settings)];
    let mut entries = transcript.entries.iter().enumerate();
    // Checks the next entry of the record against the message an honest machine sends. `Ok(false)` at the end
    // of the record.
    let mut next = |player: usize, turn: u32, message: Sent, honest: &[u8]| -> Result<bool, Verdict> {
        let Some((at, entry)) = entries.next() else { return Ok(false) };
        if !entry.signed_by(&publics[player], &id, turn, message) {
            return Err(Verdict::BadSignature { entry: at });
        }
        if entry.digest != *blake3::hash(honest).as_bytes() {
            return Err(Verdict::Fraud { player, turn, message });
        }
        Ok(true)
    };
    let stopped = |player: usize, turn: u32, error: Error| match error {
        Error::NoRoom { .. } => Verdict::NoRoom { player, turn },
        _ => Verdict::BadRecord("the honest replay could not go on"),
    };

    let mut last: [Option<Vec<u8>>; 2] = [None, None];
    let mut lost = [false, false];
    let mut turn = 0u32;
    let verdict = (|| -> Result<(), Verdict> {
        loop {
            let mut asks = Vec::new();
            for player in 0..2 {
                match halves[player].start_turn(last[1 - player].as_deref()) {
                    Ok(ask) => asks.push(ask),
                    Err(error) => return Err(stopped(player, turn, error)),
                }
            }
            if let [Some(first), Some(second)] = &asks[..] {
                if !next(0, turn, Sent::Ask, first)? || !next(1, turn, Sent::Ask, second)? {
                    return Ok(());
                }
                let from_second = halves[1].answer(first).map_err(|e| stopped(1, turn, e))?;
                let from_first = halves[0].answer(second).map_err(|e| stopped(0, turn, e))?;
                if !next(1, turn, Sent::Answer, &from_second)? || !next(0, turn, Sent::Answer, &from_first)? {
                    return Ok(());
                }
                halves[0].see(&from_second).map_err(|e| stopped(0, turn, e))?;
                halves[1].see(&from_first).map_err(|e| stopped(1, turn, e))?;
            }
            for player in 0..2 {
                let from = (turn * TICKS_PER_TURN) as usize;
                let orders: Vec<Vec<Order>> = (from..from + TICKS_PER_TURN as usize)
                    .map(|tick| reveals[player].orders.get(tick).cloned().unwrap_or_default())
                    .collect();
                let message = halves[player].end_turn(&orders).map_err(|e| stopped(player, turn, e))?;
                if !next(player, turn, Sent::Turn, &message)? {
                    return Ok(());
                }
                last[player] = Some(message);
            }
            turn += 1;
            lost = [halves[0].lost(), halves[1].lost()];
            if lost != [false, false] {
                return Ok(());
            }
        }
    })();
    match verdict {
        Ok(()) => Verdict::Honest { turns: turn, lost },
        Err(verdict) => verdict,
    }
}

impl Transcript {
    /// Both greetings, read, if they are signed and are for this record's map, settings and seats.
    pub fn greetings(&self) -> Result<[Hello; 2], &'static str> {
        let mut hellos = Vec::new();
        for (player, bytes) in self.hellos.iter().enumerate() {
            let hello = Hello::read(bytes).map_err(|_| "a greeting cannot be read, or is not signed")?;
            if hello.player as usize != player || hello.settings != self.settings || hello.map != map_hash(&self.map) {
                return Err("a greeting is for another seat, map or settings");
            }
            hellos.push(hello);
        }
        Ok([hellos[0], hellos[1]])
    }

    /// What names the match: a hash of both greetings.
    pub fn id(&self) -> [u8; 32] {
        match_id([&self.hellos[0], &self.hellos[1]])
    }

    /// Whether the record is sound, with neither player's key: both greetings are good, and every entry is
    /// signed by the player whose message it is, for its turn and kind. A sound record is evidence whoever
    /// hands it over; it may still have been cut short. `Err` holds [`Verdict::BadRecord`] or
    /// [`Verdict::BadSignature`].
    pub fn sound(&self) -> Result<(), Verdict> {
        let hellos = self.greetings().map_err(Verdict::BadRecord)?;
        let id = self.id();
        let mut entries = self.entries.iter().enumerate();
        for turn in 0u32.. {
            let sight = [(0, Sent::Ask), (1, Sent::Ask), (1, Sent::Answer), (0, Sent::Answer)];
            let sight = if turn.is_multiple_of(SIGHT_EVERY) { &sight[..] } else { &[] };
            for (player, kind) in sight.iter().chain(&[(0, Sent::Turn), (1, Sent::Turn)]) {
                let Some((at, entry)) = entries.next() else { return Ok(()) };
                if !entry.signed_by(&hellos[*player].public, &id, turn, *kind) {
                    return Err(Verdict::BadSignature { entry: at });
                }
            }
        }
        Ok(())
    }

    /// The record as a file.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = TRANSCRIPT_MAGIC.to_vec();
        for n in [self.settings.block as u32, self.settings.sight_room as u32, self.settings.held_room as u32] {
            out.extend_from_slice(&n.to_le_bytes());
        }
        let map = self.map.text();
        out.extend_from_slice(&(map.len() as u32).to_le_bytes());
        out.extend_from_slice(map.as_bytes());
        for hello in &self.hellos {
            out.extend_from_slice(&(hello.len() as u32).to_le_bytes());
            out.extend_from_slice(hello);
        }
        out.extend_from_slice(&(self.entries.len() as u32).to_le_bytes());
        for entry in &self.entries {
            out.extend_from_slice(&entry.digest);
            out.extend_from_slice(&entry.signature);
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Transcript, Error> {
        let mut r = Reader { bytes };
        if r.take(TRANSCRIPT_MAGIC.len())? != TRANSCRIPT_MAGIC {
            return Err(Error::Message("not a record of a match"));
        }
        let settings = Settings { block: r.u32()? as i32, sight_room: r.u32()? as usize, held_room: r.u32()? as usize };
        let length = r.u32()? as usize;
        let text = std::str::from_utf8(r.take(length)?).map_err(|_| Error::Message("the map is not text"))?;
        let map = Map::parse(text).map_err(|_| Error::Message("the map cannot be read"))?;
        let mut hellos = [Vec::new(), Vec::new()];
        for hello in &mut hellos {
            let length = r.u32()? as usize;
            *hello = r.take(length)?.to_vec();
        }
        let count = r.u32()? as usize;
        if r.bytes.len() != count * (32 + SIGNATURE_BYTES) {
            return Err(Error::Message("the record is not as long as it says"));
        }
        let entries = (0..count).map(|_| Ok(Entry { digest: r.array()?, signature: r.array()? }));
        Ok(Transcript { map, settings, hellos, entries: entries.collect::<Result<_, Error>>()? })
    }
}

impl Reveal {
    /// What a player shows, as a file.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = REVEAL_MAGIC.to_vec();
        out.extend_from_slice(&self.master);
        out.extend_from_slice(&(self.orders.len() as u32).to_le_bytes());
        for orders in &self.orders {
            wire::write_orders(&mut out, orders);
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Reveal, Error> {
        let mut r = Reader { bytes };
        if r.take(REVEAL_MAGIC.len())? != REVEAL_MAGIC {
            return Err(Error::Message("not a player's key and orders"));
        }
        let master = r.array()?;
        let ticks = r.u32()? as usize;
        let mut orders = Vec::new();
        for _ in 0..ticks {
            orders.push(wire::read_orders(&mut r)?);
        }
        if !r.bytes.is_empty() {
            return Err(Error::Message("bytes left over"));
        }
        Ok(Reveal { master, orders })
    }
}

impl Shown {
    /// Whether this is signed by the player whose seat it names, for the match of `transcript` (whose
    /// greetings must be good).
    pub fn signed_for(&self, transcript: &Transcript) -> bool {
        let Ok(hellos) = transcript.greetings() else { return false };
        let Some(hello) = hellos.get(self.player as usize) else { return false };
        reveal_signed_by(&hello.public, &transcript.id(), self.player, &self.reveal.encode(), self.signature)
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = SHOWN_MAGIC.to_vec();
        out.push(self.player);
        out.extend_from_slice(&self.signature);
        out.extend_from_slice(&self.reveal.encode());
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Shown, Error> {
        let mut r = Reader { bytes };
        if r.take(SHOWN_MAGIC.len())? != SHOWN_MAGIC {
            return Err(Error::Message("not what a player shows, signed"));
        }
        let (player, signature) = (r.u8()?, r.array()?);
        if player > 1 {
            return Err(Error::Message("no such player"));
        }
        Ok(Shown { player, signature, reveal: Reveal::decode(r.bytes)? })
    }
}

impl Report {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = REPORT_MAGIC.to_vec();
        let record = self.transcript.encode();
        out.extend_from_slice(&(record.len() as u32).to_le_bytes());
        out.extend_from_slice(&record);
        out.push(self.shown.len() as u8);
        for shown in &self.shown {
            let shown = shown.encode();
            out.extend_from_slice(&(shown.len() as u32).to_le_bytes());
            out.extend_from_slice(&shown);
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Report, Error> {
        let mut r = Reader { bytes };
        if r.take(REPORT_MAGIC.len())? != REPORT_MAGIC {
            return Err(Error::Message("not a report of a match"));
        }
        let length = r.u32()? as usize;
        let transcript = Transcript::decode(r.take(length)?)?;
        let count = r.u8()?;
        if count > 2 {
            return Err(Error::Message("more than two players showing"));
        }
        let mut shown = Vec::new();
        for _ in 0..count {
            let length = r.u32()? as usize;
            shown.push(Shown::decode(r.take(length)?)?);
        }
        if !r.bytes.is_empty() {
            return Err(Error::Message("bytes left over"));
        }
        Ok(Report { transcript, shown })
    }
}
