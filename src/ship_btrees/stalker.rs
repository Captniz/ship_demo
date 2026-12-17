use std::collections::{HashMap, HashSet};
use std::fmt;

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
    ApproachIslands,
    ApproachRoam,
    ApproachHealth,
    BombardIslands,
    BombardRoam,
    BombardHealth,
}

impl fmt::Display for StalkerBehaviour {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::ChooseIsland => "CHOOSE_ISLAND",
            Self::AcquireTarget => "ACQUIRE_TARGET",
            Self::ForgetTarget => "FORGET_TARGET",
            Self::MoveBetweenIslands => "MOVE_BETWEEN_ISLANDS",
            Self::FollowTarget => "FOLLOW_TARGET",
            Self::ApproachIslands => "APPROACH_ISLANDS",
            Self::ApproachRoam => "APPROACH_ROAM",
            Self::ApproachHealth => "APPROACH_HEALTH",
            Self::BombardIslands => "BOMBARD_ISLANDS",
            Self::BombardRoam => "BOMBARD_ROAM",
            Self::BombardHealth => "BOMBARD_HEALTH",
        };
        formatter.write_str(name)
    }
}

const CHOOSE_ISLAND: StalkerBehaviour = StalkerBehaviour::ChooseIsland;
const ACQUIRE_TARGET: StalkerBehaviour = StalkerBehaviour::AcquireTarget;
const FORGET_TARGET: StalkerBehaviour = StalkerBehaviour::ForgetTarget;
const MOVE_BETWEEN_ISLANDS: StalkerBehaviour = StalkerBehaviour::MoveBetweenIslands;
const FOLLOW_TARGET: StalkerBehaviour = StalkerBehaviour::FollowTarget;
const APPROACH_ISLANDS: StalkerBehaviour = StalkerBehaviour::ApproachIslands;
const APPROACH_ROAM: StalkerBehaviour = StalkerBehaviour::ApproachRoam;
const APPROACH_HEALTH: StalkerBehaviour = StalkerBehaviour::ApproachHealth;
const BOMBARD_ISLANDS: StalkerBehaviour = StalkerBehaviour::BombardIslands;
const BOMBARD_ROAM: StalkerBehaviour = StalkerBehaviour::BombardRoam;
const BOMBARD_HEALTH: StalkerBehaviour = StalkerBehaviour::BombardHealth;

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

fn target_has_less_health(status: &StalkerStatus) -> BTOutcome<StalkerBehaviour> {
    let hard = status.getref_hard_states();
    let target_is_weaker = hard
        .target_ship
        .and_then(|ship| hard.enemy_hulls.get(&ship))
        .is_some_and(|hull| *hull < hard.hull);

    if target_is_weaker {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn target_roamed_too_long(status: &StalkerStatus) -> BTOutcome<StalkerBehaviour> {
    let hard = status.getref_hard_states();
    let volatile = status.getref_volatile_states();
    let roamed_too_long = hard
        .stalking_started_round
        .is_some_and(|round| volatile.round.saturating_sub(round) >= 20);

    if roamed_too_long {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn target_visited_three_islands(status: &StalkerStatus) -> BTOutcome<StalkerBehaviour> {
    let hard = status.getref_hard_states();
    let visited_three = hard
        .target_ship
        .and_then(|ship| hard.enemy_visited_islands.get(&ship))
        .is_some_and(|islands| islands.len() >= 3);

    if visited_three {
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
                    target_visited_three_islands,
                    IF{
                        target_is_in_bombard_range,
                        ACT[BOMBARD_ISLANDS],
                        ACT[APPROACH_ISLANDS]
                    },
                    IF{
                        target_roamed_too_long,
                        IF{
                            target_is_in_bombard_range,
                            ACT[BOMBARD_ROAM],
                            ACT[APPROACH_ROAM]
                        },
                        IF{
                            target_has_less_health,
                            IF{
                                target_is_in_bombard_range,
                                ACT[BOMBARD_HEALTH],
                                ACT[APPROACH_HEALTH]
                            },
                            ACT[FOLLOW_TARGET]
                        }
                    }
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

    fn out_of_bombard_range(status: StalkerStatus) -> StalkerStatus {
        let mut fixed = status.getref_fixed_states().clone();
        fixed.params = fixed.params.with_bombard_range(1);
        StalkerStatus::new(
            status.getref_volatile_states().clone(),
            status.getref_hard_states().clone(),
            fixed,
        )
    }

    #[test]
    fn follows_an_equal_hull_target_until_a_trigger_is_met() {
        let initial = status(19);
        let mut brain = gen_stalker(initial.clone());

        assert_eq!(brain(initial), Some(vec![StalkerBehaviour::FollowTarget]));
    }

    #[test]
    fn identifies_roaming_time_as_the_bombard_trigger() {
        let before_threshold = status(19);
        let mut brain = gen_stalker(before_threshold.clone());
        assert_eq!(
            brain(before_threshold),
            Some(vec![StalkerBehaviour::FollowTarget])
        );

        let initial = status(20);
        let mut brain = gen_stalker(initial.clone());

        assert_eq!(brain(initial), Some(vec![StalkerBehaviour::BombardRoam]));
    }

    #[test]
    fn identifies_lower_target_hull_as_the_bombard_trigger() {
        let mut initial = status(1);
        let mut hard = initial.getref_hard_states().clone();
        hard.enemy_hulls.insert(ShipId(1), 1);
        initial = StalkerStatus::new(
            initial.getref_volatile_states().clone(),
            hard,
            initial.getref_fixed_states().clone(),
        );
        let mut brain = gen_stalker(initial.clone());

        assert_eq!(brain(initial), Some(vec![StalkerBehaviour::BombardHealth]));
    }

    #[test]
    fn identifies_three_visited_islands_as_the_bombard_trigger() {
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

        assert_eq!(brain(initial), Some(vec![StalkerBehaviour::BombardIslands]));
    }

    #[test]
    fn approaches_with_the_reason_specific_to_each_attack_trigger() {
        let mut island_trigger = status(1);
        let mut hard = island_trigger.getref_hard_states().clone();
        hard.enemy_visited_islands.insert(
            ShipId(1),
            HashSet::from([IslandId(0), IslandId(1), IslandId(2)]),
        );
        island_trigger = StalkerStatus::new(
            island_trigger.getref_volatile_states().clone(),
            hard,
            island_trigger.getref_fixed_states().clone(),
        );

        let roaming_trigger = status(20);

        let mut health_trigger = status(1);
        let mut hard = health_trigger.getref_hard_states().clone();
        hard.enemy_hulls.insert(ShipId(1), 1);
        health_trigger = StalkerStatus::new(
            health_trigger.getref_volatile_states().clone(),
            hard,
            health_trigger.getref_fixed_states().clone(),
        );

        for (initial, expected) in [
            (
                out_of_bombard_range(island_trigger),
                StalkerBehaviour::ApproachIslands,
            ),
            (
                out_of_bombard_range(roaming_trigger),
                StalkerBehaviour::ApproachRoam,
            ),
            (
                out_of_bombard_range(health_trigger),
                StalkerBehaviour::ApproachHealth,
            ),
        ] {
            let mut brain = gen_stalker(initial.clone());
            assert_eq!(brain(initial), Some(vec![expected]));
        }
    }

    #[test]
    fn displays_evaluated_behaviour_names_in_upper_snake_case() {
        for (behavior, expected) in [
            (StalkerBehaviour::ChooseIsland, "CHOOSE_ISLAND"),
            (StalkerBehaviour::AcquireTarget, "ACQUIRE_TARGET"),
            (StalkerBehaviour::ForgetTarget, "FORGET_TARGET"),
            (StalkerBehaviour::MoveBetweenIslands, "MOVE_BETWEEN_ISLANDS"),
            (StalkerBehaviour::FollowTarget, "FOLLOW_TARGET"),
            (StalkerBehaviour::ApproachIslands, "APPROACH_ISLANDS"),
            (StalkerBehaviour::ApproachRoam, "APPROACH_ROAM"),
            (StalkerBehaviour::ApproachHealth, "APPROACH_HEALTH"),
            (StalkerBehaviour::BombardIslands, "BOMBARD_ISLANDS"),
            (StalkerBehaviour::BombardRoam, "BOMBARD_ROAM"),
            (StalkerBehaviour::BombardHealth, "BOMBARD_HEALTH"),
        ] {
            assert_eq!(behavior.to_string(), expected);
        }
    }
}
