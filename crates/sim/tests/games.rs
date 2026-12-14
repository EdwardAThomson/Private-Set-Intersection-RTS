//! Whole games between the two scripted players.

use sim::bot::Bot;
use sim::game::Game;
use sim::mapgen;

const LONGEST: u32 = 20_000;

/// A game on a named map between two styles of scripted player, to its end, checked as it goes.
fn play(name: &str, styles: [u32; 2]) -> Game {
    let mut game = Game::new(mapgen::named(name).unwrap());
    let mut bots = [Bot::new(styles[0]), Bot::new(styles[1])];
    while !game.over() && game.tick < LONGEST {
        let orders = [bots[0].orders(&game.sides[0]), bots[1].orders(&game.sides[1])];
        game.step([&orders[0], &orders[1]]);
        if game.tick.is_multiple_of(25) {
            check(&game);
        }
    }
    game
}

/// What must hold at every moment of any game.
fn check(game: &Game) {
    for side in &game.sides {
        assert!(side.money >= 0, "money is never owed");
        for e in side.entities() {
            let stats = e.kind.stats();
            assert!(e.hp > 0 && e.hp <= stats.hp, "{:?} with {} hit points", e.kind, e.hp);
            for tile in e.tiles() {
                assert!(game.map.inside(tile));
                assert!(e.kind.is_building() || game.map.passable(tile), "{:?} on {:?}", e.kind, tile);
            }
        }
        for ghost in side.ghosts() {
            assert!(ghost.kind.is_building(), "only buildings are remembered");
        }
    }
}

#[test]
fn a_game_on_every_map_is_played_to_a_win() {
    for (name, _, _) in mapgen::MAPS {
        // (Styles 0 and 1 on "wide" lose their last buildings on the same turn, which is nobody's win.)
        let game = play(name, [0, 2]);
        assert!(game.winner().is_some(), "{name}: no winner by tick {}", game.tick);
        assert!(game.tick > 600, "{name}: over at tick {}, before anything could be built", game.tick);
    }
}

#[test]
fn the_same_game_played_twice_is_the_same_game() {
    let first = play("crossing", [0, 1]);
    let second = play("crossing", [0, 1]);
    assert_eq!((first.tick, first.hash()), (second.tick, second.hash()));
    assert_eq!(first.sides[0].encode(), second.sides[0].encode());
    assert_ne!(first.hash(), play("crossing", [1, 0]).hash(), "and another game is another");
}

#[test]
fn neither_seat_is_the_better_one() {
    for (name, _, _) in mapgen::MAPS {
        let one = play(name, [0, 1]);
        let other = play(name, [1, 0]);
        assert_eq!(one.tick, other.tick, "{name}: the same game with the seats changed ends at the same tick");
        assert_eq!(one.winner(), other.winner().map(|w| 1 - w), "{name}: and the same style wins it");
        let count = |g: &Game, p: usize| g.sides[p].entities().count();
        assert_eq!((count(&one, 0), count(&one, 1)), (count(&other, 1), count(&other, 0)));
    }
}

#[test]
fn what_is_out_of_sight_changes_nothing_a_side_holds() {
    // The same opening twice; in the second the other player sits idle. Until the two meet, the first player's
    // whole state is the same byte for byte: nothing of the other side's doings reaches it.
    let map = mapgen::named("wide").unwrap();
    let mut busy = Game::new(map.clone());
    let mut idle = Game::new(map);
    let mut bots = [Bot::new(0), Bot::new(0), Bot::new(1)];
    for _ in 0..400 {
        let mine = bots[0].orders(&busy.sides[0]);
        assert_eq!(mine, bots[1].orders(&idle.sides[0]));
        let theirs = bots[2].orders(&busy.sides[1]);
        busy.step([&mine, &theirs]);
        idle.step([&mine, &[]]);
        assert_eq!(busy.sides[0].encode(), idle.sides[0].encode(), "tick {}", busy.tick);
    }
    assert_ne!(busy.sides[1].encode(), idle.sides[1].encode(), "though the other side did do something");
    assert!(busy.sides[1].entities().count() > idle.sides[1].entities().count());
}

#[test]
fn a_side_comes_back_from_its_bytes_and_bytes_that_are_no_side_are_refused() {
    let game = play("crossing", [0, 2]);
    let mut midway = Game::new(mapgen::named("quarry").unwrap());
    let mut bots = [Bot::new(1), Bot::new(3)];
    for _ in 0..900 {
        let orders = [bots[0].orders(&midway.sides[0]), bots[1].orders(&midway.sides[1])];
        midway.step([&orders[0], &orders[1]]);
    }
    for side in game.sides.iter().chain(&midway.sides) {
        let bytes = side.encode();
        let back = sim::side::Side::decode(side.map_arc(), &bytes).expect("its own bytes");
        assert_eq!(&back, side);
        assert_eq!(back.encode(), bytes);
        // Cut short, grown, on another map, or with a count that cannot be: no side, and no great memory taken.
        assert!(sim::side::Side::decode(side.map_arc(), &bytes[..bytes.len() - 1]).is_none());
        assert!(sim::side::Side::decode(side.map_arc(), &[&bytes[..], &[0]].concat()).is_none());
        assert!(sim::side::Side::decode(mapgen::named("wide").unwrap().into(), &bytes).is_none());
        let mut many = bytes.clone();
        many[32..40].copy_from_slice(&i64::MAX.to_le_bytes());
        assert!(sim::side::Side::decode(side.map_arc(), &many).is_none());
        let mut off = bytes.clone();
        off[56..64].copy_from_slice(&5000i64.to_le_bytes());
        assert!(sim::side::Side::decode(side.map_arc(), &off).is_none(), "a thing off the map");
    }
}
