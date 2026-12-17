use std::{
    collections::{HashMap, HashSet},
    fmt,
};

use bt_framework::prelude::*;
use clues::Clue;
use geometry::Cell;
use messages::messages::info_types::Letter;
use shared::{IslandId, Round, ShipId};

use super::camper::{FixedStates, VolatileStates};

pub const SCAM_LETTERS_PER_ROUND: usize = 3;
pub const FAKE_CLUES_PER_LETTER: usize = 4;
pub const ACE_ENDGAME_ROUND: Round = 300;

#[derive(Clone, PartialEq, Debug)]
pub struct HardStates {
    pub ship_los: HashMap<ShipId, Cell>,
    pub enemy_hulls: HashMap<ShipId, u32>,
    pub hull: u32,
    pub max_hull: u32,
    pub ally: Option<ShipId>,
    pub target_ship: Option<ShipId>,
    pub target_position: Option<Cell>,
    pub target_island: Option<Cell>,
    pub visited_islands: HashSet<IslandId>,
    pub clue_islands: HashSet<IslandId>,
    pub enemy_visited_islands: HashMap<ShipId, HashSet<IslandId>>,
    pub stalking_started_round: Option<Round>,
    pub rick_cell: Cell,
    pub outbox: Vec<Letter>,
}

impl Default for HardStates {
    fn default() -> Self {
        Self {
            ship_los: HashMap::new(),
            enemy_hulls: HashMap::new(),
            hull: 2,
            max_hull: 3,
            ally: None,
            target_ship: None,
            target_position: None,
            target_island: None,
            visited_islands: HashSet::new(),
            clue_islands: HashSet::new(),
            enemy_visited_islands: HashMap::new(),
            stalking_started_round: None,
            rick_cell: Cell { q: 0, r: 0 },
            outbox: Vec::new(),
        }
    }
}

pub type AceStatus = Status<VolatileStates, HardStates, FixedStates>;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum AceBehaviour {
    SendScamLetters,
    Explorer,
    Survivor,
    Pirate,
    Stalker,
    Traitor,
    Ally,
}

impl fmt::Display for AceBehaviour {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::SendScamLetters => "SEND_SCAM_LETTERS",
            Self::Explorer => "EXPLORER",
            Self::Survivor => "SURVIVOR",
            Self::Pirate => "PIRATE",
            Self::Stalker => "STALKER",
            Self::Traitor => "TRAITOR",
            Self::Ally => "ALLY",
        };
        formatter.write_str(name)
    }
}

const SEND_SCAM_LETTERS: AceBehaviour = AceBehaviour::SendScamLetters;
const EXPLORER: AceBehaviour = AceBehaviour::Explorer;
const SURVIVOR: AceBehaviour = AceBehaviour::Survivor;
const PIRATE: AceBehaviour = AceBehaviour::Pirate;
const STALKER: AceBehaviour = AceBehaviour::Stalker;
const TRAITOR: AceBehaviour = AceBehaviour::Traitor;
const ALLY: AceBehaviour = AceBehaviour::Ally;

fn game_almost_over(status: &AceStatus) -> BTOutcome<AceBehaviour> {
    if status.getref_volatile_states().round >= ACE_ENDGAME_ROUND {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn low_life(status: &AceStatus) -> BTOutcome<AceBehaviour> {
    if status.getref_hard_states().hull <= 1 {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn ship_is_in_view(status: &AceStatus) -> BTOutcome<AceBehaviour> {
    let hard = status.getref_hard_states();
    if hard
        .ship_los
        .keys()
        .any(|ship| hard.enemy_hulls.get(ship).is_some_and(|hull| *hull > 0))
    {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn visible_enemy_is_weaker(status: &AceStatus) -> BTOutcome<AceBehaviour> {
    let hard = status.getref_hard_states();
    let volatile = status.getref_volatile_states();
    let weaker = hard
        .ship_los
        .iter()
        .filter_map(|(ship, position)| {
            hard.enemy_hulls
                .get(ship)
                .filter(|hull| **hull > 0)
                .map(|hull| (ship, *position, *hull))
        })
        .min_by_key(|(ship, position, hull)| (*hull, volatile.position.distance(*position), **ship))
        .is_some_and(|(_, _, hull)| hull < hard.hull);
    if weaker {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn has_ally(status: &AceStatus) -> BTOutcome<AceBehaviour> {
    if status.getref_hard_states().ally.is_some() {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

fn enemies_remain(status: &AceStatus) -> BTOutcome<AceBehaviour> {
    if status
        .getref_hard_states()
        .enemy_hulls
        .values()
        .any(|hull| *hull > 0)
    {
        BTOutcome::Success
    } else {
        BTOutcome::Failure
    }
}

pub fn gen_ace(status: AceStatus) -> impl FnMut(AceStatus) -> Option<Vec<AceBehaviour>> {
    let mut brain = generate_brain!(
        status,
        SEQ{
            ACT[SEND_SCAM_LETTERS],
            IF{
                game_almost_over,
                ACT[EXPLORER],
                IF{
                    low_life,
                    ACT[SURVIVOR],
                    IF{
                        ship_is_in_view,
                        IF{visible_enemy_is_weaker, ACT[PIRATE], ACT[STALKER]},
                        IF{
                            has_ally,
                            ACT[TRAITOR],
                            IF{enemies_remain, ACT[ALLY], ACT[EXPLORER]}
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

pub fn scam_letters(status: &AceStatus) -> Vec<Letter> {
    let hard = status.getref_hard_states();
    let fixed = status.getref_fixed_states();
    let volatile = status.getref_volatile_states();
    let mut recipients = fixed
        .roster
        .iter()
        .copied()
        .filter(|ship| {
            *ship != fixed.ship && hard.enemy_hulls.get(ship).is_some_and(|hull| *hull > 0)
        })
        .collect::<Vec<_>>();
    recipients.sort_by_key(|ship| {
        let mut value = fixed.weather_seed ^ u64::from(ship.0).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        value ^= value >> 30;
        value = value.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        value ^= value >> 27;
        value
    });
    if !recipients.is_empty() {
        let recipient_count = recipients.len();
        recipients
            .rotate_left((volatile.round as usize * SCAM_LETTERS_PER_ROUND) % recipient_count);
    }
    recipients.truncate(SCAM_LETTERS_PER_ROUND);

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
            text: "Rick Astley - Never Gonna Give You Up. These clues lead to the Rick Cell."
                .to_owned(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    use geometry::{Cell, Terrain};
    use shared::{IslandId, ShipId};

    use super::{AceBehaviour, AceStatus, HardStates, gen_ace, scam_letters};
    use crate::ship_btrees::camper::{FixedStates, VolatileStates};

    fn status() -> AceStatus {
        let me = ShipId(0);
        let enemy_one = ShipId(1);
        let enemy_two = ShipId(2);
        let enemy_three = ShipId(3);
        let mut hard = HardStates {
            rick_cell: Cell { q: 1, r: 0 },
            enemy_hulls: HashMap::from([(enemy_one, 2), (enemy_two, 2), (enemy_three, 2)]),
            ..HardStates::default()
        };
        hard.ship_los.insert(enemy_one, Cell { q: 2, r: 0 });
        AceStatus::new(
            VolatileStates {
                position: Cell { q: 0, r: 0 },
                round: 1,
            },
            hard,
            FixedStates {
                ship: me,
                roster: vec![me, enemy_one, enemy_two, enemy_three],
                params: Default::default(),
                map: HashMap::from([
                    (Cell { q: 0, r: 0 }, Terrain::Clear),
                    (Cell { q: 1, r: 0 }, Terrain::Clear),
                    (Cell { q: 2, r: 0 }, Terrain::Clear),
                    (Cell { q: 2, r: 1 }, Terrain::Island(IslandId(0))),
                ]),
                weather_seed: 7,
            },
        )
    }

    #[test]
    fn explorer_starts_at_round_300_and_takes_priority_over_low_life() {
        let mut initial = status();
        let mut hard = initial.getref_hard_states().clone();
        hard.hull = 1;
        let mut volatile = initial.getref_volatile_states().clone();
        volatile.round = 299;
        initial = AceStatus::new(
            volatile.clone(),
            hard,
            initial.getref_fixed_states().clone(),
        );
        let mut brain = gen_ace(initial.clone());

        assert_eq!(
            brain(initial.clone()),
            Some(vec![AceBehaviour::SendScamLetters, AceBehaviour::Survivor])
        );

        volatile.round = 300;
        initial = AceStatus::new(
            volatile,
            initial.getref_hard_states().clone(),
            initial.getref_fixed_states().clone(),
        );
        assert_eq!(
            brain(initial),
            Some(vec![AceBehaviour::SendScamLetters, AceBehaviour::Explorer])
        );
    }

    #[test]
    fn low_life_precedes_combat_and_ally_modes() {
        let mut initial = status();
        let mut hard = initial.getref_hard_states().clone();
        hard.hull = 1;
        hard.ally = Some(ShipId(2));
        hard.enemy_hulls.insert(ShipId(1), 1);
        initial = AceStatus::new(
            initial.getref_volatile_states().clone(),
            hard,
            initial.getref_fixed_states().clone(),
        );
        let mut brain = gen_ace(initial.clone());

        assert_eq!(
            brain(initial),
            Some(vec![AceBehaviour::SendScamLetters, AceBehaviour::Survivor])
        );
    }

    #[test]
    fn selects_pirate_for_a_weaker_visible_enemy_and_stalker_otherwise() {
        let mut initial = status();
        let mut brain = gen_ace(initial.clone());
        assert_eq!(
            brain(initial.clone()),
            Some(vec![AceBehaviour::SendScamLetters, AceBehaviour::Stalker])
        );

        let mut hard = initial.getref_hard_states().clone();
        hard.enemy_hulls.insert(ShipId(1), 1);
        initial = AceStatus::new(
            initial.getref_volatile_states().clone(),
            hard,
            initial.getref_fixed_states().clone(),
        );
        assert_eq!(
            brain(initial),
            Some(vec![AceBehaviour::SendScamLetters, AceBehaviour::Pirate])
        );
    }

    #[test]
    fn fake_letters_cover_every_living_enemy_with_four_decoy_clues() {
        let status = status();
        let letters = scam_letters(&status);
        assert_eq!(letters.len(), 3);
        assert!(letters.iter().all(|letter| letter.clues.len() == 4));
        assert!(letters.iter().all(|letter| letter.to != ShipId(0)));
        assert!(letters.iter().all(|letter| {
            letter.clues.iter().all(|clue| {
                *clue
                    == clues::Clue::Within {
                        centre: status.getref_hard_states().rick_cell,
                        radius: 0,
                    }
            })
        }));
    }

    #[test]
    fn recipient_rotation_covers_more_ships_than_the_message_limit() {
        let mut initial = status();
        let mut hard = initial.getref_hard_states().clone();
        hard.enemy_hulls.insert(ShipId(4), 2);
        let mut fixed = initial.getref_fixed_states().clone();
        fixed.roster.push(ShipId(4));
        let mut recipients = HashSet::new();
        for round in 0..4 {
            let mut volatile = initial.getref_volatile_states().clone();
            volatile.round = round;
            initial = AceStatus::new(volatile, hard.clone(), fixed.clone());
            let letters = scam_letters(&initial);
            assert_eq!(letters.len(), 3);
            recipients.extend(letters.into_iter().map(|letter| letter.to));
        }
        assert_eq!(recipients.len(), 4);
    }

    #[test]
    fn selects_traitor_ally_or_explorer_when_no_ship_is_visible() {
        let initial = status();
        let mut hard = initial.getref_hard_states().clone();
        hard.ship_los.clear();
        let mut brain = gen_ace(AceStatus::new(
            initial.getref_volatile_states().clone(),
            hard.clone(),
            initial.getref_fixed_states().clone(),
        ));
        let without_ally = AceStatus::new(
            initial.getref_volatile_states().clone(),
            hard.clone(),
            initial.getref_fixed_states().clone(),
        );
        assert_eq!(
            brain(without_ally.clone()),
            Some(vec![AceBehaviour::SendScamLetters, AceBehaviour::Ally])
        );

        hard.ally = Some(ShipId(1));
        let with_ally = AceStatus::new(
            without_ally.getref_volatile_states().clone(),
            hard,
            without_ally.getref_fixed_states().clone(),
        );
        assert_eq!(
            brain(with_ally),
            Some(vec![AceBehaviour::SendScamLetters, AceBehaviour::Traitor])
        );

        let mut no_enemies_hard = initial.getref_hard_states().clone();
        no_enemies_hard.ship_los.clear();
        no_enemies_hard.enemy_hulls.clear();
        let no_enemies = AceStatus::new(
            initial.getref_volatile_states().clone(),
            no_enemies_hard,
            initial.getref_fixed_states().clone(),
        );
        assert_eq!(
            brain(no_enemies),
            Some(vec![AceBehaviour::SendScamLetters, AceBehaviour::Explorer])
        );
    }
}
