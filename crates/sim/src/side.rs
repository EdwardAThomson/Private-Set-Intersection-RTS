//! One player's own game.
//!
//! A side holds its own units, buildings, money and the ore it has taken, and what it has been shown of the
//! enemy: the units in its sight at the last sight test, the buildings it remembers, and the shooters that gave
//! themselves away. It never holds anything else of the enemy.
//!
//! A turn of a side goes:
//!
//! ```text
//! begin_turn(shots)        the shots the other side fired at it last turn
//! sight(), records()       at a sight test: what it can see, and what stands on each of its own cells
//! observe(sight, seen)     at a sight test: the other side's records for the cells in its sight
//! tick(orders) -> shots    once per tick of the turn; the shots go to the other side
//! ```
//!
//! Its state after a turn depends on nothing but its state before, its orders, the shots and the records.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::kinds::{Kind, BUILD_REACH, HARVESTER_LOAD, HARVEST_PER_TICK, QUEUE_MAX, REVEAL_TICKS, START_MONEY};
use crate::map::{Map, Terrain};
use crate::{path, within, Cell};

/// What a unit has been told to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Task {
    Idle,
    Move(Cell),
    /// Go after an enemy thing, by its id, and fire at it.
    Attack(u32),
    /// Harvest: to a field, back to a refinery, and again. The field tile it is working, once chosen.
    Harvest(Option<Cell>),
}

/// Something waiting to be made in a building.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Job {
    pub kind: Kind,
    /// Where a building is to stand: the top-left tile of its footprint.
    pub at: Option<Cell>,
}

/// A unit or a building of this side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entity {
    pub id: u32,
    pub kind: Kind,
    /// The tile a unit stands on, or the top-left tile of a building's footprint.
    pub cell: Cell,
    pub hp: i32,
    /// Ticks until its weapon can fire again.
    pub cooldown: u32,
    pub task: Task,
    /// The steps still to take, the next one last, and the tile they lead to.
    path: Vec<Cell>,
    path_goal: Cell,
    /// Ticks until it can take its next step.
    wait: u32,
    /// Ticks it has stood behind one of its own side's units.
    stuck: u32,
    /// Ore aboard a harvester.
    pub load: i32,
    pub queue: Vec<Job>,
    /// Ticks of work done on the first job in the queue.
    pub progress: u32,
}

impl Entity {
    fn new(id: u32, kind: Kind, cell: Cell) -> Entity {
        Entity {
            id,
            kind,
            cell,
            hp: kind.stats().hp,
            cooldown: 0,
            task: Task::Idle,
            path: Vec::new(),
            path_goal: cell,
            wait: 0,
            stuck: 0,
            load: 0,
            queue: Vec::new(),
            progress: 0,
        }
    }

    /// Every tile it covers.
    pub fn tiles(&self) -> Vec<Cell> {
        footprint(self.kind, self.cell)
    }
}

/// The tiles a thing of this kind covers when it stands at `cell`.
pub fn footprint(kind: Kind, cell: Cell) -> Vec<Cell> {
    let size = kind.stats().size.max(1);
    let mut tiles = Vec::with_capacity((size * size) as usize);
    for dy in 0..size {
        for dx in 0..size {
            tiles.push(Cell::new(cell.x + dx, cell.y + dy));
        }
    }
    tiles
}

/// The tile of a thing's footprint nearest to `from`.
fn nearest_tile(kind: Kind, cell: Cell, from: Cell) -> Cell {
    let size = kind.stats().size.max(1);
    Cell::new(from.x.clamp(cell.x, cell.x + size - 1), from.y.clamp(cell.y, cell.y + size - 1))
}

/// An order from the player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    Move {
        units: Vec<u32>,
        to: Cell,
    },
    Attack {
        units: Vec<u32>,
        target: u32,
    },
    Harvest {
        units: Vec<u32>,
    },
    Stop {
        units: Vec<u32>,
    },
    /// Put a building in the headquarters' queue, to stand with its top-left tile at `at`.
    Build {
        kind: Kind,
        at: Cell,
    },
    /// Put a unit in a building's queue.
    Train {
        at: u32,
        kind: Kind,
    },
    /// Take the last job out of a building's queue, for its money back.
    Cancel {
        at: u32,
    },
}

/// A shot, as the side fired at is told of it. It names the shooter, which is how firing gives a unit away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shot {
    pub shooter: u32,
    pub kind: Kind,
    /// Where the shooter stood.
    pub from: Cell,
    /// The tile aimed at.
    pub at: Cell,
    /// The unit aimed at, for a weapon that hits one thing; `None` for a shot at a building or one that bursts.
    pub target: Option<u32>,
}

/// An enemy thing as this side was shown it.
///
/// Its fields lie in memory in the order written, so that a search of a machine's memory for an enemy thing
/// knows what it is looking for ([`Sighting::image`]). The game's rules do not depend on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Sighting {
    pub id: u32,
    pub kind: Kind,
    /// A unit's tile, or the top-left tile of a building.
    pub cell: Cell,
    pub hp: i32,
}

impl Sighting {
    /// The bytes of [`Sighting::image`] that say which thing it is and where: its id and kind, and its tile.
    /// The three after the kind are filler, and the last four are its health.
    pub const IMAGE_WHICH: std::ops::Range<usize> = 0..5;
    pub const IMAGE_WHERE: std::ops::Range<usize> = 8..16;

    /// This sighting as it lies in the memory of a machine built for a browser, which keeps numbers low byte
    /// first: the id, the kind and three bytes of filler, the tile across and down, the health.
    pub fn image(&self) -> [u8; 20] {
        let mut bytes = [0; 20];
        bytes[0..4].copy_from_slice(&self.id.to_le_bytes());
        bytes[4] = self.kind as u8;
        bytes[8..12].copy_from_slice(&self.cell.x.to_le_bytes());
        bytes[12..16].copy_from_slice(&self.cell.y.to_le_bytes());
        bytes[16..20].copy_from_slice(&self.hp.to_le_bytes());
        bytes
    }
}

/// What stands on one tile of a side, as it tells a side that can see the tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Record {
    /// A unit on the tile: its id, kind and health.
    pub unit: Option<(u32, Kind, i32)>,
    /// A building over the tile: its id, kind, health and top-left tile.
    pub building: Option<(u32, Kind, i32, Cell)>,
    /// The ore this side has taken from the tile.
    pub taken: i32,
}

/// One player's own game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Side {
    pub player: usize,
    map: Arc<Map>,
    pub tick: u32,
    pub money: i32,
    next_id: u32,
    entities: BTreeMap<u32, Entity>,
    /// The ore this side has taken, by field tile.
    taken: BTreeMap<Cell, i32>,

    explored: Vec<bool>,
    visible: Vec<bool>,
    /// The enemy units in sight at the last sight test.
    seen: BTreeMap<u32, Sighting>,
    /// Enemy shooters that gave themselves away, each with the tick it is forgotten at.
    revealed: BTreeMap<u32, (Sighting, u32)>,
    /// Enemy buildings as last seen.
    ghosts: BTreeMap<u32, Sighting>,
    /// The ore the enemy has taken, by field tile, as last seen.
    enemy_taken: BTreeMap<Cell, i32>,
}

impl Side {
    /// A side at the start of a game: a headquarters at the player's start, and money.
    pub fn new(map: Arc<Map>, player: usize) -> Side {
        let tiles = map.tiles();
        let start = map.starts[player];
        let mut side = Side {
            player,
            map,
            tick: 0,
            money: START_MONEY,
            next_id: 1,
            entities: BTreeMap::new(),
            taken: BTreeMap::new(),
            explored: vec![false; tiles],
            visible: vec![false; tiles],
            seen: BTreeMap::new(),
            revealed: BTreeMap::new(),
            ghosts: BTreeMap::new(),
            enemy_taken: BTreeMap::new(),
        };
        side.spawn(Kind::Hq, start);
        // It sees round its headquarters from the first moment; there is nothing of the enemy's there to be shown.
        let sight = side.sight();
        side.observe(&sight, &BTreeMap::new());
        side
    }

    /// Puts a thing on the map with no questions asked: for the start of a game, and for tests that set a scene.
    pub fn spawn(&mut self, kind: Kind, cell: Cell) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        self.entities.insert(id, Entity::new(id, kind, cell));
        id
    }

    pub fn map(&self) -> &Map {
        &self.map
    }

    /// The map, shared.
    pub fn map_arc(&self) -> Arc<Map> {
        Arc::clone(&self.map)
    }

    pub fn entity(&self, id: u32) -> Option<&Entity> {
        self.entities.get(&id)
    }

    /// Everything this side has, in id order.
    pub fn entities(&self) -> impl Iterator<Item = &Entity> {
        self.entities.values()
    }

    /// A side with no building left has lost.
    pub fn defeated(&self) -> bool {
        !self.entities.values().any(|e| e.kind.is_building())
    }

    /// The power its buildings give, and the power they need.
    pub fn power(&self) -> (i32, i32) {
        let (mut gives, mut needs) = (0, 0);
        for e in self.entities.values() {
            let power = e.kind.stats().power;
            if power > 0 {
                gives += power;
            } else {
                needs -= power;
            }
        }
        (gives, needs)
    }

    /// Whether the tile was in sight at the last sight test.
    pub fn visible(&self, cell: Cell) -> bool {
        self.map.inside(cell) && self.visible[self.map.index(cell)]
    }

    /// Whether the tile has ever been in sight.
    pub fn explored(&self, cell: Cell) -> bool {
        self.map.inside(cell) && self.explored[self.map.index(cell)]
    }

    /// The enemy units this side knows of now: those in sight at the last test, and shooters that gave
    /// themselves away since. In id order.
    pub fn known_units(&self) -> Vec<Sighting> {
        let mut known = self.seen.clone();
        for (id, (sighting, _)) in &self.revealed {
            known.entry(*id).or_insert(*sighting);
        }
        known.into_values().collect()
    }

    /// The enemy buildings this side remembers, in id order.
    pub fn ghosts(&self) -> impl Iterator<Item = &Sighting> {
        self.ghosts.values()
    }

    /// The ore left on a tile, as far as this side knows.
    pub fn ore_left(&self, cell: Cell) -> i32 {
        let gone = self.taken.get(&cell).copied().unwrap_or(0) + self.enemy_taken.get(&cell).copied().unwrap_or(0);
        (self.map.ore(cell) - gone).max(0)
    }

    // ---- The start of a turn: what the other side did to this one. ----

    /// Takes the shots the other side fired at this one during its last turn: the damage, and the shooters now
    /// known. Whatever is destroyed is gone before anything else happens this turn.
    pub fn begin_turn(&mut self, shots: &[Shot]) {
        for shot in shots {
            let Some(weapon) = shot.kind.stats().weapon else { continue };
            let forget_at = self.tick + REVEAL_TICKS;
            let shooter = Sighting { id: shot.shooter, kind: shot.kind, cell: shot.from, hp: shot.kind.stats().hp };
            if !shot.kind.is_building() {
                self.revealed.insert(shot.shooter, (shooter, forget_at));
            } else {
                self.ghosts.entry(shot.shooter).or_insert(shooter);
            }

            let mut hit: Vec<u32> = Vec::new();
            if weapon.splash > 0 {
                for e in self.entities.values() {
                    if e.tiles().iter().any(|t| within(t.dist2(shot.at), weapon.splash)) {
                        hit.push(e.id);
                    }
                }
            } else if let Some(target) = shot.target {
                // A unit that has moved a tile since it was aimed at is still hit; further, and the shot misses.
                if self.entities.get(&target).is_some_and(|e| !e.kind.is_building() && e.cell.steps(shot.at) <= 1) {
                    hit.push(target);
                }
            } else if let Some(e) =
                self.entities.values().find(|e| e.kind.is_building() && e.tiles().contains(&shot.at))
            {
                hit.push(e.id);
            }
            for id in hit {
                if let Some(e) = self.entities.get_mut(&id) {
                    e.hp -= weapon.damage[e.kind.stats().armour as usize];
                }
            }
        }
        self.entities.retain(|_, e| e.hp > 0);
    }

    // ---- A sight test. ----

    /// Every tile this side can see now: a disc about each unit, and about each tile of each building.
    pub fn sight(&self) -> BTreeSet<Cell> {
        let mut sight = BTreeSet::new();
        for e in self.entities.values() {
            let radius = e.kind.stats().sight;
            let size = e.kind.stats().size.max(1);
            for y in e.cell.y - radius..e.cell.y + size + radius {
                for x in e.cell.x - radius..e.cell.x + size + radius {
                    let c = Cell::new(x, y);
                    if self.map.inside(c) && within(c.dist2(nearest_tile(e.kind, e.cell, c)), radius) {
                        sight.insert(c);
                    }
                }
            }
        }
        sight
    }

    /// What stands on each tile of this side's that holds anything: a unit, a building, or a field it has
    /// harvested. This is all a side ever tells of itself, and only for tiles the other side can see.
    pub fn records(&self) -> BTreeMap<Cell, Record> {
        let mut records: BTreeMap<Cell, Record> = BTreeMap::new();
        for e in self.entities.values() {
            if e.kind.is_building() {
                for tile in e.tiles() {
                    records.entry(tile).or_default().building = Some((e.id, e.kind, e.hp, e.cell));
                }
            } else {
                records.entry(e.cell).or_default().unit = Some((e.id, e.kind, e.hp));
            }
        }
        for (cell, taken) in &self.taken {
            records.entry(*cell).or_default().taken = *taken;
        }
        records
    }

    /// Takes what the other side has on the tiles in this side's sight. `seen` must hold the other side's record
    /// for every tile of `sight` that has one, and may hold more: records outside the sight are not looked at.
    pub fn observe(&mut self, sight: &BTreeSet<Cell>, seen: &BTreeMap<Cell, Record>) {
        self.visible.iter_mut().for_each(|v| *v = false);
        for cell in sight {
            let i = self.map.index(*cell);
            self.visible[i] = true;
            self.explored[i] = true;
        }

        self.seen.clear();
        for cell in sight {
            let record = seen.get(cell).copied().unwrap_or_default();
            if let Some((id, kind, hp)) = record.unit {
                self.seen.insert(id, Sighting { id, kind, cell: *cell, hp });
            }
            if let Some((id, kind, hp, origin)) = record.building {
                self.ghosts.insert(id, Sighting { id, kind, cell: origin, hp });
            }
            if self.map.terrain(*cell) == Terrain::Field {
                if record.taken > 0 {
                    self.enemy_taken.insert(*cell, record.taken);
                } else {
                    self.enemy_taken.remove(cell);
                }
            }
        }

        // A remembered building is forgotten when one of its tiles is looked at and it is not there.
        let visible = &self.visible;
        let map = &self.map;
        self.ghosts.retain(|id, ghost| {
            footprint(ghost.kind, ghost.cell).iter().all(|tile| {
                let in_sight = map.inside(*tile) && visible[map.index(*tile)];
                !in_sight || seen.get(tile).and_then(|r| r.building).is_some_and(|b| b.0 == *id)
            })
        });
        // A shooter that is now seen is known better from the sight; one whose tile is seen without it has gone.
        let seen_units = &self.seen;
        self.revealed.retain(|id, (shooter, _)| {
            !seen_units.contains_key(id) && !(map.inside(shooter.cell) && visible[map.index(shooter.cell)])
        });
    }

    // ---- A tick. ----

    /// One tick of this side's own game. Returns the shots it fires, for the other side's next turn.
    pub fn tick(&mut self, orders: &[Order]) -> Vec<Shot> {
        for order in orders {
            self.obey(order);
        }
        let now = self.tick;
        self.revealed.retain(|_, (_, forget_at)| *forget_at > now);
        self.produce();
        self.act();
        let shots = self.fire();
        self.tick += 1;
        shots
    }

    fn obey(&mut self, order: &Order) {
        match order {
            Order::Move { units, to } => self.task(units, Task::Move(*to)),
            Order::Attack { units, target } => self.task(units, Task::Attack(*target)),
            Order::Harvest { units } => {
                for id in units {
                    if let Some(e) = self.entities.get_mut(id).filter(|e| e.kind == Kind::Harvester) {
                        e.task = Task::Harvest(None);
                        e.path.clear();
                    }
                }
            }
            Order::Stop { units } => self.task(units, Task::Idle),
            Order::Build { kind, at } => {
                let stats = kind.stats();
                let Some(hq) = self.entities.values().find(|e| e.kind == Kind::Hq).map(|e| e.id) else { return };
                if stats.made_at != Some(Kind::Hq) || self.money < stats.cost || !self.can_place(*kind, *at) {
                    return;
                }
                let queue = &mut self.entities.get_mut(&hq).expect("the headquarters just found").queue;
                if queue.len() < QUEUE_MAX {
                    queue.push(Job { kind: *kind, at: Some(*at) });
                    self.money -= stats.cost;
                }
            }
            Order::Train { at, kind } => {
                let stats = kind.stats();
                let Some(maker) = self.entities.get_mut(at) else { return };
                if kind.is_building() || stats.made_at != Some(maker.kind) || self.money < stats.cost {
                    return;
                }
                if maker.queue.len() < QUEUE_MAX {
                    maker.queue.push(Job { kind: *kind, at: None });
                    self.money -= stats.cost;
                }
            }
            Order::Cancel { at } => {
                let Some(maker) = self.entities.get_mut(at) else { return };
                if let Some(job) = maker.queue.pop() {
                    if maker.queue.is_empty() {
                        maker.progress = 0;
                    }
                    self.money += job.kind.stats().cost;
                }
            }
        }
    }

    fn task(&mut self, units: &[u32], task: Task) {
        for id in units {
            if let Some(e) = self.entities.get_mut(id).filter(|e| !e.kind.is_building()) {
                e.task = task;
                e.path.clear();
                e.stuck = 0;
            }
        }
    }

    /// Whether a building of this kind can go up with its top-left tile at `at`: on open ground this side can
    /// see, clear of everything it knows of, and near one of its own buildings.
    pub fn can_place(&self, kind: Kind, at: Cell) -> bool {
        if !kind.is_building() {
            return false;
        }
        let tiles = footprint(kind, at);
        let own_buildings = self.building_tiles();
        let clear = tiles.iter().all(|t| {
            self.map.inside(*t)
                && self.map.buildable(*t)
                && self.visible(*t)
                && !own_buildings.contains_key(t)
                && !self.entities.values().any(|e| !e.kind.is_building() && e.cell == *t)
                && !self.ghosts.values().any(|g| footprint(g.kind, g.cell).contains(t))
                && !self.seen.values().any(|s| s.cell == *t)
        });
        clear && tiles.iter().any(|t| own_buildings.keys().any(|b| b.steps(*t) <= BUILD_REACH))
    }

    /// This side's building tiles, each with its building's id.
    fn building_tiles(&self) -> BTreeMap<Cell, u32> {
        let mut tiles = BTreeMap::new();
        for e in self.entities.values().filter(|e| e.kind.is_building()) {
            for tile in e.tiles() {
                tiles.insert(tile, e.id);
            }
        }
        tiles
    }

    /// The tiles no unit of this side can enter: bad ground, its own buildings, and the enemy buildings it
    /// remembers. Enemy units block nothing.
    fn blocked_tiles(&self) -> Vec<bool> {
        let mut blocked = vec![false; self.map.tiles()];
        for y in 0..self.map.height {
            for x in 0..self.map.width {
                let c = Cell::new(x, y);
                blocked[self.map.index(c)] = !self.map.passable(c);
            }
        }
        for tile in self.building_tiles().keys() {
            blocked[self.map.index(*tile)] = true;
        }
        for ghost in self.ghosts.values() {
            for tile in footprint(ghost.kind, ghost.cell) {
                if self.map.inside(tile) {
                    blocked[self.map.index(tile)] = true;
                }
            }
        }
        blocked
    }

    fn unit_tiles(&self) -> BTreeSet<Cell> {
        self.entities.values().filter(|e| !e.kind.is_building()).map(|e| e.cell).collect()
    }

    /// Work on the first job of every queue, and what comes of a finished one.
    fn produce(&mut self) {
        let (gives, needs) = self.power();
        // Short of power, the work goes at half speed.
        if gives < needs && self.tick % 2 == 1 {
            return;
        }
        let makers: Vec<u32> = self.entities.values().filter(|e| !e.queue.is_empty()).map(|e| e.id).collect();
        for id in makers {
            let maker = self.entities.get_mut(&id).expect("a maker just listed");
            let job = maker.queue[0];
            if maker.progress < job.kind.stats().build_ticks {
                maker.progress += 1;
            }
            if maker.progress < job.kind.stats().build_ticks {
                continue;
            }
            let (kind, cell) = (maker.kind, maker.cell);
            let made = match job.at {
                // A building waits, finished, until its place is free.
                Some(at) if self.can_place(job.kind, at) => {
                    self.spawn(job.kind, at);
                    if job.kind == Kind::Refinery {
                        // A refinery comes with a harvester, already at work.
                        if let Some(tile) = self.free_tile_by(Kind::Refinery, at) {
                            let harvester = self.spawn(Kind::Harvester, tile);
                            self.entities.get_mut(&harvester).expect("just made").task = Task::Harvest(None);
                        }
                    }
                    true
                }
                Some(_) => false,
                // A unit waits, finished, until there is a tile beside its maker to stand on.
                None => match self.free_tile_by(kind, cell) {
                    Some(tile) => {
                        let unit = self.spawn(job.kind, tile);
                        if job.kind == Kind::Harvester {
                            self.entities.get_mut(&unit).expect("just made").task = Task::Harvest(None);
                        }
                        true
                    }
                    None => false,
                },
            };
            if made {
                let maker = self.entities.get_mut(&id).expect("a maker just listed");
                maker.queue.remove(0);
                maker.progress = 0;
            }
        }
    }

    /// A tile's place in this side's own reading order: the first player reads from the top left, the second from
    /// the bottom right. Ties are broken by it, so that on a map that is the same turned half round, the same
    /// play comes out the same turned half round, and neither seat is the better one.
    pub fn reading(&self, cell: Cell) -> (i32, i32) {
        if self.player == 0 {
            (cell.y, cell.x)
        } else {
            (-cell.y, -cell.x)
        }
    }

    /// The nearest open tile to a building's footprint that no unit of this side stands on: the first in this
    /// side's reading order of the nearest ring that has one, out to four tiles.
    fn free_tile_by(&self, kind: Kind, cell: Cell) -> Option<Cell> {
        let blocked = self.blocked_tiles();
        let units = self.unit_tiles();
        let size = kind.stats().size.max(1);
        let mut best: Option<(i32, (i32, i32), Cell)> = None;
        for y in cell.y - 4..cell.y + size + 4 {
            for x in cell.x - 4..cell.x + size + 4 {
                let c = Cell::new(x, y);
                let ring = c.steps(nearest_tile(kind, cell, c));
                if ring >= 1 && self.map.inside(c) && !blocked[self.map.index(c)] && !units.contains(&c) {
                    let key = (ring, self.reading(c), c);
                    if best.is_none_or(|b| key < b) {
                        best = Some(key);
                    }
                }
            }
        }
        best.map(|(_, _, c)| c)
    }

    /// Every unit does a tick of what it was told: moves a step, harvests, unloads.
    fn act(&mut self) {
        let blocked = self.blocked_tiles();
        let mut units = self.unit_tiles();
        let ids: Vec<u32> = self.entities.values().filter(|e| !e.kind.is_building()).map(|e| e.id).collect();
        for id in ids {
            let e = &self.entities[&id];
            let task = e.task;
            match task {
                Task::Idle => {}
                Task::Move(to) => {
                    if self.travel(id, to, 0, &blocked, &mut units) != Travel::Going {
                        self.entities.get_mut(&id).expect("a unit just listed").task = Task::Idle;
                    }
                }
                Task::Attack(target) => {
                    let aim = self.aim(e, target);
                    let weapon = e.kind.stats().weapon;
                    match (aim, weapon) {
                        (Some(aim), Some(weapon)) => {
                            let d2 = e.cell.dist2(aim);
                            if within(d2, weapon.range) {
                                // In reach: stand and fire. Too near for its weapon, it stands all the same.
                                self.entities.get_mut(&id).expect("a unit just listed").path.clear();
                            } else if self.travel(id, aim, 1, &blocked, &mut units) == Travel::Stuck {
                                self.entities.get_mut(&id).expect("a unit just listed").task = Task::Idle;
                            }
                        }
                        // The target is no longer known of, or this unit has nothing to fire.
                        _ => self.entities.get_mut(&id).expect("a unit just listed").task = Task::Idle,
                    }
                }
                Task::Harvest(field) => self.harvest(id, field, &blocked, &mut units),
            }
        }
    }

    /// Where a unit aims to hit an enemy thing it knows of: a unit's tile, or the nearest tile of a building.
    fn aim(&self, shooter: &Entity, target: u32) -> Option<Cell> {
        if let Some(unit) = self.seen.get(&target).or_else(|| self.revealed.get(&target).map(|(s, _)| s)) {
            return Some(unit.cell);
        }
        self.ghosts.get(&target).map(|g| nearest_tile(g.kind, g.cell, shooter.cell))
    }

    fn harvest(&mut self, id: u32, field: Option<Cell>, blocked: &[bool], units: &mut BTreeSet<Cell>) {
        let e = &self.entities[&id];
        let (cell, load) = (e.cell, e.load);
        let here_left = self.ore_left(cell);
        let working = field == Some(cell) && here_left > 0 && load < HARVESTER_LOAD;
        if working {
            let take = HARVEST_PER_TICK.min(here_left).min(HARVESTER_LOAD - load);
            *self.taken.entry(cell).or_insert(0) += take;
            self.entities.get_mut(&id).expect("a unit just listed").load += take;
            return;
        }

        // Full, or the field is done: is there more to fetch first? It keeps to the field it chose while that
        // still has ore and no other unit of its side has taken the tile.
        let keep = field.filter(|f| self.ore_left(*f) > 0 && (*f == cell || !units.contains(f)));
        let next_field = if load >= HARVESTER_LOAD { None } else { keep.or_else(|| self.nearest_field(cell, units)) };
        if let Some(next) = next_field {
            self.entities.get_mut(&id).expect("a unit just listed").task = Task::Harvest(Some(next));
            self.travel(id, next, 0, blocked, units);
            return;
        }
        if load == 0 {
            return;
        }
        // Home to the nearest refinery, to a tile beside it.
        let refinery = self
            .entities
            .values()
            .filter(|r| r.kind == Kind::Refinery)
            .min_by_key(|r| (cell.dist2(nearest_tile(r.kind, r.cell, cell)), r.id))
            .map(|r| (r.kind, r.cell));
        let Some((kind, at)) = refinery else { return };
        if cell.steps(nearest_tile(kind, at, cell)) <= 1 {
            let e = self.entities.get_mut(&id).expect("a unit just listed");
            self.money += e.load;
            e.load = 0;
            e.task = Task::Harvest(None);
            e.path.clear();
            return;
        }
        self.entities.get_mut(&id).expect("a unit just listed").task = Task::Harvest(None);
        self.travel(id, nearest_tile(kind, at, cell), 1, blocked, units);
    }

    /// The nearest field tile with ore left, as far as this side knows, that no other unit of its own stands on.
    fn nearest_field(&self, from: Cell, units: &BTreeSet<Cell>) -> Option<Cell> {
        self.map
            .fields()
            .into_iter()
            .filter(|f| self.ore_left(*f) > 0 && (*f == from || !units.contains(f)))
            .min_by_key(|f| (from.dist2(*f), self.reading(*f)))
    }

    /// One tick of going towards `goal`, to within `near` tiles of it.
    fn travel(&mut self, id: u32, goal: Cell, near: i32, blocked: &[bool], units: &mut BTreeSet<Cell>) -> Travel {
        let map = Arc::clone(&self.map);
        let turned = self.player == 1;
        let e = self.entities.get_mut(&id).expect("a unit that is travelling");
        if e.cell.steps(goal) <= near {
            e.path.clear();
            return Travel::Arrived;
        }
        if e.wait > 0 {
            e.wait -= 1;
            return Travel::Going;
        }
        let is_blocked = |c: Cell| !map.inside(c) || blocked[map.index(c)];
        if e.path.is_empty() || e.path_goal != goal {
            e.path = path::find(&map, &is_blocked, e.cell, goal, turned);
            e.path_goal = goal;
            if e.path.is_empty() {
                // Nowhere nearer to stand than here.
                return Travel::Stuck;
            }
        }
        let next = *e.path.last().expect("a path just checked");
        if is_blocked(next) {
            // A building has gone up, or been found, in the way: look again next tick.
            e.path.clear();
            return Travel::Going;
        }
        if units.contains(&next) {
            e.stuck += 1;
            if e.stuck >= 24 || (e.stuck >= 8 && e.cell.steps(goal) <= near + 2) {
                // Behind its own side's units for too long, or near enough: it stops here.
                e.stuck = 0;
                e.path.clear();
                return Travel::Stuck;
            }
            if e.stuck.is_multiple_of(8) {
                // Try a way round them.
                let round = |c: Cell| is_blocked(c) || units.contains(&c);
                let detour = path::find(&map, &round, e.cell, goal, turned);
                if !detour.is_empty() {
                    e.path = detour;
                }
            }
            return Travel::Going;
        }
        units.remove(&e.cell);
        units.insert(next);
        e.cell = next;
        e.path.pop();
        e.wait = e.kind.stats().move_ticks.saturating_sub(1);
        e.stuck = 0;
        Travel::Going
    }

    /// Everything armed fires at an enemy it knows of and can reach: the one it was sent after, or else the
    /// nearest.
    fn fire(&mut self) -> Vec<Shot> {
        let mut shots = Vec::new();
        let units = self.known_units();
        let ids: Vec<u32> = self.entities.keys().copied().collect();
        for id in ids {
            let e = &self.entities[&id];
            let Some(weapon) = e.kind.stats().weapon else { continue };
            if e.cooldown > 0 {
                self.entities.get_mut(&id).expect("a shooter just listed").cooldown -= 1;
                continue;
            }
            let from = e.cell;
            let reach = |aim: Cell| {
                let d2 = from.dist2(aim);
                within(d2, weapon.range) && (weapon.min_range == 0 || !within(d2, weapon.min_range - 1))
            };
            // Each thing it could fire at: how far, a unit before a building, its id, where to aim.
            let mut choices: Vec<(i32, u8, u32, Cell, bool)> = Vec::new();
            for unit in &units {
                if reach(unit.cell) {
                    choices.push((from.dist2(unit.cell), 0, unit.id, unit.cell, true));
                }
            }
            for ghost in self.ghosts.values() {
                let aim = nearest_tile(ghost.kind, ghost.cell, from);
                if reach(aim) {
                    choices.push((from.dist2(aim), 1, ghost.id, aim, false));
                }
            }
            let wanted = match e.task {
                Task::Attack(target) => choices.iter().find(|c| c.2 == target).copied(),
                _ => None,
            };
            let Some((_, _, target, at, is_unit)) = wanted.or_else(|| choices.iter().min().copied()) else { continue };
            shots.push(Shot {
                shooter: id,
                kind: e.kind,
                from,
                at,
                target: (is_unit && weapon.splash == 0).then_some(target),
            });
            self.entities.get_mut(&id).expect("a shooter just listed").cooldown = weapon.cooldown;
        }
        shots
    }

    // ---- The state as bytes. ----

    /// The whole of this side's state as bytes, the same on every machine for the same state. A hash of it is
    /// what a side commits to each turn.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut put = |n: i64| out.extend_from_slice(&n.to_le_bytes());
        let cell = |put: &mut dyn FnMut(i64), c: Cell| {
            put(c.x as i64);
            put(c.y as i64);
        };
        put(self.player as i64);
        put(self.tick as i64);
        put(self.money as i64);
        put(self.next_id as i64);
        put(self.entities.len() as i64);
        for e in self.entities.values() {
            put(e.id as i64);
            put(e.kind as i64);
            cell(&mut put, e.cell);
            put(e.hp as i64);
            put(e.cooldown as i64);
            match e.task {
                Task::Idle => put(0),
                Task::Move(to) => {
                    put(1);
                    cell(&mut put, to);
                }
                Task::Attack(target) => {
                    put(2);
                    put(target as i64);
                }
                Task::Harvest(field) => {
                    put(3);
                    put(field.is_some() as i64);
                    cell(&mut put, field.unwrap_or_default());
                }
            }
            put(e.path.len() as i64);
            for step in &e.path {
                cell(&mut put, *step);
            }
            cell(&mut put, e.path_goal);
            put(e.wait as i64);
            put(e.stuck as i64);
            put(e.load as i64);
            put(e.queue.len() as i64);
            for job in &e.queue {
                put(job.kind as i64);
                put(job.at.is_some() as i64);
                cell(&mut put, job.at.unwrap_or_default());
            }
            put(e.progress as i64);
        }
        put(self.taken.len() as i64);
        for (c, taken) in &self.taken {
            cell(&mut put, *c);
            put(*taken as i64);
        }
        let sighting = |put: &mut dyn FnMut(i64), s: &Sighting| {
            put(s.id as i64);
            put(s.kind as i64);
            put(s.cell.x as i64);
            put(s.cell.y as i64);
            put(s.hp as i64);
        };
        put(self.seen.len() as i64);
        for s in self.seen.values() {
            sighting(&mut put, s);
        }
        put(self.revealed.len() as i64);
        for (s, forget_at) in self.revealed.values() {
            sighting(&mut put, s);
            put(*forget_at as i64);
        }
        put(self.ghosts.len() as i64);
        for s in self.ghosts.values() {
            sighting(&mut put, s);
        }
        put(self.enemy_taken.len() as i64);
        for (c, taken) in &self.enemy_taken {
            cell(&mut put, *c);
            put(*taken as i64);
        }
        for (explored, visible) in self.explored.iter().zip(&self.visible) {
            out.push(*explored as u8 | (*visible as u8) << 1);
        }
        out
    }

    /// A side from the bytes of [`Side::encode`], on the map it was played on: for showing one machine's game on
    /// another's screen. `None` if the bytes are not a side on this map. They may come from a stranger, so
    /// nothing in them is trusted to be a sensible length.
    pub fn decode(map: Arc<Map>, bytes: &[u8]) -> Option<Side> {
        let tiles = map.tiles();
        let (mut numbers, flags) = bytes.split_at_checked(bytes.len().checked_sub(tiles)?)?;
        let mut take = || -> Option<i64> {
            let (number, rest) = numbers.split_at_checked(8)?;
            numbers = rest;
            Some(i64::from_le_bytes(number.try_into().ok()?))
        };
        // A count of things that each take at least `each` numbers: no more than the bytes left could hold.
        fn count(take: &mut dyn FnMut() -> Option<i64>, most: usize) -> Option<usize> {
            usize::try_from(take()?).ok().filter(|n| *n <= most)
        }
        fn cell(take: &mut dyn FnMut() -> Option<i64>) -> Option<Cell> {
            Some(Cell::new(i32::try_from(take()?).ok()?, i32::try_from(take()?).ok()?))
        }
        fn a_kind(take: &mut dyn FnMut() -> Option<i64>) -> Option<Kind> {
            crate::kinds::ALL.get(usize::try_from(take()?).ok()?).copied()
        }
        fn small<T: TryFrom<i64>>(take: &mut dyn FnMut() -> Option<i64>) -> Option<T> {
            T::try_from(take()?).ok()
        }
        fn sighting(take: &mut dyn FnMut() -> Option<i64>) -> Option<Sighting> {
            Some(Sighting { id: small(take)?, kind: a_kind(take)?, cell: cell(take)?, hp: small(take)? })
        }
        let most = bytes.len() / 8;
        let player = usize::try_from(take()?).ok().filter(|p| *p < 2)?;
        let (tick, money, next_id) = (small(&mut take)?, small(&mut take)?, small(&mut take)?);
        let mut entities = BTreeMap::new();
        for _ in 0..count(&mut take, most)? {
            let (id, kind, at) = (small(&mut take)?, a_kind(&mut take)?, cell(&mut take)?);
            let mut e = Entity::new(id, kind, at);
            e.hp = small(&mut take)?;
            e.cooldown = small(&mut take)?;
            e.task = match take()? {
                0 => Task::Idle,
                1 => Task::Move(cell(&mut take)?),
                2 => Task::Attack(small(&mut take)?),
                3 => {
                    let some = take()? != 0;
                    let field = cell(&mut take)?;
                    Task::Harvest(some.then_some(field))
                }
                _ => return None,
            };
            for _ in 0..count(&mut take, most)? {
                e.path.push(cell(&mut take)?);
            }
            e.path_goal = cell(&mut take)?;
            (e.wait, e.stuck, e.load) = (small(&mut take)?, small(&mut take)?, small(&mut take)?);
            for _ in 0..count(&mut take, most)? {
                let (kind, some, at) = (a_kind(&mut take)?, take()? != 0, cell(&mut take)?);
                e.queue.push(Job { kind, at: some.then_some(at) });
            }
            e.progress = small(&mut take)?;
            entities.insert(id, e);
        }
        let mut taken = BTreeMap::new();
        for _ in 0..count(&mut take, most)? {
            taken.insert(cell(&mut take)?, small(&mut take)?);
        }
        let mut seen = BTreeMap::new();
        for _ in 0..count(&mut take, most)? {
            let s = sighting(&mut take)?;
            seen.insert(s.id, s);
        }
        let mut revealed = BTreeMap::new();
        for _ in 0..count(&mut take, most)? {
            let s = sighting(&mut take)?;
            revealed.insert(s.id, (s, small(&mut take)?));
        }
        let mut ghosts = BTreeMap::new();
        for _ in 0..count(&mut take, most)? {
            let s = sighting(&mut take)?;
            ghosts.insert(s.id, s);
        }
        let mut enemy_taken = BTreeMap::new();
        for _ in 0..count(&mut take, most)? {
            enemy_taken.insert(cell(&mut take)?, small(&mut take)?);
        }
        if !numbers.is_empty() || flags.iter().any(|f| *f > 3) {
            return None;
        }
        // Everything stands on the map: the picture and the rules look tiles up without asking again.
        let on_map = |c: &Cell| map.inside(*c);
        let stands = entities.values().all(|e| e.tiles().iter().all(on_map) && e.path.iter().all(on_map))
            && seen.values().chain(ghosts.values()).chain(revealed.values().map(|(s, _)| s)).all(|s| on_map(&s.cell))
            && taken.keys().chain(enemy_taken.keys()).all(on_map);
        if !stands {
            return None;
        }
        Some(Side {
            player,
            tick,
            money,
            next_id,
            entities,
            taken,
            explored: flags.iter().map(|f| f & 1 != 0).collect(),
            visible: flags.iter().map(|f| f & 2 != 0).collect(),
            seen,
            revealed,
            ghosts,
            enemy_taken,
            map,
        })
    }

    /// A short hash of [`Side::encode`] (FNV-1a), for tests to compare states by. Not for committing to a state:
    /// that takes a hash nobody can aim at.
    pub fn hash(&self) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in self.encode() {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Travel {
    Going,
    Arrived,
    /// It cannot get nearer, or gave up behind its own side's units.
    Stuck,
}
