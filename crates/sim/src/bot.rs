//! A simple scripted player. It reads one [`Side`], as a person at that side's screen would, and gives orders. It
//! follows a fixed plan: power, a refinery, a barracks, a factory; a scout to find the enemy; then an army, sent
//! at whatever of the enemy's it knows of. It is here to play whole games in tests and to give a person somebody
//! to play against, not to play well.

use crate::kinds::Kind;
use crate::side::{footprint, Entity, Order, Side, Sighting, Task};
use crate::Cell;

pub struct Bot {
    /// How large an army it gathers before it attacks.
    army: usize,
    attacking: bool,
}

/// Ticks between its looks at the game.
const THINK_EVERY: u32 = 10;

impl Bot {
    /// A scripted player. `style` varies how long it waits before attacking.
    pub fn new(style: u32) -> Bot {
        Bot { army: 6 + (style % 4) as usize * 2, attacking: false }
    }

    /// Its orders for this tick: none on most ticks.
    pub fn orders(&mut self, side: &Side) -> Vec<Order> {
        if !side.tick.is_multiple_of(THINK_EVERY) {
            return Vec::new();
        }
        let mut orders = Vec::new();
        let count = |kind: Kind| {
            side.entities().filter(|e| e.kind == kind).count()
                + side.entities().map(|e| e.queue.iter().filter(|j| j.kind == kind).count()).sum::<usize>()
        };
        let hq = side.entities().find(|e| e.kind == Kind::Hq);
        let (gives, needs) = side.power();

        // The next building.
        let next = if count(Kind::Power) == 0 {
            Some(Kind::Power)
        } else if count(Kind::Refinery) == 0 {
            Some(Kind::Refinery)
        } else if count(Kind::Barracks) == 0 {
            Some(Kind::Barracks)
        } else if gives < needs + 40 {
            Some(Kind::Power)
        } else if count(Kind::Factory) == 0 {
            Some(Kind::Factory)
        } else if count(Kind::Refinery) < 2 && side.money > 1200 {
            Some(Kind::Refinery)
        } else if count(Kind::Turret) < 2 && side.money > 1000 {
            Some(Kind::Turret)
        } else {
            None
        };
        // What to spend on, the most wanted first. It buys down the list and stops at the first thing it cannot
        // yet afford, so that money a building is waiting for is not spent on soldiers.
        let mut money = side.money;
        let mut wants: Vec<(Kind, Option<u32>)> = Vec::new();
        if let Some(kind) = next.filter(|_| hq.is_some_and(|hq| hq.queue.is_empty())) {
            wants.push((kind, None));
        }
        let idle = |kind: Kind| side.entities().find(|e| e.kind == kind && e.queue.is_empty()).map(|e| e.id);
        if let Some(factory) = idle(Kind::Factory) {
            if count(Kind::Harvester) < 2 * count(Kind::Refinery) {
                wants.push((Kind::Harvester, Some(factory)));
            }
        }
        if let Some(barracks) = idle(Kind::Barracks) {
            if count(Kind::Scout) == 0 && side.ghosts().next().is_none() {
                wants.push((Kind::Scout, Some(barracks)));
            } else if count(Kind::Infantry) < 6 {
                wants.push((Kind::Infantry, Some(barracks)));
            }
        }
        if let Some(factory) = idle(Kind::Factory) {
            let kind = if count(Kind::Tank) <= 2 * count(Kind::Artillery) + 2 { Kind::Tank } else { Kind::Artillery };
            wants.push((kind, Some(factory)));
        }
        let mut busy: Vec<u32> = Vec::new();
        for (kind, maker) in wants {
            if money < kind.stats().cost {
                break;
            }
            match maker {
                None => match hq.and_then(|hq| place_for(side, kind, hq)) {
                    Some(at) => orders.push(Order::Build { kind, at }),
                    None => continue,
                },
                Some(at) if !busy.contains(&at) => {
                    busy.push(at);
                    orders.push(Order::Train { at, kind });
                }
                Some(_) => continue,
            }
            money -= kind.stats().cost;
        }

        // The scout goes to look at the other start.
        let enemy_start = side.map().starts[1 - side.player];
        let enemy_home = Cell::new(enemy_start.x + 1, enemy_start.y + 1);
        let scouts: Vec<u32> =
            side.entities().filter(|e| e.kind == Kind::Scout && e.task == Task::Idle).map(|e| e.id).collect();
        if !scouts.is_empty() && !side.visible(enemy_home) {
            orders.push(Order::Move { units: scouts, to: enemy_home });
        }

        // The army: gather by the headquarters, then go for the enemy's buildings.
        let army: Vec<&Entity> =
            side.entities().filter(|e| matches!(e.kind, Kind::Infantry | Kind::Tank | Kind::Artillery)).collect();
        // With nothing left to make an army in, what there is goes.
        let can_grow = side.entities().any(|e| matches!(e.kind, Kind::Barracks | Kind::Factory));
        if army.len() >= self.army || !can_grow {
            self.attacking = true;
        } else if army.len() < self.army / 3 {
            self.attacking = false;
        }
        if self.attacking {
            // The remembered building nearest its own start first.
            let own_start = side.map().starts[side.player];
            let own_home = Cell::new(own_start.x + 1, own_start.y + 1);
            let middle = |g: &Sighting| {
                let size = g.kind.stats().size;
                Cell::new(2 * g.cell.x + size - 1, 2 * g.cell.y + size - 1)
            };
            let home = Cell::new(2 * own_home.x, 2 * own_home.y);
            let target = side.ghosts().min_by_key(|g| (middle(g).dist2(home), g.id));
            match target {
                Some(ghost) => {
                    let units: Vec<u32> =
                        army.iter().filter(|e| e.task != Task::Attack(ghost.id)).map(|e| e.id).collect();
                    if !units.is_empty() {
                        orders.push(Order::Attack { units, target: ghost.id });
                    }
                }
                None => {
                    // Nothing known of: to the other start, and from there to wherever has not been seen.
                    let to = if side.explored(enemy_home) { unexplored(side, enemy_home) } else { Some(enemy_home) };
                    if let Some(to) = to {
                        let units: Vec<u32> = army.iter().filter(|e| e.task == Task::Idle).map(|e| e.id).collect();
                        if !units.is_empty() {
                            orders.push(Order::Move { units, to });
                        }
                    }
                }
            }
        }
        orders
    }
}

/// A place for a building near the headquarters: the nearest that the rules allow and that leaves a tile clear
/// all round it, so units can get between the buildings. A refinery goes as near a field as it can.
fn place_for(side: &Side, kind: Kind, hq: &Entity) -> Option<Cell> {
    let taken: Vec<Cell> = side.entities().filter(|e| e.kind.is_building()).flat_map(|e| e.tiles()).collect();
    let fields = side.map().fields();
    // Twice the middle of a footprint, so that distances between middles stay whole numbers.
    let middle = |kind: Kind, at: Cell| {
        let size = kind.stats().size;
        Cell::new(2 * at.x + size - 1, 2 * at.y + size - 1)
    };
    let home = middle(hq.kind, hq.cell);
    #[allow(clippy::type_complexity)]
    let mut best: Option<((i32, i32, (i32, i32)), Cell)> = None;
    for y in hq.cell.y - 12..hq.cell.y + 15 {
        for x in hq.cell.x - 12..hq.cell.x + 15 {
            let at = Cell::new(x, y);
            if !side.can_place(kind, at) {
                continue;
            }
            let tiles = footprint(kind, at);
            if tiles.iter().any(|t| taken.iter().any(|b| b.steps(*t) <= 1)) {
                continue;
            }
            // Not on the doorstep of a field: harvesters need the way.
            if tiles.iter().any(|t| fields.iter().any(|f| f.steps(*t) <= 1)) {
                continue;
            }
            let here = middle(kind, at);
            let to_field = if kind == Kind::Refinery {
                fields.iter().map(|f| Cell::new(2 * f.x, 2 * f.y).dist2(here)).min().unwrap_or(0)
            } else {
                0
            };
            let key = (to_field, here.dist2(home), side.reading(here));
            if best.is_none_or(|b| key < b.0) {
                best = Some((key, at));
            }
        }
    }
    best.map(|(_, at)| at)
}

/// The tile nearest `from` that this side has never seen and a unit could stand on.
fn unexplored(side: &Side, from: Cell) -> Option<Cell> {
    let map = side.map();
    #[allow(clippy::type_complexity)]
    let mut best: Option<((i32, (i32, i32)), Cell)> = None;
    for y in 0..map.height {
        for x in 0..map.width {
            let c = Cell::new(x, y);
            if map.passable(c) && !side.explored(c) {
                let key = (c.dist2(from), side.reading(c));
                if best.is_none_or(|b| key < b.0) {
                    best = Some((key, c));
                }
            }
        }
    }
    best.map(|(_, c)| c)
}
