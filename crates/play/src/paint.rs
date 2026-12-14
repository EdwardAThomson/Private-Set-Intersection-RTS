//! A pen for drawing things that turn: shapes are given in the thing's own measure, with its nose along +x, and
//! the pen puts them on the canvas turned, scaled and smooth-edged.

use crate::canvas::{mix, Canvas};

pub struct Pen<'a> {
    pub canvas: &'a mut Canvas,
    /// Where the thing's middle is on the canvas.
    pub x: f32,
    pub y: f32,
    cos: f32,
    sin: f32,
    /// Pixels of canvas for each unit of the thing's own measure.
    pub scale: f32,
    /// How strongly colours are laid on, of 256.
    pub part: u32,
    /// Every colour is drawn part of the way to white: a thing that has just been hit.
    pub flash: bool,
}

impl<'a> Pen<'a> {
    pub fn new(canvas: &'a mut Canvas, x: f32, y: f32, angle: f32, scale: f32) -> Pen<'a> {
        Pen { canvas, x, y, cos: angle.cos(), sin: angle.sin(), scale, part: 256, flash: false }
    }

    /// The place on the canvas of a point of the thing.
    pub fn at(&self, lx: f32, ly: f32) -> (f32, f32) {
        (self.x + (lx * self.cos - ly * self.sin) * self.scale, self.y + (lx * self.sin + ly * self.cos) * self.scale)
    }

    /// A pen for a part that turns by itself, such as a turret: its middle at a point of this thing, turned
    /// `angle` further.
    pub fn turned(&mut self, lx: f32, ly: f32, angle: f32) -> Pen<'_> {
        let (x, y) = self.at(lx, ly);
        let (cos, sin) = (angle.cos(), angle.sin());
        Pen {
            canvas: self.canvas,
            x,
            y,
            cos: self.cos * cos - self.sin * sin,
            sin: self.sin * cos + self.cos * sin,
            scale: self.scale,
            part: self.part,
            flash: self.flash,
        }
    }

    fn ink(&self, colour: u32) -> u32 {
        if self.flash {
            mix(colour, 0xffffff, 170)
        } else {
            colour
        }
    }

    /// A disc.
    pub fn ball(&mut self, lx: f32, ly: f32, radius: f32, colour: u32) {
        let ((x, y), r) = (self.at(lx, ly), radius * self.scale);
        let ink = self.ink(colour);
        self.canvas.shape((x - r, y - r, x + r, y + r), ink, self.part, |px, py| {
            ((px - x).powi(2) + (py - y).powi(2)).sqrt() - r
        });
    }

    /// A ring: the edge of a disc, `thick` wide.
    pub fn ring(&mut self, lx: f32, ly: f32, radius: f32, thick: f32, colour: u32) {
        let ((x, y), r, half) = (self.at(lx, ly), radius * self.scale, thick * self.scale / 2.0);
        let ink = self.ink(colour);
        let reach = r + half;
        self.canvas.shape((x - reach, y - reach, x + reach, y + reach), ink, self.part, |px, py| {
            (((px - x).powi(2) + (py - y).powi(2)).sqrt() - r).abs() - half
        });
    }

    /// A box with its middle at a point of the thing, half as wide and half as tall as given, its corners
    /// rounded by `round`. It turns with the thing.
    pub fn slab(&mut self, lx: f32, ly: f32, half_w: f32, half_h: f32, round: f32, colour: u32) {
        let (x, y) = self.at(lx, ly);
        let (hw, hh, round) = (half_w * self.scale, half_h * self.scale, round * self.scale);
        let (cos, sin) = (self.cos, self.sin);
        let reach = (hw * hw + hh * hh).sqrt();
        let ink = self.ink(colour);
        self.canvas.shape((x - reach, y - reach, x + reach, y + reach), ink, self.part, |px, py| {
            let (dx, dy) = (px - x, py - y);
            let (qx, qy) = ((dx * cos + dy * sin).abs() - hw + round, (-dx * sin + dy * cos).abs() - hh + round);
            (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - round
        });
    }

    /// A rod with round ends, from one point of the thing to another, `radius` thick each side of its line.
    pub fn rod(&mut self, from: (f32, f32), to: (f32, f32), radius: f32, colour: u32) {
        let (a, b, r) = (self.at(from.0, from.1), self.at(to.0, to.1), radius * self.scale);
        let (bx, by) = (b.0 - a.0, b.1 - a.1);
        let length = (bx * bx + by * by).max(0.0001);
        let ink = self.ink(colour);
        let bounds = (a.0.min(b.0) - r, a.1.min(b.1) - r, a.0.max(b.0) + r, a.1.max(b.1) + r);
        self.canvas.shape(bounds, ink, self.part, |px, py| {
            let (dx, dy) = (px - a.0, py - a.1);
            let along = ((dx * bx + dy * by) / length).clamp(0.0, 1.0);
            ((dx - bx * along).powi(2) + (dy - by * along).powi(2)).sqrt() - r
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inked(canvas: &Canvas) -> usize {
        canvas.pixels.iter().filter(|p| **p != 0).count()
    }

    #[test]
    fn a_ball_is_round_and_its_edge_is_smooth() {
        let mut canvas = Canvas::new(40, 40);
        Pen::new(&mut canvas, 20.0, 20.0, 0.0, 1.0).ball(0.0, 0.0, 10.0, 0xffffff);
        let area = inked(&canvas) as f32;
        assert!((area - 314.0).abs() < 40.0, "about pi r squared: {area}");
        assert_eq!(canvas.get(20, 20), Some(0xffffff));
        assert_eq!(canvas.get(2, 2), Some(0));
        assert!(canvas.pixels.iter().any(|p| *p != 0 && *p != 0xffffff), "part-covered pixels on the edge");
    }

    #[test]
    fn a_slab_turns_with_the_pen() {
        let mut flat = Canvas::new(60, 60);
        Pen::new(&mut flat, 30.0, 30.0, 0.0, 1.0).slab(0.0, 0.0, 20.0, 4.0, 0.0, 0xffffff);
        let mut upright = Canvas::new(60, 60);
        Pen::new(&mut upright, 30.0, 30.0, std::f32::consts::FRAC_PI_2, 1.0).slab(0.0, 0.0, 20.0, 4.0, 0.0, 0xffffff);
        assert_eq!((flat.get(48, 30), flat.get(30, 48)), (Some(0xffffff), Some(0)));
        assert_eq!((upright.get(48, 30), upright.get(30, 48)), (Some(0), Some(0xffffff)));
        // Twice the scale, four times the area.
        let mut big = Canvas::new(120, 120);
        Pen::new(&mut big, 60.0, 60.0, 0.3, 2.0).slab(0.0, 0.0, 20.0, 4.0, 1.0, 0xffffff);
        let ratio = inked(&big) as f32 / inked(&flat) as f32;
        assert!((ratio - 4.0).abs() < 0.4, "{ratio}");
    }

    #[test]
    fn a_turret_turns_about_its_own_middle() {
        let mut canvas = Canvas::new(60, 60);
        let mut pen = Pen::new(&mut canvas, 30.0, 30.0, 0.0, 1.0);
        // A barrel from a turret that sits 5 ahead of the middle and points straight down the canvas.
        pen.turned(5.0, 0.0, std::f32::consts::FRAC_PI_2).rod((0.0, 0.0), (15.0, 0.0), 1.5, 0xffffff);
        assert_eq!(canvas.get(35, 44), Some(0xffffff));
        assert_eq!(canvas.get(48, 30), Some(0));
    }

    #[test]
    fn shapes_off_the_canvas_draw_nothing_and_do_no_harm() {
        let mut canvas = Canvas::new(10, 10);
        let mut pen = Pen::new(&mut canvas, -50.0, 500.0, 1.0, 3.0);
        pen.ball(0.0, 0.0, 9.0, 0xffffff);
        pen.slab(0.0, 0.0, 9.0, 3.0, 1.0, 0xffffff);
        pen.rod((0.0, 0.0), (5.0, 5.0), 1.0, 0xffffff);
        pen.ring(0.0, 0.0, 5.0, 1.0, 0xffffff);
        assert_eq!(inked(&canvas), 0);
    }
}
