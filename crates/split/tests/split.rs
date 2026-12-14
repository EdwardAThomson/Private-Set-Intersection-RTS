//! The split game against the full game: the same sides, byte for byte, with nothing shared but messages.

use std::collections::BTreeSet;

use sim::bot::Bot;
use sim::game::{Game, Shown};
use sim::kinds::Kind;
use sim::map::Map;
use sim::mapgen;
use sim::side::Order;
use sim::{Cell, TICKS_PER_TURN};
use split::wire::Message;
use split::{Duel, Error, Half, Keys, Seen, Settings};

const MASTERS: [[u8; 32]; 2] = [[0x11; 32], [0x22; 32]];

fn keys() -> [Keys; 2] {
    [Keys::from_phrase("first"), Keys::from_phrase("second")]
}
/// Tiles, with room enough for the small battle below.
const SMALL: Settings = Settings { block: 1, sight_room: 512, held_room: 64 };

/// Two small armies on open ground, a few tiles out of each other's sight.
fn battle() -> Game {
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
    game
}

/// Each side's units walk at the other's.
fn advance(game: &Game) -> [Vec<Order>; 2] {
    let units = |p: usize| game.sides[p].entities().filter(|e| !e.kind.is_building()).map(|e| e.id).collect();
    [Order::Move { units: units(0), to: Cell::new(21, 10) }, Order::Move { units: units(1), to: Cell::new(13, 9) }]
        .map(|order| vec![order])
}

/// What one turn of both games gave.
struct Turn {
    /// What the full game's sight test showed each side, and what each half was able to open.
    looked: Option<([Shown; 2], [Seen; 2])>,
}

/// Plays one turn of the full game and the same turn of the split game, with the same orders, and checks that
/// each half's side is the full game's side, byte for byte.
fn turn(game: &mut Game, duel: &mut Duel, mut orders: impl FnMut(&Game) -> [Vec<Order>; 2]) -> Turn {
    let mut given: [Vec<Vec<Order>>; 2] = [Vec::new(), Vec::new()];
    let mut shown = None;
    for _ in 0..TICKS_PER_TURN {
        let [first, second] = orders(game);
        shown = shown.or(game.step([&first, &second]));
        given[0].push(first);
        given[1].push(second);
    }
    let seen = duel.turn([&given[0], &given[1]]).expect("an honest turn");
    for player in 0..2 {
        assert!(
            duel.seats[player].side().encode() == game.sides[player].encode(),
            "player {player}'s half is not the full game's side after tick {}",
            game.tick
        );
    }
    assert_eq!(shown.is_some(), seen.is_some(), "a sight test in one and not the other");
    Turn { looked: shown.zip(seen) }
}

#[test]
fn each_half_sees_what_the_full_game_says_and_nothing_more() {
    let mut game = battle();
    let mut duel = Duel::from_sides(game.sides.clone(), keys(), SMALL);
    let mut most = [0usize; 2];
    for t in 0..150 {
        let played = turn(&mut game, &mut duel, |game| if game.tick == 0 { advance(game) } else { Default::default() });
        if let Some((shown, seen)) = played.looked {
            for player in 0..2 {
                assert_eq!(seen[player].records, shown[player].1, "turn {t}: what player {player} could open");
                most[player] = most[player].max(seen[player].records.len());
            }
        }
    }
    assert!(most[0] >= 3 && most[1] >= 3, "the armies did meet: {most:?}");
    let left = |p: usize| game.sides[p].entities().count();
    assert!(left(0) < 6 || left(1) < 6, "and fought");
    assert!(duel.sent.turns > 150 * 2 * 40, "the shots went as messages");
}

/// With sight tested on blocks, a half can open the whole of any block it sees part of, and no more. Returns
/// how many of the records it opened lie outside its true sight.
fn check_blocks(settings: Settings, shown: &[Shown; 2], seen: &[Seen; 2]) -> usize {
    let mut beyond = 0;
    for player in 0..2 {
        let (sight, records) = &shown[player];
        let blocks: BTreeSet<(i32, i32)> = sight.iter().map(|c| settings.block_of(*c)).collect();
        for (cell, record) in records {
            assert_eq!(seen[player].records.get(cell), Some(record), "everything in sight was opened");
        }
        for cell in seen[player].records.keys() {
            assert!(blocks.contains(&settings.block_of(*cell)), "nothing was opened but in a block in sight");
            beyond += !sight.contains(cell) as usize;
        }
    }
    beyond
}

#[test]
fn on_blocks_a_half_can_open_a_little_beyond_its_sight_and_its_game_takes_none_of_it() {
    let settings = Settings { block: 2, sight_room: 160, held_room: 32 };
    let mut game = battle();
    let mut duel = Duel::from_sides(game.sides.clone(), keys(), settings);
    let mut beyond = 0;
    for _ in 0..150 {
        // `turn` checks that each half's side is still the full game's, which takes in only what is in sight.
        let played = turn(&mut game, &mut duel, |game| if game.tick == 0 { advance(game) } else { Default::default() });
        if let Some((shown, seen)) = played.looked {
            beyond += check_blocks(settings, &shown, &seen);
        }
    }
    assert!(beyond > 0, "blocks do show a little beyond the sight, which is their cost");
}

#[test]
#[ignore = "half a minute: a whole game. Run it with `cargo test -p split -- --ignored`"]
fn a_whole_game_between_scripted_players_on_blocks() {
    let settings = Settings { block: 2, sight_room: 256, held_room: 64 };
    let mut game = Game::new(mapgen::named("crossing").unwrap());
    let mut duel = Duel::new(mapgen::named("crossing").unwrap(), keys(), settings);
    let mut bots = [Bot::new(0), Bot::new(2)];
    while !game.over() {
        assert!(game.tick < 6000);
        let played =
            turn(&mut game, &mut duel, |game| [bots[0].orders(&game.sides[0]), bots[1].orders(&game.sides[1])]);
        if let Some((shown, seen)) = played.looked {
            check_blocks(settings, &shown, &seen);
        }
    }
    assert!(duel.over() && game.winner().is_some());
}

#[test]
fn a_message_is_the_same_length_whatever_is_in_it() {
    // An empty match and a battle: the asks are as long as each other, and so are the answers.
    let quiet = Game::new(Map::open(34, 20, [Cell::new(1, 1), Cell::new(30, 16)]));
    let mut lengths = Vec::new();
    for game in [quiet, battle()] {
        let [first, second] = game.sides;
        let mut halves = [Half::from_side(first, MASTERS[0], SMALL), Half::from_side(second, MASTERS[1], SMALL)];
        let ask = halves[0].start_turn(None).unwrap().unwrap();
        halves[1].start_turn(None).unwrap();
        let answer = halves[1].answer(&ask).unwrap();
        lengths.push((ask.len(), answer.len()));
    }
    assert_eq!(lengths[0], lengths[1]);
    let packet = SMALL.payload_len() + psi::PACKET_OVERHEAD;
    assert_eq!(lengths[0], (8 + 512 * 32, 10 + 64 * (32 + packet) + 2 + 512 * 32));
}

#[test]
fn the_same_keys_send_the_same_bytes_and_other_keys_play_the_same_game() {
    let play = |keys: [Keys; 2]| {
        let mut game = battle();
        let mut duel = Duel::from_sides(game.sides.clone(), keys, SMALL);
        for _ in 0..40 {
            turn(&mut game, &mut duel, |game| if game.tick == 0 { advance(game) } else { Default::default() });
        }
        (duel.fingerprint(), duel.seats[0].side().encode(), duel.sent)
    };
    let first = play(keys());
    assert_eq!(first, play(keys()), "nothing in a half is left to chance");
    let other = play([Keys::from_phrase("third"), Keys::from_phrase("fourth")]);
    assert_ne!(first.0, other.0, "other keys, other bytes");
    assert_eq!((first.1, first.2), (other.1, other.2), "the same game, and as many bytes");
}

/// The battle played until the two armies see each other, then the next sight turn begun: both halves with
/// their asks made, and the asks.
fn at_a_sight_test() -> ([Half; 2], [Vec<u8>; 2]) {
    let mut game = battle();
    let [first, second] = game.sides.clone();
    let mut halves = [Half::from_side(first, MASTERS[0], SMALL), Half::from_side(second, MASTERS[1], SMALL)];
    let mut last = [Vec::new(), Vec::new()];
    for t in 0..40 {
        let orders = if t == 0 { advance(&game) } else { Default::default() };
        let mut asks = Vec::new();
        for player in 0..2 {
            let before = (t > 0).then(|| last[1 - player].as_slice());
            asks.push(halves[player].start_turn(before).unwrap());
        }
        let [first, second] = [asks.remove(0), asks.remove(0)];
        if let (Some(first), Some(second)) = (first, second) {
            if t == 38 {
                assert!(game.sides[0].known_units().len() >= 2, "in each other's sight by now");
                return (halves, [first, second]);
            }
            let answers = [halves[1].answer(&first).unwrap(), halves[0].answer(&second).unwrap()];
            halves[0].see(&answers[0]).unwrap();
            halves[1].see(&answers[1]).unwrap();
        }
        for player in 0..2 {
            let ticks = vec![orders[player].clone(), Vec::new()];
            last[player] = halves[player].end_turn(&ticks).unwrap();
        }
        game.step([&orders[0], &orders[1]]);
        game.step([&[], &[]]);
    }
    unreachable!()
}

#[test]
fn a_packet_that_was_changed_on_the_way_is_refused() {
    let ([mut asker, mut answerer], [ask, _]) = at_a_sight_test();
    let answer = answerer.answer(&ask).unwrap();
    let Message::Answer { turn, player, mut sealed, transformed } = Message::decode(&answer).unwrap() else { panic!() };
    for s in &mut sealed {
        s.packet[20] ^= 1;
    }
    let changed = Message::Answer { turn, player, sealed, transformed }.encode();
    assert!(matches!(asker.see(&changed), Err(Error::Exchange(psi::Error::BadPacket(_)))));
}

#[test]
fn a_message_that_is_not_the_one_due_is_refused() {
    let ([mut first, mut second], [ask, other_ask]) = at_a_sight_test();
    let wrong = |result: Result<Vec<u8>, Error>| matches!(result, Err(Error::Message(_)));

    assert!(wrong(first.answer(&ask)), "its own ask");
    let Message::Ask { turn, player, blinded } = Message::decode(&ask).unwrap() else { panic!() };
    let late = Message::Ask { turn: turn - 2, player, blinded: blinded.clone() }.encode();
    assert!(wrong(second.answer(&late)), "an ask from an earlier turn");
    let short = Message::Ask { turn, player, blinded: blinded[..100].to_vec() }.encode();
    assert!(wrong(second.answer(&short)), "an ask of another size");
    assert!(wrong(second.answer(&ask[..ask.len() - 1])), "an ask cut short");
    assert!(wrong(second.end_turn(&[Vec::new(), Vec::new()])), "ending the turn before the sight test is done");

    let answer = second.answer(&ask).unwrap();
    assert!(wrong(second.answer(&ask)), "the same ask twice");
    assert!(matches!(first.see(&ask), Err(Error::Message(_))), "an ask where an answer is due");
    assert!(first.see(&answer).is_ok());
    assert!(matches!(first.see(&answer), Err(Error::Message(_))), "the same answer twice");
    first.answer(&other_ask).unwrap();
    let ended = first.end_turn(&[Vec::new(), Vec::new()]).unwrap();
    assert!(matches!(first.start_turn(None), Err(Error::Message(_))), "a turn begun without the other's last");
    assert!(matches!(first.start_turn(Some(&ended)), Err(Error::Message(_))), "its own turn message");
}

#[test]
fn a_match_with_too_little_room_stops_and_says_so() {
    let game = battle();
    let tight = Settings { block: 1, sight_room: 64, held_room: 64 };
    let [first, _] = game.sides;
    let mut half = Half::from_side(first, MASTERS[0], tight);
    assert!(matches!(half.start_turn(None), Err(Error::NoRoom { room: 64, .. })));
}
