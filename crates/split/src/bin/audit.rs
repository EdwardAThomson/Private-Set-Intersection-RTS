//! Audits a saved match: was every message the one an honest machine sends?
//!
//! ```text
//! cargo run --release -p split --bin audit -- DIRECTORY
//! ```
//!
//! The directory holds what `split-play --save` writes: `transcript.bin`, the record of the match, and
//! `reveal0.bin` and `reveal1.bin`, each player's master key and orders. Ends with status 0 for an honest match
//! and 1 for anything else.

use std::path::Path;
use std::time::Instant;

use split::audit::{audit, Reveal, Transcript, Verdict};

fn main() {
    let Some(directory) = std::env::args().nth(1) else {
        eprintln!("audit DIRECTORY");
        std::process::exit(2);
    };
    let read = |file: &str| {
        let path = Path::new(&directory).join(file);
        std::fs::read(&path).unwrap_or_else(|error| {
            eprintln!("{}: {error}", path.display());
            std::process::exit(2);
        })
    };
    let wrong = |file: &str, error: split::Error| -> ! {
        eprintln!("{file}: {error}");
        std::process::exit(2);
    };
    let transcript = Transcript::decode(&read("transcript.bin")).unwrap_or_else(|e| wrong("transcript.bin", e));
    let reveals =
        ["reveal0.bin", "reveal1.bin"].map(|file| Reveal::decode(&read(file)).unwrap_or_else(|e| wrong(file, e)));

    println!(
        "a match on a map of {} by {}, {} messages in the record",
        transcript.map.width,
        transcript.map.height,
        transcript.entries.len()
    );
    let start = Instant::now();
    let verdict = audit(&transcript, &reveals);
    println!("{verdict}");
    println!("audited in {:.1} s", start.elapsed().as_secs_f64());
    std::process::exit(if matches!(verdict, Verdict::Honest { .. }) { 0 } else { 1 });
}
