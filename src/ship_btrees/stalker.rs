use std::collections::{HashMap, HashSet};

use bt_framework::prelude::*;
use geometry::Cell;
use shared::{IslandId, Round, ShipId};

use super::camper::{FixedStates, VolatileStates};

#[derive(Clone, PartialEq, Debug)]
pub struct HardStates {
    pub ship_los: HashMap<ShipId, Cell>,
    pub enemy_hulls: HashMap<ShipId, u32>,
    pub enemy_visited_islands: HashMap<ShipId, HashSet<IslandId>>,
    pub hull: u32,
    pub target_ship: Option<ShipId>,
    pub target_position: Option<Cell>,
    pub target_island: Option<Cell>,
    pub stalking_started_round: Option<Round>,
    pub visited_islands: HashSet<IslandId>,
}

impl Default for HardStates {
    fn default() -> Self {
        Self {
            ship_los: HashMap::new(),
            enemy_hulls: HashMap::new(),
            enemy_visited_islands: HashMap::new(),
            hull: 2,
            target_ship: None,
            target_position: None,
            target_island: None,
            stalking_started_round: None,
            visited_islands: HashSet::new(),
        }
    }
}

pub type StalkerStatus = Status<VolatileStates, HardStates, FixedStates>;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum StalkerBehaviour {
    ChooseIsland,
    AcquireTarget,
    ForgetTarget,
    MoveBetweenIslands,
    FollowTarget,
    ApproachTarget,
    Bombard,
}

const CHOOSE_ISLAND: StalkerBehaviour = StalkerBehaviour::ChooseIsland;
const ACQUIRE_TARGET: StalkerBehaviour = StalkerBehaviour::AcquireTarget;
const FORGET_TARGET: StalkerBehaviour = StalkerBehaviour::ForgetTarget;
const MOVE_BETWEEN_ISLANDS: StalkerBehaviour = StalkerBehaviour::MoveBetweenIslands;
const FOLLOW_TARGET: StalkerBehaviour = StalkerBehaviour::FollowTarget;
const APPROACH_TARGET: StalkerBehaviour = StalkerBehaviour::ApproachTarget;
const BOMBARD: StalkerBehaviour = StalkerBehaviour::Bombard;

fn has_target(status: &StalkerStatus) -> BTOutcome<StalkerBehaviour> {
    if status.getref_hard_states().target_ship.is_some() {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn target_is_alive(status: &StalkerStatus) -> BTOutcome<StalkerBehaviour> {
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

fn ship_is_in_view(status: &StalkerStatus) -> BTOutcome<StalkerBehaviour> {
    let own_ship = status.getref_fixed_states().ship;
    if status
        .getref_hard_states()
        .ship_los
        .keys()
        .any(|ship| *ship != own_ship)
    {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn target_should_be_attacked(status: &StalkerStatus) -> BTOutcome<StalkerBehaviour> {
    let hard = status.getref_hard_states();
    let volatile = status.getref_volatile_states();
    let damaged = hard
        .target_ship
        .and_then(|ship| hard.enemy_hulls.get(&ship))
        .is_some_and(|hull| *hull < hard.hull);
    let time_limit_reached = hard
        .stalking_started_round
        .is_some_and(|round| volatile.round.saturating_sub(round) >= 30);
    let visited_three_islands = hard
        .target_ship
        .and_then(|ship| hard.enemy_visited_islands.get(&ship))
        .is_some_and(|islands| islands.len() >= 3);

    if damaged || time_limit_reached || visited_three_islands {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn target_is_in_bombard_range(status: &StalkerStatus) -> BTOutcome<StalkerBehaviour> {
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

fn has_island_target(status: &StalkerStatus) -> BTOutcome<StalkerBehaviour> {
    if status.getref_hard_states().target_island.is_some() {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn is_at_island(status: &StalkerStatus) -> BTOutcome<StalkerBehaviour> {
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

pub fn gen_stalker(
    status: StalkerStatus,
) -> impl FnMut(StalkerStatus) -> Option<Vec<StalkerBehaviour>> {
    let mut brain = generate_brain!(
        status,
        IF{
            has_target,
            IF{
                target_is_alive,
                IF{
                    target_should_be_attacked,
                    IF{
                        target_is_in_bombard_range,
                        ACT[BOMBARD],
                        ACT[APPROACH_TARGET]
                    },
                    ACT[FOLLOW_TARGET]
                },
                ACT[FORGET_TARGET]
            },
            IF{
                ship_is_in_view,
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
    );

    move |status| {
        brain.update_volatile_states(status.getref_volatile_states().clone());
        brain.update_hard_states(status.getref_hard_states().clone())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    use geometry::{Cell, Terrain};
    use shared::{IslandId, ShipId};

    use super::{HardStates, StalkerBehaviour, StalkerStatus, gen_stalker};
    use crate::ship_btrees::camper::{FixedStates, VolatileStates};

    fn status(round: u32) -> StalkerStatus {
        let start = Cell { q: 0, r: 0 };
        let target = Cell { q: 2, r: 0 };
        let mut hard = HardStates {
            hull: 2,
            ..HardStates::default()
        };
        hard.ship_los.insert(ShipId(1), Cell { q: 0, r: 2 });
        hard.enemy_hulls.insert(ShipId(1), 2);
        hard.target_ship = Some(ShipId(1));
        hard.target_position = Some(Cell { q: 0, r: 2 });
        hard.stalking_started_round = Some(0);

        StalkerStatus::new(
            VolatileStates {
                position: start,
                round,
            },
            hard,
            FixedStates {
                ship: ShipId(0),
                roster: vec![ShipId(0), ShipId(1)],
                params: Default::default(),
                map: HashMap::from([
                    (start, Terrain::Clear),
                    (target, Terrain::Island(IslandId(0))),
                    (Cell { q: 0, r: 1 }, Terrain::Clear),
                    (Cell { q: 1, r: 0 }, Terrain::Clear),
                ]),
                weather_seed: 42,
            },
        )
    }

    #[test]
    fn follows_an_equal_hull_target_until_a_trigger_is_met() {
        let initial = status(29);
        let mut brain = gen_stalker(initial.clone());

        assert_eq!(brain(initial), Some(vec![StalkerBehaviour::FollowTarget]));
    }

    #[test]
    fn switches_to_bombarding_at_thirty_stalking_turns() {
        let initial = status(30);
        let mut brain = gen_stalker(initial.clone());

        assert_eq!(brain(initial), Some(vec![StalkerBehaviour::Bombard]));
    }

    #[test]
    fn switches_to_bombarding_when_target_hull_is_lower() {
        let mut initial = status(1);
        let mut hard = initial.getref_hard_states().clone();
        hard.enemy_hulls.insert(ShipId(1), 1);
        initial = StalkerStatus::new(
            initial.getref_volatile_states().clone(),
            hard,
            initial.getref_fixed_states().clone(),
        );
        let mut brain = gen_stalker(initial.clone());

        assert_eq!(brain(initial), Some(vec![StalkerBehaviour::Bombard]));
    }

    #[test]
    fn switches_to_bombarding_after_three_visited_islands() {
        let mut initial = status(1);
        let mut hard = initial.getref_hard_states().clone();
        hard.enemy_visited_islands.insert(
            ShipId(1),
            HashSet::from([IslandId(0), IslandId(1), IslandId(2)]),
        );
        initial = StalkerStatus::new(
            initial.getref_volatile_states().clone(),
            hard,
            initial.getref_fixed_states().clone(),
        );
        let mut brain = gen_stalker(initial.clone());

        assert_eq!(brain(initial), Some(vec![StalkerBehaviour::Bombard]));
    }
}
