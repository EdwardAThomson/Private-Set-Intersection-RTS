//! Maps made from a seed. Each is the same turned half a circle about its centre, so neither player's ground is
//! better, and each has a way through from one start to the other.

use crate::map::{Map, Terrain};
use crate::Cell;

/// The maps the game offers, by name: a size and a seed each.
pub const MAPS: [(&str, i32, u64); 4] = [("crossing", 48, 3), ("quarry", 64, 11), ("lakes", 64, 27), ("wide", 80, 5)];

/// A named map.
pub fn named(name: &str) -> Option<Map> {
    MAPS.iter().find(|(n, _, _)| *n == name).map(|(_, size, seed)| make(*size, *seed))
}

/// A small generator of numbers from a seed (SplitMix64), used only to lay maps out.
struct Numbers(u64);

impl Numbers {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number from `low` up to but not including `high`.
    fn range(&mut self, low: i32, high: i32) -> i32 {
        low + (self.next() % (high - low).max(1) as u64) as i32
    }
}

/// A square map of `size` tiles a side. The same size and seed always give the same map.
pub fn make(size: i32, seed: u64) -> Map {
    let mut seed = seed;
    loop {
        let map = attempt(size, seed);
        if connected(&map) {
            return map;
        }
        // Rock or water cut the starts off from each other: lay it out again.
        seed = seed.wrapping_add(0x1000);
    }
}

fn attempt(size: i32, seed: u64) -> Map {
    let mut numbers = Numbers(seed);
    let a = Cell::new(6, 6);
    let mirror = |c: Cell| Cell::new(size - 1 - c.x, size - 1 - c.y);
    // The second start is the first turned about the centre; a headquarters is three tiles a side.
    let b = Cell::new(size - 1 - a.x - 2, size - 1 - a.y - 2);
    let mut map = Map::open(size, size, [a, b]);
    let home = Cell::new(a.x + 1, a.y + 1);

    let blob = |map: &mut Map, numbers: &mut Numbers, terrain: Terrain, radius: i32, centre: Cell| {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let c = Cell::new(centre.x + dx, centre.y + dy);
                // A ragged edge: the corners of the square are sometimes left out.
                let ragged = dx.abs() == radius && dy.abs() == radius && numbers.range(0, 3) > 0;
                if !map.inside(c) || ragged || c.dist2(centre) > radius * radius + radius {
                    continue;
                }
                if c.steps(home) <= 8 || mirror(c).steps(home) <= 8 {
                    continue;
                }
                map.set(c, terrain);
                map.set(mirror(c), terrain);
            }
        }
    };

    let area = size * size;
    for _ in 0..area / 300 {
        let centre = Cell::new(numbers.range(0, size), numbers.range(0, size));
        let radius = numbers.range(1, 4);
        blob(&mut map, &mut numbers, Terrain::Rock, radius, centre);
    }
    for _ in 0..area / 1200 {
        let centre = Cell::new(numbers.range(0, size), numbers.range(0, size));
        let radius = numbers.range(2, 5);
        blob(&mut map, &mut numbers, Terrain::Water, radius, centre);
    }

    // A field by each start, and fields to fight over further out.
    let field = |map: &mut Map, centre: Cell, radius: i32| {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let c = Cell::new(centre.x + dx, centre.y + dy);
                if map.inside(c)
                    && c.dist2(centre) <= radius * radius + radius
                    && c.steps(home) > 4
                    && mirror(c).steps(home) > 4
                {
                    map.set(c, Terrain::Field);
                    map.set(mirror(c), Terrain::Field);
                }
            }
        }
    };
    field(&mut map, Cell::new(home.x + 9, home.y + 2), 2);
    field(&mut map, Cell::new(home.x + 2, home.y + 14), 2);
    for _ in 0..size / 24 {
        let centre = Cell::new(numbers.range(size / 4, 3 * size / 4), numbers.range(size / 4, 3 * size / 4));
        field(&mut map, centre, 2);
    }
    map
}

/// Whether a unit can walk from one start to the other.
fn connected(map: &Map) -> bool {
    let from = Cell::new(map.starts[0].x - 1, map.starts[0].y - 1);
    let to = Cell::new(map.starts[1].x - 1, map.starts[1].y - 1);
    let mut seen = vec![false; map.tiles()];
    let mut queue = vec![from];
    seen[map.index(from)] = true;
    while let Some(c) = queue.pop() {
        if c == to {
            return true;
        }
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let n = Cell::new(c.x + dx, c.y + dy);
            if map.passable(n) && !seen[map.index(n)] {
                seen[map.index(n)] = true;
                queue.push(n);
            }
        }
    }
    false
}
