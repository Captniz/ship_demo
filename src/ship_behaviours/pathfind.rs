use std::collections::{HashMap, HashSet, VecDeque};

use geometry::{Cell, Direction, Terrain};
use shared::{Round, Seed};
use wind::wind_at;

/// Finds the first step of a shortest clear-water route to `target`.
///
/// The ship can only enter clear cells and cannot move in the direction
/// returned by [`wind_at`] for the given round and seed. Returns `None` if
/// either endpoint is not clear, the target cannot be reached, or the ship is
/// already at the target.
pub fn pathfind(
    map: &HashMap<Cell, Terrain>,
    round: Round,
    seed: Seed,
    position: Cell,
    target: Cell,
) -> Option<Cell> {
    if position == target
        || map.get(&position) != Some(&Terrain::Clear)
        || map.get(&target) != Some(&Terrain::Clear)
    {
        return None;
    }

    let wind_direction = wind_at(seed, round);
    let directions = [
        Direction::East,
        Direction::NorthEast,
        Direction::NorthWest,
        Direction::West,
        Direction::SouthWest,
        Direction::SouthEast,
    ];
    let mut queue = VecDeque::from([position]);
    let mut visited = HashSet::from([position]);
    let mut previous = HashMap::new();

    while let Some(cell) = queue.pop_front() {
        for direction in directions {
            if direction == wind_direction {
                continue;
            }

            let (dq, dr) = direction.offset();
            let Some(q) = cell.q.checked_add(dq) else {
                continue;
            };
            let Some(r) = cell.r.checked_add(dr) else {
                continue;
            };
            let next = Cell { q, r };

            if map.get(&next) != Some(&Terrain::Clear) || !visited.insert(next) {
                continue;
            }

            previous.insert(next, cell);
            if next == target {
                let mut step = target;
                while let Some(&parent) = previous.get(&step) {
                    if parent == position {
                        return Some(step);
                    }
                    step = parent;
                }
                return None;
            }

            queue.push_back(next);
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use geometry::{Cell, Direction, Terrain};
    use shared::{Round, Seed};
    use wind::wind_at;

    use super::pathfind;

    #[test]
    fn avoids_the_wind_direction_when_a_detour_exists() {
        let round: Round = 10;
        let seed: Seed = 42;
        let start = Cell { q: 0, r: 0 };
        let target = start.neighbour(wind_at(seed, round));
        let map = start
            .disc(2)
            .map(|cell| (cell, Terrain::Clear))
            .collect::<HashMap<_, _>>();

        let next = pathfind(&map, round, seed, start, target).unwrap();

        assert_ne!(next, target);
        assert_eq!(map.get(&next), Some(&Terrain::Clear));
    }

    #[test]
    fn returns_none_when_the_only_move_is_into_the_wind() {
        let round: Round = 10;
        let seed: Seed = 42;
        let start = Cell { q: 0, r: 0 };
        let target = start.neighbour(wind_at(seed, round));
        let map = HashMap::from([(start, Terrain::Clear), (target, Terrain::Clear)]);

        assert_eq!(pathfind(&map, round, seed, start, target), None);
    }

    #[test]
    fn avoids_non_clear_cells() {
        let round: Round = 10;
        let seed: Seed = 42;
        let start = Cell { q: 0, r: 0 };
        let directions = [
            Direction::East,
            Direction::NorthEast,
            Direction::NorthWest,
            Direction::West,
            Direction::SouthWest,
            Direction::SouthEast,
        ];
        let wind_direction = wind_at(seed, round);
        let (first_direction, second_direction) = directions
            .into_iter()
            .flat_map(|first| directions.into_iter().map(move |second| (first, second)))
            .find(|(first, second)| {
                *first != wind_direction
                    && *second != wind_direction
                    && first.relative_angle(*second) == 1
            })
            .unwrap();
        let middle = start.neighbour(first_direction);
        let target = middle.neighbour(second_direction);
        let cliff = start
            .neighbours()
            .into_iter()
            .find(|cell| *cell != middle && cell.distance(target) == 1)
            .unwrap();
        let rock = start
            .neighbours()
            .into_iter()
            .find(|cell| *cell != middle && *cell != cliff && *cell != target)
            .unwrap();
        let map = HashMap::from([
            (start, Terrain::Clear),
            (middle, Terrain::Clear),
            (target, Terrain::Clear),
            (cliff, Terrain::Cliff),
            (rock, Terrain::Rock),
        ]);

        assert_eq!(pathfind(&map, round, seed, start, target), Some(middle));
        assert_eq!(map.get(&middle), Some(&Terrain::Clear));
    }
}
