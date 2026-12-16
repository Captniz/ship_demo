pub mod stalker;
pub mod traitor;

use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    io::{self, IsTerminal, Read, Write},
    process::{Command, Stdio},
};

use geometry::{Cell, Terrain};
use messages::messages::info_types::Action;
use shared::{IslandId, Round, ShipId};

use crate::{
    ship_behaviours::pathfind::pathfind,
    ship_btrees::camper::{
        CamperBehaviour, CamperStatus, FixedStates, HardStates, VolatileStates, gen_camper,
    },
};

const MAX_STATE_ONLY_REEVALUATIONS: usize = 16;
const ENEMY_STARTING_HEALTH: u32 = 2;

/// A demo that can draw its state, advance one round, and react to numbered events.
pub trait Demo: 'static {
    /// Draw the current demo state.
    fn render(&self) -> io::Result<()>;

    /// Advance the demo by one round.
    fn step_round(&mut self) -> io::Result<()>;

    /// Trigger the demo-specific event assigned to a key from `1` through `9`.
    fn trigger_event(&mut self, event: u8);

    /// Create the next demo in the demo cycle.
    fn switch_demo(&self) -> io::Result<Box<dyn Demo>>;
}

/// Run a demo with space-to-step and numbered event controls.
pub fn run_demo(demo: impl Demo) -> io::Result<()> {
    let mut demo: Box<dyn Demo> = Box::new(demo);
    let terminal = RawTerminal::enter()?;

    loop {
        clear_screen();
        demo.render()?;
        print!(
            "\n{} | {} | {} | {}\n",
            colorize("Space: next round", "1;36"),
            colorize("1-9: demo event", "1;33"),
            colorize("d: switch demo", "1;35"),
            colorize("q: quit", "1;31")
        );
        io::stdout().flush()?;

        let Some(key) = read_key(terminal.is_raw())? else {
            break;
        };
        match key {
            b'q' | b'Q' | 3 => break,
            b' ' | b'\n' | b'\r' => demo.step_round()?,
            b'1'..=b'9' => demo.trigger_event(key - b'0'),
            b'd' | b'D' => demo = demo.switch_demo()?,
            _ => {}
        }
    }

    Ok(())
}

/// Run the camper-tree demo.
pub fn run_camper_demo() -> io::Result<()> {
    run_demo(new_camper_demo()?)
}

struct RawTerminal {
    saved_settings: Option<String>,
}

impl RawTerminal {
    fn enter() -> io::Result<Self> {
        if !io::stdin().is_terminal() {
            return Ok(Self {
                saved_settings: None,
            });
        }

        let settings = Command::new("stty")
            .arg("-g")
            .stdin(Stdio::inherit())
            .output()?;
        if !settings.status.success() {
            return Err(io::Error::other(
                "could not read terminal settings with stty",
            ));
        }
        let saved_settings = String::from_utf8_lossy(&settings.stdout).trim().to_owned();

        let raw_status = Command::new("stty")
            .args(["raw", "-echo", "opost", "onlcr"])
            .stdin(Stdio::inherit())
            .status()?;
        if !raw_status.success() {
            return Err(io::Error::other(
                "could not enable raw terminal input with stty",
            ));
        }

        Ok(Self {
            saved_settings: Some(saved_settings),
        })
    }

    fn is_raw(&self) -> bool {
        self.saved_settings.is_some()
    }
}

impl Drop for RawTerminal {
    fn drop(&mut self) {
        if let Some(settings) = &self.saved_settings {
            let _ = Command::new("stty")
                .arg(settings)
                .stdin(Stdio::inherit())
                .status();
        }
    }
}

fn read_key(raw: bool) -> io::Result<Option<u8>> {
    if raw {
        let mut key = [0];
        return match io::stdin().read(&mut key)? {
            0 => Ok(None),
            _ => Ok(Some(key[0])),
        };
    }

    let mut line = String::new();
    if io::stdin().read_line(&mut line)? == 0 {
        return Ok(None);
    }
    Ok(Some(line.as_bytes().first().copied().unwrap_or(b' ')))
}

fn clear_screen() {
    if io::stdout().is_terminal() {
        print!("\x1b[2J\x1b[H");
    } else {
        println!("\n----------------------------------------");
    }
}

fn colorize(text: &str, ansi_color: &str) -> String {
    if io::stdout().is_terminal() {
        format!("\x1b[{ansi_color}m{text}\x1b[0m")
    } else {
        text.to_owned()
    }
}

struct ActionFeedback {
    action: Option<Action>,
    from: Cell,
    target: Option<Cell>,
    description: String,
}

struct CamperDemo<B> {
    brain: B,
    status: CamperStatus,
    enemy_health: HashMap<ShipId, u32>,
    last_behavior: Option<CamperBehaviour>,
    last_action: Option<ActionFeedback>,
    last_action_round: Option<Round>,
    notice: String,
}

fn new_camper_demo() -> io::Result<impl Demo> {
    let fixed = FixedStates::default();
    let preferred_start = Cell { q: 11, r: 0 };
    let position = fixed
        .map
        .iter()
        .filter(|(_, terrain)| **terrain == Terrain::Clear)
        .map(|(cell, _)| *cell)
        .min_by_key(|cell| (cell.distance(preferred_start), *cell))
        .ok_or_else(|| io::Error::other("generated map has no clear starting cell"))?;
    let status = CamperStatus::new(
        VolatileStates { position, round: 0 },
        HardStates::default(),
        fixed,
    );

    Ok(CamperDemo {
        brain: gen_camper(status.clone()),
        status,
        enemy_health: HashMap::new(),
        last_behavior: None,
        last_action: None,
        last_action_round: None,
        notice: "Press 1 to spawn a ship in the camper's view.".to_owned(),
    })
}

impl<B> Demo for CamperDemo<B>
where
    B: FnMut(CamperStatus) -> Option<Vec<CamperBehaviour>> + 'static,
{
    fn render(&self) -> io::Result<()> {
        let volatile = self.status.getref_volatile_states();
        let hard = self.status.getref_hard_states();
        let fixed = self.status.getref_fixed_states();
        let mut overlays = HashMap::new();
        overlays.insert(volatile.position, '@');

        let mut visible_ships = hard.ship_los.iter().collect::<Vec<_>>();
        visible_ships.sort_by_key(|(ship, _)| **ship);
        for (ship, position) in visible_ships {
            overlays
                .entry(*position)
                .or_insert_with(|| ship_symbol(*ship));
        }
        if let Some(target) = hard.target_island {
            overlays.entry(target).or_insert('T');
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
            .target_island
            .map(|cell| colorize(&position_text(cell), "1;33"))
            .unwrap_or_else(|| colorize("none", "2"));
        let behavior = self
            .last_behavior
            .map(|behavior| colorize(&behavior.to_string(), "1;35"))
            .unwrap_or_else(|| colorize("none", "2"));
        println!(
            "{} | {} | target {} | last behavior {}",
            colorize(&format!("Round {}", volatile.round), "1;36"),
            colorize(
                &format!("Camper @{}", position_text(volatile.position)),
                "1;36"
            ),
            target,
            behavior
        );
        chart::generation::show_terrain_gen_with_overlay(&fixed.map, &fixed.params, &overlays);
        println!(
            "Legend: {} camper, {} other ships, {} target island, {} previous move",
            colorize("@", "1;36"),
            colorize("A-Z", "1;31"),
            colorize("T", "1;30;43"),
            colorize(">", "1;35")
        );
        let mut enemy_health = hard.ship_los.keys().collect::<Vec<_>>();
        enemy_health.sort();
        if !enemy_health.is_empty() {
            let health = enemy_health
                .iter()
                .map(|ship| {
                    format!(
                        "{}: {} HP",
                        ship_symbol(**ship),
                        self.enemy_health
                            .get(*ship)
                            .copied()
                            .unwrap_or(ENEMY_STARTING_HEALTH)
                    )
                })
                .collect::<Vec<_>>()
                .join(" | ");
            println!("Enemy health: {}", colorize(&health, "1;31"));
        }
        if let Some(action) = &self.last_action {
            let action_color = match action.action {
                Some(Action::Move { .. }) => "1;32",
                Some(Action::Bombard { .. }) => "1;31",
                Some(Action::Hold) => "2",
                _ => "1;37",
            };
            println!(
                "{} (round {:?}): {} | {}; from {}, target {}",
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
            let notice_color = if self.notice.starts_with("Event 1: spawned") {
                "1;32"
            } else if self.notice.starts_with("Event 1:") {
                "1;31"
            } else {
                "1;33"
            };
            println!("{}", colorize(&self.notice, notice_color));
        }
        Ok(())
    }

    fn step_round(&mut self) -> io::Result<()> {
        let round = self.status.getref_volatile_states().round;
        let mut action = None;
        let mut settled = false;

        for _ in 0..=MAX_STATE_ONLY_REEVALUATIONS {
            let evaluated = (self.brain)(self.status.clone()).ok_or_else(|| {
                io::Error::other("camper brain did not return an evaluated behavior")
            })?;
            if evaluated.is_empty() {
                return Err(io::Error::other(
                    "camper brain returned an empty evaluated behavior list",
                ));
            }

            self.last_behavior = evaluated.last().copied();
            let state_before = self.status.clone();
            for behavior in &evaluated {
                if let Some(next_action) = self.execute(*behavior) {
                    if action.replace(next_action).is_some() {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "camper behaviors produced more than one action in a round",
                        ));
                    }
                }
            }

            if action.is_some() {
                settled = true;
                break;
            }
            if self.status == state_before {
                action = Some(Action::Hold);
                settled = true;
                break;
            }
        }

        if !settled {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "camper tree exceeded the state-only behavior reevaluation limit",
            ));
        }

        let action = action.unwrap_or(Action::Hold);
        if let Some(feedback) = &mut self.last_action {
            feedback.action = Some(action);
        }
        self.last_action_round = Some(round);
        self.notice.clear();

        let mut volatile = self.status.getref_volatile_states().clone();
        volatile.round = volatile.round.saturating_add(1);
        self.status = CamperStatus::new(
            volatile,
            self.status.getref_hard_states().clone(),
            self.status.getref_fixed_states().clone(),
        );
        Ok(())
    }

    fn trigger_event(&mut self, event: u8) {
        if event != 1 {
            self.notice = format!("Event {event} is not assigned in the camper demo.");
            return;
        }

        match spawn_visible_ship(&mut self.status) {
            Ok((ship, position)) => {
                self.enemy_health.insert(ship, ENEMY_STARTING_HEALTH);
                self.notice = format!(
                    "Event 1: spawned {ship:?} at {} (clear water, in vision and bombard range).",
                    position_text(position)
                );
            }
            Err(message) => self.notice = format!("Event 1: {message}"),
        }
    }

    fn switch_demo(&self) -> io::Result<Box<dyn Demo>> {
        Ok(Box::new(stalker::new_stalker_demo()?))
    }
}

impl<B> CamperDemo<B>
where
    B: FnMut(CamperStatus) -> Option<Vec<CamperBehaviour>>,
{
    fn execute(&mut self, behavior: CamperBehaviour) -> Option<Action> {
        let mut volatile = self.status.getref_volatile_states().clone();
        let mut hard = self.status.getref_hard_states().clone();
        let fixed = self.status.getref_fixed_states().clone();
        let from = volatile.position;
        let mut target = None;
        let mut action = None;
        let description;

        match behavior {
            CamperBehaviour::ChooseIsland | CamperBehaviour::ChangeIsland => {
                let changing = behavior == CamperBehaviour::ChangeIsland;
                let selected = choose_island(&fixed, &volatile, &mut hard, changing);
                hard.target_island = selected;
                hard.camp_position = None;
                hard.camp_started_round = None;
                hard.retreat_after_shot = false;
                hard.fleeing = changing && enemy_in_bombard_range(&fixed, &volatile, &hard);
                target = selected;
                description = selected.map_or_else(
                    || "no available island target".to_owned(),
                    |island| format!("selected island at {}", position_text(island)),
                );
            }
            CamperBehaviour::StartCamping => {
                hard.camp_position = Some(volatile.position);
                hard.camp_started_round = Some(volatile.round);
                hard.fleeing = false;
                description = format!("started camping at {}", position_text(volatile.position));
            }
            CamperBehaviour::Flee => {
                let mut target_changed = false;
                if !hard.fleeing {
                    let selected = choose_island(&fixed, &volatile, &mut hard, true);
                    hard.target_island = selected;
                    hard.fleeing = true;
                    target = selected;
                    target_changed = true;
                }
                if let Some(next) = flee_step(&fixed, &volatile, &hard) {
                    volatile.position = next;
                    hard.camp_position = None;
                    hard.camp_started_round = None;
                    action = Some(Action::Move { to: next });
                    target = Some(next);
                    description = format!(
                        "{}fled to {}",
                        if target_changed {
                            format!("changed target island to {:?}; ", hard.target_island)
                        } else {
                            String::new()
                        },
                        position_text(next)
                    );
                } else {
                    description = if target_changed {
                        format!(
                            "changed target island to {:?}; no clear-water escape step",
                            hard.target_island
                        )
                    } else {
                        "no clear-water escape step".to_owned()
                    };
                }
            }
            CamperBehaviour::GoToIsland => {
                let coast = hard
                    .target_island
                    .and_then(|island| clear_coast(&fixed.map, island, volatile.position));
                if let Some(next) =
                    coast.and_then(|coast| safe_route_step(&fixed, &volatile, &hard, coast))
                {
                    volatile.position = next;
                    hard.fleeing = false;
                    action = Some(Action::Move { to: next });
                    target = Some(next);
                    description = format!("moved toward island to {}", position_text(next));
                } else {
                    description = "no clear route to the target island".to_owned();
                }
            }
            CamperBehaviour::Shoot => {
                let enemy = hard
                    .ship_los
                    .iter()
                    .filter(|(ship, position)| {
                        **ship != fixed.ship
                            && Some(**ship) != hard.ally
                            && volatile.position.distance(**position) <= fixed.params.bombard_range
                    })
                    .min_by_key(|(_, position)| volatile.position.distance(**position));
                if let Some((ship, position)) = enemy.map(|(ship, position)| (*ship, *position)) {
                    action = Some(Action::Bombard { target: ship });
                    target = Some(position);
                    hard.retreat_after_shot = true;
                    let remaining = {
                        let health = self
                            .enemy_health
                            .entry(ship)
                            .or_insert(ENEMY_STARTING_HEALTH);
                        *health = health.saturating_sub(1);
                        *health
                    };
                    if remaining == 0 {
                        self.enemy_health.remove(&ship);
                        hard.ship_los.remove(&ship);
                        description = format!("bombarded and sank {ship:?}");
                    } else {
                        description = format!("bombarded {ship:?}; {remaining} HP remaining");
                    }
                } else {
                    description = "no visible ship is within bombard range".to_owned();
                }
            }
            CamperBehaviour::MoveAlongCoast => {
                let coast = hard.target_island.and_then(|island| {
                    island
                        .neighbours()
                        .into_iter()
                        .filter(|cell| {
                            *cell != volatile.position
                                && fixed.map.get(cell) == Some(&Terrain::Clear)
                                && !hard.ship_los.values().any(|position| position == cell)
                        })
                        .filter_map(|cell| {
                            pathfind(
                                &fixed.map,
                                volatile.round,
                                fixed.weather_seed,
                                volatile.position,
                                cell,
                            )
                            .map(|next| (volatile.position.distance(cell), cell, next))
                        })
                        .min_by_key(|(distance, cell, _)| (*distance, *cell))
                        .map(|(_, _, next)| next)
                });
                hard.retreat_after_shot = false;
                if let Some(next) = coast {
                    volatile.position = next;
                    hard.camp_position = Some(next);
                    hard.camp_started_round = Some(volatile.round.saturating_add(1));
                    action = Some(Action::Move { to: next });
                    target = Some(next);
                    description =
                        format!("moved along the island coast to {}", position_text(next));
                } else {
                    description = "no other clear-water coastline cell is reachable".to_owned();
                }
            }
            CamperBehaviour::Hold => {
                action = Some(Action::Hold);
                description = "held position".to_owned();
            }
        }

        self.status = CamperStatus::new(volatile, hard, fixed);
        self.last_action = Some(ActionFeedback {
            action,
            from,
            target,
            description,
        });
        action
    }
}

fn spawn_visible_ship(status: &mut CamperStatus) -> Result<(ShipId, Cell), String> {
    let volatile = status.getref_volatile_states().clone();
    let mut hard = status.getref_hard_states().clone();
    let mut fixed = status.getref_fixed_states().clone();
    let occupied = hard
        .ship_los
        .values()
        .copied()
        .chain(std::iter::once(volatile.position))
        .collect::<HashSet<_>>();
    let position = fixed
        .map
        .iter()
        .filter(|(cell, terrain)| {
            **terrain == Terrain::Clear
                && volatile.position.distance(**cell) <= fixed.params.vision_range
                && volatile.position.distance(**cell) <= fixed.params.bombard_range
                && !occupied.contains(cell)
        })
        .map(|(cell, _)| *cell)
        .min_by_key(|cell| (Reverse(volatile.position.distance(*cell)), *cell))
        .ok_or_else(|| {
            "no unoccupied clear-water cell is within both vision and bombard range".to_owned()
        })?;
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
    hard.ship_los.insert(ship, position);
    *status = CamperStatus::new(volatile, hard, fixed);
    Ok((ship, position))
}

fn ship_symbol(ship: ShipId) -> char {
    char::from_u32('A' as u32 + (ship.0.saturating_sub(1) % 26) as u32).unwrap_or('S')
}

fn position_text(position: Cell) -> String {
    format!("({}, {})", position.q, position.r)
}

fn clear_coast(map: &HashMap<Cell, Terrain>, island: Cell, position: Cell) -> Option<Cell> {
    island
        .neighbours()
        .into_iter()
        .filter(|cell| map.get(cell) == Some(&Terrain::Clear))
        .min_by_key(|cell| (position.distance(*cell), *cell))
}

fn enemy_cells(fixed: &FixedStates, hard: &HardStates) -> Vec<Cell> {
    hard.ship_los
        .iter()
        .filter(|(ship, _)| **ship != fixed.ship && Some(**ship) != hard.ally)
        .map(|(_, position)| *position)
        .collect()
}

fn enemy_in_bombard_range(
    fixed: &FixedStates,
    volatile: &VolatileStates,
    hard: &HardStates,
) -> bool {
    enemy_cells(fixed, hard)
        .iter()
        .any(|enemy| volatile.position.distance(*enemy) <= fixed.params.bombard_range)
}

fn safe_route_step(
    fixed: &FixedStates,
    volatile: &VolatileStates,
    hard: &HardStates,
    target: Cell,
) -> Option<Cell> {
    let occupied = hard.ship_los.values().copied().collect::<HashSet<_>>();
    let next = pathfind(
        &fixed.map,
        volatile.round,
        fixed.weather_seed,
        volatile.position,
        target,
    )?;
    let enemies = enemy_cells(fixed, hard);
    if !occupied.contains(&next)
        && enemies
            .iter()
            .all(|enemy| next.distance(*enemy) > fixed.params.bombard_range)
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
                && enemies
                    .iter()
                    .all(|enemy| cell.distance(*enemy) > fixed.params.bombard_range)
                && pathfind(
                    &fixed.map,
                    volatile.round,
                    fixed.weather_seed,
                    volatile.position,
                    *cell,
                ) == Some(*cell)
        })
        .filter(|cell| {
            *cell == target
                || pathfind(
                    &fixed.map,
                    volatile.round.saturating_add(1),
                    fixed.weather_seed,
                    *cell,
                    target,
                )
                .is_some()
        })
        .min_by_key(|cell| (cell.distance(target), *cell))
}

fn choose_island(
    fixed: &FixedStates,
    volatile: &VolatileStates,
    hard: &mut HardStates,
    changing: bool,
) -> Option<Cell> {
    let previous_target = hard.target_island;
    if changing {
        if let Some(Terrain::Island(id)) = previous_target.and_then(|cell| fixed.map.get(&cell)) {
            hard.visited_islands.insert(*id);
        }
    }

    let mut candidates = island_candidates(fixed, volatile, hard, previous_target);
    if candidates.is_empty() {
        hard.visited_islands.clear();
        candidates = island_candidates(fixed, volatile, hard, previous_target);
    }
    if candidates.is_empty() {
        candidates = island_candidates(fixed, volatile, hard, None);
    }

    let (_, island, island_id) = candidates
        .into_iter()
        .min_by_key(|(distance, cell, id)| (*distance, *cell, *id))?;
    hard.visited_islands.insert(island_id);
    Some(island)
}

fn island_candidates(
    fixed: &FixedStates,
    volatile: &VolatileStates,
    hard: &HardStates,
    excluded_island: Option<Cell>,
) -> Vec<(u32, Cell, IslandId)> {
    fixed
        .map
        .iter()
        .filter_map(|(cell, terrain)| {
            let Terrain::Island(id) = terrain else {
                return None;
            };
            if Some(*cell) == excluded_island || hard.visited_islands.contains(id) {
                return None;
            }
            if cell.neighbours().into_iter().any(|berth| {
                hard.ship_los
                    .iter()
                    .any(|(ship, position)| *ship != fixed.ship && *position == berth)
            }) {
                return None;
            }

            let coast = clear_coast(&fixed.map, *cell, volatile.position)?;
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

fn flee_step(fixed: &FixedStates, volatile: &VolatileStates, hard: &HardStates) -> Option<Cell> {
    let enemies = enemy_cells(fixed, hard);
    if enemies.is_empty() {
        return None;
    }
    let occupied = hard.ship_los.values().copied().collect::<HashSet<_>>();
    let safe_destination = fixed
        .map
        .iter()
        .filter(|(cell, terrain)| {
            **terrain == Terrain::Clear
                && !occupied.contains(cell)
                && enemies
                    .iter()
                    .all(|enemy| cell.distance(*enemy) > fixed.params.bombard_range)
        })
        .filter_map(|(cell, _)| {
            pathfind(
                &fixed.map,
                volatile.round,
                fixed.weather_seed,
                volatile.position,
                *cell,
            )
            .filter(|next| !occupied.contains(next))
            .map(|next| (volatile.position.distance(*cell), *cell, next))
        })
        .min_by_key(|(distance, cell, _)| (*distance, *cell));
    if let Some((_, _, next)) = safe_destination {
        return Some(next);
    }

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
                && enemies
                    .iter()
                    .map(|enemy| cell.distance(*enemy))
                    .min()
                    .is_some_and(|distance| distance > current_distance)
                && pathfind(
                    &fixed.map,
                    volatile.round,
                    fixed.weather_seed,
                    volatile.position,
                    *cell,
                ) == Some(*cell)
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
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use geometry::{Cell, Terrain};
    use messages::messages::info_types::Action;
    use shared::{IslandId, Params, ShipId};

    use super::{CamperDemo, Demo, ENEMY_STARTING_HEALTH, spawn_visible_ship};
    use crate::ship_btrees::camper::{CamperStatus, FixedStates, HardStates, VolatileStates};

    fn make_demo<B>(status: CamperStatus, brain: B) -> CamperDemo<B>
    where
        B: FnMut(CamperStatus) -> Option<Vec<super::CamperBehaviour>>,
    {
        CamperDemo {
            brain,
            status,
            enemy_health: HashMap::new(),
            last_behavior: None,
            last_action: None,
            last_action_round: None,
            notice: String::new(),
        }
    }

    fn clear_map_with_islands(islands: &[(Cell, IslandId)]) -> HashMap<Cell, Terrain> {
        let mut map = Cell { q: 0, r: 0 }
            .disc(5)
            .map(|cell| (cell, Terrain::Clear))
            .collect::<HashMap<_, _>>();
        for (cell, id) in islands {
            map.insert(*cell, Terrain::Island(*id));
        }
        map
    }

    fn fixed_states(map: HashMap<Cell, Terrain>, roster: Vec<ShipId>) -> FixedStates {
        FixedStates {
            ship: ShipId(0),
            roster,
            params: Params::default(),
            map,
            weather_seed: 42,
        }
    }

    #[test]
    fn spawn_event_adds_a_clear_water_ship_within_vision_and_bombard_range() {
        let origin = Cell { q: 0, r: 0 };
        let clear_cell = Cell { q: 1, r: 0 };
        let outside_view = Cell { q: 2, r: 0 };
        let mut status = CamperStatus::new(
            VolatileStates {
                position: origin,
                round: 0,
            },
            HardStates::default(),
            FixedStates {
                ship: ShipId(0),
                roster: vec![ShipId(0)],
                params: Params::default().with_vision_range(3).with_bombard_range(1),
                map: HashMap::from([
                    (origin, Terrain::Clear),
                    (clear_cell, Terrain::Clear),
                    (outside_view, Terrain::Clear),
                    (Cell { q: 0, r: 1 }, Terrain::Cliff),
                ]),
                weather_seed: 42,
            },
        );

        let (ship, position) = spawn_visible_ship(&mut status).unwrap();

        assert_eq!(position, clear_cell);
        assert_eq!(
            status.getref_hard_states().ship_los.get(&ship),
            Some(&position)
        );
        assert!(status.getref_fixed_states().roster.contains(&ship));
        assert_eq!(
            status.getref_fixed_states().map.get(&position),
            Some(&Terrain::Clear)
        );
        assert!(origin.distance(position) <= status.getref_fixed_states().params.vision_range);
        assert!(origin.distance(position) <= status.getref_fixed_states().params.bombard_range);
    }

    #[test]
    fn two_bombards_remove_the_enemy_from_the_camper_view() {
        let origin = Cell { q: 0, r: 0 };
        let enemy_position = Cell { q: 1, r: 0 };
        let enemy = ShipId(1);
        let mut hard = HardStates::default();
        hard.ship_los.insert(enemy, enemy_position);
        let status = CamperStatus::new(
            VolatileStates {
                position: origin,
                round: 0,
            },
            hard,
            fixed_states(
                HashMap::from([(origin, Terrain::Clear), (enemy_position, Terrain::Clear)]),
                vec![ShipId(0), enemy],
            ),
        );
        let mut demo = make_demo(status, |_| Some(vec![super::CamperBehaviour::Shoot]));
        demo.enemy_health.insert(enemy, ENEMY_STARTING_HEALTH);

        assert_eq!(
            demo.execute(super::CamperBehaviour::Shoot),
            Some(Action::Bombard { target: enemy })
        );
        assert_eq!(demo.enemy_health.get(&enemy), Some(&1));
        assert!(
            demo.status
                .getref_hard_states()
                .ship_los
                .contains_key(&enemy)
        );

        assert_eq!(
            demo.execute(super::CamperBehaviour::Shoot),
            Some(Action::Bombard { target: enemy })
        );
        assert!(
            !demo
                .status
                .getref_hard_states()
                .ship_los
                .contains_key(&enemy)
        );
        assert!(!demo.enemy_health.contains_key(&enemy));
    }

    #[test]
    fn choosing_an_island_is_followed_by_movement_in_the_same_round() {
        let start = Cell { q: 0, r: 0 };
        let island = Cell { q: 2, r: 0 };
        let status = CamperStatus::new(
            VolatileStates {
                position: start,
                round: 0,
            },
            HardStates::default(),
            fixed_states(
                clear_map_with_islands(&[(island, IslandId(0))]),
                vec![ShipId(0)],
            ),
        );
        let brain = crate::ship_btrees::camper::gen_camper(status.clone());
        let mut demo = make_demo(status, brain);

        demo.step_round().unwrap();

        assert_eq!(demo.status.getref_hard_states().target_island, Some(island));
        assert_ne!(demo.status.getref_volatile_states().position, start);
        assert!(matches!(
            demo.last_action.and_then(|feedback| feedback.action),
            Some(Action::Move { .. })
        ));
    }

    #[test]
    fn starting_a_camp_does_not_consume_a_turn_before_shooting() {
        let island = Cell { q: 2, r: 0 };
        let coast = Cell { q: 1, r: 0 };
        let mut hard = HardStates {
            target_island: Some(island),
            ..HardStates::default()
        };
        hard.ship_los.insert(ShipId(1), Cell { q: 1, r: 1 });
        let status = CamperStatus::new(
            VolatileStates {
                position: coast,
                round: 0,
            },
            hard,
            fixed_states(
                clear_map_with_islands(&[(island, IslandId(0))]),
                vec![ShipId(0), ShipId(1)],
            ),
        );
        let brain = crate::ship_btrees::camper::gen_camper(status.clone());
        let mut demo = make_demo(status, brain);

        demo.step_round().unwrap();

        assert_eq!(
            demo.last_action.and_then(|feedback| feedback.action),
            Some(Action::Bombard { target: ShipId(1) })
        );
    }

    #[test]
    fn changing_islands_is_followed_by_an_action_in_the_same_round() {
        let start = Cell { q: 0, r: 0 };
        let occupied_island = Cell { q: 2, r: 0 };
        let next_island = Cell { q: -2, r: 0 };
        let mut hard = HardStates {
            target_island: Some(occupied_island),
            ..HardStates::default()
        };
        hard.ship_los.insert(ShipId(1), Cell { q: 1, r: 0 });
        let status = CamperStatus::new(
            VolatileStates {
                position: start,
                round: 0,
            },
            hard,
            fixed_states(
                clear_map_with_islands(&[
                    (occupied_island, IslandId(0)),
                    (next_island, IslandId(1)),
                ]),
                vec![ShipId(0), ShipId(1)],
            ),
        );
        let brain = crate::ship_btrees::camper::gen_camper(status.clone());
        let mut demo = make_demo(status, brain);

        demo.step_round().unwrap();

        assert_eq!(
            demo.status.getref_hard_states().target_island,
            Some(next_island)
        );
        assert!(matches!(
            demo.last_action.and_then(|feedback| feedback.action),
            Some(Action::Move { .. })
        ));
    }

    #[test]
    fn fleeing_retargets_once_and_gets_out_of_bombard_range() {
        let start = Cell { q: 0, r: 0 };
        let original_target = Cell { q: 2, r: 0 };
        let alternate_target = Cell { q: -2, r: 0 };
        let enemy_position = Cell { q: 1, r: 0 };
        let mut hard = HardStates {
            target_island: Some(original_target),
            ..HardStates::default()
        };
        hard.ship_los.insert(ShipId(1), enemy_position);
        let status = CamperStatus::new(
            VolatileStates {
                position: start,
                round: 0,
            },
            hard,
            fixed_states(
                clear_map_with_islands(&[
                    (original_target, IslandId(0)),
                    (alternate_target, IslandId(1)),
                ]),
                vec![ShipId(0), ShipId(1)],
            ),
        );
        let brain = crate::ship_btrees::camper::gen_camper(status.clone());
        let mut demo = make_demo(status, brain);

        demo.step_round().unwrap();
        let fleeing_target = demo.status.getref_hard_states().target_island;
        assert_eq!(fleeing_target, Some(alternate_target));

        for _ in 0..6 {
            if demo
                .status
                .getref_volatile_states()
                .position
                .distance(enemy_position)
                > demo.status.getref_fixed_states().params.bombard_range
            {
                break;
            }
            demo.step_round().unwrap();
        }

        assert!(
            demo.status
                .getref_volatile_states()
                .position
                .distance(enemy_position)
                > demo.status.getref_fixed_states().params.bombard_range
        );
        assert_eq!(
            demo.status.getref_hard_states().target_island,
            fleeing_target
        );
        demo.step_round().unwrap();
        assert!(
            demo.status
                .getref_volatile_states()
                .position
                .distance(enemy_position)
                > demo.status.getref_fixed_states().params.bombard_range
        );
    }

    #[test]
    fn visible_ship_outside_bombard_range_does_not_trigger_fleeing() {
        let start = Cell { q: 0, r: 0 };
        let target = Cell { q: 2, r: 0 };
        let enemy_position = Cell { q: 0, r: 3 };
        let mut hard = HardStates {
            target_island: Some(target),
            ..HardStates::default()
        };
        hard.ship_los.insert(ShipId(1), enemy_position);
        let status = CamperStatus::new(
            VolatileStates {
                position: start,
                round: 0,
            },
            hard,
            fixed_states(
                clear_map_with_islands(&[(target, IslandId(0))]),
                vec![ShipId(0), ShipId(1)],
            ),
        );
        let brain = crate::ship_btrees::camper::gen_camper(status.clone());
        let mut demo = make_demo(status, brain);

        demo.step_round().unwrap();

        assert_eq!(demo.status.getref_hard_states().target_island, Some(target));
        assert!(matches!(
            demo.last_action.and_then(|feedback| feedback.action),
            Some(Action::Move { .. })
        ));
    }
}
