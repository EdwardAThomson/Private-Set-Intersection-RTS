//! A player's own files of a match, as the moves a chain's processor takes (`chain/PLAN.md`, `chain/moves.hpp`).
//!
//! A move is a line of JSON with bytes as base64. Nothing here is a rule: a greeting is the one in the record,
//! a result is what the audit says of the match, what a player shows is what its machine signed, and a claim is
//! the entry of the record that the audit names. The processor checks all of it again for itself.

use split::audit::{audit, Claim, Shown, Transcript, Verdict};

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Bytes as base64, with padding: the one way of writing them that the processor reads.
pub fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let three = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let all = u32::from(three[0]) << 16 | u32::from(three[1]) << 8 | u32::from(three[2]);
        for place in 0..4 {
            if place <= chunk.len() {
                out.push(LETTERS[(all >> (18 - 6 * place) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The bytes of base64 written that one way, or nothing: no spaces, no missing padding, no stray bits.
pub fn unbase64(text: &str) -> Option<Vec<u8>> {
    let text = text.as_bytes();
    if !text.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    for (index, four) in text.chunks(4).enumerate() {
        let last = index + 1 == text.len() / 4;
        let padding = four.iter().rev().take_while(|letter| **letter == b'=').count();
        if padding > 2 || (padding > 0 && !last) {
            return None;
        }
        let mut all = 0u32;
        for letter in &four[..4 - padding] {
            all = all << 6 | LETTERS.iter().position(|l| l == letter)? as u32;
        }
        all <<= 6 * padding as u32;
        if padding > 0 && all & (if padding == 1 { 0xff } else { 0xffff }) != 0 {
            return None;
        }
        out.extend_from_slice(&all.to_be_bytes()[1..4 - padding]);
    }
    Some(out)
}

/// The move that hosts a match: the first player's greeting and a stake of points.
pub fn host(record: &Transcript, stake: u64) -> String {
    format!(r#"{{"h":{{"g":"{}","s":{stake}}}}}"#, base64(&record.hellos[0]))
}

/// The move that joins the match the processor numbered `number`: the second player's greeting and the same stake.
pub fn join(record: &Transcript, number: u64, stake: u64) -> String {
    format!(r#"{{"j":{{"m":{number},"g":"{}","s":{stake}}}}}"#, base64(&record.hellos[1]))
}

/// The move that disputes a match.
pub fn dispute(number: u64) -> String {
    format!(r#"{{"d":{{"m":{number}}}}}"#)
}

/// The move in which a player shows its master key and orders, as its machine signed them.
pub fn show(number: u64, shown: &Shown) -> String {
    format!(r#"{{"s":{{"m":{number},"x":"{}"}}}}"#, base64(&shown.encode()))
}

/// What a player's machine makes of a match once it holds what both players show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// The match was honest: the move that says how it ended, which the other player's machine writes too.
    Result(String),
    /// A message of the other player's was false: the move that holds up that one signed entry.
    Claim { claim: Claim, by: usize, verdict: Verdict },
    /// Nothing to send: the audit's words say why (a wrong key, which the processor finds for itself; a record
    /// that cannot be used; this player's own machine at fault).
    Nothing(Verdict),
}

/// Audits the match from the record and what both players show, and says what the player in seat `me` sends
/// next. This replays the whole match, so it takes as long as an audit does.
pub fn found(record: &Transcript, shown: &[Shown; 2], me: usize, number: u64) -> Result<Found, &'static str> {
    if me > 1 {
        return Err("a seat is 0 or 1");
    }
    for (seat, shown) in shown.iter().enumerate() {
        if shown.player as usize != seat {
            return Err("what is shown is not in the order of the seats");
        }
        if !shown.signed_for(record) {
            return Err("what a player shows is not signed by that player for this match");
        }
    }
    let reveals = [shown[0].reveal.clone(), shown[1].reveal.clone()];
    let verdict = audit(record, &reveals);
    Ok(match verdict {
        Verdict::Honest { turns, lost } => Found::Result(format!(
            r#"{{"r":{{"m":{number},"t":{turns},"l":[{},{}]}}}}"#,
            u8::from(lost[0]),
            u8::from(lost[1])
        )),
        Verdict::Fraud { player, turn, message } if player != me => {
            let claim = (0..record.entries.len())
                .filter_map(|index| record.claim(index))
                .find(|claim| (claim.player as usize, claim.turn, claim.kind) == (player, turn, message))
                .ok_or("the audit names an entry that is not in the record")?;
            Found::Claim { claim, by: me, verdict }
        }
        other => Found::Nothing(other),
    })
}

/// The move that holds up one entry of the record in the match the processor numbered `number`.
pub fn claim(number: u64, claim: &Claim) -> String {
    format!(r#"{{"c":{{"m":{number},"x":"{}"}}}}"#, base64(&claim.encode()))
}
