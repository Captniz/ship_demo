use bevy::{camera::primitives::Frustum, prelude::*};

#[derive(Component, Clone, Debug, Default)]
pub struct MainCamera;

pub fn spawn_main_camera(mut commands: Commands) {
    commands.spawn((
        Name::new("MainCam"),
        Camera3d::default(),
        MainCamera,
        Projection::Perspective(PerspectiveProjection {
            fov: std::f32::consts::FRAC_PI_2,
            near: 0.1,
            far: 1000.0,
            ..default()
        }),
        Transform::from_xyz(0.0, 10.0, 0.0),
        Frustum::default(),
    ));
}
