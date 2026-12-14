//! The picture: the map as one side knows it, that side's own things, what it has been shown of the enemy, and
//! the panel down the right.
//!
//! Everything comes from the one [`Side`] passed in. Nothing of the other side is here to be drawn but what that
//! side holds: units in sight at the last sight test, shooters that gave themselves away, and buildings
//! remembered.

use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};

use sim::kinds::Kind;
use sim::map::{Map, Terrain};
use sim::side::{footprint, Side, Task};
use sim::Cell;
use split::Settings;

use crate::canvas::{mix, text_width, Canvas, Rect};
use crate::ground::{self, Ground};
use crate::paint::Pen;
use crate::score::{Costs, Outcome};
use crate::sprites::{self, Pose, ORE};
use crate::ui::{maker, Ui, PANEL, TILE};

const BLACK: u32 = 0x000000;
const WHITE: u32 = 0xffffff;
const GROUND: u32 = 0x5f7342;
const ROCK: u32 = 0x7e7a74;
const WATER: u32 = 0x2f6f9c;
const OWN: u32 = 0x3d8bff;
const ENEMY: u32 = 0xe0483c;
const PANEL_BOX: u32 = 0x2a3038;
const TEXT: u32 = 0xe8e8e8;
const DIM: u32 = 0x8f99a3;
const GOOD: u32 = 0x5fd16a;
const GOLD: u32 = 0xf2c14e;

/// What the panel says besides what the side itself holds.
pub struct Info<'a> {
    pub costs: Costs,
    pub settings: Settings,
    pub outcome: Option<&'a Outcome>,
    /// What the audit found, for under the outcome.
    pub note: Option<&'a str>,
    /// A line across the top of the map: for a replay, or a match being watched.
    pub caption: Option<&'a str>,
}

/// A thing as it was last drawn.
#[derive(Clone, Copy)]
struct Drawn {
    /// The top left of its tile, in pixels of the map, on its way from one tile to the next.
    x: f32,
    y: f32,
    hp: i32,
    kind: Kind,
    cell: Cell,
    /// Where it faces and where its gun points.
    heading: f32,
    aim: f32,
}

/// A burst where something was destroyed.
struct Blast {
    x: f32,
    y: f32,
    size: f32,
    start: u64,
}

/// What the picture remembers from one frame to the next, so that units glide between tiles, turn to where
/// they go, flash when hit and leave a burst when they are destroyed. None of it is the game's state: it is
/// made from the one side's, frame by frame.
#[derive(Default)]
pub struct Motion {
    /// Enemy things are keyed apart from the side's own.
    drawn: BTreeMap<(bool, u32), Drawn>,
    /// Until when each thing flashes, in milliseconds.
    hit: BTreeMap<(bool, u32), u64>,
    blasts: Vec<Blast>,
    /// The marks they left on the ground: where, and how large.
    scars: Vec<(f32, f32, f32)>,
    /// The ground, painted when first needed.
    ground: Option<Ground>,
    last: u64,
}

/// An angle turned towards another by the short way round, by `most` at most.
fn turn(from: f32, to: f32, most: f32) -> f32 {
    let mut by = (to - from) % TAU;
    if by > PI {
        by -= TAU;
    } else if by < -PI {
        by += TAU;
    }
    from + by.clamp(-most, most)
}

fn angle(from: Cell, to: (f32, f32)) -> f32 {
    (to.1 - from.y as f32 - 0.5).atan2(to.0 - from.x as f32 - 0.5)
}

impl Motion {
    /// Where and how to draw a thing now: on its way from where it was drawn to its tile, turning to face
    /// the way it goes, its gun turning to `target` (a place in tiles) or else forward.
    fn place(
        &mut self,
        key: (bool, u32),
        seen: (Cell, Kind, i32),
        target: Option<(f32, f32)>,
        map: &Map,
        now: u64,
    ) -> Drawn {
        let (cell, kind, hp) = seen;
        let goal = ((cell.x * TILE) as f32, (cell.y * TILE) as f32);
        let passed = now.saturating_sub(self.last) as f32;
        let ticks = kind.stats().move_ticks.max(1) as f32;
        // A tile in the time the unit takes to cross one, and a little faster so that it does not fall behind.
        let step = TILE as f32 / (ticks * 100.0) * passed * 1.25;
        let fresh = !self.drawn.contains_key(&key);
        let entry = self.drawn.entry(key).or_insert_with(|| {
            // A thing first seen faces the middle of the map.
            let heading = angle(cell, (map.width as f32 / 2.0, map.height as f32 / 2.0));
            Drawn { x: goal.0, y: goal.1, hp, kind, cell, heading, aim: heading }
        });
        let (dx, dy) = (goal.0 - entry.x, goal.1 - entry.y);
        let far = dx.abs().max(dy.abs());
        if far <= step || far > 3.0 * TILE as f32 {
            (entry.x, entry.y) = goal;
        } else {
            entry.x += dx / far * step;
            entry.y += dy / far * step;
        }
        if far > 0.5 && !kind.is_building() {
            entry.heading = turn(entry.heading, dy.atan2(dx), if fresh { TAU } else { passed * 0.012 });
        }
        let aim = target.map_or(entry.heading, |to| angle(cell, to));
        entry.aim = turn(entry.aim, aim, if fresh { TAU } else { passed * 0.015 });
        if hp < entry.hp {
            self.hit.insert(key, now + 250);
        }
        (entry.hp, entry.kind, entry.cell) = (hp, kind, cell);
        *entry
    }

    fn pose(&self, key: (bool, u32), drawn: &Drawn, now: u64) -> Pose {
        Pose {
            heading: drawn.heading,
            aim: drawn.aim,
            flash: self.hit.get(&key).is_some_and(|until| now < *until),
            load: 0.0,
            busy: false,
            hurt: 1.0 - drawn.hp.max(0) as f32 / drawn.kind.stats().hp.max(1) as f32,
            now,
        }
    }
}

pub fn name(kind: Kind) -> &'static str {
    match kind {
        Kind::Hq => "HEADQUARTERS",
        Kind::Power => "POWER",
        Kind::Refinery => "REFINERY",
        Kind::Barracks => "BARRACKS",
        Kind::Factory => "FACTORY",
        Kind::Turret => "TURRET",
        Kind::Scout => "SCOUT",
        Kind::Infantry => "INFANTRY",
        Kind::Tank => "TANK",
        Kind::Artillery => "ARTILLERY",
        Kind::Harvester => "HARVESTER",
    }
}

/// Draws the whole window. `now` is the time in milliseconds, from any start.
pub fn draw(canvas: &mut Canvas, side: &Side, ui: &Ui, info: &Info, motion: &mut Motion, now: u64) {
    canvas.fill(Rect::new(0, 0, canvas.width, canvas.height), BLACK);
    world(canvas, side, ui, motion, now);
    if let Some(caption) = info.caption {
        canvas.shade(Rect::new(0, 0, ui.world().w, 15), BLACK, 170);
        canvas.text(6, 4, 1, GOLD, caption);
    }
    panel(canvas, side, ui, info, motion.ground.as_ref());
    motion.last = now;
}

/// The middle of a thing in tiles: a unit's tile, or a building's footprint.
fn middle(kind: Kind, cell: Cell) -> (f32, f32) {
    let half = kind.stats().size.max(1) as f32 / 2.0;
    (cell.x as f32 + half, cell.y as f32 + half)
}

fn world(canvas: &mut Canvas, side: &Side, ui: &Ui, motion: &mut Motion, now: u64) {
    let map = side.map();
    let view = ui.world();
    let (first, last) = (ui.cell_at(0, 0), ui.cell_at(view.w - 1, view.h - 1));
    let cells = move || (first.y..=last.y).flat_map(move |y| (first.x..=last.x).map(move |x| Cell::new(x, y)));
    let on_screen = |d: &Drawn| (d.x - ui.camera.0 as f32, d.y - ui.camera.1 as f32);
    let half = TILE as f32 / 2.0;

    // The ground, and the ore on it as far as this side knows. What has not been seen is fogged over below.
    motion.ground.get_or_insert_with(|| Ground::new(map)).show(canvas, view, ui.camera);
    for (x, y, size) in &motion.scars {
        sprites::scar(canvas, x - ui.camera.0 as f32, y - ui.camera.1 as f32, *size);
    }
    for cell in cells().filter(|c| map.inside(*c) && side.explored(*c)) {
        if map.terrain(cell) == Terrain::Water && (cell.x + cell.y * 3) % 2 == 0 {
            let open = [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().all(|(dx, dy)| {
                let next = Cell::new(cell.x + dx, cell.y + dy);
                map.inside(next) && map.terrain(next) == Terrain::Water
            });
            if open {
                let (x, y) = ui.pixel_of(cell);
                sprites::glint(canvas, x, y, cell, now);
            }
        }
        let left = side.ore_left(cell);
        if left > 0 {
            let (x, y) = ui.pixel_of(cell);
            sprites::ore(canvas, x, y, cell, left);
        }
    }

    // What the enemy has that this side knows of, for guns to turn to; and this side's things, for the enemy's.
    let foes: Vec<(u32, (f32, f32))> = side
        .known_units()
        .into_iter()
        .map(|s| (s.id, middle(s.kind, s.cell)))
        .chain(side.ghosts().map(|g| (g.id, middle(g.kind, g.cell))))
        .collect();
    let own: Vec<(f32, f32)> = side.entities().map(|e| middle(e.kind, e.cell)).collect();
    let nearest = |from: Cell, range: i32, of: &mut dyn Iterator<Item = (f32, f32)>| {
        let far = |to: &(f32, f32)| (to.0 - from.x as f32 - 0.5).powi(2) + (to.1 - from.y as f32 - 0.5).powi(2);
        of.filter(|to| far(to) <= ((range + 2) * (range + 2)) as f32).min_by(|a, b| far(a).total_cmp(&far(b)))
    };

    // Enemy buildings as remembered.
    for ghost in side.ghosts() {
        let key = (true, ghost.id);
        let range = ghost.kind.stats().weapon.map(|w| w.range);
        let target = range.and_then(|range| nearest(ghost.cell, range, &mut own.iter().copied()));
        let drawn = motion.place(key, (ghost.cell, ghost.kind, ghost.hp), target, map, now);
        let (x, y) = ui.pixel_of(ghost.cell);
        let size = (ghost.kind.stats().size.max(1) * TILE) as f32 / 2.0;
        sprites::building(
            canvas,
            x as f32 + size,
            y as f32 + size,
            1.0,
            ghost.kind,
            ENEMY,
            &motion.pose(key, &drawn, now),
        );
    }

    // The side's own buildings, and what its headquarters is about to put up.
    let mut shots = Vec::new();
    let aimed = |e: &sim::side::Entity| -> (Option<(f32, f32)>, bool) {
        let Some(weapon) = e.kind.stats().weapon else { return (None, false) };
        let target = match e.task {
            Task::Attack(id) => foes.iter().find(|(known, _)| *known == id).map(|(_, at)| *at),
            _ => None,
        }
        .filter(|to| nearest(e.cell, weapon.range, &mut [*to].into_iter()).is_some())
        .or_else(|| nearest(e.cell, weapon.range, &mut foes.iter().map(|(_, at)| *at)));
        (target, e.cooldown + 2 >= weapon.cooldown && e.cooldown > 0)
    };
    for e in side.entities().filter(|e| e.kind.is_building()) {
        let key = (false, e.id);
        let (target, firing) = aimed(e);
        let drawn = motion.place(key, (e.cell, e.kind, e.hp), target, map, now);
        let (x, y) = ui.pixel_of(e.cell);
        let size = (e.kind.stats().size.max(1) * TILE) as f32 / 2.0;
        let (cx, cy) = (x as f32 + size, y as f32 + size);
        let mut pose = motion.pose(key, &drawn, now);
        pose.busy = !e.queue.is_empty();
        sprites::building(canvas, cx, cy, 1.0, e.kind, OWN, &pose);
        if firing {
            shots.push(((cx, cy), drawn.aim, target));
        }
        if let Some((job, at)) = e.queue.first().and_then(|job| job.at.map(|at| (job, at))) {
            let (x, y) = ui.pixel_of(at);
            let size = job.kind.stats().size * TILE;
            canvas.shade(Rect::new(x, y, size, size), OWN, 70);
            canvas.frame(Rect::new(x, y, size, size), 1, OWN);
            let done = format!("{}%", e.progress * 100 / job.kind.stats().build_ticks.max(1));
            canvas.text(x + (size - text_width(1, &done)) / 2, y + size / 2 - 3, 1, WHITE, &done);
        }
    }

    // Units: the side's own, then the enemy's it knows of.
    for e in side.entities().filter(|e| !e.kind.is_building()) {
        let key = (false, e.id);
        let (target, firing) = aimed(e);
        let drawn = motion.place(key, (e.cell, e.kind, e.hp), target, map, now);
        let (x, y) = on_screen(&drawn);
        let (cx, cy) = (x + half, y + half);
        if ui.selected.contains(&e.id) {
            let mut pen = Pen::new(canvas, cx, cy, 0.0, 1.0);
            pen.part = 70;
            pen.ball(0.0, 0.0, 13.5, GOOD);
            pen.part = 256;
            pen.ring(0.0, 0.0, 13.5, 1.3, WHITE);
        }
        let mut pose = motion.pose(key, &drawn, now);
        pose.load = e.load as f32 / sim::kinds::HARVESTER_LOAD as f32;
        sprites::unit(canvas, cx, cy, 1.0, e.kind, OWN, &pose);
        if firing {
            shots.push(((cx, cy), drawn.aim, target));
        }
    }
    for seen in side.known_units() {
        let key = (true, seen.id);
        let range = seen.kind.stats().weapon.map(|w| w.range);
        let target = range.and_then(|range| nearest(seen.cell, range, &mut own.iter().copied()));
        let drawn = motion.place(key, (seen.cell, seen.kind, seen.hp), target, map, now);
        let (x, y) = on_screen(&drawn);
        sprites::unit(canvas, x + half, y + half, 1.0, seen.kind, ENEMY, &motion.pose(key, &drawn, now));
    }

    // Shots: a flash at the muzzle, and a streak to what is fired at if that is known.
    for ((x, y), aim, target) in shots {
        let (mx, my) = (x + aim.cos() * 14.0, y + aim.sin() * 14.0);
        if let Some(to) = target {
            let (tx, ty) = (to.0 * TILE as f32 - ui.camera.0 as f32, to.1 * TILE as f32 - ui.camera.1 as f32);
            let mut pen = Pen::new(canvas, 0.0, 0.0, 0.0, 1.0);
            pen.part = 150;
            pen.rod((mx, my), (tx, ty), 0.8, 0xfff2a8);
            pen.part = 220;
            pen.ball(tx, ty, 3.5, 0xffb43c);
            pen.ball(tx, ty, 1.8, WHITE);
        }
        sprites::muzzle(canvas, mx, my, aim);
    }

    // What is gone leaves a burst. An enemy unit that is merely out of sight again does not: only one that
    // vanished from the middle of what this side sees.
    let ghosts: Vec<u32> = side.ghosts().map(|g| g.id).collect();
    let known: Vec<u32> = side.known_units().iter().map(|s| s.id).collect();
    let mut gone = Vec::new();
    motion.drawn.retain(|key, drawn| {
        let there = match key.0 {
            false => side.entity(key.1).is_some(),
            true => ghosts.contains(&key.1) || known.contains(&key.1),
        };
        if !there {
            let around = |reach: i32| (-reach..=reach).flat_map(move |dy| (-reach..=reach).map(move |dx| (dx, dy)));
            let cell = drawn.cell;
            let in_the_open = around(2).all(|(dx, dy)| {
                let near = Cell::new(cell.x + dx, cell.y + dy);
                !map.inside(near) || side.visible(near)
            });
            if !key.0 || drawn.kind.is_building() || in_the_open {
                gone.push(*drawn);
            }
        }
        there
    });
    for drawn in gone {
        let size = drawn.kind.stats().size.max(1) as f32 * half;
        let big = if drawn.kind.is_building() { 1.5 } else { 1.9 };
        motion.blasts.push(Blast { x: drawn.x + size, y: drawn.y + size, size: size * big, start: now });
        motion.scars.push((drawn.x + size, drawn.y + size, size * 1.1));
    }
    let extra = motion.scars.len().saturating_sub(300);
    motion.scars.drain(..extra);
    motion.blasts.retain(|blast| now < blast.start + 600);
    for blast in &motion.blasts {
        let age = now.saturating_sub(blast.start) as f32 / 600.0;
        sprites::blast(canvas, blast.x - ui.camera.0 as f32, blast.y - ui.camera.1 as f32, blast.size, age);
    }

    // The fog: dim over what was seen before, black over what never was.
    ground::fog(canvas, side, view, ui.camera);

    // Health, and marks on what is selected.
    for seen in side.known_units().iter().chain(side.ghosts()) {
        let at = match motion.drawn.get(&(true, seen.id)) {
            Some(d) if !seen.kind.is_building() => on_screen(d),
            _ => {
                let (x, y) = ui.pixel_of(seen.cell);
                (x as f32, y as f32)
            }
        };
        health(canvas, at.0.round() as i32, at.1.round() as i32, seen.kind, seen.hp, false);
    }
    for e in side.entities() {
        let (x, y) = match motion.drawn.get(&(false, e.id)) {
            Some(d) if !e.kind.is_building() => {
                let at = on_screen(d);
                (at.0.round() as i32, at.1.round() as i32)
            }
            _ => ui.pixel_of(e.cell),
        };
        let chosen = ui.selected.contains(&e.id);
        health(canvas, x, y, e.kind, e.hp, chosen);
        if chosen && e.kind.is_building() {
            let size = e.kind.stats().size.max(1) * TILE;
            corners(canvas, Rect::new(x, y, size, size));
        }
    }

    // A building being placed: green where it can stand, red where it cannot.
    if let Some(kind) = ui.placing {
        let at = ui.placing_at(kind);
        let colour = if side.can_place(kind, at) { GOOD } else { ENEMY };
        let (x, y) = ui.pixel_of(at);
        let size = (kind.stats().size.max(1) * TILE) as f32 / 2.0;
        sprites::building(canvas, x as f32 + size, y as f32 + size, 1.0, kind, OWN, &Pose { now, ..Pose::default() });
        for tile in footprint(kind, at) {
            let (x, y) = ui.pixel_of(tile);
            canvas.shade(Rect::new(x, y, TILE, TILE), colour, 110);
            canvas.frame(Rect::new(x, y, TILE, TILE), 1, colour);
        }
    }
    if let Some(start) = ui.drag {
        let (x, y) = (start.0.min(ui.mouse.0), start.1.min(ui.mouse.1));
        let (w, h) = ((start.0 - ui.mouse.0).abs(), (start.1 - ui.mouse.1).abs());
        canvas.shade(Rect::new(x, y, w, h), GOOD, 40);
        canvas.frame(Rect::new(x, y, w, h), 1, WHITE);
    }

    // The map ends where the panel begins.
    let help = "LEFT: SELECT, DRAG A BOX    RIGHT: MOVE, ATTACK, HARVEST    X: STOP    ESC: CANCEL    ARROWS: SCROLL";
    canvas.shade(Rect::new(0, view.h - 15, view.w, 15), BLACK, 150);
    canvas.text(6, view.h - 11, 1, DIM, help);
}

/// A bar of health over a thing, if it is hurt or `always`.
fn health(canvas: &mut Canvas, x: i32, y: i32, kind: Kind, hp: i32, always: bool) {
    let full = kind.stats().hp;
    if hp >= full && !always {
        return;
    }
    let width = kind.stats().size.max(1) * TILE - 6;
    let part = (hp.max(0) * width / full.max(1)).clamp(1, width);
    let colour = if hp * 3 > full * 2 {
        GOOD
    } else if hp * 3 > full {
        GOLD
    } else {
        ENEMY
    };
    canvas.fill(Rect::new(x + 2, y - 6, width + 2, 5), BLACK);
    canvas.fill(Rect::new(x + 3, y - 5, width, 3), 0x3a3f46);
    canvas.fill(Rect::new(x + 3, y - 5, part, 3), colour);
    canvas.fill(Rect::new(x + 3, y - 5, part, 1), mix(colour, WHITE, 90));
}

/// The corners of a square, for what is selected.
fn corners(canvas: &mut Canvas, r: Rect) {
    let arm = 6;
    for (cx, cy, dx, dy) in [
        (r.x, r.y, 1, 1),
        (r.x + r.w - 1, r.y, -1, 1),
        (r.x, r.y + r.h - 1, 1, -1),
        (r.x + r.w - 1, r.y + r.h - 1, -1, -1),
    ] {
        canvas.line((cx, cy), (cx + dx * arm, cy), 1, WHITE);
        canvas.line((cx, cy), (cx, cy + dy * arm), 1, WHITE);
    }
}

/// A raised plate: lighter above, a bright line along its top and left, a dark one below and to the right.
fn plate(canvas: &mut Canvas, r: Rect, colour: u32) {
    canvas.fill(r.inset(-1), 0x0b0c0e);
    canvas.fill(r, colour);
    canvas.fill(Rect::new(r.x, r.y, r.w, r.h / 2), mix(colour, WHITE, 12));
    canvas.fill(Rect::new(r.x, r.y, r.w, 1), mix(colour, WHITE, 60));
    canvas.fill(Rect::new(r.x, r.y, 1, r.h), mix(colour, WHITE, 40));
    canvas.fill(Rect::new(r.x, r.y + r.h - 1, r.w, 1), mix(colour, BLACK, 90));
    canvas.fill(Rect::new(r.x + r.w - 1, r.y, 1, r.h), mix(colour, BLACK, 70));
}

fn panel(canvas: &mut Canvas, side: &Side, ui: &Ui, info: &Info, ground: Option<&Ground>) {
    let map = side.map();
    let left = canvas.width - PANEL + 16;
    for y in 0..canvas.height {
        let shade = mix(0x262c35, 0x14171b, (y * 256 / canvas.height.max(1)) as u32);
        canvas.fill(Rect::new(canvas.width - PANEL, y, PANEL, 1), shade);
    }
    canvas.fill(Rect::new(canvas.width - PANEL, 0, 1, canvas.height), 0x0b0c0e);
    canvas.fill(Rect::new(canvas.width - PANEL + 1, 0, 1, canvas.height), 0x3d4652);

    // Money and power.
    canvas.text(left, 12, 2, GOLD, &format!("${}", side.money));
    let (gives, needs) = side.power();
    let power = format!("POWER {needs} OF {gives}");
    let short = gives < needs;
    canvas.text(canvas.width - 16 - text_width(1, &power), 12, 1, if short { ENEMY } else { GOOD }, &power);
    let bar = Rect::new(canvas.width - 16 - 92, 24, 92, 5);
    canvas.fill(bar.inset(-1), 0x0b0c0e);
    canvas.fill(bar, 0x30363e);
    let used = if gives > 0 { (needs * bar.w / gives).clamp(0, bar.w) } else { bar.w * needs.min(1) };
    canvas.fill(Rect::new(bar.x, bar.y, used, bar.h), if short { ENEMY } else { GOOD });

    // The small map: the ground seen, the side's own things, the enemy's it knows of, and the view.
    let small = ui.minimap();
    canvas.fill(small.inset(-3), 0x0b0c0e);
    canvas.fill(small.inset(-2), 0x4d5764);
    canvas.fill(small.inset(-1), 0x0b0c0e);
    canvas.fill(small, BLACK);
    let dot = |cell: Cell| {
        Rect::new(
            small.x + cell.x * small.w / map.width,
            small.y + cell.y * small.h / map.height,
            (small.w / map.width).max(2),
            (small.h / map.height).max(2),
        )
    };
    for y in 0..map.height {
        for x in 0..map.width {
            let cell = Cell::new(x, y);
            if !side.explored(cell) {
                continue;
            }
            let tint = ground.map(|g| g.tint(cell)).unwrap_or(match map.terrain(cell) {
                Terrain::Rock => ROCK,
                Terrain::Water => WATER,
                _ => GROUND,
            });
            let ground = if side.ore_left(cell) > 0 { mix(tint, ORE, 150) } else { tint };
            let r = dot(cell);
            canvas.fill(
                Rect::new(r.x, r.y, r.w + 1, r.h + 1),
                if side.visible(cell) { ground } else { mix(ground, BLACK, 120) },
            );
        }
    }
    for ghost in side.ghosts() {
        footprint(ghost.kind, ghost.cell).into_iter().for_each(|tile| canvas.fill(dot(tile), ENEMY));
    }
    for seen in side.known_units() {
        canvas.fill(dot(seen.cell), ENEMY);
    }
    for e in side.entities() {
        e.tiles().into_iter().for_each(|tile| canvas.fill(dot(tile), OWN));
    }
    let world = ui.world();
    let view = Rect::new(
        small.x + ui.camera.0 * small.w / (map.width * TILE),
        small.y + ui.camera.1 * small.h / (map.height * TILE),
        (world.w * small.w / (map.width * TILE)).min(small.w),
        (world.h * small.h / (map.height * TILE)).min(small.h),
    );
    canvas.frame(view, 1, WHITE);

    // What can be made.
    for (r, kind) in ui.buttons() {
        let stats = kind.stats();
        let made_at = maker(side, kind).and_then(|id| side.entity(id));
        let can = made_at.is_some() && side.money >= stats.cost;
        let placing = ui.placing == Some(kind);
        plate(canvas, r, if placing { mix(PANEL_BOX, GOOD, 90) } else { PANEL_BOX });
        if placing {
            canvas.frame(r, 1, GOOD);
        }
        let well = Rect::new(r.x + 4, r.y + 15, 28, 26);
        canvas.fill(well, 0x0b0c0e);
        canvas.fill(well.inset(1), if can { 0x4d6338 } else { 0x23272d });
        let ink = if can { TEXT } else { mix(DIM, PANEL_BOX, 110) };
        canvas.text(r.x + 6, r.y + 6, 1, ink, name(kind));
        canvas.text(r.x + 36, r.y + 20, 1, if can { GOLD } else { ink }, &format!("${}", stats.cost));
        // A small picture of it.
        let (cx, cy) = (r.x as f32 + 18.0, r.y as f32 + 29.0);
        let pose = Pose { heading: -0.5, aim: -0.9, ..Pose::default() };
        if kind.is_building() {
            sprites::building(canvas, cx, cy, 22.0 / (stats.size.max(1) * TILE) as f32, kind, OWN, &pose);
        } else {
            sprites::unit(canvas, cx, cy, 0.85, kind, OWN, &pose);
        }
        if !can {
            canvas.shade(well.inset(1), 0x23272d, 150);
        }
        // How many are waiting, and how far along the first is.
        let makers = side.entities().filter(|e| Some(e.kind) == stats.made_at);
        let (mut waiting, mut done) = (0, None);
        for e in makers {
            waiting += e.queue.iter().filter(|job| job.kind == kind).count();
            if e.queue.first().is_some_and(|job| job.kind == kind) {
                done = done.max(Some(e.progress));
            }
        }
        if waiting > 0 {
            let count = format!("X{waiting}");
            canvas.text(r.x + r.w - 6 - text_width(1, &count), r.y + 20, 1, TEXT, &count);
        }
        if let Some(done) = done {
            canvas.fill(Rect::new(r.x + 36, r.y + 33, r.w - 42, 5), BLACK);
            canvas.fill(
                Rect::new(r.x + 36, r.y + 33, (r.w - 42) * done as i32 / stats.build_ticks.max(1) as i32, 5),
                GOOD,
            );
        }
    }

    // What is selected.
    canvas.fill(Rect::new(left, 252 + 5 * 50 + 2, PANEL - 32, 1), 0x0b0c0e);
    canvas.fill(Rect::new(left, 252 + 5 * 50 + 3, PANEL - 32, 1), 0x3d4652);
    let mut y = 252 + 5 * 50 + 12;
    let mut line = |canvas: &mut Canvas, colour: u32, text: &str| {
        canvas.text(left, y, 1, colour, text);
        y += 12;
    };
    match ui.selected.as_slice() {
        [] => line(canvas, DIM, "NOTHING SELECTED"),
        [one] => {
            if let Some(e) = side.entity(*one) {
                line(canvas, TEXT, &format!("{}  {}/{}", name(e.kind), e.hp, e.kind.stats().hp));
            }
        }
        many => line(canvas, TEXT, &format!("{} UNITS SELECTED", many.len())),
    }
    line(canvas, DIM, "");

    // The fog, and what it costs.
    line(canvas, GOLD, "FOG OF WAR BY PSI");
    let sight = if info.settings.block == 1 {
        "EXACT TILES".to_string()
    } else {
        format!("{0} BY {0} BLOCKS", info.settings.block)
    };
    line(canvas, DIM, &format!("SIGHT TESTED ON {sight}"));
    line(canvas, DIM, &format!("A TEST: {:.0} MS (MEAN {:.0})", info.costs.last_ms, info.costs.mean_ms));
    line(canvas, DIM, &format!("SENT: {:.0} KB A SECOND", info.costs.sent_a_second / 1000.0));
    line(canvas, DIM, "");
    line(canvas, TEXT, "ALL THIS MACHINE HOLDS");
    line(canvas, TEXT, "OF THE ENEMY:");
    line(canvas, ENEMY, &format!("{} UNITS IN SIGHT", side.known_units().len()));
    line(canvas, ENEMY, &format!("{} BUILDINGS SEEN", side.ghosts().count()));

    if let Some(outcome) = info.outcome {
        let (text, colour) = match outcome {
            Outcome::Won => ("YOU WIN", GOOD),
            Outcome::Lost => ("YOU LOSE", ENEMY),
            Outcome::Draw => ("A DRAW", GOLD),
            Outcome::Forfeit(_) => ("YOU WIN", GOOD),
            Outcome::Stopped(_) => ("THE MATCH STOPPED", GOLD),
        };
        let width = text_width(5, text);
        let banner = Rect::new((world.w - width) / 2 - 24, world.h / 2 - 40, width + 48, 80);
        canvas.shade(banner, BLACK, 190);
        canvas.frame(banner, 2, colour);
        canvas.text(banner.x + 24 + 2, banner.y + 22, 5, colour, text);
        let under = match outcome {
            Outcome::Stopped(why) | Outcome::Forfeit(why) => Some(why.to_uppercase()),
            _ => info.note.map(str::to_string),
        };
        if let Some(under) = under {
            let width = text_width(1, &under);
            let strip = Rect::new((world.w - width) / 2 - 8, banner.y + banner.h + 4, width + 16, 15);
            canvas.shade(strip, BLACK, 190);
            canvas.text(strip.x + 8, strip.y + 4, 1, TEXT, &under);
        }
    }
}
