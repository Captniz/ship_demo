use bevy::app::{App, Plugin, PostUpdate};
use bevy::app::{Startup, Update};

pub mod debug;
use bevy::ecs::schedule::IntoScheduleConfigs;
use debug::console::*;
use debug::entity_axes::*;
use debug::freecam::*;
use debug::world_axes::*;

pub struct FreeCam;

impl Plugin for FreeCam {
    fn build(&self, app: &mut App) {
        app.insert_resource(FreecamSettings {
            speed: 100.0,
            sens: 0.001,
        })
        .insert_resource(EnableFreecam::DISABLED)
        .add_systems(Update, toggle_freecam)
        .add_systems(Update, freecam.run_if(is_freecam_enabled));
    }
}

pub struct Console;

impl Plugin for Console {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, enable_debug_console)
            .add_systems(Update, scroll_debug_console)
            .add_systems(
                PostUpdate,
                follow_latest_console_message.after(bevy::ui::UiSystems::Layout),
            );
    }
}

#[allow(unused)]
pub struct EntityAxes;

impl Plugin for EntityAxes {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, draw_entity_axes);
    }
}

#[allow(unused)]
pub struct WorldAxes;

impl Plugin for WorldAxes {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, draw_world_axes);
    }
}
