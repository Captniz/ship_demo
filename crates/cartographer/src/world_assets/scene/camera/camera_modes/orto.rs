use bevy::{
    input::mouse::{AccumulatedMouseMotion, MouseWheel},
    prelude::*,
};

use crate::world_assets::scene::{
    camera::{cam_projection::perspective_to_orto, main_cam::MainCamera},
    objects::center_target::CenterTarget,
};

const ORBIT_SENS: f32 = 0.002;
const DISTANCE: f32 = 300.0;

pub fn orto_cam_to_target(
    mouse_motion: Res<AccumulatedMouseMotion>,
    cam: Single<(&mut Transform, &mut Projection), With<MainCamera>>,
    target: Single<&GlobalTransform, With<CenterTarget>>,
    mut setup: Local<bool>,
    mut mouse_wheel: MessageReader<MouseWheel>,
    mut scale: Local<f32>,
) {
    let delta = mouse_motion.delta;

    let orbit_orizz = delta.x * ORBIT_SENS;
    if *scale == 0.0 {
        *scale = 1.0;
    }
    let (mut cam_transform, mut cam_projection) = cam.into_inner();
    let cam_axis = Vec3 {
        x: 10.0,
        y: 8.5,
        z: 10.0,
    }
    .normalize();

    if !*setup {
        cam_transform.translation = target.translation() + cam_axis * DISTANCE;
        *setup = true;
    }

    for event in mouse_wheel.read() {
        *scale *= 1.0 - event.y * 0.1;
        *scale = scale.clamp(0.3, 1.5);
        if let Projection::Orthographic(ortho) = &mut *cam_projection {
            ortho.scale = *scale;
        }
    }
    let pivot = target.translation();
    cam_transform.rotate_around(pivot, Quat::from_rotation_y(-orbit_orizz));
    cam_transform.look_at(target.translation(), Vec3::Y);
    perspective_to_orto(&mut cam_projection);
}
