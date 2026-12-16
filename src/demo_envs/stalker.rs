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
        stalker::{HardStates, StalkerBehaviour, StalkerStatus, gen_stalker},
    },
};

const STALKER_HULL: u32 = 2;
const ENEMY_HULL: u32 = 2;
const MAX_STATE_ONLY_REEVALUATIONS: usize = 16;

#[derive(Clone)]
enum EnemyMovement {
    VisitEveryIsland {
        visited: HashSet<IslandId>,
        target: Option<Cell>,
    },
    Random {
        target: Option<Cell>,
    },
}

struct EnemyShip {
    position: Cell,
    hull: u32,
    movement: EnemyMovement,
    visited_islands: HashSet<IslandId>,
}

struct StalkerDemo<B> {
    brain: B,
    status: StalkerStatus,
    enemies: HashMap<ShipId, EnemyShip>,
    last_behavior: Option<StalkerBehaviour>,
    last_action: Option<ActionFeedback>,
    last_action_round: Option<Round>,
    notice: String,
}

pub(super) fn new_stalker_demo() -> io::Result<impl Demo> {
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
        hull: STALKER_HULL,
        ..HardStates::default()
    };
    let status = StalkerStatus::new(VolatileStates { position, round: 0 }, hard, fixed);

    Ok(StalkerDemo {
        brain: gen_stalker(status.clone()),
        status,
        enemies: HashMap::new(),
        last_behavior: None,
        last_action: None,
        last_action_round: None,
        notice:
            "Press 1 to spawn an island-route ship, 2 for a random ship, or 3 for a weaker ship."
                .to_owned(),
    })
}

impl<B> Demo for StalkerDemo<B>
where
    B: FnMut(StalkerStatus) -> Option<Vec<StalkerBehaviour>> + 'static,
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
            overlays.entry(target).or_insert('*');
        }
        if let Some(action) = &self.last_action {
            if action.from != volatile.position
                && matches!(action.action, Some(Action::Move { .. }))
            {
                overlays.entry(action.from).or_insert('>');
            }
            if let Some(target) = action.target {
                overlays.entry(target).or_insert('*');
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
            "{} | {} @{} | hull {} | target {} | last behavior {}",
            colorize(&format!("Round {}", volatile.round), "1;36"),
            colorize("Stalker", "1;36"),
            position_text(volatile.position),
            hard.hull,
            target,
            behavior
        );
        chart::generation::show_terrain_gen_with_overlay(&fixed.map, &fixed.params, &overlays);
        println!(
            "Legend: {} stalker, {} other ships, {} island target, {} enemy target, {} previous move",
            colorize("@", "1;36"),
            colorize("A-Z", "1;31"),
            colorize("T", "1;30;43"),
            colorize("*", "1;31"),
            colorize(">", "1;35")
        );
        println!(
            "Special actions: {} spawn island-route ship | {} spawn random-route ship | {} spawn weaker ship",
            colorize("1", "1;33"),
            colorize("2", "1;33"),
            colorize("3", "1;33")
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
                .ok_or_else(|| io::Error::other("stalker brain returned no behavior"))?;
            if evaluated.is_empty() {
                return Err(io::Error::other(
                    "stalker brain returned an empty behavior list",
                ));
            }
            self.last_behavior = evaluated.last().copied();
            let before = self.status.clone();
            for behavior in evaluated {
                if let Some(next_action) = self.execute(behavior) {
                    if action.replace(next_action).is_some() {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "stalker behaviors produced more than one action in a round",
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
                "stalker tree exceeded the state-only behavior reevaluation limit",
            ));
        }

        let action = action.unwrap_or(Action::Hold);
        if let Some(feedback) = &mut self.last_action {
            feedback.action = Some(action);
        }
        self.last_action_round = Some(round);
        self.move_enemies(round);

        let mut volatile = self.status.getref_volatile_states().clone();
        volatile.round = volatile.round.saturating_add(1);
        let mut hard = self.status.getref_hard_states().clone();
        self.refresh_contacts(&volatile, &mut hard);
        self.status = StalkerStatus::new(volatile, hard, self.status.getref_fixed_states().clone());
        self.notice.clear();
        Ok(())
    }

    fn trigger_event(&mut self, event: u8) {
        if !(1..=3).contains(&event) {
            self.notice = format!("Event {event} is not assigned in the stalker demo.");
            return;
        }

        let movement = if event == 1 {
            EnemyMovement::VisitEveryIsland {
                visited: HashSet::new(),
                target: None,
            }
        } else {
            EnemyMovement::Random { target: None }
        };
        let hull = if event == 3 {
            STALKER_HULL.saturating_sub(1)
        } else {
            ENEMY_HULL
        };
        match self.spawn_enemy(hull, movement) {
            Ok((ship, position)) => {
                self.notice = match event {
                    1 => format!(
                        "Event 1: spawned {ship:?} at {}; it will pathfind to every island.",
                        position_text(position)
                    ),
                    2 => format!(
                        "Event 2: spawned {ship:?} at {}; it will pathfind randomly.",
                        position_text(position)
                    ),
                    _ => format!(
                        "Event 3: spawned weaker {ship:?} at {} with {hull} hull.",
                        position_text(position)
                    ),
                };
                let mut hard = self.status.getref_hard_states().clone();
                hard.enemy_hulls.insert(ship, hull);
                hard.enemy_visited_islands.insert(ship, HashSet::new());
                self.status = StalkerStatus::new(
                    self.status.getref_volatile_states().clone(),
                    hard,
                    self.status.getref_fixed_states().clone(),
                );
                let volatile = self.status.getref_volatile_states().clone();
                let mut hard = self.status.getref_hard_states().clone();
                self.refresh_contacts(&volatile, &mut hard);
                self.status =
                    StalkerStatus::new(volatile, hard, self.status.getref_fixed_states().clone());
            }
            Err(message) => self.notice = format!("Event {event}: {message}"),
        }
    }

    fn switch_demo(&self) -> io::Result<Box<dyn Demo>> {
        Ok(Box::new(super::traitor::new_traitor_demo()?))
    }
}

impl<B> StalkerDemo<B>
where
    B: FnMut(StalkerStatus) -> Option<Vec<StalkerBehaviour>>,
{
    fn execute(&mut self, behavior: StalkerBehaviour) -> Option<Action> {
        let mut volatile = self.status.getref_volatile_states().clone();
        let mut hard = self.status.getref_hard_states().clone();
        let fixed = self.status.getref_fixed_states().clone();
        let from = volatile.position;
        let mut target = None;
        let mut action = None;
        let description;

        match behavior {
            StalkerBehaviour::ChooseIsland => {
                if let Some(island) = hard.target_island {
                    if let Some(Terrain::Island(id)) = fixed.map.get(&island) {
                        hard.visited_islands.insert(*id);
                    }
                }
                mark_islands_at_position(&fixed.map, volatile.position, &mut hard.visited_islands);
                let mut candidates = available_islands(&fixed, &volatile, &hard);
                if candidates.is_empty() {
                    hard.visited_islands.clear();
                    candidates = available_islands(&fixed, &volatile, &hard);
                }
                let index = random_index(
                    fixed.weather_seed,
                    volatile.round,
                    fixed.ship,
                    hard.visited_islands.len() as u64,
                    candidates.len(),
                );
                let selected = (!candidates.is_empty()).then(|| candidates[index].0);
                hard.target_island = selected;
                target = selected;
                description = selected.map_or_else(
                    || "no reachable island to visit".to_owned(),
                    |island| format!("selected island at {}", position_text(island)),
                );
            }
            StalkerBehaviour::AcquireTarget => {
                let selected = hard
                    .ship_los
                    .iter()
                    .filter(|(ship, _)| **ship != fixed.ship)
                    .min_by_key(|(ship, position)| (volatile.position.distance(**position), **ship))
                    .map(|(ship, position)| (*ship, *position));
                if let Some((ship, position)) = selected {
                    hard.target_ship = Some(ship);
                    hard.target_position = Some(position);
                    hard.stalking_started_round = Some(volatile.round);
                    hard.target_island = None;
                    target = Some(position);
                    description = format!("acquired target {ship:?}");
                } else {
                    description = "no enemy ship is visible".to_owned();
                }
            }
            StalkerBehaviour::ForgetTarget => {
                hard.target_ship = None;
                hard.target_position = None;
                hard.stalking_started_round = None;
                hard.target_island = None;
                description = "target is no longer available; resuming island search".to_owned();
            }
            StalkerBehaviour::MoveBetweenIslands => {
                let coast = hard
                    .target_island
                    .and_then(|island| target_coast(&fixed, &volatile, island));
                if let Some(next) = coast.and_then(|coast| {
                    pathfind(
                        &fixed.map,
                        volatile.round,
                        fixed.weather_seed,
                        volatile.position,
                        coast,
                    )
                }) {
                    volatile.position = next;
                    action = Some(Action::Move { to: next });
                    target = Some(next);
                    description = format!("sailed toward an island to {}", position_text(next));
                } else {
                    description = "no clear route to the selected island".to_owned();
                }
            }
            StalkerBehaviour::FollowTarget => {
                if let Some(enemy) = hard.target_position {
                    let desired_distance = fixed.params.bombard_range.saturating_add(2);
                    if let Some(next) =
                        follow_step(&fixed, &volatile, &hard, enemy, desired_distance)
                    {
                        volatile.position = next;
                        action = Some(Action::Move { to: next });
                        target = Some(next);
                        description = format!(
                            "shadowed target at distance {} (desired {})",
                            next.distance(enemy),
                            desired_distance
                        );
                    } else {
                        action = Some(Action::Hold);
                        description = "holding stalking distance".to_owned();
                    }
                } else {
                    action = Some(Action::Hold);
                    description = "holding; no target position is known".to_owned();
                }
            }
            StalkerBehaviour::ApproachIslands
            | StalkerBehaviour::ApproachRoam
            | StalkerBehaviour::ApproachHealth => {
                let target_ship = hard.target_ship;
                let enemy = target_ship
                    .and_then(|ship| self.enemies.get(&ship))
                    .map(|enemy| enemy.position)
                    .or(hard.target_position);
                if let Some(enemy) = enemy {
                    if let Some(next) = approach_step(&fixed, &volatile, &hard, enemy) {
                        volatile.position = next;
                        action = Some(Action::Move { to: next });
                        target = Some(next);
                        description =
                            format!("closed distance to target at {}", position_text(next));
                    } else {
                        action = Some(Action::Hold);
                        description = "no route into bombard range".to_owned();
                    }
                } else {
                    action = Some(Action::Hold);
                    description = "holding; no target position is known".to_owned();
                }
            }
            StalkerBehaviour::BombardIslands
            | StalkerBehaviour::BombardRoam
            | StalkerBehaviour::BombardHealth => {
                let selected = hard
                    .target_ship
                    .and_then(|ship| self.enemies.get(&ship).map(|enemy| (ship, enemy.position)));
                if let Some((ship, position)) = selected.filter(|(_, position)| {
                    volatile.position.distance(*position) <= fixed.params.bombard_range
                }) {
                    let enemy = self.enemies.get_mut(&ship).expect("target was just found");
                    enemy.hull = enemy.hull.saturating_sub(1);
                    let hull = enemy.hull;
                    hard.enemy_hulls.insert(ship, hull);
                    target = Some(position);
                    action = Some(Action::Bombard { target: ship });
                    if hull == 0 {
                        self.enemies.remove(&ship);
                        hard.enemy_hulls.remove(&ship);
                        hard.enemy_visited_islands.remove(&ship);
                        hard.ship_los.remove(&ship);
                        hard.target_ship = None;
                        hard.target_position = None;
                        hard.stalking_started_round = None;
                        description = format!("bombarded and sank {ship:?}; resuming the hunt");
                    } else {
                        description = format!("bombarded {ship:?}; {hull} hull remaining");
                    }
                } else if let Some(position) = selected.map(|(_, position)| position) {
                    if let Some(next) = approach_step(&fixed, &volatile, &hard, position) {
                        volatile.position = next;
                        target = Some(next);
                        action = Some(Action::Move { to: next });
                        description = format!("closed on target at {}", position_text(next));
                    } else {
                        action = Some(Action::Hold);
                        description =
                            "target moved out of range and no approach is available".to_owned();
                    }
                } else {
                    description = "target ship is no longer present".to_owned();
                }
            }
        }

        self.status = StalkerStatus::new(volatile, hard, fixed);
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
        hull: u32,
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
                "no unoccupied clear-water cell is within the stalker's vision".to_owned()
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
                hull,
                movement,
                visited_islands: HashSet::new(),
            },
        );
        self.status = StalkerStatus::new(volatile, self.status.getref_hard_states().clone(), fixed);
        Ok((ship, position))
    }

    fn move_enemies(&mut self, round: Round) {
        let fixed = self.status.getref_fixed_states().clone();
        let stalker_position = self.status.getref_volatile_states().position;
        let mut ships = self.enemies.keys().copied().collect::<Vec<_>>();
        ships.sort();
        for ship in ships {
            let occupied = self
                .enemies
                .iter()
                .filter(|(other, _)| **other != ship)
                .map(|(_, enemy)| enemy.position)
                .chain(std::iter::once(stalker_position))
                .collect::<HashSet<_>>();
            let Some(enemy) = self.enemies.get_mut(&ship) else {
                continue;
            };
            let target = match &mut enemy.movement {
                EnemyMovement::VisitEveryIsland { visited, target } => {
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
                                    Terrain::Island(id) => clear_coast(&fixed.map, *cell)
                                        .map(|coast| (*id, *cell, coast)),
                                    _ => None,
                                })
                                .collect();
                        }
                        *target = islands
                            .into_iter()
                            .min_by_key(|(_, island, coast)| {
                                (enemy.position.distance(*coast), *island)
                            })
                            .map(|(_, _, coast)| coast);
                    }
                    *target
                }
                EnemyMovement::Random { target } => {
                    if target.is_some_and(|cell| cell == enemy.position) {
                        *target = None;
                    }
                    if target.is_none() {
                        let mut cells = fixed
                            .map
                            .iter()
                            .filter(|(cell, terrain)| {
                                **terrain == Terrain::Clear
                                    && !occupied.contains(cell)
                                    && **cell != enemy.position
                            })
                            .map(|(cell, _)| *cell)
                            .collect::<Vec<_>>();
                        cells.sort();
                        let index = random_index(fixed.weather_seed, round, ship, 91, cells.len());
                        *target = cells.get(index).copied();
                    }
                    *target
                }
            };
            if let Some(target) = target
                && let Some(next) =
                    enemy_next_step(&fixed, round, enemy.position, target, &occupied)
            {
                enemy.position = next;
            }
            let reached_islands = islands_at_position(&fixed.map, enemy.position);
            enemy
                .visited_islands
                .extend(reached_islands.iter().copied());
            if let EnemyMovement::VisitEveryIsland { visited, .. } = &mut enemy.movement {
                visited.extend(reached_islands);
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
        hard.enemy_visited_islands = self
            .enemies
            .iter()
            .map(|(ship, enemy)| (*ship, enemy.visited_islands.clone()))
            .collect();
        if let Some(target_ship) = hard.target_ship {
            if let Some(enemy) = self.enemies.get(&target_ship) {
                hard.target_position = Some(enemy.position);
            } else {
                hard.target_position = None;
            }
        }
    }
}

fn target_coast(fixed: &FixedStates, volatile: &VolatileStates, island: Cell) -> Option<Cell> {
    island
        .neighbours()
        .into_iter()
        .filter(|cell| *cell != volatile.position && fixed.map.get(cell) == Some(&Terrain::Clear))
        .min_by_key(|cell| (volatile.position.distance(*cell), *cell))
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

fn available_islands(
    fixed: &FixedStates,
    volatile: &VolatileStates,
    hard: &HardStates,
) -> Vec<(Cell, IslandId)> {
    let occupied = hard.ship_los.values().copied().collect::<HashSet<_>>();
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
            let coast = target_coast(fixed, volatile, *cell)?;
            if occupied.contains(&coast) {
                return None;
            }
            let reachable = volatile.position == coast
                || pathfind(
                    &fixed.map,
                    volatile.round,
                    fixed.weather_seed,
                    volatile.position,
                    coast,
                )
                .is_some();
            reachable.then_some((*cell, *id))
        })
        .collect()
}

fn random_index(seed: u64, round: Round, ship: ShipId, salt: u64, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    let mut value = seed
        ^ (round as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (ship.0 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ salt;
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^= value >> 31;
    (value as usize) % len
}

fn follow_step(
    fixed: &FixedStates,
    volatile: &VolatileStates,
    hard: &HardStates,
    target: Cell,
    desired_distance: u32,
) -> Option<Cell> {
    let occupied = hard.ship_los.values().copied().collect::<HashSet<_>>();
    let current_error = volatile
        .position
        .distance(target)
        .abs_diff(desired_distance);
    volatile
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
            let error = distance.abs_diff(desired_distance);
            (error < current_error).then_some((error, distance, cell))
        })
        .min_by_key(|(error, distance, cell)| (*error, *distance, *cell))
        .map(|(_, _, cell)| cell)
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

fn islands_at_position(map: &HashMap<Cell, Terrain>, position: Cell) -> HashSet<IslandId> {
    position
        .neighbours()
        .into_iter()
        .filter_map(|cell| match map.get(&cell) {
            Some(Terrain::Island(id)) => Some(*id),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    use geometry::{Cell, Terrain};
    use messages::messages::info_types::Action;
    use shared::{IslandId, Params, ShipId};

    use super::{ENEMY_HULL, EnemyMovement, STALKER_HULL, StalkerDemo, follow_step};
    use crate::demo_envs::Demo;
    use crate::ship_behaviours::pathfind::pathfind;
    use crate::ship_btrees::camper::{FixedStates, VolatileStates};
    use crate::ship_btrees::stalker::{HardStates, StalkerBehaviour, StalkerStatus, gen_stalker};

    fn test_demo() -> StalkerDemo<impl FnMut(StalkerStatus) -> Option<Vec<StalkerBehaviour>>> {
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
        let status = StalkerStatus::new(
            VolatileStates {
                position: start,
                round: 0,
            },
            HardStates {
                hull: STALKER_HULL,
                ..HardStates::default()
            },
            FixedStates {
                ship: ShipId(0),
                roster: vec![ShipId(0)],
                params: Params::default(),
                map,
                weather_seed: 42,
            },
        );
        StalkerDemo {
            brain: gen_stalker(status.clone()),
            status,
            enemies: HashMap::new(),
            last_behavior: None,
            last_action: None,
            last_action_round: None,
            notice: String::new(),
        }
    }

    #[test]
    fn event_three_spawns_a_visible_weaker_enemy() {
        let mut demo = test_demo();
        demo.trigger_event(3);

        let enemy = *demo.enemies.keys().next().unwrap();
        let ship = demo.enemies.get(&enemy).unwrap();
        assert_eq!(ship.hull, STALKER_HULL - 1);
        assert!(
            demo.status
                .getref_hard_states()
                .ship_los
                .contains_key(&enemy)
        );
        assert!(demo.status.getref_fixed_states().roster.contains(&enemy));
    }

    #[test]
    fn weaker_target_is_bombarded_twice_and_removed() {
        let mut demo = test_demo();
        let enemy = ShipId(1);
        let position = Cell { q: 1, r: 0 };
        demo.enemies.insert(
            enemy,
            super::EnemyShip {
                position,
                hull: 2,
                movement: EnemyMovement::Random { target: None },
                visited_islands: HashSet::new(),
            },
        );
        let mut hard = demo.status.getref_hard_states().clone();
        hard.ship_los.insert(enemy, position);
        hard.enemy_hulls.insert(enemy, 2);
        hard.target_ship = Some(enemy);
        hard.target_position = Some(position);
        hard.stalking_started_round = Some(0);
        demo.status = StalkerStatus::new(
            demo.status.getref_volatile_states().clone(),
            hard,
            demo.status.getref_fixed_states().clone(),
        );

        assert_eq!(
            demo.execute(StalkerBehaviour::BombardHealth),
            Some(Action::Bombard { target: enemy })
        );
        assert_eq!(demo.enemies.get(&enemy).unwrap().hull, 1);
        assert_eq!(
            demo.execute(StalkerBehaviour::BombardHealth),
            Some(Action::Bombard { target: enemy })
        );
        assert!(!demo.enemies.contains_key(&enemy));
        assert_eq!(demo.status.getref_hard_states().target_ship, None);

        demo.step_round().unwrap();
        assert!(demo.status.getref_hard_states().target_island.is_some());
        assert_ne!(
            demo.status.getref_volatile_states().position,
            Cell { q: 0, r: 0 }
        );
    }

    #[test]
    fn visit_every_island_enemy_moves_on_clear_water() {
        let mut demo = test_demo();
        demo.trigger_event(1);
        let (ship, enemy) = demo
            .enemies
            .iter()
            .next()
            .map(|(id, e)| (*id, e.position))
            .unwrap();

        demo.move_enemies(0);

        let next = demo.enemies.get(&ship).unwrap().position;
        assert_ne!(enemy, next);
        assert_eq!(
            demo.status.getref_fixed_states().map.get(&next),
            Some(&Terrain::Clear)
        );
        assert_eq!(demo.enemies.get(&ship).unwrap().hull, ENEMY_HULL);
    }

    #[test]
    fn visit_every_island_enemy_advances_after_each_island() {
        let mut demo = test_demo();
        demo.trigger_event(1);
        for round in 0..100 {
            demo.move_enemies(round);
            if demo
                .enemies
                .values()
                .next()
                .is_some_and(|enemy| enemy.visited_islands.len() >= 2)
            {
                break;
            }
        }

        let enemy = demo.enemies.values().next().unwrap();
        assert!(enemy.visited_islands.len() >= 2);
        let EnemyMovement::VisitEveryIsland { visited, .. } = &enemy.movement else {
            panic!("event 1 should use island-visiting movement");
        };
        assert!(visited.len() >= 2);
    }

    #[test]
    fn stalker_roams_between_islands_until_it_finds_a_ship() {
        let mut demo = test_demo();
        let start = demo.status.getref_volatile_states().position;

        demo.step_round().unwrap();

        assert!(demo.status.getref_hard_states().target_island.is_some());
        assert_ne!(demo.status.getref_volatile_states().position, start);
        assert_eq!(
            demo.last_action
                .as_ref()
                .and_then(|feedback| feedback.action),
            Some(Action::Move {
                to: demo.status.getref_volatile_states().position
            })
        );

        demo.trigger_event(2);
        let enemy = *demo.enemies.keys().next().unwrap();
        demo.step_round().unwrap();
        assert_eq!(demo.status.getref_hard_states().target_ship, Some(enemy));
        assert_eq!(demo.last_behavior, Some(StalkerBehaviour::FollowTarget));
    }

    #[test]
    fn stalker_leaves_the_coast_instead_of_selecting_an_adjacent_island() {
        let mut demo = test_demo();
        let island = Cell { q: 2, r: 0 };
        let coast = Cell { q: 1, r: 0 };
        let mut hard = demo.status.getref_hard_states().clone();
        hard.target_island = Some(island);
        demo.status = StalkerStatus::new(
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
    fn following_moves_toward_the_configured_standoff_distance() {
        let demo = test_demo();
        let start = Cell { q: 0, r: 0 };
        let east = Cell { q: 1, r: 0 };
        let mut hard = demo.status.getref_hard_states().clone();
        let mut fixed = demo.status.getref_fixed_states().clone();
        let desired_distance = fixed.params.bombard_range + 2;
        let target_distance = desired_distance + 1;
        let target = Cell {
            q: i32::try_from(target_distance).unwrap(),
            r: 0,
        };
        fixed.map = start
            .disc(target_distance + 2)
            .map(|cell| (cell, Terrain::Clear))
            .collect();
        hard.ship_los.insert(ShipId(1), target);
        let round = (0..100)
            .find(|round| {
                pathfind(&fixed.map, *round, fixed.weather_seed, start, east) == Some(east)
            })
            .unwrap();
        let volatile = VolatileStates {
            position: start,
            round,
        };
        let next = follow_step(&fixed, &volatile, &hard, target, desired_distance).unwrap();

        assert_eq!(next.distance(target), desired_distance);
    }
}
