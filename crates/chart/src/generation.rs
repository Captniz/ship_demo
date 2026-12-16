//! This module contains the logic for generating a game map based on a given seed and parameters.
use std::{
    collections::{HashMap, HashSet},
    io::IsTerminal,
};

use geometry::{Cell, Terrain};
use logging::{Fields, LogContext, Source, error, warn};
use rand::{RngExt, SeedableRng, rngs::StdRng, seq::IteratorRandom};
use settings::chart::*;
use shared::{IslandId, Params, Seed};

use crate::seeder::Seeder;

/// Attemps to generates a list of cells that can qualify to be a game map based on the given seed and parameters.
///
/// # Returns :
/// - `Some(HashMap<Cell, Terrain>)` if the generation was successful, the map may still be invalid and needs to be validated
/// - `None` if the generation failed, this can happen if the parameters are invalid or if the generation algorithm fails to generate a valid map
pub fn attempt_terrain_generation(seed: Seed, params: &Params) -> Option<HashMap<Cell, Terrain>> {
    //Logging setup
    let log_ctx = LogContext::new(Source::Chart);
    let log_fields = Fields::default();
    // Seed an RNG
    let mut rng = StdRng::seed_from_u64(seed);
    // Archipelago Radius
    let rad = (params.archipelago_radius.clone() as i32) - 1;

    // Final cells generated
    let mut generated_cells: HashMap<Cell, Terrain> = HashMap::default();

    //Initialize all cells with clear water
    for q in -rad..=rad {
        for r in -rad..=rad {
            let cell = Cell { q, r };
            if is_cell_in_bounds(&rad, &cell) {
                generated_cells.insert(cell, Terrain::Clear);
            }
        }
    }

    //Generates N (number of islands) coordinates for islands.
    // NOT THE ACTUAL COORDINATES OF THE Terrain::Island
    let mut island_coordinates: HashSet<Cell> = HashSet::default();

    while island_coordinates.len() < (params.island_count as usize) {
        let cell = Cell {
            q: rng.random_range(-rad..=rad),
            r: rng.random_range(-rad..=rad),
        };

        // Skip corners
        if is_cell_a_corner(&rad, &cell) {
            continue;
        }

        if !is_cell_in_bounds(&rad, &cell) {
            continue;
        }

        island_coordinates.insert(cell);
    }

    let mut cliffs_left = params.cliff_count.clone();

    //Fill around the island centers with cliffs
    for (id, center) in island_coordinates.iter().enumerate() {
        if cliffs_left > 0 {
            generated_cells.insert(center.clone(), Terrain::Cliff);
            cliffs_left -= 1;
        }
        for neighbour in center.clone().neighbours() {
            if cliffs_left <= 0 {
                continue;
            }
            if !rng.random_bool(ISLAND_CENTER_FILL_CHANCE) {
                continue;
            }
            if !is_cell_in_bounds(&rad, &neighbour) {
                continue;
            }
            if is_cell_a_corner(&rad, &neighbour) {
                continue;
            }
            generated_cells.insert(neighbour, Terrain::Cliff);
            cliffs_left -= 1;
        }

        // CAN GENERATE AN ISLAND OVER ANOTHER
        let mut possible_docks: HashSet<Cell> = center.clone().neighbours().into_iter().collect();
        possible_docks.insert(center.clone());

        let dock = loop {
            match possible_docks.iter().choose(&mut rng) {
                Some(cell) => {
                    if !is_cell_in_bounds(&rad, &cell) {
                        continue;
                    }
                    if is_cell_a_corner(&rad, &cell) {
                        continue;
                    }
                    break *cell;
                }
                None => {
                    error(
                        log_ctx,
                        log_fields,
                        format!("Failed to obtain a cell from the possible_docks"),
                    );
                    return None;
                }
            }
        };

        //Set a random dock point for the island -- This can create a dock surrounded by cliffs and needs to be checked
        let substituted_cell =
            generated_cells.insert(dock, Terrain::Island(IslandId { 0: id as u8 }));

        // If the substituted cell was a cliff, we need to add it back to the count of cliffs left
        match substituted_cell {
            Some(Terrain::Cliff) => cliffs_left += 1,
            _ => {}
        }
    }

    // A cliff group is a set of cliffs that are connected or near to each other. We will use this to generate more cliffs around existing cliffs.
    let mut cliff_groups: HashSet<Cell> = HashSet::new();

    //Generate the rest of the cliffs:
    while cliffs_left > 0 {
        if rng.random_bool(CLIFF_NEAR_ISLAND_CHANCE) {
            let cell = match generate_cell_in_range(
                island_coordinates.iter().choose(&mut rng).unwrap(),
                CLIFF_NEAR_ISLAND_RANGE,
                1,
                true,
                &mut rng,
                &rad,
                &generated_cells,
            ) {
                Some(cell) => cell,
                None => continue,
            };

            generated_cells.insert(cell, Terrain::Cliff);
            cliffs_left -= 1;
        } else {
            if rng.random_bool(CLIFF_NEAR_CLIFF_CHANCE) && !cliff_groups.is_empty() {
                let cell = match generate_cell_in_range(
                    cliff_groups.iter().choose(&mut rng).unwrap(),
                    CLIFF_NEAR_CLIFF_RANGE,
                    1,
                    true,
                    &mut rng,
                    &rad,
                    &generated_cells,
                ) {
                    Some(cell) => cell,
                    None => continue,
                };

                generated_cells.insert(cell, Terrain::Cliff);
                cliffs_left -= 1;
            } else {
                let cell = Cell {
                    q: rng.random_range(-rad..=rad),
                    r: rng.random_range(-rad..=rad),
                };

                if !is_cell_in_bounds(&rad, &cell) {
                    continue;
                }
                if is_cell_a_corner(&rad, &cell) {
                    continue;
                }

                cliff_groups.insert(cell.clone());
                generated_cells.insert(cell, Terrain::Cliff);
                cliffs_left -= 1;
            }
        }
    }

    //Generate rocks
    let mut rocks_left = params.rock_count.clone();

    while rocks_left > 0 {
        if rng.random_bool(ROCKS_NEAR_CLIFF_CHANCE) && !cliff_groups.is_empty() {
            let cell = match generate_cell_in_range(
                cliff_groups.iter().choose(&mut rng).unwrap(),
                ROCKS_NEAR_CLIFF_RANGE,
                1,
                true,
                &mut rng,
                &rad,
                &generated_cells,
            ) {
                Some(cell) => cell,
                None => continue,
            };

            generated_cells.insert(cell, Terrain::Rock);
            rocks_left -= 1;
        } else {
            let cell = Cell {
                q: rng.random_range(-rad..=rad),
                r: rng.random_range(-rad..=rad),
            };

            if !is_cell_in_bounds(&rad, &cell) {
                continue;
            }
            if is_cell_a_corner(&rad, &cell) {
                continue;
            }

            generated_cells.insert(cell, Terrain::Rock);
            rocks_left -= 1;
        }
    }

    Some(generated_cells)
}

fn is_cell_in_bounds(rad: &i32, cell: &Cell) -> bool {
    if cell.q.abs() > *rad {
        return false;
    }
    if cell.r.abs() > *rad {
        return false;
    }
    if (cell.q + cell.r).abs() > *rad {
        return false;
    }
    true
}

// Generate a random cell within a given range of a target cell, excluding cells that are too close to the target cell or out of bounds.
//
// # Arguments
// - `target`: The target cell to generate a random cell around.
// - `range`: The maximum distance from the target cell to generate a random cell.
// - `exclude_center_range`: The minimum distance from the target cell to exclude when generating a random cell.
// - `clear_only`: If true, only generate cells that are clear water
fn generate_cell_in_range(
    target: &Cell,
    range: u32,
    exclude_center_range: u32,
    clear_only: bool,
    rng: &mut StdRng,
    rad: &i32,
    generated_cells: &HashMap<Cell, Terrain>,
) -> Option<Cell> {
    let log_ctx = LogContext::new(Source::Chart);
    let mut log_fields = Fields::default();
    let mut cell;
    let mut generation_ctr = 0;
    loop {
        generation_ctr += 1;
        if generation_ctr > GENERATION_RETRIES {
            return None;
        }
        cell = Cell {
            q: rng.random_range((target.q - range as i32)..(target.q + range as i32)),

            r: rng.random_range((target.r - range as i32)..(target.r + range as i32)),
        };
        if !is_cell_in_bounds(&rad, &cell) {
            continue;
        }
        if is_cell_a_corner(&rad, &cell) {
            continue;
        }
        if cell.clone().distance(target.clone()) < exclude_center_range {
            continue;
        }
        match generated_cells.get(&cell) {
            Some(Terrain::Clear) => {}
            Some(_) => {
                if clear_only {
                    continue;
                }
            }
            None => {
                log_fields.cell = Some((cell.q, cell.r));
                warn(
                    log_ctx,
                    log_fields,
                    format!(
                        "Cell {:?} not found while generating a cell in range {} from center {:?}",
                        cell, range, target
                    ),
                );
                continue;
            }
        }
        break;
    }
    Some(cell)
}

/// Checks if a given cell is one of the corners of the map or cell adjacent to one.
fn is_cell_a_corner(rad: &i32, cell: &Cell) -> bool {
    let mut corners: HashSet<Cell> = HashSet::new();
    for cell in vec![
        Cell { q: *rad, r: 0 },
        Cell {
            q: *rad,
            r: -(*rad),
        },
        Cell { q: 0, r: -(*rad) },
        Cell { q: -(*rad), r: 0 },
        Cell {
            q: -(*rad),
            r: *rad,
        },
        Cell { q: 0, r: *rad },
    ]
    .into_iter()
    {
        corners.insert(cell.clone());
        for neig in cell.neighbours().into_iter() {
            if is_cell_in_bounds(rad, &neig) {
                corners.insert(neig);
            }
        }
    }

    if corners.contains(cell) {
        return true;
    }
    false
}

// TO BE MOVED - HAS TO BE PUT INSIDE Map::generate
pub fn gen_and_check(param: &Params) -> HashMap<Cell, Terrain> {
    loop {
        if let Some(map) = attempt_terrain_generation(Seeder::generate_archipelago_seed(), param) {
            //CHECK ISLANDS
            let mut ctr = 0;
            for (cell, _) in map
                .iter()
                .filter(|(_, t)| matches!(**t, Terrain::Island(_)))
            {
                let mut is_near_water = false;
                for near in cell.clone().neighbours() {
                    let terrain = match map.get(&near) {
                        Some(terr) => terr,
                        None => continue,
                    };
                    is_near_water = is_near_water || matches!(terrain, Terrain::Clear)
                }
                if !is_near_water {
                    continue;
                }
                ctr += 1;
            }

            if ctr != param.island_count as usize {
                continue;
            }

            if map
                .iter()
                .filter(|(_, t)| matches!(t, Terrain::Rock))
                .count()
                != param.rock_count as usize
            {
                continue;
            }

            if map
                .iter()
                .filter(|(_, t)| matches!(t, Terrain::Cliff))
                .count()
                != param.cliff_count as usize
            {
                continue;
            }

            //CHECK WATER
            let water_cells: HashSet<&Cell> = map
                .iter()
                .filter(|(_, t)| matches!(t, Terrain::Clear))
                .map(|(c, _)| c)
                .collect();

            let mut dsu = Vec::<HashSet<(i32, i32)>>::new();

            for cell in water_cells.iter() {
                let coord = (cell.q, cell.r);
                let (joint, disjoint) = dsu.into_iter().partition(|b| b.contains(&coord));
                dsu = disjoint;
                let mut new_set = HashSet::new();
                new_set.insert(coord);
                new_set.extend(
                    (*cell)
                        .clone()
                        .neighbours()
                        .iter()
                        .filter(|c| water_cells.contains(c))
                        .map(|c| (c.q, c.r)),
                );

                //merge all sets containing the coords
                for bucket in joint {
                    new_set.extend(bucket.iter());
                }
            }

            if dsu.len() == 1 {
                continue;
            }

            return map;
        }
    }
}

//TO BE MOVED - Put in some kind of debug
// TEST PURPOSE
pub fn show_terrain_gen(map: HashMap<Cell, Terrain>, par: &Params) {
    show_terrain_gen_with_overlay(&map, par, &HashMap::new());
}

/// Displays the terrain map with optional one-character entity overlays.
///
/// Overlay symbols replace the terrain symbol at their cell.
pub fn show_terrain_gen_with_overlay(
    map: &HashMap<Cell, Terrain>,
    par: &Params,
    overlays: &HashMap<Cell, char>,
) {
    let rad = (par.archipelago_radius as i32) - 1;
    let use_color = std::io::stdout().is_terminal();
    for r in -rad..=rad {
        let q_min = (-rad).max(-r - rad);
        let q_max = rad.min(-r + rad);

        for _ in 0..r.abs() {
            print!(" ");
        }

        for q in q_min..=q_max {
            let cell = Cell { q, r };
            let icon =
                overlays
                    .get(&cell)
                    .map(char::to_string)
                    .unwrap_or_else(|| match map.get(&cell) {
                        Some(Terrain::Clear) => ".".to_string(),
                        Some(Terrain::Cliff) => "#".to_string(),
                        Some(Terrain::Rock) => "%".to_string(),
                        Some(Terrain::Island(id)) => id.0.to_string(),
                        None => "?".to_string(),
                    });

            if use_color {
                let color = overlays
                    .get(&cell)
                    .map(|symbol| match symbol {
                        '@' => "1;36",
                        'T' => "1;30;43",
                        '>' => "1;35",
                        '*' => "1;37;41",
                        '§' => "1;37;45",
                        'A'..='Z' => "1;31",
                        _ => "1;37",
                    })
                    .unwrap_or_else(|| match map.get(&cell) {
                        Some(Terrain::Clear) => "34",
                        Some(Terrain::Cliff) => "37",
                        Some(Terrain::Rock) => "90",
                        Some(Terrain::Island(_)) => "1;33",
                        None => "90",
                    });
                print!("\x1b[{color}m{icon}\x1b[0m ");
            } else {
                print!("{icon} ");
            }
        }

        println!();
    }
}

#[cfg(test)]
mod tests {
    use crate::generation::{gen_and_check, show_terrain_gen};
    use shared::Params;

    #[test]
    fn test_terrain_gen() {
        let mut par = Params::default();
        par.cliff_count = 40;
        par.rock_count = 20;

        let map = gen_and_check(&par);
        show_terrain_gen(map, &par);
    }
}
