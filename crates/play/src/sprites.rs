//! What things look like: every unit and building, drawn from above with the light from the top left. A unit
//! is drawn in its own measure, nose along +x, and turned to where it is heading; guns turn by themselves.
//!
//! All of it is shapes laid down by a [`Pen`]: there are no picture files in this game.

use sim::kinds::Kind;
use sim::Cell;

use crate::canvas::{mix, Canvas};
use crate::paint::Pen;
use crate::ui::TILE;

const BLACK: u32 = 0x000000;
const WHITE: u32 = 0xffffff;
const STEEL: u32 = 0x2b2e33;
const TRACK: u32 = 0x1e2023;
const CONCRETE: u32 = 0x8d9094;
const GLASS: u32 = 0xa9d8ee;
const PALE: u32 = 0xc9cdd1;
pub const ORE: u32 = 0xe2a81f;

/// How a thing stands at this moment.
#[derive(Clone, Copy, Default)]
pub struct Pose {
    /// Where a unit's nose points, in radians clockwise from the right of the screen.
    pub heading: f32,
    /// Where its gun points.
    pub aim: f32,
    /// It has just been hit.
    pub flash: bool,
    /// How full a harvester is, from 0 to 1.
    pub load: f32,
    /// How much of its health is gone, from 0 to 1.
    pub hurt: f32,
    /// A building that is making something.
    pub busy: bool,
    /// The time in milliseconds, for what moves by itself.
    pub now: u64,
}

fn lit(colour: u32, part: u32) -> u32 {
    mix(colour, WHITE, part)
}

fn dark(colour: u32, part: u32) -> u32 {
    mix(colour, BLACK, part)
}

/// A unit with its middle at `(x, y)`, `scale` pixels to each of its own.
pub fn unit(canvas: &mut Canvas, x: f32, y: f32, scale: f32, kind: Kind, colour: u32, pose: &Pose) {
    // Drawn a little larger than life, and a soldier larger still, so that each can be told at a glance.
    let scale = scale * if kind == Kind::Infantry { 1.5 } else { 1.2 };
    // Its shadow on the ground, down and to the right.
    let (long, wide) = match kind {
        Kind::Tank => (9.0, 8.0),
        Kind::Artillery => (9.0, 6.5),
        Kind::Scout => (7.0, 6.0),
        Kind::Harvester => (10.5, 9.0),
        _ => (3.0, 4.0),
    };
    let mut shadow = Pen::new(canvas, x + 2.0 * scale, y + 3.0 * scale, pose.heading, scale);
    shadow.part = 40;
    shadow.slab(0.0, 0.0, long + 1.5, wide + 1.5, 4.0, BLACK);
    shadow.part = 75;
    shadow.slab(0.0, 0.0, long, wide, 2.5, BLACK);

    let mut pen = Pen::new(canvas, x, y, pose.heading, scale);
    pen.flash = pose.flash;
    let edge = dark(colour, 150);
    let gun = pose.aim - pose.heading;
    match kind {
        Kind::Tank => {
            for side in [-1.0, 1.0] {
                pen.slab(0.0, 6.0 * side, 9.0, 2.4, 1.2, TRACK);
                for link in -3..=3 {
                    let lx = link as f32 * 2.6;
                    pen.rod((lx, 4.4 * side), (lx, 7.8 * side), 0.3, 0x41454b);
                }
            }
            pen.slab(0.0, 0.0, 8.2, 5.2, 1.6, edge);
            pen.slab(0.0, 0.0, 7.4, 4.4, 1.2, colour);
            pen.slab(-5.0, 0.0, 1.6, 3.2, 0.5, dark(colour, 70));
            pen.slab(5.6, 0.0, 0.7, 3.6, 0.3, lit(colour, 80));
            pen.rod((-6.0, -2.0), (-6.0, 2.0), 0.3, STEEL);
            let mut turret = pen.turned(-0.5, 0.0, gun);
            turret.rod((3.0, 0.0), (11.5, 0.0), 1.3, STEEL);
            turret.rod((3.0, -0.3), (10.5, -0.3), 0.4, 0x6a7078);
            turret.ball(0.0, 0.0, 4.4, edge);
            turret.ball(0.0, 0.0, 3.6, lit(colour, 60));
            turret.ball(-0.9, -0.9, 1.2, lit(colour, 130));
        }
        Kind::Artillery => {
            for side in [-1.0, 1.0] {
                pen.slab(0.0, 5.0 * side, 8.5, 2.0, 1.0, TRACK);
                pen.rod((-8.0, 3.0 * side), (-11.0, 5.5 * side), 0.7, STEEL);
            }
            pen.slab(-1.0, 0.0, 8.0, 4.0, 1.2, edge);
            pen.slab(-1.0, 0.0, 7.2, 3.2, 1.0, colour);
            let mut mount = pen.turned(-3.0, 0.0, gun);
            mount.rod((0.0, 0.0), (14.0, 0.0), 1.1, STEEL);
            mount.rod((13.0, 0.0), (15.0, 0.0), 1.7, STEEL);
            mount.rod((1.0, -0.3), (12.5, -0.3), 0.35, 0x6a7078);
            mount.slab(0.0, 0.0, 3.3, 2.9, 0.8, edge);
            mount.slab(0.0, 0.0, 2.6, 2.2, 0.6, lit(colour, 60));
        }
        Kind::Scout => {
            for (lx, ly) in [(-4.5, -5.0), (4.5, -5.0), (-4.5, 5.0), (4.5, 5.0)] {
                pen.slab(lx, ly, 2.3, 1.4, 0.6, TRACK);
            }
            pen.slab(0.0, 0.0, 7.0, 3.9, 2.2, edge);
            pen.slab(0.0, 0.0, 6.3, 3.2, 1.8, colour);
            pen.slab(2.4, 0.0, 1.2, 2.4, 0.5, GLASS);
            pen.slab(5.2, 0.0, 0.8, 2.2, 0.4, dark(colour, 60));
            let mut mount = pen.turned(-2.2, 0.0, gun);
            mount.rod((0.0, 0.0), (6.0, 0.0), 0.7, STEEL);
            mount.ball(0.0, 0.0, 1.7, STEEL);
        }
        Kind::Infantry => {
            pen.turned(0.0, 0.0, gun).rod((0.5, 2.8), (7.5, 2.8), 0.7, STEEL);
            pen.slab(-1.8, 0.0, 1.0, 2.2, 0.5, 0x4a4f3c);
            pen.slab(0.0, 0.0, 2.3, 4.3, 2.0, edge);
            pen.slab(0.0, 0.0, 1.6, 3.6, 1.5, colour);
            pen.ball(0.4, 0.0, 2.3, dark(colour, 120));
            pen.ball(0.2, -0.3, 1.4, lit(colour, 70));
        }
        Kind::Harvester => {
            for side in [-1.0, 1.0] {
                pen.slab(0.0, 7.0 * side, 10.0, 2.4, 1.2, TRACK);
                for link in -3..=3 {
                    let lx = link as f32 * 2.9;
                    pen.rod((lx, 5.4 * side), (lx, 8.8 * side), 0.3, 0x41454b);
                }
            }
            pen.slab(10.6, 0.0, 1.0, 5.6, 0.4, 0x62666c);
            pen.slab(0.0, 0.0, 10.2, 6.4, 1.8, edge);
            pen.slab(0.0, 0.0, 9.4, 5.6, 1.4, colour);
            // The hopper, and the ore in it.
            pen.slab(-2.8, 0.0, 5.6, 4.2, 0.8, 0x202327);
            if pose.load > 0.0 {
                let full = pose.load.clamp(0.2, 1.0);
                pen.slab(-2.8, 0.0, 5.0 * full, 3.6 * full.max(0.5), 0.8, ORE);
                pen.ball(-3.6, -0.8, 1.0 * full, 0xfff0b0);
            }
            pen.slab(6.3, 0.0, 2.0, 3.8, 0.8, lit(colour, 60));
            pen.slab(7.3, 0.0, 0.7, 2.9, 0.3, GLASS);
        }
        _ => {}
    }
}

/// A raised block: a dark outline, a light edge above and to the left, a dark one below and to the right.
fn block(pen: &mut Pen, lx: f32, ly: f32, half_w: f32, half_h: f32, round: f32, colour: u32) {
    pen.slab(lx, ly, half_w + 0.9, half_h + 0.9, round + 0.9, dark(colour, 160));
    pen.slab(lx, ly, half_w, half_h, round, lit(colour, 90));
    pen.slab(lx + 0.7, ly + 0.7, half_w - 0.7, half_h - 0.7, round, dark(colour, 70));
    pen.slab(lx, ly, half_w - 1.4, half_h - 1.4, (round - 1.0).max(0.0), colour);
}

/// A round tank or dome, lit from the top left.
fn dome(pen: &mut Pen, lx: f32, ly: f32, radius: f32, colour: u32) {
    pen.ball(lx, ly, radius + 0.9, dark(colour, 160));
    pen.ball(lx, ly, radius, dark(colour, 40));
    pen.ball(lx - radius * 0.12, ly - radius * 0.12, radius * 0.8, colour);
    pen.ball(lx - radius * 0.3, ly - radius * 0.3, radius * 0.35, lit(colour, 110));
}

/// A row of yellow marks from one point to another.
fn hazard(pen: &mut Pen, from: (f32, f32), to: (f32, f32), marks: i32, size: f32) {
    for i in 0..marks {
        let t = (i as f32 + 0.5) / marks as f32;
        pen.slab(from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t, size, size * 0.6, 0.2, ORE);
    }
}

/// A building with its middle at `(x, y)`, `scale` pixels to each of its own.
pub fn building(canvas: &mut Canvas, x: f32, y: f32, scale: f32, kind: Kind, colour: u32, pose: &Pose) {
    let h = (kind.stats().size.max(1) * TILE) as f32 / 2.0;
    let edge = dark(colour, 150);
    // Trodden earth around it, then its shadow: long, for a building stands tall.
    let mut apron = Pen::new(canvas, x, y, 0.0, scale);
    apron.part = if scale < 1.0 { 0 } else { 60 };
    apron.slab(0.0, 0.0, h + 2.5, h + 2.5, 7.0, 0x4a3f2e);
    apron.part = if scale < 1.0 { 0 } else { 50 };
    apron.slab(0.0, 0.0, h + 0.5, h + 0.5, 5.0, 0x3a3124);
    let mut shadow = Pen::new(canvas, x + 3.0 * scale, y + 4.0 * scale, 0.0, scale);
    if kind == Kind::Turret {
        shadow.part = 95;
        shadow.ball(0.0, 0.0, h - 2.0, BLACK);
    } else {
        shadow.part = 45;
        shadow.slab(2.0, 3.0, h - 1.0, h - 1.0, 5.0, BLACK);
        shadow.part = 90;
        shadow.slab(0.0, 0.0, h - 1.5, h - 1.5, 3.0, BLACK);
    }
    let mut pen = Pen::new(canvas, x, y, 0.0, scale);
    pen.flash = pose.flash;
    if kind != Kind::Turret {
        block(&mut pen, 0.0, 0.0, h - 1.5, h - 1.5, 3.0, CONCRETE);
        // The joints between the slabs of the pad.
        for joint in [-0.5, 0.5] {
            pen.rod((joint * h, -h + 3.5), (joint * h, h - 3.5), 0.25, dark(CONCRETE, 45));
            pen.rod((-h + 3.5, joint * h), (h - 3.5, joint * h), 0.25, dark(CONCRETE, 45));
        }
    }
    match kind {
        Kind::Hq => {
            block(&mut pen, 0.0, 0.0, 0.68 * h, 0.68 * h, 3.0, colour);
            block(&mut pen, 0.0, 0.0, 0.42 * h, 0.42 * h, 2.0, dark(colour, 50));
            dome(&mut pen, 0.0, 0.0, 0.24 * h, lit(colour, 80));
            for (cx, cy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                pen.ball(0.8 * h * cx, 0.8 * h * cy, 0.06 * h, STEEL);
            }
            // Lit windows along the front, and the side's flag.
            for window in -2..=2 {
                pen.slab(window as f32 * 0.22 * h, 0.55 * h, 0.06 * h, 0.035 * h, 0.3, 0xffe9a0);
            }
            flag(&mut pen, -0.54 * h, -0.54 * h, 0.2 * h, colour, pose.now);
            // A dish that goes round.
            let mut dish = pen.turned(0.52 * h, -0.52 * h, pose.now as f32 / 700.0);
            dish.slab(0.0, 0.0, 0.17 * h, 0.05 * h, 0.03 * h, 0xe4e7ea);
            dish.rod((0.0, 0.0), (0.0, 0.1 * h), 0.02 * h, STEEL);
            dish.ball(0.0, 0.0, 0.04 * h, STEEL);
        }
        Kind::Power => {
            // One cooling tower, the generator hall beside it, and a row of transformers: nothing in pairs,
            // so that it does not look back at the player.
            pen.rod((-0.3 * h, -0.3 * h), (0.4 * h, -0.3 * h), 0.06 * h, STEEL);
            block(&mut pen, 0.47 * h, 0.0, 0.3 * h, 0.76 * h, 2.0, colour);
            pen.slab(0.47 * h, 0.0, 0.05 * h, 0.66 * h, 0.5, lit(colour, 90));
            for vent in [-0.5, 0.0, 0.5] {
                pen.slab(0.47 * h, vent * h, 0.17 * h, 0.1 * h, 0.6, dark(colour, 110));
                pen.slab(0.47 * h, vent * h, 0.13 * h, 0.025 * h, 0.2, 0x0d0e10);
            }
            let pulse = 150 + ((pose.now as f32 / 300.0).sin() * 90.0) as i32;
            let (tx, ty, r) = (-0.34 * h, -0.3 * h, 0.43 * h);
            pen.ball(tx, ty, r + 0.9, 0x34373c);
            pen.ball(tx, ty, r, 0x8f9499);
            pen.ball(tx - 0.6, ty - 0.6, r - 1.2, PALE);
            pen.ring(tx, ty, r * 0.82, 0.05 * h, colour);
            pen.ball(tx, ty, r * 0.6, 0x15191d);
            pen.ball(tx + 0.5, ty + 0.5, r * 0.46, mix(0x15191d, 0x7fe9ff, pulse as u32));
            for coil in 0..3 {
                let lx = (-0.66 + coil as f32 * 0.3) * h;
                pen.slab(lx, 0.6 * h, 0.11 * h, 0.14 * h, 0.5, STEEL);
                pen.slab(lx, 0.6 * h, 0.07 * h, 0.1 * h, 0.4, 0x6a7078);
                pen.ball(lx, 0.6 * h, 0.035 * h, ORE);
            }
            pen.rod((-0.66 * h, 0.4 * h), (-0.06 * h, 0.4 * h), 0.02 * h, STEEL);
        }
        Kind::Refinery => {
            pen.rod((-0.5 * h, -0.34 * h), (0.0, -0.34 * h), 0.05 * h, STEEL);
            block(&mut pen, 0.26 * h, -0.34 * h, 0.56 * h, 0.4 * h, 2.0, colour);
            pen.slab(0.26 * h, -0.34 * h, 0.4 * h, 0.06 * h, 1.0, lit(colour, 80));
            dome(&mut pen, -0.54 * h, -0.34 * h, 0.3 * h, PALE);
            pen.ring(-0.54 * h, -0.34 * h, 0.2 * h, 0.05 * h, colour);
            let blink = if (pose.now / 500).is_multiple_of(2) { 0xff5a4a } else { 0x5a1f1a };
            pen.ball(0.72 * h, -0.62 * h, 0.05 * h, blink);
            // Where the harvesters unload.
            pen.slab(0.0, 0.5 * h, 0.74 * h, 0.28 * h, 2.0, 0x24272b);
            pen.slab(0.0, 0.5 * h, 0.68 * h, 0.22 * h, 1.5, 0x3c4046);
            hazard(&mut pen, (-0.66 * h, 0.3 * h), (0.66 * h, 0.3 * h), 7, 0.045 * h);
            hazard(&mut pen, (-0.66 * h, 0.7 * h), (0.66 * h, 0.7 * h), 7, 0.045 * h);
        }
        Kind::Barracks => {
            block(&mut pen, 0.0, -0.12 * h, 0.78 * h, 0.56 * h, 2.0, colour);
            for rib in -2..=2 {
                let lx = rib as f32 * 0.28 * h;
                pen.rod((lx, -0.6 * h), (lx, 0.36 * h), 0.025 * h, dark(colour, 80));
            }
            pen.rod((-0.7 * h, -0.12 * h), (0.7 * h, -0.12 * h), 0.04 * h, lit(colour, 120));
            pen.slab(0.0, 0.66 * h, 0.2 * h, 0.16 * h, 1.0, STEEL);
            pen.slab(0.0, 0.7 * h, 0.13 * h, 0.1 * h, 0.5, 0x0d0e10);
            flag(&mut pen, 0.62 * h, 0.62 * h, 0.3 * h, colour, pose.now);
        }
        Kind::Factory => {
            block(&mut pen, 0.0, -0.14 * h, 0.82 * h, 0.6 * h, 2.0, colour);
            // A roof of ridges with glass along each.
            for ridge in -1..=1 {
                let lx = ridge as f32 * 0.5 * h;
                pen.slab(lx, -0.14 * h, 0.12 * h, 0.5 * h, 1.0, lit(colour, 70));
                pen.slab(lx + 0.05 * h, -0.14 * h, 0.035 * h, 0.44 * h, 0.5, GLASS);
            }
            pen.slab(0.0, 0.68 * h, 0.44 * h, 0.2 * h, 1.0, STEEL);
            pen.slab(0.0, 0.72 * h, 0.38 * h, 0.14 * h, 0.5, 0x0d0e10);
            hazard(&mut pen, (-0.4 * h, 0.52 * h), (0.4 * h, 0.52 * h), 6, 0.04 * h);
            pen.ball(0.64 * h, -0.56 * h, 0.11 * h, STEEL);
            pen.ball(0.64 * h, -0.56 * h, 0.06 * h, 0x0a0a0b);
        }
        Kind::Turret => {
            pen.ball(0.0, 0.0, h - 1.5, 0x34373c);
            pen.ball(0.0, 0.0, h - 2.4, CONCRETE);
            pen.ball(-0.5, -0.5, h - 3.6, lit(CONCRETE, 50));
            pen.ring(0.0, 0.0, h - 4.6, 1.4, colour);
            let mut gun = pen.turned(0.0, 0.0, pose.aim);
            gun.rod((2.0, -2.0), (11.0, -2.0), 1.0, STEEL);
            gun.rod((2.0, 2.0), (11.0, 2.0), 1.0, STEEL);
            gun.ball(0.0, 0.0, 5.3, edge);
            gun.ball(0.0, 0.0, 4.5, colour);
            gun.ball(-1.1, -1.1, 1.5, lit(colour, 120));
        }
        _ => {}
    }
    match kind {
        Kind::Power => {
            puffs(canvas, (x - 0.34 * h * scale, y - 0.3 * h * scale), scale * 0.9, pose.now, 0xf2f5f7, 80.0);
        }
        Kind::Factory if pose.busy => {
            puffs(canvas, (x + 0.64 * h * scale, y - 0.56 * h * scale), scale, pose.now, 0x4a4a4a, 150.0);
        }
        _ => {}
    }
    // A badly hurt building smokes, and one nearly gone burns.
    if pose.hurt > 0.45 {
        smoke(canvas, x + 0.25 * h * scale, y - 0.2 * h * scale, scale * (h / 24.0).max(0.7), pose.now, 0);
    }
    if pose.hurt > 0.7 {
        let flicker = 1.0 + ((pose.now / 70) % 3) as f32 * 0.25;
        let mut fire = Pen::new(canvas, x - 0.3 * h * scale, y + 0.1 * h * scale, 0.0, scale);
        fire.ball(0.0, 0.0, 3.2 * flicker, 0xff7a1a);
        fire.ball(0.0, 0.4, 1.8 * flicker, 0xffe27a);
        smoke(canvas, x - 0.3 * h * scale, y, scale, pose.now, 300);
    }
}

/// A flag on a pole at a point of a building, flying to the right and stirring.
fn flag(pen: &mut Pen, lx: f32, ly: f32, long: f32, colour: u32, now: u64) {
    let wave = (now as f32 / 260.0).sin() * 0.12 * long;
    pen.rod((lx, ly), (lx + long * 0.5, ly + wave * 0.5), long * 0.22, dark(colour, 150));
    pen.rod((lx, ly), (lx + long * 0.5, ly + wave * 0.5), long * 0.16, lit(colour, 40));
    pen.rod((lx + long * 0.5, ly + wave * 0.5), (lx + long, ly - wave), long * 0.14, lit(colour, 90));
    pen.ball(lx, ly, long * 0.12, 0xe4e7ea);
}

/// Puffs rising from a point and thinning as they go, `strength` of 256 at their thickest.
fn puffs(canvas: &mut Canvas, at: (f32, f32), scale: f32, now: u64, colour: u32, strength: f32) {
    let mut pen = Pen::new(canvas, at.0, at.1, 0.0, scale);
    for puff in 0..4u64 {
        let age = ((now + puff * 350) % 1400) as f32 / 1400.0;
        pen.part = ((1.0 - age) * strength) as u32;
        pen.ball(age * 7.0 + (puff as f32 - 1.5), -age * 20.0, 2.5 + age * 5.0, colour);
    }
}

/// Smoke rising from a point.
pub fn smoke(canvas: &mut Canvas, x: f32, y: f32, scale: f32, now: u64, offset: u64) {
    puffs(canvas, (x, y), scale, now + offset, 0x3a3a3a, 150.0);
}

/// The mark a burst leaves on the ground.
pub fn scar(canvas: &mut Canvas, x: f32, y: f32, size: f32) {
    let mut pen = Pen::new(canvas, x, y, 0.0, size);
    pen.part = 55;
    pen.ball(0.0, 0.0, 0.85, 0x1c1712);
    pen.part = 90;
    pen.ball(0.05, 0.05, 0.55, 0x1c1712);
    pen.part = 70;
    for (lx, ly, r) in [(0.6, -0.3, 0.18), (-0.5, 0.45, 0.22), (-0.35, -0.6, 0.14), (0.4, 0.6, 0.16)] {
        pen.ball(lx, ly, r, 0x1c1712);
    }
}

/// A glint on open water in the tile whose top left is `(x, y)`: it drifts and comes and goes.
pub fn glint(canvas: &mut Canvas, x: i32, y: i32, cell: Cell, now: u64) {
    let h = ((cell.x * 73 + cell.y * 151) as u32).wrapping_mul(0x9E37_79B1) >> 8;
    let time = now + (h % 4000) as u64;
    let age = (time % 2600) as f32 / 2600.0;
    let mut pen = Pen::new(
        canvas,
        x as f32 + 6.0 + (h % 9) as f32 + age * 5.0,
        y as f32 + 6.0 + ((h >> 4) % 12) as f32,
        0.0,
        1.0,
    );
    pen.part = ((0.5 - (age - 0.5).abs()) * 150.0) as u32;
    pen.rod((0.0, 0.0), (4.0, 0.0), 0.5, WHITE);
}

/// A burst: `age` from 0 to 1, `size` its reach in pixels.
pub fn blast(canvas: &mut Canvas, x: f32, y: f32, size: f32, age: f32) {
    let age = age.clamp(0.0, 1.0);
    let fade = 1.0 - age;
    let mut pen = Pen::new(canvas, x, y, 0.0, size);
    pen.part = (fade * 130.0) as u32;
    pen.ball(0.1, -0.2 * age, 0.5 + 0.6 * age, 0x2a2622);
    pen.part = (fade.sqrt() * 240.0) as u32;
    pen.ball(0.0, 0.0, 0.3 + 0.55 * age, 0xff8a1e);
    pen.ball(0.0, 0.0, 0.55 * fade, 0xffe9a0);
    pen.part = (fade * 180.0) as u32;
    pen.ring(0.0, 0.0, 0.3 + 0.8 * age, 0.07, WHITE);
    for spark in 0..7 {
        let angle = spark as f32 * 0.9 + 0.3;
        let (cos, sin) = (angle.cos(), angle.sin());
        let (near, far) = (0.4 + 0.7 * age, 0.55 + 0.9 * age);
        pen.rod((cos * near, sin * near), (cos * far, sin * far), 0.035, 0xffd27a);
    }
}

/// The flash at a muzzle.
pub fn muzzle(canvas: &mut Canvas, x: f32, y: f32, angle: f32) {
    let mut pen = Pen::new(canvas, x, y, angle, 1.0);
    pen.part = 220;
    pen.rod((0.0, 0.0), (6.0, 0.0), 1.6, 0xffb43c);
    pen.ball(0.5, 0.0, 2.6, 0xffe9a0);
    pen.rod((0.0, 0.0), (4.0, 0.0), 0.7, WHITE);
}

/// Ore on a field tile whose top left is `(x, y)`: more crystals the more is left.
pub fn ore(canvas: &mut Canvas, x: i32, y: i32, cell: Cell, left: i32) {
    let crystals = ((left + 99) / 100).clamp(0, 7);
    for i in 0..crystals {
        let h = ((cell.x * 73 + cell.y * 151 + i * 37) as u32).wrapping_mul(0x9E37_79B1) >> 8;
        let (ox, oy) = (4 + (h % 17) as i32, 4 + ((h >> 5) % 17) as i32);
        let size = 1.5 + ((h >> 10) % 3) as f32 * 0.45;
        let mut shadow = Pen::new(canvas, (x + ox) as f32 + 1.0, (y + oy) as f32 + 1.5, 0.785, 1.0);
        shadow.part = 90;
        shadow.slab(0.0, 0.0, size, size, 0.2, BLACK);
        let mut pen = Pen::new(canvas, (x + ox) as f32, (y + oy) as f32, 0.785 + (h >> 13) as f32 * 0.1, 1.0);
        pen.slab(0.0, 0.0, size + 0.6, size * 0.8 + 0.6, 0.3, 0x7a5208);
        pen.slab(0.0, 0.0, size, size * 0.8, 0.2, ORE);
        pen.slab(-0.4, -0.4, size * 0.45, size * 0.35, 0.1, 0xfff0b0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::kinds::ALL;

    fn painted(canvas: &Canvas) -> Vec<usize> {
        canvas.pixels.iter().enumerate().filter(|(_, p)| **p != 0x445566).map(|(i, _)| i).collect()
    }

    #[test]
    fn every_kind_has_a_picture_in_its_side_s_colour_that_stays_near_its_footprint() {
        for kind in ALL {
            let mut canvas = Canvas::new(120, 120);
            canvas.pixels.fill(0x445566);
            let pose = Pose { heading: 0.7, aim: 2.0, load: 0.5, ..Pose::default() };
            if kind.is_building() {
                building(&mut canvas, 60.0, 60.0, 1.0, kind, 0x3d8bff, &pose);
            } else {
                unit(&mut canvas, 60.0, 60.0, 1.0, kind, 0x3d8bff, &pose);
            }
            let pixels = painted(&canvas);
            assert!(pixels.len() > 60, "{kind:?} is drawn");
            assert!(canvas.pixels.contains(&0x3d8bff), "{kind:?} shows whose it is");
            let reach = (kind.stats().size.max(1) * TILE) / 2 + 9;
            let rises = if kind == Kind::Power { 22 } else { 0 };
            for at in pixels {
                let (x, y) = ((at % 120) as i32, (at / 120) as i32);
                assert!(
                    (x - 60).abs() <= reach && (y - 60 + rises / 2).abs() <= reach + rises / 2,
                    "{kind:?} at {x} {y}"
                );
            }
        }
    }

    #[test]
    fn a_unit_turns_to_its_heading_and_its_gun_to_its_aim() {
        let draw = |heading: f32, aim: f32| {
            let mut canvas = Canvas::new(60, 60);
            unit(&mut canvas, 30.0, 30.0, 1.0, Kind::Tank, 0x3d8bff, &Pose { heading, aim, ..Pose::default() });
            canvas
        };
        let (right, down, gun_down) = (
            draw(0.0, 0.0),
            draw(std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2),
            draw(0.0, std::f32::consts::FRAC_PI_2),
        );
        // The barrel reaches past the hull where the gun points.
        assert_ne!(right.get(40, 30), Some(0));
        assert_eq!(right.get(30, 41), Some(0));
        assert_ne!(down.get(30, 40), Some(0));
        assert_ne!(gun_down.get(30, 40), Some(0));
        assert_ne!(right.pixels, gun_down.pixels);
        assert_ne!(down.pixels, gun_down.pixels);
    }

    #[test]
    fn a_blast_grows_and_fades_and_a_hurt_building_smokes() {
        let count = |age: f32| {
            let mut canvas = Canvas::new(80, 80);
            blast(&mut canvas, 40.0, 40.0, 20.0, age);
            canvas.pixels.iter().filter(|p| **p != 0).count()
        };
        assert!(count(0.5) > count(0.05));
        assert_eq!(count(1.0), 0, "gone at the end");

        let draw = |hurt: f32| {
            let mut canvas = Canvas::new(100, 100);
            building(&mut canvas, 50.0, 50.0, 1.0, Kind::Power, 0x3d8bff, &Pose { hurt, ..Pose::default() });
            canvas.pixels
        };
        assert_ne!(draw(0.0), draw(0.6));
        assert_ne!(draw(0.6), draw(0.9));
    }
}
