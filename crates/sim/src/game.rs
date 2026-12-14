//! Both sides in one place: the game as a referee sees it.
//!
//! Each [`Side`] still knows only what it is shown. The game passes between them exactly what two machines would:
//! the shots, at the start of each turn, and at a sight test each side's records for the tiles the other can
//! see. Here the sight is worked out directly ([`shown`]); between two machines the same answer comes through
//! Private Set Intersection, so that neither has to show the other where it is looking or what else it has.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::map::Map;
use crate::side::{Order, Record, Shot, Side};
use crate::{Cell, SIGHT_EVERY, TICKS_PER_TURN};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    pub map: Arc<Map>,
    pub sides: [Side; 2],
    pub tick: u32,
    /// The shots on their way to each side, to land at the start of the next turn.
    flying: [Vec<Shot>; 2],
}

/// What a sight test shows a side: the tiles it can see, and the other side's records for those of them that hold
/// something of the other side's.
pub type Shown = (BTreeSet<Cell>, BTreeMap<Cell, Record>);

/// What a sight test shows `seer` of `owner`.
pub fn shown(seer: &Side, owner: &Side) -> Shown {
    let sight = seer.sight();
    let records = owner.records().into_iter().filter(|(cell, _)| sight.contains(cell)).collect();
    (sight, records)
}

impl Game {
    pub fn new(map: Map) -> Game {
        let map = Arc::new(map);
        let sides = [Side::new(Arc::clone(&map), 0), Side::new(Arc::clone(&map), 1)];
        Game { map, sides, tick: 0, flying: [Vec::new(), Vec::new()] }
    }

    /// One tick, with each player's orders for it. If the tick began with a sight test, returns what the test
    /// showed each side.
    pub fn step(&mut self, orders: [&[Order]; 2]) -> Option<[Shown; 2]> {
        let mut looked = None;
        if self.tick.is_multiple_of(TICKS_PER_TURN) {
            for player in 0..2 {
                let shots = std::mem::take(&mut self.flying[player]);
                self.sides[player].begin_turn(&shots);
            }
            if (self.tick / TICKS_PER_TURN).is_multiple_of(SIGHT_EVERY) {
                looked = Some(self.look());
            }
        }
        for (player, orders) in orders.iter().enumerate() {
            let shots = self.sides[player].tick(orders);
            self.flying[1 - player].extend(shots);
        }
        self.tick += 1;
        looked
    }

    /// A sight test: each side is shown what the other has in its sight. Both look at the same moment, before
    /// either learns anything.
    pub fn look(&mut self) -> [Shown; 2] {
        let first = shown(&self.sides[0], &self.sides[1]);
        let second = shown(&self.sides[1], &self.sides[0]);
        self.sides[0].observe(&first.0, &first.1);
        self.sides[1].observe(&second.0, &second.1);
        [first, second]
    }

    /// The player who has won, once the other has no building left. If both lose their last at once, nobody has.
    pub fn winner(&self) -> Option<usize> {
        match (self.sides[0].defeated(), self.sides[1].defeated()) {
            (false, true) => Some(0),
            (true, false) => Some(1),
            _ => None,
        }
    }

    pub fn over(&self) -> bool {
        self.sides[0].defeated() || self.sides[1].defeated()
    }

    /// A short hash of both sides, for tests to compare games by.
    pub fn hash(&self) -> u64 {
        self.sides[0].hash() ^ self.sides[1].hash().rotate_left(32) ^ self.tick as u64
    }
}
