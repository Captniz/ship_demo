use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    io,
};

use geometry::{Cell, Terrain};
use messages::messages::info_types::Action;
use shared::{Round, ShipId};

use super::{
    ActionFeedback, Demo, DemoMapMarkerKind, DemoVisuals, last_action_log, position_text,
    visuals_for,
};
use crate::{
    ship_behaviours::pathfind::pathfind,
    ship_btrees::{
        ace::{ACE_ENDGAME_ROUND, AceBehaviour, AceStatus, HardStates, gen_ace, scam_letters},
        camper::{FixedStates, VolatileStates},
        stalker::{HardStates as StalkerHardStates, StalkerBehaviour, StalkerStatus, gen_stalker},
        traitor::{
            AllianceStatus, HardStates as TraitorHardStates, TraitorBehaviour, TraitorStatus,
            gen_traitor,
        },
    },
};

const ACE_STARTING_HULL: u32 = 2;
const ACE_MAX_HULL: u32 = 3;
const ENEMY_STARTING_HULL: u32 = 2;
const MAX_STATE_ONLY_REEVALUATIONS: usize = 16;

struct EnemyShip {
    position: Cell,
    hull: u32,
    moves_randomly: bool,
}

struct AceDemo<B> {
    brain: B,
    status: AceStatus,
    enemies: HashMap<ShipId, EnemyShip>,
    last_behavior: Option<AceBehaviour>,
    last_action: Option<ActionFeedback>,
    last_action_round: Option<Round>,
    notice: String,
}

pub(super) fn new_ace_demo() -> io::Result<impl Demo> {
    build_ace_demo()
}

fn build_ace_demo() -> io::Result<AceDemo<impl FnMut(AceStatus) -> Option<Vec<AceBehaviour>>>> {
    let fixed = FixedStates::default();
    let radius = fixed
        .map
        .keys()
        .map(|cell| cell.distance(Cell { q: 0, r: 0 }))
        .max()
        .ok_or_else(|| io::Error::other("generated map is empty"))?;
    let ace_target = Cell {
        q: 0,
        r: radius as i32,
    };
    let mut occupied = HashSet::new();
    let position = nearest_clear_cell(&fixed.map, ace_target, &occupied)
        .ok_or_else(|| io::Error::other("no clear-water cell is available for Ace"))?;
    occupied.insert(position);

    let enemies = HashMap::new();
    let roster = vec![ShipId(0)];
    let rick_cell = choose_rick_cell(&fixed.map, &occupied, fixed.weather_seed)
        .ok_or_else(|| io::Error::other("map has no clear-water decoy cell beside an island"))?;
    let fixed = FixedStates {
        ship: ShipId(0),
        roster,
        ..fixed
    };
    let hard = HardStates {
        hull: ACE_STARTING_HULL,
        max_hull: ACE_MAX_HULL,
        rick_cell,
        ..HardStates::default()
    };
    let status = AceStatus::new(VolatileStates { position, round: 0 }, hard, fixed);
    let mut demo = AceDemo {
        brain: gen_ace(status.clone()),
        status,
        enemies,
        last_behavior: None,
        last_action: None,
        last_action_round: None,
        notice: "Ace sends false clue letters every round. Press 1-6 to trigger an event."
            .to_owned(),
    };
    demo.refresh_contacts();
    Ok(demo)
}

impl<B> Demo for AceDemo<B>
where
    B: FnMut(AceStatus) -> Option<Vec<AceBehaviour>> + 'static,
{
    fn visuals(&self) -> DemoVisuals {
        let volatile = self.status.getref_volatile_states();
        let hard = self.status.getref_hard_states();
        let fixed = self.status.getref_fixed_states();
        let target = hard.target_ship.and_then(|ship| {
            hard.target_position
                .map(|position| (position, DemoMapMarkerKind::ActionTarget))
                .or_else(|| {
                    hard.ship_los
                        .get(&ship)
                        .copied()
                        .map(|position| (position, DemoMapMarkerKind::ActionTarget))
                })
        });
        visuals_for(
            &fixed.map,
            volatile.position,
            self.enemies.values().map(|enemy| enemy.position),
            hard.target_island,
            target,
            self.last_action.as_ref(),
        )
    }

    fn log_message(&self) -> String {
        let volatile = self.status.getref_volatile_states();
        let hard = self.status.getref_hard_states();
        let outbox = hard
            .outbox
            .iter()
            .map(|letter| {
                format!(
                    "to {:?} | clues {:?} | text {:?}",
                    letter.to, letter.clues, letter.text
                )
            })
            .collect::<Vec<_>>()
            .join(" || ");
        format!(
            "Round {} | Ace @{} | hull {}/{} | state {} | island clues {} | ally {:?} | {}{} | outbox [{}]",
            volatile.round,
            position_text(volatile.position),
            hard.hull,
            hard.max_hull,
            self.last_behavior
                .map(|behavior| behavior.to_string())
                .unwrap_or_else(|| "none".to_owned()),
            hard.clue_islands.len(),
            hard.ally,
            last_action_log(self.last_action.as_ref(), self.last_action_round),
            if self.notice.is_empty() {
                String::new()
            } else {
                format!(" | {}", self.notice)
            },
            outbox
        )
    }

    fn special_actions(&self) -> &'static str {
        "1: Spawn a low-hull ship in vision.\n2: Spawn a ship in vision and damage Ace.\n3: Heal Ace.\n4: Spawn a randomly moving ship with Ace's hull.\n5: Spawn a ship outside vision.\n6: Jump to round 299."
    }

    fn step_round(&mut self) -> io::Result<()> {
        let round = self.status.getref_volatile_states().round;
        let evaluated = (self.brain)(self.status.clone())
            .ok_or_else(|| io::Error::other("Ace brain returned no behavior"))?;
        if evaluated.is_empty() {
            return Err(io::Error::other(
                "Ace brain returned an empty behavior list",
            ));
        }

        self.last_behavior = evaluated.last().copied();
        let from = self.status.getref_volatile_states().position;
        let mut action = None;
        let mut action_target = None;
        let mut description = None;
        self.notice.clear();
        for behavior in evaluated {
            match behavior {
                AceBehaviour::SendScamLetters => {
                    let mut hard = self.status.getref_hard_states().clone();
                    hard.outbox = scam_letters(&self.status);
                    self.update_status(
                        self.status.getref_volatile_states().clone(),
                        hard,
                        self.status.getref_fixed_states().clone(),
                    );
                }
                state => {
                    if action.is_some() {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "Ace behaviors produced more than one action in a round",
                        ));
                    }
                    let (next_action, target, detail) = self.execute_state(state)?;
                    action = Some(next_action);
                    action_target = target;
                    description = Some(detail);
                }
            }
        }

        let action = action.unwrap_or(Action::Hold);
        self.last_action = Some(ActionFeedback {
            action: Some(action),
            from,
            target: action_target,
            description: description.unwrap_or_else(|| "held position".to_owned()),
        });
        self.last_action_round = Some(round);
        self.move_enemies(round);

        let mut volatile = self.status.getref_volatile_states().clone();
        volatile.round = volatile.round.saturating_add(1);
        self.update_status(
            volatile,
            self.status.getref_hard_states().clone(),
            self.status.getref_fixed_states().clone(),
        );
        self.refresh_contacts();
        Ok(())
    }

    fn trigger_event(&mut self, event: u8) {
        match event {
            1 => self.spawn_event(event, 1, false, true),
            2 => match self.spawn_enemy(ENEMY_STARTING_HULL, false, true) {
                Ok((ship, position)) => {
                    let mut hard = self.status.getref_hard_states().clone();
                    let previous_hull = hard.hull;
                    hard.hull = hard.hull.saturating_sub(1).max(1);
                    let remaining_hull = hard.hull;
                    self.update_status(
                        self.status.getref_volatile_states().clone(),
                        hard,
                        self.status.getref_fixed_states().clone(),
                    );
                    self.notice = format!(
                        "Event 2: spawned {ship:?} at {}; Ace hull {previous_hull} -> {remaining_hull}.",
                        position_text(position),
                    );
                    self.refresh_contacts();
                }
                Err(message) => self.notice = format!("Event 2: {message}"),
            },
            3 => {
                let mut hard = self.status.getref_hard_states().clone();
                let previous = hard.hull;
                hard.hull = hard.max_hull;
                let healed = hard.hull;
                self.update_status(
                    self.status.getref_volatile_states().clone(),
                    hard,
                    self.status.getref_fixed_states().clone(),
                );
                self.notice = format!("Event 3: Ace healed from {previous} to {healed} hull.");
            }
            4 => {
                let hull = self.status.getref_hard_states().hull;
                self.spawn_event(event, hull, true, true);
            }
            5 => self.spawn_event(event, ENEMY_STARTING_HULL, false, false),
            6 => {
                let mut volatile = self.status.getref_volatile_states().clone();
                volatile.round = ACE_ENDGAME_ROUND - 1;
                self.update_status(
                    volatile,
                    self.status.getref_hard_states().clone(),
                    self.status.getref_fixed_states().clone(),
                );
                self.notice = format!(
                    "Event 6: advanced to round {}; Explorer mode starts at round {ACE_ENDGAME_ROUND}.",
                    ACE_ENDGAME_ROUND - 1,
                );
            }
            _ => self.notice = format!("Event {event} is not assigned in the Ace demo."),
        }
    }

    fn switch_demo(&self) -> io::Result<Box<dyn Demo>> {
        Ok(Box::new(super::new_camper_demo()?))
    }
}

impl<B> AceDemo<B>
where
    B: FnMut(AceStatus) -> Option<Vec<AceBehaviour>>,
{
    fn execute_state(&mut self, state: AceBehaviour) -> io::Result<(Action, Option<Cell>, String)> {
        match state {
            AceBehaviour::Explorer => Ok(self.explore()),
            AceBehaviour::Survivor => Ok(self.survive()),
            AceBehaviour::Pirate => Ok(self.pirate()),
            AceBehaviour::Stalker => Ok(self.stalk()),
            AceBehaviour::Traitor => Ok(self.betray_ally()),
            AceBehaviour::Ally => Ok(self.offer_alliance()),
            AceBehaviour::SendScamLetters => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "letter behavior was unexpectedly selected as the round action",
            )),
        }
    }

    fn explore(&mut self) -> (Action, Option<Cell>, String) {
        let volatile = self.status.getref_volatile_states().clone();
        let mut hard = self.status.getref_hard_states().clone();
        let fixed = self.status.getref_fixed_states().clone();
        if hard.target_island.is_none() {
            hard.target_island = self.closest_island(true);
            if hard.target_island.is_none() {
                hard.visited_islands.clear();
                hard.target_island = self.closest_island(false);
            }
        }
        let Some(island) = hard.target_island else {
            self.update_status(volatile, hard, fixed);
            return (
                Action::Hold,
                None,
                "no island is available to explore".to_owned(),
            );
        };
        let coast = self.available_coast(island, volatile.position);
        let Some(coast) = coast else {
            hard.target_island = None;
            self.update_status(volatile, hard, fixed);
            return (
                Action::Hold,
                Some(island),
                "target island has no available clear-water berth".to_owned(),
            );
        };
        if coast == volatile.position {
            let island_id = match fixed.map.get(&island) {
                Some(Terrain::Island(id)) => *id,
                _ => {
                    hard.target_island = None;
                    self.update_status(volatile, hard, fixed);
                    return (
                        Action::Hold,
                        Some(island),
                        "island target is invalid".to_owned(),
                    );
                }
            };
            hard.visited_islands.insert(island_id);
            hard.clue_islands.insert(island_id);
            hard.target_island = None;
            self.update_status(volatile, hard, fixed);
            return (
                Action::Moor { island: island_id },
                Some(island),
                format!("explored island {island_id:?} and recorded a clue from it"),
            );
        }

        hard.target_island = Some(island);
        let next = self.next_step(coast);
        self.update_status(volatile, hard, fixed);
        if let Some(next) = next {
            let mut volatile = self.status.getref_volatile_states().clone();
            volatile.position = next;
            self.update_status(
                volatile,
                self.status.getref_hard_states().clone(),
                self.status.getref_fixed_states().clone(),
            );
            (
                Action::Move { to: next },
                Some(next),
                format!("exploring; sailing to island at {}", position_text(next)),
            )
        } else {
            (
                Action::Hold,
                Some(island),
                "no route to the selected island".to_owned(),
            )
        }
    }

    fn survive(&mut self) -> (Action, Option<Cell>, String) {
        let hard = self.status.getref_hard_states().clone();
        let volatile = self.status.getref_volatile_states().clone();
        let fixed = self.status.getref_fixed_states().clone();
        let flee_range = fixed.params.bombard_range.saturating_add(1);
        let threatening_enemies = hard
            .ship_los
            .iter()
            .filter_map(|(ship, position)| {
                (hard.enemy_hulls.get(ship).is_some_and(|hull| *hull > 0)
                    && volatile.position.distance(*position) <= flee_range)
                    .then_some(*position)
            })
            .collect::<Vec<_>>();
        if !threatening_enemies.is_empty() {
            let next = self.flee_step(&threatening_enemies);
            if let Some(next) = next {
                let mut next_volatile = volatile.clone();
                next_volatile.position = next;
                self.update_status(next_volatile, hard, fixed);
                return (
                    Action::Move { to: next },
                    Some(next),
                    format!(
                        "low on hull; fled from a ship within bombard range + 1 to {}",
                        position_text(next)
                    ),
                );
            }
            return (
                Action::Hold,
                None,
                "low on hull, but no safe escape step is available".to_owned(),
            );
        }

        let target = hard
            .target_island
            .and_then(|island| {
                let coast = self.safe_healing_coast(island, volatile.position)?;
                let reachable = coast == volatile.position
                    || pathfind(
                        &fixed.map,
                        volatile.round,
                        fixed.weather_seed,
                        volatile.position,
                        coast,
                    )
                    .is_some();
                reachable.then_some((island, coast))
            })
            .or_else(|| self.closest_safe_healing_island());
        let Some((island, coast)) = target else {
            return (
                Action::Hold,
                None,
                "low on hull; no reachable island is outside enemy bombard range".to_owned(),
            );
        };
        if coast == volatile.position {
            let Some(island_id) = fixed.map.get(&island).and_then(|terrain| match terrain {
                Terrain::Island(id) => Some(*id),
                _ => None,
            }) else {
                return (
                    Action::Hold,
                    Some(island),
                    "healing island target is invalid".to_owned(),
                );
            };
            let mut next_hard = hard;
            let before = next_hard.hull;
            next_hard.hull = next_hard.hull.saturating_add(1).min(next_hard.max_hull);
            next_hard.target_island = Some(island);
            self.update_status(volatile, next_hard.clone(), fixed);
            return (
                Action::Moor { island: island_id },
                Some(island),
                format!("moored to heal: hull {before} -> {}", next_hard.hull),
            );
        }

        let next = self.next_step(coast);
        if let Some(next) = next {
            let mut next_volatile = volatile;
            next_volatile.position = next;
            let mut next_hard = hard;
            next_hard.target_island = Some(island);
            self.update_status(next_volatile, next_hard, fixed);
            (
                Action::Move { to: next },
                Some(next),
                format!("seeking an island to heal at {}", position_text(next)),
            )
        } else {
            (
                Action::Hold,
                Some(island),
                "no clear route to a healing island".to_owned(),
            )
        }
    }

    fn pirate(&mut self) -> (Action, Option<Cell>, String) {
        let Some((ship, position, _)) = self.visible_enemy(true) else {
            return (
                Action::Hold,
                None,
                "no wounded ship is visible to attack".to_owned(),
            );
        };
        self.set_target(ship, position);
        self.stalk()
    }

    fn stalk(&mut self) -> (Action, Option<Cell>, String) {
        let mut stalker_status = self.stalker_status();
        let mut brain = gen_stalker(stalker_status.clone());
        for _ in 0..MAX_STATE_ONLY_REEVALUATIONS {
            let Some(evaluated) = brain(stalker_status.clone()) else {
                return (
                    Action::Hold,
                    None,
                    "Stalker brain returned no evaluated behavior".to_owned(),
                );
            };
            let Some(behavior) = evaluated.last().copied() else {
                return (
                    Action::Hold,
                    None,
                    "Stalker brain returned an empty behavior list".to_owned(),
                );
            };

            match behavior {
                StalkerBehaviour::AcquireTarget => {
                    let Some((ship, position, _)) = self.visible_enemy(false) else {
                        return (
                            Action::Hold,
                            None,
                            "no stalker target is visible".to_owned(),
                        );
                    };
                    let mut hard = self.status.getref_hard_states().clone();
                    hard.target_ship = Some(ship);
                    hard.target_position = Some(position);
                    hard.stalking_started_round = Some(self.status.getref_volatile_states().round);
                    hard.target_island = None;
                    self.update_status(
                        self.status.getref_volatile_states().clone(),
                        hard,
                        self.status.getref_fixed_states().clone(),
                    );
                    stalker_status = self.stalker_status();
                }
                StalkerBehaviour::ForgetTarget => {
                    let mut hard = self.status.getref_hard_states().clone();
                    hard.target_ship = None;
                    hard.target_position = None;
                    hard.stalking_started_round = None;
                    hard.target_island = None;
                    self.update_status(
                        self.status.getref_volatile_states().clone(),
                        hard,
                        self.status.getref_fixed_states().clone(),
                    );
                    stalker_status = self.stalker_status();
                }
                StalkerBehaviour::ChooseIsland => {
                    let mut hard = self.status.getref_hard_states().clone();
                    if let Some(island) = hard.target_island
                        && let Some(Terrain::Island(id)) =
                            self.status.getref_fixed_states().map.get(&island)
                    {
                        hard.visited_islands.insert(*id);
                    }
                    hard.target_island = self.closest_island(true);
                    self.update_status(
                        self.status.getref_volatile_states().clone(),
                        hard,
                        self.status.getref_fixed_states().clone(),
                    );
                    stalker_status = self.stalker_status();
                    if self.status.getref_hard_states().target_island.is_none() {
                        return (
                            Action::Hold,
                            None,
                            "Stalker has no island available to patrol".to_owned(),
                        );
                    }
                }
                StalkerBehaviour::MoveBetweenIslands => return self.explore(),
                StalkerBehaviour::FollowTarget => {
                    if let Some(target) = self.status.getref_hard_states().target_position {
                        return self.follow_target(target);
                    }
                    return (
                        Action::Hold,
                        None,
                        "Stalker has no known target position".to_owned(),
                    );
                }
                StalkerBehaviour::ApproachIslands
                | StalkerBehaviour::ApproachRoam
                | StalkerBehaviour::ApproachHealth => {
                    let Some(ship) = self.status.getref_hard_states().target_ship else {
                        return (
                            Action::Hold,
                            None,
                            "Stalker has no target to approach".to_owned(),
                        );
                    };
                    let target = self
                        .enemies
                        .get(&ship)
                        .map(|enemy| enemy.position)
                        .or(self.status.getref_hard_states().target_position);
                    let Some(target) = target else {
                        return (
                            Action::Hold,
                            None,
                            "Stalker target position is unknown".to_owned(),
                        );
                    };
                    return self.approach(target, format!("Stalker is closing on {ship:?}"));
                }
                StalkerBehaviour::BombardIslands
                | StalkerBehaviour::BombardRoam
                | StalkerBehaviour::BombardHealth => {
                    let Some(ship) = self.status.getref_hard_states().target_ship else {
                        return (
                            Action::Hold,
                            None,
                            "Stalker has no target to bombard".to_owned(),
                        );
                    };
                    let Some(position) = self
                        .enemies
                        .get(&ship)
                        .map(|enemy| enemy.position)
                        .or(self.status.getref_hard_states().target_position)
                    else {
                        return (
                            Action::Hold,
                            None,
                            "Stalker target position is unknown".to_owned(),
                        );
                    };
                    if self.in_bombard_range(position) {
                        return self.bombard(ship, position);
                    }
                    return self.approach(position, format!("Stalker is closing on {ship:?}"));
                }
            }
        }
        (
            Action::Hold,
            None,
            "Stalker brain exceeded the state-only behavior limit".to_owned(),
        )
    }

    fn betray_ally(&mut self) -> (Action, Option<Cell>, String) {
        let Some(ship) = self.status.getref_hard_states().ally else {
            return self.offer_alliance();
        };
        let status = self.traitor_status(ship);
        let mut brain = gen_traitor(status.clone());
        for _ in 0..MAX_STATE_ONLY_REEVALUATIONS {
            let Some(evaluated) = brain(status.clone()) else {
                return (
                    Action::Hold,
                    None,
                    "Traitor brain returned no evaluated behavior".to_owned(),
                );
            };
            let Some(behavior) = evaluated.last().copied() else {
                return (
                    Action::Hold,
                    None,
                    "Traitor brain returned an empty behavior list".to_owned(),
                );
            };
            match behavior {
                TraitorBehaviour::ApproachAcceptedShip => {
                    let target = self
                        .enemies
                        .get(&ship)
                        .map(|enemy| enemy.position)
                        .or(self.status.getref_hard_states().target_position);
                    return target.map_or_else(
                        || (Action::Hold, None, "ally position is unknown".to_owned()),
                        |position| {
                            self.approach(
                                position,
                                format!("Traitor is approaching accepted ally {ship:?}"),
                            )
                        },
                    );
                }
                TraitorBehaviour::BombardAcceptedShip => {
                    let target = self
                        .enemies
                        .get(&ship)
                        .map(|enemy| enemy.position)
                        .or(self.status.getref_hard_states().target_position);
                    return target.map_or_else(
                        || (Action::Hold, None, "ally position is unknown".to_owned()),
                        |position| {
                            if self.in_bombard_range(position) {
                                self.bombard(ship, position)
                            } else {
                                self.approach(
                                    position,
                                    format!("Traitor is closing on accepted ally {ship:?}"),
                                )
                            }
                        },
                    );
                }
                TraitorBehaviour::ForgetTarget => {
                    let mut hard = self.status.getref_hard_states().clone();
                    hard.ally = None;
                    hard.target_ship = None;
                    hard.target_position = None;
                    self.update_status(
                        self.status.getref_volatile_states().clone(),
                        hard,
                        self.status.getref_fixed_states().clone(),
                    );
                    return (
                        Action::Hold,
                        None,
                        format!("ally {ship:?} is no longer active"),
                    );
                }
                _ => {
                    return (
                        Action::Hold,
                        self.status.getref_hard_states().target_position,
                        format!("Traitor state selected {behavior:?}"),
                    );
                }
            }
        }
        (
            Action::Hold,
            None,
            "Traitor brain exceeded the behavior limit".to_owned(),
        )
    }

    fn stalker_status(&self) -> StalkerStatus {
        let hard = self.status.getref_hard_states();
        StalkerStatus::new(
            self.status.getref_volatile_states().clone(),
            StalkerHardStates {
                ship_los: hard.ship_los.clone(),
                enemy_hulls: hard.enemy_hulls.clone(),
                enemy_visited_islands: hard.enemy_visited_islands.clone(),
                hull: hard.hull,
                target_ship: hard.target_ship,
                target_position: hard.target_position,
                target_island: hard.target_island,
                stalking_started_round: hard.stalking_started_round,
                visited_islands: hard.visited_islands.clone(),
            },
            self.status.getref_fixed_states().clone(),
        )
    }

    fn traitor_status(&self, ship: ShipId) -> TraitorStatus {
        let hard = self.status.getref_hard_states();
        let mut enemy_hulls = hard.enemy_hulls.clone();
        if !self.enemies.contains_key(&ship) {
            enemy_hulls.remove(&ship);
        }
        TraitorStatus::new(
            self.status.getref_volatile_states().clone(),
            TraitorHardStates {
                ship_los: hard.ship_los.clone(),
                enemy_hulls,
                refused_ships: HashSet::new(),
                refused_positions: HashMap::new(),
                hull: hard.hull,
                target_ship: Some(ship),
                target_position: self
                    .enemies
                    .get(&ship)
                    .map(|enemy| enemy.position)
                    .or(hard.target_position),
                target_island: hard.target_island,
                alliance_status: AllianceStatus::Accepted,
                visited_islands: hard.visited_islands.clone(),
            },
            self.status.getref_fixed_states().clone(),
        )
    }

    fn follow_target(&mut self, target: Cell) -> (Action, Option<Cell>, String) {
        let volatile = self.status.getref_volatile_states();
        let fixed = self.status.getref_fixed_states();
        let hard = self.status.getref_hard_states();
        let desired = fixed.params.bombard_range.saturating_add(2);
        let current_error = volatile.position.distance(target).abs_diff(desired);
        let occupied = hard.ship_los.values().copied().collect::<HashSet<_>>();
        let next = volatile
            .position
            .neighbours()
            .into_iter()
            .filter(|cell| {
                fixed.map.get(cell) == Some(&Terrain::Clear)
                    && *cell != target
                    && !occupied.contains(cell)
                    && pathfind(
                        &fixed.map,
                        volatile.round,
                        fixed.weather_seed,
                        volatile.position,
                        *cell,
                    ) == Some(*cell)
            })
            .filter_map(|cell| {
                let distance = cell.distance(target);
                let error = distance.abs_diff(desired);
                (error < current_error).then_some((error, distance, cell))
            })
            .min_by_key(|(error, distance, cell)| (*error, *distance, *cell))
            .map(|(_, _, cell)| cell);
        if let Some(next) = next {
            let mut next_volatile = volatile.clone();
            next_volatile.position = next;
            self.update_status(next_volatile, hard.clone(), fixed.clone());
            (
                Action::Move { to: next },
                Some(next),
                format!("shadowed target at distance {}", next.distance(target)),
            )
        } else {
            (
                Action::Hold,
                Some(target),
                "holding the current stalking distance".to_owned(),
            )
        }
    }

    fn offer_alliance(&mut self) -> (Action, Option<Cell>, String) {
        let mut ships = self
            .enemies
            .iter()
            .filter(|(_, enemy)| enemy.hull > 0)
            .map(|(ship, _)| *ship)
            .collect::<Vec<_>>();
        ships.sort();
        if ships.is_empty() {
            return (
                Action::Hold,
                None,
                "no living ship is available for an alliance".to_owned(),
            );
        }
        let volatile = self.status.getref_volatile_states().clone();
        let fixed = self.status.getref_fixed_states().clone();
        let index = random_index(
            fixed.weather_seed,
            volatile.round,
            u64::from(fixed.ship.0),
            ships.len(),
        );
        let ship = ships[index];
        let position = self.enemies.get(&ship).map(|enemy| enemy.position);
        let mut hard = self.status.getref_hard_states().clone();
        hard.ally = Some(ship);
        hard.target_ship = Some(ship);
        hard.target_position = position;
        self.update_status(volatile, hard, fixed);
        (
            Action::ProposeAlliance { to: ship },
            position,
            format!("proposed an alliance to random ship {ship:?} (demo partner accepts)"),
        )
    }

    fn bombard(&mut self, ship: ShipId, position: Cell) -> (Action, Option<Cell>, String) {
        let Some(enemy) = self.enemies.get_mut(&ship) else {
            return (
                Action::Hold,
                Some(position),
                "target is no longer active".to_owned(),
            );
        };
        enemy.hull = enemy.hull.saturating_sub(1);
        let remaining = enemy.hull;
        let mut hard = self.status.getref_hard_states().clone();
        if remaining == 0 {
            self.enemies.remove(&ship);
            hard.enemy_hulls.remove(&ship);
            hard.enemy_visited_islands.remove(&ship);
            if hard.ally == Some(ship) {
                hard.ally = None;
            }
            hard.target_ship = None;
            hard.target_position = None;
            hard.stalking_started_round = None;
        } else {
            hard.enemy_hulls.insert(ship, remaining);
        }
        self.update_status(
            self.status.getref_volatile_states().clone(),
            hard,
            self.status.getref_fixed_states().clone(),
        );
        let description = if remaining == 0 {
            format!("bombarded and sank {ship:?}")
        } else {
            format!("bombarded {ship:?}; {remaining} hull remaining")
        };
        (
            Action::Bombard { target: ship },
            Some(position),
            description,
        )
    }

    fn approach(
        &mut self,
        destination: Cell,
        description: String,
    ) -> (Action, Option<Cell>, String) {
        if let Some(next) = self.next_step(destination) {
            let mut volatile = self.status.getref_volatile_states().clone();
            volatile.position = next;
            self.update_status(
                volatile,
                self.status.getref_hard_states().clone(),
                self.status.getref_fixed_states().clone(),
            );
            (
                Action::Move { to: next },
                Some(next),
                format!("{description}: {}", position_text(next)),
            )
        } else {
            (
                Action::Hold,
                Some(destination),
                format!("{description}; no safe route"),
            )
        }
    }

    fn next_step(&self, destination: Cell) -> Option<Cell> {
        let volatile = self.status.getref_volatile_states();
        let fixed = self.status.getref_fixed_states();
        let occupied = self
            .enemies
            .values()
            .map(|enemy| enemy.position)
            .chain(std::iter::once(
                self.status.getref_volatile_states().position,
            ))
            .collect::<HashSet<_>>();
        let direct = pathfind(
            &fixed.map,
            volatile.round,
            fixed.weather_seed,
            volatile.position,
            destination,
        );
        if let Some(next) = direct
            && !occupied.contains(&next)
            && fixed.map.get(&next) == Some(&Terrain::Clear)
        {
            return Some(next);
        }

        volatile
            .position
            .neighbours()
            .into_iter()
            .filter(|cell| {
                fixed.map.get(cell) == Some(&Terrain::Clear)
                    && !occupied.contains(cell)
                    && pathfind(
                        &fixed.map,
                        volatile.round,
                        fixed.weather_seed,
                        volatile.position,
                        *cell,
                    ) == Some(*cell)
            })
            .filter(|cell| {
                *cell == destination
                    || pathfind(
                        &fixed.map,
                        volatile.round,
                        fixed.weather_seed,
                        *cell,
                        destination,
                    )
                    .is_some()
            })
            .min_by_key(|cell| (cell.distance(destination), *cell))
    }

    fn flee_step(&self, enemies: &[Cell]) -> Option<Cell> {
        let volatile = self.status.getref_volatile_states();
        let fixed = self.status.getref_fixed_states();
        let occupied = self
            .enemies
            .values()
            .map(|enemy| enemy.position)
            .collect::<HashSet<_>>();
        let current_distance = enemies
            .iter()
            .map(|enemy| volatile.position.distance(*enemy))
            .min()
            .unwrap_or_default();
        volatile
            .position
            .neighbours()
            .into_iter()
            .filter(|cell| {
                fixed.map.get(cell) == Some(&Terrain::Clear)
                    && !occupied.contains(cell)
                    && pathfind(
                        &fixed.map,
                        volatile.round,
                        fixed.weather_seed,
                        volatile.position,
                        *cell,
                    ) == Some(*cell)
            })
            .filter(|cell| {
                enemies
                    .iter()
                    .map(|enemy| cell.distance(*enemy))
                    .min()
                    .is_some_and(|distance| distance > current_distance)
            })
            .max_by_key(|cell| {
                let min_distance = enemies
                    .iter()
                    .map(|enemy| cell.distance(*enemy))
                    .min()
                    .unwrap_or_default();
                (min_distance, *cell)
            })
    }

    fn closest_island(&self, exclude_visited: bool) -> Option<Cell> {
        let volatile = self.status.getref_volatile_states();
        let hard = self.status.getref_hard_states();
        let fixed = self.status.getref_fixed_states();
        fixed
            .map
            .iter()
            .filter_map(|(island, terrain)| {
                let Terrain::Island(id) = terrain else {
                    return None;
                };
                if exclude_visited && hard.visited_islands.contains(id) {
                    return None;
                }
                let coast = self.available_coast(*island, volatile.position)?;
                let reachable = coast == volatile.position
                    || pathfind(
                        &fixed.map,
                        volatile.round,
                        fixed.weather_seed,
                        volatile.position,
                        coast,
                    )
                    .is_some();
                reachable.then_some((volatile.position.distance(coast), *island))
            })
            .min_by_key(|(distance, island)| (*distance, *island))
            .map(|(_, island)| island)
    }

    fn closest_safe_healing_island(&self) -> Option<(Cell, Cell)> {
        let volatile = self.status.getref_volatile_states();
        let fixed = self.status.getref_fixed_states();
        fixed
            .map
            .iter()
            .filter_map(|(island, terrain)| {
                if !matches!(terrain, Terrain::Island(_)) {
                    return None;
                }
                let coast = self.safe_healing_coast(*island, volatile.position)?;
                let reachable = coast == volatile.position
                    || pathfind(
                        &fixed.map,
                        volatile.round,
                        fixed.weather_seed,
                        volatile.position,
                        coast,
                    )
                    .is_some();
                reachable.then_some((volatile.position.distance(coast), *island, coast))
            })
            .min_by_key(|(distance, island, _)| (*distance, *island))
            .map(|(_, island, coast)| (island, coast))
    }

    fn safe_healing_coast(&self, island: Cell, from: Cell) -> Option<Cell> {
        let fixed = self.status.getref_fixed_states();
        let bombard_range = fixed.params.bombard_range;
        let enemy_positions = self
            .enemies
            .values()
            .filter(|enemy| enemy.hull > 0)
            .map(|enemy| enemy.position)
            .collect::<Vec<_>>();
        let occupied = enemy_positions.iter().copied().collect::<HashSet<_>>();
        island
            .neighbours()
            .into_iter()
            .filter(|cell| {
                fixed.map.get(cell) == Some(&Terrain::Clear)
                    && (!occupied.contains(cell) || *cell == from)
                    && enemy_positions
                        .iter()
                        .all(|enemy| cell.distance(*enemy) > bombard_range)
            })
            .min_by_key(|cell| (from.distance(*cell), *cell))
    }

    fn available_coast(&self, island: Cell, from: Cell) -> Option<Cell> {
        let fixed = self.status.getref_fixed_states();
        let occupied = self
            .enemies
            .values()
            .map(|enemy| enemy.position)
            .collect::<HashSet<_>>();
        island
            .neighbours()
            .into_iter()
            .filter(|cell| {
                fixed.map.get(cell) == Some(&Terrain::Clear)
                    && (!occupied.contains(cell) || *cell == from)
            })
            .min_by_key(|cell| (from.distance(*cell), *cell))
    }

    fn visible_enemy(&self, weaker_only: bool) -> Option<(ShipId, Cell, u32)> {
        let hard = self.status.getref_hard_states();
        let volatile = self.status.getref_volatile_states();
        hard.ship_los
            .iter()
            .filter_map(|(ship, position)| {
                let hull = *hard.enemy_hulls.get(ship)?;
                if hull == 0 || (weaker_only && hull >= hard.hull) {
                    return None;
                }
                Some((*ship, *position, hull))
            })
            .min_by_key(|(ship, position, hull)| {
                (
                    if weaker_only { *hull } else { 0 },
                    volatile.position.distance(*position),
                    *ship,
                )
            })
    }

    fn set_target(&mut self, ship: ShipId, position: Cell) {
        let mut hard = self.status.getref_hard_states().clone();
        if hard.target_ship != Some(ship) {
            hard.stalking_started_round = Some(self.status.getref_volatile_states().round);
        }
        hard.target_ship = Some(ship);
        hard.target_position = Some(position);
        hard.target_island = None;
        self.update_status(
            self.status.getref_volatile_states().clone(),
            hard,
            self.status.getref_fixed_states().clone(),
        );
    }

    fn in_bombard_range(&self, target: Cell) -> bool {
        self.status
            .getref_volatile_states()
            .position
            .distance(target)
            <= self.status.getref_fixed_states().params.bombard_range
    }

    fn spawn_event(&mut self, event: u8, hull: u32, moves_randomly: bool, in_view: bool) {
        match self.spawn_enemy(hull, moves_randomly, in_view) {
            Ok((ship, position)) => {
                self.notice = match event {
                    1 => format!(
                        "Event 1: spawned low-hull {ship:?} at {} within vision.",
                        position_text(position)
                    ),
                    4 => format!(
                        "Event 4: spawned randomly moving {ship:?} at {} with {hull} hull.",
                        position_text(position)
                    ),
                    5 => format!(
                        "Event 5: spawned {ship:?} at {} outside vision range.",
                        position_text(position)
                    ),
                    _ => format!(
                        "Event {event}: spawned {ship:?} at {}.",
                        position_text(position)
                    ),
                };
                self.refresh_contacts();
            }
            Err(message) => self.notice = format!("Event {event}: {message}"),
        }
    }

    fn spawn_enemy(
        &mut self,
        hull: u32,
        moves_randomly: bool,
        in_view: bool,
    ) -> Result<(ShipId, Cell), String> {
        let volatile = self.status.getref_volatile_states().clone();
        let fixed = self.status.getref_fixed_states().clone();
        let occupied = self
            .enemies
            .values()
            .map(|enemy| enemy.position)
            .chain(std::iter::once(volatile.position))
            .collect::<HashSet<_>>();
        let position = fixed
            .map
            .iter()
            .filter(|(cell, terrain)| {
                **terrain == Terrain::Clear
                    && !occupied.contains(cell)
                    && if in_view {
                        volatile.position.distance(**cell) <= fixed.params.vision_range
                    } else {
                        volatile.position.distance(**cell) > fixed.params.vision_range
                    }
            })
            .map(|(cell, _)| *cell)
            .min_by_key(|cell| {
                let distance = volatile.position.distance(*cell);
                (
                    Reverse(if in_view {
                        distance
                    } else {
                        u32::MAX - distance
                    }),
                    *cell,
                )
            })
            .ok_or_else(|| {
                if in_view {
                    "no unoccupied clear-water cell is within vision range".to_owned()
                } else {
                    "no unoccupied clear-water cell is outside vision range".to_owned()
                }
            })?;
        let mut next_fixed = fixed;
        let ship_number = next_fixed
            .roster
            .iter()
            .map(|ship| ship.0)
            .max()
            .unwrap_or(next_fixed.ship.0)
            .checked_add(1)
            .ok_or_else(|| "no further ship IDs are available".to_owned())?;
        let ship = ShipId(ship_number);
        next_fixed.roster.push(ship);
        self.enemies.insert(
            ship,
            EnemyShip {
                position,
                hull,
                moves_randomly,
            },
        );
        let mut hard = self.status.getref_hard_states().clone();
        hard.enemy_hulls.insert(ship, hull);
        self.update_status(volatile, hard, next_fixed);
        Ok((ship, position))
    }

    fn move_enemies(&mut self, round: Round) {
        let fixed = self.status.getref_fixed_states().clone();
        let occupied = self
            .enemies
            .values()
            .map(|enemy| enemy.position)
            .chain(std::iter::once(
                self.status.getref_volatile_states().position,
            ))
            .collect::<HashSet<_>>();
        for (ship, enemy) in &mut self.enemies {
            if !enemy.moves_randomly {
                continue;
            }
            let mut options = enemy
                .position
                .neighbours()
                .into_iter()
                .filter(|cell| {
                    fixed.map.get(cell) == Some(&Terrain::Clear)
                        && !occupied.contains(cell)
                        && pathfind(&fixed.map, round, fixed.weather_seed, enemy.position, *cell)
                            == Some(*cell)
                })
                .collect::<Vec<_>>();
            options.sort();
            if !options.is_empty() {
                let index =
                    random_index(fixed.weather_seed, round, u64::from(ship.0), options.len());
                enemy.position = options[index];
            }
        }
    }

    fn refresh_contacts(&mut self) {
        let volatile = self.status.getref_volatile_states().clone();
        let fixed = self.status.getref_fixed_states().clone();
        let mut hard = self.status.getref_hard_states().clone();
        hard.ship_los = self
            .enemies
            .iter()
            .filter(|(_, enemy)| {
                enemy.hull > 0
                    && volatile.position.distance(enemy.position) <= fixed.params.vision_range
            })
            .map(|(ship, enemy)| (*ship, enemy.position))
            .collect();
        for (ship, position) in &hard.ship_los {
            if hard.target_ship == Some(*ship) {
                hard.target_position = Some(*position);
            }
        }
        self.update_status(volatile, hard, fixed);
    }

    fn update_status(&mut self, volatile: VolatileStates, hard: HardStates, fixed: FixedStates) {
        self.status = AceStatus::new(volatile, hard, fixed);
    }
}

fn nearest_clear_cell(
    map: &HashMap<Cell, Terrain>,
    preferred: Cell,
    occupied: &HashSet<Cell>,
) -> Option<Cell> {
    map.iter()
        .filter(|(cell, terrain)| **terrain == Terrain::Clear && !occupied.contains(cell))
        .map(|(cell, _)| *cell)
        .min_by_key(|cell| (cell.distance(preferred), *cell))
}

fn choose_rick_cell(
    map: &HashMap<Cell, Terrain>,
    occupied: &HashSet<Cell>,
    seed: u64,
) -> Option<Cell> {
    map.iter()
        .filter(|(cell, terrain)| {
            **terrain == Terrain::Clear
                && !occupied.contains(cell)
                && cell
                    .neighbours()
                    .into_iter()
                    .any(|neighbour| matches!(map.get(&neighbour), Some(Terrain::Island(_))))
        })
        .map(|(cell, _)| *cell)
        .min_by_key(|cell| {
            let mut value = seed
                ^ (cell.q as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                ^ (cell.r as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            value ^= value >> 30;
            value = value.wrapping_mul(0xBF58_476D_1CE4_E5B9);
            value ^= value >> 27;
            value
        })
}

fn random_index(seed: u64, round: Round, salt: u64, len: usize) -> usize {
    let mut value = seed ^ u64::from(round) ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    value ^= value >> 30;
    value = value.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value ^= value >> 27;
    (value as usize) % len
}

#[cfg(test)]
mod tests {
    use geometry::Terrain;
    use messages::messages::info_types::Action;
    use shared::ShipId;

    use super::{AceDemo, Demo, ENEMY_STARTING_HULL, EnemyShip, build_ace_demo};
    use crate::ship_behaviours::pathfind::pathfind;
    use crate::ship_btrees::ace::{AceBehaviour, AceStatus};

    fn demo() -> AceDemo<impl FnMut(crate::ship_btrees::ace::AceStatus) -> Option<Vec<AceBehaviour>>>
    {
        build_ace_demo().unwrap()
    }

    #[test]
    fn initializes_ace_without_starting_enemies() {
        let demo = build_ace_demo().unwrap();
        assert!(demo.enemies.is_empty());
        assert_eq!(demo.status.getref_fixed_states().roster, vec![ShipId(0)]);
        assert!(demo.status.getref_hard_states().enemy_hulls.is_empty());
        assert!(demo.status.getref_hard_states().ship_los.is_empty());
        assert!(
            demo.status
                .getref_fixed_states()
                .map
                .contains_key(&demo.status.getref_hard_states().rick_cell)
        );
    }

    #[test]
    fn event_one_spawns_a_low_hull_ship_in_vision() {
        let mut demo = demo();
        demo.trigger_event(1);
        let visible = demo.status.getref_hard_states().ship_los.keys().copied();
        assert!(
            visible.into_iter().any(|ship| {
                demo.status.getref_hard_states().enemy_hulls.get(&ship) == Some(&1)
            })
        );
    }

    #[test]
    fn event_two_damages_ace_and_event_three_heals_to_maximum() {
        let mut demo = demo();
        let initial = demo.status.getref_hard_states().hull;
        demo.trigger_event(2);
        assert_eq!(demo.status.getref_hard_states().hull, initial - 1);
        let spawned_ship = *demo.status.getref_fixed_states().roster.last().unwrap();
        assert!(
            demo.status
                .getref_hard_states()
                .ship_los
                .contains_key(&spawned_ship)
        );
        demo.trigger_event(3);
        assert_eq!(
            demo.status.getref_hard_states().hull,
            demo.status.getref_hard_states().max_hull
        );
    }

    #[test]
    fn event_four_matches_ace_hull_and_event_five_spawns_outside_vision() {
        let mut demo = demo();
        demo.trigger_event(4);
        let moving_ship = *demo.status.getref_fixed_states().roster.last().unwrap();
        assert!(demo.enemies.values().any(|enemy| {
            enemy.hull == demo.status.getref_hard_states().hull && enemy.moves_randomly
        }));
        assert!(
            demo.status
                .getref_hard_states()
                .ship_los
                .contains_key(&moving_ship)
        );

        let before = demo.enemies.len();
        demo.trigger_event(5);
        assert_eq!(demo.enemies.len(), before + 1);
        let out_of_view_ship = *demo.status.getref_fixed_states().roster.last().unwrap();
        assert!(
            !demo
                .status
                .getref_hard_states()
                .ship_los
                .contains_key(&out_of_view_ship)
        );
        let player = demo.status.getref_volatile_states().position;
        assert!(
            demo.enemies
                .values()
                .any(|enemy| player.distance(enemy.position)
                    > demo.status.getref_fixed_states().params.vision_range)
        );
    }

    #[test]
    fn event_six_advances_to_round_299_and_explorer_starts_at_300() {
        let mut demo = demo();
        demo.trigger_event(6);

        assert_eq!(demo.status.getref_volatile_states().round, 299);

        demo.step_round().unwrap();
        assert_eq!(demo.status.getref_volatile_states().round, 300);
        demo.step_round().unwrap();

        assert_eq!(demo.last_behavior, Some(AceBehaviour::Explorer));
    }

    #[test]
    fn step_queues_letters_and_executes_one_state_action() {
        let mut demo = demo();
        demo.trigger_event(4);
        let moving_ship = demo
            .enemies
            .iter()
            .find(|(_, enemy)| enemy.moves_randomly)
            .map(|(ship, enemy)| (*ship, enemy.position))
            .unwrap();
        demo.step_round().unwrap();
        let hard = demo.status.getref_hard_states();
        assert_eq!(hard.outbox.len(), 1);
        assert!(hard.outbox.iter().all(|letter| letter.clues.len() == 4));
        assert!(demo.last_action.is_some());
        assert_eq!(demo.last_behavior, Some(AceBehaviour::Stalker));
        let moved_to = demo.enemies[&moving_ship.0].position;
        assert!(moving_ship.1.distance(moved_to) <= 1);
        assert_eq!(
            demo.status.getref_fixed_states().map.get(&moved_to),
            Some(&Terrain::Clear)
        );
    }

    #[test]
    fn pirate_state_uses_stalker_brain_to_attack_the_weaker_enemy() {
        let mut demo = demo();
        demo.trigger_event(1);
        demo.step_round().unwrap();

        assert_eq!(demo.last_behavior, Some(AceBehaviour::Pirate));
        assert!(demo.last_action.as_ref().is_some_and(|feedback| {
            matches!(
                feedback.action,
                Some(Action::Bombard { .. }) | Some(Action::Move { .. })
            )
        }));
    }

    #[test]
    fn stalker_state_approaches_after_twenty_rounds_on_a_target() {
        let mut demo = demo();
        let (ship, _) = demo.spawn_enemy(2, false, true).unwrap();
        let mut hard = demo.status.getref_hard_states().clone();
        hard.hull = 2;
        demo.status = AceStatus::new(
            demo.status.getref_volatile_states().clone(),
            hard,
            demo.status.getref_fixed_states().clone(),
        );
        demo.refresh_contacts();

        for _ in 0..20 {
            demo.step_round().unwrap();
        }

        assert_eq!(demo.status.getref_hard_states().target_ship, Some(ship));
        assert_eq!(
            demo.status.getref_hard_states().stalking_started_round,
            Some(0)
        );

        demo.step_round().unwrap();

        assert_eq!(demo.last_behavior, Some(AceBehaviour::Stalker));
        assert!(demo.last_action.as_ref().is_some_and(|feedback| {
            matches!(
                feedback.action,
                Some(Action::Move { .. }) | Some(Action::Bombard { .. })
            )
        }));
    }

    #[test]
    fn stalker_keeps_its_target_and_timeout_when_target_is_temporarily_out_of_view() {
        let mut demo = demo();
        let (target, target_position) = demo.spawn_enemy(2, false, false).unwrap();
        demo.spawn_enemy(2, false, true).unwrap();
        let mut volatile = demo.status.getref_volatile_states().clone();
        volatile.round = 20;
        let mut hard = demo.status.getref_hard_states().clone();
        hard.target_ship = Some(target);
        hard.target_position = Some(target_position);
        hard.stalking_started_round = Some(0);
        demo.status = AceStatus::new(volatile, hard, demo.status.getref_fixed_states().clone());
        demo.refresh_contacts();

        assert!(
            !demo
                .status
                .getref_hard_states()
                .ship_los
                .contains_key(&target)
        );

        demo.step_round().unwrap();

        assert_eq!(demo.last_behavior, Some(AceBehaviour::Stalker));
        assert_eq!(demo.status.getref_hard_states().target_ship, Some(target));
        assert_eq!(
            demo.status.getref_hard_states().stalking_started_round,
            Some(0)
        );
    }

    #[test]
    fn ally_state_proposes_an_alliance_with_a_living_ship() {
        let mut demo = demo();
        demo.trigger_event(1);
        let mut hard = demo.status.getref_hard_states().clone();
        hard.ship_los.clear();
        demo.status = AceStatus::new(
            demo.status.getref_volatile_states().clone(),
            hard,
            demo.status.getref_fixed_states().clone(),
        );

        demo.step_round().unwrap();

        assert_eq!(demo.last_behavior, Some(AceBehaviour::Ally));
        assert!(demo.status.getref_hard_states().ally.is_some());
        assert!(demo.last_action.as_ref().is_some_and(|feedback| {
            matches!(feedback.action, Some(Action::ProposeAlliance { .. }))
        }));
    }

    #[test]
    fn traitor_state_uses_the_accepted_alliance_brain() {
        let mut demo = demo();
        demo.trigger_event(1);
        let mut hard = demo.status.getref_hard_states().clone();
        hard.ship_los.clear();
        hard.ally = Some(ShipId(1));
        demo.status = AceStatus::new(
            demo.status.getref_volatile_states().clone(),
            hard,
            demo.status.getref_fixed_states().clone(),
        );

        demo.step_round().unwrap();

        assert_eq!(demo.last_behavior, Some(AceBehaviour::Traitor));
        assert!(demo.last_action.as_ref().is_some_and(|feedback| {
            matches!(
                feedback.action,
                Some(Action::Move { .. }) | Some(Action::Bombard { .. })
            )
        }));
    }

    #[test]
    fn survivor_mooring_heals_ace_at_an_island() {
        let mut demo = demo();
        let fixed = demo.status.getref_fixed_states().clone();
        let (island, coast) = fixed
            .map
            .iter()
            .find_map(|(island, terrain)| {
                if !matches!(terrain, Terrain::Island(_)) {
                    return None;
                }
                island
                    .neighbours()
                    .into_iter()
                    .find(|coast| {
                        fixed.map.get(coast) == Some(&Terrain::Clear)
                            && !demo.enemies.values().any(|enemy| enemy.position == *coast)
                    })
                    .map(|coast| (*island, coast))
            })
            .unwrap();
        let mut volatile = demo.status.getref_volatile_states().clone();
        volatile.position = coast;
        let mut hard = demo.status.getref_hard_states().clone();
        hard.hull = 1;
        hard.ship_los.clear();
        hard.target_island = Some(island);
        demo.status = AceStatus::new(volatile, hard, fixed);

        demo.step_round().unwrap();

        assert_eq!(demo.last_behavior, Some(AceBehaviour::Survivor));
        assert_eq!(demo.status.getref_hard_states().hull, 2);
        assert!(
            demo.last_action
                .as_ref()
                .is_some_and(|feedback| { matches!(feedback.action, Some(Action::Moor { .. })) })
        );
    }

    #[test]
    fn survivor_flees_from_a_ship_one_cell_outside_bombard_range() {
        let mut demo = demo();
        let mut fixed = demo.status.getref_fixed_states().clone();
        let bombard_range = fixed.params.bombard_range;
        let flee_range = bombard_range.saturating_add(1);
        fixed.params = fixed.params.with_vision_range(flee_range + 2);
        let volatile = demo.status.getref_volatile_states().clone();
        let enemy_position = fixed
            .map
            .iter()
            .filter(|(_, terrain)| **terrain == Terrain::Clear)
            .map(|(cell, _)| *cell)
            .find(|cell| volatile.position.distance(*cell) == flee_range)
            .expect("map should have clear water one cell outside bombard range");
        let ship = ShipId(1);
        demo.enemies.insert(
            ship,
            EnemyShip {
                position: enemy_position,
                hull: ENEMY_STARTING_HULL,
                moves_randomly: false,
            },
        );
        let mut hard = demo.status.getref_hard_states().clone();
        hard.hull = 1;
        hard.enemy_hulls.insert(ship, ENEMY_STARTING_HULL);
        hard.ship_los.insert(ship, enemy_position);
        demo.status = AceStatus::new(volatile, hard, fixed);

        let (_, _, description) = demo.survive();

        assert!(
            description.starts_with("low on hull; fled from a ship within bombard range + 1")
                || description == "low on hull, but no safe escape step is available"
        );
    }

    #[test]
    fn survivor_does_not_flee_from_a_visible_ship_beyond_bombard_threat_range() {
        let mut demo = demo();
        let mut fixed = demo.status.getref_fixed_states().clone();
        let flee_range = fixed.params.bombard_range.saturating_add(1);
        fixed.params = fixed.params.with_vision_range(flee_range + 2);
        let volatile = demo.status.getref_volatile_states().clone();
        let enemy_position = fixed
            .map
            .iter()
            .filter(|(_, terrain)| **terrain == Terrain::Clear)
            .map(|(cell, _)| *cell)
            .find(|cell| {
                let distance = volatile.position.distance(*cell);
                distance > flee_range && distance <= fixed.params.vision_range
            })
            .expect("map should have visible clear water beyond bombard threat range");
        let ship = ShipId(1);
        demo.enemies.insert(
            ship,
            EnemyShip {
                position: enemy_position,
                hull: ENEMY_STARTING_HULL,
                moves_randomly: false,
            },
        );
        let mut hard = demo.status.getref_hard_states().clone();
        hard.hull = 1;
        hard.enemy_hulls.insert(ship, ENEMY_STARTING_HULL);
        hard.ship_los.insert(ship, enemy_position);
        demo.status = AceStatus::new(volatile, hard, fixed);

        let (_, _, description) = demo.survive();

        assert!(!description.contains("fled from a ship"));
        assert_ne!(
            description,
            "low on hull, but no safe escape step is available"
        );
    }

    #[test]
    fn survivor_skips_islands_whose_berths_are_inside_enemy_bombard_range() {
        let mut demo = demo();
        let fixed = demo.status.getref_fixed_states().clone();
        let volatile = demo.status.getref_volatile_states().clone();
        let nearest_island = demo.closest_island(false).unwrap();
        let unsafe_coasts = nearest_island
            .neighbours()
            .into_iter()
            .filter(|cell| fixed.map.get(cell) == Some(&Terrain::Clear))
            .collect::<Vec<_>>();
        let bombard_range = fixed.params.bombard_range;
        let enemy_position = fixed
            .map
            .iter()
            .filter(|(_, terrain)| **terrain == Terrain::Clear)
            .map(|(cell, _)| *cell)
            .find(|enemy| {
                *enemy != volatile.position
                    && !unsafe_coasts.is_empty()
                    && unsafe_coasts
                        .iter()
                        .all(|coast| enemy.distance(*coast) <= bombard_range)
                    && fixed.map.iter().any(|(island, terrain)| {
                        *island != nearest_island
                            && matches!(terrain, Terrain::Island(_))
                            && island.neighbours().into_iter().any(|coast| {
                                fixed.map.get(&coast) == Some(&Terrain::Clear)
                                    && enemy.distance(coast) > bombard_range
                                    && pathfind(
                                        &fixed.map,
                                        volatile.round,
                                        fixed.weather_seed,
                                        volatile.position,
                                        coast,
                                    )
                                    .is_some()
                            })
                    })
            })
            .expect("map should have an unsafe nearest island and a safe alternative");

        let ship = ShipId(1);
        demo.enemies.insert(
            ship,
            EnemyShip {
                position: enemy_position,
                hull: ENEMY_STARTING_HULL,
                moves_randomly: false,
            },
        );
        let mut hard = demo.status.getref_hard_states().clone();
        hard.hull = 1;
        hard.enemy_hulls.insert(ship, ENEMY_STARTING_HULL);
        hard.ship_los.clear();
        demo.status = AceStatus::new(volatile, hard, fixed);

        demo.survive();

        let chosen_island = demo.status.getref_hard_states().target_island.unwrap();
        assert_ne!(chosen_island, nearest_island);
        let chosen_coast = demo
            .safe_healing_coast(chosen_island, demo.status.getref_volatile_states().position)
            .unwrap();
        assert!(chosen_coast.distance(enemy_position) > bombard_range);
    }
}
