//! The judge's commands.
//!
//! ```text
//! cargo run --release -p judge -- serve [ADDRESS:]PORT [--keep FILE] [--wait SECONDS]
//! cargo run --release -p judge -- report ADDRESS:PORT DIRECTORY [--only PLAYER]
//! cargo run --release -p judge -- table ADDRESS:PORT
//! ```
//!
//! `serve` is the judge: it takes reports of matches, audits them and keeps the table. With `--keep` its
//! rulings are written to a file and taken up again the next time. A player has `--wait` seconds (60 unless
//! set) to show its key after the other player's is handed in.
//!
//! `report` hands in a match that `split-play --save` or the game's `--save` wrote to a directory: the record
//! and what each player showed, signed. `--only 0` hands in the first player's alone, as that player's machine
//! would if the second never showed its key. The game does this itself with `--judge`.
//!
//! `table` prints the judge's table.

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use judge::Judge;
use split::audit::{Report, Shown, Transcript};

fn fail(why: &str) -> ! {
    eprintln!("{why}");
    eprintln!("judge serve [ADDRESS:]PORT [--keep FILE] [--wait SECONDS]");
    eprintln!("judge report ADDRESS:PORT DIRECTORY [--only PLAYER]");
    eprintln!("judge table ADDRESS:PORT");
    std::process::exit(2);
}

fn main() {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_else(|| fail("a command is missing"));
    let mut places = Vec::new();
    let (mut keep, mut wait, mut only) = (None::<PathBuf>, 60u64, None::<u8>);
    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| fail("an option is missing what it is set to"));
        match arg.as_str() {
            "--keep" => keep = Some(value().into()),
            "--wait" => wait = value().parse().unwrap_or_else(|_| fail("--wait takes a number of seconds")),
            "--only" => only = Some(value().parse().ok().filter(|p| *p < 2).unwrap_or_else(|| fail("--only 0 or 1"))),
            _ => places.push(arg),
        }
    }
    match (command.as_str(), places.as_slice()) {
        ("serve", [address]) => {
            let address = if address.contains(':') { address.clone() } else { format!("0.0.0.0:{address}") };
            let mut judge = Judge::new(wait);
            if let Some(path) = &keep {
                let file = match std::fs::read_to_string(path) {
                    Ok(file) => file,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
                    Err(e) => fail(&format!("cannot read {}: {e}", path.display())),
                };
                let unread = judge.restore(&file);
                println!("took up {} players from the file ({unread} lines could not be read)", judge.table().len());
            }
            let listener = TcpListener::bind(&address).unwrap_or_else(|error| fail(&format!("{address}: {error}")));
            println!("judging on {}", listener.local_addr().map_or(address, |at| at.to_string()));
            judge::serve(listener, Arc::new(Mutex::new(judge)), keep);
        }
        ("report", [address, directory]) => {
            let read = |file: &str| std::fs::read(Path::new(directory).join(file));
            let wrong = |file: &str, why: String| -> ! { fail(&format!("{directory}/{file}: {why}")) };
            let transcript = read("transcript.bin").unwrap_or_else(|e| wrong("transcript.bin", e.to_string()));
            let transcript = Transcript::decode(&transcript).unwrap_or_else(|e| wrong("transcript.bin", e.to_string()));
            let mut shown = Vec::new();
            for player in (0..2u8).filter(|player| only.is_none_or(|only| only == *player)) {
                let file = format!("shown{player}.bin");
                match read(&file) {
                    Ok(bytes) => shown.push(Shown::decode(&bytes).unwrap_or_else(|e| wrong(&file, e.to_string()))),
                    Err(_) => println!("{directory}/{file} is not there: player {player} is not shown"),
                }
            }
            let report = Report { transcript, shown };
            match judge::report(address, &report, Duration::from_secs(600)) {
                Ok(Ok(ruling)) => println!("the judge: {ruling}"),
                Ok(Err(why)) => {
                    println!("the judge refused the report: {why}");
                    std::process::exit(1);
                }
                Err(error) => fail(&format!("{address}: {error}")),
            }
        }
        ("table", [address]) => match judge::table(address) {
            Ok(table) => print!("{table}"),
            Err(error) => fail(&format!("{address}: {error}")),
        },
        _ => fail("no such command, or not what it takes"),
    }
}
