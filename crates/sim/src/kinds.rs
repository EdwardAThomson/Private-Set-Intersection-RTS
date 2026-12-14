//! What can be built and trained, and its numbers. The numbers are this game's own.

/// A kind of building or unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Kind {
    Hq,
    Power,
    Refinery,
    Barracks,
    Factory,
    Turret,
    Scout,
    Infantry,
    Tank,
    Artillery,
    Harvester,
}

/// How a thing takes damage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Armour {
    Light = 0,
    Heavy = 1,
    Building = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Weapon {
    /// How far it reaches, in tiles.
    pub range: i32,
    /// Nearer than this it cannot fire.
    pub min_range: i32,
    /// Damage to light armour, heavy armour and buildings.
    pub damage: [i32; 3],
    /// Ticks between shots.
    pub cooldown: u32,
    /// Everything within this many tiles of the impact is hit. 0 hits one thing.
    pub splash: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stats {
    pub cost: i32,
    /// Ticks to build or train.
    pub build_ticks: u32,
    pub hp: i32,
    pub armour: Armour,
    /// The side of a building's square footprint in tiles; 0 for a unit.
    pub size: i32,
    /// How far it sees, in tiles.
    pub sight: i32,
    /// Ticks to cross a tile; 0 for a building.
    pub move_ticks: u32,
    pub weapon: Option<Weapon>,
    /// Power it gives (positive) or needs (negative).
    pub power: i32,
    /// The building that makes it. The headquarters makes the buildings; nothing makes a headquarters.
    pub made_at: Option<Kind>,
}

const fn building(cost: i32, build_ticks: u32, hp: i32, size: i32, sight: i32, power: i32) -> Stats {
    Stats {
        cost,
        build_ticks,
        hp,
        armour: Armour::Building,
        size,
        sight,
        move_ticks: 0,
        weapon: None,
        power,
        made_at: Some(Kind::Hq),
    }
}

const fn weapon(range: i32, damage: [i32; 3], cooldown: u32) -> Option<Weapon> {
    Some(Weapon { range, min_range: 0, damage, cooldown, splash: 0 })
}

const HQ: Stats = Stats { made_at: None, ..building(0, 0, 1500, 3, 5, 20) };
const POWER: Stats = building(300, 100, 400, 2, 3, 100);
const REFINERY: Stats = building(600, 150, 600, 2, 3, -30);
const BARRACKS: Stats = building(400, 120, 500, 2, 3, -20);
const FACTORY: Stats = building(800, 200, 700, 3, 3, -40);
const TURRET: Stats = Stats { weapon: weapon(5, [12, 30, 10], 12), ..building(350, 100, 450, 1, 6, -20) };

#[allow(clippy::too_many_arguments)]
const fn unit(
    cost: i32,
    build_ticks: u32,
    hp: i32,
    armour: Armour,
    sight: i32,
    move_ticks: u32,
    weapon: Option<Weapon>,
    made_at: Kind,
) -> Stats {
    Stats { cost, build_ticks, hp, armour, size: 0, sight, move_ticks, weapon, power: 0, made_at: Some(made_at) }
}

const SCOUT: Stats = unit(150, 50, 60, Armour::Light, 7, 2, weapon(3, [4, 1, 1], 6), Kind::Barracks);
const INFANTRY: Stats = unit(100, 50, 50, Armour::Light, 4, 5, weapon(3, [8, 3, 2], 8), Kind::Barracks);
const TANK: Stats = unit(500, 120, 300, Armour::Heavy, 5, 4, weapon(4, [10, 35, 20], 15), Kind::Factory);
const ARTILLERY: Stats = unit(
    700,
    160,
    120,
    Armour::Light,
    4,
    6,
    Some(Weapon { range: 8, min_range: 2, damage: [30, 25, 40], cooldown: 40, splash: 1 }),
    Kind::Factory,
);
const HARVESTER: Stats = unit(400, 100, 250, Armour::Heavy, 3, 5, None, Kind::Factory);

/// Every kind, in the order of their numbers.
pub const ALL: [Kind; 11] = [
    Kind::Hq,
    Kind::Power,
    Kind::Refinery,
    Kind::Barracks,
    Kind::Factory,
    Kind::Turret,
    Kind::Scout,
    Kind::Infantry,
    Kind::Tank,
    Kind::Artillery,
    Kind::Harvester,
];

impl Kind {
    pub const fn stats(self) -> &'static Stats {
        match self {
            Kind::Hq => &HQ,
            Kind::Power => &POWER,
            Kind::Refinery => &REFINERY,
            Kind::Barracks => &BARRACKS,
            Kind::Factory => &FACTORY,
            Kind::Turret => &TURRET,
            Kind::Scout => &SCOUT,
            Kind::Infantry => &INFANTRY,
            Kind::Tank => &TANK,
            Kind::Artillery => &ARTILLERY,
            Kind::Harvester => &HARVESTER,
        }
    }

    pub const fn is_building(self) -> bool {
        self.stats().size > 0
    }

    /// The kind with this number, as [`Kind`] is written in a packet.
    pub fn from_number(number: u8) -> Option<Kind> {
        ALL.get(number as usize).copied()
    }
}

/// What a harvester carries when full.
pub const HARVESTER_LOAD: i32 = 200;
/// What a harvester takes from a field tile each tick it works.
pub const HARVEST_PER_TICK: i32 = 5;
/// What a field tile holds at the start.
pub const ORE_PER_TILE: i32 = 600;
/// What a player starts with.
pub const START_MONEY: i32 = 2000;
/// A building goes up within this many tiles of one the player already has.
pub const BUILD_REACH: i32 = 3;
/// The most that waits in one building's queue.
pub const QUEUE_MAX: usize = 5;
/// Ticks for which a shot gives its shooter away to the side it was fired at.
pub const REVEAL_TICKS: u32 = 30;
