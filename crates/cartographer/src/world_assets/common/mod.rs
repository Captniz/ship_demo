pub mod billboard;
use bevy::app::{Plugin, Update};
use billboard::*;

pub struct CommonSystems;

impl Plugin for CommonSystems {
    fn build(&self, app: &mut bevy::app::App) {
        app.add_systems(Update, billboard_rotation);
    }
}
