//! One player's machine, for the browser page.
//!
//! The page runs this twice, each copy in a worker of its own with its own memory: one for each player. A copy
//! holds what a machine in a real match holds, a [`split::Seat`] and the picture of its side, and learns of the
//! other player only through the bytes the page carries across, which are the bytes two machines would send.
//! The page is the wire, and shows what passes.
//!
//! [`Machine`] is the whole of it and is tested as plain code. The functions at the foot are its doors for the
//! browser: bytes go in through [`buffer`], come out at [`out`], and a call returns how many came out, or -1
//! with the reason there as text.

use std::cell::RefCell;
use std::sync::Arc;

use play::canvas::Canvas;
use play::look::{self, Info, Motion};
use play::score::{outcome_of, Costs};
use play::ui::{Input, Key, Ui};
use sim::bot::Bot;
use sim::mapgen;
use sim::side::{Order, Sighting};
use sim::TICKS_PER_TURN;
use split::audit::{audit, Reveal, Sent, Transcript, Verdict};
use split::sign::Entry;
use split::{Hack, Keys, Seat, Settings, CHEATS};

pub struct Machine {
    seat: Seat,
    bot: Bot,
    /// Whether the scripted player gives this side's orders. The person's clicks are taken either way.
    pub scripted: bool,
    ui: Ui,
    canvas: Canvas,
    motion: Motion,
    pending: Vec<Order>,
    /// The master key and every order given, tick by tick: what this player shows when the match is over.
    master: [u8; 32],
    orders: Vec<Vec<Order>>,
    settings: Settings,
    costs: Costs,
    spent_ms: f32,
    /// How the match stands, as [`play::score::outcome_of`] reads it.
    pub state: u8,
    pub follow: bool,
    rgba: Vec<u8>,
}

impl Machine {
    /// A machine for `player` (0 or 1) on the map of that number, with sight tested on blocks of `block` tiles
    /// (1 or 2). `secrets` is 64 bytes from the browser's source of randomness: the master key and the signing
    /// key.
    pub fn new(
        player: usize,
        map: usize,
        block: u32,
        style: u32,
        secrets: &[u8],
        size: (i32, i32),
    ) -> Result<Machine, String> {
        let (name, _, _) = mapgen::MAPS.get(map).ok_or("no such map")?;
        let map = Arc::new(mapgen::named(name).ok_or("no such map")?);
        let settings = match block {
            1 => Settings::TILES,
            2 => Settings::BLOCKS,
            _ => return Err("sight is tested on tiles (1) or blocks of two (2)".to_string()),
        };
        let (master, signing) = secrets.split_at_checked(32).ok_or("64 bytes of secrets are needed")?;
        let master: [u8; 32] = master.try_into().map_err(|_| "64 bytes of secrets are needed")?;
        let keys = Keys { master, signing: signing.try_into().map_err(|_| "64 bytes of secrets are needed")? };
        if player > 1 {
            return Err("there are two players".to_string());
        }
        let seat = Seat::new(map, player, keys, settings);
        let ui = Ui::new(size, seat.side());
        Ok(Machine {
            seat,
            bot: Bot::new(style),
            scripted: true,
            ui,
            canvas: Canvas::new(size.0, size.1),
            motion: Motion::default(),
            pending: Vec::new(),
            master,
            orders: Vec::new(),
            settings,
            costs: Costs::default(),
            spent_ms: 0.0,
            state: 0,
            follow: true,
            rgba: Vec::new(),
        })
    }

    pub fn seat(&mut self) -> &mut Seat {
        &mut self.seat
    }

    /// Ends the turn with the scripted player's orders, if it is playing, and the person's.
    pub fn end_turn(&mut self) -> Result<Vec<u8>, split::Error> {
        let mut orders = std::mem::take(&mut self.pending);
        if self.scripted {
            orders.extend(self.bot.orders(self.seat.side()));
        }
        let mut ticks = vec![orders];
        ticks.resize(TICKS_PER_TURN as usize, Vec::new());
        let message = self.seat.end_turn(&ticks)?;
        self.orders.extend(ticks);
        Ok(message)
    }

    /// What this player shows once the match is over: its master key and its orders. The signing key stays.
    pub fn reveal(&self) -> Vec<u8> {
        Reveal { master: self.master, orders: self.orders.clone() }.encode()
    }

    /// Everything this player has, each as the other machine would hold it had it been shown it
    /// ([`Sighting::image`]): what a search of the other machine's memory looks for.
    pub fn census(&self) -> Vec<u8> {
        let things = self.seat.side().entities();
        things.flat_map(|e| Sighting { id: e.id, kind: e.kind, cell: e.cell, hp: e.hp }.image()).collect()
    }

    /// The ids of the enemy things this machine holds: in sight, given away by firing, or buildings remembered.
    pub fn known(&self) -> Vec<u8> {
        let side = self.seat.side();
        let mut ids: Vec<u32> = side.known_units().iter().chain(side.ghosts()).map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        ids.into_iter().flat_map(u32::to_le_bytes).collect()
    }

    /// Makes this a hacked client from now on: one of [`split::CHEATS`], or honest again for any other name.
    /// It is here so the page can show the audit catching it.
    pub fn hack(&mut self, name: &str) {
        let hack = Hack::named(name, self.seat.side()).unwrap_or_default();
        self.seat.half_mut().hack(hack);
    }

    /// What the person did at this machine's picture.
    pub fn input(&mut self, input: Input) {
        if matches!(input, Input::LeftDown | Input::RightDown | Input::Key(..)) {
            // Once the person takes the view in hand it stays where they put it.
            self.follow = false;
        }
        if let Input::Size(width, height) = input {
            self.canvas = Canvas::new(width, height);
        }
        let orders = self.ui.input(input, self.seat.side());
        self.pending.extend(orders);
    }

    /// Notes what the last sight test cost this machine, and what it has sent for each second of play.
    pub fn cost(&mut self, test_ms: f32, sent_a_second: f32) {
        if test_ms > 0.0 {
            self.spent_ms += test_ms;
            self.costs.tests += 1;
            self.costs.last_ms = test_ms;
            self.costs.mean_ms = self.spent_ms / self.costs.tests as f32;
        }
        self.costs.sent_a_second = sent_a_second;
    }

    /// The picture of this side at `now` milliseconds, four bytes a pixel: red, green, blue, and full strength.
    pub fn draw(&mut self, now: u64) -> &[u8] {
        let side = self.seat.side();
        self.ui.prune(side);
        if self.follow && self.scripted {
            // Follow the newest fighting unit, as the pictures of matches do.
            let army = side.entities().filter(|e| e.kind.stats().weapon.is_some() && !e.kind.is_building());
            if let Some(unit) = army.max_by_key(|e| e.id) {
                self.ui.look_at(side.map(), unit.cell);
            }
        }
        self.ui.scroll(side.map(), 12);
        let outcome = outcome_of(self.state);
        let info =
            Info { costs: self.costs, settings: self.settings, outcome: outcome.as_ref(), note: None, caption: None };
        look::draw(&mut self.canvas, side, &self.ui, &info, &mut self.motion, now);
        self.rgba.clear();
        for pixel in &self.canvas.pixels {
            self.rgba.extend_from_slice(&[(pixel >> 16) as u8, (pixel >> 8) as u8, *pixel as u8, 255]);
        }
        &self.rgba
    }
}

/// Someone who watched the wire. It keeps the record of a match as any watcher can, a hash and a signature for
/// each message that crossed, and when both players have shown their keys and orders it plays both machines
/// again and says whether each message was the one an honest machine sends.
#[derive(Default)]
pub struct Referee {
    entries: Vec<Entry>,
}

impl Referee {
    /// Notes a message as it crosses. They must come in the order of a turn: both asks, the second player's
    /// answer and the first's, then both turn messages.
    pub fn witness(&mut self, signed: &[u8]) -> Result<(), String> {
        self.entries.push(Entry::of(signed).ok_or("a message too short to be signed")?);
        Ok(())
    }

    /// The verdict on the match so far, from both greetings and what both players showed.
    pub fn judge(&self, map: usize, block: u32, hellos: [&[u8]; 2], shown: [&[u8]; 2]) -> Result<Verdict, String> {
        let (name, _, _) = mapgen::MAPS.get(map).ok_or("no such map")?;
        let map = mapgen::named(name).ok_or("no such map")?;
        let settings = if block == 1 { Settings::TILES } else { Settings::BLOCKS };
        let reveal = |bytes| Reveal::decode(bytes).map_err(|error| error.to_string());
        let reveals = [reveal(shown[0])?, reveal(shown[1])?];
        let hellos = hellos.map(<[u8]>::to_vec);
        Ok(audit(&Transcript { map, settings, hellos, entries: self.entries.clone() }, &reveals))
    }
}

/// Searches a machine's whole memory for the things in a census ([`Machine::census`]): for each, where a
/// sighting of that thing on that tile lies, if anywhere. A find means the machine was shown the thing there;
/// its health is not compared, since a building remembered may have been hit since.
pub fn search(memory: &[u8], census: &[u8]) -> Vec<Option<usize>> {
    let wanted: Vec<&[u8]> = census.chunks_exact(20).collect();
    let mut found = vec![None; wanted.len()];
    // A machine built for a browser lays numbers on addresses that divide by four.
    for at in (0..memory.len().saturating_sub(19)).step_by(4) {
        let here = &memory[at..at + 20];
        for (image, found) in wanted.iter().zip(&mut found) {
            let same = |part: std::ops::Range<usize>| here[part.clone()] == image[part];
            if found.is_none() && same(Sighting::IMAGE_WHICH) && same(Sighting::IMAGE_WHERE) {
                *found = Some(at);
            }
        }
    }
    found
}

/// A verdict in seven bytes for the page: what it is, two small numbers, and a turn or an entry.
///
/// 0 honest (whether the first player lost, whether the second did, turns), 1 fraud (player, the message: 0 ask,
/// 1 answer, 2 turn message; the turn), 2 a wrong key (player), 3 a bad signature (entry), 4 a record that
/// cannot be used, 5 no room (player, turn).
pub fn verdict_bytes(verdict: &Verdict) -> Vec<u8> {
    let (what, a, b, number) = match *verdict {
        Verdict::Honest { turns, lost } => (0, lost[0] as u8, lost[1] as u8, turns),
        Verdict::Fraud { player, turn, message } => {
            let message = match message {
                Sent::Ask => 0,
                Sent::Answer => 1,
                Sent::Turn => 2,
            };
            (1, player as u8, message, turn)
        }
        Verdict::WrongKey { player } => (2, player as u8, 0, 0),
        Verdict::BadSignature { entry } => (3, 0, 0, entry as u32),
        Verdict::BadRecord(_) => (4, 0, 0, 0),
        Verdict::NoRoom { player, turn } => (5, player as u8, 0, turn),
    };
    let mut bytes = vec![what, a, b];
    bytes.extend_from_slice(&number.to_le_bytes());
    bytes
}

/// Splits bytes into parts that each came with their length before them, four bytes, low byte first.
fn parts(mut bytes: &[u8]) -> Option<Vec<&[u8]>> {
    let mut found = Vec::new();
    while !bytes.is_empty() {
        let (length, rest) = bytes.split_at_checked(4)?;
        let (part, rest) = rest.split_at_checked(u32::from_le_bytes(length.try_into().ok()?) as usize)?;
        found.push(part);
        bytes = rest;
    }
    Some(found)
}

thread_local! {
    static REFEREE: RefCell<Referee> = RefCell::new(Referee::default());
    static MACHINE: RefCell<Option<Machine>> = const { RefCell::new(None) };
    static IN: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Puts bytes, or a failure's reason, where the page can read them, and returns what the call returns.
fn give<E: ToString>(result: Result<Vec<u8>, E>) -> i32 {
    OUT.with_borrow_mut(|out| match result {
        Ok(bytes) => {
            *out = bytes;
            out.len() as i32
        }
        Err(error) => {
            *out = error.to_string().into_bytes();
            -1
        }
    })
}

fn with<E: ToString>(run: impl FnOnce(&mut Machine, &[u8]) -> Result<Vec<u8>, E>) -> i32 {
    let result = MACHINE.with_borrow_mut(|machine| match machine {
        Some(machine) => IN.with_borrow(|bytes| run(machine, bytes).map_err(|error| error.to_string())),
        None => Err("no match has begun".to_string()),
    });
    give(result)
}

/// Room for `length` bytes for the next call to read; the page writes them at the address returned.
#[no_mangle]
pub extern "C" fn buffer(length: usize) -> *mut u8 {
    IN.with_borrow_mut(|bytes| {
        bytes.clear();
        bytes.resize(length, 0);
        bytes.as_mut_ptr()
    })
}

/// Where the last call's bytes are.
#[no_mangle]
pub extern "C" fn out() -> *const u8 {
    OUT.with_borrow(|bytes| bytes.as_ptr())
}

/// How many bytes the last call left there: of use after a failure, when the call itself returned -1.
#[no_mangle]
pub extern "C" fn out_length() -> usize {
    OUT.with_borrow(|bytes| bytes.len())
}

/// Begins a match. Reads 64 secret bytes; gives this player's greeting.
#[no_mangle]
pub extern "C" fn begin(player: u32, map: u32, block: u32, style: u32, width: i32, height: i32) -> i32 {
    let made =
        IN.with_borrow(|secrets| Machine::new(player as usize, map as usize, block, style, secrets, (width, height)));
    give(made.map(|machine| {
        let hello = machine.seat.hello().to_vec();
        MACHINE.set(Some(machine));
        hello
    }))
}

/// Reads the other player's greeting.
#[no_mangle]
pub extern "C" fn meet() -> i32 {
    with(|machine, theirs| machine.seat.meet(theirs).map(|()| Vec::new()))
}

/// Starts a turn. Reads the other player's last turn message if `have` is not 0; gives this player's ask on a
/// sight turn, and nothing otherwise.
#[no_mangle]
pub extern "C" fn start_turn(have: u32) -> i32 {
    with(|machine, last| machine.seat.start_turn((have != 0).then_some(last)).map(Option::unwrap_or_default))
}

/// Reads the other player's ask; gives the answer.
#[no_mangle]
pub extern "C" fn answer() -> i32 {
    with(|machine, ask| machine.seat.answer(ask))
}

/// Reads the other player's answer, and so sees what is in sight.
#[no_mangle]
pub extern "C" fn see() -> i32 {
    with(|machine, answer| machine.seat.see(answer).map(|_| Vec::new()))
}

/// Ends the turn; gives this player's turn message.
#[no_mangle]
pub extern "C" fn end_turn() -> i32 {
    with(|machine, _| machine.end_turn())
}

/// Reads the other player's turn message; gives one byte: 1 if it says that player has lost.
#[no_mangle]
pub extern "C" fn concedes() -> i32 {
    with(|machine, theirs| machine.seat.concedes(theirs).map(|lost| vec![lost as u8]))
}

/// Gives what this player shows when the match is over: its master key and its orders.
#[no_mangle]
pub extern "C" fn reveal() -> i32 {
    with(|machine, _| Ok::<_, String>(machine.reveal()))
}

/// Makes this a hacked client from now on: `cheat` counts from 1 along [`split::CHEATS`], and 0 is honest.
#[no_mangle]
pub extern "C" fn hack(cheat: u32) {
    let name = (cheat as usize).checked_sub(1).and_then(|at| CHEATS.get(at)).copied().unwrap_or("");
    MACHINE.with_borrow_mut(|machine| {
        if let Some(machine) = machine {
            machine.hack(name);
        }
    });
}

/// For the referee's worker: forgets the last match's record.
#[no_mangle]
pub extern "C" fn referee_begin() {
    REFEREE.set(Referee::default());
}

/// For the referee's worker: reads a message as it crosses and notes it in the record.
#[no_mangle]
pub extern "C" fn witness() -> i32 {
    give(IN.with_borrow(|signed| REFEREE.with_borrow_mut(|referee| referee.witness(signed))).map(|()| Vec::new()))
}

/// For the referee's worker: reads both greetings and what both players showed, each with its length before
/// it; gives the verdict as [`verdict_bytes`] writes it.
#[no_mangle]
pub extern "C" fn judge(map: u32, block: u32) -> i32 {
    let verdict = IN.with_borrow(|bytes| match parts(bytes).as_deref() {
        Some(&[first, second, shown, also]) => {
            REFEREE.with_borrow(|referee| referee.judge(map as usize, block, [first, second], [shown, also]))
        }
        _ => Err("two greetings and two reveals are needed".to_string()),
    });
    give(verdict.map(|verdict| verdict_bytes(&verdict)))
}

/// Gives everything this player has, twenty bytes a thing, as [`Machine::census`] writes it.
#[no_mangle]
pub extern "C" fn census() -> i32 {
    with(|machine, _| Ok::<_, String>(machine.census()))
}

/// Gives the ids of the enemy things this machine holds, four bytes each.
#[no_mangle]
pub extern "C" fn known() -> i32 {
    with(|machine, _| Ok::<_, String>(machine.known()))
}

/// For the referee's worker: reads a census and then a machine's memory, each with its length before it; gives
/// for each thing of the census the address it was found at, four bytes, or all ones if it was not found.
#[no_mangle]
pub extern "C" fn scan() -> i32 {
    let found = IN.with_borrow(|bytes| match parts(bytes).as_deref() {
        Some(&[census, memory]) => Ok(search(memory, census)),
        _ => Err("a census and a memory are needed".to_string()),
    });
    give(found.map(|found| {
        found.into_iter().flat_map(|at| at.map_or(u32::MAX, |at| at as u32).to_le_bytes()).collect::<Vec<u8>>()
    }))
}

/// 1 if this player has lost its last building.
#[no_mangle]
pub extern "C" fn lost() -> i32 {
    MACHINE.with_borrow(|machine| machine.as_ref().is_some_and(|m| m.seat.half().lost()) as i32)
}

/// How the match stands for this player (1 won, 2 lost, 3 a draw), whether the scripted player plays this
/// side, and whether the view follows the army.
#[no_mangle]
pub extern "C" fn set(state: u32, scripted: u32, follow: u32) {
    MACHINE.with_borrow_mut(|machine| {
        if let Some(machine) = machine {
            (machine.state, machine.scripted, machine.follow) = (state as u8, scripted != 0, follow != 0);
        }
    });
}

#[no_mangle]
pub extern "C" fn cost(test_ms: f32, sent_a_second: f32) {
    MACHINE.with_borrow_mut(|machine| {
        if let Some(machine) = machine {
            machine.cost(test_ms, sent_a_second);
        }
    });
}

/// What the person did: 0 the mouse at `(a, b)`, 1 and 2 the left button down and up, 3 the right button down,
/// 4 a key (`a` from 0: left, right, up, down, stop, harvest, cancel; `b` 1 for down), 5 the picture's size.
#[no_mangle]
pub extern "C" fn input(kind: u32, a: i32, b: i32) {
    let keys = [Key::Left, Key::Right, Key::Up, Key::Down, Key::Stop, Key::Harvest, Key::Cancel];
    let input = match kind {
        0 => Input::Mouse(a, b),
        1 => Input::LeftDown,
        2 => Input::LeftUp,
        3 => Input::RightDown,
        4 => match keys.get(a as usize) {
            Some(key) => Input::Key(*key, b != 0),
            None => return,
        },
        5 if (1..=4096).contains(&a) && (1..=4096).contains(&b) => Input::Size(a, b),
        _ => return,
    };
    MACHINE.with_borrow_mut(|machine| {
        if let Some(machine) = machine {
            machine.input(input);
        }
    });
}

/// Draws this side; gives the picture, four bytes a pixel.
#[no_mangle]
pub extern "C" fn draw(now: f64) -> i32 {
    with(|machine, _| Ok::<_, String>(machine.draw(now.max(0.0) as u64).to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::kinds::Kind;

    #[test]
    fn two_machines_play_through_bytes_alone_and_each_draws_its_own_side() {
        let mut machines = [0, 1]
            .map(|player| Machine::new(player, 0, 2, player as u32 * 2, &[player as u8 + 1; 64], (640, 400)).unwrap());
        let hellos = [0, 1].map(|player| machines[player].seat().hello().to_vec());
        for player in 0..2 {
            machines[player].seat().meet(&hellos[1 - player]).unwrap();
        }
        let mut last: [Option<Vec<u8>>; 2] = [None, None];
        for _ in 0..40 {
            let asks = [0, 1].map(|p| machines[p].seat().start_turn(last[1 - p].as_deref()).unwrap());
            if let [Some(first), Some(second)] = &asks {
                let answers = [machines[1].seat().answer(first).unwrap(), machines[0].seat().answer(second).unwrap()];
                for player in 0..2 {
                    machines[player].seat().see(&answers[player]).unwrap();
                }
            }
            last = [0, 1].map(|p| Some(machines[p].end_turn().unwrap()));
            assert!(!machines[0].seat().concedes(last[1].as_ref().unwrap()).unwrap());
        }
        // The scripted players have spent money, and each picture is of its own side: all four bytes a pixel,
        // and not the same picture.
        assert!(machines[0].seat().side().money < sim::kinds::START_MONEY);
        machines[0].cost(30.0, 80_000.0);
        let pictures = [0, 1].map(|player| machines[player].draw(200).to_vec());
        assert_eq!(pictures[0].len(), 640 * 400 * 4);
        assert!(pictures[0].chunks(4).all(|pixel| pixel[3] == 255));
        assert_ne!(pictures[0], pictures[1]);

        // The person takes the view in hand, and the picture follows the size it is given. A turn cannot be
        // ended twice.
        machines[0].scripted = false;
        machines[0].input(Input::Size(800, 500));
        assert_eq!(machines[0].draw(400).len(), 800 * 500 * 4);
        assert!(machines[0].follow);
        machines[0].input(Input::Mouse(100, 100));
        machines[0].input(Input::LeftDown);
        machines[0].input(Input::LeftUp);
        assert!(!machines[0].follow, "the view stays where the person put it");
        machines[0].end_turn().unwrap_err();
    }

    #[test]
    fn a_machine_is_not_made_from_nonsense() {
        assert!(Machine::new(0, 99, 2, 0, &[1; 64], (640, 400)).is_err());
        assert!(Machine::new(0, 0, 3, 0, &[1; 64], (640, 400)).is_err());
        assert!(Machine::new(2, 0, 2, 0, &[1; 64], (640, 400)).is_err());
        assert!(Machine::new(0, 0, 2, 0, &[1; 40], (640, 400)).is_err());
    }

    /// Plays `turns` turns between two scripted machines with a referee watching, the second machine turning
    /// to a hacked client at `from` if a cheat is named, and returns the referee's verdict.
    fn watched(turns: u32, cheat: Option<(&str, u32)>) -> Verdict {
        let mut machines = [0, 1]
            .map(|player| Machine::new(player, 0, 2, player as u32 * 2, &[player as u8 + 7; 64], (320, 200)).unwrap());
        let hellos = [0, 1].map(|player| machines[player].seat().hello().to_vec());
        for player in 0..2 {
            machines[player].seat().meet(&hellos[1 - player]).unwrap();
        }
        let mut referee = Referee::default();
        let mut last: [Option<Vec<u8>>; 2] = [None, None];
        for turn in 0..turns {
            if let Some((name, from)) = cheat {
                if turn == from {
                    machines[1].hack(name);
                }
            }
            let asks = [0, 1].map(|p| machines[p].seat().start_turn(last[1 - p].as_deref()).unwrap());
            if let [Some(first), Some(second)] = &asks {
                let answers = [machines[0].seat().answer(second).unwrap(), machines[1].seat().answer(first).unwrap()];
                for message in [first, second, &answers[1], &answers[0]] {
                    referee.witness(message).unwrap();
                }
                for player in 0..2 {
                    machines[player].seat().see(&answers[1 - player]).unwrap();
                }
            }
            last = [0, 1].map(|p| Some(machines[p].end_turn().unwrap()));
            for message in last.iter().flatten() {
                referee.witness(message).unwrap();
            }
        }
        let shown = [machines[0].reveal(), machines[1].reveal()];
        referee.judge(0, 2, [&hellos[0], &hellos[1]], [&shown[0], &shown[1]]).unwrap()
    }

    #[test]
    fn the_referee_finds_an_honest_match_honest_and_names_the_hacked_client() {
        assert_eq!(watched(12, None), Verdict::Honest { turns: 12, lost: [false, false] });
        let verdict = watched(12, Some(("peek", 6)));
        assert_eq!(verdict, Verdict::Fraud { player: 1, turn: 6, message: Sent::Ask });
        assert_eq!(verdict_bytes(&verdict), [1, 1, 0, 6, 0, 0, 0]);
        assert!(matches!(watched(12, Some(("mint", 5))), Verdict::Fraud { player: 1, turn: 5, message: Sent::Turn }));
    }

    #[test]
    fn parts_are_read_by_their_lengths_and_a_short_one_is_refused() {
        assert_eq!(parts(&[2, 0, 0, 0, 9, 8, 0, 0, 0, 0]), Some(vec![&[9u8, 8][..], &[][..]]));
        assert_eq!(parts(&[3, 0, 0, 0, 9, 8]), None);
        assert_eq!(parts(&[1, 0]), None);
    }

    #[test]
    fn a_sighting_lies_in_memory_as_its_image_says() {
        use std::mem::{offset_of, size_of};
        assert_eq!(size_of::<Sighting>(), 20);
        assert_eq!(offset_of!(Sighting, id), 0);
        assert_eq!(offset_of!(Sighting, kind), 4);
        assert_eq!(offset_of!(Sighting, cell), 8);
        assert_eq!(offset_of!(Sighting, hp), 16);
        assert_eq!((offset_of!(sim::Cell, x), offset_of!(sim::Cell, y), size_of::<Kind>()), (0, 4, 1));
        let tank = Sighting { id: 7, kind: Kind::Tank, cell: sim::Cell::new(40, 9), hp: 300 };
        assert_eq!(tank.image(), [7, 0, 0, 0, Kind::Tank as u8, 0, 0, 0, 40, 0, 0, 0, 9, 0, 0, 0, 44, 1, 0, 0]);
    }

    #[test]
    fn a_search_finds_a_thing_only_where_it_is_held_on_that_tile() {
        let thing = |id, x| Sighting { id, kind: Kind::Tank, cell: sim::Cell::new(x, 9), hp: 300 };
        let census: Vec<u8> = [thing(7, 40), thing(8, 41), thing(9, 42)].iter().flat_map(Sighting::image).collect();
        let mut memory = vec![0xaa; 64];
        // The first is held, with other filler and less health; the second is held on another tile.
        let mut held = thing(7, 40).image();
        held[5..8].copy_from_slice(&[1, 2, 3]);
        held[16] = 9;
        memory.extend_from_slice(&held);
        memory.extend_from_slice(&[0xbb; 12]);
        memory.extend_from_slice(&thing(8, 50).image());
        // The third is there, but not where a machine would lay it.
        memory.extend_from_slice(&[0xcc; 5]);
        memory.extend_from_slice(&thing(9, 42).image());
        assert_eq!(search(&memory, &census), [Some(64), None, None]);
        assert_eq!(search(&[], &census), [None, None, None]);
    }

    #[test]
    fn a_machine_counts_what_it_has_and_knows_nothing_of_the_other_at_the_start() {
        let machine = Machine::new(1, 0, 2, 2, &[3; 64], (320, 200)).unwrap();
        let census = machine.census();
        assert_eq!(census.len(), 20);
        assert_eq!(census[4], Kind::Hq as u8);
        assert!(machine.known().is_empty());
    }
}
