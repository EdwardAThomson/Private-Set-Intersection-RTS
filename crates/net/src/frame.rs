//! One message on the connection: what kind it is, how long, and its bytes.
//!
//! ```text
//! kind u8, length u32 (little end first), then that many bytes
//! ```

use std::io::{self, Read, Write};

/// The most a frame may hold. The largest honest one, an answer on exact tiles, is under a tenth of this.
pub const LIMIT: usize = 1 << 20;

/// The most a frame to or from a judge may hold: the record of a long match is a few times [`LIMIT`].
pub const JUDGE_LIMIT: usize = 8 << 20;

/// What a frame carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    /// From the host, first: the map and settings of the match.
    Setup = 1,
    /// A player's greeting.
    Hello = 2,
    Ask = 3,
    Answer = 4,
    Turn = 5,
    /// After the match: a player's master key and orders.
    Reveal = 6,
    /// To someone watching: one player's half of the game as it stands.
    View = 7,
    /// To a judge: a match, as a `split::audit::Report` writes it.
    Report = 8,
    /// To a judge, with nothing in it: asks for the table.
    Table = 9,
    /// From a judge: its answer.
    Ruling = 10,
}

impl Kind {
    fn of(byte: u8) -> Option<Kind> {
        [
            Kind::Setup,
            Kind::Hello,
            Kind::Ask,
            Kind::Answer,
            Kind::Turn,
            Kind::Reveal,
            Kind::View,
            Kind::Report,
            Kind::Table,
            Kind::Ruling,
        ]
        .into_iter()
        .find(|kind| *kind as u8 == byte)
    }
}

pub fn write(to: &mut impl Write, kind: Kind, bytes: &[u8]) -> io::Result<()> {
    write_within(to, kind, bytes, LIMIT)
}

/// Writes one frame of no more than `limit` bytes.
pub fn write_within(to: &mut impl Write, kind: Kind, bytes: &[u8], limit: usize) -> io::Result<()> {
    if bytes.len() > limit {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "too long for one frame"));
    }
    let mut frame = Vec::with_capacity(5 + bytes.len());
    frame.push(kind as u8);
    frame.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    frame.extend_from_slice(bytes);
    to.write_all(&frame)?;
    to.flush()
}

/// Reads one frame. A kind this game does not have, or a length over [`LIMIT`], is an error before any of the
/// frame's bytes are taken, so a stranger cannot make this machine set aside memory by naming a great length.
pub fn read(from: &mut impl Read) -> io::Result<(Kind, Vec<u8>)> {
    read_within(from, LIMIT)
}

/// Reads one frame of no more than `limit` bytes.
pub fn read_within(from: &mut impl Read, limit: usize) -> io::Result<(Kind, Vec<u8>)> {
    let mut head = [0u8; 5];
    from.read_exact(&mut head)?;
    let kind = Kind::of(head[0]).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "no such kind of frame"))?;
    let length = u32::from_le_bytes([head[1], head[2], head[3], head[4]]) as usize;
    if length > limit {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "a frame longer than any this game sends"));
    }
    let mut bytes = vec![0u8; length];
    from.read_exact(&mut bytes)?;
    Ok((kind, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_comes_back_as_it_went_and_frames_follow_one_another() {
        let mut wire = Vec::new();
        write(&mut wire, Kind::Ask, b"one").unwrap();
        write(&mut wire, Kind::Turn, b"").unwrap();
        let mut from = wire.as_slice();
        assert_eq!(read(&mut from).unwrap(), (Kind::Ask, b"one".to_vec()));
        assert_eq!(read(&mut from).unwrap(), (Kind::Turn, Vec::new()));
        assert_eq!(read(&mut from).unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn a_frame_of_no_known_kind_or_too_long_is_refused() {
        assert_eq!(read(&mut [99u8, 0, 0, 0, 0].as_slice()).unwrap_err().kind(), io::ErrorKind::InvalidData);
        let long = [&[3u8][..], &(LIMIT as u32 + 1).to_le_bytes()].concat();
        assert_eq!(read(&mut long.as_slice()).unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert!(write(&mut Vec::new(), Kind::Ask, &vec![0u8; LIMIT + 1]).is_err());
        // Cut short part way through.
        let mut wire = Vec::new();
        write(&mut wire, Kind::Ask, b"four").unwrap();
        assert_eq!(read(&mut &wire[..7]).unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
    }
}
