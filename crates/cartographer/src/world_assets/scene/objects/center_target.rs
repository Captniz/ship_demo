use bevy::prelude::*;

#[derive(Component, Clone, Debug, Default)]
pub struct CenterTarget;

pub fn spawn_center_target(mut commands: Commands) {
    commands.spawn((
        Name::new("Map center"),
        Transform::default(),
        GlobalTransform::default(),
        Visibility::Hidden,
        CenterTarget,
    ));
}
