//! One machine's part in a match over a connection.

use std::net::TcpStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sim::map::Map;
use sim::side::{Order, Side};
use split::audit::{audit, Report, Reveal, Shown, Transcript, Verdict};
use split::sign::Entry;
use split::{Keys, Seat, Settings};

use crate::frame::Kind;
use crate::line::Line;
use crate::Stop;

const SETUP_MAGIC: &[u8] = b"psi-rts setup v1\n";

/// What the host means to play, sent before anything else. The joiner plays it or leaves; the greetings that
/// follow hold both players to the same map and settings under their signatures.
///
/// ```text
/// "psi-rts setup v1\n", block u32, sight room u32, held room u32, the wait limit in milliseconds u32,
/// the map's length u32, the map as text
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setup {
    pub map: Map,
    pub settings: Settings,
    /// The time allowed for a turn, across all of its exchanges.
    pub limit: Duration,
}

impl Setup {
    /// A turn includes local sight calculations as well as replies from the peer.
    fn check_limit(limit: Duration) -> Result<(), Stop> {
        if !(Duration::from_secs(1)..=Duration::from_secs(600)).contains(&limit) {
            return Err(Stop::Wrong("a turn limit under one second or over ten minutes".into()));
        }
        Ok(())
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = SETUP_MAGIC.to_vec();
        let map = self.map.text();
        for n in [
            self.settings.block as u32,
            self.settings.sight_room as u32,
            self.settings.held_room as u32,
            self.limit.as_millis().min(u32::MAX as u128) as u32,
            map.len() as u32,
        ] {
            out.extend_from_slice(&n.to_le_bytes());
        }
        out.extend_from_slice(map.as_bytes());
        out
    }

    /// Reads a setup, refusing one that could not be a match of this game: this comes from a stranger.
    pub fn decode(bytes: &[u8]) -> Result<Setup, Stop> {
        let wrong = |why: &str| Stop::Wrong(format!("the setup: {why}"));
        let rest = bytes.strip_prefix(SETUP_MAGIC).ok_or_else(|| wrong("not this game, or not this version"))?;
        if rest.len() < 20 {
            return Err(wrong("cut short"));
        }
        let number = |at: usize| u32::from_le_bytes([rest[at], rest[at + 1], rest[at + 2], rest[at + 3]]);
        let (block, sight_room, held_room, limit, length) = (number(0), number(4), number(8), number(12), number(16));
        if !(1..=16).contains(&block) || !(1..=4096).contains(&sight_room) || !(1..=4096).contains(&held_room) {
            return Err(wrong("settings no match is played with"));
        }
        let limit = Duration::from_millis(limit as u64);
        Self::check_limit(limit)?;
        if rest.len() != 20 + length as usize {
            return Err(wrong("not as long as it says"));
        }
        let text = std::str::from_utf8(&rest[20..]).map_err(|_| wrong("the map is not text"))?;
        let map = Map::parse(text).map_err(|why| wrong(&why))?;
        if map.width > 256 || map.height > 256 {
            return Err(wrong("a map larger than any this game plays"));
        }
        Ok(Setup {
            map,
            settings: Settings { block: block as i32, sight_room: sight_room as usize, held_room: held_room as usize },
            limit,
        })
    }
}

/// One machine's seat in a match with another machine. It holds what a [`split::Half`] holds and the
/// connection, and keeps the record of the match as [`split::Duel`] does, in the same order, so that the two
/// machines' records are the same bytes and either can be audited.
pub struct Match {
    seat: Seat,
    line: Line,
    setup: Setup,
    keys: Keys,
    hellos: [Vec<u8>; 2],
    /// The other player's turn message from the end of the last turn.
    last: Option<Vec<u8>>,
    entries: Vec<Entry>,
    orders: Vec<Vec<Order>>,
    conceded: bool,
    /// What the other player showed after the match, under its signature.
    shown: Option<Shown>,
    /// This machine's own work on the last sight test, apart from waiting.
    pub work: Duration,
}

impl Match {
    /// Hosts a match on a connection just accepted: says what is to be played, and takes the first seat.
    pub fn host(stream: TcpStream, setup: Setup, keys: Keys) -> Result<Match, Stop> {
        Setup::check_limit(setup.limit)?;
        let mut line = Line::new(stream).map_err(|error| Stop::Gone(error.to_string()))?;
        line.send_until(Kind::Setup, &setup.encode(), Instant::now() + setup.limit)?;
        Match::greet(line, setup, 0, keys)
    }

    /// Joins the match the host at the other end of a connection offers, and takes the second seat.
    pub fn join(stream: TcpStream, keys: Keys) -> Result<Match, Stop> {
        let mut line = Line::new(stream).map_err(|error| Stop::Gone(error.to_string()))?;
        let setup = Setup::decode(&line.take(Kind::Setup, Duration::from_secs(10))?)?;
        Match::greet(line, setup, 1, keys)
    }

    fn greet(mut line: Line, setup: Setup, player: usize, keys: Keys) -> Result<Match, Stop> {
        let mut seat = Seat::new(Arc::new(setup.map.clone()), player, keys, setup.settings);
        let theirs = line.exchange(Kind::Hello, seat.hello(), Instant::now() + setup.limit)?;
        seat.meet(&theirs)?;
        let mine = seat.hello().to_vec();
        let hellos = if player == 0 { [mine, theirs] } else { [theirs, mine] };
        Ok(Match {
            seat,
            line,
            setup,
            keys,
            hellos,
            last: None,
            entries: Vec::new(),
            orders: Vec::new(),
            conceded: false,
            shown: None,
            work: Duration::ZERO,
        })
    }

    pub fn setup(&self) -> &Setup {
        &self.setup
    }

    /// Which seat this machine has: 0 for the host, 1 for the joiner.
    pub fn player(&self) -> usize {
        self.seat.side().player
    }

    /// This machine's own half of the game.
    pub fn side(&self) -> &Side {
        self.seat.side()
    }

    /// The number of the turn about to be played.
    pub fn turn_number(&self) -> u32 {
        self.seat.half().turn()
    }

    /// The bytes this machine has sent.
    pub fn sent(&self) -> u64 {
        self.line.sent
    }

    /// Whether this player has lost its last building.
    pub fn lost(&self) -> bool {
        self.seat.half().lost()
    }

    /// Whether the other player has said, under its signature, that it has lost its last building.
    pub fn won(&self) -> bool {
        self.conceded
    }

    fn record(&mut self, first: &[u8], second: &[u8]) {
        self.entries.extend(Entry::of(first));
        self.entries.extend(Entry::of(second));
    }

    /// One turn, with this player's orders for each of its ticks. Returns whether it was a sight turn. The
    /// exchanges share one deadline from the start of the turn. Local work counts against it, but
    /// is only checked at I/O boundaries. On [`Stop::Silent`] the match is over.
    pub fn turn(&mut self, orders: &[Vec<Order>]) -> Result<bool, Stop> {
        let first = self.player() == 0;
        let started = Instant::now();
        let deadline = started + self.setup.limit;
        let ask = self.seat.start_turn(self.last.take().as_deref())?;
        let mut work = started.elapsed();
        let sight = ask.is_some();
        if let Some(ask) = ask {
            let their_ask = self.line.exchange(Kind::Ask, &ask, deadline)?;
            let started = Instant::now();
            let answer = self.seat.answer(&their_ask)?;
            work += started.elapsed();
            let their_answer = self.line.exchange(Kind::Answer, &answer, deadline)?;
            let started = Instant::now();
            self.seat.see(&their_answer)?;
            self.work = work + started.elapsed();
            // The record's order: the first player's ask, the second's, the second's answer, the first's.
            if first {
                self.record(&ask, &their_ask);
                self.record(&their_answer, &answer);
            } else {
                self.record(&their_ask, &ask);
                self.record(&answer, &their_answer);
            }
        }
        let mine = self.seat.end_turn(orders)?;
        let theirs = self.line.exchange(Kind::Turn, &mine, deadline)?;
        self.conceded = self.seat.concedes(&theirs)?;
        if first {
            self.record(&mine, &theirs);
        } else {
            self.record(&theirs, &mine);
        }
        self.orders.extend(orders.iter().cloned());
        self.last = Some(theirs);
        Ok(sight)
    }

    /// The record of the match so far. Both machines keep the same one.
    pub fn transcript(&self) -> Transcript {
        Transcript {
            map: self.setup.map.clone(),
            settings: self.setup.settings,
            hellos: self.hellos.clone(),
            entries: self.entries.clone(),
        }
    }

    /// What this player shows after the match: its master key and its orders.
    pub fn reveal(&self) -> Reveal {
        Reveal { master: self.keys.master, orders: self.orders.clone() }
    }

    /// What the other player showed, once [`Match::finish`] has taken it.
    pub fn shown(&self) -> Option<&Reveal> {
        self.shown.as_ref().map(|shown| &shown.reveal)
    }

    /// What this player shows, under its signature, so that the other player or a judge can hand it on.
    pub fn show(&self) -> Shown {
        let reveal = self.reveal();
        let signature = self.seat.sign_reveal(&reveal.encode()).expect("the players have greeted");
        Shown { player: self.player() as u8, reveal, signature }
    }

    /// This player's name to a judge: the public half of its signing key.
    pub fn name(&self) -> [u8; 32] {
        self.keys.public()
    }

    /// The match as this machine reports it to a judge: the record, what this player shows, and what the
    /// other player showed if it did. Once this is sent the master key is out: no more turns.
    pub fn report(&self) -> Report {
        let mut shown = vec![self.show()];
        shown.extend(self.shown.clone());
        Report { transcript: self.transcript(), shown }
    }

    /// After the last turn: shows the other machine this player's master key and orders, takes the other
    /// player's, and audits the match. No more turns can be played once the key is out.
    pub fn finish(&mut self) -> Result<Verdict, Stop> {
        let shown = Shown::decode(&self.line.exchange(
            Kind::Reveal,
            &self.show().encode(),
            Instant::now() + self.setup.limit,
        )?)?;
        if shown.player as usize == self.player() || !shown.signed_for(&self.transcript()) {
            return Err(Stop::Match(split::Error::Signature));
        }
        let (mine, theirs) = (self.reveal(), shown.reveal.clone());
        let reveals = if self.player() == 0 { [mine, theirs] } else { [theirs, mine] };
        self.shown = Some(shown);
        Ok(audit(&self.transcript(), &reveals))
    }
}
