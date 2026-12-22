//! Two machines on this one: a match over a real connection, and what happens when the other end misbehaves.

use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use net::frame::{self, Kind};
use net::{random_keys, Match, Setup, Stop};
use sim::bot::Bot;
use sim::mapgen;
use sim::side::Order;
use sim::TICKS_PER_TURN;
use split::audit::Verdict;
use split::{Duel, Keys, Seat, Settings};

fn setup(limit: u64) -> Setup {
    Setup { map: mapgen::named("crossing").unwrap(), settings: Settings::BLOCKS, limit: Duration::from_millis(limit) }
}

/// A connection between two ends on this machine.
fn pair() -> (TcpStream, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let joined = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    (listener.accept().unwrap().0, joined)
}

fn orders(bot: &mut Bot, seat: &Match) -> Vec<Vec<Order>> {
    let mut given = vec![bot.orders(seat.side())];
    given.resize(TICKS_PER_TURN as usize, Vec::new());
    given
}

/// Plays `turns` turns at one end with a scripted player, then shows its key and audits.
fn play(mut seat: Match, style: u32, turns: u32) -> (Match, Verdict) {
    let mut bot = Bot::new(style);
    for _ in 0..turns {
        let given = orders(&mut bot, &seat);
        seat.turn(&given).unwrap();
    }
    let verdict = seat.finish().unwrap();
    (seat, verdict)
}

#[test]
fn two_machines_play_the_match_two_seats_in_one_program_play_and_each_audits_it() {
    let keys = [Keys::from_phrase("host"), Keys::from_phrase("joiner")];
    let (hosting, joining) = pair();
    let host = std::thread::spawn(move || play(Match::host(hosting, setup(20_000), keys[0]).unwrap(), 0, 14));
    let (joiner, joiner_verdict) = play(Match::join(joining, keys[1]).unwrap(), 2, 14);
    let (host, host_verdict) = host.join().unwrap();

    assert_eq!(joiner.setup(), &setup(20_000), "the joiner plays what the host offered");
    assert_eq!((host.player(), joiner.player()), (0, 1));
    assert_eq!(host_verdict, Verdict::Honest { turns: 14, lost: [false, false] });
    assert_eq!(joiner_verdict, host_verdict);
    assert_eq!(host.transcript(), joiner.transcript(), "both machines keep the same record");
    assert_eq!(host.shown(), Some(&joiner.reveal()));
    assert!(host.sent() > 10_000 && joiner.sent() > 10_000);
    assert!(host.work > Duration::ZERO);

    // The same match with no connection: the same bytes, signature for signature.
    let mut duel = Duel::new(mapgen::named("crossing").unwrap(), keys, Settings::BLOCKS);
    let mut bots = [Bot::new(0), Bot::new(2)];
    for _ in 0..14 {
        let given = [0, 1].map(|player| {
            let mut given = vec![bots[player].orders(duel.seats[player].side())];
            given.resize(TICKS_PER_TURN as usize, Vec::new());
            given
        });
        duel.turn([&given[0], &given[1]]).unwrap();
    }
    assert_eq!(duel.transcript(), host.transcript());
    assert_eq!(duel.seats[1].side(), joiner.side());
}

/// The other end of a connection, speaking for itself: it greets as an honest joiner would, and then does as
/// the test says.
fn stranger(stream: &mut TcpStream) -> Seat {
    let (kind, bytes) = frame::read(stream).unwrap();
    assert_eq!(kind, Kind::Setup);
    let offered = Setup::decode(&bytes).unwrap();
    let mut seat = Seat::new(offered.map.into(), 1, Keys::from_phrase("stranger"), offered.settings);
    frame::write(stream, Kind::Hello, seat.hello()).unwrap();
    let (kind, hello) = frame::read(stream).unwrap();
    assert_eq!(kind, Kind::Hello);
    seat.meet(&hello).unwrap();
    seat
}

fn rest() -> Vec<Vec<Order>> {
    vec![Vec::new(); TICKS_PER_TURN as usize]
}

#[test]
fn a_player_who_stops_answering_is_waited_for_no_longer_than_the_limit() {
    let (hosting, mut joining) = pair();
    let other = std::thread::spawn(move || {
        let seat = stranger(&mut joining);
        // Holds the connection open and says nothing more.
        std::thread::sleep(Duration::from_millis(2000));
        drop((seat, joining));
    });
    let mut host = Match::host(hosting, setup(1000), random_keys()).unwrap();
    let started = Instant::now();
    assert!(matches!(host.turn(&rest()), Err(Stop::Silent)));
    let waited = started.elapsed();
    assert!(waited >= Duration::from_millis(1000) && waited < Duration::from_millis(1900), "{waited:?}");
    other.join().unwrap();
}

#[test]
fn a_player_who_leaves_is_known_at_once() {
    let (hosting, mut joining) = pair();
    let other = std::thread::spawn(move || drop(stranger(&mut joining)));
    let mut host = Match::host(hosting, setup(20_000), random_keys()).unwrap();
    other.join().unwrap();
    let started = Instant::now();
    assert!(matches!(host.turn(&rest()), Err(Stop::Gone(_))));
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_message_the_other_player_did_not_sign_or_of_the_wrong_kind_stops_the_match() {
    // An ask with a byte changed after it was signed.
    let (hosting, mut joining) = pair();
    let other = std::thread::spawn(move || {
        let mut seat = stranger(&mut joining);
        let mut ask = seat.start_turn(None).unwrap().expect("the first turn is a sight turn");
        ask[9] ^= 1;
        frame::write(&mut joining, Kind::Ask, &ask).unwrap();
        let _ = frame::read(&mut joining);
    });
    let mut host = Match::host(hosting, setup(20_000), random_keys()).unwrap();
    assert!(matches!(host.turn(&rest()), Err(Stop::Match(split::Error::Signature))));
    drop(host);
    other.join().unwrap();

    // A turn message where the ask was due.
    let (hosting, mut joining) = pair();
    let other = std::thread::spawn(move || {
        stranger(&mut joining);
        frame::write(&mut joining, Kind::Turn, b"early").unwrap();
        let _ = frame::read(&mut joining);
    });
    let mut host = Match::host(hosting, setup(20_000), random_keys()).unwrap();
    assert!(matches!(host.turn(&rest()), Err(Stop::Wrong(_))));
    drop(host);
    other.join().unwrap();
}

#[test]
fn a_joiner_refuses_a_setup_that_is_no_match_of_this_game() {
    for ms in [999, 600_001] {
        assert!(Setup::decode(&setup(ms).encode()).is_err());
        let (host, _peer) = pair();
        assert!(matches!(Match::host(host, setup(ms), random_keys()), Err(Stop::Wrong(_))));
    }
    for ms in [1_000, 600_000] {
        assert_eq!(Setup::decode(&setup(ms).encode()).unwrap(), setup(ms));
    }
    let good = setup(5_000).encode();
    assert_eq!(Setup::decode(&good).unwrap(), setup(5_000));
    assert!(matches!(Setup::decode(&good[..good.len() - 1]), Err(Stop::Wrong(_))), "cut short");
    assert!(matches!(Setup::decode(b"something else"), Err(Stop::Wrong(_))));
    let mut settings = good.clone();
    settings[17..21].copy_from_slice(&0u32.to_le_bytes());
    assert!(matches!(Setup::decode(&settings), Err(Stop::Wrong(_))), "blocks of no size");
    let mut limit = good.clone();
    limit[29..33].copy_from_slice(&1u32.to_le_bytes());
    assert!(matches!(Setup::decode(&limit), Err(Stop::Wrong(_))), "a limit of a thousandth of a second");

    // And a host that offers one is left.
    let (mut hosting, joining) = pair();
    frame::write(&mut hosting, Kind::Setup, &settings).unwrap();
    assert!(matches!(Match::join(joining, random_keys()), Err(Stop::Wrong(_))));

    // Two players who greet for different maps do not begin.
    let (hosting, mut joining) = pair();
    let other = std::thread::spawn(move || {
        let _ = frame::read(&mut joining).unwrap();
        let seat = Seat::new(mapgen::named("quarry").unwrap().into(), 1, random_keys(), Settings::BLOCKS);
        frame::write(&mut joining, Kind::Hello, seat.hello()).unwrap();
        let _ = frame::read(&mut joining);
    });
    assert!(matches!(Match::host(hosting, setup(5_000), random_keys()), Err(Stop::Match(split::Error::Hello(_)))));
    other.join().unwrap();
}

#[test]
fn keys_from_the_machine_are_new_each_time() {
    let (one, two) = (random_keys(), random_keys());
    assert!(one.master != two.master && one.signing != two.signing && one.master != one.signing);
    assert_ne!(one.master, [0u8; 32]);
}

#[test]
fn a_watcher_is_shown_one_side_as_it_stands_and_the_match_does_not_wait_for_it() {
    use net::{Watchers, Watching};
    let mut game = sim::game::Game::new(mapgen::named("crossing").unwrap());
    let mut watchers = Watchers::listen("127.0.0.1:0", &setup(5_000)).unwrap();
    watchers.show(&game.sides[0], 0);
    assert_eq!(watchers.count(), 0, "no one yet, and no wait");

    // The door opens when the player next shows its side, as it does every turn.
    let arriving = TcpStream::connect(watchers.address().unwrap()).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    watchers.show(&game.sides[0], 99);
    let mut watching = Watching::join(arriving).unwrap();
    assert_eq!(watching.setup, setup(5_000));
    assert_eq!(watching.next(Duration::from_secs(5)).unwrap(), (game.sides[0].clone(), 99));
    let mut bots = [Bot::new(0), Bot::new(2)];
    for turn in 0..40u8 {
        let orders = [bots[0].orders(&game.sides[0]), bots[1].orders(&game.sides[1])];
        game.step([&orders[0], &orders[1]]);
        watchers.show(&game.sides[0], turn);
        let (side, state) = watching.next(Duration::from_secs(5)).unwrap();
        assert_eq!((&side, state), (&game.sides[0], turn));
    }
    assert_eq!(watchers.count(), 1);

    // A watcher that leaves is let go, and one that sends rubbish is not read.
    drop(watching);
    let mut rude = TcpStream::connect(watchers.address().unwrap()).unwrap();
    frame::write(&mut rude, Kind::Ask, b"orders for your units").unwrap();
    std::thread::sleep(Duration::from_millis(100));
    for _ in 0..3 {
        watchers.show(&game.sides[0], 0);
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(watchers.count(), 1, "the one that left is gone; the rude one is still only shown things");

    // A view that is no side stops the watching.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let joining = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let mut player = listener.accept().unwrap().0;
    frame::write(&mut player, Kind::Setup, &setup(5_000).encode()).unwrap();
    frame::write(&mut player, Kind::View, &[0, 1, 2, 3]).unwrap();
    let mut watching = Watching::join(joining).unwrap();
    assert!(matches!(watching.next(Duration::from_secs(5)), Err(Stop::Wrong(_))));
}

#[test]
fn a_key_file_keeps_a_player_s_name_and_nothing_else_from_match_to_match() {
    let path = std::env::temp_dir().join(format!("psi-rts-key-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let first = net::lasting_keys(&path).unwrap();
    let second = net::lasting_keys(&path).unwrap();
    assert_eq!(first.public(), second.public(), "the same name");
    assert!(first.master != second.master, "and a new master key for each match");
    assert_eq!(std::fs::read(&path).unwrap(), first.signing);
    std::fs::write(&path, b"short").unwrap();
    assert!(net::lasting_keys(&path).is_err(), "not a key file");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_player_that_does_not_read_cannot_hold_up_a_write_forever() {
    let (hosting, joining) = pair();
    hosting.set_write_timeout(Some(Duration::from_millis(150))).unwrap();
    let mut line = net::Line::new(hosting).unwrap();
    // Release a blocked writer even if the timeout regresses.
    let (done, wait) = std::sync::mpsc::channel();
    let other = std::thread::spawn(move || {
        let _ = wait.recv_timeout(Duration::from_secs(4));
        drop(joining);
    });
    let frame = vec![0; frame::LIMIT];
    let result = (0..64).try_for_each(|_| line.send(Kind::View, &frame));
    let _ = done.send(());
    other.join().unwrap();
    assert!(matches!(result, Err(Stop::Silent)), "{result:?}");
}

#[test]
fn an_ask_and_answer_share_the_turn_limit() {
    let (hosting, mut joining) = pair();
    let other = std::thread::spawn(move || {
        let mut seat = stranger(&mut joining);
        let ask = seat.start_turn(None).unwrap().unwrap();
        let (_, theirs) = frame::read(&mut joining).unwrap();
        // Each delay fits on its own. Together they exceed the turn's deadline.
        let pause = Duration::from_millis(600);
        std::thread::sleep(pause);
        frame::write(&mut joining, Kind::Ask, &ask).unwrap();
        let answer = seat.answer(&theirs).unwrap();
        let (_, theirs) = frame::read(&mut joining).unwrap();
        seat.see(&theirs).unwrap();
        std::thread::sleep(pause);
        let _ = frame::write(&mut joining, Kind::Answer, &answer);
        let _ = frame::write(&mut joining, Kind::Turn, &seat.end_turn(&rest()).unwrap());
    });
    let mut host = Match::host(hosting, setup(1_000), random_keys()).unwrap();
    let result = host.turn(&rest());
    drop(host);
    other.join().unwrap();
    assert!(matches!(result, Err(Stop::Silent)), "{result:?}");
}
