use std::collections::HashMap;

use geometry::{Cell, Terrain};

/// Returns a clear cell adjacent to the nearest island.
///
/// Islands are ranked by their distance from `position`. When multiple
/// adjacent clear cells border the nearest island, the closest such cell is
/// returned, with coordinates used to break ties. Returns `None` if no island
/// has an adjacent clear cell.
pub fn nearest_island(map: &HashMap<Cell, Terrain>, position: Cell) -> Option<Cell> {
    map.iter()
        .filter(|(_, terrain)| matches!(terrain, Terrain::Island(_)))
        .flat_map(|(island, _)| {
            island
                .neighbours()
                .into_iter()
                .filter(|cell| map.get(cell) == Some(&Terrain::Clear))
                .map(|clear| {
                    (
                        (
                            position.distance(*island),
                            position.distance(clear),
                            *island,
                            clear,
                        ),
                        clear,
                    )
                })
        })
        .min_by_key(|(key, _)| *key)
        .map(|(_, clear)| clear)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use geometry::{Cell, Terrain};
    use shared::IslandId;

    use super::nearest_island;

    #[test]
    fn returns_a_clear_cell_beside_the_nearest_island() {
        let position = Cell { q: 0, r: 0 };
        let near_island = Cell { q: 2, r: 0 };
        let near_coast = Cell { q: 1, r: 0 };
        let far_island = Cell { q: -3, r: 1 };
        let far_coast = Cell { q: -2, r: 1 };
        let map = HashMap::from([
            (near_island, Terrain::Island(IslandId(0))),
            (near_coast, Terrain::Clear),
            (far_island, Terrain::Island(IslandId(1))),
            (far_coast, Terrain::Clear),
        ]);

        assert_eq!(nearest_island(&map, position), Some(near_coast));
    }

    #[test]
    fn returns_none_when_no_island_has_clear_coastline() {
        let island = Cell { q: 0, r: 0 };
        let mut map = HashMap::from([(island, Terrain::Island(IslandId(0)))]);
        for neighbour in island.neighbours() {
            map.insert(neighbour, Terrain::Cliff);
        }

        assert_eq!(nearest_island(&map, island), None);
    }
}
