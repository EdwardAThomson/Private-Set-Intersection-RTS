//! Two scripted players play a whole game, with a line of the score every so often.
//!
//! ```text
//! cargo run --release -p sim --bin play -- [map] [style of player 0] [style of player 1]
//! ```

use sim::bot::Bot;
use sim::game::Game;
use sim::kinds::Kind;
use sim::mapgen;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let name = args.first().map_or("crossing", String::as_str);
    let style = |i: usize| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(i as u32);
    let Some(map) = mapgen::named(name) else {
        let names: Vec<&str> = mapgen::MAPS.iter().map(|m| m.0).collect();
        eprintln!("no map {name}; the maps are {}", names.join(", "));
        std::process::exit(2);
    };
    if args.iter().any(|a| a == "--map") {
        print!("{}", map.text());
        return;
    }
    let mut game = Game::new(map);
    let mut bots = [Bot::new(style(1)), Bot::new(style(2))];
    // The most tiles a side saw at once, and the most it had something on: the sizes a sight test must hold.
    let mut most = [0usize; 2];
    while !game.over() && game.tick < 60_000 {
        let orders = [bots[0].orders(&game.sides[0]), bots[1].orders(&game.sides[1])];
        game.step([&orders[0], &orders[1]]);
        if game.tick.is_multiple_of(4) {
            for side in &game.sides {
                most = [most[0].max(side.sight().len()), most[1].max(side.records().len())];
            }
        }
        if game.tick.is_multiple_of(1500) {
            let line: Vec<String> = game
                .sides
                .iter()
                .map(|s| {
                    let count = |f: fn(Kind) -> bool| s.entities().filter(|e| f(e.kind)).count();
                    format!(
                        "money {:>5} buildings {:>2} units {:>2} ghosts {:>2}",
                        s.money,
                        count(|k| k.is_building()),
                        count(|k| !k.is_building()),
                        s.ghosts().count()
                    )
                })
                .collect();
            println!("tick {:>6}  {}  |  {}  hash {:016x}", game.tick, line[0], line[1], game.hash());
        }
    }
    for side in &game.sides {
        let kinds: Vec<String> = sim::kinds::ALL
            .iter()
            .map(|k| (k, side.entities().filter(|e| e.kind == *k).count()))
            .filter(|(_, n)| *n > 0)
            .map(|(k, n)| format!("{n} {k:?}"))
            .collect();
        println!("player {} ends with money {}: {}", side.player, side.money, kinds.join(", "));
    }
    println!("most tiles in a side's sight {}, most tiles with something of a side's on {}", most[0], most[1]);
    match game.winner() {
        Some(player) => println!("player {player} wins at tick {} hash {:016x}", game.tick, game.hash()),
        None => println!("no winner at tick {} hash {:016x}", game.tick, game.hash()),
    }
}
