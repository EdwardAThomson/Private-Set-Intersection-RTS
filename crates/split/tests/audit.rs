//! The audit: an honest match passes, and each cheat is caught, at its turn and in its message, with the
//! honest player never blamed.

use sim::game::Game;
use sim::kinds::Kind;
use sim::map::Map;
use sim::side::{Order, Record, Shot, Side};
use sim::Cell;
use split::audit::{audit_from, dispute_from, Claim, Report, Reveal, Sent, Shown, Transcript, Verdict};
use split::{Duel, Error, Hack, Keys, Seat, Settings};

const SMALL: Settings = Settings { block: 1, sight_room: 512, held_room: 64 };

fn keys() -> [Keys; 2] {
    [Keys::from_phrase("first"), Keys::from_phrase("second")]
}

/// Two small armies on open ground, a few tiles out of each other's sight.
fn battle() -> [Side; 2] {
    let mut game = Game::new(Map::open(34, 20, [Cell::new(1, 1), Cell::new(30, 16)]));
    for (kind, x, y) in [
        (Kind::Tank, 10, 8),
        (Kind::Tank, 10, 9),
        (Kind::Artillery, 8, 8),
        (Kind::Scout, 11, 10),
        (Kind::Infantry, 9, 10),
    ] {
        game.sides[0].spawn(kind, Cell::new(x, y));
    }
    for (kind, x, y) in [
        (Kind::Tank, 23, 10),
        (Kind::Tank, 23, 11),
        (Kind::Infantry, 24, 9),
        (Kind::Turret, 25, 12),
        (Kind::Artillery, 26, 10),
    ] {
        game.sides[1].spawn(kind, Cell::new(x, y));
    }
    game.sides
}

/// The first player's army drawn up at the second player's headquarters, which has nothing to save it.
fn siege() -> [Side; 2] {
    let mut game = Game::new(Map::open(34, 20, [Cell::new(1, 1), Cell::new(30, 16)]));
    for y in 13..20 {
        game.sides[0].spawn(Kind::Tank, Cell::new(27, y));
    }
    for y in 15..20 {
        game.sides[0].spawn(Kind::Tank, Cell::new(26, y));
        game.sides[0].spawn(Kind::Artillery, Cell::new(24, y));
    }
    game.sides
}

/// A match of `turns` turns from `sides`, in which each side's units walk at the other's, and the second player
/// turns to a hacked client at turn `at`. Returns the record and what the players show.
fn played(sides: &[Side; 2], turns: u32, cheat: Option<(u32, Hack)>) -> (Transcript, [Reveal; 2]) {
    let mut duel = Duel::from_sides(sides.clone(), keys(), SMALL);
    let units = |p: usize| sides[p].entities().filter(|e| !e.kind.is_building()).map(|e| e.id).collect();
    let advance =
        [Order::Move { units: units(0), to: Cell::new(21, 10) }, Order::Move { units: units(1), to: Cell::new(13, 9) }];
    for turn in 0..turns {
        if let Some((at, hack)) = &cheat {
            if turn == *at {
                duel.seats[1].half_mut().hack(hack.clone());
            }
        }
        // In the siege everybody is already where they mean to be.
        let set_out = turn == 3 && sides[1].entities().count() > 1;
        let orders = [0, 1].map(|p| vec![if set_out { vec![advance[p].clone()] } else { Vec::new() }, Vec::new()]);
        duel.turn([&orders[0], &orders[1]]).expect("neither machine can tell a cheat as it happens");
        if duel.over() {
            break;
        }
    }
    (duel.transcript(), duel.reveals())
}

fn verdict(sides: &[Side; 2], turns: u32, cheat: Option<(u32, Hack)>) -> Verdict {
    let (transcript, reveals) = played(sides, turns, cheat);
    audit_from(sides.clone(), &transcript, &reveals)
}

#[test]
fn an_honest_match_is_found_honest() {
    assert_eq!(verdict(&battle(), 60, None), Verdict::Honest { turns: 60, lost: [false, false] });
}

#[test]
fn an_honest_win_is_found_honest_and_names_the_loser() {
    let Verdict::Honest { turns, lost } = verdict(&siege(), 200, None) else { panic!("not honest") };
    assert_eq!(lost, [false, true]);
    assert!(turns > 10 && turns < 200, "the headquarters fell at turn {turns}");
}

#[test]
fn asking_about_tiles_out_of_sight_is_caught_in_the_ask() {
    // The second player asks about the ground round the first player's headquarters, which it cannot see.
    let peek = (0..6).flat_map(|y| (0..6).map(move |x| Cell::new(x, y))).collect();
    let hack = Hack { peek, ..Hack::default() };
    assert_eq!(verdict(&battle(), 14, Some((10, hack))), Verdict::Fraud { player: 1, turn: 10, message: Sent::Ask });
}

#[test]
fn the_cheat_works_until_the_audit_which_is_why_there_is_one() {
    // The honest machine answers the dishonest ask like any other, and the cheater does learn what is there.
    let sides = battle();
    let mut duel = Duel::from_sides(sides.clone(), keys(), SMALL);
    let peek = (0..6).flat_map(|y| (0..6).map(move |x| Cell::new(x, y))).collect();
    duel.seats[1].half_mut().hack(Hack { peek, ..Hack::default() });
    let seen = duel.turn([&[Vec::new(), Vec::new()], &[Vec::new(), Vec::new()]]).unwrap().unwrap();
    assert!(seen[1].records.values().any(|r| r.building.is_some_and(|b| b.1 == Kind::Hq)), "it saw the headquarters");
    assert!(duel.seats[1].side().ghosts().count() == 1);
}

#[test]
fn leaving_units_out_of_an_answer_is_caught_in_the_answer() {
    let sides = battle();
    let hide = sides[1].entities().filter(|e| e.kind == Kind::Tank).map(|e| e.id).collect();
    let hack = Hack { hide, ..Hack::default() };
    assert_eq!(verdict(&sides, 14, Some((10, hack))), Verdict::Fraud { player: 1, turn: 10, message: Sent::Answer });
}

#[test]
fn a_false_packet_is_caught_in_the_answer() {
    // A tank that is not there, to draw fire.
    let decoy = (Cell::new(20, 5), Record { unit: Some((9999, Kind::Tank, 300)), ..Record::default() });
    let hack = Hack { decoy: Some(decoy), ..Hack::default() };
    assert_eq!(verdict(&battle(), 14, Some((10, hack))), Verdict::Fraud { player: 1, turn: 10, message: Sent::Answer });
}

#[test]
fn a_shot_from_a_unit_that_is_not_there_is_caught_in_the_turn_message() {
    let shot = Shot { shooter: 9999, kind: Kind::Artillery, from: Cell::new(9, 5), at: Cell::new(2, 2), target: None };
    let hack = Hack { phantom: Some(shot), ..Hack::default() };
    assert_eq!(verdict(&battle(), 14, Some((11, hack))), Verdict::Fraud { player: 1, turn: 11, message: Sent::Turn });
}

#[test]
fn a_shot_from_out_of_range_is_caught_in_the_turn_message() {
    // The shooter is real, and nowhere near: its gun reaches 8 tiles and the target is 20 away.
    let sides = battle();
    let gun = sides[1].entities().find(|e| e.kind == Kind::Artillery).unwrap();
    let shot = Shot { shooter: gun.id, kind: gun.kind, from: gun.cell, at: Cell::new(6, 9), target: None };
    let hack = Hack { phantom: Some(shot), ..Hack::default() };
    assert_eq!(verdict(&sides, 4, Some((1, hack))), Verdict::Fraud { player: 1, turn: 1, message: Sent::Turn });
}

#[test]
fn shrugging_off_damage_is_caught_as_soon_as_it_shows() {
    let hack = Hack { shrug: true, ..Hack::default() };
    let Verdict::Fraud { player: 1, turn, message } = verdict(&battle(), 60, Some((0, hack))) else {
        panic!("not caught")
    };
    // Honest until hit: the first shots land some turns after the armies set out at turn 3. Then the next thing
    // the machine sends is false: an answer that shows a unit unhurt, or the hash of a state it should not have.
    assert!(turn > 10 && turn < 60, "caught at turn {turn}");
    assert!(message != Sent::Ask);
}

#[test]
fn money_from_nowhere_is_caught_in_the_state() {
    let hack = Hack { mint: 500, ..Hack::default() };
    assert_eq!(verdict(&battle(), 14, Some((10, hack))), Verdict::Fraud { player: 1, turn: 10, message: Sent::Turn });
}

#[test]
fn a_loser_that_will_not_say_so_is_caught() {
    let sides = siege();
    let Verdict::Honest { turns, .. } = verdict(&sides, 200, None) else { panic!() };
    let hack = Hack { deny: true, ..Hack::default() };
    // The headquarters falls in the turn before the last one counted; that turn's message should have said so.
    assert_eq!(
        verdict(&sides, turns + 5, Some((0, hack))),
        Verdict::Fraud { player: 1, turn: turns - 1, message: Sent::Turn }
    );
}

#[test]
fn showing_other_orders_than_were_played_is_the_shower_s_fraud() {
    let sides = battle();
    let (transcript, mut reveals) = played(&sides, 14, None);
    reveals[0].orders[6].clear();
    assert_eq!(
        audit_from(sides.clone(), &transcript, &reveals),
        Verdict::Fraud { player: 0, turn: 3, message: Sent::Turn }
    );
}

#[test]
fn showing_another_master_key_is_caught_before_anything_else() {
    let sides = battle();
    let (transcript, mut reveals) = played(&sides, 4, None);
    reveals[1].master[0] ^= 1;
    assert_eq!(audit_from(sides.clone(), &transcript, &reveals), Verdict::WrongKey { player: 1 });
}

#[test]
fn a_record_that_was_changed_proves_nothing() {
    let sides = battle();
    let (transcript, reveals) = played(&sides, 6, None);
    let audit = |transcript: &Transcript| audit_from(sides.clone(), transcript, &reveals);

    let mut changed = transcript.clone();
    changed.entries[7].digest[0] ^= 1;
    assert_eq!(audit(&changed), Verdict::BadSignature { entry: 7 }, "a message changed after it was signed");
    let mut changed = transcript.clone();
    changed.entries[2].signature[5] ^= 1;
    assert_eq!(audit(&changed), Verdict::BadSignature { entry: 2 });

    // An entry from another match between the same players, with other keys for the match.
    let mut other = Duel::from_sides(sides.clone(), [Keys::from_phrase("first"), Keys::from_phrase("third")], SMALL);
    other.turn([&[Vec::new(), Vec::new()], &[Vec::new(), Vec::new()]]).unwrap();
    let mut changed = transcript.clone();
    changed.entries[0] = other.transcript().entries[0];
    assert_eq!(audit(&changed), Verdict::BadSignature { entry: 0 }, "signed by the same player, for another match");

    let mut changed = transcript.clone();
    changed.settings.sight_room = 1024;
    assert!(matches!(audit(&changed), Verdict::BadRecord(_)), "not the settings the players greeted with");
    let mut changed = transcript.clone();
    changed.hellos.swap(0, 1);
    assert!(matches!(audit(&changed), Verdict::BadRecord(_)));

    // A player's own message, moved to another turn: the signature is for its turn and kind, so the record is
    // spoiled and the player is not blamed. (Entries 4 and 6 are the first player's turn messages of turns 0
    // and 1.)
    let mut changed = transcript.clone();
    changed.entries[4] = transcript.entries[6];
    assert_eq!(audit(&changed), Verdict::BadSignature { entry: 4 }, "signed by that player, for another turn");
    assert_eq!(changed.sound(), Err(Verdict::BadSignature { entry: 4 }), "and no key is needed to see it");
    assert_eq!(transcript.sound(), Ok(()));

    // A record that stops early is honest as far as it goes.
    let mut short = transcript.clone();
    short.entries.truncate(9);
    assert_eq!(audit(&short), Verdict::Honest { turns: 2, lost: [false, false] });
}

#[test]
fn the_record_and_what_a_player_shows_come_back_from_their_files() {
    let sides = battle();
    let (transcript, reveals) = played(&sides, 6, None);
    assert_eq!(Transcript::decode(&transcript.encode()), Ok(transcript.clone()));
    assert_eq!(Reveal::decode(&reveals[0].encode()), Ok(reveals[0].clone()));
    let bytes = transcript.encode();
    assert!(Transcript::decode(&bytes[..bytes.len() - 1]).is_err());
    assert!(Reveal::decode(&bytes).is_err());
    // 96 bytes a message: the record is small, whatever went over the wire.
    assert!(bytes.len() < 4000, "{} bytes", bytes.len());
}

#[test]
fn a_seat_takes_nothing_the_other_player_has_not_signed() {
    let [first, second] = battle();
    let mut seats =
        [Seat::from_side(first.clone(), keys()[0], SMALL), Seat::from_side(second.clone(), keys()[1], SMALL)];
    assert!(matches!(seats[0].start_turn(None), Err(Error::Hello(_))), "no greeting yet");
    let hellos = [seats[0].hello().to_vec(), seats[1].hello().to_vec()];
    assert!(matches!(seats[0].meet(&hellos[0]), Err(Error::Hello(_))), "its own greeting");
    let mut changed = hellos[1].clone();
    changed[40] ^= 1;
    assert_eq!(seats[0].meet(&changed).err(), Some(Error::Signature), "a greeting changed on the way");
    let other = Seat::from_side(second.clone(), keys()[1], Settings { sight_room: 1024, ..SMALL });
    assert!(matches!(seats[0].meet(other.hello()), Err(Error::Hello(_))), "a greeting for other settings");
    seats[0].meet(&hellos[1]).unwrap();
    seats[1].meet(&hellos[0]).unwrap();

    let ask = seats[0].start_turn(None).unwrap().unwrap();
    seats[1].start_turn(None).unwrap();
    let mut changed = ask.clone();
    changed[100] ^= 1;
    assert_eq!(seats[1].answer(&changed).err(), Some(Error::Signature), "an ask changed on the way");
    assert_eq!(seats[1].answer(&ask[..ask.len() - 64]).err(), Some(Error::Signature), "an ask with no signature");

    // The same player, the same message, signed for another match.
    let stranger = Keys::from_phrase("stranger");
    let mut elsewhere = [Seat::from_side(first, keys()[0], SMALL), Seat::from_side(second, stranger, SMALL)];
    let theirs = elsewhere[1].hello().to_vec();
    elsewhere[0].meet(&theirs).unwrap();
    let replayed = elsewhere[0].start_turn(None).unwrap().unwrap();
    assert_eq!(replayed[..replayed.len() - 64], ask[..ask.len() - 64], "the same ask");
    assert_eq!(seats[1].answer(&replayed).err(), Some(Error::Signature));

    assert!(seats[1].answer(&ask).is_ok());
}

#[test]
fn what_a_player_shows_is_signed_so_that_it_can_be_handed_on() {
    let sides = battle();
    let mut duel = Duel::from_sides(sides.clone(), keys(), SMALL);
    for _ in 0..4 {
        duel.turn([&[Vec::new(), Vec::new()], &[Vec::new(), Vec::new()]]).unwrap();
    }
    let (transcript, shown) = (duel.transcript(), duel.shown());
    assert!(shown[0].signed_for(&transcript) && shown[1].signed_for(&transcript));
    assert_eq!(Shown::decode(&shown[1].encode()), Ok(shown[1].clone()));
    let report = duel.report();
    assert_eq!(Report::decode(&report.encode()), Ok(report.clone()));
    assert!(Report::decode(&report.encode()[..200]).is_err());

    // The other player hands on the right key with other orders: not what the player signed.
    let mut forged = shown[1].clone();
    forged.reveal.orders[2].push(Order::Stop { units: vec![1] });
    assert!(!forged.signed_for(&transcript));
    // Nor is one player's signature good for the other seat, or for another match.
    let mut forged = shown[1].clone();
    forged.player = 0;
    assert!(!forged.signed_for(&transcript));
    let other = Duel::from_sides(sides, [Keys::from_phrase("first"), Keys::from_phrase("third")], SMALL);
    assert!(!shown[0].signed_for(&other.transcript()));
}

/// The record's entries as claims, each with its place.
fn claims(transcript: &Transcript) -> Vec<Claim> {
    (0..transcript.entries.len()).map(|index| transcript.claim(index).unwrap()).collect()
}

/// A judge that is handed what both players show and one entry, and never the record.
fn ruling(sides: &[Side; 2], transcript: &Transcript, reveals: &[Reveal; 2], held_up: &[Claim]) -> Verdict {
    let bare = Transcript { entries: Vec::new(), ..transcript.clone() };
    dispute_from(sides.clone(), &bare, reveals, held_up)
}

/// The seven hacked clients of the tests above, each with the match it is played in.
fn cheats() -> Vec<(&'static str, [Side; 2], u32, u32, Hack)> {
    let battle = battle();
    let peek = (0..6).flat_map(|y| (0..6).map(move |x| Cell::new(x, y))).collect();
    let hide = battle[1].entities().filter(|e| e.kind == Kind::Tank).map(|e| e.id).collect();
    let decoy = (Cell::new(20, 5), Record { unit: Some((9999, Kind::Tank, 300)), ..Record::default() });
    let shot = Shot { shooter: 9999, kind: Kind::Artillery, from: Cell::new(9, 5), at: Cell::new(2, 2), target: None };
    let siege = siege();
    let Verdict::Honest { turns: fell, .. } = verdict(&siege, 200, None) else { panic!() };
    vec![
        ("peek", battle.clone(), 14, 10, Hack { peek, ..Hack::default() }),
        ("hide", battle.clone(), 14, 10, Hack { hide, ..Hack::default() }),
        ("decoy", battle.clone(), 14, 10, Hack { decoy: Some(decoy), ..Hack::default() }),
        ("phantom", battle.clone(), 14, 11, Hack { phantom: Some(shot), ..Hack::default() }),
        ("shrug", battle.clone(), 60, 0, Hack { shrug: true, ..Hack::default() }),
        ("mint", battle, 14, 10, Hack { mint: 500, ..Hack::default() }),
        ("deny", siege, fell + 5, 0, Hack { deny: true, ..Hack::default() }),
    ]
}

#[test]
fn one_entry_of_the_record_is_enough_to_catch_each_cheat() {
    for (name, sides, turns, at, hack) in cheats() {
        let (transcript, reveals) = played(&sides, turns, Some((at, hack)));
        let whole = audit_from(sides.clone(), &transcript, &reveals);
        let Verdict::Fraud { player: 1, turn, message } = whole else { panic!("{name}: the audit found {whole:?}") };
        let claims = claims(&transcript);
        let first = claims.iter().position(|c| (c.player, c.turn, c.kind) == (1, turn, message)).unwrap();

        // The false entry alone, 102 bytes, gives the verdict the whole record gives.
        assert_eq!(claims[first].encode().len(), 102);
        assert_eq!(ruling(&sides, &transcript, &reveals, &[claims[first]]), whole, "{name}");
        // Every entry before it is what an honest machine sends, whoever holds it up.
        let before = ruling(&sides, &transcript, &reveals, &claims[..first]);
        assert!(matches!(before, Verdict::Honest { .. }), "{name}: {before:?}");
        // And all of them at once is the audit.
        assert_eq!(ruling(&sides, &transcript, &reveals, &claims), whole, "{name}");
    }
}

#[test]
fn a_cheat_cannot_turn_the_dispute_on_the_honest_player() {
    let mut turned = 0;
    for (name, sides, turns, at, hack) in cheats() {
        let (transcript, reveals) = played(&sides, turns, Some((at, hack)));
        let Verdict::Fraud { turn, message, .. } = audit_from(sides.clone(), &transcript, &reveals) else { panic!() };
        let claims = claims(&transcript);
        let first = claims.iter().position(|c| (c.player, c.turn, c.kind) == (1, turn, message)).unwrap();
        // After the first false message the honest machine answers what it was sent, and some of what it then
        // sends is not what the replay sends. Held up alone, such an entry does blame the honest player.
        let Some(theirs) = claims[first..].iter().find(|c| {
            c.player == 0
                && ruling(&sides, &transcript, &reveals, &[**c]) != Verdict::Honest { turns, lost: [false; 2] }
        }) else {
            continue;
        };
        turned += 1;
        let alone = ruling(&sides, &transcript, &reveals, &[*theirs]);
        assert!(matches!(alone, Verdict::Fraud { player: 0, .. }), "{name}: {alone:?}");
        // The honest player answers with the cheat's earlier entry, and the earliest false message wins.
        assert_eq!(
            ruling(&sides, &transcript, &reveals, &[*theirs, claims[first]]),
            Verdict::Fraud { player: 1, turn, message },
            "{name}"
        );
    }
    assert!(turned >= 3, "only {turned} of the cheats left the honest player with an entry to be blamed for");
}

#[test]
fn an_honest_match_has_no_entry_that_can_be_held_against_anyone() {
    let sides = battle();
    let (transcript, reveals) = played(&sides, 30, None);
    let claims = claims(&transcript);
    assert_eq!(ruling(&sides, &transcript, &reveals, &claims), Verdict::Honest { turns: 30, lost: [false, false] });
    // With no claim at all the judge still learns how the game stands, from the orders shown.
    assert_eq!(ruling(&sides, &transcript, &reveals, &[]), Verdict::Honest { turns: 30, lost: [false, false] });
    let sides = siege();
    let (transcript, reveals) = played(&sides, 200, None);
    let Verdict::Honest { lost, .. } = ruling(&sides, &transcript, &reveals, &[]) else { panic!() };
    assert_eq!(lost, [false, true]);
}

#[test]
fn a_claim_is_good_in_one_place_only() {
    let sides = battle();
    let (transcript, reveals) = played(&sides, 14, None);
    let claims = claims(&transcript);
    let real = claims[20];
    assert!(real.signed_in(&transcript));
    assert_eq!(Claim::decode(&real.encode()).unwrap(), real);
    assert!(Claim::decode(&real.encode()[1..]).is_err());

    // Moved to another turn, given to the other player, or called another kind, it is signed for nothing, and
    // the judge passes it over.
    let moved = Claim { turn: real.turn + 1, ..real };
    let given = Claim { player: 1 - real.player, ..real };
    let called = Claim { kind: if real.kind == Sent::Turn { Sent::Ask } else { Sent::Turn }, ..real };
    for forged in [moved, given, called] {
        assert!(!forged.signed_in(&transcript));
        let found = ruling(&sides, &transcript, &reveals, &[forged]);
        assert_eq!(found, Verdict::Honest { turns: 14, lost: [false, false] });
    }
    // An entry from another match of the same players, with other keys for the match, is signed for nothing here.
    let other = Duel::from_sides(sides.clone(), [Keys::from_phrase("third"), Keys::from_phrase("second")], SMALL);
    assert!(!real.signed_in(&other.transcript()));
}

#[test]
fn a_player_who_signs_two_messages_for_one_place_is_caught_by_the_false_one() {
    // The same match played twice, the second time with other orders from the second player: it has now signed
    // two turn messages for one turn of one match. Whichever orders it shows, the other entry is false.
    let sides = battle();
    let (first, reveals) = played(&sides, 14, None);
    let mut duel = Duel::from_sides(sides.clone(), keys(), SMALL);
    for turn in 0..14 {
        let stray = Order::Move { units: sides[1].entities().map(|e| e.id).collect(), to: Cell::new(30, 2) };
        let second = vec![if turn == 5 { vec![stray] } else { Vec::new() }, Vec::new()];
        duel.turn([&[Vec::new(), Vec::new()], &second]).unwrap();
    }
    let second = duel.transcript();
    assert_eq!(first.id(), second.id());
    let other = claims(&second).into_iter().find(|c| (c.player, c.turn, c.kind) == (1, 5, Sent::Turn)).unwrap();
    assert_eq!(ruling(&sides, &first, &reveals, &[other]), Verdict::Fraud { player: 1, turn: 5, message: Sent::Turn });
}
