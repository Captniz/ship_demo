pub mod utils;
pub mod world_assets;

pub use utils::{
    Console, EntityAxes, FreeCam, WorldAxes,
    debug::console::{DebugConsole, console_log},
};
pub use world_assets::{
    common::CommonSystems,
    meta::MetaSystems,
    scene::{
        camera::{SpawnCamLocked, SpawnCamOrto},
        map::{
            SpawnDemoMap, SpawnSeaCameraCulling, SpawnSeaTargetCulling, SpawnSunLight,
            hex_grid::{
                CartographerMap, DemoMapMarker, DemoMapMarkerKind, DemoMapMarkers, MapTerrain,
                MapTile,
            },
        },
        objects::SpawnCenterTarget,
    },
};
