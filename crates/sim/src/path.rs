//! The way from one tile to another: A* over the eight neighbours, every step costing one. The same question
//! always gets the same answer, since ties are broken by the tiles' places and never by chance.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::map::Map;
use crate::Cell;

const NEIGHBOURS: [(i32, i32); 8] = [(0, -1), (-1, 0), (1, 0), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)];
const NONE: u32 = u32::MAX;

/// The steps from `from` to `to`, the last step first (so the next tile to enter is `last()`), or to the tile
/// nearest `to` that can be reached if `to` itself cannot. Empty when there is nowhere better to stand than
/// `from`. `blocked` says which tiles cannot be entered; `from` may itself be blocked, and can still be left.
/// A diagonal step needs both of the tiles it passes between to be open.
///
/// Where two ways are as good as each other, the choice goes by the tiles' places in reading order; with `turned`
/// set, by their places read from the bottom right. On a map that is the same turned half round, the second
/// player's units then take the first player's ways turned half round, and neither seat is the better one.
pub fn find(map: &Map, blocked: &dyn Fn(Cell) -> bool, from: Cell, to: Cell, turned: bool) -> Vec<Cell> {
    if !map.inside(from) || from == to {
        return Vec::new();
    }
    // Tiles are numbered in the order ties are to be broken in.
    let last = map.tiles() as u32 - 1;
    let number = |c: Cell| if turned { last - map.index(c) as u32 } else { map.index(c) as u32 };
    let at = |i: u32| {
        let i = if turned { last - i } else { i } as i32;
        Cell::new(i % map.width, i / map.width)
    };
    let sign = if turned { -1 } else { 1 };
    let start = number(from);
    let mut cost = vec![NONE; map.tiles()];
    let mut came = vec![NONE; map.tiles()];
    let mut open = BinaryHeap::new();
    cost[start as usize] = 0;
    open.push(Reverse((from.steps(to) as u32, from.steps(to) as u32, start)));
    // The best tile so far: the nearest to the goal, then the cheapest to reach, then the first in reading order.
    let mut best = (from.steps(to) as u32, 0u32, start);

    while let Some(Reverse((_, h, i))) = open.pop() {
        let here = at(i);
        let g = cost[i as usize];
        if (h, g, i) < best {
            best = (h, g, i);
        }
        if here == to {
            break;
        }
        for (dx, dy) in NEIGHBOURS {
            let (dx, dy) = (dx * sign, dy * sign);
            let next = Cell::new(here.x + dx, here.y + dy);
            if !map.inside(next) || blocked(next) {
                continue;
            }
            if dx != 0
                && dy != 0
                && (blocked(Cell::new(here.x + dx, here.y)) || blocked(Cell::new(here.x, here.y + dy)))
            {
                continue;
            }
            let n = number(next);
            if cost[n as usize] != NONE && cost[n as usize] <= g + 1 {
                continue;
            }
            cost[n as usize] = g + 1;
            came[n as usize] = i;
            let h = next.steps(to) as u32;
            open.push(Reverse((g + 1 + h, h, n)));
        }
    }

    let mut steps = Vec::new();
    let mut i = best.2;
    while i != start {
        steps.push(at(i));
        i = came[i as usize];
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walk(map: &Map, from: Cell, to: Cell) -> Vec<Cell> {
        let mut steps = find(map, &|c| !map.passable(c), from, to, false);
        steps.reverse();
        steps
    }

    #[test]
    fn a_straight_way_is_as_short_as_the_distance() {
        let map = Map::open(10, 10, [Cell::new(0, 0), Cell::new(9, 9)]);
        let steps = walk(&map, Cell::new(1, 1), Cell::new(7, 4));
        assert_eq!(steps.len(), 6);
        assert_eq!(steps.last(), Some(&Cell::new(7, 4)));
        assert!(walk(&map, Cell::new(3, 3), Cell::new(3, 3)).is_empty());
    }

    #[test]
    fn the_way_goes_round_a_wall_and_never_cuts_its_corner() {
        let map = Map::parse(
            "A.........
             ....#.....
             ....#.....
             ....#.....
             .........B",
        )
        .unwrap();
        let steps = walk(&map, Cell::new(2, 2), Cell::new(6, 2));
        assert_eq!(steps.last(), Some(&Cell::new(6, 2)));
        let mut here = Cell::new(2, 2);
        for next in &steps {
            assert!(map.passable(*next));
            assert_eq!(here.steps(*next), 1);
            if here.x != next.x && here.y != next.y {
                assert!(map.passable(Cell::new(next.x, here.y)) && map.passable(Cell::new(here.x, next.y)));
            }
            here = *next;
        }
        assert_eq!(steps.len(), 6, "up and over the top of the wall");
    }

    #[test]
    fn turned_about_the_way_is_the_same_way_turned_about() {
        let map = crate::mapgen::make(48, 3);
        let turn = |c: Cell| Cell::new(map.width - 1 - c.x, map.height - 1 - c.y);
        let blocked = |c: Cell| !map.passable(c);
        for (from, to) in [(Cell::new(3, 3), Cell::new(40, 30)), (Cell::new(12, 5), Cell::new(8, 44))] {
            let plain = find(&map, &blocked, from, to, false);
            let turned = find(&map, &blocked, turn(from), turn(to), true);
            assert!(!plain.is_empty());
            assert_eq!(plain.iter().map(|c| turn(*c)).collect::<Vec<_>>(), turned);
        }
    }

    #[test]
    fn a_tile_that_cannot_be_reached_gets_the_nearest_that_can() {
        let map = Map::parse(
            "A....#..
             .....#..
             .....#.B",
        )
        .unwrap();
        let steps = walk(&map, Cell::new(1, 1), Cell::new(7, 1));
        assert_eq!(steps.last().map(|c| c.x), Some(4), "as far as the wall");
        assert!(walk(&map, Cell::new(4, 1), Cell::new(5, 1)).is_empty(), "already as near as it gets");
    }
}
