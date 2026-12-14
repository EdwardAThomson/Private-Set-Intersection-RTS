//! The ground: the whole map painted once, and the fog laid over the part of it in view.
//!
//! The terrain is the same for both players and known to both from the start, so painting all of it gives
//! nothing away. What a side has not seen is covered by the fog afterwards.

use sim::map::{Map, Terrain};
use sim::side::Side;
use sim::Cell;

use crate::canvas::{mix, Canvas, Rect};
use crate::ui::TILE;

/// The map as a picture, [`TILE`] pixels a tile.
pub struct Ground {
    pub width: i32,
    pub height: i32,
    pixels: Vec<u32>,
}

/// A number from a place, the same every time: for grain that does not shimmer.
fn hash(x: i32, y: i32, salt: u32) -> u32 {
    let mut h =
        (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ salt.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^ (h >> 15)
}

/// Soft noise between 0 and 1: values on a grid `cell` pixels apart, smoothed between.
fn noise(x: i32, y: i32, cell: i32, salt: u32) -> f32 {
    let (gx, gy) = (x.div_euclid(cell), y.div_euclid(cell));
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (fx, fy) = (ease(x.rem_euclid(cell) as f32 / cell as f32), ease(y.rem_euclid(cell) as f32 / cell as f32));
    let corner = |dx: i32, dy: i32| (hash(gx + dx, gy + dy, salt) & 0xffff) as f32 / 65535.0;
    let (top, bottom) = (corner(0, 0) * (1.0 - fx) + corner(1, 0) * fx, corner(0, 1) * (1.0 - fx) + corner(1, 1) * fx);
    top * (1.0 - fy) + bottom * fy
}

impl Ground {
    pub fn new(map: &Map) -> Ground {
        let (width, height) = (map.width * TILE, map.height * TILE);
        let mut pixels = vec![0u32; (width * height) as usize];
        let kind = |x: i32, y: i32| {
            let cell = Cell::new(x, y);
            if map.inside(cell) {
                map.terrain(cell)
            } else {
                Terrain::Rock
            }
        };
        let kind_at = |px: i32, py: i32| kind(px.div_euclid(TILE), py.div_euclid(TILE));
        // How far a pixel is from the nearest tile `is` holds for: nothing if its own does, else the nearest
        // of the eight around.
        let near = |px: i32, py: i32, is: &dyn Fn(Terrain) -> bool| -> f32 {
            let (tx, ty, lx, ly) = (px.div_euclid(TILE), py.div_euclid(TILE), px.rem_euclid(TILE), py.rem_euclid(TILE));
            if is(kind(tx, ty)) {
                return 0.0;
            }
            let mut best = f32::MAX;
            for (dx, dy) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                if is(kind(tx + dx, ty + dy)) {
                    let gap = |d: i32, l: i32| match d {
                        -1 => l as f32 + 0.5,
                        1 => (TILE - l) as f32 - 0.5,
                        _ => 0.0,
                    };
                    best = best.min((gap(dx, lx).powi(2) + gap(dy, ly).powi(2)).sqrt());
                }
            }
            best
        };
        // Lighter by `by` of 256, or darker if it is less than nothing.
        let light = |c: u32, by: f32| {
            if by >= 0.0 {
                mix(c, 0xffffff, by.min(200.0) as u32)
            } else {
                mix(c, 0x000000, (-by).min(200.0) as u32)
            }
        };
        for py in 0..height {
            for px in 0..width {
                let here = kind_at(px, py);
                let broad = noise(px, py, 37, 1);
                let fine = noise(px, py, 7, 2);
                let grain = hash(px, py, 3) & 15;
                // Rock and water do not end on the lines of the grid: their edges wander, and the strip
                // between is rubble or sand.
                let wander = 1.0 + noise(px, py, 9, 8) * 4.0 + fine * 1.5;
                let into_rock = near(px, py, &|t| t != Terrain::Rock) - wander;
                let into_water = near(px, py, &|t| t != Terrain::Water) - wander * 0.6;
                let colour = if here == Terrain::Rock && into_rock > 0.0 {
                    let mut c = mix(0x77736d, 0x9d988f, (broad * 120.0 + fine * 136.0) as u32);
                    // Facets: the stone rises and falls, and the light is from the top left.
                    c = light(c, (noise(px + 2, py + 2, 13, 7) - noise(px - 2, py - 2, 13, 7)) * 380.0);
                    c = mix(c, 0x000000, grain * 2);
                    if broad > 0.62 {
                        c = mix(c, 0x5d6b48, ((broad - 0.62) * 500.0).min(90.0) as u32);
                    }
                    // Cracks.
                    if (noise(px, py, 11, 5) - 0.5).abs() < 0.035 {
                        c = mix(c, 0x2c2a28, 130);
                    }
                    // The rim: bright where it faces the light, dark where it faces away.
                    if into_rock < 4.0 {
                        let strength = ((1.0 - into_rock / 4.0) * 170.0) as u32;
                        let lit = near(px - 3, py - 3, &|t| t != Terrain::Rock)
                            < near(px + 3, py + 3, &|t| t != Terrain::Rock);
                        c = mix(c, if lit { 0xe0dbd0 } else { 0x1d1c1b }, strength);
                    }
                    c
                } else if here == Terrain::Water && into_water > 0.0 {
                    let mut c = mix(0x4c93b8, 0x1b4873, (into_water * 20.0).clamp(0.0, 256.0) as u32);
                    c = light(c, (broad - 0.5) * 50.0);
                    // Long ripples.
                    if noise(px, py * 4, 23, 6) > 0.74 {
                        c = mix(c, 0xffffff, 26);
                    }
                    // Foam at the shore, and a fainter line of it further out.
                    if into_water < 1.6 + fine * 1.5 {
                        c = mix(c, 0xe8f3f7, 190);
                    } else if (into_water - 6.0).abs() < 0.4 + fine {
                        c = mix(c, 0xe8f3f7, 45);
                    }
                    c
                } else {
                    let mut c = mix(0x4a5e34, 0x6f8549, (broad * 200.0 + fine * 56.0) as u32);
                    // Drier grass in patches.
                    let dry = noise(px, py, 61, 9);
                    if dry > 0.58 {
                        c = mix(c, 0x8c8a4c, ((dry - 0.58) * 420.0).min(110.0) as u32);
                    }
                    if here == Terrain::Field {
                        // Bare earth where the ore lies, ragged at its edge.
                        let edge = near(px, py, &|t| t == Terrain::Ground);
                        let earth = mix(0x64543a, 0x85704a, (fine * 256.0) as u32);
                        c = mix(c, earth, ((edge + fine * 6.0 - 2.0) * 50.0).clamp(0.0, 235.0) as u32);
                    }
                    // The ground is not flat either.
                    c = light(c, (noise(px + 1, py + 1, 5, 10) - noise(px - 1, py - 1, 5, 10)) * 40.0);
                    c = mix(c, 0x000000, grain);
                    if here == Terrain::Ground {
                        // A tuft of darker grass here and there, a flower, a stone.
                        if hash(px / 2, py / 3, 4).is_multiple_of(61) {
                            c = mix(c, 0x35472a, 120);
                        }
                        let dot = hash(px / 2, py / 2, 11) % 1499;
                        if dot < 2 && dry < 0.5 {
                            c = [0xe9e3a2, 0xdadaf2][dot as usize];
                        } else if dot == 2 {
                            c = 0x9a968c;
                        }
                    }
                    if here == Terrain::Rock {
                        // Rubble at the foot of the rock.
                        c = mix(c, 0x6b675f, 70 + (hash(px / 2, py / 2, 12) & 63));
                    }
                    // Sand at the water's edge, wet where the water laps.
                    let shore = near(px, py, &|t| t == Terrain::Water);
                    if shore < 6.0 {
                        c = mix(c, mix(0xc2b280, 0xa89868, grain * 8), ((6.0 - shore) * 50.0).min(256.0) as u32);
                    }
                    if here == Terrain::Water {
                        c = mix(c, 0x7d7656, (120.0 - into_water * 30.0).clamp(0.0, 256.0) as u32);
                    }
                    // The shadow of rock up and to the left.
                    if kind_at(px - 3, py - 4) == Terrain::Rock {
                        c = mix(c, 0x000000, 105);
                    } else if kind_at(px - 7, py - 9) == Terrain::Rock {
                        c = mix(c, 0x000000, 55);
                    }
                    c
                };
                pixels[(py * width + px) as usize] = colour;
            }
        }
        Ground { width, height, pixels }
    }

    /// The colour of a tile from far off, for the small map.
    pub fn tint(&self, cell: Cell) -> u32 {
        let (mut r, mut g, mut b, mut n) = (0, 0, 0, 0);
        for (dx, dy) in [(6, 6), (18, 6), (12, 12), (6, 18), (18, 18)] {
            let (x, y) = (cell.x * TILE + dx, cell.y * TILE + dy);
            if x >= 0 && y >= 0 && x < self.width && y < self.height {
                let c = self.pixels[(y * self.width + x) as usize];
                (r, g, b, n) = (r + (c >> 16 & 255), g + (c >> 8 & 255), b + (c & 255), n + 1);
            }
        }
        match n {
            0 => 0,
            n => ((r / n) << 16) | ((g / n) << 8) | (b / n),
        }
    }

    /// Copies the part of the ground at `camera` into `view` of the canvas. Off the map is black.
    pub fn show(&self, canvas: &mut Canvas, view: Rect, camera: (i32, i32)) {
        let left = view.x.max(0);
        let right = (view.x + view.w).min(canvas.width);
        if right <= left {
            return;
        }
        for y in view.y.max(0)..(view.y + view.h).min(canvas.height) {
            let gy = y - view.y + camera.1;
            let row = (y * canvas.width) as usize;
            if gy < 0 || gy >= self.height {
                canvas.pixels[row + left as usize..row + right as usize].fill(0);
                continue;
            }
            for x in left..right {
                let gx = x - view.x + camera.0;
                canvas.pixels[row + x as usize] =
                    if gx >= 0 && gx < self.width { self.pixels[(gy * self.width + gx) as usize] } else { 0 };
            }
        }
    }
}

/// How dark the fog is over a tile, of 256: nothing in sight, dim over what was seen before, black over what
/// never was.
fn fog_over(side: &Side, cell: Cell) -> f32 {
    if !side.map().inside(cell) || !side.explored(cell) {
        256.0
    } else if side.visible(cell) {
        0.0
    } else {
        125.0
    }
}

/// The fog over a tile and the eight around it, the tile itself counting most: so the edge of sight is a
/// soft curve, not the steps of the grid. Far from anything seen it is still wholly black.
fn fog_about(side: &Side, cell: Cell) -> f32 {
    let mut sum = 0.0;
    for (dx, dy, weight) in [
        (0, 0, 4.0),
        (-1, 0, 2.0),
        (1, 0, 2.0),
        (0, -1, 2.0),
        (0, 1, 2.0),
        (-1, -1, 1.0),
        (1, -1, 1.0),
        (-1, 1, 1.0),
        (1, 1, 1.0),
    ] {
        sum += fog_over(side, Cell::new(cell.x + dx, cell.y + dy)) * weight;
    }
    sum / 16.0
}

/// Lays the fog over `view`, shaded smoothly from tile to tile. It hides nothing that matters and shows nothing
/// that does: the ground is known to both players, and the side holds no enemy thing it was not shown.
pub fn fog(canvas: &mut Canvas, side: &Side, view: Rect, camera: (i32, i32)) {
    let half = TILE / 2;
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    // The fog is known at the middle of each tile, and shaded between four middles.
    let first = ((camera.0 - half).div_euclid(TILE), (camera.1 - half).div_euclid(TILE));
    let last = ((camera.0 + view.w + half).div_euclid(TILE), (camera.1 + view.h + half).div_euclid(TILE));
    for ty in first.1..=last.1 {
        for tx in first.0..=last.0 {
            let corners = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| fog_about(side, Cell::new(tx + dx, ty + dy)));
            if corners == [0.0; 4] {
                continue;
            }
            let (x0, y0) = (tx * TILE + half - camera.0 + view.x, ty * TILE + half - camera.1 + view.y);
            for y in y0.max(view.y)..(y0 + TILE).min(view.y + view.h).min(canvas.height) {
                let fy = ease((y - y0) as f32 / TILE as f32);
                for x in x0.max(view.x)..(x0 + TILE).min(view.x + view.w).min(canvas.width) {
                    let fx = ease((x - x0) as f32 / TILE as f32);
                    let top = corners[0] * (1.0 - fx) + corners[1] * fx;
                    let bottom = corners[2] * (1.0 - fx) + corners[3] * fx;
                    canvas.blend(x, y, 0x000000, (top * (1.0 - fy) + bottom * fy) as u32);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ground_is_painted_once_for_the_whole_map_and_each_kind_looks_its_part() {
        let map = Map::parse(
            "A.....#.
             ......#.
             ..~~....
             ..~~...B",
        )
        .unwrap();
        let ground = Ground::new(&map);
        assert_eq!((ground.width, ground.height), (8 * TILE, 4 * TILE));
        let at = |x: i32, y: i32| ground.pixels[((y * TILE + TILE / 2) * ground.width + x * TILE + TILE / 2) as usize];
        let rgb = |c: u32| ((c >> 16) & 255, (c >> 8) & 255, c & 255);
        let grass = rgb(at(4, 1));
        assert!(grass.1 > grass.0 && grass.1 > grass.2, "grass is green: {grass:?}");
        let water = rgb(at(2, 2));
        assert!(water.2 > water.0 && water.2 > water.1, "water is blue: {water:?}");
        let rock = rgb(at(6, 0));
        assert!(rock.0.abs_diff(rock.2) < 20, "rock is grey: {rock:?}");

        let mut canvas = Canvas::new(50, 50);
        canvas.pixels.fill(0x123456);
        ground.show(&mut canvas, Rect::new(10, 10, 30, 30), (7 * TILE, 3 * TILE));
        assert_eq!(canvas.get(5, 5), Some(0x123456), "outside the view is left alone");
        assert_eq!(canvas.get(12, 12), Some(ground.pixels[((3 * TILE + 2) * ground.width + 7 * TILE + 2) as usize]));
        assert_eq!(canvas.get(38, 38), Some(0), "off the map is black");
    }
}
