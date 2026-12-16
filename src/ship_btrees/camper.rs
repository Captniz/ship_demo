use std::collections::{BTreeSet, HashMap, HashSet};

use bt_framework::{generate_brain, prelude::Status};
use chart::seeder::Seeder;
use clues::Clue;
use geometry::{Cell, Terrain};
use messages::harness_prelude::Delivered;
use shared::{IslandId, Params, Round, Seed, ShipId};
use views::ShipView;
use messages::messages::info_types::Action;

#[derive(PartialEq, Debug)]
struct HardStates {
    pub ship_los: HashMap<ShipId, Cell>,
    /// Remaining structural hull points; reaching `0` sinks the ship.
    pub hull: u32,
    /// Identifier of the ship's current ally, if any (e.g., for shared vision or team coloring).
    pub ally: Option<ShipId>,
    /// Set of [`Clue`]s currently held by this ship, usable for live scoreboard tracking.
    pub owned_clues: BTreeSet<Clue>,
    pub inbox: Vec<Delivered>,
    pub visited_islands: HashSet<IslandId>,
    pub target_island: Option<Cell>,
}

impl Default for HardStates {
    fn default() -> Self {
        HardStates {
            ship_los: HashMap::new(),
            hull: 3,
            ally: None,
            owned_clues: BTreeSet::new(),
            inbox: Vec::new(),
            visited_islands: HashSet::new(),
            target_island: None,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
struct VolatileStates {
    pub position: Cell,
    pub round: Round,
}
impl Default for VolatileStates {
    fn default() -> Self {
        Self {
            position: Cell { q: 11, r: 0 },
            round: Default::default(),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
struct FixedStates {
    /// Unique identifier assigned to the receiving Ship.
    ship: ShipId,
    /// List of all Ships participating in the game.
    pub roster: Vec<ShipId>,
    /// Game parameters defining the numerical rules.
    pub params: Params,
    /// Map of the game world.
    pub map: HashMap<Cell, Terrain>,
    /// Seed used to generate the weather for the game.
    pub weather_seed: Seed,
}

impl Default for FixedStates {
    fn default() -> Self {
        Self {
            ship: ShipId(0),
            roster: vec![ShipId(0)],
            params: Params::default(),
            map: chart::generation::gen_and_check(&Params::default()),
            weather_seed: Seeder::generate_weather_seed(),
        }
    }
}

enum Outcomes {
    GO_TO_ISLAND,  // Pathfind to nearest island
    FLEE, // If not distant 1 cell from an island ( SHIP | WATER | ISLAND ) and a ship is in view move away
    SHOOT, // If distant 1 cell from an island ( SHIP | WATER | ISLAND ) and a ship is in view
    MOORE, // If distant 1 cell from an island ( SHIP | WATER | ISLAND ) and a ship is in view after SHOOT
    CHANGE_ISLAND, // AFTER 10 turns near an island OR , if there is no ship in sight, choose another island and go there
}

fn gen_camper() {
    let status = Status::<VolatileStates, HardStates, FixedStates>::default();
    let brain = generate_brain!(status, 
}
