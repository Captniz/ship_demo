//! This crate contains the Chart implementation and helpers.


pub mod generation;
pub mod seeder;

use std::collections::{HashMap, HashSet};

use clues::Clue;
use conformance::GenError;
use geometry::{Cell, DefaultMap, Terrain};
use messages::messages::info_types::Action;
use shared::{Params, Seed, ShipId};
use views::{Rejection, Report, ShipView, SpectatorView};

struct Chart {
    map: DefaultMap,
}

impl conformance::Chart for Chart {
    type ValidatedAction = Action;

    fn generate(seed: Seed, param: &Params) -> Result<Self, GenError> {
        //Verifica :
        // - Dimensione mappa e generazione delle celle con range fissi
        // - Ogni acqua accessibile
        // - Ogni isola accessibile
        todo!()
    }

    fn validate(&self, ship: ShipId, action: &Action) -> Result<Self::ValidatedAction, Rejection> {
        todo!()
    }

    fn apply(&mut self, action: Self::ValidatedAction) {
        todo!()
    }

    fn advance_round(&mut self) -> Vec<Report> {
        todo!()
    }

    fn view_for(&self, ship: ShipId) -> Option<ShipView> {
        todo!()
    }

    fn spectator_view(&self) -> SpectatorView {
        todo!()
    }

    fn outcome(&self) -> Option<messages::harness_prelude::Outcome> {
        todo!()
    }

    fn params(&self) -> Params {
        todo!()
    }

    #[allow(refining_impl_trait)]
    fn map(&self) -> &DefaultMap {
        todo!()
    }

    fn weather_seed(&self) -> Seed {
        todo!()
    }

    fn round(&self) -> shared::Round {
        todo!()
    }

    fn is_sunken(&self, ship_id: ShipId) -> bool {
        todo!()
    }

    fn learn(&mut self, to: ShipId, clues: &[Clue]) {
        todo!()
    }
}
