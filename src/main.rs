use std::collections::HashMap;

use geometry::{Cell, Terrain};
use messages::harness_prelude::Delivered;
use shared::{Params, Round, Seed, ShipId};
use views::ShipView;

mod demo_envs;
mod ship_behaviours;
mod ship_btrees;
mod ship_conditions;

#[derive(PartialEq, Debug)]
struct HardStates {
    pub view: ShipView,
    pub inbox: Vec<Delivered>,
}

#[derive(Clone, PartialEq, Debug)]
struct VolatileStates {
    pub round: Round,
    pub position: Cell,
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

fn main() {}
