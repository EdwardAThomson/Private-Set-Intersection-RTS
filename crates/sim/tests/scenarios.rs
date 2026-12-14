//! The rules, one scene at a time.

use sim::game::{shown, Game};
use sim::kinds::{Kind, HARVESTER_LOAD, ORE_PER_TILE, REVEAL_TICKS, START_MONEY};
use sim::map::Map;
use sim::side::{Order, Shot};
use sim::Cell;

/// Open ground, 40 by 20, the headquarters at (1,1) and (35,15).
fn open() -> Game {
    Game::new(Map::open(40, 20, [Cell::new(1, 1), Cell::new(35, 15)]))
}

/// Open ground with two field tiles at (12,6) and (13,6).
fn with_field() -> Game {
    let mut map = Map::open(30, 14, [Cell::new(1, 1), Cell::new(24, 9)]);
    map.set(Cell::new(12, 6), sim::map::Terrain::Field);
    map.set(Cell::new(13, 6), sim::map::Terrain::Field);
    Game::new(map)
}

fn run(game: &mut Game, ticks: u32) {
    for _ in 0..ticks {
        game.step([&[], &[]]);
    }
}

/// One tick in which a player gives an order.
fn order(game: &mut Game, player: usize, order: Order) {
    let orders = [order];
    if player == 0 {
        game.step([&orders, &[]]);
    } else {
        game.step([&[], &orders]);
    }
}

fn count(game: &Game, player: usize, kind: Kind) -> usize {
    game.sides[player].entities().filter(|e| e.kind == kind).count()
}

fn hp(game: &Game, player: usize, id: u32) -> Option<i32> {
    game.sides[player].entity(id).map(|e| e.hp)
}

#[test]
fn a_building_goes_on_open_ground_in_sight_near_another() {
    let game = with_field();
    let side = &game.sides[0];
    assert!(side.can_place(Kind::Power, Cell::new(5, 1)));
    assert!(side.can_place(Kind::Power, Cell::new(6, 1)), "three tiles from the headquarters");
    assert!(!side.can_place(Kind::Power, Cell::new(7, 1)), "four tiles from the headquarters");
    assert!(!side.can_place(Kind::Power, Cell::new(2, 2)), "on the headquarters");
    assert!(!side.can_place(Kind::Power, Cell::new(-1, 1)), "off the map");
    assert!(!side.can_place(Kind::Power, Cell::new(20, 5)), "out of sight");
    assert!(!side.can_place(Kind::Tank, Cell::new(5, 1)), "not a building");

    // On a field, though it is in sight and in reach of a building.
    let mut game = with_field();
    game.sides[0].spawn(Kind::Power, Cell::new(10, 4));
    game.look();
    assert!(game.sides[0].can_place(Kind::Power, Cell::new(10, 7)));
    assert!(!game.sides[0].can_place(Kind::Power, Cell::new(12, 6)));
    assert!(!game.sides[0].can_place(Kind::Power, Cell::new(11, 5)), "its corner is on the field");
}

#[test]
fn building_costs_money_takes_time_and_a_refinery_brings_a_harvester_that_earns() {
    let mut game = with_field();
    order(&mut game, 0, Order::Build { kind: Kind::Power, at: Cell::new(5, 1) });
    assert_eq!(game.sides[0].money, START_MONEY - 300);
    run(&mut game, 98);
    assert_eq!(count(&game, 0, Kind::Power), 0, "not before its hundred ticks");
    run(&mut game, 2);
    assert_eq!(count(&game, 0, Kind::Power), 1);

    order(&mut game, 0, Order::Build { kind: Kind::Refinery, at: Cell::new(5, 4) });
    run(&mut game, 150);
    assert_eq!((count(&game, 0, Kind::Refinery), count(&game, 0, Kind::Harvester)), (1, 1));
    let before = game.sides[0].money;
    assert_eq!(before, START_MONEY - 900);

    run(&mut game, 400);
    let earned = game.sides[0].money - before;
    assert!(earned >= 2 * HARVESTER_LOAD, "a few loads in forty seconds, and {earned} came in");
    assert_eq!(earned % HARVESTER_LOAD, 0, "whole loads");
    let left: i32 = [Cell::new(12, 6), Cell::new(13, 6)].iter().map(|c| game.sides[0].ore_left(*c)).sum();
    let aboard: i32 = game.sides[0].entities().map(|e| e.load).sum();
    assert_eq!(2 * ORE_PER_TILE - left, earned + aboard, "what left the field is in the bank or aboard");
}

#[test]
fn an_order_that_cannot_be_met_does_nothing() {
    let mut game = open();
    let barracks = game.sides[0].spawn(Kind::Barracks, Cell::new(6, 1));
    let before = game.sides[0].hash();
    for bad in [
        Order::Build { kind: Kind::Power, at: Cell::new(20, 10) },
        Order::Build { kind: Kind::Tank, at: Cell::new(5, 5) },
        Order::Build { kind: Kind::Hq, at: Cell::new(5, 5) },
        Order::Train { at: barracks, kind: Kind::Tank },
        Order::Train { at: 99, kind: Kind::Infantry },
        Order::Move { units: vec![barracks, 99], to: Cell::new(9, 9) },
        Order::Cancel { at: barracks },
    ] {
        let mut tried = game.clone();
        order(&mut tried, 0, bad.clone());
        let mut plain = game.clone();
        run(&mut plain, 1);
        assert_eq!(tried.sides[0].hash(), plain.sides[0].hash(), "{bad:?} changed something");
    }
    assert_eq!(game.sides[0].hash(), before);

    // Money that is not there is not spent, and a cancelled job gives its money back.
    game.sides[0].money = 120;
    order(&mut game, 0, Order::Train { at: barracks, kind: Kind::Infantry });
    order(&mut game, 0, Order::Train { at: barracks, kind: Kind::Infantry });
    assert_eq!((game.sides[0].money, game.sides[0].entity(barracks).unwrap().queue.len()), (20, 1));
    order(&mut game, 0, Order::Cancel { at: barracks });
    assert_eq!((game.sides[0].money, game.sides[0].entity(barracks).unwrap().queue.len()), (120, 0));
}

#[test]
fn short_of_power_the_work_goes_at_half_speed() {
    let trained_by = |factory_too: bool| {
        let mut game = open();
        let barracks = game.sides[0].spawn(Kind::Barracks, Cell::new(6, 1));
        if factory_too {
            game.sides[0].spawn(Kind::Factory, Cell::new(6, 5));
        }
        order(&mut game, 0, Order::Train { at: barracks, kind: Kind::Infantry });
        let mut ticks = 1;
        while count(&game, 0, Kind::Infantry) == 0 {
            run(&mut game, 1);
            ticks += 1;
            assert!(ticks < 500);
        }
        ticks
    };
    // The headquarters gives 20 and a barracks needs 20; a factory needs 40 more.
    assert_eq!(trained_by(false), 50);
    assert!(matches!(trained_by(true), 99 | 100), "every other tick is lost");
}

#[test]
fn units_go_round_what_is_in_the_way_and_never_share_a_tile() {
    let map = Map::parse(
        "....................
         .A........#.........
         ..........#.........
         ..........#.........
         ..........#.........
         ..........#.........
         ..........#.........
         ....................
         ................B...
         ....................
         ....................",
    )
    .unwrap();
    let mut game = Game::new(map);
    let units: Vec<u32> = (0..4).map(|i| game.sides[0].spawn(Kind::Infantry, Cell::new(6, 2 + i))).collect();
    order(&mut game, 0, Order::Move { units: units.clone(), to: Cell::new(14, 4) });
    for _ in 0..200 {
        run(&mut game, 1);
        let mut tiles: Vec<Cell> = units.iter().map(|id| game.sides[0].entity(*id).unwrap().cell).collect();
        assert!(tiles.iter().all(|t| game.map.passable(*t)));
        tiles.sort();
        tiles.dedup();
        assert_eq!(tiles.len(), 4, "two units on one tile");
    }
    for id in &units {
        let cell = game.sides[0].entity(*id).unwrap().cell;
        assert!(cell.x > 10 && cell.steps(Cell::new(14, 4)) <= 2, "{cell:?} is beyond the wall, by the goal");
    }
}

#[test]
fn a_shot_lands_at_the_start_of_the_next_turn() {
    let mut game = open();
    let tank = game.sides[0].spawn(Kind::Tank, Cell::new(20, 10));
    let soldier = game.sides[1].spawn(Kind::Infantry, Cell::new(23, 10));
    run(&mut game, 1);
    assert_eq!(hp(&game, 1, soldier), Some(50), "fired on the first tick, still in the air");
    run(&mut game, 1);
    assert_eq!(hp(&game, 1, soldier), Some(50));
    run(&mut game, 1);
    assert_eq!(hp(&game, 1, soldier), Some(40), "ten to light armour");
    assert_eq!(hp(&game, 0, tank), Some(297), "and three back to heavy armour");

    run(&mut game, 100);
    assert_eq!(hp(&game, 1, soldier), None, "five shots, fifteen ticks apart");
    assert!(game.sides[0].known_units().is_empty(), "and the tank's side has seen it go");
}

#[test]
fn a_shot_at_a_unit_misses_if_it_has_moved_on() {
    let mut game = open();
    let near = game.sides[1].spawn(Kind::Infantry, Cell::new(21, 10));
    let far = game.sides[1].spawn(Kind::Infantry, Cell::new(22, 10));
    let shot = |target| Shot {
        shooter: 7,
        kind: Kind::Tank,
        from: Cell::new(17, 10),
        at: Cell::new(20, 10),
        target: Some(target),
    };
    game.sides[1].begin_turn(&[shot(near), shot(far), shot(99)]);
    assert_eq!(hp(&game, 1, near), Some(40), "a tile from where it was aimed at: hit");
    assert_eq!(hp(&game, 1, far), Some(50), "two tiles: missed");
}

#[test]
fn a_burst_hits_everything_near_it() {
    let mut game = open();
    let on = game.sides[1].spawn(Kind::Infantry, Cell::new(20, 10));
    let beside = game.sides[1].spawn(Kind::Tank, Cell::new(21, 10));
    let corner = game.sides[1].spawn(Kind::Infantry, Cell::new(21, 11));
    let clear = game.sides[1].spawn(Kind::Infantry, Cell::new(22, 10));
    let building = game.sides[1].spawn(Kind::Power, Cell::new(18, 11));
    let shell =
        Shot { shooter: 7, kind: Kind::Artillery, from: Cell::new(12, 10), at: Cell::new(20, 10), target: None };
    game.sides[1].begin_turn(&[shell]);
    assert_eq!(hp(&game, 1, on), Some(20));
    assert_eq!(hp(&game, 1, beside), Some(275));
    assert_eq!(hp(&game, 1, corner), Some(20), "a corner away is inside a burst of one tile");
    assert_eq!(hp(&game, 1, clear), Some(50), "two tiles away is outside it");
    assert_eq!(hp(&game, 1, building), Some(360), "its nearest tile is beside the burst");
}

#[test]
fn only_what_is_in_sight_is_known_and_units_are_forgotten_when_they_leave() {
    let mut game = open();
    game.sides[0].spawn(Kind::Infantry, Cell::new(15, 10));
    let walker = game.sides[1].spawn(Kind::Harvester, Cell::new(25, 10));
    run(&mut game, 4);
    assert!(game.sides[0].known_units().is_empty(), "ten tiles off, and a soldier sees four");

    order(&mut game, 1, Order::Move { units: vec![walker], to: Cell::new(18, 10) });
    run(&mut game, 60);
    let known = game.sides[0].known_units();
    assert_eq!(known.len(), 1);
    assert_eq!((known[0].id, known[0].kind, known[0].cell), (walker, Kind::Harvester, Cell::new(18, 10)));

    order(&mut game, 1, Order::Move { units: vec![walker], to: Cell::new(30, 10) });
    run(&mut game, 80);
    assert!(game.sides[0].known_units().is_empty(), "gone from sight, gone from what is known");
    assert!(game.sides[0].explored(Cell::new(18, 10)) && !game.sides[0].explored(Cell::new(30, 10)));
}

#[test]
fn a_building_is_remembered_until_its_place_is_seen_empty() {
    let mut game = open();
    let plant = game.sides[1].spawn(Kind::Power, Cell::new(20, 10));
    let scout = game.sides[0].spawn(Kind::Scout, Cell::new(16, 10));
    run(&mut game, 1);
    assert_eq!(game.sides[0].ghosts().map(|g| g.id).collect::<Vec<_>>(), vec![plant]);

    // The scout leaves; the building is destroyed behind its back; it is remembered all the same.
    order(&mut game, 0, Order::Move { units: vec![scout], to: Cell::new(5, 10) });
    run(&mut game, 40);
    let shell = Shot { shooter: 7, kind: Kind::Artillery, from: Cell::new(9, 9), at: Cell::new(20, 10), target: None };
    game.sides[1].begin_turn(&[shell; 10]);
    assert_eq!(hp(&game, 1, plant), None);
    run(&mut game, 8);
    assert_eq!(game.sides[0].ghosts().count(), 1, "nobody has looked");
    assert!(!game.sides[0].visible(Cell::new(20, 10)));

    order(&mut game, 0, Order::Move { units: vec![scout], to: Cell::new(16, 10) });
    run(&mut game, 40);
    assert_eq!(game.sides[0].ghosts().count(), 0, "seen to be gone");
}

#[test]
fn a_remembered_building_can_be_shelled_and_the_gunner_learns_nothing_of_it() {
    let mut game = open();
    let plant = game.sides[1].spawn(Kind::Power, Cell::new(30, 5));
    let scout = game.sides[0].spawn(Kind::Scout, Cell::new(25, 5));
    let gun = game.sides[0].spawn(Kind::Artillery, Cell::new(23, 6));
    run(&mut game, 1);
    order(&mut game, 0, Order::Move { units: vec![scout], to: Cell::new(10, 5) });
    run(&mut game, 100);

    assert!(!game.sides[0].visible(Cell::new(30, 5)));
    assert!(hp(&game, 1, plant).unwrap() <= 400 - 2 * 40, "shelled while nobody of the gunner's side could see it");
    let ghost = game.sides[0].ghosts().next().unwrap();
    assert_eq!(ghost.id, plant);
    assert!(ghost.hp > hp(&game, 1, plant).unwrap(), "remembered as it was last seen, not as it is now");
    // Firing gave the gun away to the side it fired at.
    assert!(game.sides[1].known_units().iter().any(|s| s.id == gun && s.cell == Cell::new(23, 6)));
}

#[test]
fn a_shooter_given_away_is_forgotten_after_a_while() {
    let mut game = open();
    let shell =
        Shot { shooter: 7, kind: Kind::Artillery, from: Cell::new(12, 10), at: Cell::new(20, 10), target: None };
    game.sides[1].begin_turn(&[shell]);
    assert_eq!(game.sides[1].known_units().len(), 1);
    run(&mut game, REVEAL_TICKS);
    assert_eq!(game.sides[1].known_units().len(), 1);
    run(&mut game, 1);
    assert!(game.sides[1].known_units().is_empty());
}

#[test]
fn ore_one_side_has_taken_is_learned_by_the_other_when_it_looks() {
    let mut game = with_field();
    let field = Cell::new(12, 6);
    game.sides[0].spawn(Kind::Refinery, Cell::new(8, 4));
    let harvester = game.sides[0].spawn(Kind::Harvester, Cell::new(11, 6));
    let scout = game.sides[1].spawn(Kind::Scout, Cell::new(24, 6));
    order(&mut game, 0, Order::Harvest { units: vec![harvester] });
    run(&mut game, 30);
    let left = game.sides[0].ore_left(field);
    assert!(left < ORE_PER_TILE);
    assert_eq!(game.sides[1].ore_left(field), ORE_PER_TILE, "the other side has not looked, and thinks it full");

    order(&mut game, 1, Order::Move { units: vec![scout], to: Cell::new(17, 6) });
    run(&mut game, 30);
    assert!(game.sides[1].visible(field));
    let (mine, theirs) = (game.sides[0].ore_left(field), game.sides[1].ore_left(field));
    assert!(theirs < ORE_PER_TILE && (theirs - mine).abs() <= 20, "as of its last look: {theirs} against {mine}");
}

#[test]
fn a_side_shows_only_what_stands_in_the_other_sides_sight() {
    let mut game = open();
    game.sides[0].spawn(Kind::Infantry, Cell::new(15, 10));
    let seen = game.sides[1].spawn(Kind::Tank, Cell::new(17, 10));
    let unseen = game.sides[1].spawn(Kind::Tank, Cell::new(25, 10));
    let (sight, records) = shown(&game.sides[0], &game.sides[1]);
    assert!(records.keys().all(|cell| sight.contains(cell)));
    let ids: Vec<u32> = records.values().filter_map(|r| r.unit.map(|u| u.0)).collect();
    assert_eq!(ids, vec![seen]);
    assert!(!ids.contains(&unseen));
    // Its headquarters, far off, is not among them either.
    assert!(records.values().all(|r| r.building.is_none()));
}

#[test]
fn the_side_with_no_building_left_has_lost() {
    let mut game = open();
    for i in 0..3 {
        game.sides[0].spawn(Kind::Tank, Cell::new(31 + i, 13));
    }
    assert_eq!(game.winner(), None);
    let mut ticks = 0;
    while !game.over() {
        run(&mut game, 1);
        ticks += 1;
        assert!(ticks < 1000);
    }
    assert_eq!(game.winner(), Some(0));
    assert!(game.sides[1].defeated() && !game.sides[0].defeated());
}
