//! A player's files as moves: the bytes are the match's own, and what follows from an audit is what is sent.

use chain::{base64, claim, dispute, found, host, join, show, unbase64, Found};
use split::audit::{Sent, Shown, Verdict};
use split::{Duel, Hack, Keys, Settings};

const SMALL: Settings = Settings { block: 1, sight_room: 512, held_room: 64 };

/// Eight turns on one of the game's maps. The second player's machine mints money at turn 3 if `cheat`.
fn played(cheat: bool) -> Duel {
    let map = sim::mapgen::named("crossing").unwrap();
    let mut duel = Duel::new(map, [Keys::from_phrase("first"), Keys::from_phrase("second")], SMALL);
    for turn in 0..8 {
        if cheat && turn == 3 {
            duel.seats[1].half_mut().hack(Hack { mint: 500, ..Hack::default() });
        }
        duel.turn([&[Vec::new(), Vec::new()], &[Vec::new(), Vec::new()]]).unwrap();
    }
    duel
}

/// The text between `"key":"` and the next quote.
fn field<'a>(line: &'a str, key: &str) -> &'a str {
    let start = line.find(&format!("\"{key}\":\"")).unwrap() + key.len() + 4;
    &line[start..start + line[start..].find('"').unwrap()]
}

#[test]
fn base64_is_written_one_way_and_read_only_that_way() {
    for (bytes, text) in [(&b""[..], ""), (b"f", "Zg=="), (b"fo", "Zm8="), (b"foo", "Zm9v"), (b"foob", "Zm9vYg==")] {
        assert_eq!(base64(bytes), text);
        assert_eq!(unbase64(text).as_deref(), Some(bytes));
    }
    let all: Vec<u8> = (0..=255).collect();
    assert_eq!(unbase64(&base64(&all)), Some(all));
    // Missing padding, a space, padding in the middle, bits left over, a letter that is not one.
    for text in ["Zg", "Zm9v ", "Zg==Zm9v", "Zh==", "Zm9=", "Zm9*", "===="] {
        assert_eq!(unbase64(text), None, "{text}");
    }
}

#[test]
fn hosting_and_joining_carry_the_greetings() {
    let record = played(false).transcript();
    let hosted = host(&record, 30);
    assert!(hosted.starts_with(r#"{"h":{"g":""#) && hosted.ends_with(r#"","s":30}}"#), "{hosted}");
    assert_eq!(unbase64(field(&hosted, "g")).unwrap(), record.hellos[0]);
    let joined = join(&record, 7, 30);
    assert!(joined.starts_with(r#"{"j":{"m":7,"g":""#) && joined.ends_with(r#"","s":30}}"#), "{joined}");
    assert_eq!(unbase64(field(&joined, "g")).unwrap(), record.hellos[1]);
    assert_eq!(dispute(7), r#"{"d":{"m":7}}"#);
}

#[test]
fn a_player_shows_what_its_machine_signed() {
    let duel = played(false);
    let shown = duel.shown();
    let line = show(4, &shown[1]);
    assert!(line.starts_with(r#"{"s":{"m":4,"x":""#), "{line}");
    assert_eq!(Shown::decode(&unbase64(field(&line, "x")).unwrap()).unwrap(), shown[1]);
}

#[test]
fn an_honest_match_gives_both_players_the_same_result() {
    let duel = played(false);
    let (record, shown) = (duel.transcript(), duel.shown());
    let first = found(&record, &shown, 0, 5).unwrap();
    assert_eq!(first, Found::Result(r#"{"r":{"m":5,"t":8,"l":[0,0]}}"#.to_string()));
    assert_eq!(found(&record, &shown, 1, 5).unwrap(), first);
}

#[test]
fn a_false_message_gives_the_other_player_its_one_entry_to_hold_up() {
    let duel = played(true);
    let (record, shown) = (duel.transcript(), duel.shown());
    let Found::Claim { claim: entry, by, verdict } = found(&record, &shown, 0, 5).unwrap() else {
        panic!("the first player's machine finds the false message");
    };
    assert_eq!(by, 0);
    assert_eq!(verdict, Verdict::Fraud { player: 1, turn: 3, message: Sent::Turn });
    assert_eq!((entry.player, entry.turn, entry.kind), (1, 3, Sent::Turn));
    assert!(entry.signed_in(&record));
    // It is the entry that settles a dispute with no record.
    let bare = split::audit::Transcript { entries: Vec::new(), ..record.clone() };
    let reveals = [shown[0].reveal.clone(), shown[1].reveal.clone()];
    assert_eq!(split::audit::dispute(&bare, &reveals, &[entry]), verdict);

    let line = claim(5, &entry);
    assert!(line.starts_with(r#"{"c":{"m":5,"x":""#), "{line}");
    assert_eq!(unbase64(field(&line, "x")).unwrap(), entry.encode());

    // The cheat's own machine has nothing to hold up.
    assert_eq!(found(&record, &shown, 1, 5).unwrap(), Found::Nothing(verdict));
}

#[test]
fn what_is_not_signed_or_is_out_of_place_is_not_audited() {
    let duel = played(false);
    let (record, shown) = (duel.transcript(), duel.shown());
    assert!(found(&record, &[shown[1].clone(), shown[0].clone()], 0, 5).is_err());
    assert!(found(&record, &shown, 2, 5).is_err());
    let mut changed = shown.clone();
    changed[1].reveal.master[0] ^= 1;
    assert!(found(&record, &changed, 0, 5).is_err());

    // A wrong key that the player signed is audited, and is for the processor to hold against it.
    let signature = duel.seats[1].sign_reveal(&changed[1].reveal.encode()).unwrap();
    changed[1].signature = signature;
    assert_eq!(found(&record, &changed, 0, 5).unwrap(), Found::Nothing(Verdict::WrongKey { player: 1 }));
}
