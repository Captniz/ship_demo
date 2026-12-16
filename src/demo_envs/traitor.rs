use std::{
    collections::{HashMap, HashSet},
    io,
};

use geometry::{Cell, Terrain};
use messages::messages::info_types::Action;
use shared::{IslandId, Round, ShipId};

use super::{ActionFeedback, Demo, colorize, position_text, ship_symbol};
use crate::{
    ship_behaviours::pathfind::pathfind,
    ship_btrees::{
        camper::{FixedStates, VolatileStates},
        traitor::{AllianceStatus, HardStates, TraitorBehaviour, TraitorStatus, gen_traitor},
    },
};

const TRAITOR_HULL: u32 = 2;
const ENEMY_HULL: u32 = 2;
const MAX_STATE_ONLY_REEVALUATIONS: usize = 16;

#[derive(Clone, Copy)]
enum AllianceResponse {
    Accept,
    Refuse,
}

enum EnemyMovement {
    Stationary,
    IslandRoam {
        target: Option<Cell>,
        visited: HashSet<IslandId>,
    },
}

struct EnemyShip {
    position: Cell,
    hull: u32,
    response: AllianceResponse,
    movement: EnemyMovement,
}

struct TraitorDemo<B> {
    brain: B,
    status: TraitorStatus,
    enemies: HashMap<ShipId, EnemyShip>,
    last_behavior: Option<TraitorBehaviour>,
    last_action: Option<ActionFeedback>,
    last_action_round: Option<Round>,
    notice: String,
}

pub(super) fn new_traitor_demo() -> io::Result<impl Demo> {
    let fixed = FixedStates::default();
    let preferred_start = Cell { q: 11, r: 0 };
    let position = fixed
        .map
        .iter()
        .filter(|(_, terrain)| **terrain == Terrain::Clear)
        .map(|(cell, _)| *cell)
        .min_by_key(|cell| (cell.distance(preferred_start), *cell))
        .ok_or_else(|| io::Error::other("generated map has no clear starting cell"))?;
    let hard = HardStates {
        hull: TRAITOR_HULL,
        ..HardStates::default()
    };
    let status = TraitorStatus::new(VolatileStates { position, round: 0 }, hard, fixed);

    Ok(TraitorDemo {
        brain: gen_traitor(status.clone()),
        status,
        enemies: HashMap::new(),
        last_behavior: None,
        last_action: None,
        last_action_round: None,
        notice: "Press 1 for a stationary ship that refuses, or 2 for a roaming ship that accepts."
            .to_owned(),
    })
}

impl<B> Demo for TraitorDemo<B>
where
    B: FnMut(TraitorStatus) -> Option<Vec<TraitorBehaviour>> + 'static,
{
    fn render(&self) -> io::Result<()> {
        let volatile = self.status.getref_volatile_states();
        let hard = self.status.getref_hard_states();
        let fixed = self.status.getref_fixed_states();
        let mut overlays = HashMap::new();
        overlays.insert(volatile.position, '@');

        let mut enemies = self.enemies.iter().collect::<Vec<_>>();
        enemies.sort_by_key(|(ship, _)| **ship);
        for (ship, enemy) in enemies {
            overlays
                .entry(enemy.position)
                .or_insert_with(|| ship_symbol(*ship));
        }
        if let Some(target) = hard.target_island {
            overlays.entry(target).or_insert('T');
        }
        if let Some(target) = hard.target_position {
            let marker = if hard.alliance_status == AllianceStatus::Requested {
                '§'
            } else {
                '*'
            };
            overlays.entry(target).or_insert(marker);
        }
        if let Some(action) = &self.last_action {
            if action.from != volatile.position
                && matches!(action.action, Some(Action::Move { .. }))
            {
                overlays.entry(action.from).or_insert('>');
            }
            if let Some(target) = action.target {
                let marker = if matches!(action.action, Some(Action::ProposeAlliance { .. })) {
                    '§'
                } else {
                    '*'
                };
                overlays.entry(target).or_insert(marker);
            }
        }

        let target = hard
            .target_ship
            .map(|ship| format!("{ship:?}"))
            .unwrap_or_else(|| "none".to_owned());
        let behavior = self
            .last_behavior
            .map(|behavior| colorize(&behavior.to_string(), "1;35"))
            .unwrap_or_else(|| colorize("none", "2"));
        println!(
            "{} | {} @{} | hull {} | target {} | alliance {:?} | last behavior {}",
            colorize(&format!("Round {}", volatile.round), "1;36"),
            colorize("Traitor", "1;36"),
            position_text(volatile.position),
            hard.hull,
            target,
            hard.alliance_status,
            behavior
        );
        chart::generation::show_terrain_gen_with_overlay(&fixed.map, &fixed.params, &overlays);
        println!(
            "Legend: {} traitor, {} other ships, {} island target, {} ship target, {} previous move",
            colorize("@", "1;36"),
            colorize("A-Z", "1;31"),
            colorize("T", "1;30;43"),
            colorize("§", "1;37;45"),
            colorize(">", "1;35")
        );
        println!(
            "Special actions: {} summon stationary refuser | {} summon roaming accepter",
            colorize("1", "1;33"),
            colorize("2", "1;33")
        );
        if !self.enemies.is_empty() {
            let mut health = self
                .enemies
                .iter()
                .map(|(ship, enemy)| format!("{}: {} hull", ship_symbol(*ship), enemy.hull))
                .collect::<Vec<_>>();
            health.sort();
            println!("Enemy hull: {}", colorize(&health.join(" | "), "1;31"));
        }
        if let Some(action) = &self.last_action {
            let action_color = match action.action {
                Some(Action::Move { .. }) => "1;32",
                Some(Action::Bombard { .. }) => "1;31",
                Some(Action::ProposeAlliance { .. }) => "1;34",
                Some(Action::Hold) => "2",
                _ => "1;37",
            };
            println!(
                "{} (round {:?}): {} | {} | from {}, target {}",
                colorize("Last action", "1;36"),
                self.last_action_round,
                action.description,
                colorize(&format!("{:?}", action.action), action_color),
                position_text(action.from),
                action
                    .target
                    .map(position_text)
                    .unwrap_or_else(|| "-".to_owned())
            );
        } else {
            println!("{}", colorize("No action taken yet.", "2"));
        }
        if !self.notice.is_empty() {
            println!("{}", colorize(&self.notice, "1;33"));
        }
        Ok(())
    }

    fn step_round(&mut self) -> io::Result<()> {
        let round = self.status.getref_volatile_states().round;
        let mut action = None;
        let mut settled = false;

        for _ in 0..=MAX_STATE_ONLY_REEVALUATIONS {
            let evaluated = (self.brain)(self.status.clone())
                .ok_or_else(|| io::Error::other("traitor brain returned no behavior"))?;
            if evaluated.is_empty() {
                return Err(io::Error::other(
                    "traitor brain returned an empty behavior list",
                ));
            }
            self.last_behavior = evaluated.last().copied();
            let before = self.status.clone();
            for behavior in evaluated {
                if let Some(next_action) = self.execute(behavior) {
                    if action.replace(next_action).is_some() {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "traitor behaviors produced more than one action in a round",
                        ));
                    }
                }
            }

            if action.is_some() {
                settled = true;
                break;
            }
            if self.status == before {
                action = Some(Action::Hold);
                settled = true;
                break;
            }
        }
        if !settled {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "traitor tree exceeded the state-only behavior reevaluation limit",
            ));
        }

        let action = action.unwrap_or(Action::Hold);
        if let Some(feedback) = &mut self.last_action {
            feedback.action = Some(action);
        }
        self.last_action_round = Some(round);
        self.notice.clear();
        self.resolve_alliance_request();
        self.move_enemies(round);

        let mut volatile = self.status.getref_volatile_states().clone();
        volatile.round = volatile.round.saturating_add(1);
        let mut hard = self.status.getref_hard_states().clone();
        self.refresh_contacts(&volatile, &mut hard);
        self.status = TraitorStatus::new(volatile, hard, self.status.getref_fixed_states().clone());
        Ok(())
    }

    fn trigger_event(&mut self, event: u8) {
        let (response, movement) = match event {
            1 => (AllianceResponse::Refuse, EnemyMovement::Stationary),
            2 => (
                AllianceResponse::Accept,
                EnemyMovement::IslandRoam {
                    target: None,
                    visited: HashSet::new(),
                },
            ),
            _ => {
                self.notice = format!("Event {event} is not assigned in the traitor demo.");
                return;
            }
        };
        match self.spawn_enemy(response, movement) {
            Ok((ship, position)) => {
                self.notice = match event {
                    1 => format!(
                        "Event 1: spawned stationary {ship:?} at {}; it will refuse an alliance.",
                        position_text(position)
                    ),
                    _ => format!(
                        "Event 2: spawned roaming {ship:?} at {}; it will accept an alliance.",
                        position_text(position)
                    ),
                };
                let mut hard = self.status.getref_hard_states().clone();
                hard.enemy_hulls.insert(ship, ENEMY_HULL);
                self.status = TraitorStatus::new(
                    self.status.getref_volatile_states().clone(),
                    hard,
                    self.status.getref_fixed_states().clone(),
                );
                let volatile = self.status.getref_volatile_states().clone();
                let mut hard = self.status.getref_hard_states().clone();
                self.refresh_contacts(&volatile, &mut hard);
                self.status =
                    TraitorStatus::new(volatile, hard, self.status.getref_fixed_states().clone());
            }
            Err(message) => self.notice = format!("Event {event}: {message}"),
        }
    }

    fn switch_demo(&self) -> io::Result<Box<dyn Demo>> {
        Ok(Box::new(super::new_camper_demo()?))
    }
}

impl<B> TraitorDemo<B>
where
    B: FnMut(TraitorStatus) -> Option<Vec<TraitorBehaviour>>,
{
    fn execute(&mut self, behavior: TraitorBehaviour) -> Option<Action> {
        let mut volatile = self.status.getref_volatile_states().clone();
        let mut hard = self.status.getref_hard_states().clone();
        let fixed = self.status.getref_fixed_states().clone();
        let from = volatile.position;
        let mut target = None;
        let mut action = None;
        let description;

        match behavior {
            TraitorBehaviour::ChooseIsland => {
                if let Some(island) = hard.target_island
                    && let Some(Terrain::Island(id)) = fixed.map.get(&island)
                {
                    hard.visited_islands.insert(*id);
                }
                mark_islands_at_position(&fixed.map, volatile.position, &mut hard.visited_islands);
                let mut candidates = island_candidates(&fixed, &volatile, &hard);
                if candidates.is_empty() {
                    hard.visited_islands.clear();
                    candidates = island_candidates(&fixed, &volatile, &hard);
                }
                let selected = candidates
                    .into_iter()
                    .min_by_key(|(distance, island, id)| (*distance, *island, *id))
                    .map(|(_, island, id)| {
                        hard.visited_islands.insert(id);
                        island
                    });
                hard.target_island = selected;
                target = selected;
                description = selected.map_or_else(
                    || "no reachable island to visit".to_owned(),
                    |island| format!("selected island at {}", position_text(island)),
                );
            }
            TraitorBehaviour::AcquireTarget => {
                if let Some((ship, position)) = hard
                    .ship_los
                    .iter()
                    .filter(|(ship, _)| **ship != fixed.ship && !hard.refused_ships.contains(ship))
                    .min_by_key(|(ship, position)| (volatile.position.distance(**position), **ship))
                    .map(|(ship, position)| (*ship, *position))
                {
                    hard.target_ship = Some(ship);
                    hard.target_position = Some(position);
                    hard.alliance_status = AllianceStatus::None;
                    target = Some(position);
                    description = format!("contacted {ship:?}; preparing an alliance request");
                } else {
                    description = "no uncontacted ship is visible".to_owned();
                }
            }
            TraitorBehaviour::RequestAlliance => {
                if let Some(ship) = hard.target_ship {
                    hard.alliance_status = AllianceStatus::Requested;
                    target = hard.target_position;
                    action = Some(Action::ProposeAlliance { to: ship });
                    description = format!("proposed an alliance to {ship:?}");
                } else {
                    description = "cannot request an alliance without a target".to_owned();
                }
            }
            TraitorBehaviour::WaitForAllianceResponse => {
                action = Some(Action::Hold);
                target = hard.target_position;
                description = "waiting for the alliance response".to_owned();
            }
            TraitorBehaviour::ResumeRoaming => {
                if let Some(ship) = hard.target_ship {
                    hard.refused_ships.insert(ship);
                    if let Some(position) = hard.ship_los.get(&ship) {
                        hard.refused_positions.insert(ship, *position);
                    }
                }
                hard.target_ship = None;
                hard.target_position = None;
                hard.alliance_status = AllianceStatus::None;
                description = "alliance refused; resuming island roaming".to_owned();
            }
            TraitorBehaviour::ForgetTarget => {
                hard.target_ship = None;
                hard.target_position = None;
                hard.alliance_status = AllianceStatus::None;
                description = "target is no longer available; resuming roaming".to_owned();
            }
            TraitorBehaviour::MoveBetweenIslands => {
                let coast = hard
                    .target_island
                    .and_then(|island| target_coast(&fixed.map, island, volatile.position));
                if let Some(next) =
                    coast.and_then(|coast| safe_route_step(&fixed, &volatile, &hard, coast))
                {
                    volatile.position = next;
                    action = Some(Action::Move { to: next });
                    target = Some(next);
                    description = format!("sailed toward an island to {}", position_text(next));
                } else {
                    action = Some(Action::Hold);
                    description = "no safe clear-water route to the selected island".to_owned();
                }
            }
            TraitorBehaviour::FleeRefusedShip => {
                if let Some(next) = flee_step(&fixed, &volatile, &hard) {
                    volatile.position = next;
                    action = Some(Action::Move { to: next });
                    target = Some(next);
                    description = format!(
                        "kept clear of refused ships by fleeing to {}",
                        position_text(next)
                    );
                } else {
                    action = Some(Action::Hold);
                    description = "no clear-water escape step is available".to_owned();
                }
            }
            TraitorBehaviour::ApproachAcceptedShip => {
                let enemy = hard
                    .target_ship
                    .and_then(|ship| self.enemies.get(&ship).map(|enemy| enemy.position))
                    .or(hard.target_position);
                if let Some(enemy) = enemy {
                    if let Some(next) = approach_step(&fixed, &volatile, &hard, enemy) {
                        volatile.position = next;
                        action = Some(Action::Move { to: next });
                        target = Some(next);
                        description =
                            format!("approached the accepted ally to {}", position_text(next));
                    } else {
                        action = Some(Action::Hold);
                        description = "no route into bombard range".to_owned();
                    }
                } else {
                    action = Some(Action::Hold);
                    description = "no target position is known".to_owned();
                }
            }
            TraitorBehaviour::BombardAcceptedShip => {
                if let Some((ship, position)) = hard
                    .target_ship
                    .and_then(|ship| self.enemies.get(&ship).map(|enemy| (ship, enemy.position)))
                    .filter(|(_, position)| {
                        volatile.position.distance(*position) <= fixed.params.bombard_range
                    })
                {
                    let enemy = self.enemies.get_mut(&ship).expect("target was just found");
                    enemy.hull = enemy.hull.saturating_sub(1);
                    let hull = enemy.hull;
                    hard.enemy_hulls.insert(ship, hull);
                    target = Some(position);
                    action = Some(Action::Bombard { target: ship });
                    if hull == 0 {
                        self.enemies.remove(&ship);
                        hard.enemy_hulls.remove(&ship);
                        hard.ship_los.remove(&ship);
                        hard.target_ship = None;
                        hard.target_position = None;
                        hard.alliance_status = AllianceStatus::None;
                        description = format!("bombarded and sank accepted ship {ship:?}");
                    } else {
                        description =
                            format!("bombarded accepted ship {ship:?}; {hull} hull remaining");
                    }
                } else if let Some(position) = hard.target_position {
                    if let Some(next) = approach_step(&fixed, &volatile, &hard, position) {
                        volatile.position = next;
                        target = Some(next);
                        action = Some(Action::Move { to: next });
                        description =
                            format!("closed on accepted target to {}", position_text(next));
                    } else {
                        action = Some(Action::Hold);
                        description =
                            "accepted target is out of range; no approach is available".to_owned();
                    }
                } else {
                    action = Some(Action::Hold);
                    description = "accepted target is no longer present".to_owned();
                }
            }
        }

        self.status = TraitorStatus::new(volatile, hard, fixed);
        self.last_action = Some(ActionFeedback {
            action,
            from,
            target,
            description,
        });
        action
    }

    fn spawn_enemy(
        &mut self,
        response: AllianceResponse,
        movement: EnemyMovement,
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
                    && volatile.position.distance(**cell) <= fixed.params.vision_range
                    && !occupied.contains(cell)
            })
            .map(|(cell, _)| *cell)
            .max_by_key(|cell| (volatile.position.distance(*cell), *cell))
            .ok_or_else(|| {
                "no unoccupied clear-water cell is within the traitor's vision".to_owned()
            })?;
        let mut fixed = fixed;
        let next_id = fixed
            .roster
            .iter()
            .map(|ship| ship.0)
            .max()
            .unwrap_or(fixed.ship.0)
            .checked_add(1)
            .ok_or_else(|| "no further ship IDs are available".to_owned())?;
        let ship = ShipId(next_id);
        fixed.roster.push(ship);
        self.enemies.insert(
            ship,
            EnemyShip {
                position,
                hull: ENEMY_HULL,
                response,
                movement,
            },
        );
        self.status = TraitorStatus::new(volatile, self.status.getref_hard_states().clone(), fixed);
        Ok((ship, position))
    }

    fn resolve_alliance_request(&mut self) {
        let hard = self.status.getref_hard_states().clone();
        let Some(ship) = hard.target_ship else {
            return;
        };
        if hard.alliance_status != AllianceStatus::Requested {
            return;
        }
        let Some(enemy) = self.enemies.get(&ship) else {
            return;
        };
        let response = enemy.response;
        let position = enemy.position;
        let mut hard = hard;
        match response {
            AllianceResponse::Accept => {
                hard.alliance_status = AllianceStatus::Accepted;
                self.notice = format!("{ship:?} accepted the alliance.");
            }
            AllianceResponse::Refuse => {
                hard.alliance_status = AllianceStatus::Refused;
                hard.refused_ships.insert(ship);
                hard.refused_positions.insert(ship, position);
                self.notice = format!("{ship:?} refused the alliance.");
            }
        }
        self.status = TraitorStatus::new(
            self.status.getref_volatile_states().clone(),
            hard,
            self.status.getref_fixed_states().clone(),
        );
    }

    fn move_enemies(&mut self, round: Round) {
        let fixed = self.status.getref_fixed_states().clone();
        let traitor_position = self.status.getref_volatile_states().position;
        let mut ships = self.enemies.keys().copied().collect::<Vec<_>>();
        ships.sort();
        for ship in ships {
            let occupied = self
                .enemies
                .iter()
                .filter(|(other, _)| **other != ship)
                .map(|(_, enemy)| enemy.position)
                .chain(std::iter::once(traitor_position))
                .collect::<HashSet<_>>();
            let Some(enemy) = self.enemies.get_mut(&ship) else {
                continue;
            };
            let EnemyMovement::IslandRoam { target, visited } = &mut enemy.movement else {
                continue;
            };
            if target.is_some_and(|cell| cell == enemy.position) {
                *target = None;
            }
            if target.is_none() {
                let mut islands = fixed
                    .map
                    .iter()
                    .filter_map(|(cell, terrain)| match terrain {
                        Terrain::Island(id) if !visited.contains(id) => {
                            clear_coast(&fixed.map, *cell).map(|coast| (*id, *cell, coast))
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                if islands.is_empty() {
                    visited.clear();
                    islands = fixed
                        .map
                        .iter()
                        .filter_map(|(cell, terrain)| match terrain {
                            Terrain::Island(id) => {
                                clear_coast(&fixed.map, *cell).map(|coast| (*id, *cell, coast))
                            }
                            _ => None,
                        })
                        .collect();
                }
                *target = islands
                    .into_iter()
                    .min_by_key(|(_, island, coast)| (enemy.position.distance(*coast), *island))
                    .map(|(id, _, coast)| {
                        visited.insert(id);
                        coast
                    });
            }
            if let Some(destination) = *target
                && let Some(next) =
                    enemy_next_step(&fixed, round, enemy.position, destination, &occupied)
            {
                enemy.position = next;
            }
        }
    }

    fn refresh_contacts(&self, volatile: &VolatileStates, hard: &mut HardStates) {
        let fixed = self.status.getref_fixed_states();
        hard.ship_los = self
            .enemies
            .iter()
            .filter(|(_, enemy)| {
                volatile.position.distance(enemy.position) <= fixed.params.vision_range
            })
            .map(|(ship, enemy)| (*ship, enemy.position))
            .collect();
        hard.enemy_hulls = self
            .enemies
            .iter()
            .map(|(ship, enemy)| (*ship, enemy.hull))
            .collect();
        hard.refused_positions
            .retain(|ship, _| self.enemies.contains_key(ship));
        for ship in hard.refused_ships.iter().copied() {
            if let Some(enemy) = self.enemies.get(&ship) {
                hard.refused_positions.insert(ship, enemy.position);
            }
        }
        if let Some(ship) = hard.target_ship {
            if let Some(enemy) = self.enemies.get(&ship) {
                hard.target_position = Some(enemy.position);
            } else {
                hard.target_position = None;
            }
        }
    }
}

fn target_coast(map: &HashMap<Cell, Terrain>, island: Cell, position: Cell) -> Option<Cell> {
    island
        .neighbours()
        .into_iter()
        .filter(|cell| *cell != position && map.get(cell) == Some(&Terrain::Clear))
        .min_by_key(|cell| (position.distance(*cell), *cell))
}

fn mark_islands_at_position(
    map: &HashMap<Cell, Terrain>,
    position: Cell,
    visited: &mut HashSet<IslandId>,
) {
    for cell in position.neighbours() {
        if let Some(Terrain::Island(id)) = map.get(&cell) {
            visited.insert(*id);
        }
    }
}

fn clear_coast(map: &HashMap<Cell, Terrain>, island: Cell) -> Option<Cell> {
    island
        .neighbours()
        .into_iter()
        .filter(|cell| map.get(cell) == Some(&Terrain::Clear))
        .min()
}

fn island_candidates(
    fixed: &FixedStates,
    volatile: &VolatileStates,
    hard: &HardStates,
) -> Vec<(u32, Cell, IslandId)> {
    fixed
        .map
        .iter()
        .filter_map(|(cell, terrain)| {
            let Terrain::Island(id) = terrain else {
                return None;
            };
            if hard.visited_islands.contains(id) {
                return None;
            }
            let coast = target_coast(&fixed.map, *cell, volatile.position)?;
            let reachable = volatile.position == coast
                || pathfind(
                    &fixed.map,
                    volatile.round,
                    fixed.weather_seed,
                    volatile.position,
                    coast,
                )
                .is_some();
            reachable.then_some((volatile.position.distance(coast), *cell, *id))
        })
        .collect()
}

fn safe_route_step(
    fixed: &FixedStates,
    volatile: &VolatileStates,
    hard: &HardStates,
    target: Cell,
) -> Option<Cell> {
    let occupied = hard
        .ship_los
        .values()
        .copied()
        .chain(hard.refused_positions.values().copied())
        .collect::<HashSet<_>>();
    let enemies = hard.refused_positions.values().copied().collect::<Vec<_>>();
    let is_safe = |cell: Cell| {
        enemies
            .iter()
            .all(|enemy| cell.distance(*enemy) > fixed.params.bombard_range)
    };
    if let Some(next) = pathfind(
        &fixed.map,
        volatile.round,
        fixed.weather_seed,
        volatile.position,
        target,
    ) && !occupied.contains(&next)
        && is_safe(next)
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
                && is_safe(*cell)
                && pathfind(
                    &fixed.map,
                    volatile.round,
                    fixed.weather_seed,
                    volatile.position,
                    *cell,
                ) == Some(*cell)
                && (*cell == target
                    || pathfind(
                        &fixed.map,
                        volatile.round.saturating_add(1),
                        fixed.weather_seed,
                        *cell,
                        target,
                    )
                    .is_some())
        })
        .min_by_key(|cell| (cell.distance(target), *cell))
}

fn flee_step(fixed: &FixedStates, volatile: &VolatileStates, hard: &HardStates) -> Option<Cell> {
    let enemies = hard.refused_positions.values().copied().collect::<Vec<_>>();
    if enemies.is_empty() {
        return None;
    }
    let occupied = hard
        .ship_los
        .values()
        .copied()
        .chain(enemies.iter().copied())
        .collect::<HashSet<_>>();
    let current_distance = enemies
        .iter()
        .map(|enemy| volatile.position.distance(*enemy))
        .min()
        .unwrap_or_default();
    let reachable = volatile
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
        .collect::<Vec<_>>();
    reachable
        .iter()
        .copied()
        .filter(|cell| {
            enemies
                .iter()
                .all(|enemy| cell.distance(*enemy) > fixed.params.bombard_range)
        })
        .max_by_key(|cell| {
            (
                enemies
                    .iter()
                    .map(|enemy| cell.distance(*enemy))
                    .min()
                    .unwrap_or_default(),
                *cell,
            )
        })
        .or_else(|| {
            reachable
                .into_iter()
                .filter(|cell| {
                    enemies
                        .iter()
                        .map(|enemy| cell.distance(*enemy))
                        .min()
                        .is_some_and(|distance| distance > current_distance)
                })
                .max_by_key(|cell| {
                    (
                        enemies
                            .iter()
                            .map(|enemy| cell.distance(*enemy))
                            .min()
                            .unwrap_or_default(),
                        *cell,
                    )
                })
        })
}

fn approach_step(
    fixed: &FixedStates,
    volatile: &VolatileStates,
    hard: &HardStates,
    target: Cell,
) -> Option<Cell> {
    let occupied = hard.ship_los.values().copied().collect::<HashSet<_>>();
    fixed
        .map
        .iter()
        .filter(|(cell, terrain)| {
            **terrain == Terrain::Clear
                && **cell != target
                && !occupied.contains(cell)
                && cell.distance(target) <= fixed.params.bombard_range
        })
        .filter_map(|(cell, _)| {
            pathfind(
                &fixed.map,
                volatile.round,
                fixed.weather_seed,
                volatile.position,
                *cell,
            )
            .map(|next| (*cell, next))
        })
        .min_by_key(|(cell, next)| {
            (
                cell.distance(target),
                volatile.position.distance(*cell),
                *next,
            )
        })
        .map(|(_, next)| next)
}

fn enemy_next_step(
    fixed: &FixedStates,
    round: Round,
    position: Cell,
    target: Cell,
    occupied: &HashSet<Cell>,
) -> Option<Cell> {
    if let Some(next) = pathfind(&fixed.map, round, fixed.weather_seed, position, target)
        && !occupied.contains(&next)
    {
        return Some(next);
    }
    position
        .neighbours()
        .into_iter()
        .filter(|cell| {
            fixed.map.get(cell) == Some(&Terrain::Clear)
                && !occupied.contains(cell)
                && pathfind(&fixed.map, round, fixed.weather_seed, position, *cell) == Some(*cell)
                && (*cell == target
                    || pathfind(&fixed.map, round, fixed.weather_seed, *cell, target).is_some())
        })
        .min_by_key(|cell| (cell.distance(target), *cell))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use geometry::{Cell, Terrain};
    use messages::messages::info_types::Action;
    use shared::{IslandId, Params, ShipId};

    use crate::demo_envs::Demo;
    use crate::ship_btrees::camper::{FixedStates, VolatileStates};
    use crate::ship_btrees::traitor::{
        AllianceStatus, HardStates, TraitorBehaviour, TraitorStatus, gen_traitor,
    };

    use super::{
        AllianceResponse, ENEMY_HULL, EnemyMovement, EnemyShip, TRAITOR_HULL, TraitorDemo,
    };

    fn test_demo(
        params: Params,
    ) -> TraitorDemo<impl FnMut(TraitorStatus) -> Option<Vec<TraitorBehaviour>>> {
        let start = Cell { q: 0, r: 0 };
        let islands = [
            (Cell { q: 2, r: 0 }, IslandId(0)),
            (Cell { q: -2, r: 0 }, IslandId(1)),
            (Cell { q: 0, r: 2 }, IslandId(2)),
            (Cell { q: 0, r: -2 }, IslandId(3)),
        ];
        let mut map = start
            .disc(6)
            .map(|cell| (cell, Terrain::Clear))
            .collect::<HashMap<_, _>>();
        for (cell, id) in islands {
            map.insert(cell, Terrain::Island(id));
        }
        let status = TraitorStatus::new(
            VolatileStates {
                position: start,
                round: 0,
            },
            HardStates {
                hull: TRAITOR_HULL,
                ..HardStates::default()
            },
            FixedStates {
                ship: ShipId(0),
                roster: vec![ShipId(0)],
                params,
                map,
                weather_seed: 42,
            },
        );
        TraitorDemo {
            brain: gen_traitor(status.clone()),
            status,
            enemies: HashMap::new(),
            last_behavior: None,
            last_action: None,
            last_action_round: None,
            notice: String::new(),
        }
    }

    #[test]
    fn traitor_roams_between_islands_before_contact() {
        let mut demo = test_demo(Params::default());
        let start = demo.status.getref_volatile_states().position;

        demo.step_round().unwrap();

        assert!(demo.status.getref_hard_states().target_island.is_some());
        assert_ne!(demo.status.getref_volatile_states().position, start);
        assert_eq!(
            demo.last_behavior,
            Some(TraitorBehaviour::MoveBetweenIslands)
        );
    }

    #[test]
    fn traitor_leaves_the_coast_instead_of_selecting_an_adjacent_island() {
        let mut demo = test_demo(Params::default());
        let island = Cell { q: 2, r: 0 };
        let coast = Cell { q: 1, r: 0 };
        let mut hard = demo.status.getref_hard_states().clone();
        hard.target_island = Some(island);
        demo.status = TraitorStatus::new(
            VolatileStates {
                position: coast,
                round: 0,
            },
            hard,
            demo.status.getref_fixed_states().clone(),
        );

        demo.step_round().unwrap();

        assert_ne!(demo.status.getref_hard_states().target_island, Some(island));
        assert_ne!(demo.status.getref_volatile_states().position, coast);
    }

    #[test]
    fn event_one_refuses_and_the_traitor_remembers_the_ship() {
        let params = Params::default().with_vision_range(3).with_bombard_range(2);
        let mut demo = test_demo(params);
        demo.trigger_event(1);
        let enemy = *demo.enemies.keys().next().unwrap();

        demo.step_round().unwrap();

        assert_eq!(
            demo.status.getref_hard_states().alliance_status,
            AllianceStatus::Refused
        );
        assert!(
            demo.status
                .getref_hard_states()
                .refused_ships
                .contains(&enemy)
        );
        assert_eq!(demo.last_behavior, Some(TraitorBehaviour::RequestAlliance));
        assert!(matches!(
            demo.last_action.as_ref().and_then(|feedback| feedback.action),
            Some(Action::ProposeAlliance { to }) if to == enemy
        ));
    }

    #[test]
    fn keeps_a_refused_ship_outside_bombard_range() {
        let params = Params::default().with_bombard_range(2);
        let mut demo = test_demo(params);
        let enemy = ShipId(1);
        let position = Cell { q: 1, r: 0 };
        demo.enemies.insert(
            enemy,
            EnemyShip {
                position,
                hull: ENEMY_HULL,
                response: AllianceResponse::Refuse,
                movement: EnemyMovement::Stationary,
            },
        );
        let mut fixed = demo.status.getref_fixed_states().clone();
        fixed.roster.push(enemy);
        let mut hard = demo.status.getref_hard_states().clone();
        hard.ship_los.insert(enemy, position);
        hard.enemy_hulls.insert(enemy, ENEMY_HULL);
        hard.refused_ships.insert(enemy);
        hard.refused_positions.insert(enemy, position);
        demo.status = TraitorStatus::new(demo.status.getref_volatile_states().clone(), hard, fixed);

        for _ in 0..4 {
            if demo
                .status
                .getref_volatile_states()
                .position
                .distance(position)
                > 2
            {
                break;
            }
            demo.step_round().unwrap();
        }

        assert!(
            demo.status
                .getref_volatile_states()
                .position
                .distance(position)
                > 2
        );
    }

    #[test]
    fn event_two_accepts_and_the_traitor_attacks_after_approaching() {
        let params = Params::default().with_vision_range(3).with_bombard_range(2);
        let mut demo = test_demo(params);
        demo.trigger_event(2);
        let enemy = *demo.enemies.keys().next().unwrap();

        demo.step_round().unwrap();
        assert_eq!(
            demo.status.getref_hard_states().alliance_status,
            AllianceStatus::Accepted
        );

        demo.step_round().unwrap();
        assert_eq!(demo.status.getref_hard_states().target_ship, Some(enemy));
        assert!(matches!(
            demo.last_behavior,
            Some(TraitorBehaviour::ApproachAcceptedShip)
                | Some(TraitorBehaviour::BombardAcceptedShip)
        ));
    }

    #[test]
    fn accepted_ship_is_sunk_after_two_bombards() {
        let mut demo = test_demo(Params::default());
        let enemy = ShipId(1);
        let position = Cell { q: 1, r: 0 };
        demo.enemies.insert(
            enemy,
            EnemyShip {
                position,
                hull: 2,
                response: AllianceResponse::Accept,
                movement: EnemyMovement::Stationary,
            },
        );
        let mut fixed = demo.status.getref_fixed_states().clone();
        fixed.roster.push(enemy);
        let mut hard = demo.status.getref_hard_states().clone();
        hard.ship_los.insert(enemy, position);
        hard.enemy_hulls.insert(enemy, 2);
        hard.target_ship = Some(enemy);
        hard.target_position = Some(position);
        hard.alliance_status = AllianceStatus::Accepted;
        demo.status = TraitorStatus::new(demo.status.getref_volatile_states().clone(), hard, fixed);

        assert_eq!(
            demo.execute(TraitorBehaviour::BombardAcceptedShip),
            Some(Action::Bombard { target: enemy })
        );
        assert_eq!(demo.enemies.get(&enemy).unwrap().hull, 1);
        assert_eq!(
            demo.execute(TraitorBehaviour::BombardAcceptedShip),
            Some(Action::Bombard { target: enemy })
        );
        assert!(!demo.enemies.contains_key(&enemy));
        assert_eq!(demo.status.getref_hard_states().target_ship, None);
    }
}
