//! A judge: a third party that players' machines report their matches to, for a ladder or a tournament.
//!
//! Between two players the audit only tells each of them what happened. A judge is somebody else who is told,
//! and keeps a table. It needs no trust about the facts: a [`Report`] is the record of a match and what the
//! players showed afterwards, and everything in it that counts against a player is signed by that player, for
//! that match, turn and kind of message. So anyone may hand a report in, a player cannot be framed by the
//! other, and anyone handed the same report can run the same audit and check the judge's ruling.
//!
//! What the judge adds to the audit:
//!
//! - **A name that lasts.** A player is known by the public half of its signing key, which it keeps from match
//!   to match (`net::lasting_keys`), so a fraud found in one match stays on that player's line of the table.
//! - **A player who will not show its key.** The audit needs both players' keys. If one player's is handed in
//!   and the other's is not within the judge's wait, the ruling says who did not show. It is replaced if the
//!   key turns up later.
//! - **A record cut short.** A player who lost can hand in the record without its last turns. Each player's
//!   machine reports for itself, and the judge rules on the longest sound record it was handed.
//!
//! What it cannot do is in `docs/enforcement.md`: a new key is a new name, two players who agree can trade
//! wins, and a player whose opponent never reports can be said not to have shown its key.
//!
//! [`Judge`] is the rules, with no clock and no connection of its own; [`serve`] gives it both.

mod serve;

pub use serve::{report, serve, table};

use std::collections::BTreeMap;

use split::audit::{audit, Report, Reveal, Sent, Shown, Transcript, Verdict};

/// A player to the judge: the public half of its signing key.
pub type Name = [u8; 32];

/// How many matches a judge holds records for at once, and how many records of one match.
const MATCHES: usize = 1024;
const RECORDS: usize = 4;

/// How long the judge holds the records of a match whose ruling could still change, in seconds: a day.
const HELD: u64 = 24 * 60 * 60;

/// What the judge says of a match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ruling {
    /// The record is held; the audit waits for a player to show its key and orders.
    Waiting { shown: [bool; 2] },
    /// Both played honestly, and `winner` won.
    Won { winner: u8, turns: u32 },
    /// Both played honestly and lost their last buildings in the same turn.
    Drawn { turns: u32 },
    /// Both played honestly as far as the record goes, and neither had lost. A longer record replaces this.
    Unfinished { turns: u32 },
    /// `player` sent a message an honest machine would not have sent.
    Fraud { player: u8, turn: u32, message: Sent },
    /// `player` showed, under its signature, a master key that is not the one it was held to.
    WrongKey { player: u8 },
    /// `player` did not show its key within the judge's wait. Its key, if it comes, replaces this.
    NoShow { player: u8 },
    /// The match cannot be judged: its settings were too small for an honest machine.
    Void,
}

impl Ruling {
    /// Whether nothing handed in later can change the ruling.
    pub fn settled(&self) -> bool {
        !matches!(self, Ruling::Waiting { .. } | Ruling::Unfinished { .. } | Ruling::NoShow { .. })
    }

    /// The ruling as a line of the judge's file, and of its answer to a report.
    pub fn line(&self) -> String {
        match *self {
            Ruling::Waiting { shown } => format!("waiting {} {}", shown[0] as u8, shown[1] as u8),
            Ruling::Won { winner, turns } => format!("won {winner} {turns}"),
            Ruling::Drawn { turns } => format!("drawn {turns}"),
            Ruling::Unfinished { turns } => format!("unfinished {turns}"),
            Ruling::Fraud { player, turn, message } => format!("fraud {player} {turn} {}", message as u8),
            Ruling::WrongKey { player } => format!("wrongkey {player}"),
            Ruling::NoShow { player } => format!("noshow {player}"),
            Ruling::Void => "void".to_string(),
        }
    }

    /// Reads a line that [`Ruling::line`] wrote.
    pub fn parse(line: &str) -> Option<Ruling> {
        let mut words = line.split(' ');
        let what = words.next()?;
        let numbers: Vec<u32> = words.map(|word| word.parse().ok()).collect::<Option<_>>()?;
        let player = |n: u32| (n < 2).then_some(n as u8);
        Some(match (what, numbers.as_slice()) {
            ("waiting", [a, b]) if *a < 2 && *b < 2 => Ruling::Waiting { shown: [*a == 1, *b == 1] },
            ("won", [winner, turns]) => Ruling::Won { winner: player(*winner)?, turns: *turns },
            ("drawn", [turns]) => Ruling::Drawn { turns: *turns },
            ("unfinished", [turns]) => Ruling::Unfinished { turns: *turns },
            ("fraud", [who, turn, message]) => {
                let message = [Sent::Ask, Sent::Answer, Sent::Turn].into_iter().find(|m| *m as u32 == *message)?;
                Ruling::Fraud { player: player(*who)?, turn: *turn, message }
            }
            ("wrongkey", [who]) => Ruling::WrongKey { player: player(*who)? },
            ("noshow", [who]) => Ruling::NoShow { player: player(*who)? },
            ("void", []) => Ruling::Void,
            _ => return None,
        })
    }
}

impl std::fmt::Display for Ruling {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            Ruling::Waiting { shown: [false, false] } => write!(f, "held: neither player has shown its key yet"),
            Ruling::Waiting { shown } => {
                write!(f, "held: waiting for player {} to show its key", if shown[0] { 1 } else { 0 })
            }
            Ruling::Won { winner, turns } => write!(f, "honest: player {winner} won in {turns} turns"),
            Ruling::Drawn { turns } => write!(f, "honest: both lost at once, in {turns} turns"),
            Ruling::Unfinished { turns } => write!(f, "honest as far as it goes: {turns} turns, and neither had lost"),
            Ruling::Fraud { player, turn, message } => {
                let message = match message {
                    Sent::Ask => "ask",
                    Sent::Answer => "answer",
                    Sent::Turn => "turn message",
                };
                write!(f, "fraud: player {player}, turn {turn}, in its {message}")
            }
            Ruling::WrongKey { player } => {
                write!(f, "fraud: player {player} showed a key that is not the one promised")
            }
            Ruling::NoShow { player } => write!(f, "player {player} did not show its key"),
            Ruling::Void => write!(f, "void: the match's settings were too small to play it honestly"),
        }
    }
}

/// A player's line of the table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Row {
    /// Matches won: honestly, or because the other player was found to have cheated.
    pub won: u32,
    pub lost: u32,
    pub drawn: u32,
    /// Honest matches that stopped before either player had lost.
    pub unfinished: u32,
    /// Matches in which this player was found to have cheated.
    pub fraud: u32,
    /// Matches after which this player did not show its key.
    pub no_show: u32,
    /// Matches after which the other player did not show its key.
    pub unanswered: u32,
}

/// One match as the judge holds it.
struct Case {
    names: [Name; 2],
    /// Sound records of the match, none the beginning of another.
    records: Vec<Transcript>,
    shown: [Option<Shown>; 2],
    /// When the match was first reported, in seconds.
    since: u64,
    ruling: Ruling,
}

/// How a match is audited: [`split::audit::audit`], but for tests that begin a match part way through.
pub type Auditor = Box<dyn Fn(&Transcript, &[Reveal; 2]) -> Verdict + Send>;

/// The judge's rules and what it holds. It has no clock: whoever calls says what time it is, in seconds.
pub struct Judge {
    /// How long a player has to show its key after the other's is handed in, in seconds.
    wait: u64,
    auditor: Auditor,
    cases: BTreeMap<[u8; 32], Case>,
    /// Lines for the judge's file that have not been written yet: one for each ruling made or changed.
    news: Vec<String>,
}

impl Judge {
    pub fn new(wait: u64) -> Judge {
        Judge::with(wait, Box::new(audit))
    }

    pub fn with(wait: u64, auditor: Auditor) -> Judge {
        Judge { wait, auditor, cases: BTreeMap::new(), news: Vec::new() }
    }

    /// Takes a report. `Err` says why it was refused: it is not sound, whoever sent it, and it changes
    /// nothing. Otherwise the match's name and the ruling as it now stands.
    pub fn take(&mut self, report: Report, now: u64) -> Result<([u8; 32], Ruling), String> {
        let Report { transcript, shown } = report;
        transcript.sound().map_err(|verdict| verdict.to_string())?;
        if let Some(bad) = shown.iter().find(|shown| !shown.signed_for(&transcript)) {
            return Err(format!("what player {} shows is not signed by that player for this match", bad.player));
        }
        let hellos = transcript.greetings().map_err(str::to_string)?;
        let id = transcript.id();
        self.tick(now);

        let held = self.cases.values().filter(|case| !case.records.is_empty()).count();
        let known = self.cases.contains_key(&id);
        if !known && held >= MATCHES {
            return Err("the judge holds as many open matches as it has room for".to_string());
        }
        let case = self.cases.entry(id).or_insert_with(|| Case {
            names: [hellos[0].public, hellos[1].public],
            records: Vec::new(),
            shown: [None, None],
            since: now,
            ruling: Ruling::Waiting { shown: [false, false] },
        });
        if case.ruling.settled() {
            return Ok((id, case.ruling));
        }

        let mut changed = false;
        let begins = |short: &Transcript, long: &Transcript| long.entries.starts_with(&short.entries);
        if !case.records.iter().any(|held| begins(&transcript, held)) {
            case.records.retain(|held| !begins(held, &transcript));
            if case.records.len() < RECORDS {
                case.records.push(transcript);
                changed = true;
            }
        }
        for shown in shown {
            let slot = &mut case.shown[shown.player as usize];
            if slot.is_none() {
                *slot = Some(shown);
                changed = true;
            }
        }
        if changed {
            let ruling = match &case.shown {
                [Some(first), Some(second)] => {
                    let reveals = [first.reveal.clone(), second.reveal.clone()];
                    rule(case.records.iter().map(|record| (self.auditor)(record, &reveals)))
                }
                // A key that comes after its player was ruled not to have shown it, without the other's (which
                // this judge no longer holds): nothing to audit with.
                shown => match case.ruling {
                    Ruling::Waiting { .. } => Ruling::Waiting { shown: [shown[0].is_some(), shown[1].is_some()] },
                    stands => stands,
                },
            };
            self.set(id, ruling);
        }
        Ok((id, self.cases[&id].ruling))
    }

    fn set(&mut self, id: [u8; 32], ruling: Ruling) {
        let case = self.cases.get_mut(&id).expect("a match this judge holds");
        if case.ruling != ruling && !matches!(ruling, Ruling::Waiting { .. }) {
            self.news.push(format!("{} {} {} {}", hex(&id), hex(&case.names[0]), hex(&case.names[1]), ruling.line()));
        }
        case.ruling = ruling;
        if ruling.settled() {
            (case.records, case.shown) = (Vec::new(), [None, None]);
        }
    }

    /// Moves the clock on: a match with one player's key and not the other's, past the wait, is ruled on, and
    /// a record nobody showed a key for is let go.
    pub fn tick(&mut self, now: u64) {
        for case in self.cases.values_mut() {
            if !matches!(case.ruling, Ruling::Waiting { .. }) && now.saturating_sub(case.since) >= HELD {
                (case.records, case.shown) = (Vec::new(), [None, None]);
            }
        }
        let due =
            |case: &Case| matches!(case.ruling, Ruling::Waiting { .. }) && now.saturating_sub(case.since) >= self.wait;
        let late: Vec<([u8; 32], Option<u8>)> = self
            .cases
            .iter()
            .filter(|(_, case)| due(case))
            .map(|(id, case)| (*id, case.shown.iter().position(|shown| shown.is_none()).map(|player| player as u8)))
            .collect();
        for (id, absent) in late {
            let neither = self.cases[&id].shown.iter().all(|shown| shown.is_none());
            match absent {
                Some(player) if !neither => self.set(id, Ruling::NoShow { player }),
                _ => {
                    self.cases.remove(&id);
                }
            }
        }
    }

    /// The ruling on a match, if the judge knows of it.
    pub fn ruling(&self, id: &[u8; 32]) -> Option<Ruling> {
        self.cases.get(id).map(|case| case.ruling)
    }

    /// Every player's line, by name.
    pub fn table(&self) -> BTreeMap<Name, Row> {
        let mut table: BTreeMap<Name, Row> = BTreeMap::new();
        for case in self.cases.values() {
            let mut count = |player: u8, add: fn(&mut Row)| add(table.entry(case.names[player as usize]).or_default());
            match case.ruling {
                Ruling::Waiting { .. } | Ruling::Void => {}
                Ruling::Won { winner, .. } => {
                    count(winner, |row| row.won += 1);
                    count(1 - winner, |row| row.lost += 1);
                }
                Ruling::Drawn { .. } => [0, 1].into_iter().for_each(|player| count(player, |row| row.drawn += 1)),
                Ruling::Unfinished { .. } => {
                    [0, 1].into_iter().for_each(|player| count(player, |row| row.unfinished += 1))
                }
                Ruling::Fraud { player, .. } | Ruling::WrongKey { player } => {
                    count(player, |row| row.fraud += 1);
                    count(1 - player, |row| row.won += 1);
                }
                Ruling::NoShow { player } => {
                    count(player, |row| row.no_show += 1);
                    count(1 - player, |row| row.unanswered += 1);
                }
            }
        }
        table
    }

    /// The table for a person to read: most wins first, each player by its whole name.
    pub fn standings(&self) -> String {
        let mut rows: Vec<(Name, Row)> = self.table().into_iter().collect();
        rows.sort_by_key(|(name, row)| (row.fraud, std::cmp::Reverse(row.won), row.lost, *name));
        let mut out = format!(
            "{:<64} {:>4} {:>4} {:>5} {:>10} {:>5} {:>7} {:>10}\n",
            "player", "won", "lost", "drawn", "unfinished", "fraud", "no show", "unanswered"
        );
        for (name, row) in rows {
            out += &format!(
                "{} {:>4} {:>4} {:>5} {:>10} {:>5} {:>7} {:>10}\n",
                hex(&name),
                row.won,
                row.lost,
                row.drawn,
                row.unfinished,
                row.fraud,
                row.no_show,
                row.unanswered
            );
        }
        out
    }

    /// The lines for the judge's file since this was last called.
    pub fn news(&mut self) -> Vec<String> {
        std::mem::take(&mut self.news)
    }

    /// Takes up the rulings in a judge's file again. A later line for a match replaces an earlier one; lines
    /// that cannot be read are counted and left out. The records themselves are not kept in the file, so a
    /// ruling that could still change needs the whole match handed in again.
    /// Only newline-terminated rulings count. An incomplete final line counts as unread.
    pub fn restore(&mut self, file: &str) -> usize {
        // A crash can leave a valid-looking prefix of a ruling without its final newline.
        let complete = file.rfind('\n').map_or(0, |at| at + 1);
        let mut unread = usize::from(complete != file.len());
        let file = &file[..complete];
        for line in file.lines().filter(|line| !line.trim().is_empty()) {
            let mut words = line.splitn(4, ' ');
            let read = (|| {
                let (id, first, second) = (unhex(words.next()?)?, unhex(words.next()?)?, unhex(words.next()?)?);
                Some((id, [first, second], Ruling::parse(words.next()?)?))
            })();
            match read {
                Some((id, names, ruling)) => {
                    let case = Case { names, records: Vec::new(), shown: [None, None], since: 0, ruling };
                    self.cases.insert(id, case);
                }
                None => unread += 1,
            }
        }
        unread
    }
}

/// One ruling from the audits of every record held of a match. A fraud in any of them stands, since a sound
/// record is the players' own signatures wherever it came from; otherwise the longest honest one does.
fn rule(verdicts: impl Iterator<Item = Verdict>) -> Ruling {
    let verdicts: Vec<Verdict> = verdicts.collect();
    if let Some(player) = verdicts.iter().find_map(|verdict| match verdict {
        Verdict::WrongKey { player } => Some(*player as u8),
        _ => None,
    }) {
        return Ruling::WrongKey { player };
    }
    let frauds = verdicts.iter().filter_map(|verdict| match *verdict {
        Verdict::Fraud { player, turn, message } => Some((turn, message as u8, player as u8, message)),
        _ => None,
    });
    if let Some((turn, _, player, message)) = frauds.min_by_key(|(turn, kind, player, _)| (*turn, *kind, *player)) {
        return Ruling::Fraud { player, turn, message };
    }
    let honest = verdicts.iter().filter_map(|verdict| match *verdict {
        Verdict::Honest { turns, lost } => Some((turns, lost)),
        _ => None,
    });
    match honest.max_by_key(|(turns, lost)| (lost.iter().any(|lost| *lost), *turns)) {
        Some((turns, [true, true])) => Ruling::Drawn { turns },
        Some((turns, [false, false])) => Ruling::Unfinished { turns },
        Some((turns, lost)) => Ruling::Won { winner: lost[0] as u8, turns },
        None => Ruling::Void,
    }
}

/// Bytes as small letters and digits, two to a byte.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    let mut out = [0u8; 32];
    for (at, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * at..2 * at + 2], 16).ok()?;
    }
    Some(out)
}
