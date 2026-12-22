//! Match files shared by split-play and the desktop game.
use play::replay::Replay;
use split::{save, Duel, Keys, Settings};

fn duel() -> Duel {
    Duel::new(
        sim::mapgen::named("crossing").unwrap(),
        [Keys::from_phrase("one"), Keys::from_phrase("two")],
        Settings::BLOCKS,
    )
}

#[test]
fn a_failed_save_releases_only_its_own_files_and_can_be_retried() {
    let dir = std::env::temp_dir().join(format!("psi-retry-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("notes"), b"keep").unwrap();
    let game = duel();
    let record = game.transcript();
    let reveals = game.reveals().map(Some);
    let shown = game.shown();
    // Force a second create of shown0.bin after the first three companion files succeeded.
    let duplicate = [shown[0].clone(), shown[0].clone()];
    assert_eq!(save::write(&dir, &record, &reveals, &duplicate).unwrap_err().kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(std::fs::read(dir.join("notes")).unwrap(), b"keep");
    save::write(&dir, &record, &reveals, &shown).unwrap();
    Replay::load(&dir).unwrap();
    let mut changed = shown[0].reveal.clone();
    changed.orders.push(Vec::new());
    std::fs::write(dir.join("reveal0.bin"), changed.encode()).unwrap();
    assert!(Replay::load(&dir).is_err());
    std::fs::write(dir.join("reveal0.bin"), shown[0].reveal.encode()).unwrap();
    let mut bad = shown[0].clone();
    bad.signature[0] ^= 1;
    std::fs::write(dir.join("shown0.bin"), bad.encode()).unwrap();
    assert!(Replay::load(&dir).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn only_one_writer_can_claim_the_same_directory() {
    let dir = std::env::temp_dir().join(format!("psi-race-{}", std::process::id()));
    let game = duel();
    let go = std::sync::Barrier::new(2);
    let write = || {
        go.wait();
        save::write(&dir, &game.transcript(), &game.reveals().map(Some), &game.shown())
    };
    std::thread::scope(|s| {
        let first = s.spawn(write);
        let second = write();
        assert_ne!(first.join().unwrap().is_ok(), second.is_ok());
    });
    Replay::load(&dir).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}
