pub mod center_target;
use bevy::app::{Plugin, Startup};
use center_target::*;

pub struct SpawnCenterTarget;

impl Plugin for SpawnCenterTarget {
    fn build(&self, app: &mut bevy::app::App) {
        app.add_systems(Startup, spawn_center_target);
    }
}
