use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fmt,
};

use bt_framework::prelude::*;
use chart::seeder::Seeder;
use clues::Clue;
use geometry::{Cell, Terrain};
use messages::harness_prelude::Delivered;
use shared::{IslandId, Params, Round, Seed, ShipId};

#[derive(Clone, PartialEq, Debug)]
pub struct HardStates {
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
    pub camp_position: Option<Cell>,
    pub camp_started_round: Option<Round>,
    pub retreat_after_shot: bool,
    /// Marks an active escape so repeated flee turns do not keep changing targets.
    pub fleeing: bool,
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
            camp_position: None,
            camp_started_round: None,
            retreat_after_shot: false,
            fleeing: false,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct VolatileStates {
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
pub struct FixedStates {
    /// Unique identifier assigned to the receiving Ship.
    pub ship: ShipId,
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

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CamperBehaviour {
    ChooseIsland,
    ChangeIsland,
    StartCamping,
    Flee,
    GoToIsland,
    Shoot,
    MoveAlongCoast,
    Hold,
}

impl fmt::Display for CamperBehaviour {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::ChooseIsland => "CHOOSE_ISLAND",
            Self::ChangeIsland => "CHANGE_ISLAND",
            Self::StartCamping => "START_CAMPING",
            Self::Flee => "FLEE",
            Self::GoToIsland => "GO_TO_ISLAND",
            Self::Shoot => "SHOOT",
            Self::MoveAlongCoast => "MOVE_ALONG_COAST",
            Self::Hold => "HOLD",
        };
        formatter.write_str(name)
    }
}

const CHOOSE_ISLAND: CamperBehaviour = CamperBehaviour::ChooseIsland;
const CHANGE_ISLAND: CamperBehaviour = CamperBehaviour::ChangeIsland;
const START_CAMPING: CamperBehaviour = CamperBehaviour::StartCamping;
const FLEE: CamperBehaviour = CamperBehaviour::Flee;
const GO_TO_ISLAND: CamperBehaviour = CamperBehaviour::GoToIsland;
const SHOOT: CamperBehaviour = CamperBehaviour::Shoot;
const MOVE_ALONG_COAST: CamperBehaviour = CamperBehaviour::MoveAlongCoast;
const HOLD: CamperBehaviour = CamperBehaviour::Hold;

pub type CamperStatus = Status<VolatileStates, HardStates, FixedStates>;

fn target_coast(status: &CamperStatus) -> Option<Cell> {
    let target = status.getref_hard_states().target_island?;
    let map = &status.getref_fixed_states().map;

    target
        .neighbours()
        .into_iter()
        .filter(|cell| map.get(cell) == Some(&Terrain::Clear))
        .min_by_key(|cell| {
            (
                status.getref_volatile_states().position.distance(*cell),
                *cell,
            )
        })
}

fn has_target(status: &CamperStatus) -> bt_framework::prelude::BTOutcome<CamperBehaviour> {
    if status.getref_hard_states().target_island.is_some() {
        bt_framework::prelude::BTOutcome::Success
    } else {
        bt_framework::prelude::BTOutcome::Failure
    }
}

fn target_is_available(status: &CamperStatus) -> bt_framework::prelude::BTOutcome<CamperBehaviour> {
    let available = status
        .getref_hard_states()
        .target_island
        .is_some_and(|target| {
            matches!(
                status.getref_fixed_states().map.get(&target),
                Some(Terrain::Island(_))
            )
        })
        && target_coast(status).is_some();

    if available {
        bt_framework::prelude::BTOutcome::Success
    } else {
        bt_framework::prelude::BTOutcome::Failure
    }
}

fn target_is_occupied(status: &CamperStatus) -> bt_framework::prelude::BTOutcome<CamperBehaviour> {
    let hard = status.getref_hard_states();
    let Some(target) = hard.target_island else {
        return bt_framework::prelude::BTOutcome::Failure;
    };
    let occupied = target.neighbours().into_iter().any(|cell| {
        hard.ship_los
            .iter()
            .any(|(ship, position)| *ship != status.getref_fixed_states().ship && *position == cell)
    });

    if occupied {
        bt_framework::prelude::BTOutcome::Success
    } else {
        bt_framework::prelude::BTOutcome::Failure
    }
}

fn is_at_target(status: &CamperStatus) -> bt_framework::prelude::BTOutcome<CamperBehaviour> {
    let at_target = target_coast(status) == Some(status.getref_volatile_states().position);
    if at_target {
        bt_framework::prelude::BTOutcome::Success
    } else {
        bt_framework::prelude::BTOutcome::Failure
    }
}

fn camp_needs_starting(status: &CamperStatus) -> bt_framework::prelude::BTOutcome<CamperBehaviour> {
    let hard = status.getref_hard_states();
    let position = status.getref_volatile_states().position;
    if hard.camp_position != Some(position) || hard.camp_started_round.is_none() {
        bt_framework::prelude::BTOutcome::Success
    } else {
        bt_framework::prelude::BTOutcome::Failure
    }
}

fn camp_has_expired(status: &CamperStatus) -> bt_framework::prelude::BTOutcome<CamperBehaviour> {
    let hard = status.getref_hard_states();
    let expired = hard
        .camp_started_round
        .is_some_and(|start| status.getref_volatile_states().round.saturating_sub(start) >= 10);
    if expired {
        bt_framework::prelude::BTOutcome::Success
    } else {
        bt_framework::prelude::BTOutcome::Failure
    }
}

fn retreat_is_pending(status: &CamperStatus) -> bt_framework::prelude::BTOutcome<CamperBehaviour> {
    if status.getref_hard_states().retreat_after_shot {
        bt_framework::prelude::BTOutcome::Success
    } else {
        bt_framework::prelude::BTOutcome::Failure
    }
}

fn ship_is_in_view(status: &CamperStatus) -> bt_framework::prelude::BTOutcome<CamperBehaviour> {
    let hard = status.getref_hard_states();
    let own_ship = status.getref_fixed_states().ship;
    let hostile_in_view = hard
        .ship_los
        .keys()
        .any(|ship| *ship != own_ship && Some(*ship) != hard.ally);

    if hostile_in_view {
        bt_framework::prelude::BTOutcome::Success
    } else {
        bt_framework::prelude::BTOutcome::Failure
    }
}

fn hostile_is_in_bombard_range(
    status: &CamperStatus,
) -> bt_framework::prelude::BTOutcome<CamperBehaviour> {
    let hard = status.getref_hard_states();
    let volatile = status.getref_volatile_states();
    let fixed = status.getref_fixed_states();
    let hostile_in_range = hard.ship_los.iter().any(|(ship, position)| {
        *ship != fixed.ship
            && Some(*ship) != hard.ally
            && volatile.position.distance(*position) <= fixed.params.bombard_range
    });

    if hostile_in_range {
        bt_framework::prelude::BTOutcome::Success
    } else {
        bt_framework::prelude::BTOutcome::Failure
    }
}

fn route_exists(status: &CamperStatus) -> bt_framework::prelude::BTOutcome<CamperBehaviour> {
    let Some(coast) = target_coast(status) else {
        return bt_framework::prelude::BTOutcome::Failure;
    };
    let volatile = status.getref_volatile_states();
    let fixed = status.getref_fixed_states();
    let reachable = volatile.position == coast
        || crate::ship_behaviours::pathfind::pathfind(
            &fixed.map,
            volatile.round,
            fixed.weather_seed,
            volatile.position,
            coast,
        )
        .is_some();

    if reachable {
        bt_framework::prelude::BTOutcome::Success
    } else {
        bt_framework::prelude::BTOutcome::Failure
    }
}

pub fn gen_camper(
    status: CamperStatus,
) -> impl FnMut(CamperStatus) -> Option<Vec<CamperBehaviour>> {
    let mut brain = generate_brain!(
        status,
        IF{
            has_target,
            IF{
                target_is_available,
                IF{
                    is_at_target,
                    IF{
                        camp_needs_starting,
                        ACT[START_CAMPING],
                        IF{
                            camp_has_expired,
                            ACT[CHANGE_ISLAND],
                            IF{
                                retreat_is_pending,
                                ACT[MOVE_ALONG_COAST],
                                IF{
                                    ship_is_in_view,
                                    ACT[SHOOT],
                                    ACT[HOLD]
                                }
                            }
                        }
                    },
                    IF{
                        target_is_occupied,
                        ACT[CHANGE_ISLAND],
                        IF{
                            route_exists,
                            IF{
                                hostile_is_in_bombard_range,
                                ACT[FLEE],
                                ACT[GO_TO_ISLAND]
                            },
                            ACT[CHANGE_ISLAND]
                        }
                    }
                },
                ACT[CHANGE_ISLAND]
            },
            ACT[CHOOSE_ISLAND]
        }
    );

    move |status| {
        brain.update_volatile_states(status.getref_volatile_states().clone());
        brain.update_hard_states(status.getref_hard_states().clone())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use geometry::{Cell, Terrain};
    use shared::{IslandId, Round, ShipId};

    use super::{
        CamperBehaviour, CamperStatus, FixedStates, HardStates, VolatileStates, gen_camper,
    };

    fn status(position: Cell, round: Round) -> CamperStatus {
        let island = Cell { q: 2, r: 0 };
        let coast = Cell { q: 1, r: 0 };
        let mut hard = HardStates {
            target_island: Some(island),
            ..HardStates::default()
        };
        hard.camp_position = Some(coast);
        hard.camp_started_round = Some(0);

        CamperStatus::new(
            VolatileStates { position, round },
            hard,
            FixedStates {
                ship: ShipId(0),
                roster: vec![ShipId(0), ShipId(1)],
                params: Default::default(),
                map: HashMap::from([
                    (island, Terrain::Island(IslandId(0))),
                    (coast, Terrain::Clear),
                ]),
                weather_seed: 1,
            },
        )
    }

    #[test]
    fn chooses_an_island_when_no_target_is_set() {
        let hard = HardStates::default();
        let initial = CamperStatus::new(
            VolatileStates {
                position: Cell { q: 0, r: 0 },
                round: 0,
            },
            hard,
            FixedStates {
                ship: ShipId(0),
                roster: vec![ShipId(0)],
                params: Default::default(),
                map: HashMap::new(),
                weather_seed: 1,
            },
        );
        let mut brain = gen_camper(initial.clone());

        assert_eq!(brain(initial), Some(vec![CamperBehaviour::ChooseIsland]));
    }

    #[test]
    fn flees_from_a_ship_while_travelling() {
        let mut hard = HardStates {
            target_island: Some(Cell { q: 2, r: 0 }),
            ..HardStates::default()
        };
        hard.ship_los.insert(ShipId(1), Cell { q: 0, r: 1 });
        let initial = CamperStatus::new(
            VolatileStates {
                position: Cell { q: 0, r: 0 },
                round: 1,
            },
            hard,
            FixedStates {
                ship: ShipId(0),
                roster: vec![ShipId(0), ShipId(1)],
                params: Default::default(),
                map: Cell { q: 0, r: 0 }
                    .disc(3)
                    .map(|cell| (cell, Terrain::Clear))
                    .chain(std::iter::once((
                        Cell { q: 2, r: 0 },
                        Terrain::Island(IslandId(0)),
                    )))
                    .collect(),
                weather_seed: 1,
            },
        );
        let mut brain = gen_camper(initial.clone());

        assert_eq!(brain(initial), Some(vec![CamperBehaviour::Flee]));
    }

    #[test]
    fn shoots_and_then_moves_along_the_coast() {
        let initial = status(Cell { q: 1, r: 0 }, 1);
        let mut hard = initial.getref_hard_states().clone();
        hard.ship_los.insert(ShipId(1), Cell { q: 1, r: 1 });
        let initial = CamperStatus::new(
            initial.getref_volatile_states().clone(),
            hard,
            initial.getref_fixed_states().clone(),
        );
        let mut brain = gen_camper(initial.clone());

        assert_eq!(brain(initial.clone()), Some(vec![CamperBehaviour::Shoot]));

        let mut hard = initial.getref_hard_states().clone();
        hard.retreat_after_shot = true;
        let after_shot = CamperStatus::new(
            initial.getref_volatile_states().clone(),
            hard,
            initial.getref_fixed_states().clone(),
        );
        assert_eq!(
            brain(after_shot),
            Some(vec![CamperBehaviour::MoveAlongCoast])
        );
    }

    #[test]
    fn changes_target_when_another_ship_occupies_the_island_berth() {
        let initial = status(Cell { q: 0, r: 0 }, 1);
        let mut hard = initial.getref_hard_states().clone();
        hard.ship_los.insert(ShipId(1), Cell { q: 1, r: 0 });
        let initial = CamperStatus::new(
            initial.getref_volatile_states().clone(),
            hard,
            initial.getref_fixed_states().clone(),
        );
        let mut brain = gen_camper(initial.clone());

        assert_eq!(brain(initial), Some(vec![CamperBehaviour::ChangeIsland]));
    }

    #[test]
    fn switches_island_after_ten_rounds_of_camping() {
        let initial = status(Cell { q: 1, r: 0 }, 9);
        let mut brain = gen_camper(initial.clone());

        assert_eq!(brain(initial.clone()), Some(vec![CamperBehaviour::Hold]));
        let elapsed_ten_rounds = CamperStatus::new(
            VolatileStates {
                position: Cell { q: 1, r: 0 },
                round: 10,
            },
            initial.getref_hard_states().clone(),
            initial.getref_fixed_states().clone(),
        );
        assert_eq!(
            brain(elapsed_ten_rounds),
            Some(vec![CamperBehaviour::ChangeIsland])
        );
    }

    #[test]
    fn displays_evaluated_behaviour_names_in_upper_snake_case() {
        for (behavior, expected) in [
            (CamperBehaviour::ChooseIsland, "CHOOSE_ISLAND"),
            (CamperBehaviour::ChangeIsland, "CHANGE_ISLAND"),
            (CamperBehaviour::StartCamping, "START_CAMPING"),
            (CamperBehaviour::Flee, "FLEE"),
            (CamperBehaviour::GoToIsland, "GO_TO_ISLAND"),
            (CamperBehaviour::Shoot, "SHOOT"),
            (CamperBehaviour::MoveAlongCoast, "MOVE_ALONG_COAST"),
            (CamperBehaviour::Hold, "HOLD"),
        ] {
            assert_eq!(behavior.to_string(), expected);
        }
    }
}
