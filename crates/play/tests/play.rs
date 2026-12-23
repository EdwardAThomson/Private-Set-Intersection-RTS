//! The clicks and the picture, with no window.

use play::canvas::Canvas;
use play::look::{self, Info, Motion};
use play::score::{Costs, Outcome};
#[cfg(feature = "window")]
use play::table::Table;
use play::ui::{Input, Key, Ui, TILE};
use sim::game::Game;
use sim::kinds::Kind;
use sim::map::{Map, Terrain};
#[cfg(feature = "window")]
use sim::mapgen;
use sim::side::{Order, Side};
use sim::Cell;
#[cfg(feature = "window")]
use split::audit::{audit, Verdict};
use split::Settings;

const ENEMY: u32 = 0xe0483c;

/// The first player's side of a small scene: a tank, a soldier and a harvester by its headquarters, a field, and
/// in the tank's sight an enemy tank and an enemy power plant. Returns the side and the ids of its three units
/// and of the two enemy things.
fn scene() -> (Side, [u32; 3], [u32; 2]) {
    let mut map = Map::open(40, 30, [Cell::new(1, 1), Cell::new(35, 25)]);
    map.set(Cell::new(6, 10), Terrain::Field);
    let mut game = Game::new(map);
    let tank = game.sides[0].spawn(Kind::Tank, Cell::new(8, 6));
    let soldier = game.sides[0].spawn(Kind::Infantry, Cell::new(9, 7));
    let harvester = game.sides[0].spawn(Kind::Harvester, Cell::new(9, 9));
    let enemy = game.sides[1].spawn(Kind::Harvester, Cell::new(11, 6));
    let plant = game.sides[1].spawn(Kind::Power, Cell::new(12, 8));
    game.look();
    (game.sides[0].clone(), [tank, soldier, harvester], [enemy, plant])
}

fn middle(cell: Cell) -> Input {
    Input::Mouse(cell.x * TILE + TILE / 2, cell.y * TILE + TILE / 2)
}

/// The mouse to a tile, and a click of the left button there.
fn click(ui: &mut Ui, side: &Side, cell: Cell) -> Vec<Order> {
    ui.input(middle(cell), side);
    ui.input(Input::LeftDown, side);
    ui.input(Input::LeftUp, side)
}

fn right(ui: &mut Ui, side: &Side, cell: Cell) -> Vec<Order> {
    ui.input(middle(cell), side);
    ui.input(Input::RightDown, side)
}

#[test]
fn a_click_selects_and_a_box_selects_every_unit_in_it() {
    let (side, [tank, soldier, harvester], _) = scene();
    let mut ui = Ui::new((1280, 800), &side);
    assert_eq!(ui.camera, (0, 0), "the headquarters is in the corner, and the view stays on the map");

    assert!(click(&mut ui, &side, Cell::new(8, 6)).is_empty());
    assert_eq!(ui.selected, vec![tank]);
    click(&mut ui, &side, Cell::new(2, 2));
    assert_eq!(ui.selected.len(), 1, "the headquarters");
    assert_eq!(side.entity(ui.selected[0]).unwrap().kind, Kind::Hq);
    click(&mut ui, &side, Cell::new(20, 20));
    assert!(ui.selected.is_empty(), "a click on nothing");

    ui.input(Input::Mouse(7 * TILE, 5 * TILE), &side);
    ui.input(Input::LeftDown, &side);
    ui.input(Input::Mouse(11 * TILE, 11 * TILE), &side);
    assert!(ui.drag.is_some());
    ui.input(Input::LeftUp, &side);
    assert_eq!(ui.selected, vec![tank, soldier, harvester], "units only, not the enemy's and not buildings");

    ui.input(Input::Key(Key::Cancel, true), &side);
    assert!(ui.selected.is_empty());
}

#[test]
fn a_right_click_moves_attacks_or_harvests_by_what_is_under_it() {
    let (side, [tank, soldier, harvester], [enemy, plant]) = scene();
    let mut ui = Ui::new((1280, 800), &side);
    assert!(right(&mut ui, &side, Cell::new(15, 15)).is_empty(), "nothing selected, nothing ordered");

    ui.selected = vec![tank, soldier, harvester];
    let all = vec![tank, soldier, harvester];
    assert_eq!(
        right(&mut ui, &side, Cell::new(15, 15)),
        vec![Order::Move { units: all.clone(), to: Cell::new(15, 15) }]
    );
    assert_eq!(right(&mut ui, &side, Cell::new(11, 6)), vec![Order::Attack { units: all.clone(), target: enemy }]);
    assert_eq!(
        right(&mut ui, &side, Cell::new(13, 9)),
        vec![Order::Attack { units: all.clone(), target: plant }],
        "any tile of a building"
    );
    assert_eq!(
        right(&mut ui, &side, Cell::new(6, 10)),
        vec![
            Order::Harvest { units: vec![harvester] },
            Order::Move { units: vec![tank, soldier], to: Cell::new(6, 10) }
        ],
        "on a field the harvester harvests and the rest go there"
    );
    assert_eq!(ui.input(Input::Key(Key::Stop, true), &side), vec![Order::Stop { units: all }]);

    // A building takes no such orders.
    click(&mut ui, &side, Cell::new(2, 2));
    assert!(right(&mut ui, &side, Cell::new(15, 15)).is_empty());
}

#[test]
fn a_button_places_a_building_or_trains_a_unit() {
    let (mut side, _, _) = scene();
    let barracks = side.spawn(Kind::Barracks, Cell::new(5, 1));
    let mut ui = Ui::new((1280, 800), &side);
    let button = |ui: &Ui, kind: Kind| {
        let (r, _) = ui.buttons().into_iter().find(|(_, k)| *k == kind).unwrap();
        Input::Mouse(r.x + 5, r.y + 5)
    };

    // A building: the button, then a click where it is to stand. A place it cannot stand keeps it in hand.
    ui.input(button(&ui, Kind::Power), &side);
    assert!(ui.input(Input::LeftDown, &side).is_empty());
    ui.input(Input::LeftUp, &side);
    assert_eq!(ui.placing, Some(Kind::Power));
    ui.input(middle(Cell::new(25, 20)), &side);
    assert!(ui.input(Input::LeftDown, &side).is_empty(), "out of sight");
    assert_eq!(ui.placing, Some(Kind::Power));
    ui.input(middle(Cell::new(5, 4)), &side);
    assert_eq!(ui.placing_at(Kind::Power), Cell::new(5, 4));
    assert_eq!(ui.input(Input::LeftDown, &side), vec![Order::Build { kind: Kind::Power, at: Cell::new(5, 4) }]);
    assert_eq!(ui.placing, None);

    // The right button puts it down again.
    ui.input(button(&ui, Kind::Factory), &side);
    ui.input(Input::LeftDown, &side);
    assert_eq!(ui.placing, Some(Kind::Factory));
    assert_eq!(
        ui.placing_at(Kind::Factory),
        Cell::new(ui.cell_at(ui.mouse.0, ui.mouse.1).x - 1, ui.cell_at(ui.mouse.0, ui.mouse.1).y - 1)
    );
    assert!(right(&mut ui, &side, Cell::new(5, 4)).is_empty());
    assert_eq!(ui.placing, None);

    // A unit: the button orders it from the building that makes it; one nothing makes yet does nothing.
    ui.input(button(&ui, Kind::Infantry), &side);
    assert_eq!(ui.input(Input::LeftDown, &side), vec![Order::Train { at: barracks, kind: Kind::Infantry }]);
    ui.input(button(&ui, Kind::Tank), &side);
    assert!(ui.input(Input::LeftDown, &side).is_empty(), "no factory");

    // The right button on a unit's button takes the last one back.
    let mut game_side = side.clone();
    game_side.tick(&[Order::Train { at: barracks, kind: Kind::Infantry }]);
    ui.input(button(&ui, Kind::Infantry), &game_side);
    assert_eq!(ui.input(Input::RightDown, &game_side), vec![Order::Cancel { at: barracks }]);
}

#[test]
fn the_small_map_moves_the_view_and_the_keys_scroll_it() {
    let (side, [tank, _, _], _) = scene();
    let mut ui = Ui::new((640, 480), &side);
    let small = ui.minimap();
    ui.input(Input::Mouse(small.x + small.w - 1, small.y + small.h - 1), &side);
    ui.input(Input::LeftDown, &side);
    ui.input(Input::LeftUp, &side);
    let world = ui.world();
    assert_eq!(ui.camera, (40 * TILE - world.w, 30 * TILE - world.h), "the far corner, and no further");

    ui.selected = vec![tank];
    assert_eq!(ui.input(Input::RightDown, &side), vec![Order::Move { units: vec![tank], to: Cell::new(39, 29) }]);

    ui.input(Input::Key(Key::Left, true), &side);
    ui.scroll(side.map(), 30);
    assert_eq!(ui.camera.0, 40 * TILE - world.w - 30);
    ui.input(Input::Key(Key::Left, false), &side);
    ui.scroll(side.map(), 30);
    assert_eq!(ui.camera.0, 40 * TILE - world.w - 30);
    ui.input(Input::Size(4000, 3000), &side);
    assert_eq!(ui.camera, (0, 0), "a window larger than the map shows it from its corner");
}

fn picture(side: &Side, ui: &Ui) -> Canvas {
    let mut canvas = Canvas::new(ui.size.0, ui.size.1);
    let info = Info { costs: Costs::default(), settings: Settings::BLOCKS, outcome: None, note: None, caption: None };
    look::draw(&mut canvas, side, ui, &info, &mut Motion::default(), 0);
    canvas
}

#[test]
fn the_picture_shows_what_the_side_knows_and_black_where_it_knows_nothing() {
    let (side, _, _) = scene();
    let ui = Ui::new((1280, 800), &side);
    let canvas = picture(&side, &ui);
    let at = |cell: Cell| canvas.get(cell.x * TILE + TILE / 2, cell.y * TILE + TILE / 2).unwrap();
    assert_eq!(at(Cell::new(30, 25)), 0, "never seen");
    assert_ne!(at(Cell::new(5, 5)), 0, "in sight");
    let world = ui.world();
    let in_tile = |cell: Cell| {
        (0..TILE * TILE)
            .filter(|i| canvas.get(cell.x * TILE + i % TILE, cell.y * TILE + i / TILE) == Some(ENEMY))
            .count()
    };
    assert!(in_tile(Cell::new(11, 6)) > 20, "the enemy harvester in sight");
    assert_eq!(in_tile(Cell::new(5, 5)), 0);
    let enemy = |canvas: &Canvas| {
        (0..world.h)
            .flat_map(|y| (0..world.w).map(move |x| (x, y)))
            .filter(|(x, y)| canvas.get(*x, *y) == Some(ENEMY))
            .count()
    };
    assert!(enemy(&canvas) > 40, "{}", enemy(&canvas));

    // The same side before it was shown anything: not a dot of the enemy's colour on the map.
    let mut game = Game::new(Map::open(40, 30, [Cell::new(1, 1), Cell::new(35, 25)]));
    game.sides[1].spawn(Kind::Tank, Cell::new(11, 6));
    assert_eq!(enemy(&picture(&game.sides[0], &ui)), 0);
}

#[test]
fn the_picture_is_drawn_at_any_size_and_with_everything_on() {
    let (side, [tank, soldier, _], _) = scene();
    for size in [(1280, 800), (640, 360), (200, 100), (1, 1)] {
        let mut ui = Ui::new(size, &side);
        ui.selected = vec![tank, soldier];
        ui.placing = Some(Kind::Factory);
        ui.drag = Some((3, 3));
        ui.input(Input::Mouse(size.0 / 3, size.1 / 2), &side);
        let mut canvas = Canvas::new(size.0, size.1);
        let mut motion = Motion::default();
        for outcome in [Outcome::Won, Outcome::Stopped("why".to_string())] {
            let info = Info {
                costs: Costs::default(),
                settings: Settings::TILES,
                outcome: Some(&outcome),
                note: Some("AUDITED"),
                caption: Some("REPLAY"),
            };
            look::draw(&mut canvas, &side, &ui, &info, &mut motion, 0);
            look::draw(&mut canvas, &side, &ui, &info, &mut motion, 40);
        }
    }
}

#[cfg(feature = "window")]
#[test]
fn a_match_at_the_table_is_two_halves_and_passes_the_audit() {
    let directory = std::env::temp_dir().join(format!("psi-rts-table-{}", std::process::id()));
    let mut table = Table::new(mapgen::named("crossing").unwrap(), Settings::BLOCKS, 1);
    let hq = table.side().entities().find(|e| e.kind == Kind::Hq).unwrap().cell;
    let at = Cell::new(hq.x + 4, hq.y);
    assert!(table.side().can_place(Kind::Power, at));
    table.turn(vec![Order::Build { kind: Kind::Power, at }]);
    for _ in 0..7 {
        table.turn(Vec::new());
    }
    assert_eq!(table.side().money, sim::kinds::START_MONEY - 300, "the person's order was played");
    assert_eq!(table.side().tick, 16);
    assert_eq!(table.costs.tests, 4);
    assert!(table.costs.mean_ms > 0.0 && table.costs.sent_a_second > 10_000.0);
    assert_eq!(table.outcome(), None);

    table.save(&directory).unwrap();
    let read = |file: &str| std::fs::read(directory.join(file)).unwrap();
    let transcript = split::audit::Transcript::decode(&read("transcript.bin")).unwrap();
    let reveals = ["reveal0.bin", "reveal1.bin"].map(|file| split::audit::Reveal::decode(&read(file)).unwrap());
    assert_eq!(audit(&transcript, &reveals), Verdict::Honest { turns: 8, lost: [false, false] });
    std::fs::remove_dir_all(&directory).unwrap();
}

#[cfg(feature = "window")]
#[test]
fn a_turn_timeout_does_not_award_a_win() {
    let (mut host, _silent_peer) = tables(1_000);
    host.turn(Vec::new());
    assert!(matches!(host.outcome(), Some(play::table::Outcome::Stopped(_))));
}

/// Two tables on this machine with a connection between them.
#[cfg(feature = "window")]
fn tables(limit: u64) -> (Table, Table) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let joining = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let hosting = listener.accept().unwrap().0;
    let setup = net::Setup {
        map: mapgen::named("crossing").unwrap(),
        settings: Settings::BLOCKS,
        limit: std::time::Duration::from_millis(limit),
    };
    let host = std::thread::spawn(move || net::Match::host(hosting, setup, net::random_keys()).unwrap());
    let joiner = net::Match::join(joining, net::random_keys()).unwrap();
    (Table::remote(host.join().unwrap()), Table::remote(joiner))
}

#[cfg(feature = "window")]
#[test]
fn a_table_plays_another_machine_and_stops_with_no_winner_if_it_leaves() {
    let (mut host, mut joiner) = tables(2_000);
    assert_eq!((host.side().player, joiner.side().player), (0, 1));
    assert_eq!(joiner.settings, Settings::BLOCKS, "the joiner takes the host's settings");
    let hq = host.side().entities().find(|e| e.kind == Kind::Hq).unwrap().cell;
    let other = std::thread::spawn(move || {
        for _ in 0..6 {
            joiner.turn(Vec::new());
        }
        assert_eq!(joiner.outcome(), None);
        joiner
    });
    host.turn(vec![Order::Build { kind: Kind::Power, at: Cell::new(hq.x + 4, hq.y) }]);
    for _ in 0..5 {
        host.turn(Vec::new());
    }
    let joiner = other.join().unwrap();
    assert_eq!(host.side().money, sim::kinds::START_MONEY - 300);
    assert_eq!((host.side().tick, joiner.side().tick), (12, 12));
    assert_eq!(host.costs.tests, 3);
    assert!(host.costs.sent_a_second > 10_000.0 && host.costs.mean_ms > 0.0);

    // The other machine goes. The match stops with no winner, since this machine cannot know why it went,
    // and the record so far can still be saved.
    drop(joiner);
    host.turn(Vec::new());
    assert!(matches!(host.outcome(), Some(Outcome::Stopped(_))), "{:?}", host.outcome());
    assert_eq!(play::score::state_of(host.outcome()), 4, "and those watching are not told of a win");
    assert_eq!(host.note(), None, "no audit: the other player showed no key");
    let directory = std::env::temp_dir().join(format!("psi-rts-forfeit-{}", std::process::id()));
    // A stopped match must never borrow a previous opponent's reveal, even if the directory was
    // empty when the match started. The previous save must remain intact.
    let previous = Table::new(mapgen::named("crossing").unwrap(), Settings::BLOCKS, 1);
    previous.save(&directory).unwrap();
    let original = std::fs::read(directory.join("transcript.bin")).unwrap();
    let other = std::fs::read(directory.join("reveal1.bin")).unwrap();
    assert_eq!(host.save(&directory).unwrap_err().kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(std::fs::read(directory.join("transcript.bin")).unwrap(), original);
    assert!(!directory.join("shown0.bin").exists());
    play::replay::Replay::load(&directory).unwrap();
    std::fs::remove_dir_all(&directory).unwrap();

    host.save(&directory).unwrap();
    assert!(directory.join("transcript.bin").exists() && directory.join("reveal0.bin").exists());
    assert!(!directory.join("reveal1.bin").exists());
    assert!(directory.join("shown0.bin").exists() && !directory.join("shown1.bin").exists());
    // Also reject a mixed save produced by an older client.
    std::fs::write(directory.join("reveal1.bin"), other).unwrap();
    assert!(play::replay::Replay::load(&directory).is_err());
    std::fs::remove_dir_all(&directory).unwrap();

    // Told of a judge, the table reports the match to it on its next turn: the record and its own key.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let judge = std::sync::Arc::new(std::sync::Mutex::new(judge::Judge::new(60)));
    let serving = std::sync::Arc::clone(&judge);
    std::thread::spawn(move || judge::serve(listener, serving, None));
    host.judged(&address);
    host.turn(Vec::new());
    assert_eq!(host.note(), Some("THE JUDGE: HELD: WAITING FOR PLAYER 1 TO SHOW ITS KEY"));
    host.turn(Vec::new());
    assert_eq!(judge.lock().unwrap().table().len(), 0, "told once, and nothing is ruled until the wait is over");
}

#[cfg(feature = "window")]
#[test]
fn a_saved_match_is_replayed_with_the_fog_lifted_or_as_either_player_saw_it() {
    use play::replay::{Control, Replay};
    let directory = std::env::temp_dir().join(format!("psi-rts-replay-{}", std::process::id()));
    let mut table = Table::new(mapgen::named("crossing").unwrap(), Settings::BLOCKS, 2);
    let hq = table.side().entities().find(|e| e.kind == Kind::Hq).unwrap().cell;
    table.turn(vec![Order::Build { kind: Kind::Power, at: Cell::new(hq.x + 4, hq.y) }]);
    for _ in 0..29 {
        table.turn(Vec::new());
    }
    table.save(&directory).unwrap();

    let mut replay = Replay::load(&directory).unwrap();
    assert_eq!((replay.turns(), replay.settings), ((0, 30), Settings::BLOCKS));
    while !replay.ended() {
        replay.turn();
    }
    replay.turn();
    assert_eq!(replay.turns(), (30, 30), "it stops at the end of the record");
    assert_eq!(replay.outcome(), None);

    // As the first player saw it: the very side that player's machine held.
    replay.control(Control::Fog);
    assert_eq!(&replay.view(), table.side());
    // With the fog lifted: the same side's own things, and all of the map and of the other player.
    replay.control(Control::Fog);
    let lifted = replay.view();
    assert_eq!(lifted.money, table.side().money);
    assert!((0..48).all(|i| lifted.visible(Cell::new(i, 47 - i))));
    assert_eq!(table.side().ghosts().count(), 0);
    assert!(lifted.ghosts().any(|g| g.kind == Kind::Hq), "the other headquarters, never seen in play");
    // From the other seat.
    replay.control(Control::Seat(1));
    assert_eq!(replay.view().player, 1);
    assert!(replay.view().ghosts().any(|g| g.kind == Kind::Hq), "the first player's headquarters");
    replay.control(Control::Faster);
    replay.control(Control::Pause);
    assert!(replay.caption().contains("PLAYER 2") && replay.caption().contains("PAUSED"));
    picture(&replay.view(), &Ui::new((1280, 800), &replay.view()));

    // Without what a player showed there is nothing to replay.
    std::fs::remove_file(directory.join("reveal1.bin")).unwrap();
    assert!(Replay::load(&directory).is_err());
    std::fs::remove_dir_all(&directory).unwrap();
}

#[cfg(feature = "window")]
#[test]
fn a_partial_save_is_preserved_even_without_a_transcript() {
    let directory = std::env::temp_dir().join(format!("psi-rts-partial-{}", std::process::id()));
    std::fs::create_dir(&directory).unwrap();
    let table = Table::new(mapgen::named("crossing").unwrap(), Settings::BLOCKS, 0);
    for name in ["shown0.bin", "shown1.bin", "reveal0.bin", "reveal1.bin"] {
        let old = directory.join(name);
        std::fs::write(&old, b"old").unwrap();
        assert_eq!(table.save(&directory).unwrap_err().kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&old).unwrap(), b"old");
        assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 1);
        std::fs::remove_file(old).unwrap();
    }
    table.save(&directory).unwrap();
    std::fs::remove_dir_all(&directory).unwrap();
}
