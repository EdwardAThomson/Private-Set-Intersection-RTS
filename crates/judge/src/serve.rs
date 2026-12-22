//! The judge on a port, and the two things a machine says to it: here is a match, and what is the table.
//!
//! One frame in, one frame out, and the connection closes. Whatever arrives is from a stranger: the frame's
//! kind and length are checked before memory is set aside, the wait for it is short, and no more than a few
//! are served at once. An audit plays the whole match again, so a report can take as long to answer as the
//! match took to work out; the judge audits one match at a time.

use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use net::frame::{self, Kind, JUDGE_LIMIT};
use split::audit::Report;

use crate::{Judge, Ruling};

/// How long the judge waits for a stranger's frame, and how many strangers it serves at once.
const PATIENCE: Duration = Duration::from_secs(20);
const AT_ONCE: usize = 16;

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// Serves `judge` on `listener` for as long as the program runs. Each ruling made or changed is added to the
/// file at `keep`, if one is given, as a line.
pub fn serve(listener: TcpListener, judge: Arc<Mutex<Judge>>, keep: Option<PathBuf>) {
    let busy = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming().flatten() {
        if busy.fetch_add(1, Ordering::SeqCst) >= AT_ONCE {
            busy.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        let (judge, keep, busy) = (Arc::clone(&judge), keep.clone(), Arc::clone(&busy));
        std::thread::spawn(move || {
            let _ = answer(stream, &judge, keep.as_ref());
            busy.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

fn answer(mut stream: TcpStream, judge: &Mutex<Judge>, keep: Option<&PathBuf>) -> io::Result<()> {
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    let (kind, bytes) = frame::read_within(&mut stream, JUDGE_LIMIT)?;
    let reply = match kind {
        Kind::Report => match Report::decode(&bytes) {
            Ok(report) => {
                let mut judge = judge.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                // Retry a failed append before accepting more work, so pending rulings stay bounded.
                write_news(&mut judge, keep)?;
                let taken = judge.take(report, now());
                write_news(&mut judge, keep)?;
                match taken {
                    Ok((id, ruling)) => format!("ok {}\nmatch {}\n{ruling}\n", ruling.line(), crate::hex(&id)),
                    Err(why) => format!("refused\n{why}\n"),
                }
            }
            Err(error) => format!("refused\n{error}\n"),
        },
        Kind::Table => {
            let mut judge = judge.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            write_news(&mut judge, keep)?;
            judge.tick(now());
            write_news(&mut judge, keep)?;
            judge.standings()
        }
        _ => return Ok(()),
    };
    frame::write_within(&mut stream, Kind::Ruling, reply.as_bytes(), JUDGE_LIMIT)
}

fn write_news(judge: &mut Judge, keep: Option<&PathBuf>) -> io::Result<()> {
    if judge.news.is_empty() {
        return Ok(());
    }
    if let Some(path) = keep {
        let mut file = std::fs::OpenOptions::new().read(true).append(true).create(true).open(path)?;
        let start = file.metadata()?.len();
        let mut batch = String::new();
        // Keep the first ruling separate even if a previous run stopped partway through a line.
        if start > 0 {
            file.seek(SeekFrom::End(-1))?;
            let mut last = [0];
            file.read_exact(&mut last)?;
            if last[0] != b'\n' {
                batch.push('\n');
            }
        }
        for line in &judge.news {
            batch.push_str(line);
            batch.push('\n');
        }
        // The judge is the log's only writer. Undo a partial batch and keep it queued for retry.
        if let Err(error) = file.write_all(batch.as_bytes()).and_then(|_| file.sync_data()) {
            file.set_len(start)?;
            return Err(error);
        }
    }
    judge.news.clear();
    Ok(())
}

fn ask(address: &str, kind: Kind, bytes: &[u8], limit: Duration) -> io::Result<String> {
    let none = || io::Error::new(io::ErrorKind::NotFound, "no such address");
    let to = address.to_socket_addrs()?.next().ok_or_else(none)?;
    let mut stream = TcpStream::connect_timeout(&to, PATIENCE.min(limit))?;
    stream.set_read_timeout(Some(limit))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    frame::write_within(&mut stream, kind, bytes, JUDGE_LIMIT)?;
    match frame::read_within(&mut stream, JUDGE_LIMIT)? {
        (Kind::Ruling, bytes) => String::from_utf8(bytes)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "an answer that is not text")),
        _ => Err(io::Error::new(io::ErrorKind::InvalidData, "not a judge's answer")),
    }
}

/// Hands a match to the judge at `address`, waiting up to `limit` for its answer: the ruling as it now stands,
/// or why the judge refused the report. The judge is a stranger too: its answer is read as text and nothing
/// more.
pub fn report(address: &str, report: &Report, limit: Duration) -> io::Result<Result<Ruling, String>> {
    let text = ask(address, Kind::Report, &report.encode(), limit)?;
    let mut lines = text.lines();
    let first = lines.next().unwrap_or("");
    Ok(match first.strip_prefix("ok ").and_then(Ruling::parse) {
        Some(ruling) => Ok(ruling),
        None => Err(lines.next().unwrap_or("the judge's answer cannot be read").to_string()),
    })
}

/// Asks the judge at `address` for its table, as text.
pub fn table(address: &str) -> io::Result<String> {
    ask(address, Kind::Table, &[], PATIENCE)
}
