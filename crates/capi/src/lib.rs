//! The audit and the dispute check as a C library, for a judge that is not written in Rust: a program that
//! follows a chain and must rule on a match as every other copy of it does (`docs/xaya.md`).
//!
//! Bytes in, a verdict out, as `include/psi_rts.h` says. Nothing is kept between calls and nothing here adds a
//! rule: each function reads the game's own files and calls `split::audit`. A panic never crosses into the
//! caller; it comes back as [`FAILED`].

use std::panic::catch_unwind;

use sim::mapgen::{named, MAPS};
use split::audit::{audit, dispute, Claim, Report, Reveal, Shown, Transcript, Verdict};
use split::sign::{map_hash, Hello};

pub const OK: i32 = 0;
pub const UNREADABLE: i32 = -1;
pub const NOT_SHOWN: i32 = -2;
pub const NOT_SIGNED: i32 = -3;
pub const FAILED: i32 = -4;
pub const NO_MATCH: i32 = -5;
pub const TOO_SMALL: i32 = -6;

pub const CLAIM_BYTES: usize = 102;

pub const HONEST: u8 = 0;
pub const FRAUD: u8 = 1;
pub const WRONG_KEY: u8 = 2;
pub const BAD_SIGNATURE: u8 = 3;
pub const BAD_RECORD: u8 = 4;
pub const NO_ROOM: u8 = 5;

/// A verdict as C reads it: `psi_rts_verdict` in the header, field for field.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CVerdict {
    pub turn: u32,
    pub entry: u32,
    pub kind: u8,
    pub player: u8,
    pub message: u8,
    pub lost: [u8; 2],
}

impl From<Verdict> for CVerdict {
    fn from(verdict: Verdict) -> CVerdict {
        let blank = CVerdict::default();
        match verdict {
            Verdict::Honest { turns, lost } => {
                CVerdict { kind: HONEST, turn: turns, lost: lost.map(u8::from), ..blank }
            }
            Verdict::Fraud { player, turn, message } => {
                CVerdict { kind: FRAUD, player: player as u8, turn, message: message as u8, ..blank }
            }
            Verdict::WrongKey { player } => CVerdict { kind: WRONG_KEY, player: player as u8, ..blank },
            Verdict::BadSignature { entry } => CVerdict { kind: BAD_SIGNATURE, entry: entry as u32, ..blank },
            Verdict::BadRecord(_) => CVerdict { kind: BAD_RECORD, ..blank },
            Verdict::NoRoom { player, turn } => CVerdict { kind: NO_ROOM, player: player as u8, turn, ..blank },
        }
    }
}

/// The audit of a report, or why it cannot be ruled on.
pub fn audit_bytes(report: &[u8]) -> Result<Verdict, i32> {
    let Report { transcript, shown } = Report::decode(report).map_err(|_| UNREADABLE)?;
    if let Err(verdict) = transcript.sound() {
        return Ok(verdict);
    }
    let reveals = reveals(&transcript, shown)?;
    Ok(audit(&transcript, &reveals))
}

/// A dispute's ruling, or why there cannot be one.
pub fn dispute_bytes(record: &[u8], shown: [&[u8]; 2], claims: &[u8]) -> Result<Verdict, i32> {
    let transcript = Transcript::decode(record).map_err(|_| UNREADABLE)?;
    let shown = shown.into_iter().map(Shown::decode).collect::<Result<Vec<_>, _>>().map_err(|_| UNREADABLE)?;
    if !claims.len().is_multiple_of(CLAIM_BYTES) {
        return Err(UNREADABLE);
    }
    let claims =
        claims.chunks(CLAIM_BYTES).map(Claim::decode).collect::<Result<Vec<_>, _>>().map_err(|_| UNREADABLE)?;
    if let Err(what) = transcript.greetings() {
        return Ok(Verdict::BadRecord(what));
    }
    let reveals = reveals(&transcript, shown)?;
    Ok(dispute(&transcript, &reveals, &claims))
}

/// The record of a match with no entries yet, from the two players' greetings, or why they do not make one.
pub fn case_bytes(hellos: [&[u8]; 2]) -> Result<Vec<u8>, i32> {
    let read = |bytes: &[u8]| Hello::read(bytes).map_err(|_| UNREADABLE);
    let (first, second) = (read(hellos[0])?, read(hellos[1])?);
    let map = MAPS.iter().filter_map(|(name, _, _)| named(name)).find(|map| map_hash(map) == first.map);
    let Some(map) = map else { return Err(NO_MATCH) };
    let record = Transcript {
        map,
        settings: first.settings,
        hellos: [hellos[0].to_vec(), hellos[1].to_vec()],
        entries: Vec::new(),
    };
    // The record's own check: seats 0 and 1 in that order, one map, one set of settings.
    if record.greetings().is_err() || second.player != 1 {
        return Err(NO_MATCH);
    }
    Ok(record.encode())
}

/// What the two players show, in seat order, once each is found signed by its player for this match.
fn reveals(transcript: &Transcript, shown: Vec<Shown>) -> Result<[Reveal; 2], i32> {
    if shown.iter().any(|shown| !shown.signed_for(transcript)) {
        return Err(NOT_SIGNED);
    }
    let of = |player: u8| shown.iter().find(|shown| shown.player == player).map(|shown| shown.reveal.clone());
    match (of(0), of(1)) {
        (Some(first), Some(second)) => Ok([first, second]),
        _ => Err(NOT_SHOWN),
    }
}

/// The bytes at `at`, or nothing if the pointer is null. No bytes at all may come with any pointer.
///
/// # Safety
/// `at` must be null or point at `length` bytes that stay put and unchanged for `'a`.
unsafe fn bytes<'a>(at: *const u8, length: usize) -> Option<&'a [u8]> {
    if length == 0 {
        Some(&[])
    } else if at.is_null() {
        None
    } else {
        Some(std::slice::from_raw_parts(at, length))
    }
}

/// Writes a ruling where the caller asked for it and gives the function's number.
///
/// # Safety
/// `out` must be null or point at room for a [`CVerdict`].
unsafe fn give(ruling: std::thread::Result<Result<Verdict, i32>>, out: *mut CVerdict) -> i32 {
    match ruling {
        Ok(Ok(verdict)) if !out.is_null() => {
            out.write(verdict.into());
            OK
        }
        Ok(Ok(_)) => UNREADABLE,
        Ok(Err(why)) => why,
        Err(_) => FAILED,
    }
}

/// `psi_rts_audit` of the header.
///
/// # Safety
/// `report` must point at `report_length` bytes, and `verdict` at room for a verdict.
#[no_mangle]
pub unsafe extern "C" fn psi_rts_audit(report: *const u8, report_length: usize, verdict: *mut CVerdict) -> i32 {
    let Some(report) = bytes(report, report_length) else { return UNREADABLE };
    give(catch_unwind(|| audit_bytes(report)), verdict)
}

/// `psi_rts_dispute` of the header.
///
/// # Safety
/// Each pointer must point at as many bytes as the length after it says, and `verdict` at room for a verdict.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn psi_rts_dispute(
    record: *const u8,
    record_length: usize,
    shown_first: *const u8,
    shown_first_length: usize,
    shown_second: *const u8,
    shown_second_length: usize,
    claims: *const u8,
    claims_length: usize,
    verdict: *mut CVerdict,
) -> i32 {
    let (Some(record), Some(first), Some(second), Some(claims)) = (
        bytes(record, record_length),
        bytes(shown_first, shown_first_length),
        bytes(shown_second, shown_second_length),
        bytes(claims, claims_length),
    ) else {
        return UNREADABLE;
    };
    give(catch_unwind(|| dispute_bytes(record, [first, second], claims)), verdict)
}

/// `psi_rts_claim_signed` of the header.
///
/// # Safety
/// Each pointer must point at as many bytes as the length after it says.
#[no_mangle]
pub unsafe extern "C" fn psi_rts_claim_signed(
    record: *const u8,
    record_length: usize,
    claim: *const u8,
    claim_length: usize,
) -> i32 {
    let (Some(record), Some(claim)) = (bytes(record, record_length), bytes(claim, claim_length)) else {
        return UNREADABLE;
    };
    let signed = catch_unwind(|| {
        let transcript = Transcript::decode(record).map_err(|_| UNREADABLE)?;
        let claim = Claim::decode(claim).map_err(|_| UNREADABLE)?;
        Ok::<bool, i32>(claim.signed_in(&transcript))
    });
    match signed {
        Ok(Ok(signed)) => signed as i32,
        Ok(Err(why)) => why,
        Err(_) => FAILED,
    }
}

/// `psi_rts_shown_signed` of the header.
///
/// # Safety
/// Each pointer must point at as many bytes as the length after it says.
#[no_mangle]
pub unsafe extern "C" fn psi_rts_shown_signed(
    record: *const u8,
    record_length: usize,
    shown: *const u8,
    shown_length: usize,
    player: u8,
) -> i32 {
    let (Some(record), Some(shown)) = (bytes(record, record_length), bytes(shown, shown_length)) else {
        return UNREADABLE;
    };
    let signed = catch_unwind(|| {
        let transcript = Transcript::decode(record).map_err(|_| UNREADABLE)?;
        let shown = Shown::decode(shown).map_err(|_| UNREADABLE)?;
        Ok::<bool, i32>(shown.player == player && shown.signed_for(&transcript))
    });
    match signed {
        Ok(Ok(signed)) => signed as i32,
        Ok(Err(why)) => why,
        Err(_) => FAILED,
    }
}

/// `psi_rts_match_id` of the header.
///
/// # Safety
/// `record` must point at `record_length` bytes, and `id` at room for 32.
#[no_mangle]
pub unsafe extern "C" fn psi_rts_match_id(record: *const u8, record_length: usize, id: *mut u8) -> i32 {
    let Some(record) = bytes(record, record_length) else { return UNREADABLE };
    if id.is_null() {
        return UNREADABLE;
    }
    let named = catch_unwind(|| {
        let transcript = Transcript::decode(record).map_err(|_| UNREADABLE)?;
        transcript.greetings().map_err(|_| UNREADABLE)?;
        Ok::<[u8; 32], i32>(transcript.id())
    });
    match named {
        Ok(Ok(name)) => {
            std::ptr::copy_nonoverlapping(name.as_ptr(), id, 32);
            OK
        }
        Ok(Err(why)) => why,
        Err(_) => FAILED,
    }
}

/// `psi_rts_case` of the header.
///
/// # Safety
/// Each greeting's pointer must point at as many bytes as the length after it says, `record` at room for
/// `room` bytes, and `length` at room for a `usize`.
#[no_mangle]
pub unsafe extern "C" fn psi_rts_case(
    hello_first: *const u8,
    hello_first_length: usize,
    hello_second: *const u8,
    hello_second_length: usize,
    record: *mut u8,
    room: usize,
    length: *mut usize,
) -> i32 {
    let (Some(first), Some(second)) =
        (bytes(hello_first, hello_first_length), bytes(hello_second, hello_second_length))
    else {
        return UNREADABLE;
    };
    if length.is_null() || (record.is_null() && room > 0) {
        return UNREADABLE;
    }
    match catch_unwind(|| case_bytes([first, second])) {
        Ok(Ok(made)) => {
            length.write(made.len());
            if made.len() > room {
                return TOO_SMALL;
            }
            std::ptr::copy_nonoverlapping(made.as_ptr(), record, made.len());
            OK
        }
        Ok(Err(why)) => why,
        Err(_) => FAILED,
    }
}
