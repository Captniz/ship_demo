use std::{collections::HashMap, fmt};

use bt_framework::prelude::*;
use clues::Clue;
use geometry::{Cell, Terrain};
use messages::messages::info_types::{Delivered, Letter};
use shared::{IslandId, ShipId};

use super::camper::{FixedStates, VolatileStates};

pub const SCAM_LETTERS_PER_ROUND: usize = 3;
pub const FAKE_CLUES_PER_LETTER: usize = 4;

#[derive(Clone, PartialEq, Debug)]
pub struct HardStates {
    pub ship_los: HashMap<ShipId, Cell>,
    pub target_island: Option<Cell>,
    pub visited_islands: Vec<IslandId>,
    pub moored_at: Option<IslandId>,
    pub rick_cell: Cell,
    pub treasure_estimate: Cell,
    pub inbox: Vec<Delivered>,
    pub outbox: Vec<Letter>,
    pub alliance: Option<ShipId>,
    pub break_alliance_requested: bool,
}

impl Default for HardStates {
    fn default() -> Self {
        Self {
            ship_los: HashMap::new(),
            target_island: None,
            visited_islands: Vec::new(),
            moored_at: None,
            rick_cell: Cell { q: 0, r: 0 },
            treasure_estimate: Cell { q: 0, r: 0 },
            inbox: Vec::new(),
            outbox: Vec::new(),
            alliance: None,
            break_alliance_requested: false,
        }
    }
}

pub type ScammerStatus = Status<VolatileStates, HardStates, FixedStates>;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ScammerBehaviour {
    SendScamLetters,
    BreakAlliance,
    OfferAlliance,
    SailBetweenIslands,
    MoorAtIsland,
}

impl fmt::Display for ScammerBehaviour {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::SendScamLetters => "SEND_SCAM_LETTERS",
            Self::BreakAlliance => "BREAK_ALLIANCE",
            Self::OfferAlliance => "OFFER_ALLIANCE",
            Self::SailBetweenIslands => "SAIL_BETWEEN_ISLANDS",
            Self::MoorAtIsland => "MOOR_AT_ISLAND",
        };
        formatter.write_str(name)
    }
}

const SEND_SCAM_LETTERS: ScammerBehaviour = ScammerBehaviour::SendScamLetters;
const BREAK_ALLIANCE: ScammerBehaviour = ScammerBehaviour::BreakAlliance;
const OFFER_ALLIANCE: ScammerBehaviour = ScammerBehaviour::OfferAlliance;
const SAIL_BETWEEN_ISLANDS: ScammerBehaviour = ScammerBehaviour::SailBetweenIslands;
const MOOR_AT_ISLAND: ScammerBehaviour = ScammerBehaviour::MoorAtIsland;

fn break_alliance_requested(status: &ScammerStatus) -> BTOutcome<ScammerBehaviour> {
    if status.getref_hard_states().break_alliance_requested {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn alliance_offer_is_due(status: &ScammerStatus) -> BTOutcome<ScammerBehaviour> {
    let hard = status.getref_hard_states();
    let volatile = status.getref_volatile_states();
    if hard.alliance.is_none()
        && volatile.round > 0
        && volatile.round.is_multiple_of(5)
        && !hard.ship_los.is_empty()
    {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn is_moored(status: &ScammerStatus) -> BTOutcome<ScammerBehaviour> {
    if status.getref_hard_states().moored_at.is_some() {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn has_island_target(status: &ScammerStatus) -> BTOutcome<ScammerBehaviour> {
    if status.getref_hard_states().target_island.is_some() {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn is_at_target_island(status: &ScammerStatus) -> BTOutcome<ScammerBehaviour> {
    let hard = status.getref_hard_states();
    let position = status.getref_volatile_states().position;
    if hard.target_island.is_some_and(|island| {
        island
            .neighbours()
            .into_iter()
            .any(|coast| coast == position)
    }) {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

pub fn gen_scammer(
    status: ScammerStatus,
) -> impl FnMut(ScammerStatus) -> Option<Vec<ScammerBehaviour>> {
    let mut brain = generate_brain!(
        status,
        SEQ{
            ACT[SEND_SCAM_LETTERS],
            IF{
                break_alliance_requested,
                ACT[BREAK_ALLIANCE],
                IF{
                    alliance_offer_is_due,
                    ACT[OFFER_ALLIANCE],
                    IF{
                        is_moored,
                        ACT[SAIL_BETWEEN_ISLANDS],
                        IF{
                            has_island_target,
                            IF{is_at_target_island, ACT[MOOR_AT_ISLAND], ACT[SAIL_BETWEEN_ISLANDS]},
                            ACT[SAIL_BETWEEN_ISLANDS]
                        }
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

pub fn scam_letters(status: &ScammerStatus) -> Vec<Letter> {
    let hard = status.getref_hard_states();
    let fixed = status.getref_fixed_states();
    let volatile = status.getref_volatile_states();
    let mut recipients = fixed
        .roster
        .iter()
        .copied()
        .filter(|ship| *ship != fixed.ship)
        .collect::<Vec<_>>();
    recipients.sort_by_key(|ship| {
        let mut value = fixed.weather_seed ^ (ship.0 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        value ^= value >> 30;
        value = value.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        value ^= value >> 27;
        value
    });
    recipients.truncate(SCAM_LETTERS_PER_ROUND);
    if !recipients.is_empty() {
        let rotation = volatile.round as usize % recipients.len();
        recipients.rotate_left(rotation);
    }

    let clues = vec![
        Clue::Within {
            centre: hard.rick_cell,
            radius: 0,
        };
        FAKE_CLUES_PER_LETTER
    ];
    recipients
        .into_iter()
        .map(|to| Letter {
            to,
            clues: clues.clone(),
            text: "Rick Astley - Never Gonna Give You Up. You have been rickrolled.".to_owned(),
        })
        .collect()
}

pub fn closest_visible_ship_to_estimate(status: &ScammerStatus) -> Option<ShipId> {
    let hard = status.getref_hard_states();
    hard.ship_los
        .iter()
        .min_by_key(|(ship, position)| {
            (
                position.distance(hard.treasure_estimate),
                status
                    .getref_volatile_states()
                    .position
                    .distance(**position),
                **ship,
            )
        })
        .map(|(ship, _)| *ship)
}

pub fn coast_is_clear(map: &HashMap<Cell, Terrain>, island: Cell, position: Cell) -> Option<Cell> {
    island
        .neighbours()
        .into_iter()
        .filter(|cell| map.get(cell) == Some(&Terrain::Clear))
        .min_by_key(|cell| (position.distance(*cell), *cell))
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    use clues::Clue;
    use geometry::{Cell, Terrain};
    use messages::messages::info_types::Letter;
    use shared::{IslandId, ShipId};

    use super::{
        HardStates, ScammerBehaviour, ScammerStatus, closest_visible_ship_to_estimate, gen_scammer,
        scam_letters,
    };
    use crate::ship_btrees::camper::{FixedStates, VolatileStates};

    fn status(round: u32) -> ScammerStatus {
        let rick_cell = Cell { q: 1, r: 0 };
        let island = Cell { q: 2, r: 0 };
        let mut hard = HardStates {
            rick_cell,
            treasure_estimate: Cell { q: 3, r: 0 },
            ..HardStates::default()
        };
        hard.ship_los.insert(ShipId(1), Cell { q: 1, r: 1 });
        hard.ship_los.insert(ShipId(2), Cell { q: 4, r: 0 });
        ScammerStatus::new(
            VolatileStates {
                position: Cell { q: 0, r: 0 },
                round,
            },
            hard,
            FixedStates {
                ship: ShipId(0),
                roster: vec![ShipId(0), ShipId(1), ShipId(2), ShipId(3)],
                params: Default::default(),
                map: HashMap::from([
                    (Cell { q: 0, r: 0 }, Terrain::Clear),
                    (rick_cell, Terrain::Clear),
                    (island, Terrain::Island(IslandId(0))),
                    (Cell { q: 1, r: 1 }, Terrain::Clear),
                    (Cell { q: 4, r: 0 }, Terrain::Clear),
                ]),
                weather_seed: 7,
            },
        )
    }

    #[test]
    fn sends_three_letters_to_three_distinct_enemy_ships_with_four_decoy_clues() {
        let status = status(1);
        let letters = scam_letters(&status);
        let recipients = letters
            .iter()
            .map(|letter| letter.to)
            .collect::<HashSet<_>>();
        let decoy = status.getref_hard_states().rick_cell;
        let actual_treasure = Cell { q: 4, r: 0 };

        assert_eq!(letters.len(), 3);
        assert_eq!(recipients.len(), 3);
        assert!(!recipients.contains(&ShipId(0)));
        assert!(letters.iter().all(|letter| letter.clues.len() == 4));
        assert!(letters.iter().all(|letter| {
            letter.clues.iter().all(|clue| {
                *clue
                    == Clue::Within {
                        centre: decoy,
                        radius: 0,
                    }
                    && clue.holds(decoy)
                    && !clue.holds(actual_treasure)
            })
        }));
    }

    #[test]
    fn letter_recipient_order_rotates_between_rounds() {
        let round_one = scam_letters(&status(1));
        let round_two = scam_letters(&status(2));

        assert_ne!(
            round_one.iter().map(|letter| letter.to).collect::<Vec<_>>(),
            round_two.iter().map(|letter| letter.to).collect::<Vec<_>>()
        );
    }

    #[test]
    fn alliance_offer_is_due_every_fifth_round_when_a_ship_is_visible() {
        let initial = status(5);
        let mut brain = gen_scammer(initial.clone());

        assert_eq!(
            brain(initial),
            Some(vec![
                ScammerBehaviour::SendScamLetters,
                ScammerBehaviour::OfferAlliance
            ])
        );
    }

    #[test]
    fn sends_letters_while_breaking_an_alliance() {
        let mut initial = status(1);
        let mut hard = initial.getref_hard_states().clone();
        hard.alliance = Some(ShipId(2));
        hard.break_alliance_requested = true;
        initial = ScammerStatus::new(
            initial.getref_volatile_states().clone(),
            hard,
            initial.getref_fixed_states().clone(),
        );
        let mut brain = gen_scammer(initial.clone());

        assert_eq!(
            brain(initial),
            Some(vec![
                ScammerBehaviour::SendScamLetters,
                ScammerBehaviour::BreakAlliance
            ])
        );
    }

    #[test]
    fn selects_visible_ship_nearest_the_treasure_estimate() {
        assert_eq!(
            closest_visible_ship_to_estimate(&status(0)),
            Some(ShipId(2))
        );
    }

    #[test]
    fn letter_text_stays_inside_the_protocol_limit() {
        let letters: Vec<Letter> = scam_letters(&status(0));
        assert!(
            letters
                .iter()
                .all(|letter| letter.text.chars().count() <= 256)
        );
    }
}
