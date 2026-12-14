//! The mouse and the keys: what is selected, where the view is, and the orders a click gives.
//!
//! Nothing here touches a window. [`Ui::input`] takes what the person did and the person's own side, and returns
//! orders, so every click can be tested.

use sim::kinds::Kind;
use sim::map::Map;
use sim::side::{footprint, Order, Side};
use sim::Cell;

use crate::canvas::Rect;

/// A tile on the screen, in pixels.
pub const TILE: i32 = 24;
/// The width of the panel down the right of the window.
pub const PANEL: i32 = 232;
/// The buttons, in the order drawn: buildings down the left, units down the right.
pub const BUTTONS: [Kind; 10] = [
    Kind::Power,
    Kind::Harvester,
    Kind::Refinery,
    Kind::Scout,
    Kind::Barracks,
    Kind::Infantry,
    Kind::Factory,
    Kind::Tank,
    Kind::Turret,
    Kind::Artillery,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Left,
    Right,
    Up,
    Down,
    Stop,
    Harvest,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// The mouse is at this pixel.
    Mouse(i32, i32),
    LeftDown,
    LeftUp,
    RightDown,
    /// A key went down (`true`) or came up.
    Key(Key, bool),
    /// The window is this large.
    Size(i32, i32),
}

pub struct Ui {
    pub size: (i32, i32),
    /// The pixel of the map at the top left of the view.
    pub camera: (i32, i32),
    pub mouse: (i32, i32),
    /// The person's own things that are selected, by id.
    pub selected: Vec<u32>,
    /// Where a box being dragged began.
    pub drag: Option<(i32, i32)>,
    /// The building being placed.
    pub placing: Option<Kind>,
    /// The scroll keys held: left, right, up, down.
    held: [bool; 4],
}

/// The building that would make a thing of this kind next: of those that can, the one with the least to do.
pub fn maker(side: &Side, kind: Kind) -> Option<u32> {
    let at = kind.stats().made_at?;
    side.entities().filter(|e| e.kind == at).min_by_key(|e| (e.queue.len(), e.id)).map(|e| e.id)
}

impl Ui {
    /// A view of the given size, on the person's headquarters.
    pub fn new(size: (i32, i32), side: &Side) -> Ui {
        let mut ui = Ui {
            size,
            camera: (0, 0),
            mouse: (0, 0),
            selected: Vec::new(),
            drag: None,
            placing: None,
            held: [false; 4],
        };
        if let Some(hq) = side.entities().find(|e| e.kind == Kind::Hq) {
            ui.look_at(side.map(), Cell::new(hq.cell.x + 1, hq.cell.y + 1));
        }
        ui
    }

    /// The part of the window that shows the map.
    pub fn world(&self) -> Rect {
        Rect::new(0, 0, (self.size.0 - PANEL).max(0), self.size.1)
    }

    pub fn panel(&self) -> Rect {
        Rect::new(self.size.0 - PANEL, 0, PANEL, self.size.1)
    }

    pub fn minimap(&self) -> Rect {
        Rect::new(self.size.0 - PANEL + 16, 40, 200, 200)
    }

    /// Each button's place and what it makes.
    pub fn buttons(&self) -> Vec<(Rect, Kind)> {
        let left = self.size.0 - PANEL + 16;
        BUTTONS
            .iter()
            .enumerate()
            .map(|(i, kind)| (Rect::new(left + (i as i32 % 2) * 104, 252 + (i as i32 / 2) * 50, 96, 44), *kind))
            .collect()
    }

    /// The tile under a pixel of the window.
    pub fn cell_at(&self, x: i32, y: i32) -> Cell {
        Cell::new((x + self.camera.0).div_euclid(TILE), (y + self.camera.1).div_euclid(TILE))
    }

    /// The pixel of the window at the top left of a tile.
    pub fn pixel_of(&self, cell: Cell) -> (i32, i32) {
        (cell.x * TILE - self.camera.0, cell.y * TILE - self.camera.1)
    }

    /// Where a building being placed would stand: its top-left tile, with the mouse over its middle.
    pub fn placing_at(&self, kind: Kind) -> Cell {
        let under = self.cell_at(self.mouse.0, self.mouse.1);
        let back = (kind.stats().size - 1) / 2;
        Cell::new(under.x - back, under.y - back)
    }

    /// The tile of the map under a pixel of the small map.
    fn minimap_cell(&self, map: &Map, x: i32, y: i32) -> Cell {
        let r = self.minimap();
        Cell::new(
            ((x - r.x) * map.width / r.w).clamp(0, map.width - 1),
            ((y - r.y) * map.height / r.h).clamp(0, map.height - 1),
        )
    }

    /// Puts a tile in the middle of the view.
    pub fn look_at(&mut self, map: &Map, cell: Cell) {
        let world = self.world();
        self.camera = (cell.x * TILE + TILE / 2 - world.w / 2, cell.y * TILE + TILE / 2 - world.h / 2);
        self.keep_on(map);
    }

    /// Keeps the view on the map.
    fn keep_on(&mut self, map: &Map) {
        let world = self.world();
        self.camera.0 = self.camera.0.clamp(0, (map.width * TILE - world.w).max(0));
        self.camera.1 = self.camera.1.clamp(0, (map.height * TILE - world.h).max(0));
    }

    /// Moves the view for the scroll keys held, `pixels` in each direction held.
    pub fn scroll(&mut self, map: &Map, pixels: i32) {
        let step = |back: bool, on: bool| (on as i32 - back as i32) * pixels;
        self.camera.0 += step(self.held[0], self.held[1]);
        self.camera.1 += step(self.held[2], self.held[3]);
        self.keep_on(map);
    }

    /// Forgets what is selected and no longer there.
    pub fn prune(&mut self, side: &Side) {
        self.selected.retain(|id| side.entity(*id).is_some());
    }

    /// The selected things that can be given orders to move.
    fn units(&self, side: &Side) -> Vec<u32> {
        self.selected.iter().copied().filter(|id| side.entity(*id).is_some_and(|e| !e.kind.is_building())).collect()
    }

    /// Takes what the person did, and returns the orders it gives.
    pub fn input(&mut self, input: Input, side: &Side) -> Vec<Order> {
        let map = side.map();
        let (x, y) = self.mouse;
        match input {
            Input::Mouse(x, y) => self.mouse = (x, y),
            Input::Size(w, h) => {
                self.size = (w, h);
                self.keep_on(map);
            }
            Input::Key(key, down) => match key {
                Key::Left => self.held[0] = down,
                Key::Right => self.held[1] = down,
                Key::Up => self.held[2] = down,
                Key::Down => self.held[3] = down,
                Key::Stop if down => return vec![Order::Stop { units: self.units(side) }],
                Key::Harvest if down => return vec![Order::Harvest { units: self.units(side) }],
                Key::Cancel if down && self.placing.take().is_none() => self.selected.clear(),
                _ => {}
            },
            Input::LeftDown if self.minimap().contains(x, y) => {
                let cell = self.minimap_cell(map, x, y);
                self.look_at(map, cell);
            }
            Input::LeftDown if self.panel().contains(x, y) => {
                let Some((_, kind)) = self.buttons().into_iter().find(|(r, _)| r.contains(x, y)) else {
                    return Vec::new();
                };
                let Some(at) = maker(side, kind) else { return Vec::new() };
                if kind.is_building() {
                    self.placing = (side.money >= kind.stats().cost).then_some(kind);
                } else {
                    return vec![Order::Train { at, kind }];
                }
            }
            Input::LeftDown => match self.placing {
                Some(kind) => {
                    let at = self.placing_at(kind);
                    if side.can_place(kind, at) {
                        self.placing = None;
                        return vec![Order::Build { kind, at }];
                    }
                }
                None => self.drag = Some((x, y)),
            },
            Input::LeftUp => {
                let Some(start) = self.drag.take() else { return Vec::new() };
                if (x - start.0).abs() < 5 && (y - start.1).abs() < 5 {
                    // A click: the unit on the tile, or else the building over it.
                    let cell = self.cell_at(x, y);
                    let unit = side.entities().find(|e| !e.kind.is_building() && e.cell == cell);
                    let building = side.entities().find(|e| e.kind.is_building() && e.tiles().contains(&cell));
                    self.selected = unit.or(building).map(|e| e.id).into_iter().collect();
                } else {
                    // A box: every unit whose middle is in it.
                    let (left, right) = (start.0.min(x), start.0.max(x));
                    let (top, bottom) = (start.1.min(y), start.1.max(y));
                    let inside = |cell: Cell| {
                        let (px, py) = self.pixel_of(cell);
                        let (cx, cy) = (px + TILE / 2, py + TILE / 2);
                        cx >= left && cx <= right && cy >= top && cy <= bottom
                    };
                    self.selected =
                        side.entities().filter(|e| !e.kind.is_building() && inside(e.cell)).map(|e| e.id).collect();
                }
            }
            Input::RightDown if self.placing.take().is_some() => {}
            Input::RightDown if self.minimap().contains(x, y) => {
                let units = self.units(side);
                if !units.is_empty() {
                    return vec![Order::Move { units, to: self.minimap_cell(map, x, y) }];
                }
            }
            Input::RightDown if self.panel().contains(x, y) => {
                // On a button: take back the last thing of that kind waiting to be made.
                let Some((_, kind)) = self.buttons().into_iter().find(|(r, _)| r.contains(x, y)) else {
                    return Vec::new();
                };
                let waiting = side
                    .entities()
                    .filter(|e| {
                        Some(e.kind) == kind.stats().made_at && e.queue.last().is_some_and(|job| job.kind == kind)
                    })
                    .max_by_key(|e| e.queue.len());
                return waiting.map(|e| Order::Cancel { at: e.id }).into_iter().collect();
            }
            Input::RightDown => {
                let units = self.units(side);
                let cell = self.cell_at(x, y);
                if units.is_empty() || !map.inside(cell) {
                    return Vec::new();
                }
                // An enemy unit known to be on the tile, or a building remembered over it: attack it.
                let unit = side.known_units().into_iter().find(|s| s.cell == cell).map(|s| s.id);
                let building = side.ghosts().find(|g| footprint(g.kind, g.cell).contains(&cell)).map(|g| g.id);
                if let Some(target) = unit.or(building) {
                    return vec![Order::Attack { units, target }];
                }
                // On a field, harvesters harvest; everything else goes there.
                let (harvesters, others): (Vec<u32>, Vec<u32>) = units.into_iter().partition(|id| {
                    side.ore_left(cell) > 0 && side.entity(*id).is_some_and(|e| e.kind == Kind::Harvester)
                });
                let mut orders = Vec::new();
                if !harvesters.is_empty() {
                    orders.push(Order::Harvest { units: harvesters });
                }
                if !others.is_empty() {
                    orders.push(Order::Move { units: others, to: cell });
                }
                return orders;
            }
        }
        Vec::new()
    }
}
