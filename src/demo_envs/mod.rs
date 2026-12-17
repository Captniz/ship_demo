pub mod ace;
pub mod scammer;
pub mod stalker;
pub mod traitor;

use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    io,
};

use bevy::prelude::*;
use cartographer::{
    CartographerMap, CommonSystems, Console, DebugConsole, DemoMapMarker, DemoMapMarkerKind,
    DemoMapMarkers, EntityAxes, FreeCam, MapTerrain, MapTile, MetaSystems, SpawnCamOrto,
    SpawnCenterTarget, SpawnDemoMap, SpawnSunLight, WorldAxes, console_log,
};
use geometry::{Cell, Terrain};
use messages::messages::info_types::Action;
use shared::{IslandId, Round, Seed, ShipId};
use wind::wind_at;

use crate::{
    ship_behaviours::pathfind::pathfind,
    ship_btrees::camper::{
        CamperBehaviour, CamperStatus, FixedStates, HardStates, VolatileStates, gen_camper,
    },
};

const MAX_STATE_ONLY_REEVALUATIONS: usize = 16;
const ENEMY_STARTING_HEALTH: u32 = 2;

/// A demo that provides a scene view, advances one round, and reacts to numbered events.
pub trait Demo: 'static {
    /// Return the map and markers that should be visible in the 3D scene.
    fn visuals(&self) -> DemoVisuals;

    /// Return a concise line for the in-app debug console.
    fn log_message(&self) -> String;

    /// Return the numbered, demo-specific event descriptions for terminal output.
    fn special_actions(&self) -> &'static str;

    /// Advance the demo by one round.
    fn step_round(&mut self) -> io::Result<()>;

    /// Trigger the demo-specific event assigned to a key from `1` through `9`.
    fn trigger_event(&mut self, event: u8);

    /// Create the next demo in the demo cycle.
    fn switch_demo(&self) -> io::Result<Box<dyn Demo>>;
}

#[derive(Clone)]
pub struct DemoVisuals {
    map: CartographerMap,
    markers: DemoMapMarkers,
}

struct DemoSession(Box<dyn Demo>);

/// Run a demo in the 3D Bevy map with space-to-step and numbered event controls.
pub fn run_demo(demo: impl Demo) -> io::Result<()> {
    let demo: Box<dyn Demo> = Box::new(demo);
    let visuals = demo.visuals();
    let asset_path =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("crates/cartographer/assets");
    App::new()
        .insert_non_send(DemoSession(demo))
        .insert_resource(visuals.map)
        .insert_resource(visuals.markers)
        .add_plugins(DefaultPlugins.set(AssetPlugin {
            file_path: asset_path.to_string_lossy().into_owned(),
            ..default()
        }))
        .add_plugins(CommonSystems)
        .add_plugins(MetaSystems)
        .add_plugins(SpawnDemoMap)
        .add_plugins(SpawnSunLight)
        .add_plugins(SpawnCenterTarget)
        .add_plugins(SpawnCamOrto)
        .add_plugins(FreeCam)
        .add_plugins(Console)
        .add_plugins(EntityAxes)
        .add_plugins(WorldAxes)
        .add_systems(Update, (log_initial_state, handle_demo_keys))
        .run();
    Ok(())
}

fn log_initial_state(
    session: NonSend<DemoSession>,
    mut commands: Commands,
    console: Query<Entity, With<DebugConsole>>,
    mut logged: Local<bool>,
) {
    if *logged {
        return;
    }
    let controls =
        "Space: next round | 1-9: demo event | D: switch demo | Q: quit | F1: free camera";
    let marker_legend = "Markers: cyan player, red ships, gold island, green action, red bombard, purple alliance, magenta previous position.";
    console_log(
        controls,
        Color::srgb(0.7, 0.8, 1.0),
        &mut commands,
        &console,
    );
    print_terminal_log("CONTROLS", controls);
    console_log(
        marker_legend,
        Color::srgb(0.8, 0.8, 0.8),
        &mut commands,
        &console,
    );
    print_terminal_log("MAP LEGEND", marker_legend);
    print_terminal_log("SPECIAL ACTIONS", session.0.special_actions());
    let message = session.0.log_message();
    console_log(&message, Color::WHITE, &mut commands, &console);
    print_terminal_log("DEMO STATE", &message);
    *logged = true;
}

fn handle_demo_keys(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut session: NonSendMut<DemoSession>,
    mut map: ResMut<CartographerMap>,
    mut markers: ResMut<DemoMapMarkers>,
    mut app_exit: MessageWriter<AppExit>,
    mut commands: Commands,
    console: Query<Entity, With<DebugConsole>>,
) {
    if keyboard.just_pressed(KeyCode::KeyQ) || keyboard.just_pressed(KeyCode::Escape) {
        app_exit.write(AppExit::Success);
        return;
    }

    let event = [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
        KeyCode::Digit8,
        KeyCode::Digit9,
    ]
    .into_iter()
    .position(|key| keyboard.just_pressed(key))
    .map(|index| index as u8 + 1);

    let mut error = None;
    let mut demo_switched = false;
    if keyboard.just_pressed(KeyCode::Space) {
        error = session.0.step_round().err();
    } else if let Some(event) = event {
        session.0.trigger_event(event);
    } else if keyboard.just_pressed(KeyCode::KeyD) {
        match session.0.switch_demo() {
            Ok(next_demo) => {
                session.0 = next_demo;
                demo_switched = true;
            }
            Err(switch_error) => error = Some(switch_error),
        }
    } else {
        return;
    }

    let visuals = session.0.visuals();
    *map = visuals.map;
    *markers = visuals.markers;
    let message = error.map_or_else(
        || session.0.log_message(),
        |error| format!("Demo error: {error} | {}", session.0.log_message()),
    );
    console_log(&message, Color::WHITE, &mut commands, &console);
    print_terminal_log("DEMO UPDATE", &message);
    if demo_switched {
        print_terminal_log("SPECIAL ACTIONS", session.0.special_actions());
    }
}

fn print_terminal_log(title: &str, message: &str) {
    println!("{}", format_terminal_log(title, message));
}

fn format_terminal_log(title: &str, message: &str) -> String {
    const CONTENT_WIDTH: usize = 76;
    let border = format!("+{}+", "-".repeat(CONTENT_WIDTH + 2));
    let mut output = vec![
        border.clone(),
        format!("| {:<CONTENT_WIDTH$} |", title),
        border.clone(),
    ];
    let expanded = message.replace(" || ", "\n  - ");

    for field in expanded
        .lines()
        .flat_map(|line| line.split(" | "))
        .map(str::trim)
        .filter(|field| !field.is_empty())
    {
        let mut line = String::new();
        for word in field.split_whitespace() {
            let extra_width = usize::from(!line.is_empty()) + word.chars().count();
            if line.chars().count() + extra_width > CONTENT_WIDTH {
                output.push(format!("| {:<CONTENT_WIDTH$} |", line));
                line.clear();
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        if !line.is_empty() {
            output.push(format!("| {:<CONTENT_WIDTH$} |", line));
        }
    }

    output.push(border);
    output.join("\n")
}

pub(super) fn visuals_for(
    map: &HashMap<Cell, Terrain>,
    position: Cell,
    enemies: impl IntoIterator<Item = Cell>,
    island_target: Option<Cell>,
    ship_target: Option<(Cell, DemoMapMarkerKind)>,
    last_action: Option<&ActionFeedback>,
) -> DemoVisuals {
    let mut tiles = map
        .iter()
        .map(|(cell, terrain)| MapTile {
            q: cell.q,
            r: cell.r,
            terrain: match terrain {
                Terrain::Clear => MapTerrain::Water,
                Terrain::Island(_) => MapTerrain::Island,
                Terrain::Cliff => MapTerrain::Cliff,
                Terrain::Rock => MapTerrain::Rock,
            },
        })
        .collect::<Vec<_>>();
    tiles.sort_by_key(|tile| (tile.q, tile.r));

    let mut markers = vec![map_marker(position, DemoMapMarkerKind::Player)];
    let mut enemy_cells = enemies.into_iter().collect::<Vec<_>>();
    enemy_cells.sort();
    for cell in enemy_cells {
        push_marker(&mut markers, cell, DemoMapMarkerKind::Enemy);
    }
    if let Some(target) = island_target {
        push_marker(&mut markers, target, DemoMapMarkerKind::IslandTarget);
    }
    if let Some((target, kind)) = ship_target {
        push_marker(&mut markers, target, kind);
    }
    if let Some(action) = last_action {
        if action.from != position && matches!(action.action, Some(Action::Move { .. })) {
            push_marker(&mut markers, action.from, DemoMapMarkerKind::PreviousMove);
        }
        if let Some(target) = action.target {
            let kind = match &action.action {
                Some(Action::Move { .. }) if target != position => {
                    Some(DemoMapMarkerKind::ActionTarget)
                }
                Some(Action::Move { .. }) => None,
                Some(Action::Bombard { .. }) => Some(DemoMapMarkerKind::BombardTarget),
                Some(Action::ProposeAlliance { .. }) => Some(DemoMapMarkerKind::AllianceTarget),
                _ => Some(DemoMapMarkerKind::ActionTarget),
            };
            if let Some(kind) = kind {
                push_marker(&mut markers, target, kind);
            }
        }
    }

    DemoVisuals {
        map: CartographerMap { tiles },
        markers: DemoMapMarkers { markers },
    }
}

fn push_marker(markers: &mut Vec<DemoMapMarker>, cell: Cell, kind: DemoMapMarkerKind) {
    let marker = map_marker(cell, kind);
    if !markers.contains(&marker) {
        markers.push(marker);
    }
}

fn map_marker(cell: Cell, kind: DemoMapMarkerKind) -> DemoMapMarker {
    DemoMapMarker {
        q: cell.q,
        r: cell.r,
        kind,
    }
}

pub(super) fn last_action_log(
    last_action: Option<&ActionFeedback>,
    last_action_round: Option<Round>,
) -> String {
    last_action.map_or_else(
        || "No action taken yet.".to_owned(),
        |action| {
            format!(
                "Last action (round {:?}): {} | {:?} | from {}, target {}",
                last_action_round,
                action.description,
                action.action,
                position_text(action.from),
                action
                    .target
                    .map(position_text)
                    .unwrap_or_else(|| "-".to_owned())
            )
        },
    )
}

pub(super) fn wind_blocks_direct_course(
    map: &HashMap<Cell, Terrain>,
    round: Round,
    seed: Seed,
    from: Cell,
    destination: Cell,
) -> bool {
    let into_wind = from.neighbour(wind_at(seed, round));
    map.get(&into_wind) == Some(&Terrain::Clear)
        && into_wind.distance(destination) < from.distance(destination)
}

/// Run the camper-tree demo.
pub fn run_camper_demo() -> io::Result<()> {
    run_demo(new_camper_demo()?)
}

pub(super) struct ActionFeedback {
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
    fn visuals(&self) -> DemoVisuals {
        let volatile = self.status.getref_volatile_states();
        let hard = self.status.getref_hard_states();
        let fixed = self.status.getref_fixed_states();
        let ship_target = self.last_action.as_ref().and_then(|action| {
            if let Some(Action::Bombard { target }) = action.action {
                hard.ship_los
                    .get(&target)
                    .copied()
                    .map(|position| (position, DemoMapMarkerKind::BombardTarget))
            } else {
                None
            }
        });
        visuals_for(
            &fixed.map,
            volatile.position,
            hard.ship_los.values().copied(),
            hard.target_island,
            ship_target,
            self.last_action.as_ref(),
        )
    }

    fn log_message(&self) -> String {
        let volatile = self.status.getref_volatile_states();
        let hard = self.status.getref_hard_states();
        format!(
            "Round {} | Camper @{} | island target {:?} | behavior {} | {}{}",
            volatile.round,
            position_text(volatile.position),
            hard.target_island.map(position_text),
            self.last_behavior
                .map(|behavior| behavior.to_string())
                .unwrap_or_else(|| "none".to_owned()),
            last_action_log(self.last_action.as_ref(), self.last_action_round),
            if self.notice.is_empty() {
                String::new()
            } else {
                format!(" | {}", self.notice)
            }
        )
    }

    fn special_actions(&self) -> &'static str {
        "1: Spawn an enemy ship within vision and bombard range."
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
        let mut route_target = None;
        let mut action = None;
        let mut description;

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
                route_target = coast;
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
                        .map(|(_, cell, next)| (cell, next))
                });
                hard.retreat_after_shot = false;
                if let Some((coast, next)) = coast {
                    route_target = Some(coast);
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

        if route_target.is_some_and(|destination| {
            wind_blocks_direct_course(
                &fixed.map,
                volatile.round,
                fixed.weather_seed,
                from,
                destination,
            )
        }) {
            description.push_str(" (against the wind; taking an alternate course)");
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
    use wind::wind_at;

    use super::{
        ActionFeedback, CamperDemo, Demo, DemoMapMarkerKind, ENEMY_STARTING_HEALTH,
        format_terminal_log, spawn_visible_ship, visuals_for, wind_blocks_direct_course,
    };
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

    #[test]
    fn terminal_log_formats_fields_wraps_long_lines_and_separates_letters() {
        let message = format_terminal_log(
            "DEMO UPDATE",
            "Round 3 | Camper @0,0 | outbox [to ShipId(1) | clues [a, b, c, d] | text \"one letter\" || to ShipId(2) | clues [e, f, g, h] | text \"another letter\"]",
        );

        assert!(message.contains("| Round 3"));
        assert!(message.contains("| - to ShipId(2)"));
        assert!(message.contains("| text \"another letter\"]"));
        assert!(message.lines().all(|line| line.chars().count() <= 80));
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
    fn identifies_a_direct_course_blocked_by_wind() {
        let from = Cell { q: 0, r: 0 };
        let seed = 42;
        let round = 5;
        let into_wind = from.neighbour(wind_at(seed, round));
        let map = HashMap::from([(from, Terrain::Clear), (into_wind, Terrain::Clear)]);

        assert!(wind_blocks_direct_course(
            &map, round, seed, from, into_wind
        ));
    }

    #[test]
    fn scene_visuals_include_map_terrain_ships_and_action_targets() {
        let player = Cell { q: 0, r: 0 };
        let enemy_position = Cell { q: 1, r: 0 };
        let island = Cell { q: 0, r: 1 };
        let action_target = Cell { q: -1, r: 1 };
        let map = HashMap::from([
            (player, Terrain::Clear),
            (enemy_position, Terrain::Clear),
            (island, Terrain::Island(IslandId(4))),
            (action_target, Terrain::Cliff),
        ]);
        let action = ActionFeedback {
            action: Some(Action::Bombard { target: ShipId(2) }),
            from: player,
            target: Some(action_target),
            description: "bombarded".to_owned(),
        };

        let visuals = visuals_for(
            &map,
            player,
            [enemy_position],
            Some(island),
            None,
            Some(&action),
        );

        assert_eq!(visuals.map.tiles.len(), 4);
        assert!(visuals.map.tiles.iter().any(|tile| tile.q == island.q
            && tile.r == island.r
            && tile.terrain == super::MapTerrain::Island));
        assert!(visuals.markers.markers.contains(&super::DemoMapMarker {
            q: player.q,
            r: player.r,
            kind: DemoMapMarkerKind::Player,
        }));
        assert!(visuals.markers.markers.contains(&super::DemoMapMarker {
            q: enemy_position.q,
            r: enemy_position.r,
            kind: DemoMapMarkerKind::Enemy,
        }));
        assert!(visuals.markers.markers.contains(&super::DemoMapMarker {
            q: action_target.q,
            r: action_target.r,
            kind: DemoMapMarkerKind::BombardTarget,
        }));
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
