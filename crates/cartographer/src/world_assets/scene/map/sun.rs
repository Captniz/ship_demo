use bevy::prelude::*;

use crate::world_assets::scene::camera::main_cam::MainCamera;

const SUN_HEIGHT: f32 = 50.0;

#[derive(Component)]
pub struct SceneSun;

pub fn spawn_sun(mut commands: Commands) {
    commands.spawn((
        Name::new("SceneSun"),
        DirectionalLight {
            illuminance: 30_00.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(0.0, SUN_HEIGHT, 0.0),
        SceneSun,
    ));
}

pub fn follow_camera(
    camera_transform: Single<&GlobalTransform, With<MainCamera>>,
    mut sun_transform: Single<&mut Transform, With<SceneSun>>,
) {
    let camera_position = camera_transform.translation();
    let sun_position = camera_position + Vec3::Y * SUN_HEIGHT;

    **sun_transform =
        Transform::from_translation(sun_position).looking_at(camera_position, Vec3::Y);
}
