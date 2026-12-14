//! The match the window looks in on: the person at one seat, and at the other the scripted player in this
//! program or another person on another machine.

use std::time::{Duration, Instant};

use net::{Match, Stop};

use sim::bot::Bot;
use sim::map::Map;
use sim::side::{Order, Side};
use sim::TICKS_PER_TURN;
use split::audit::Verdict;
use split::{Duel, Settings};

pub use crate::score::{outcome_of, state_of, Costs, Outcome};

/// Who is at the other seat.
enum Game {
    /// The scripted player, in this program.
    Scripted { duel: Box<Duel>, bot: Bot },
    /// A person on another machine.
    Remote(Box<Match>),
}

/// A match between the person and the scripted player or another machine, played as two halves. Only
/// [`Table::side`] is for drawing: it is the person's own half, and holds of the other only what that half was
/// shown.
pub struct Table {
    game: Game,
    pub settings: Settings,
    pub costs: Costs,
    spent: Duration,
    outcome: Option<Outcome>,
    /// What the audit found, once a match with another machine has ended.
    note: Option<String>,
    audit_due: bool,
    /// A judge's address, while the match with another machine has still to be reported to it.
    judge: Option<String>,
    watchers: Option<net::Watchers>,
}

/// What the audit at the end of a match found, in the panel's capitals.
fn found(verdict: &Verdict, mine: usize) -> String {
    let who = |player: usize| if player == mine { "YOU" } else { "THE OTHER PLAYER" };
    match verdict {
        Verdict::Honest { .. } => "AUDITED: BOTH PLAYED HONESTLY".to_string(),
        Verdict::Fraud { player, turn, .. } => format!("AUDITED: {} CHEATED ON TURN {turn}", who(*player)),
        Verdict::WrongKey { player } => format!("AUDITED: {} SHOWED THE WRONG KEY", who(*player)),
        Verdict::NoRoom { player, turn } => format!("AUDITED: {} RAN OUT OF ROOM ON TURN {turn}", who(*player)),
        Verdict::BadSignature { .. } | Verdict::BadRecord(_) => "AUDITED: THE RECORD IS NOT SOUND".to_string(),
    }
}

impl Table {
    /// A match against the scripted player, the person at the first seat.
    pub fn new(map: Map, settings: Settings, style: u32) -> Table {
        let duel = Duel::new(map, [net::random_keys(), net::random_keys()], settings);
        Table::with(Game::Scripted { duel: Box::new(duel), bot: Bot::new(style) }, settings)
    }

    /// A match against another machine, already greeted.
    pub fn remote(seat: Match) -> Table {
        let settings = seat.setup().settings;
        Table::with(Game::Remote(Box::new(seat)), settings)
    }

    fn with(game: Game, settings: Settings) -> Table {
        Table {
            game,
            settings,
            costs: Costs::default(),
            spent: Duration::ZERO,
            outcome: None,
            note: None,
            audit_due: false,
            judge: None,
            watchers: None,
        }
    }

    /// Has a match with another machine reported to the judge at `address` once it is over, however it ends.
    pub fn judged(&mut self, address: &str) {
        self.judge = Some(address.to_string());
    }

    /// The person's own half of the game.
    pub fn side(&self) -> &Side {
        match &self.game {
            Game::Scripted { duel, .. } => duel.seats[0].side(),
            Game::Remote(seat) => seat.side(),
        }
    }

    pub fn outcome(&self) -> Option<&Outcome> {
        self.outcome.as_ref()
    }

    /// What the audit found, once a match with another machine has ended.
    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }

    fn tested(&mut self, one: Duration) {
        self.spent += one;
        self.costs.tests += 1;
        self.costs.last_ms = one.as_secs_f32() * 1000.0;
        self.costs.mean_ms = self.spent.as_secs_f32() * 1000.0 / self.costs.tests as f32;
    }

    /// Opens a door at `address` for people to watch this player's half of the match as it is played.
    pub fn watched(&mut self, address: &str) -> std::io::Result<std::net::SocketAddr> {
        let setup =
            net::Setup { map: self.side().map().clone(), settings: self.settings, limit: Duration::from_secs(10) };
        let watchers = net::Watchers::listen(address, &setup)?;
        let address = watchers.address()?;
        self.watchers = Some(watchers);
        Ok(address)
    }

    /// One turn of the match, with the person's orders for it. Nothing happens once the match is over. Against
    /// another machine this waits for it, up to the match's limit.
    pub fn turn(&mut self, orders: Vec<Order>) {
        self.play(orders);
        if let Some(mut watchers) = self.watchers.take() {
            watchers.show(self.side(), state_of(self.outcome.as_ref()));
            self.watchers = Some(watchers);
        }
    }

    fn play(&mut self, orders: Vec<Order>) {
        if self.outcome.is_some() {
            // A match with another machine that has been played out: each shows its key, and each audits.
            // It is a turn's call of its own, so that the window shows the outcome while the audit runs.
            if let (Game::Remote(seat), true) = (&mut self.game, std::mem::take(&mut self.audit_due)) {
                let player = seat.player();
                self.note = Some(match seat.finish() {
                    Ok(verdict) => found(&verdict, player),
                    Err(_) => "NOT AUDITED: THE OTHER PLAYER DID NOT SHOW ITS KEY".to_string(),
                });
            } else if let (Game::Remote(seat), Some(address)) = (&self.game, self.judge.take()) {
                // And in a call of its own again, the judge is told: the record, this player's key and
                // orders, and the other player's if it showed them. The judge audits it for itself.
                let said = match judge::report(&address, &seat.report(), Duration::from_secs(300)) {
                    Ok(Ok(ruling)) => format!("THE JUDGE: {}", ruling.to_string().to_uppercase()),
                    Ok(Err(why)) => format!("THE JUDGE REFUSED THE REPORT: {}", why.to_uppercase()),
                    Err(error) => format!("THE JUDGE COULD NOT BE REACHED: {}", error.to_string().to_uppercase()),
                };
                println!("{said}");
                self.note = Some(match self.note.take() {
                    Some(note) => format!("{note}. {said}"),
                    None => said,
                });
            }
            return;
        }
        let rest = || vec![Vec::new(); TICKS_PER_TURN as usize - 1];
        let mine = [vec![orders], rest()].concat();
        let (turns, sent, lost) = match &mut self.game {
            Game::Scripted { duel, bot } => {
                // The scripted player looks at its own half, as a person at that screen would.
                let theirs = [vec![bot.orders(duel.seats[1].side())], rest()].concat();
                let start = Instant::now();
                let played = duel.turn([&mine, &theirs]);
                let (turns, sent) = (duel.turn_number(), duel.sent.bytes() / 2);
                let lost = [duel.seats[0].half().lost(), duel.seats[1].half().lost()];
                match played {
                    // Both halves' work was done here, one after the other; a machine does half of it.
                    Ok(Some(_)) => self.tested(start.elapsed() / 2),
                    Ok(None) => {}
                    Err(error) => self.outcome = Some(Outcome::Stopped(error.to_string())),
                }
                (turns, sent, lost)
            }
            Game::Remote(seat) => {
                let played = seat.turn(&mine);
                let (turns, sent, work) = (seat.turn_number(), seat.sent(), seat.work);
                let lost = [seat.lost(), seat.won()];
                match played {
                    Ok(true) => self.tested(work),
                    Ok(false) => {}
                    Err(stop @ (Stop::Silent | Stop::Gone(_))) => {
                        self.outcome = Some(Outcome::Forfeit(stop.to_string()))
                    }
                    Err(stop) => self.outcome = Some(Outcome::Stopped(stop.to_string())),
                }
                (turns, sent, lost)
            }
        };
        let seconds = (turns * TICKS_PER_TURN) as f32 / 10.0;
        self.costs.sent_a_second = sent as f32 / seconds.max(0.1);
        self.outcome = self.outcome.take().or(match lost {
            [true, true] => Some(Outcome::Draw),
            [true, false] => Some(Outcome::Lost),
            [false, true] => Some(Outcome::Won),
            [false, false] => None,
        });
        if matches!((&self.game, &self.outcome), (Game::Remote(_), Some(Outcome::Won | Outcome::Lost | Outcome::Draw)))
        {
            self.audit_due = true;
            self.note = Some("AUDITING THE MATCH...".to_string());
        }
    }

    /// Writes the record of the match and what each player shows afterwards, for the `audit` command. From a
    /// match with another machine, the other player's file is written only if that player showed its key.
    pub fn save(&self, directory: &std::path::Path) -> std::io::Result<()> {
        std::fs::create_dir_all(directory)?;
        let (transcript, reveals) = match &self.game {
            Game::Scripted { duel, .. } => (duel.transcript(), duel.reveals().map(Some)),
            Game::Remote(seat) => {
                let (mine, theirs) = (Some(seat.reveal()), seat.shown().cloned());
                (seat.transcript(), if seat.player() == 0 { [mine, theirs] } else { [theirs, mine] })
            }
        };
        if let Game::Remote(seat) = &self.game {
            // What a judge is handed (`judge report`): the same, signed.
            for shown in seat.report().shown {
                std::fs::write(directory.join(format!("shown{}.bin", shown.player)), shown.encode())?;
            }
        }
        std::fs::write(directory.join("transcript.bin"), transcript.encode())?;
        for (player, reveal) in reveals.iter().enumerate() {
            if let Some(reveal) = reveal {
                std::fs::write(directory.join(format!("reveal{player}.bin")), reveal.encode())?;
            }
        }
        Ok(())
    }
}
