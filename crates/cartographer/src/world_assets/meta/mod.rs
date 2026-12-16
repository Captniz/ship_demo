pub mod lock_cursor;
use bevy::app::{Plugin, Update};
use lock_cursor::*;

pub struct MetaSystems;

impl Plugin for MetaSystems {
    fn build(&self, app: &mut bevy::app::App) {
        app.add_systems(Update, lock_cursor);
    }
}
