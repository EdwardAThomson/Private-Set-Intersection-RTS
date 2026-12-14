//! Two scripted players play a whole game as two halves, and the cost is counted.
//!
//! ```text
//! cargo run --release -p split --bin split-play -- [map] [tiles|blocks] [style of player 0] [style of player 1]
//!     [--save DIRECTORY] [--cheat peek|hide|decoy|phantom|shrug|mint|deny] [--at TURN] [--match NAME]
//! ```
//!
//! In an honest game the full game is played alongside with the same orders, and every turn each half's side
//! must be the full game's side byte for byte, or the run stops. `--cheat` makes the second player's a hacked
//! client from turn `--at` (100 if not given); the first player's machine cannot tell. `--save` writes the
//! record of the match and what each player shows afterwards, for `audit` to read and for `judge report` to
//! hand to a judge. The two players' names are the same every time; `--match` gives them master keys of that
//! match's own, as two real machines have, so that a judge sees one match and another as two.

use std::time::{Duration, Instant};

use sim::bot::Bot;
use sim::game::Game;
use sim::mapgen;
use sim::TICKS_PER_TURN;
use split::{Duel, Hack, Keys, Settings, CHEATS};

fn fail(why: &str) -> ! {
    eprintln!("{why}");
    std::process::exit(2);
}

fn main() {
    let mut plain: Vec<String> = Vec::new();
    let (mut save, mut cheat, mut at, mut of) = (None, None, 100u32, None::<String>);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| fail("an option is missing what it is set to"));
        match arg.as_str() {
            "--save" => save = Some(value()),
            "--cheat" => cheat = Some(value()),
            "--match" => of = Some(value()),
            "--at" => at = value().parse().unwrap_or_else(|_| fail("--at takes the number of a turn")),
            _ => plain.push(arg),
        }
    }
    let name = plain.first().map_or("crossing", String::as_str);
    let settings = match plain.get(1).map_or("tiles", String::as_str) {
        "tiles" => Settings::TILES,
        "blocks" => Settings::BLOCKS,
        other => fail(&format!("sight is tested on tiles or blocks, not {other}")),
    };
    let style = |i: usize| plain.get(i).and_then(|a| a.parse().ok()).unwrap_or(i as u32 - 2);
    let Some(map) = mapgen::named(name) else {
        let names: Vec<&str> = mapgen::MAPS.iter().map(|m| m.0).collect();
        fail(&format!("no map {name}; the maps are {}", names.join(", ")));
    };

    // The hacked client the second player turns to, if any.
    let hack = |duel: &Duel| -> Hack {
        match cheat.as_deref() {
            Some(name) => Hack::named(name, duel.seats[1].side())
                .unwrap_or_else(|| fail(&format!("no cheat called {name}; the cheats are {}", CHEATS.join(", ")))),
            None => Hack::default(),
        }
    };
    hack(&Duel::new(map.clone(), [Keys::from_phrase("a"), Keys::from_phrase("b")], settings));

    let mut game = Game::new(map.clone());
    let keys = ["first player", "second player"].map(|player| {
        let keys = Keys::from_phrase(player);
        match &of {
            Some(of) => Keys { master: Keys::from_phrase(&format!("{player}, match {of}")).master, ..keys },
            None => keys,
        }
    });
    let mut duel = Duel::new(map, keys, settings);
    let mut bots = [Bot::new(style(2)), Bot::new(style(3))];
    let (mut tests, mut spent, mut worst) = (0u32, Duration::ZERO, Duration::ZERO);
    while !duel.over() && duel.turn_number() < 30_000 {
        if cheat.is_some() && duel.turn_number() == at {
            let hack = hack(&duel);
            duel.seats[1].half_mut().hack(hack);
        }
        // Each scripted player sees only its own half's side.
        let mut given = [Vec::new(), Vec::new()];
        for _ in 0..TICKS_PER_TURN {
            let orders = [bots[0].orders(&game.sides[0]), bots[1].orders(&game.sides[1])];
            game.step([&orders[0], &orders[1]]);
            let [first, second] = orders;
            given[0].push(first);
            given[1].push(second);
        }
        let start = Instant::now();
        let looked = match duel.turn([&given[0], &given[1]]) {
            Ok(seen) => seen.is_some(),
            Err(error) => {
                println!("turn {}: the match stopped: {error}", duel.turn_number());
                break;
            }
        };
        if looked {
            // Both halves' work was done here, one after the other; a machine does half of it.
            let one = start.elapsed() / 2;
            tests += 1;
            spent += one;
            worst = worst.max(one);
        }
        if cheat.is_some() {
            // From here the full game is only a stand-in for the two players' own screens.
            for player in 0..2 {
                game.sides[player] = duel.seats[player].side().clone();
            }
            continue;
        }
        for player in 0..2 {
            if duel.seats[player].side().encode() != game.sides[player].encode() {
                eprintln!("tick {}: player {player}'s half is not the full game's side", game.tick);
                std::process::exit(1);
            }
        }
    }

    let ticks = duel.turn_number() * TICKS_PER_TURN;
    let seconds = ticks as f64 / 10.0;
    let sent = duel.sent;
    println!(
        "{name}, sight on {}: room for {} seen and {} held",
        if settings.block == 1 { "tiles".to_string() } else { format!("{0} by {0} blocks", settings.block) },
        settings.sight_room,
        settings.held_room
    );
    let lost = [duel.seats[0].half().lost(), duel.seats[1].half().lost()];
    match lost {
        [false, true] => println!("player 0 wins at tick {ticks} ({seconds:.0} s of play)"),
        [true, false] => println!("player 1 wins at tick {ticks} ({seconds:.0} s of play)"),
        _ => println!("no winner at tick {ticks} ({seconds:.0} s of play)"),
    }
    match &cheat {
        Some(cheat) => println!("player 1 cheated from turn {at}: {cheat}"),
        None => println!("every turn, each half's side was the full game's side byte for byte"),
    }
    println!(
        "{tests} sight tests; each machine's work for one: {:.1} ms on average, {:.1} ms at worst",
        spent.as_secs_f64() * 1000.0 / tests.max(1) as f64,
        worst.as_secs_f64() * 1000.0
    );
    println!(
        "sent by each machine: {:.1} kB a second ({} kB asks, {} kB answers, {} kB turn messages in all, both machines)",
        sent.bytes() as f64 / 2.0 / 1000.0 / seconds.max(0.1),
        sent.asks / 1000,
        sent.answers / 1000,
        sent.turns / 1000
    );

    if let Some(directory) = save {
        let write = |file: &str, bytes: Vec<u8>| {
            let path = std::path::Path::new(&directory).join(file);
            if let Err(error) = std::fs::create_dir_all(&directory).and_then(|()| std::fs::write(&path, &bytes)) {
                fail(&format!("{}: {error}", path.display()));
            }
            println!("wrote {} ({} kB)", path.display(), bytes.len().div_ceil(1000));
        };
        write("transcript.bin", duel.transcript().encode());
        let [first, second] = duel.reveals();
        write("reveal0.bin", first.encode());
        write("reveal1.bin", second.encode());
        // The same under each player's signature: what a judge is handed (`judge report`).
        let [first, second] = duel.shown();
        write("shown0.bin", first.encode());
        write("shown1.bin", second.encode());
    }
}
