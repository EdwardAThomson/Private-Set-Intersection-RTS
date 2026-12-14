//! The ground: public, and the same for both players. Nothing here changes during a game; what the players do to
//! the fields is each side's own record ([`crate::side::Side`]).

use crate::kinds::ORE_PER_TILE;
use crate::Cell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terrain {
    /// Open ground: units cross it and buildings stand on it.
    Ground,
    /// Units cannot cross it.
    Rock,
    /// Units cannot cross it.
    Water,
    /// Ore to harvest. Units cross it; nothing is built on it.
    Field,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Map {
    pub width: i32,
    pub height: i32,
    terrain: Vec<Terrain>,
    /// Where each player's headquarters stands: the top-left tile of its footprint.
    pub starts: [Cell; 2],
}

impl Map {
    /// A map of open ground.
    pub fn open(width: i32, height: i32, starts: [Cell; 2]) -> Map {
        Map { width, height, terrain: vec![Terrain::Ground; (width * height) as usize], starts }
    }

    /// A map from text, a row per line: `.` ground, `#` rock, `~` water, `$` field, `A` and `B` the two starts
    /// (ground).
    pub fn parse(text: &str) -> Result<Map, String> {
        let rows: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        let height = rows.len() as i32;
        let width = rows.first().map_or(0, |r| r.chars().count()) as i32;
        if width == 0 {
            return Err("an empty map".to_string());
        }
        let mut terrain = Vec::with_capacity((width * height) as usize);
        let mut starts = [None, None];
        for (y, row) in rows.iter().enumerate() {
            if row.chars().count() as i32 != width {
                return Err(format!("row {y} is not {width} wide"));
            }
            for (x, c) in row.chars().enumerate() {
                let here = Cell::new(x as i32, y as i32);
                terrain.push(match c {
                    '.' => Terrain::Ground,
                    '#' => Terrain::Rock,
                    '~' => Terrain::Water,
                    '$' => Terrain::Field,
                    'A' => {
                        starts[0] = Some(here);
                        Terrain::Ground
                    }
                    'B' => {
                        starts[1] = Some(here);
                        Terrain::Ground
                    }
                    other => return Err(format!("row {y}: no terrain is written {other:?}")),
                });
            }
        }
        match starts {
            [Some(a), Some(b)] => Ok(Map { width, height, terrain, starts: [a, b] }),
            _ => Err("a map needs an A and a B".to_string()),
        }
    }

    /// The map as [`Map::parse`] reads it.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for y in 0..self.height {
            for x in 0..self.width {
                let here = Cell::new(x, y);
                out.push(if here == self.starts[0] {
                    'A'
                } else if here == self.starts[1] {
                    'B'
                } else {
                    match self.terrain(here) {
                        Terrain::Ground => '.',
                        Terrain::Rock => '#',
                        Terrain::Water => '~',
                        Terrain::Field => '$',
                    }
                });
            }
            out.push('\n');
        }
        out
    }

    pub fn inside(&self, cell: Cell) -> bool {
        cell.x >= 0 && cell.y >= 0 && cell.x < self.width && cell.y < self.height
    }

    /// The place of a tile in a per-tile array. The tile must be inside the map.
    pub fn index(&self, cell: Cell) -> usize {
        (cell.y * self.width + cell.x) as usize
    }

    pub fn tiles(&self) -> usize {
        (self.width * self.height) as usize
    }

    /// The terrain of a tile; rock outside the map.
    pub fn terrain(&self, cell: Cell) -> Terrain {
        if self.inside(cell) {
            self.terrain[self.index(cell)]
        } else {
            Terrain::Rock
        }
    }

    pub fn set(&mut self, cell: Cell, terrain: Terrain) {
        if self.inside(cell) {
            let i = self.index(cell);
            self.terrain[i] = terrain;
        }
    }

    /// Whether a unit can stand on the tile, as far as the ground goes.
    pub fn passable(&self, cell: Cell) -> bool {
        matches!(self.terrain(cell), Terrain::Ground | Terrain::Field)
    }

    /// Whether a building can stand on the tile, as far as the ground goes.
    pub fn buildable(&self, cell: Cell) -> bool {
        self.terrain(cell) == Terrain::Ground
    }

    /// The ore a tile held before anyone harvested it.
    pub fn ore(&self, cell: Cell) -> i32 {
        if self.terrain(cell) == Terrain::Field {
            ORE_PER_TILE
        } else {
            0
        }
    }

    /// Every field tile, in reading order.
    pub fn fields(&self) -> Vec<Cell> {
        let mut out = Vec::new();
        for y in 0..self.height {
            for x in 0..self.width {
                if self.terrain(Cell::new(x, y)) == Terrain::Field {
                    out.push(Cell::new(x, y));
                }
            }
        }
        out
    }
}
