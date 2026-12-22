//! The game in a window: one person against the scripted player, or against a person on another machine.
//!
//! ```text
//! cargo run --release -p play -- [map] [tiles|blocks] [--style N] [--save DIRECTORY]
//!     [--picture FILE] [--after SECONDS] [--self]
//!     [--host [ADDRESS:]PORT] [--join ADDRESS:PORT] [--limit SECONDS] [--judge ADDRESS:PORT] [--key FILE]
//!     [--watchers [ADDRESS:]PORT] [--watch ADDRESS:PORT] [--replay DIRECTORY [--from SECONDS]]
//! ```
//!
//! `--host` waits on a port for the other player and plays the map and settings given here; `--join` plays
//! whatever the host at that address offers. Either machine stops the match and claims it if the other says
//! nothing for `--limit` seconds (the host's choice, 10 unless set). When the match is played out each machine
//! shows the other its key and audits the match.
//!
//! With `--judge` the machine also reports the match to a judge (`cargo run -p judge -- serve PORT`) when it is
//! over, however it ended, and the judge audits it for itself and keeps a table. A judge knows a player by its
//! signing key, so `--key FILE` keeps one from match to match: it is made the first time, and whoever has the
//! file is that player. Without `--key` every match is played under a new name.
//!
//! `--watchers` lets other machines watch this player's half of the match as it is played, each with
//! `--watch`. `--replay` plays a saved match again with the fog lifted: Space pauses, 1 and 2 change seat, F
//! lets the fog fall or lifts it, and + and - change the speed.
//!
//! `--save` writes the record of the match when the window closes, for the `audit` command. `--picture` writes
//! the window's picture as a PNG when it closes; with `--after` the window closes by itself after that many
//! seconds of play, and with `--self` a second scripted player sits in for the person. `--picture` together
//! with `--self` and `--after` needs no window at all and plays as fast as the machine can.

use std::num::NonZeroU32;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use play::canvas::Canvas;
use play::look::{self, Info, Motion};
use play::replay::{Control, Replay};
use play::table::{Costs, Outcome, Table};
use play::ui::{Input, Key, Ui};
use sim::bot::Bot;
use sim::mapgen;
use sim::side::{Order, Side};
use sim::TICKS_PER_TURN;
use split::Settings;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

/// A turn's length in play: two ticks of a tenth of a second.
const TURN: Duration = Duration::from_millis(100 * TICKS_PER_TURN as u64);

struct Options {
    map: String,
    settings: Settings,
    style: u32,
    save: Option<PathBuf>,
    picture: Option<PathBuf>,
    after: Option<f64>,
    stand_in: bool,
    host: Option<String>,
    join: Option<String>,
    limit: f64,
    judge: Option<String>,
    key: Option<PathBuf>,
    watchers: Option<String>,
    watch: Option<String>,
    replay: Option<PathBuf>,
    from: f64,
}

fn fail(why: &str) -> ! {
    eprintln!("{why}");
    std::process::exit(2);
}

fn options() -> Options {
    let mut o = Options {
        map: "crossing".to_string(),
        settings: Settings::BLOCKS,
        style: 1,
        save: None,
        picture: None,
        after: None,
        stand_in: false,
        host: None,
        join: None,
        limit: 10.0,
        judge: None,
        key: None,
        watchers: None,
        watch: None,
        replay: None,
        from: 0.0,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| fail("an option is missing what it is set to"));
        match arg.as_str() {
            "--style" => o.style = value().parse().unwrap_or_else(|_| fail("--style takes a number")),
            "--save" => o.save = Some(value().into()),
            "--picture" => o.picture = Some(value().into()),
            "--after" => o.after = Some(value().parse().unwrap_or_else(|_| fail("--after takes seconds"))),
            "--self" => o.stand_in = true,
            "--host" => o.host = Some(value()),
            "--join" => o.join = Some(value()),
            "--judge" => o.judge = Some(value()),
            "--key" => o.key = Some(value().into()),
            "--watchers" => o.watchers = Some(value()),
            "--watch" => o.watch = Some(value()),
            "--replay" => o.replay = Some(value().into()),
            "--from" => o.from = value().parse().unwrap_or_else(|_| fail("--from takes seconds")),
            "--limit" => o.limit = value().parse().unwrap_or_else(|_| fail("--limit takes seconds")),
            "tiles" => o.settings = Settings::TILES,
            "blocks" => o.settings = Settings::BLOCKS,
            name if mapgen::named(name).is_some() => o.map = name.to_string(),
            other => {
                let names: Vec<&str> = mapgen::MAPS.iter().map(|m| m.0).collect();
                fail(&format!("{other} is not an option, tiles, blocks or a map ({})", names.join(", ")));
            }
        }
    }
    o
}

/// The match the options ask for. Hosting waits here for the other player; joining takes the host's map and
/// settings in place of this machine's.
fn table(o: &Options) -> Table {
    let keys = || match &o.key {
        Some(path) => net::lasting_keys(path).unwrap_or_else(|error| fail(&format!("{}: {error}", path.display()))),
        None => net::random_keys(),
    };
    let remote = |seat: net::Match| {
        let mut table = Table::remote(seat);
        if let Some(judge) = &o.judge {
            table.judged(judge);
        }
        table
    };
    if let Some(address) = &o.join {
        let stream = std::net::TcpStream::connect(address.as_str())
            .unwrap_or_else(|error| fail(&format!("could not reach {address}: {error}")));
        let seat = net::Match::join(stream, keys()).unwrap_or_else(|stop| fail(&stop.to_string()));
        println!("joined the match at {address} as player {}", judge::hex(&seat.name()));
        return remote(seat);
    }
    let map = mapgen::named(&o.map).unwrap_or_else(|| fail("no such map"));
    let Some(address) = &o.host else { return Table::new(map, o.settings, o.style) };
    // A port alone means every address this machine has.
    let address = if address.contains(':') { address.clone() } else { format!("0.0.0.0:{address}") };
    let listener = std::net::TcpListener::bind(address.as_str())
        .unwrap_or_else(|error| fail(&format!("could not wait on {address}: {error}")));
    println!("waiting for the other player on {address}: they run psi-rts --join THIS-MACHINE:PORT");
    let (stream, from) = listener.accept().unwrap_or_else(|error| fail(&format!("no one could join: {error}")));
    if !(0.1..=600.0).contains(&o.limit) {
        fail("--limit is between a tenth of a second and ten minutes");
    }
    let setup = net::Setup { map, settings: o.settings, limit: Duration::from_secs_f64(o.limit) };
    let seat = net::Match::host(stream, setup, keys()).unwrap_or_else(|stop| fail(&stop.to_string()));
    println!("{from} joined; this machine plays as player {}", judge::hex(&seat.name()));
    remote(seat)
}

/// What the match's thread shows the window after each turn.
#[derive(Clone)]
struct Shown {
    side: Side,
    costs: Costs,
    outcome: Option<Outcome>,
    note: Option<String>,
    caption: Option<String>,
}

/// A saved match played again, in step with the clock and the keys. Ends when the window has gone.
fn run_replay(mut replay: Replay, controls: Receiver<Control>, show: Arc<Mutex<Shown>>) {
    let mut next = Instant::now();
    loop {
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
        next = (next + TURN).max(Instant::now());
        loop {
            match controls.try_recv() {
                Ok(control) => replay.control(control),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
            }
        }
        for _ in 0..if replay.paused { 0 } else { replay.speed } {
            replay.turn();
        }
        *show.lock().unwrap_or_else(|e| e.into_inner()) = Shown {
            side: replay.view(),
            costs: Costs::default(),
            outcome: replay.outcome(),
            note: None,
            caption: Some(replay.caption()),
        };
    }
}

/// Another machine's half of a match, shown as it sends it. Ends when it stops sending.
fn run_watch(mut watching: net::Watching, show: Arc<Mutex<Shown>>) {
    loop {
        let next = watching.next(Duration::from_secs(30));
        let mut shown = show.lock().unwrap_or_else(|e| e.into_inner());
        match next {
            Ok((side, state)) => {
                shown.caption = Some(format!("WATCHING PLAYER {} LIVE: ONLY WHAT THAT PLAYER SEES", side.player + 1));
                shown.side = side;
                shown.outcome = play::table::outcome_of(state);
            }
            Err(stop) => {
                shown.caption = Some(format!("NO LONGER WATCHING: {}", stop.to_string().to_uppercase()));
                return;
            }
        }
    }
}

fn shown(table: &Table) -> Shown {
    Shown {
        caption: None,
        side: table.side().clone(),
        costs: table.costs,
        outcome: table.outcome().cloned(),
        note: table.note().map(str::to_string),
    }
}

/// Plays the match in step with the clock: a turn every fifth of a second, with whatever orders have come from
/// the window since the last. Ends when the window has gone, saving the match if asked to.
fn run(
    mut table: Table,
    orders: Receiver<Order>,
    show: Arc<Mutex<Shown>>,
    stand_in: Option<u32>,
    save: Option<PathBuf>,
) {
    let mut person = Bot::new(stand_in.unwrap_or(0));
    let mut next = Instant::now();
    loop {
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
        next = (next + TURN).max(Instant::now());
        let mut given: Vec<Order> = Vec::new();
        loop {
            match orders.try_recv() {
                Ok(order) => given.push(order),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    if let Some(directory) = &save {
                        match table.save(directory) {
                            Ok(()) => println!("saved the match to {}", directory.display()),
                            Err(error) => eprintln!("{}: {error}", directory.display()),
                        }
                    }
                    return;
                }
            }
        }
        if stand_in.is_some() {
            given.extend(person.orders(table.side()));
        }
        table.turn(given);
        *show.lock().unwrap_or_else(|e| e.into_inner()) = shown(&table);
    }
}

struct App {
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    canvas: Canvas,
    ui: Ui,
    motion: Motion,
    show: Arc<Mutex<Shown>>,
    orders: Option<Sender<Order>>,
    controls: Option<Sender<Control>>,
    settings: Settings,
    started: Instant,
    last_frame: Instant,
    after: Option<f64>,
    picture: Option<PathBuf>,
}

impl App {
    fn frame(&mut self) {
        let shown = self.show.lock().unwrap_or_else(|e| e.into_inner()).clone();
        self.ui.prune(&shown.side);
        let passed = self.last_frame.elapsed();
        self.last_frame = Instant::now();
        self.ui.scroll(shown.side.map(), (passed.as_millis() as i32).clamp(1, 100));
        let info = Info {
            costs: shown.costs,
            settings: self.settings,
            outcome: shown.outcome.as_ref(),
            note: shown.note.as_deref(),
            caption: shown.caption.as_deref(),
        };
        let now = self.started.elapsed().as_millis() as u64;
        look::draw(&mut self.canvas, &shown.side, &self.ui, &info, &mut self.motion, now);
    }

    fn input(&mut self, input: Input) {
        let side = self.show.lock().unwrap_or_else(|e| e.into_inner()).side.clone();
        for order in self.ui.input(input, &side) {
            if let Some(orders) = &self.orders {
                let _ = orders.send(order);
            }
        }
    }

    fn close(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(path) = self.picture.take() {
            self.frame();
            match std::fs::write(&path, self.canvas.png()) {
                Ok(()) => println!("wrote {}", path.display()),
                Err(error) => eprintln!("{}: {error}", path.display()),
            }
        }
        // Dropping the sender tells the match's thread the window has gone.
        self.orders = None;
        self.controls = None;
        event_loop.exit();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_title("psi-rts")
            .with_inner_size(LogicalSize::new(self.canvas.width as f64, self.canvas.height as f64));
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Rc::new(window),
            Err(error) => fail(&format!("no window: {error}")),
        };
        let surface = softbuffer::Context::new(window.clone())
            .and_then(|context| softbuffer::Surface::new(&context, window.clone()))
            .unwrap_or_else(|error| fail(&format!("nothing to draw on: {error}")));
        let size = window.inner_size();
        self.canvas = Canvas::new(size.width as i32, size.height as i32);
        self.input(Input::Size(self.canvas.width, self.canvas.height));
        self.surface = Some(surface);
        self.window = Some(window);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => self.close(event_loop),
            WindowEvent::Resized(size) => {
                self.canvas = Canvas::new(size.width as i32, size.height as i32);
                self.input(Input::Size(self.canvas.width, self.canvas.height));
            }
            WindowEvent::CursorMoved { position, .. } => self.input(Input::Mouse(position.x as i32, position.y as i32)),
            WindowEvent::MouseInput { state, button, .. } => match (button, state) {
                (MouseButton::Left, ElementState::Pressed) => self.input(Input::LeftDown),
                (MouseButton::Left, ElementState::Released) => self.input(Input::LeftUp),
                (MouseButton::Right, ElementState::Pressed) => self.input(Input::RightDown),
                _ => {}
            },
            WindowEvent::KeyboardInput { event, .. } => {
                let control = match event.physical_key {
                    PhysicalKey::Code(KeyCode::Space) => Some(Control::Pause),
                    PhysicalKey::Code(KeyCode::Digit1 | KeyCode::Numpad1) => Some(Control::Seat(0)),
                    PhysicalKey::Code(KeyCode::Digit2 | KeyCode::Numpad2) => Some(Control::Seat(1)),
                    PhysicalKey::Code(KeyCode::KeyF) => Some(Control::Fog),
                    PhysicalKey::Code(KeyCode::Equal | KeyCode::NumpadAdd) => Some(Control::Faster),
                    PhysicalKey::Code(KeyCode::Minus | KeyCode::NumpadSubtract) => Some(Control::Slower),
                    _ => None,
                };
                if let (Some(control), Some(controls), ElementState::Pressed) = (control, &self.controls, event.state) {
                    let _ = controls.send(control);
                    return;
                }
                let key = match event.physical_key {
                    PhysicalKey::Code(KeyCode::ArrowLeft | KeyCode::KeyA) => Key::Left,
                    PhysicalKey::Code(KeyCode::ArrowRight | KeyCode::KeyD) => Key::Right,
                    PhysicalKey::Code(KeyCode::ArrowUp | KeyCode::KeyW) => Key::Up,
                    PhysicalKey::Code(KeyCode::ArrowDown | KeyCode::KeyS) => Key::Down,
                    PhysicalKey::Code(KeyCode::KeyX) => Key::Stop,
                    PhysicalKey::Code(KeyCode::KeyH) => Key::Harvest,
                    PhysicalKey::Code(KeyCode::Escape) => Key::Cancel,
                    _ => return,
                };
                self.input(Input::Key(key, event.state == ElementState::Pressed));
            }
            WindowEvent::RedrawRequested => {
                self.frame();
                let (Some(surface), Some(window)) = (&mut self.surface, &self.window) else { return };
                let (Some(width), Some(height)) =
                    (NonZeroU32::new(self.canvas.width as u32), NonZeroU32::new(self.canvas.height as u32))
                else {
                    return;
                };
                let drawn = surface.resize(width, height).and_then(|()| {
                    let mut buffer = surface.buffer_mut()?;
                    if buffer.len() == self.canvas.pixels.len() {
                        buffer.copy_from_slice(&self.canvas.pixels);
                    }
                    window.pre_present_notify();
                    buffer.present()
                });
                if let Err(error) = drawn {
                    eprintln!("could not show the picture: {error}");
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.after.is_some_and(|after| self.started.elapsed().as_secs_f64() >= after) {
            self.close(event_loop);
            return;
        }
        // About thirty pictures a second.
        if let Some(window) = &self.window {
            if self.last_frame.elapsed() >= Duration::from_millis(30) {
                window.request_redraw();
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(10)));
    }
}

fn main() {
    let options = options();
    let size = (1280, 800);

    // A saved match played again, or another machine's match watched: a window with nothing to play in it.
    let looking_on = if let Some(directory) = &options.replay {
        let mut replay = Replay::load(directory).unwrap_or_else(|why| fail(&why));
        for _ in 0..(options.from.max(0.0) * 10.0) as u32 / TICKS_PER_TURN {
            replay.turn();
        }
        let first = Shown {
            side: replay.view(),
            costs: Costs::default(),
            outcome: None,
            note: None,
            caption: Some(replay.caption()),
        };
        let (settings, show) = (replay.settings, Arc::new(Mutex::new(first)));
        let (send, receive) = channel();
        let showing = show.clone();
        std::thread::spawn(move || run_replay(replay, receive, showing));
        Some((show, settings, Some(send)))
    } else if let Some(address) = &options.watch {
        let stream = std::net::TcpStream::connect(address.as_str())
            .unwrap_or_else(|error| fail(&format!("could not reach {address}: {error}")));
        let mut watching = net::Watching::join(stream).unwrap_or_else(|stop| fail(&stop.to_string()));
        let (side, _) = watching.next(Duration::from_secs(30)).unwrap_or_else(|stop| fail(&stop.to_string()));
        let first = Shown { side, costs: Costs::default(), outcome: None, note: None, caption: None };
        let (settings, show) = (watching.setup.settings, Arc::new(Mutex::new(first)));
        let showing = show.clone();
        std::thread::spawn(move || run_watch(watching, showing));
        Some((show, settings, None))
    } else {
        None
    };
    if let Some((show, settings, controls)) = looking_on {
        let ui = Ui::new(size, &show.lock().unwrap_or_else(|e| e.into_inner()).side);
        let mut app = App {
            window: None,
            surface: None,
            canvas: Canvas::new(size.0, size.1),
            ui,
            motion: Motion::default(),
            show,
            orders: None,
            controls,
            settings,
            started: Instant::now(),
            last_frame: Instant::now(),
            after: options.after,
            picture: options.picture,
        };
        let event_loop =
            EventLoop::new().unwrap_or_else(|error| fail(&format!("no screen to open a window on: {error}")));
        if let Err(error) = event_loop.run_app(&mut app) {
            fail(&format!("the window stopped: {error}"));
        }
        return;
    }

    if let Some(directory) = &options.save {
        split::save::check(directory).unwrap_or_else(|e| fail(&format!("{}: {e}", directory.display())));
    }
    let mut table = table(&options);
    if let Some(address) = &options.watchers {
        let address = if address.contains(':') { address.clone() } else { format!("0.0.0.0:{address}") };
        match table.watched(&address) {
            Ok(at) => println!("others can watch this side with psi-rts --watch THIS-MACHINE:{}", at.port()),
            Err(error) => fail(&format!("could not let watchers in on {address}: {error}")),
        }
    }
    // Against another machine the stand-in plays in the style asked for; against the scripted player that
    // style is the scripted player's.
    let stand_in_style = if options.host.is_some() || options.join.is_some() { options.style } else { 0 };

    // A picture of a match played by a stand-in, with no window: as fast as the machine can.
    if let (Some(path), Some(after), true) = (&options.picture, options.after, options.stand_in) {
        let mut person = Bot::new(stand_in_style);
        let turns = (after * 10.0) as u32 / TICKS_PER_TURN;
        let mut ui = Ui::new(size, table.side());
        let mut canvas = Canvas::new(size.0, size.1);
        let mut motion = Motion::default();
        for turn in 0..turns {
            let orders = person.orders(table.side());
            table.turn(orders);
            // Follow the stand-in's army, and keep the picture's memory of where things are up to date.
            let army: Vec<_> = table.side().entities().filter(|e| e.kind.stats().weapon.is_some()).collect();
            if let Some(unit) = army.iter().filter(|e| !e.kind.is_building()).max_by_key(|e| e.id) {
                ui.look_at(table.side().map(), unit.cell);
            }
            let info = Info {
                costs: table.costs,
                settings: table.settings,
                outcome: table.outcome(),
                note: table.note(),
                caption: None,
            };
            if turn + 3 >= turns {
                look::draw(&mut canvas, table.side(), &ui, &info, &mut motion, turn as u64 * 200);
            }
        }
        match std::fs::write(path, canvas.png()) {
            Ok(()) => println!("wrote {}", path.display()),
            Err(error) => fail(&format!("{}: {error}", path.display())),
        }
        if let Some(directory) = &options.save {
            table.save(directory).unwrap_or_else(|error| fail(&format!("{}: {error}", directory.display())));
        }
        if let Some(outcome) = table.outcome() {
            println!("{outcome:?} {}", table.note().unwrap_or(""));
        }
        return;
    }

    let settings = table.settings;
    let show = Arc::new(Mutex::new(shown(&table)));
    let (send, receive) = channel();
    let ui = Ui::new(size, table.side());
    let thread = {
        let (show, save) = (show.clone(), options.save.clone());
        let stand_in = options.stand_in.then_some(stand_in_style);
        std::thread::spawn(move || run(table, receive, show, stand_in, save))
    };
    let mut app = App {
        window: None,
        surface: None,
        canvas: Canvas::new(size.0, size.1),
        ui,
        motion: Motion::default(),
        show,
        orders: Some(send),
        controls: None,
        settings,
        started: Instant::now(),
        last_frame: Instant::now(),
        after: options.after,
        picture: options.picture,
    };
    let event_loop = EventLoop::new().unwrap_or_else(|error| fail(&format!("no screen to open a window on: {error}")));
    if let Err(error) = event_loop.run_app(&mut app) {
        fail(&format!("the window stopped: {error}"));
    }
    drop(app);
    let _ = thread.join();
}
