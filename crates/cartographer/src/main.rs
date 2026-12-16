use bevy::prelude::*;
use p_adv_proj_test::{
    CommonSystems, Console, EntityAxes, FreeCam, MetaSystems, SpawnCamOrto, SpawnCenterTarget,
    SpawnSeaTargetCulling, SpawnSunLight, WorldAxes,
};

#[deny(unsafe_code)]
#[deny(clippy::pedantic)]
#[deny(missing_docs)]
fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(AssetPlugin {
            file_path: format!("{}/assets", env!("CARGO_MANIFEST_DIR")),
            ..default()
        }))
        .add_plugins(CommonSystems)
        .add_plugins(MetaSystems)
        .add_plugins(SpawnSeaTargetCulling)
        .add_plugins(SpawnSunLight)
        .add_plugins(SpawnCenterTarget)
        .add_plugins(SpawnCamOrto)
        //=====================DEBUG
        .add_plugins(FreeCam)
        .add_plugins(Console)
        .add_plugins(EntityAxes)
        .add_plugins(WorldAxes)
        .run();
}
