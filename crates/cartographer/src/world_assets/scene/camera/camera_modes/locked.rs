use bevy::{input::mouse::AccumulatedMouseMotion, prelude::*};

use crate::world_assets::scene::{
    camera::{cam_projection::orto_to_perspective, main_cam::MainCamera},
    objects::center_target::CenterTarget,
};

const ZOOM_SENS: f32 = 0.035;
const ORBIT_SENS: f32 = 0.002;
const MIN_DIST: f32 = 0.5;
const FOCUS_DIST: f32 = 30.0;
const MAX_DIST: f32 = 60.0;
const TRANSPARENCY_DIST_FACTOR: f32 = 10.0;

#[allow(unused)]
pub fn lock_cam_to_target(
    cam_query: Single<(&mut Transform, &mut Projection), With<MainCamera>>,
    mouse_motion: Res<AccumulatedMouseMotion>,
    keyboard: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    target: Single<(&GlobalTransform, &MeshMaterial3d<StandardMaterial>), With<CenterTarget>>,
    mut is_centering: Local<bool>,
) {
    let (mut cam, mut cam_projection) = cam_query.into_inner();

    let (target_tranform, target_material) = *target;
    let delta = mouse_motion.delta;
    let orbit = delta.x * ORBIT_SENS;
    let distance = delta.y * ZOOM_SENS;
    let pivot = target_tranform.translation();
    let mut mat = materials.get_mut(&target_material.0).unwrap();

    let mut zoom_axis = cam.local_z().as_vec3().normalize();
    zoom_axis.y = 0.0;
    let current_distance = cam.translation.distance(pivot);
    let new_distance = (current_distance + distance).clamp(MIN_DIST, MAX_DIST);

    if keyboard.just_pressed(KeyCode::Space) {
        *is_centering = true;
    }

    if delta.length_squared() > 0.0 {
        *is_centering = false;
    }

    if *is_centering {
        let target_pos = pivot + zoom_axis * FOCUS_DIST;
        let lerp_factor = 1.0 - f32::exp(-FOCUS_DIST * time.delta_secs());

        cam.translation = cam.translation.lerp(target_pos, lerp_factor);

        if cam.translation.distance(target_pos) < 0.05 {
            cam.translation = target_pos;
            *is_centering = false;
        }
    } else {
        cam.translation = pivot + zoom_axis * new_distance;
    }

    mat.base_color
        .set_alpha(((new_distance - 10.0) / TRANSPARENCY_DIST_FACTOR).clamp(0.0, 1.0));
    cam.rotate_around(pivot, Quat::from_rotation_y(-orbit));
    cam.look_at(pivot, Vec3::Y);
    orto_to_perspective(&mut cam_projection);
}
