//! The bytes that go between the two halves.
//!
//! Three messages, each starting with its kind, the turn and the sender's player number. Numbers are little
//! endian. Every form has one reading and one writing: a message that decodes encodes back to the same bytes,
//! so a signature over the bytes (step 5) is a signature over the meaning.
//!
//! ```text
//! ask     1, turn u32, player u8, count u16, count * 32 bytes (blinded points)
//! answer  2, turn u32, player u8, count u16, packet length u16, count * (tag 32, packet),
//!         count u16, count * 32 bytes (the asker's points, multiplied)
//! turn    3, turn u32, player u8, state hash 32, lost u8 (0 or 1), count u16, count * shot 18
//! shot    shooter u32, kind u8, from x i16 y i16, at x i16 y i16, aimed at a unit u8 (0 or 1), unit u32
//! ```

use psi::{Sealed, Wire};
use sim::kinds::Kind;
use sim::side::{Order, Record, Shot};
use sim::Cell;

use crate::Error;

/// The length of one tile's record in a packet.
///
/// ```text
/// has u8 (bit 0 a unit, bit 1 a building)
/// unit      id u32, kind u8, health u16
/// building  id u32, kind u8, health u16, top-left tile x u16 y u16
/// ore taken u16
/// ```
pub const RECORD_BYTES: usize = 21;

const ASK: u8 = 1;
const ANSWER: u8 = 2;
const TURN: u8 = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// The asker's sight, blinded.
    Ask { turn: u32, player: u8, blinded: Vec<Wire> },
    /// What the answerer holds, sealed, and the asker's points multiplied by the answerer's secret number.
    Answer { turn: u32, player: u8, sealed: Vec<Sealed>, transformed: Vec<Wire> },
    /// The end of a turn: a salted hash of the sender's whole state after it, whether the sender has lost its
    /// last building, and the shots it fired in the turn.
    Turn { turn: u32, player: u8, state: [u8; 32], lost: bool, shots: Vec<Shot> },
}

impl Message {
    pub fn turn(&self) -> u32 {
        match self {
            Message::Ask { turn, .. } | Message::Answer { turn, .. } | Message::Turn { turn, .. } => *turn,
        }
    }

    pub fn player(&self) -> u8 {
        match self {
            Message::Ask { player, .. } | Message::Answer { player, .. } | Message::Turn { player, .. } => *player,
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let head = |out: &mut Vec<u8>, kind: u8, turn: u32, player: u8| {
            out.push(kind);
            out.extend_from_slice(&turn.to_le_bytes());
            out.push(player);
        };
        let count = |out: &mut Vec<u8>, n: usize| out.extend_from_slice(&(n as u16).to_le_bytes());
        match self {
            Message::Ask { turn, player, blinded } => {
                head(&mut out, ASK, *turn, *player);
                count(&mut out, blinded.len());
                blinded.iter().for_each(|point| out.extend_from_slice(point));
            }
            Message::Answer { turn, player, sealed, transformed } => {
                head(&mut out, ANSWER, *turn, *player);
                count(&mut out, sealed.len());
                count(&mut out, sealed.first().map_or(0, |s| s.packet.len()));
                for s in sealed {
                    out.extend_from_slice(&s.tag);
                    out.extend_from_slice(&s.packet);
                }
                count(&mut out, transformed.len());
                transformed.iter().for_each(|point| out.extend_from_slice(point));
            }
            Message::Turn { turn, player, state, lost, shots } => {
                head(&mut out, TURN, *turn, *player);
                out.extend_from_slice(state);
                out.push(*lost as u8);
                count(&mut out, shots.len());
                for shot in shots {
                    out.extend_from_slice(&shot.shooter.to_le_bytes());
                    out.push(shot.kind as u8);
                    for n in [shot.from.x, shot.from.y, shot.at.x, shot.at.y] {
                        out.extend_from_slice(&(n as i16).to_le_bytes());
                    }
                    out.push(shot.target.is_some() as u8);
                    out.extend_from_slice(&shot.target.unwrap_or(0).to_le_bytes());
                }
            }
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Message, Error> {
        let mut r = Reader { bytes };
        let (kind, turn, player) = (r.u8()?, r.u32()?, r.u8()?);
        if player > 1 {
            return Err(Error::Message("no such player"));
        }
        let message = match kind {
            ASK => Message::Ask { turn, player, blinded: r.points()? },
            ANSWER => {
                let (count, length) = (r.u16()? as usize, r.u16()? as usize);
                let mut sealed = Vec::with_capacity(count.min(4096));
                for _ in 0..count {
                    sealed.push(Sealed { tag: r.array()?, packet: r.take(length)?.to_vec() });
                }
                Message::Answer { turn, player, sealed, transformed: r.points()? }
            }
            TURN => {
                let state = r.array()?;
                let lost = match r.u8()? {
                    0 => false,
                    1 => true,
                    _ => return Err(Error::Message("lost is badly written")),
                };
                let count = r.u16()? as usize;
                let mut shots = Vec::with_capacity(count.min(4096));
                for _ in 0..count {
                    let shooter = r.u32()?;
                    let kind = Kind::from_number(r.u8()?).ok_or(Error::Message("no such kind"))?;
                    let from = Cell::new(r.i16()? as i32, r.i16()? as i32);
                    let at = Cell::new(r.i16()? as i32, r.i16()? as i32);
                    let target = match (r.u8()?, r.u32()?) {
                        (0, 0) => None,
                        (1, unit) => Some(unit),
                        _ => return Err(Error::Message("a shot's target is badly written")),
                    };
                    shots.push(Shot { shooter, kind, from, at, target });
                }
                Message::Turn { turn, player, state, lost, shots }
            }
            _ => return Err(Error::Message("no such kind of message")),
        };
        if !r.bytes.is_empty() {
            return Err(Error::Message("bytes left over"));
        }
        Ok(message)
    }
}

pub(crate) struct Reader<'a> {
    pub(crate) bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    pub(crate) fn take(&mut self, count: usize) -> Result<&'a [u8], Error> {
        if self.bytes.len() < count {
            return Err(Error::Message("cut short"));
        }
        let (head, rest) = self.bytes.split_at(count);
        self.bytes = rest;
        Ok(head)
    }

    pub(crate) fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let mut out = [0u8; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    pub(crate) fn u8(&mut self) -> Result<u8, Error> {
        Ok(self.array::<1>()?[0])
    }

    pub(crate) fn u16(&mut self) -> Result<u16, Error> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    pub(crate) fn i16(&mut self) -> Result<i16, Error> {
        Ok(i16::from_le_bytes(self.array()?))
    }

    pub(crate) fn u32(&mut self) -> Result<u32, Error> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    fn points(&mut self) -> Result<Vec<Wire>, Error> {
        let count = self.u16()? as usize;
        let mut points = Vec::with_capacity(count.min(4096));
        for _ in 0..count {
            points.push(self.array()?);
        }
        Ok(points)
    }
}

/// A player's orders for one tick, as they are kept for the audit.
///
/// ```text
/// count u16, then each order: kind u8, and
/// move 0     count u16, count * unit u32, to x i16 y i16
/// attack 1   count u16, count * unit u32, target u32
/// harvest 2  count u16, count * unit u32
/// stop 3     count u16, count * unit u32
/// build 4    kind u8, at x i16 y i16
/// train 5    building u32, kind u8
/// cancel 6   building u32
/// ```
pub fn write_orders(out: &mut Vec<u8>, orders: &[Order]) {
    let units = |out: &mut Vec<u8>, units: &[u32]| {
        out.extend_from_slice(&(units.len() as u16).to_le_bytes());
        units.iter().for_each(|u| out.extend_from_slice(&u.to_le_bytes()));
    };
    let cell = |out: &mut Vec<u8>, c: Cell| {
        out.extend_from_slice(&(c.x as i16).to_le_bytes());
        out.extend_from_slice(&(c.y as i16).to_le_bytes());
    };
    out.extend_from_slice(&(orders.len() as u16).to_le_bytes());
    for order in orders {
        match order {
            Order::Move { units: who, to } => {
                out.push(0);
                units(out, who);
                cell(out, *to);
            }
            Order::Attack { units: who, target } => {
                out.push(1);
                units(out, who);
                out.extend_from_slice(&target.to_le_bytes());
            }
            Order::Harvest { units: who } => {
                out.push(2);
                units(out, who);
            }
            Order::Stop { units: who } => {
                out.push(3);
                units(out, who);
            }
            Order::Build { kind, at } => {
                out.push(4);
                out.push(*kind as u8);
                cell(out, *at);
            }
            Order::Train { at, kind } => {
                out.push(5);
                out.extend_from_slice(&at.to_le_bytes());
                out.push(*kind as u8);
            }
            Order::Cancel { at } => {
                out.push(6);
                out.extend_from_slice(&at.to_le_bytes());
            }
        }
    }
}

pub(crate) fn read_orders(r: &mut Reader) -> Result<Vec<Order>, Error> {
    fn units(r: &mut Reader) -> Result<Vec<u32>, Error> {
        (0..r.u16()?).map(|_| r.u32()).collect()
    }
    fn cell(r: &mut Reader) -> Result<Cell, Error> {
        Ok(Cell::new(r.i16()? as i32, r.i16()? as i32))
    }
    fn kind(r: &mut Reader) -> Result<Kind, Error> {
        Kind::from_number(r.u8()?).ok_or(Error::Message("no such kind"))
    }
    let count = r.u16()?;
    let mut orders = Vec::new();
    for _ in 0..count {
        orders.push(match r.u8()? {
            0 => Order::Move { units: units(r)?, to: cell(r)? },
            1 => Order::Attack { units: units(r)?, target: r.u32()? },
            2 => Order::Harvest { units: units(r)? },
            3 => Order::Stop { units: units(r)? },
            4 => Order::Build { kind: kind(r)?, at: cell(r)? },
            5 => Order::Train { at: r.u32()?, kind: kind(r)? },
            6 => Order::Cancel { at: r.u32()? },
            _ => return Err(Error::Message("no such order")),
        });
    }
    Ok(orders)
}

/// One tile's record as it goes in a packet. Whatever is not there is written as zeros.
pub fn pack(record: &Record) -> [u8; RECORD_BYTES] {
    let mut out = [0u8; RECORD_BYTES];
    let short = |n: i32| (n.clamp(0, u16::MAX as i32) as u16).to_le_bytes();
    if let Some((id, kind, hp)) = record.unit {
        out[0] |= 1;
        out[1..5].copy_from_slice(&id.to_le_bytes());
        out[5] = kind as u8;
        out[6..8].copy_from_slice(&short(hp));
    }
    if let Some((id, kind, hp, origin)) = record.building {
        out[0] |= 2;
        out[8..12].copy_from_slice(&id.to_le_bytes());
        out[12] = kind as u8;
        out[13..15].copy_from_slice(&short(hp));
        out[15..17].copy_from_slice(&short(origin.x));
        out[17..19].copy_from_slice(&short(origin.y));
    }
    out[19..21].copy_from_slice(&short(record.taken));
    out
}

/// A record from a packet, or `None` if no honest half would have written those bytes.
pub fn unpack(bytes: &[u8]) -> Option<Record> {
    let bytes: &[u8; RECORD_BYTES] = bytes.try_into().ok()?;
    let short = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]) as i32;
    let id = |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    let mut record = Record { taken: short(19), ..Record::default() };
    if bytes[0] > 3 {
        return None;
    }
    if bytes[0] & 1 != 0 {
        let kind = Kind::from_number(bytes[5]).filter(|k| !k.is_building())?;
        record.unit = Some((id(1), kind, short(6)));
    } else if bytes[1..8].iter().any(|b| *b != 0) {
        return None;
    }
    if bytes[0] & 2 != 0 {
        let kind = Kind::from_number(bytes[12]).filter(|k| k.is_building())?;
        record.building = Some((id(8), kind, short(13), Cell::new(short(15), short(17))));
    } else if bytes[8..19].iter().any(|b| *b != 0) {
        return None;
    }
    Some(record)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_comes_back_as_it_went() {
        let records = [
            Record::default(),
            Record { unit: Some((7, Kind::Tank, 300)), building: None, taken: 0 },
            Record { unit: None, building: Some((2, Kind::Hq, 1500, Cell::new(77, 3))), taken: 0 },
            Record { unit: Some((900_000, Kind::Harvester, 1)), building: None, taken: 595 },
        ];
        for record in records {
            assert_eq!(unpack(&pack(&record)), Some(record));
        }
        assert_eq!(pack(&Record::default()), [0u8; RECORD_BYTES], "nothing there is all zeros");
    }

    #[test]
    fn bytes_no_honest_half_writes_are_not_a_record() {
        let good = pack(&Record { unit: Some((7, Kind::Tank, 300)), building: None, taken: 0 });
        let change = |at: usize, to: u8| {
            let mut bytes = good;
            bytes[at] = to;
            unpack(&bytes)
        };
        assert_eq!(change(0, 4), None, "an unknown flag");
        assert_eq!(change(5, 200), None, "no such kind");
        assert_eq!(change(5, Kind::Hq as u8), None, "a building given as a unit");
        assert_eq!(change(0, 0), None, "a unit written where none is claimed");
        assert_eq!(change(9, 1), None, "a building written where none is claimed");
        assert_eq!(unpack(&good[1..]), None, "the wrong length");
    }

    #[test]
    fn orders_come_back_as_they_went() {
        let orders = vec![
            Order::Move { units: vec![1, 2, 70_000], to: Cell::new(40, 3) },
            Order::Attack { units: vec![4], target: 9 },
            Order::Harvest { units: vec![] },
            Order::Stop { units: vec![5, 6] },
            Order::Build { kind: Kind::Refinery, at: Cell::new(7, 8) },
            Order::Train { at: 1, kind: Kind::Tank },
            Order::Cancel { at: 3 },
        ];
        let mut bytes = Vec::new();
        write_orders(&mut bytes, &orders);
        let mut r = Reader { bytes: &bytes };
        assert_eq!(read_orders(&mut r), Ok(orders));
        assert!(r.bytes.is_empty());
        assert!(read_orders(&mut Reader { bytes: &bytes[..bytes.len() - 1] }).is_err());
        assert!(read_orders(&mut Reader { bytes: &[1, 0, 9] }).is_err(), "no such order");
    }

    #[test]
    fn a_message_comes_back_as_it_went_and_nothing_else_reads() {
        let shot =
            Shot { shooter: 9, kind: Kind::Artillery, from: Cell::new(3, 4), at: Cell::new(60, 2), target: None };
        let aimed = Shot { target: Some(12), kind: Kind::Tank, ..shot };
        let messages = [
            Message::Ask { turn: 6, player: 0, blinded: vec![[1; 32], [2; 32]] },
            Message::Answer {
                turn: 6,
                player: 1,
                sealed: vec![
                    Sealed { tag: [3; 32], packet: vec![4; 37] },
                    Sealed { tag: [5; 32], packet: vec![6; 37] },
                ],
                transformed: vec![[7; 32], [8; 32]],
            },
            Message::Turn { turn: 70_000, player: 1, state: [9; 32], lost: true, shots: vec![shot, aimed] },
            Message::Turn { turn: 0, player: 0, state: [0; 32], lost: false, shots: Vec::new() },
        ];
        for message in messages {
            let bytes = message.encode();
            assert_eq!(Message::decode(&bytes), Ok(message.clone()));
            assert!(Message::decode(&bytes[..bytes.len() - 1]).is_err(), "cut short");
            let mut longer = bytes.clone();
            longer.push(0);
            assert!(Message::decode(&longer).is_err(), "bytes left over");
            let mut other = bytes.clone();
            other[5] = 2;
            assert!(Message::decode(&other).is_err(), "no such player");
        }
        assert!(Message::decode(&[9, 0, 0, 0, 0, 0]).is_err());
        assert!(Message::decode(&[]).is_err());
    }
}
