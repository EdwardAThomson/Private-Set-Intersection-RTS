//! The files of real matches that the chain processor's C++ tests read (`chain/tests/data`). They are kept in
//! the repository so that those tests need no Rust; this test fails if they are not what the game makes now.
//! To write them again: `PSI_RTS_WRITE=1 cargo test -p capi --test chain_files`.

use std::path::PathBuf;

use split::audit::{Sent, Shown};
use split::{Duel, Hack, Keys, Settings};

const SMALL: Settings = Settings { block: 1, sight_room: 512, held_room: 64 };
const TURNS: u32 = 8;

/// Eight turns on one of the game's maps, with nothing ordered. The second player's machine mints money at
/// turn 3 if `cheat`.
fn played(keys: [&str; 2], cheat: bool) -> Duel {
    let map = sim::mapgen::named("crossing").unwrap();
    let mut duel = Duel::new(map, keys.map(Keys::from_phrase), SMALL);
    for turn in 0..TURNS {
        if cheat && turn == 3 {
            duel.seats[1].half_mut().hack(Hack { mint: 500, ..Hack::default() });
        }
        duel.turn([&[Vec::new(), Vec::new()], &[Vec::new(), Vec::new()]]).unwrap();
    }
    duel
}

fn files() -> Vec<(&'static str, Vec<u8>)> {
    let honest = played(["first", "second"], false);
    let cheat = played(["first", "second"], true);
    let other = played(["third", "fourth"], false);
    let record = cheat.transcript();
    let entry = |turn: u32| {
        (0..record.entries.len())
            .map(|index| record.claim(index).unwrap())
            .find(|claim| (claim.player, claim.turn, claim.kind) == (1, turn, Sent::Turn))
            .unwrap()
            .encode()
    };
    // The second player signs and shows a master key that is not the one it promised.
    let mut reveals = honest.reveals();
    reveals[1].master[0] ^= 1;
    let signature = honest.seats[1].sign_reveal(&reveals[1].encode()).unwrap();
    let wrong_key = Shown { player: 1, reveal: reveals[1].clone(), signature };

    assert_eq!(honest.transcript().hellos, record.hellos, "the same keys greet the same");
    vec![
        // The greetings of a match, which both the honest game and the cheat's begin with.
        ("hello0", record.hellos[0].clone()),
        ("hello1", record.hellos[1].clone()),
        // The greetings of another match on the same map.
        ("other-hello0", other.transcript().hellos[0].clone()),
        ("other-hello1", other.transcript().hellos[1].clone()),
        // What each player shows after the honest game.
        ("honest-shown0", honest.shown()[0].encode()),
        ("honest-shown1", honest.shown()[1].encode()),
        ("wrong-key-shown1", wrong_key.encode()),
        // After the cheat's game. The cheat shows its orders as an honest machine would have played them.
        ("cheat-shown0", cheat.shown()[0].encode()),
        ("cheat-shown1", cheat.shown()[1].encode()),
        // The cheat's first false message, and a true one it sent before.
        ("cheat-claim-false", entry(3)),
        ("cheat-claim-true", entry(2)),
    ]
}

#[test]
fn the_chain_tests_files_are_what_the_game_makes() {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../chain/tests/data");
    let write = std::env::var_os("PSI_RTS_WRITE").is_some();
    if write {
        std::fs::create_dir_all(&folder).unwrap();
    }
    for (name, bytes) in files() {
        let path = folder.join(name);
        if write {
            std::fs::write(&path, &bytes).unwrap();
        } else {
            let kept = std::fs::read(&path).unwrap_or_default();
            assert!(kept == bytes, "{name} is stale: PSI_RTS_WRITE=1 cargo test -p capi --test chain_files");
        }
    }
}
