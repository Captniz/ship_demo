pub mod hex_grid;
pub mod sun;

use bevy::{camera::visibility::VisibilitySystems, prelude::*};
use hex_grid::*;
use sun::*;

pub struct SpawnSeaCameraCulling;
impl Plugin for SpawnSeaCameraCulling {
    fn build(&self, app: &mut App) {
        app.init_resource::<HexCellMap>()
            .init_resource::<CartographerMap>()
            //.init_resource::<resources::PreviousCamAxial>()
            .add_systems(Startup, spawn_hexgrid)
            .add_systems(
                PostUpdate,
                cull_distant_hexes_maincam.after(VisibilitySystems::CheckVisibility),
            );
    }
}

pub struct SpawnSeaTargetCulling;
impl Plugin for SpawnSeaTargetCulling {
    fn build(&self, app: &mut App) {
        app.init_resource::<HexCellMap>()
            .init_resource::<CartographerMap>()
            //.init_resource::<resources::PreviousCamAxial>()
            .add_systems(Startup, spawn_hexgrid)
            .add_systems(
                PostUpdate,
                cull_distant_hexes_centertarget.after(VisibilitySystems::CheckVisibility),
            );
    }
}

pub struct SpawnDemoMap;

impl Plugin for SpawnDemoMap {
    fn build(&self, app: &mut App) {
        app.init_resource::<HexCellMap>()
            .init_resource::<CartographerMap>()
            .init_resource::<DemoMapMarkers>()
            .add_systems(Startup, spawn_hexgrid)
            .add_systems(Startup, prepare_demo_marker_assets)
            .add_systems(Update, (rebuild_hexgrid, sync_demo_markers));
    }
}

pub struct SpawnSunLight;

impl Plugin for SpawnSunLight {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_sun)
            .add_systems(Update, follow_camera);
    }
}
