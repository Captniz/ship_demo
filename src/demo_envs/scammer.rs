use std::{
    collections::{HashMap, HashSet},
    io,
};

use geometry::{Cell, Terrain};
use messages::messages::info_types::{Action, Delivered, Letter};
use shared::{Round, ShipId};

use super::{
    ActionFeedback, Demo, DemoMapMarkerKind, DemoVisuals, last_action_log, position_text,
    visuals_for, wind_blocks_direct_course,
};
use crate::{
    ship_behaviours::pathfind::pathfind,
    ship_btrees::{
        camper::{FixedStates, VolatileStates},
        scammer::{
            HardStates, ScammerBehaviour, ScammerStatus, closest_visible_ship_to_estimate,
            coast_is_clear, gen_scammer, scam_letters,
        },
    },
};

const MAX_STATE_ONLY_REEVALUATIONS: usize = 16;

struct EnemyShip {
    position: Cell,
}

struct ScammerDemo<B> {
    brain: B,
    status: ScammerStatus,
    enemies: HashMap<ShipId, EnemyShip>,
    last_behavior: Option<ScammerBehaviour>,
    last_action: Option<ActionFeedback>,
    last_action_round: Option<Round>,
    notice: String,
}

pub(super) fn new_scammer_demo() -> io::Result<impl Demo> {
    build_scammer_demo()
}

fn build_scammer_demo()
-> io::Result<ScammerDemo<impl FnMut(ScammerStatus) -> Option<Vec<ScammerBehaviour>>>> {
    let fixed = FixedStates::default();
    let radius = fixed
        .map
        .keys()
        .map(|cell| cell.distance(Cell { q: 0, r: 0 }))
        .max()
        .ok_or_else(|| io::Error::other("generated map is empty"))?;
    let corner_points = [
        Cell {
            q: radius as i32,
            r: 0,
        },
        Cell {
            q: 0,
            r: -(radius as i32),
        },
        Cell {
            q: -(radius as i32),
            r: radius as i32,
        },
        Cell {
            q: 0,
            r: radius as i32,
        },
    ];
    let mut occupied = HashSet::new();
    let player_position = nearest_clear_cell(&fixed.map, corner_points[3], &occupied)
        .ok_or_else(|| io::Error::other("no clear-water cell is available at a map corner"))?;
    occupied.insert(player_position);

    let mut enemies = HashMap::new();
    let mut roster = vec![ShipId(0)];
    for (index, corner) in corner_points[..3].iter().enumerate() {
        let position = nearest_clear_cell(&fixed.map, *corner, &occupied).ok_or_else(|| {
            io::Error::other(format!(
                "no clear-water cell is available near map corner {corner:?}"
            ))
        })?;
        occupied.insert(position);
        let ship = ShipId(index as u8 + 1);
        roster.push(ship);
        enemies.insert(ship, EnemyShip { position });
    }

    let rick_cell = choose_rick_cell(&fixed.map, &occupied, fixed.weather_seed)
        .ok_or_else(|| io::Error::other("map has no clear-water decoy cell beside an island"))?;
    let treasure_estimate = fixed
        .map
        .iter()
        .filter(|(_, terrain)| **terrain == Terrain::Clear)
        .map(|(cell, _)| *cell)
        .min_by_key(|cell| (cell.distance(Cell { q: 0, r: 0 }), *cell))
        .ok_or_else(|| io::Error::other("map has no clear-water treasure estimate"))?;
    let fixed = FixedStates {
        ship: ShipId(0),
        roster,
        ..fixed
    };
    let hard = HardStates {
        rick_cell,
        treasure_estimate,
        ..HardStates::default()
    };
    let status = ScammerStatus::new(
        VolatileStates {
            position: player_position,
            round: 0,
        },
        hard,
        fixed,
    );
    let mut demo = ScammerDemo {
        brain: gen_scammer(status.clone()),
        status,
        enemies,
        last_behavior: None,
        last_action: None,
        last_action_round: None,
        notice: "Press 1 to break the current alliance.".to_owned(),
    };
    demo.refresh_contacts();
    Ok(demo)
}

impl<B> Demo for ScammerDemo<B>
where
    B: FnMut(ScammerStatus) -> Option<Vec<ScammerBehaviour>> + 'static,
{
    fn visuals(&self) -> DemoVisuals {
        let volatile = self.status.getref_volatile_states();
        let hard = self.status.getref_hard_states();
        let fixed = self.status.getref_fixed_states();
        let target = hard.alliance.and_then(|ship| {
            hard.ship_los
                .get(&ship)
                .copied()
                .map(|cell| (cell, DemoMapMarkerKind::AllianceTarget))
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
            .map(format_letter)
            .collect::<Vec<_>>()
            .join(" || ");
        let inbox = hard
            .inbox
            .iter()
            .map(format_delivered)
            .collect::<Vec<_>>()
            .join(" || ");
        format!(
            "Round {} | Scammer @{} | Rick Cell {} | treasure estimate {} | alliance {:?} | behavior {} | {}{} | outbox [{}]{}",
            volatile.round,
            position_text(volatile.position),
            position_text(hard.rick_cell),
            position_text(hard.treasure_estimate),
            hard.alliance,
            self.last_behavior
                .map(|behavior| behavior.to_string())
                .unwrap_or_else(|| "none".to_owned()),
            last_action_log(self.last_action.as_ref(), self.last_action_round),
            if self.notice.is_empty() {
                String::new()
            } else {
                format!(" | {}", self.notice)
            },
            outbox,
            if inbox.is_empty() {
                String::new()
            } else {
                format!(" | received [{}]", inbox)
            }
        )
    }

    fn special_actions(&self) -> &'static str {
        "1: Break the current alliance on the next round."
    }

    fn step_round(&mut self) -> io::Result<()> {
        let round = self.status.getref_volatile_states().round;
        let mut action = None;
        let mut settled = false;

        for _ in 0..=MAX_STATE_ONLY_REEVALUATIONS {
            let evaluated = (self.brain)(self.status.clone())
                .ok_or_else(|| io::Error::other("scammer brain returned no behavior"))?;
            if evaluated.is_empty() {
                return Err(io::Error::other(
                    "scammer brain returned an empty behavior list",
                ));
            }
            self.last_behavior = evaluated.last().copied();
            let before = self.status.clone();
            for behavior in evaluated {
                if let Some(next_action) = self.execute(behavior) {
                    if action.replace(next_action).is_some() {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "scammer behaviors produced more than one action in a round",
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
                "scammer tree exceeded the state-only behavior reevaluation limit",
            ));
        }

        if let Some(feedback) = &mut self.last_action {
            feedback.action = action;
        }
        self.last_action_round = Some(round);
        let mut volatile = self.status.getref_volatile_states().clone();
        volatile.round = volatile.round.saturating_add(1);
        self.status = ScammerStatus::new(
            volatile,
            self.status.getref_hard_states().clone(),
            self.status.getref_fixed_states().clone(),
        );
        self.refresh_contacts();
        Ok(())
    }

    fn trigger_event(&mut self, event: u8) {
        if event != 1 {
            self.notice = format!("Event {event} is not assigned in the scammer demo.");
            return;
        }
        let mut hard = self.status.getref_hard_states().clone();
        if hard.alliance.is_some() {
            hard.break_alliance_requested = true;
            self.notice = "Event 1: scheduled an alliance break for the next round.".to_owned();
        } else {
            self.notice = "Event 1: there is no current alliance to break.".to_owned();
        }
        self.status = ScammerStatus::new(
            self.status.getref_volatile_states().clone(),
            hard,
            self.status.getref_fixed_states().clone(),
        );
    }

    fn switch_demo(&self) -> io::Result<Box<dyn Demo>> {
        Ok(Box::new(super::ace::new_ace_demo()?))
    }
}

impl<B> ScammerDemo<B>
where
    B: FnMut(ScammerStatus) -> Option<Vec<ScammerBehaviour>>,
{
    fn execute(&mut self, behavior: ScammerBehaviour) -> Option<Action> {
        let mut volatile = self.status.getref_volatile_states().clone();
        let mut hard = self.status.getref_hard_states().clone();
        let fixed = self.status.getref_fixed_states().clone();
        let from = volatile.position;
        let mut target = None;
        let mut route_target = None;
        let mut action = None;
        let mut description;

        match behavior {
            ScammerBehaviour::SendScamLetters => {
                hard.outbox = scam_letters(&self.status);
                description = format!(
                    "queued {} scam letters alongside the action",
                    hard.outbox.len()
                );
            }
            ScammerBehaviour::BreakAlliance => {
                if let Some(ship) = hard.alliance.take() {
                    action = Some(Action::BreakAlliance);
                    description = format!("broke the alliance with {ship:?}");
                } else {
                    action = Some(Action::Hold);
                    description = "there was no alliance to break".to_owned();
                }
                hard.break_alliance_requested = false;
            }
            ScammerBehaviour::OfferAlliance => {
                if let Some(ship) = closest_visible_ship_to_estimate(&self.status) {
                    hard.alliance = Some(ship);
                    target = hard.ship_los.get(&ship).copied();
                    action = Some(Action::ProposeAlliance { to: ship });
                    description = format!(
                        "proposed an alliance to {ship:?}, nearest the treasure estimate (demo partner accepts)"
                    );
                } else {
                    action = Some(Action::Hold);
                    description =
                        "no visible ship is available for an alliance proposal".to_owned();
                }
            }
            ScammerBehaviour::SailBetweenIslands => {
                if let Some(island) = hard.moored_at.take() {
                    hard.visited_islands.push(island);
                    hard.target_island = None;
                }
                if hard.target_island.is_none() {
                    hard.target_island = choose_island(&fixed, &volatile, &hard);
                }
                let coast = hard
                    .target_island
                    .and_then(|island| coast_is_clear(&fixed.map, island, volatile.position));
                route_target = coast;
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
                    target = Some(next);
                    action = Some(Action::Move { to: next });
                    description = format!("sailed toward an island to {}", position_text(next));
                } else {
                    action = Some(Action::Hold);
                    description = "holding; no clear route to the selected island".to_owned();
                }
            }
            ScammerBehaviour::MoorAtIsland => {
                if let Some(island) = hard.target_island
                    && let Some(Terrain::Island(island_id)) = fixed.map.get(&island)
                {
                    hard.moored_at = Some(*island_id);
                    target = Some(island);
                    action = Some(Action::Moor { island: *island_id });
                    description = format!("moored at island {island_id:?}");
                } else {
                    action = Some(Action::Hold);
                    description = "cannot moor without a valid island target".to_owned();
                }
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

        self.status = ScammerStatus::new(volatile, hard, fixed);
        self.last_action = Some(ActionFeedback {
            action,
            from,
            target,
            description,
        });
        action
    }

    fn refresh_contacts(&mut self) {
        let volatile = self.status.getref_volatile_states().clone();
        let fixed = self.status.getref_fixed_states().clone();
        let mut hard = self.status.getref_hard_states().clone();
        hard.ship_los = self
            .enemies
            .iter()
            .filter(|(_, enemy)| {
                volatile.position.distance(enemy.position) <= fixed.params.vision_range
            })
            .map(|(ship, enemy)| (*ship, enemy.position))
            .collect();
        self.status = ScammerStatus::new(volatile, hard, fixed);
    }
}

fn format_letter(letter: &Letter) -> String {
    format!(
        "to {:?} | clues {:?} | text {:?}",
        letter.to, letter.clues, letter.text
    )
}

fn format_delivered(letter: &Delivered) -> String {
    format!(
        "from {:?} round {} | clues {:?} | text {:?}",
        letter.from, letter.round, letter.clues, letter.text
    )
}

fn choose_island(
    fixed: &FixedStates,
    volatile: &VolatileStates,
    hard: &HardStates,
) -> Option<Cell> {
    let occupied = hard.ship_los.values().copied().collect::<HashSet<_>>();
    let mut candidates = fixed
        .map
        .iter()
        .filter_map(|(island, terrain)| {
            let Terrain::Island(id) = terrain else {
                return None;
            };
            if hard.visited_islands.contains(id) {
                return None;
            }
            let coast = island
                .neighbours()
                .into_iter()
                .filter(|cell| {
                    fixed.map.get(cell) == Some(&Terrain::Clear) && !occupied.contains(cell)
                })
                .filter(|cell| {
                    *cell == volatile.position
                        || pathfind(
                            &fixed.map,
                            volatile.round,
                            fixed.weather_seed,
                            volatile.position,
                            *cell,
                        )
                        .is_some()
                })
                .min_by_key(|cell| (volatile.position.distance(*cell), *cell))?;
            Some((volatile.position.distance(coast), *island))
        })
        .collect::<Vec<_>>();
    if candidates.is_empty() && !hard.visited_islands.is_empty() {
        candidates = fixed
            .map
            .iter()
            .filter_map(|(island, terrain)| {
                if !matches!(terrain, Terrain::Island(_)) {
                    return None;
                }
                let coast = island
                    .neighbours()
                    .into_iter()
                    .filter(|cell| {
                        fixed.map.get(cell) == Some(&Terrain::Clear) && !occupied.contains(cell)
                    })
                    .filter(|cell| {
                        *cell == volatile.position
                            || pathfind(
                                &fixed.map,
                                volatile.round,
                                fixed.weather_seed,
                                volatile.position,
                                *cell,
                            )
                            .is_some()
                    })
                    .min_by_key(|cell| (volatile.position.distance(*cell), *cell))?;
                Some((volatile.position.distance(coast), *island))
            })
            .collect();
    }
    candidates
        .into_iter()
        .min_by_key(|(distance, island)| (*distance, *island))
        .map(|(_, island)| island)
}

fn nearest_clear_cell(
    map: &HashMap<Cell, Terrain>,
    target: Cell,
    occupied: &HashSet<Cell>,
) -> Option<Cell> {
    map.iter()
        .filter(|(cell, terrain)| **terrain == Terrain::Clear && !occupied.contains(cell))
        .map(|(cell, _)| *cell)
        .min_by_key(|cell| (cell.distance(target), *cell))
}

fn choose_rick_cell(
    map: &HashMap<Cell, Terrain>,
    occupied: &HashSet<Cell>,
    seed: u64,
) -> Option<Cell> {
    let mut candidates = map
        .iter()
        .filter_map(|(cell, terrain)| {
            if *terrain != Terrain::Clear || occupied.contains(cell) {
                return None;
            }
            let next_to_land = cell
                .neighbours()
                .into_iter()
                .any(|neighbour| matches!(map.get(&neighbour), Some(Terrain::Island(_))));
            next_to_land.then_some(*cell)
        })
        .collect::<Vec<_>>();
    candidates.sort();
    if candidates.is_empty() {
        return None;
    }
    let index = (seed as usize).wrapping_mul(0x9E37_79B9) % candidates.len();
    candidates.get(index).copied()
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    use geometry::{Cell, Terrain};
    use messages::messages::info_types::Action;
    use shared::{IslandId, Params, ShipId};

    use super::{EnemyShip, ScammerDemo, build_scammer_demo, choose_rick_cell, nearest_clear_cell};
    use crate::{
        demo_envs::Demo,
        ship_btrees::{
            camper::{FixedStates, VolatileStates},
            scammer::{HardStates, ScammerBehaviour, ScammerStatus, gen_scammer},
        },
    };

    fn test_demo(
        round: u32,
    ) -> ScammerDemo<impl FnMut(ScammerStatus) -> Option<Vec<ScammerBehaviour>>> {
        let start = Cell { q: 0, r: 0 };
        let island = Cell { q: 3, r: 0 };
        let map = start
            .disc(6)
            .map(|cell| (cell, Terrain::Clear))
            .chain(std::iter::once((island, Terrain::Island(IslandId(0)))))
            .collect::<HashMap<_, _>>();
        let fixed = FixedStates {
            ship: ShipId(0),
            roster: vec![ShipId(0), ShipId(1), ShipId(2), ShipId(3)],
            params: Params::default().with_vision_range(8).with_bombard_range(2),
            map,
            weather_seed: 42,
        };
        let mut hard = HardStates {
            rick_cell: Cell { q: 1, r: 0 },
            treasure_estimate: Cell { q: 4, r: 0 },
            ..HardStates::default()
        };
        hard.ship_los.insert(ShipId(1), Cell { q: 2, r: 0 });
        hard.ship_los.insert(ShipId(2), Cell { q: 4, r: 0 });
        hard.ship_los.insert(ShipId(3), Cell { q: 0, r: 3 });
        let status = ScammerStatus::new(
            VolatileStates {
                position: start,
                round,
            },
            hard,
            fixed,
        );
        ScammerDemo {
            brain: gen_scammer(status.clone()),
            status,
            enemies: HashMap::from([
                (
                    ShipId(1),
                    EnemyShip {
                        position: Cell { q: 2, r: 0 },
                    },
                ),
                (
                    ShipId(2),
                    EnemyShip {
                        position: Cell { q: 4, r: 0 },
                    },
                ),
                (
                    ShipId(3),
                    EnemyShip {
                        position: Cell { q: 0, r: 3 },
                    },
                ),
            ]),
            last_behavior: None,
            last_action: None,
            last_action_round: None,
            notice: String::new(),
        }
    }

    #[test]
    fn creates_a_decoy_cell_beside_land_that_cannot_be_the_treasure() {
        let island = Cell { q: 1, r: 0 };
        let coast = Cell { q: 0, r: 0 };
        let map = HashMap::from([
            (island, Terrain::Island(IslandId(0))),
            (coast, Terrain::Clear),
        ]);

        assert_eq!(choose_rick_cell(&map, &HashSet::new(), 4), Some(coast));
    }

    #[test]
    fn corners_are_assigned_to_distinct_clear_water_cells() {
        let map = Cell { q: 0, r: 0 }
            .disc(3)
            .map(|cell| (cell, Terrain::Clear))
            .collect::<HashMap<_, _>>();
        let mut occupied = HashSet::new();

        for target in [
            Cell { q: 3, r: 0 },
            Cell { q: 0, r: -3 },
            Cell { q: -3, r: 3 },
            Cell { q: 0, r: 3 },
        ] {
            let cell = nearest_clear_cell(&map, target, &occupied).unwrap();
            assert_eq!(map.get(&cell), Some(&Terrain::Clear));
            assert!(occupied.insert(cell));
        }
    }

    #[test]
    fn event_one_schedules_breaking_a_current_alliance() {
        let mut demo = test_demo(0);
        let mut hard = demo.status.getref_hard_states().clone();
        hard.alliance = Some(ShipId(1));
        demo.status = ScammerStatus::new(
            demo.status.getref_volatile_states().clone(),
            hard,
            demo.status.getref_fixed_states().clone(),
        );

        demo.trigger_event(1);
        demo.step_round().unwrap();

        assert_eq!(demo.status.getref_hard_states().alliance, None);
        assert_eq!(
            demo.last_action
                .as_ref()
                .and_then(|feedback| feedback.action),
            Some(Action::BreakAlliance)
        );
    }

    #[test]
    fn every_round_queues_three_letters_alongside_the_movement_action() {
        let mut demo = test_demo(1);

        demo.step_round().unwrap();

        assert_eq!(demo.status.getref_hard_states().outbox.len(), 3);
        assert!(matches!(
            demo.last_action
                .as_ref()
                .and_then(|feedback| feedback.action),
            Some(Action::Move { .. }) | Some(Action::Moor { .. }) | Some(Action::Hold)
        ));
    }

    #[test]
    fn proposes_to_the_visible_ship_closest_to_the_treasure_estimate_every_five_turns() {
        let mut demo = test_demo(5);

        demo.step_round().unwrap();

        assert_eq!(demo.status.getref_hard_states().alliance, Some(ShipId(2)));
        assert_eq!(
            demo.last_action
                .as_ref()
                .and_then(|feedback| feedback.action),
            Some(Action::ProposeAlliance { to: ShipId(2) })
        );
        assert_eq!(demo.status.getref_hard_states().outbox.len(), 3);
    }

    #[test]
    fn console_log_includes_letter_clues_and_text() {
        let mut demo = test_demo(1);
        demo.step_round().unwrap();

        let log = demo.log_message();
        assert!(log.contains("Within"));
        assert!(log.contains("Rick Astley"));
        assert!(log.contains("to ShipId"));
    }

    #[test]
    fn initializes_three_ships_at_alternate_corners() {
        let demo = build_scammer_demo().unwrap();

        assert_eq!(demo.enemies.len(), 3);
        assert_eq!(demo.status.getref_fixed_states().roster.len(), 4);
    }
}
