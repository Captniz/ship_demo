use std::{
    collections::{HashMap, HashSet},
    fmt,
};

use bt_framework::prelude::*;
use geometry::Cell;
use shared::{IslandId, ShipId};

use super::camper::{FixedStates, VolatileStates};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum AllianceStatus {
    #[default]
    None,
    Requested,
    Accepted,
    Refused,
}

#[derive(Clone, PartialEq, Debug)]
pub struct HardStates {
    pub ship_los: HashMap<ShipId, Cell>,
    pub enemy_hulls: HashMap<ShipId, u32>,
    pub refused_ships: HashSet<ShipId>,
    pub refused_positions: HashMap<ShipId, Cell>,
    pub hull: u32,
    pub target_ship: Option<ShipId>,
    pub target_position: Option<Cell>,
    pub target_island: Option<Cell>,
    pub alliance_status: AllianceStatus,
    pub visited_islands: HashSet<IslandId>,
}

impl Default for HardStates {
    fn default() -> Self {
        Self {
            ship_los: HashMap::new(),
            enemy_hulls: HashMap::new(),
            refused_ships: HashSet::new(),
            refused_positions: HashMap::new(),
            hull: 2,
            target_ship: None,
            target_position: None,
            target_island: None,
            alliance_status: AllianceStatus::None,
            visited_islands: HashSet::new(),
        }
    }
}

pub type TraitorStatus = Status<VolatileStates, HardStates, FixedStates>;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TraitorBehaviour {
    ChooseIsland,
    AcquireTarget,
    RequestAlliance,
    WaitForAllianceResponse,
    ResumeRoaming,
    ForgetTarget,
    MoveBetweenIslands,
    FleeRefusedShip,
    ApproachAcceptedShip,
    BombardAcceptedShip,
}

impl fmt::Display for TraitorBehaviour {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::ChooseIsland => "CHOOSE_ISLAND",
            Self::AcquireTarget => "ACQUIRE_TARGET",
            Self::RequestAlliance => "REQUEST_ALLIANCE",
            Self::WaitForAllianceResponse => "WAIT_FOR_ALLIANCE_RESPONSE",
            Self::ResumeRoaming => "RESUME_ROAMING",
            Self::ForgetTarget => "FORGET_TARGET",
            Self::MoveBetweenIslands => "MOVE_BETWEEN_ISLANDS",
            Self::FleeRefusedShip => "FLEE_REFUSED_SHIP",
            Self::ApproachAcceptedShip => "APPROACH_ACCEPTED_SHIP",
            Self::BombardAcceptedShip => "BOMBARD_ACCEPTED_SHIP",
        };
        formatter.write_str(name)
    }
}

const CHOOSE_ISLAND: TraitorBehaviour = TraitorBehaviour::ChooseIsland;
const ACQUIRE_TARGET: TraitorBehaviour = TraitorBehaviour::AcquireTarget;
const REQUEST_ALLIANCE: TraitorBehaviour = TraitorBehaviour::RequestAlliance;
const WAIT_FOR_ALLIANCE_RESPONSE: TraitorBehaviour = TraitorBehaviour::WaitForAllianceResponse;
const RESUME_ROAMING: TraitorBehaviour = TraitorBehaviour::ResumeRoaming;
const FORGET_TARGET: TraitorBehaviour = TraitorBehaviour::ForgetTarget;
const MOVE_BETWEEN_ISLANDS: TraitorBehaviour = TraitorBehaviour::MoveBetweenIslands;
const FLEE_REFUSED_SHIP: TraitorBehaviour = TraitorBehaviour::FleeRefusedShip;
const APPROACH_ACCEPTED_SHIP: TraitorBehaviour = TraitorBehaviour::ApproachAcceptedShip;
const BOMBARD_ACCEPTED_SHIP: TraitorBehaviour = TraitorBehaviour::BombardAcceptedShip;

fn has_target(status: &TraitorStatus) -> BTOutcome<TraitorBehaviour> {
    if status.getref_hard_states().target_ship.is_some() {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn target_is_alive(status: &TraitorStatus) -> BTOutcome<TraitorBehaviour> {
    let hard = status.getref_hard_states();
    if hard
        .target_ship
        .is_some_and(|ship| hard.enemy_hulls.contains_key(&ship))
    {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn ship_in_view_needs_contact(status: &TraitorStatus) -> BTOutcome<TraitorBehaviour> {
    let fixed = status.getref_fixed_states();
    let hard = status.getref_hard_states();
    let found = hard
        .ship_los
        .keys()
        .any(|ship| *ship != fixed.ship && !hard.refused_ships.contains(ship));
    if found {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn alliance_is_accepted(status: &TraitorStatus) -> BTOutcome<TraitorBehaviour> {
    if status.getref_hard_states().alliance_status == AllianceStatus::Accepted {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn alliance_is_refused(status: &TraitorStatus) -> BTOutcome<TraitorBehaviour> {
    if status.getref_hard_states().alliance_status == AllianceStatus::Refused {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn alliance_is_pending(status: &TraitorStatus) -> BTOutcome<TraitorBehaviour> {
    if status.getref_hard_states().alliance_status == AllianceStatus::Requested {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn target_is_in_bombard_range(status: &TraitorStatus) -> BTOutcome<TraitorBehaviour> {
    let hard = status.getref_hard_states();
    let in_range = hard.target_position.is_some_and(|target| {
        status.getref_volatile_states().position.distance(target)
            <= status.getref_fixed_states().params.bombard_range
    });
    if in_range {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn refused_ship_is_in_bombard_range(status: &TraitorStatus) -> BTOutcome<TraitorBehaviour> {
    let hard = status.getref_hard_states();
    let position = status.getref_volatile_states().position;
    let range = status.getref_fixed_states().params.bombard_range;
    let threatened = hard
        .refused_positions
        .values()
        .any(|enemy| position.distance(*enemy) <= range);
    if threatened {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn has_island_target(status: &TraitorStatus) -> BTOutcome<TraitorBehaviour> {
    if status.getref_hard_states().target_island.is_some() {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn is_at_island(status: &TraitorStatus) -> BTOutcome<TraitorBehaviour> {
    let hard = status.getref_hard_states();
    let volatile = status.getref_volatile_states();
    let at_island = hard.target_island.is_some_and(|island| {
        island
            .neighbours()
            .into_iter()
            .any(|cell| cell == volatile.position)
    });
    if at_island {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

pub fn gen_traitor(
    status: TraitorStatus,
) -> impl FnMut(TraitorStatus) -> Option<Vec<TraitorBehaviour>> {
    let mut brain = generate_brain!(
        status,
        IF{
            has_target,
            IF{
                target_is_alive,
                IF{
                    alliance_is_accepted,
                    IF{
                        target_is_in_bombard_range,
                        ACT[BOMBARD_ACCEPTED_SHIP],
                        ACT[APPROACH_ACCEPTED_SHIP]
                    },
                    IF{
                        alliance_is_refused,
                        ACT[RESUME_ROAMING],
                        IF{
                            alliance_is_pending,
                            ACT[WAIT_FOR_ALLIANCE_RESPONSE],
                            ACT[REQUEST_ALLIANCE]
                        }
                    }
                },
                ACT[FORGET_TARGET]
            },
            IF{
                refused_ship_is_in_bombard_range,
                ACT[FLEE_REFUSED_SHIP],
                IF{
                    ship_in_view_needs_contact,
                    ACT[ACQUIRE_TARGET],
                    IF{
                        has_island_target,
                        IF{
                            is_at_island,
                            ACT[CHOOSE_ISLAND],
                            ACT[MOVE_BETWEEN_ISLANDS]
                        },
                        ACT[CHOOSE_ISLAND]
                    }
                }
            }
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
    use shared::{IslandId, ShipId};

    use super::{AllianceStatus, HardStates, TraitorBehaviour, TraitorStatus, gen_traitor};
    use crate::ship_btrees::camper::{FixedStates, VolatileStates};

    fn status(position: Cell) -> TraitorStatus {
        let island = Cell { q: 2, r: 0 };
        let mut hard = HardStates::default();
        hard.ship_los.insert(ShipId(1), Cell { q: 0, r: 1 });
        hard.enemy_hulls.insert(ShipId(1), 2);
        TraitorStatus::new(
            VolatileStates { position, round: 0 },
            hard,
            FixedStates {
                ship: ShipId(0),
                roster: vec![ShipId(0), ShipId(1)],
                params: Default::default(),
                map: HashMap::from([
                    (position, Terrain::Clear),
                    (island, Terrain::Island(IslandId(0))),
                    (Cell { q: 1, r: 0 }, Terrain::Clear),
                    (Cell { q: 0, r: 1 }, Terrain::Clear),
                ]),
                weather_seed: 42,
            },
        )
    }

    #[test]
    fn requests_an_alliance_after_finding_a_ship() {
        let initial = status(Cell { q: 0, r: 0 });
        let mut brain = gen_traitor(initial.clone());
        assert_eq!(
            brain(initial.clone()),
            Some(vec![TraitorBehaviour::AcquireTarget])
        );

        let mut hard = initial.getref_hard_states().clone();
        hard.target_ship = Some(ShipId(1));
        hard.target_position = Some(Cell { q: 0, r: 1 });
        let acquired = TraitorStatus::new(
            initial.getref_volatile_states().clone(),
            hard,
            initial.getref_fixed_states().clone(),
        );
        assert_eq!(
            brain(acquired),
            Some(vec![TraitorBehaviour::RequestAlliance])
        );
    }

    #[test]
    fn accepted_target_is_bombarded_only_in_range() {
        let mut initial = status(Cell { q: 0, r: 0 });
        let mut hard = initial.getref_hard_states().clone();
        hard.target_ship = Some(ShipId(1));
        hard.target_position = Some(Cell { q: 0, r: 1 });
        hard.alliance_status = AllianceStatus::Accepted;
        initial = TraitorStatus::new(
            initial.getref_volatile_states().clone(),
            hard,
            initial.getref_fixed_states().clone(),
        );
        let mut brain = gen_traitor(initial.clone());

        assert_eq!(
            brain(initial),
            Some(vec![TraitorBehaviour::BombardAcceptedShip])
        );
    }

    #[test]
    fn accepted_target_outside_range_is_approached() {
        let mut initial = status(Cell { q: 0, r: 0 });
        let mut hard = initial.getref_hard_states().clone();
        hard.target_ship = Some(ShipId(1));
        hard.target_position = Some(Cell { q: 0, r: 2 });
        hard.alliance_status = AllianceStatus::Accepted;
        let mut fixed = initial.getref_fixed_states().clone();
        fixed.params = fixed.params.with_bombard_range(1);
        initial = TraitorStatus::new(initial.getref_volatile_states().clone(), hard, fixed);
        let mut brain = gen_traitor(initial.clone());

        assert_eq!(
            brain(initial),
            Some(vec![TraitorBehaviour::ApproachAcceptedShip])
        );
    }

    #[test]
    fn refused_ship_is_not_reasked_and_triggers_fleeing_when_close() {
        let mut initial = status(Cell { q: 0, r: 0 });
        let mut hard = initial.getref_hard_states().clone();
        hard.refused_ships.insert(ShipId(1));
        hard.refused_positions
            .insert(ShipId(1), Cell { q: 0, r: 1 });
        initial = TraitorStatus::new(
            initial.getref_volatile_states().clone(),
            hard,
            initial.getref_fixed_states().clone(),
        );
        let mut brain = gen_traitor(initial.clone());

        assert_eq!(
            brain(initial),
            Some(vec![TraitorBehaviour::FleeRefusedShip])
        );
    }

    #[test]
    fn displays_behavior_names_in_upper_snake_case() {
        assert_eq!(
            TraitorBehaviour::BombardAcceptedShip.to_string(),
            "BOMBARD_ACCEPTED_SHIP"
        );
        assert_eq!(
            TraitorBehaviour::RequestAlliance.to_string(),
            "REQUEST_ALLIANCE"
        );
    }
}
