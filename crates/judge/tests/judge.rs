//! The judge: what it rules on what it is handed, what it refuses, and the same over a connection.

use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use judge::{Judge, Row, Ruling};
use sim::bot::Bot;
use sim::game::Game;
use sim::kinds::Kind;
use sim::map::Map;
use sim::mapgen;
use sim::side::{Order, Side};
use sim::{Cell, TICKS_PER_TURN};
use split::audit::{audit_from, Report, Sent};
use split::{Duel, Hack, Keys, Settings};

const SMALL: Settings = Settings { block: 1, sight_room: 512, held_room: 64 };

fn keys() -> [Keys; 2] {
    [Keys::from_phrase("first"), Keys::from_phrase("second")]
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

/// A match from the siege of at most `turns` turns, in which the second player turns to a client hacked to
/// look at tiles out of its sight at turn `peek`.
fn played(turns: u32, peek: Option<u32>) -> Duel {
    let mut duel = Duel::from_sides(siege(), keys(), SMALL);
    for turn in 0..turns {
        if peek == Some(turn) {
            let hack = Hack { peek: vec![Cell::new(2, 2)], ..Hack::default() };
            duel.seats[1].half_mut().hack(hack);
        }
        duel.turn([&[Vec::new(), Vec::new()], &[Vec::new(), Vec::new()]]).unwrap();
        if duel.over() {
            break;
        }
    }
    duel
}

/// A judge of matches that begin from the siege, which gives a player a minute to show its key.
fn judge() -> Judge {
    Judge::with(60, Box::new(|record, reveals| audit_from(siege(), record, reveals)))
}

/// What one player's machine hands in: the record and that player's key and orders.
fn from(duel: &Duel, player: usize) -> Report {
    Report { transcript: duel.transcript(), shown: vec![duel.shown()[player].clone()] }
}

fn names() -> [[u8; 32]; 2] {
    keys().map(|keys| keys.public())
}

#[test]
fn both_machines_report_an_honest_match_and_the_table_has_the_result() {
    let duel = played(60, None);
    assert!(duel.over(), "the siege is over well within 60 turns");
    let mut judge = judge();

    let (id, ruling) = judge.take(from(&duel, 0), 0).unwrap();
    assert_eq!(ruling, Ruling::Waiting { shown: [true, false] }, "one key is not enough to audit with");
    assert!(judge.table().is_empty() && judge.news().is_empty());
    let (again, ruling) = judge.take(from(&duel, 1), 5).unwrap();
    let turns = duel.turn_number();
    assert_eq!((again, ruling), (id, Ruling::Won { winner: 0, turns }));
    assert_eq!(judge.ruling(&id), Some(ruling));

    let table = judge.table();
    assert_eq!(table[&names()[0]], Row { won: 1, ..Row::default() });
    assert_eq!(table[&names()[1]], Row { lost: 1, ..Row::default() });
    // Told again, by anyone, the judge says the same and counts nothing twice.
    assert_eq!(judge.take(duel.report(), 9).unwrap().1, ruling);
    assert_eq!(judge.table(), table);

    // The judge's file: one line, and another judge takes the table up from it.
    let news = judge.news();
    assert_eq!(news.len(), 1);
    assert!(news[0].ends_with(&format!(" won 0 {turns}")), "{}", news[0]);
    let mut next = Judge::new(60);
    assert_eq!(next.restore(&(news.join("\n") + "\nnot a line\n")), 1);
    assert_eq!(next.table(), table);
    assert!(judge.standings().lines().nth(1).unwrap().starts_with(&judge::hex(&names()[0])), "the winner is first");
}

#[test]
fn a_cheat_is_on_the_cheat_s_line_whoever_hands_the_match_in() {
    let duel = played(12, Some(6));
    for report in [duel.report(), Report { shown: duel.shown().into_iter().rev().collect(), ..duel.report() }] {
        let mut judge = judge();
        let (_, ruling) = judge.take(report, 0).unwrap();
        assert_eq!(ruling, Ruling::Fraud { player: 1, turn: 6, message: Sent::Ask });
        let table = judge.table();
        assert_eq!(table[&names()[1]], Row { fraud: 1, ..Row::default() });
        assert_eq!(table[&names()[0]], Row { won: 1, ..Row::default() });
        assert!(judge.standings().lines().last().unwrap().starts_with(&judge::hex(&names()[1])), "the cheat is last");
    }
}

#[test]
fn a_player_who_does_not_show_its_key_is_named_once_the_wait_is_over() {
    let duel = played(8, None);
    let mut judge = judge();
    let (id, _) = judge.take(from(&duel, 0), 100).unwrap();
    judge.tick(159);
    assert_eq!(judge.ruling(&id), Some(Ruling::Waiting { shown: [true, false] }));
    judge.tick(160);
    assert_eq!(judge.ruling(&id), Some(Ruling::NoShow { player: 1 }));
    assert_eq!(judge.table()[&names()[1]], Row { no_show: 1, ..Row::default() });
    assert_eq!(judge.table()[&names()[0]], Row { unanswered: 1, ..Row::default() });

    // The key turns up after all: the match is audited, and the ruling replaced.
    let (_, ruling) = judge.take(from(&duel, 1), 500).unwrap();
    assert_eq!(ruling, Ruling::Unfinished { turns: 8 });
    assert_eq!(judge.table()[&names()[1]], Row { unfinished: 1, ..Row::default() });
    let news = judge.news();
    assert_eq!(news.len(), 2, "both rulings are in the file, the later one last");
    let mut next = Judge::new(60);
    next.restore(&(news.join("\n") + "\n"));
    assert_eq!(next.table(), judge.table());

    // A record that nobody shows a key for is let go.
    let other = Duel::from_sides(siege(), [Keys::from_phrase("third"), Keys::from_phrase("fourth")], SMALL);
    let (id, ruling) = judge.take(Report { transcript: other.transcript(), shown: Vec::new() }, 500).unwrap();
    assert_eq!(ruling, Ruling::Waiting { shown: [false, false] });
    judge.tick(560);
    assert_eq!(judge.ruling(&id), None);
}

#[test]
fn a_loser_cannot_cut_the_record_short() {
    let duel = played(60, None);
    let turns = duel.turn_number();
    let mut short = duel.report();
    short.transcript.entries.truncate(short.transcript.entries.len() - 8);

    // The loser's machine is first, with a record that stops before the end, and both keys.
    let mut judge = judge();
    let (_, ruling) = judge.take(short.clone(), 0).unwrap();
    assert!(matches!(ruling, Ruling::Unfinished { .. }), "{ruling:?}");
    assert_eq!(judge.take(from(&duel, 0), 1).unwrap().1, Ruling::Won { winner: 0, turns });
    assert_eq!(judge.table()[&names()[0]], Row { won: 1, ..Row::default() });
    // Or it is second: the ruling stands.
    let mut judge = self::judge();
    assert_eq!(judge.take(duel.report(), 0).unwrap().1, Ruling::Won { winner: 0, turns });
    assert_eq!(judge.take(short, 1).unwrap().1, Ruling::Won { winner: 0, turns });
}

#[test]
fn a_player_cannot_be_framed_by_what_the_other_hands_in() {
    let duel = played(8, None);
    let mut judge = judge();
    let id = duel.transcript().id();

    // The first player's own turn message of turn 1, put where its message of turn 0 was.
    let mut moved = duel.report();
    moved.transcript.entries[4] = moved.transcript.entries[6];
    assert!(judge.take(moved, 0).is_err());
    // The second player's key with other orders than it played.
    let mut forged = duel.report();
    forged.shown[1].reveal.orders[3].push(Order::Stop { units: vec![1] });
    assert!(judge.take(forged, 0).is_err());
    // What a player showed after another match.
    let other = Duel::from_sides(siege(), [keys()[0], Keys::from_phrase("third")], SMALL);
    assert!(judge.take(Report { transcript: other.transcript(), shown: vec![duel.shown()[0].clone()] }, 0).is_err());
    // A record that says it was played on another map.
    let mut elsewhere = duel.report();
    elsewhere.transcript.map = mapgen::named("crossing").unwrap();
    assert!(judge.take(elsewhere, 0).is_err());

    assert_eq!(judge.ruling(&id), None, "nothing refused is held");
    assert!(judge.table().is_empty() && judge.news().is_empty());
    assert_eq!(judge.take(duel.report(), 0).unwrap().1, Ruling::Unfinished { turns: 8 });
}

#[test]
fn a_ruling_comes_back_from_its_line() {
    for ruling in [
        Ruling::Waiting { shown: [false, true] },
        Ruling::Won { winner: 1, turns: 412 },
        Ruling::Drawn { turns: 9 },
        Ruling::Unfinished { turns: 0 },
        Ruling::Fraud { player: 0, turn: 77, message: Sent::Turn },
        Ruling::WrongKey { player: 1 },
        Ruling::NoShow { player: 0 },
        Ruling::Void,
    ] {
        assert_eq!(Ruling::parse(&ruling.line()), Some(ruling));
        assert!(!ruling.to_string().is_empty());
    }
    for line in ["", "won", "won 2 5", "fraud 1 6 3", "noshow x", "void 1", "waiting 1 2"] {
        assert_eq!(Ruling::parse(line), None, "{line}");
    }
}

#[test]
fn retrying_a_settled_match_after_a_log_failure_keeps_the_result_once() {
    let duel = played(60, None);
    let report = duel.report();
    let expected = Ruling::Won { winner: 0, turns: duel.turn_number() };
    let directory = std::env::temp_dir().join(format!("psi-rts-judge-retry-{}", std::process::id()));
    let keep = directory.join("results.txt");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let serving = Arc::new(Mutex::new(judge()));
    let file = keep.clone();
    std::thread::spawn(move || judge::serve(listener, serving, Some(file)));
    let submit = || judge::report(&address, &report, Duration::from_secs(120));

    // The first append fails because the directory is missing. The ruling is already settled in memory.
    let reason = "ruling log unavailable, retry later";
    assert_eq!(submit().unwrap(), Err(reason.to_string()));
    assert_eq!(judge::table(&address).unwrap_err().to_string(), reason);
    std::fs::create_dir(&directory).unwrap();
    // An interrupted earlier append must not swallow the next ruling.
    let torn = format!("{} {} {} won 0 11", "01".repeat(32), "02".repeat(32), "03".repeat(32));
    let mut fresh = Judge::new(60);
    assert_eq!(fresh.restore(&torn), 1);
    assert!(fresh.table().is_empty());
    std::fs::write(&keep, format!("\n{torn}")).unwrap();
    assert_eq!(submit().unwrap(), Ok(expected));
    assert_eq!(submit().unwrap(), Ok(expected));

    let kept = std::fs::read_to_string(&keep).unwrap();
    let mut restored = Judge::new(60);
    assert_eq!(restored.restore(&kept), 0);
    assert!(kept.starts_with('\n') && !kept.contains(&torn));
    assert_eq!(restored.ruling(&report.transcript.id()), Some(expected));
    assert_eq!(restored.table()[&names()[0]].won, 1);
    assert_eq!(kept.lines().count(), 2);
    std::fs::remove_file(keep).unwrap();
    std::fs::remove_dir(directory).unwrap();
}

#[test]
fn a_judge_on_a_port_audits_a_match_from_the_usual_start_and_keeps_its_file() {
    // A real match on a real map, from the start, as two machines would play it.
    let mut duel = Duel::new(mapgen::named("crossing").unwrap(), keys(), Settings::BLOCKS);
    let mut bots = [Bot::new(0), Bot::new(2)];
    for _ in 0..8 {
        let orders = [0, 1].map(|player| {
            let mut given = vec![bots[player].orders(duel.seats[player].side())];
            given.resize(TICKS_PER_TURN as usize, Vec::new());
            given
        });
        duel.turn([&orders[0], &orders[1]]).unwrap();
    }

    let keep = std::env::temp_dir().join(format!("psi-rts-judge-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&keep);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let judge = Arc::new(Mutex::new(Judge::new(60)));
    let (serving, file) = (Arc::clone(&judge), keep.clone());
    std::thread::spawn(move || judge::serve(listener, serving, Some(file)));
    let limit = Duration::from_secs(120);

    assert_eq!(judge::report(&address, &from(&duel, 1), limit).unwrap(), Ok(Ruling::Waiting { shown: [false, true] }));
    assert_eq!(judge::report(&address, &from(&duel, 0), limit).unwrap(), Ok(Ruling::Unfinished { turns: 8 }));
    let table = judge::table(&address).unwrap();
    assert!(table.contains(&judge::hex(&names()[0])) && table.contains(&judge::hex(&names()[1])), "{table}");
    let kept = std::fs::read_to_string(&keep).unwrap();
    assert!(kept.trim_end().ends_with(" unfinished 8") && kept.lines().count() == 1, "{kept}");

    // A stranger's report that is not sound is refused, with the reason; other bytes get no answer at all.
    let mut moved = duel.report();
    moved.transcript.entries.swap(0, 1);
    assert!(matches!(judge::report(&address, &moved, limit).unwrap(), Err(why) if why.contains("not signed")));
    let mut stream = std::net::TcpStream::connect(&address).unwrap();
    net::frame::write(&mut stream, net::frame::Kind::Report, b"psi-rts report v1\nnot one").unwrap();
    let (_, answer) = net::frame::read(&mut stream).unwrap();
    assert!(answer.starts_with(b"refused\n"));
    let mut stream = std::net::TcpStream::connect(&address).unwrap();
    net::frame::write(&mut stream, net::frame::Kind::Turn, b"a turn").unwrap();
    assert!(net::frame::read(&mut stream).is_err());
    assert_eq!(std::fs::read_to_string(&keep).unwrap(), kept, "and none of it is in the file");
    let _ = std::fs::remove_file(&keep);
}

#[test]
fn two_machines_each_report_their_match_and_one_that_walks_away_is_named() {
    let setup = || net::Setup {
        map: mapgen::named("crossing").unwrap(),
        settings: Settings::BLOCKS,
        limit: Duration::from_secs(20),
    };
    let pair = || {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let joined = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        (listener.accept().unwrap().0, joined)
    };
    let turns = |seat: &mut net::Match| {
        for _ in 0..4 {
            seat.turn(&vec![Vec::new(); TICKS_PER_TURN as usize]).unwrap();
        }
    };

    // Both stay to the end and show their keys: either machine's report is the whole match.
    let (hosting, joining) = pair();
    let host = std::thread::spawn(move || {
        let mut seat = net::Match::host(hosting, setup(), net::random_keys()).unwrap();
        turns(&mut seat);
        seat.finish().unwrap();
        seat
    });
    let mut joiner = net::Match::join(joining, net::random_keys()).unwrap();
    turns(&mut joiner);
    joiner.finish().unwrap();
    let host = host.join().unwrap();
    let mut judge = Judge::new(60);
    assert_eq!(judge.take(joiner.report(), 0).unwrap().1, Ruling::Unfinished { turns: 4 });
    assert_eq!(judge.take(host.report(), 1).unwrap().1, Ruling::Unfinished { turns: 4 });
    assert_eq!(judge.table()[&host.name()], Row { unfinished: 1, ..Row::default() });

    // The joiner walks away without showing its key: the host reports alone.
    let (hosting, joining) = pair();
    let host = std::thread::spawn(move || {
        let mut seat = net::Match::host(hosting, setup(), net::random_keys()).unwrap();
        turns(&mut seat);
        assert!(seat.finish().is_err());
        seat
    });
    let mut joiner = net::Match::join(joining, net::random_keys()).unwrap();
    turns(&mut joiner);
    let gone = joiner.name();
    drop(joiner);
    let host = host.join().unwrap();
    assert_eq!(judge.take(host.report(), 100).unwrap().1, Ruling::Waiting { shown: [true, false] });
    judge.tick(160);
    assert_eq!(judge.table()[&gone], Row { no_show: 1, ..Row::default() });
}
