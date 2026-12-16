pub mod cam_projection;
pub mod camera_modes;
pub mod main_cam;

use bevy::{
    app::{App, Plugin, Startup, Update},
    ecs::schedule::IntoScheduleConfigs,
};
use camera_modes::locked::*;
use camera_modes::orto::*;
use main_cam::*;

use crate::utils::debug;

#[allow(unused)]
pub struct SpawnCamLocked;

impl Plugin for SpawnCamLocked {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_main_camera).add_systems(
            Update,
            lock_cam_to_target.run_if(debug::freecam::is_freecam_disabled),
        );
    }
}

#[allow(unused)]
pub struct SpawnCamOrto;

impl Plugin for SpawnCamOrto {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_main_camera).add_systems(
            Update,
            orto_cam_to_target.run_if(debug::freecam::is_freecam_disabled),
        );
    }
}
