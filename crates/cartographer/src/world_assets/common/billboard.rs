use bevy::{light::NotShadowCaster, prelude::*};

use crate::world_assets::scene::camera::main_cam::MainCamera;

#[derive(Component, Clone, Debug, Default)]
pub struct BillBoard;

#[derive(Bundle, Default)]
pub struct BillBoardComponent {
    pub bill: BillBoard,
    pub shadowcaster: NotShadowCaster,
    pub mesh: Mesh3d,
    pub material: MeshMaterial3d<StandardMaterial>,
    pub transform: Transform,
}

pub fn billboard_rotation(
    time: Res<Time>,
    camera_transform: Single<&GlobalTransform, With<MainCamera>>,
    mut billboard_query: Query<&mut Transform, (With<BillBoard>, Without<MainCamera>)>,
) {
    let camera_position = camera_transform.translation();
    let speed = 45.0;

    for mut transform in &mut billboard_query {
        let target_rotation = Transform::from_translation(transform.translation)
            .looking_at(camera_position, Vec3::NEG_Y)
            .rotation;

        let factor = (speed * time.delta_secs()).min(1.0);
        transform.rotation = transform.rotation.slerp(target_rotation, factor);
    }
}
