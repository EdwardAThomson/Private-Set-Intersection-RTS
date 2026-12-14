//! How long one sealed exchange takes, by the size of each side's set. It uses every core; `PSI_THREADS=1` keeps
//! it to one.
//!
//! ```text
//! cargo run --release -p psi --bin psi-bench
//! cargo run --release -p psi --bin psi-bench -- 128 2048     # one row: sender's size, receiver's size
//! ```
//!
//! Sets are padded to the sizes given, as the game's are, so the time does not depend on what is in them.

use std::time::Instant;

use psi::derive::{self, Role};
use psi::{Receiver, Sender, PACKET_OVERHEAD};

const ROUNDS: usize = 5;
/// What a packet holds: enough for a kind, an owner, a place and a health.
const PAYLOAD: usize = 32;

/// Milliseconds of the fastest of a few runs.
fn fastest<T>(mut run: impl FnMut() -> T) -> (f64, T) {
    let mut best = f64::MAX;
    let mut last = None;
    for _ in 0..ROUNDS {
        let start = Instant::now();
        let out = run();
        best = best.min(start.elapsed().as_secs_f64() * 1000.0);
        last = Some(out);
    }
    (best, last.unwrap())
}

fn row(senders: usize, receivers: usize) {
    let sender_seed = derive::turn_seed(&[1; 32], 9);
    let receiver_seed = derive::turn_seed(&[2; 32], 9);
    // A few cells in common, the rest padding.
    let owned: Vec<String> = (0..senders.min(8)).map(|i| format!("L1:{i} {i}")).collect();
    let seen: Vec<String> = (0..receivers / 2).map(|i| format!("L1:{} {}", i % 64, i / 64)).collect();
    let owned = derive::pad(&owned, senders, &derive::subseed(&sender_seed, 0, 0, Role::Padding)).unwrap();
    let seen = derive::pad(&seen, receivers, &derive::subseed(&receiver_seed, 0, 0, Role::Padding)).unwrap();

    let payloads = vec![[0u8; PAYLOAD]; owned.len()];
    let (tags_ms, (sender, sealed)) =
        fastest(|| Sender::start_sealed(&owned, &payloads, derive::sender_scalar(&sender_seed, 0, 0)).unwrap());
    let (blind_ms, (receiver, blinded)) =
        fastest(|| Receiver::start(&seen, derive::receiver_scalars(seen.len(), &receiver_seed, 0, 0)));
    let (answer_ms, transformed) = fastest(|| sender.answer(&blinded).unwrap());
    let (finish_ms, matches) = fastest(|| receiver.open(&sealed, &transformed).unwrap());

    let bytes = sealed.len() * (32 + PAYLOAD + PACKET_OVERHEAD) + 32 * (blinded.len() + transformed.len());
    println!(
        "{senders:>7} {receivers:>9} {tags_ms:>9.2} {blind_ms:>9.2} {answer_ms:>9.2} {finish_ms:>9.2} {:>9.2} {:>9.2} {bytes:>9} {:>8}",
        tags_ms + answer_ms,
        blind_ms + finish_ms,
        matches.len()
    );
}

fn main() {
    let args: Vec<usize> = std::env::args().skip(1).map(|a| a.parse().expect("a set size")).collect();
    println!("milliseconds, fastest of {ROUNDS}");
    println!(
        "{:>7} {:>9} {:>9} {:>9} {:>9} {:>9} {:>9} {:>9} {:>9} {:>8}",
        "sender", "receiver", "seal", "blind", "answer", "open", "sender", "receiver", "bytes", "matches"
    );
    if let [senders, receivers] = args[..] {
        row(senders, receivers);
        return;
    }
    for senders in [128] {
        for receivers in [128, 256, 512, 1024, 2048] {
            row(senders, receivers);
        }
    }
}
