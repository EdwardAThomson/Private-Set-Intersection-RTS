//! The C library: the functions of `include/psi_rts.h`, called as C calls them, and a C++ program that links
//! the library and gets the same rulings.

use std::path::PathBuf;
use std::process::Command;

use psi_rts::{
    psi_rts_audit, psi_rts_case, psi_rts_claim_signed, psi_rts_dispute, psi_rts_match_id, psi_rts_shown_signed,
    CVerdict, CLAIM_BYTES, FRAUD, HONEST, NOT_SHOWN, NOT_SIGNED, NO_MATCH, OK, TOO_SMALL, UNREADABLE, WRONG_KEY,
};
use sim::map::Map;
use sim::Cell;
use split::audit::{Claim, Report, Sent, Shown, Transcript};
use split::{Duel, Hack, Keys, Settings};

const SMALL: Settings = Settings { block: 1, sight_room: 512, held_room: 64 };
const TURNS: u32 = 8;

/// A short match from the usual start, in which the second player's machine mints money at turn 3 if `cheat`.
fn played(cheat: bool) -> Duel {
    let map = Map::open(34, 20, [Cell::new(1, 1), Cell::new(30, 16)]);
    let mut duel = Duel::new(map, [Keys::from_phrase("first"), Keys::from_phrase("second")], SMALL);
    for turn in 0..TURNS {
        if cheat && turn == 3 {
            duel.seats[1].half_mut().hack(Hack { mint: 500, ..Hack::default() });
        }
        duel.turn([&[Vec::new(), Vec::new()], &[Vec::new(), Vec::new()]]).unwrap();
    }
    duel
}

/// What a judge with no record is handed for the cheat's match: the record without its entries, what each
/// player shows, and the cheat's false entry.
fn case() -> (Vec<u8>, [Vec<u8>; 2], Claim) {
    let duel = played(true);
    let transcript = duel.transcript();
    let claim = (0..transcript.entries.len())
        .map(|index| transcript.claim(index).unwrap())
        .find(|claim| (claim.player, claim.turn, claim.kind) == (1, 3, Sent::Turn))
        .unwrap();
    let bare = Transcript { entries: Vec::new(), ..transcript };
    (bare.encode(), duel.shown().map(|shown| shown.encode()), claim)
}

fn audit(report: &[u8]) -> Result<CVerdict, i32> {
    let mut verdict = CVerdict::default();
    match unsafe { psi_rts_audit(report.as_ptr(), report.len(), &mut verdict) } {
        OK => Ok(verdict),
        why => Err(why),
    }
}

fn dispute(record: &[u8], shown: [&[u8]; 2], claims: &[u8]) -> Result<CVerdict, i32> {
    let mut verdict = CVerdict::default();
    let [first, second] = shown;
    let said = unsafe {
        psi_rts_dispute(
            record.as_ptr(),
            record.len(),
            first.as_ptr(),
            first.len(),
            second.as_ptr(),
            second.len(),
            claims.as_ptr(),
            claims.len(),
            &mut verdict,
        )
    };
    if said == OK {
        Ok(verdict)
    } else {
        Err(said)
    }
}

const FRAUD_AT_3: CVerdict =
    CVerdict { turn: 3, entry: 0, kind: FRAUD, player: 1, message: Sent::Turn as u8, lost: [0, 0] };
const HONEST_8: CVerdict = CVerdict { turn: TURNS, entry: 0, kind: HONEST, player: 0, message: 0, lost: [0, 0] };

#[test]
fn a_report_is_audited() {
    assert_eq!(audit(&played(false).report().encode()), Ok(HONEST_8));
    assert_eq!(audit(&played(true).report().encode()), Ok(FRAUD_AT_3));
}

#[test]
fn a_dispute_is_ruled_from_one_claim_and_no_record() {
    let (record, [first, second], claim) = case();
    assert_eq!(claim.encode().len(), CLAIM_BYTES);
    assert_eq!(dispute(&record, [&first, &second], &claim.encode()), Ok(FRAUD_AT_3));
    assert_eq!(dispute(&record, [&first, &second], &[]), Ok(HONEST_8));
    // The order the two players' showings are handed over in does not matter.
    assert_eq!(dispute(&record, [&second, &first], &claim.encode()), Ok(FRAUD_AT_3));
}

#[test]
fn what_cannot_be_ruled_on_is_refused_with_a_reason() {
    let (record, [first, second], claim) = case();
    let claim = claim.encode();
    assert_eq!(audit(b"not a report"), Err(UNREADABLE));
    assert_eq!(audit(&[]), Err(UNREADABLE));
    assert_eq!(dispute(&record, [&first, &second], &claim[1..]), Err(UNREADABLE));
    assert_eq!(dispute(&record[..record.len() - 1], [&first, &second], &claim), Err(UNREADABLE));
    assert_eq!(dispute(&record, [&first, &first], &claim), Err(NOT_SHOWN));

    // A report with one player showing cannot be audited yet.
    let mut report = played(true).report();
    report.shown.pop();
    assert_eq!(audit(&report.encode()), Err(NOT_SHOWN));

    // What a player shows, changed by somebody else, is not that player's.
    let mut forged = Shown::decode(&second).unwrap();
    forged.reveal.orders.push(Vec::new());
    assert_eq!(dispute(&record, [&first, &forged.encode()], &claim), Err(NOT_SIGNED));
    let report = Report { shown: vec![Shown::decode(&first).unwrap(), forged], ..played(true).report() };
    assert_eq!(audit(&report.encode()), Err(NOT_SIGNED));

    // Null pointers are refused, not followed.
    let mut verdict = CVerdict::default();
    unsafe {
        assert_eq!(psi_rts_audit(std::ptr::null(), 9, &mut verdict), UNREADABLE);
        assert_eq!(psi_rts_audit(record.as_ptr(), record.len(), std::ptr::null_mut()), UNREADABLE);
        assert_eq!(psi_rts_match_id(record.as_ptr(), record.len(), std::ptr::null_mut()), UNREADABLE);
    }
}

#[test]
fn a_wrong_key_is_a_verdict_and_not_a_refusal() {
    // A player may sign and show a master key that is not the one it promised: that is for the judge to hold
    // against it, so it comes back as a verdict.
    let duel = played(false);
    let mut reveals = duel.reveals();
    reveals[1].master[0] ^= 1;
    let signature = duel.seats[1].sign_reveal(&reveals[1].encode()).unwrap();
    let lying = Shown { player: 1, reveal: reveals[1].clone(), signature };
    let bare = Transcript { entries: Vec::new(), ..duel.transcript() };
    let found = dispute(&bare.encode(), [&duel.shown()[0].encode(), &lying.encode()], &[]).unwrap();
    assert_eq!((found.kind, found.player), (WRONG_KEY, 1));
}

#[test]
fn a_claim_s_signature_and_a_match_s_name_can_be_asked_for() {
    let (record, _, claim) = case();
    let signed = |claim: &Claim| {
        let claim = claim.encode();
        unsafe { psi_rts_claim_signed(record.as_ptr(), record.len(), claim.as_ptr(), claim.len()) }
    };
    assert_eq!(signed(&claim), 1);
    assert_eq!(signed(&Claim { turn: 4, ..claim }), 0);
    let mut id = [0u8; 32];
    assert_eq!(unsafe { psi_rts_match_id(record.as_ptr(), record.len(), id.as_mut_ptr()) }, OK);
    assert_eq!(id, Transcript::decode(&record).unwrap().id());
}

/// A whole dispute as a judge on a chain sees it: two greetings, what both show and one claim, on one of the
/// game's own maps, and never a record.
fn on_a_map(cheat: bool) -> Duel {
    let map = sim::mapgen::named("crossing").unwrap();
    let mut duel = Duel::new(map, [Keys::from_phrase("first"), Keys::from_phrase("second")], SMALL);
    for turn in 0..TURNS {
        if cheat && turn == 3 {
            duel.seats[1].half_mut().hack(Hack { mint: 500, ..Hack::default() });
        }
        duel.turn([&[Vec::new(), Vec::new()], &[Vec::new(), Vec::new()]]).unwrap();
    }
    duel
}

fn case_of(hellos: [&[u8]; 2], room: usize) -> Result<Vec<u8>, (i32, usize)> {
    let mut record = vec![0u8; room];
    let mut length = 0usize;
    let said = unsafe {
        psi_rts_case(
            hellos[0].as_ptr(),
            hellos[0].len(),
            hellos[1].as_ptr(),
            hellos[1].len(),
            record.as_mut_ptr(),
            room,
            &mut length,
        )
    };
    if said == OK {
        record.truncate(length);
        Ok(record)
    } else {
        Err((said, length))
    }
}

#[test]
fn two_greetings_make_the_record_a_dispute_is_ruled_from() {
    let duel = on_a_map(true);
    let transcript = duel.transcript();
    let hellos = [&transcript.hellos[0][..], &transcript.hellos[1][..]];
    let bare = Transcript { entries: Vec::new(), ..transcript.clone() };
    let made = case_of(hellos, 1 << 16).unwrap();
    assert_eq!(made, bare.encode(), "the map was found by its hash");

    let claim = (0..transcript.entries.len())
        .map(|index| transcript.claim(index).unwrap())
        .find(|claim| (claim.player, claim.turn, claim.kind) == (1, 3, Sent::Turn))
        .unwrap();
    let [first, second] = duel.shown().map(|shown| shown.encode());
    assert_eq!(dispute(&made, [&first, &second], &claim.encode()), Ok(FRAUD_AT_3));

    // Too little room: nothing but the length needed.
    assert_eq!(case_of(hellos, 10), Err((TOO_SMALL, made.len())));
    // The seats the wrong way round, one player twice, or a greeting that is not one.
    assert_eq!(case_of([hellos[1], hellos[0]], 1 << 16).unwrap_err().0, NO_MATCH);
    assert_eq!(case_of([hellos[0], hellos[0]], 1 << 16).unwrap_err().0, NO_MATCH);
    assert_eq!(case_of([hellos[0], &hellos[1][1..]], 1 << 16).unwrap_err().0, UNREADABLE);
    // Greetings for a map that is not one of the game's, or for other settings than the other player's.
    let elsewhere = played(false).transcript();
    assert_eq!(case_of([&elsewhere.hellos[0], &elsewhere.hellos[1]], 1 << 16).unwrap_err().0, NO_MATCH);
    let other = Settings { sight_room: 256, ..SMALL };
    let map = sim::mapgen::named("crossing").unwrap();
    let odd = Duel::new(map, [Keys::from_phrase("first"), Keys::from_phrase("second")], other).transcript();
    assert_eq!(case_of([hellos[0], &odd.hellos[1]], 1 << 16).unwrap_err().0, NO_MATCH);
}

fn shown_signed(record: &[u8], shown: &[u8], player: u8) -> i32 {
    unsafe { psi_rts_shown_signed(record.as_ptr(), record.len(), shown.as_ptr(), shown.len(), player) }
}

#[test]
fn what_a_player_shows_is_checked_one_at_a_time() {
    let (record, [first, second], claim) = case();
    assert_eq!(shown_signed(&record, &first, 0), 1);
    assert_eq!(shown_signed(&record, &second, 1), 1);
    assert_eq!(shown_signed(&record, &first, 1), 0, "it is for the other seat");
    assert_eq!(shown_signed(&record, &first, 2), 0);

    // Another player's signature over the same reveal, and a reveal changed after it was signed.
    let duel = played(true);
    let theirs = duel.shown();
    let stolen = Shown { signature: theirs[1].signature, ..theirs[0].clone() };
    assert_eq!(shown_signed(&record, &stolen.encode(), 0), 0);
    let mut changed = theirs[0].clone();
    changed.reveal.master[0] ^= 1;
    assert_eq!(shown_signed(&record, &changed.encode(), 0), 0);

    // What is shown for another match is not shown for this one.
    let other = on_a_map(true);
    let elsewhere = Transcript { entries: Vec::new(), ..other.transcript() }.encode();
    assert_eq!(shown_signed(&elsewhere, &first, 0), 0);

    assert_eq!(shown_signed(&record, &claim.encode(), 0), UNREADABLE);
    assert_eq!(shown_signed(&claim.encode(), &first, 0), UNREADABLE);
    assert_eq!(unsafe { psi_rts_shown_signed(std::ptr::null(), 4, first.as_ptr(), first.len(), 0) }, UNREADABLE);
}

/// Builds `tests/link.cpp` against the static library and runs it on files of a match. Skipped, and says so,
/// on a machine with no C++ compiler (set `CXX` to name one).
#[test]
fn a_cpp_program_links_the_library_and_gets_the_same_rulings() {
    let compiler = std::env::var("CXX").unwrap_or_else(|_| "c++".to_string());
    if Command::new(&compiler).arg("--version").output().is_err() {
        eprintln!("skipped: no C++ compiler called `{compiler}`");
        return;
    }
    // target/<profile>/deps/<this test> -> target/<profile>/libpsi_rts.a
    let built = std::env::current_exe().unwrap().parent().unwrap().parent().unwrap().to_path_buf();
    // `cargo test` does not write the static library afresh, so build it: the copy lying there may be an old one.
    let mut cargo = Command::new(env!("CARGO"));
    cargo.args(["build", "--quiet", "--package", "capi"]);
    if built.ends_with("release") {
        cargo.arg("--release");
    }
    assert!(cargo.status().unwrap().success(), "the library did not build");
    let library = built.join("libpsi_rts.a");
    assert!(library.exists(), "{} is not built", library.display());
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let folder = built.join("capi-link-test");
    std::fs::create_dir_all(&folder).unwrap();

    let program = folder.join("link");
    let compiled = Command::new(&compiler)
        .args(["-std=c++17", "-Wall", "-Wextra", "-Werror", "-I"])
        .arg(here.join("include"))
        .arg(here.join("tests/link.cpp"))
        .arg(&library)
        .args(["-lpthread", "-ldl", "-lm", "-o"])
        .arg(&program)
        .output()
        .unwrap();
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));

    let (record, [first, second], claim) = case();
    let files = [
        ("honest", played(false).report().encode()),
        ("cheat", played(true).report().encode()),
        ("record", record),
        ("first", first),
        ("second", second),
        ("claim", claim.encode()),
        ("hello-first", on_a_map(false).transcript().hellos[0].clone()),
        ("hello-second", on_a_map(false).transcript().hellos[1].clone()),
    ];
    let mut run = Command::new(&program);
    for (name, bytes) in files {
        let path = folder.join(name);
        std::fs::write(&path, bytes).unwrap();
        run.arg(path);
    }
    let ran = run.output().unwrap();
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(String::from_utf8_lossy(&ran.stdout).trim(), "ok");
}
