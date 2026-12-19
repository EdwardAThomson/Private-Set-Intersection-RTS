//! Writes the moves a player sends to the chain's processor, from its own saved match.
//!
//! ```text
//! cargo run --release -p chain --bin chain-moves -- DIRECTORY host STAKE
//! cargo run --release -p chain --bin chain-moves -- DIRECTORY join MATCH STAKE
//! cargo run --release -p chain --bin chain-moves -- DIRECTORY dispute MATCH
//! cargo run --release -p chain --bin chain-moves -- DIRECTORY show SEAT MATCH
//! cargo run --release -p chain --bin chain-moves -- DIRECTORY next SEAT MATCH [THEIR-SHOWN-AS-BASE64]
//! ```
//!
//! The directory is what `--save` writes (`play`, `split-play`): `transcript.bin`, and `shown0.bin` and
//! `shown1.bin` where that player showed. MATCH is the number the processor gave the match. One move is printed,
//! as a line of JSON, for whatever sends moves for the player's name.
//!
//! `next` audits the match for the player in SEAT and prints what follows from it: the result both players
//! should send if it was honest, or a claim on the other player's first false message. What the other player
//! shows is read from the directory, or from the chain's state when it is given as the last argument (a
//! dispute's `showing`). It ends with status 1 and a reason when there is nothing to send.

use std::path::Path;

use chain::{claim, dispute, found, host, join, show, unbase64, Found};
use split::audit::{Shown, Transcript};

fn fail(why: &str) -> ! {
    eprintln!("{why}");
    std::process::exit(2);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let Some((directory, rest)) = args.split_first() else {
        fail("chain-moves DIRECTORY host|join|dispute|show|next ... (see the top of chain-moves.rs)");
    };
    let read = |file: &str| {
        let path = Path::new(directory).join(file);
        std::fs::read(&path).unwrap_or_else(|error| fail(&format!("{}: {error}", path.display())))
    };
    let record =
        || Transcript::decode(&read("transcript.bin")).unwrap_or_else(|e| fail(&format!("transcript.bin: {e}")));
    let shown_by = |seat: usize| {
        let file = format!("shown{seat}.bin");
        Shown::decode(&read(&file)).unwrap_or_else(|e| fail(&format!("{file}: {e}")))
    };
    let number = |text: &str, what: &str| -> u64 {
        text.parse().unwrap_or_else(|_| fail(&format!("{what} is a whole number, not {text}")))
    };
    let seat = |text: &str| match text {
        "0" => 0usize,
        "1" => 1,
        _ => fail("a seat is 0 or 1"),
    };

    let line = match rest {
        ["host", stake] => host(&record(), number(stake, "a stake")),
        ["join", of, stake] => join(&record(), number(of, "a match"), number(stake, "a stake")),
        ["dispute", of] => dispute(number(of, "a match")),
        ["show", me, of] => show(number(of, "a match"), &shown_by(seat(me))),
        ["next", me, of, theirs @ ..] => {
            let me = seat(me);
            let theirs = match theirs {
                [] => shown_by(1 - me),
                [text] => {
                    let bytes = unbase64(text).unwrap_or_else(|| fail("what the other shows is not base64"));
                    Shown::decode(&bytes).unwrap_or_else(|e| fail(&format!("what the other shows: {e}")))
                }
                _ => fail("next SEAT MATCH [THEIR-SHOWN-AS-BASE64]"),
            };
            let mine = shown_by(me);
            let shown = if me == 0 { [mine, theirs] } else { [theirs, mine] };
            let of = number(of, "a match");
            match found(&record(), &shown, me, of).unwrap_or_else(|why| fail(why)) {
                Found::Result(line) => line,
                Found::Claim { claim: entry, verdict, .. } => {
                    eprintln!("{verdict}");
                    claim(of, &entry)
                }
                Found::Nothing(verdict) => {
                    eprintln!("nothing to send: {verdict}");
                    std::process::exit(1);
                }
            }
        }
        _ => fail("chain-moves DIRECTORY host|join|dispute|show|next ... (see the top of chain-moves.rs)"),
    };
    println!("{line}");
}
