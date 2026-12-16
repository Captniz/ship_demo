use bevy::{input::mouse::AccumulatedMouseMotion, prelude::*};

use crate::{
    utils::debug::console::*,
    world_assets::scene::camera::{cam_projection::orto_to_perspective, main_cam::MainCamera},
};

#[derive(Resource)]
pub struct FreecamSettings {
    pub speed: f32,
    pub sens: f32,
}

#[derive(Resource)]
pub enum EnableFreecam {
    ENABLED,
    DISABLED,
}

pub fn is_freecam_enabled(status: Res<EnableFreecam>) -> bool {
    match *status {
        EnableFreecam::ENABLED => true,
        EnableFreecam::DISABLED => false,
    }
}

pub fn is_freecam_disabled(status: Res<EnableFreecam>) -> bool {
    match *status {
        EnableFreecam::ENABLED => false,
        EnableFreecam::DISABLED => true,
    }
}

pub fn toggle_freecam(
    mut freecam_state: ResMut<EnableFreecam>,
    keyboard: Res<ButtonInput<KeyCode>>,
    console: Query<Entity, With<DebugConsole>>,
    mut commands: Commands,
) {
    if keyboard.just_pressed(KeyCode::F1) {
        match *freecam_state {
            EnableFreecam::ENABLED => {
                *freecam_state = EnableFreecam::DISABLED;
                console_log(
                    "Freecam Disabled",
                    Color::linear_rgb(0.6, 0.6, 0.1),
                    &mut commands,
                    &console,
                );
            }
            EnableFreecam::DISABLED => {
                *freecam_state = EnableFreecam::ENABLED;
                console_log(
                    "Freecam Enabled",
                    Color::linear_rgb(0.6, 0.6, 0.1),
                    &mut commands,
                    &console,
                );
            }
        }
    }
}

pub fn freecam(
    mut freecam_settings: ResMut<FreecamSettings>,
    mouse_motion: Res<AccumulatedMouseMotion>,
    time: Res<Time>,
    cam_query: Single<(&mut Transform, &mut Projection), With<MainCamera>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    console: Query<Entity, With<DebugConsole>>,
    mut commands: Commands,
    mut walk_speed: Local<f32>,
) {
    let (mut camera_transform, mut cam_projection) = cam_query.into_inner();

    if keyboard.just_pressed(KeyCode::ArrowUp) {
        freecam_settings.speed += 30.0;

        console_log(
            format!("Cam Speed Up {}", freecam_settings.speed).as_str(),
            Color::WHITE,
            &mut commands,
            &console,
        );
    }

    if keyboard.pressed(KeyCode::ShiftLeft) {
        freecam_settings.speed = *walk_speed * 3.0;
    } else {
        *walk_speed = freecam_settings.speed;
    }
    if keyboard.just_released(KeyCode::ShiftLeft) {
        freecam_settings.speed /= 3.0;
    }

    if keyboard.just_pressed(KeyCode::ArrowDown) {
        freecam_settings.speed -= 30.0;

        console_log(
            format!("Cam Speed Down {}", freecam_settings.speed).as_str(),
            Color::WHITE,
            &mut commands,
            &console,
        );
    }
    if keyboard.just_pressed(KeyCode::ArrowRight) {
        freecam_settings.sens = freecam_settings.sens + 0.0005f32;

        console_log(
            format!("Cam Sens Up {}", freecam_settings.sens).as_str(),
            Color::WHITE,
            &mut commands,
            &console,
        );
    }
    if keyboard.just_pressed(KeyCode::ArrowLeft) {
        freecam_settings.sens = freecam_settings.sens - 0.0005f32;

        console_log(
            format!("Cam Sens Down {}", freecam_settings.sens).as_str(),
            Color::WHITE,
            &mut commands,
            &console,
        );
    }

    let mut direction = Vec3::ZERO;

    if keyboard.pressed(KeyCode::KeyW) {
        direction -= camera_transform.local_z().as_vec3().normalize();
        console_log(
            format!(
                "[X: {} | Y: {} | Z: {}]",
                camera_transform.translation.x,
                camera_transform.translation.y,
                camera_transform.translation.z
            )
            .as_str(),
            Color::WHITE,
            &mut commands,
            &console,
        );
    }
    if keyboard.pressed(KeyCode::KeyS) {
        direction += camera_transform.local_z().as_vec3().normalize();
        console_log(
            format!(
                "[X: {} | Y: {} | Z: {}]",
                camera_transform.translation.x,
                camera_transform.translation.y,
                camera_transform.translation.z
            )
            .as_str(),
            Color::WHITE,
            &mut commands,
            &console,
        );
    }
    if keyboard.pressed(KeyCode::KeyA) {
        direction -= camera_transform.local_x().as_vec3().normalize();
        console_log(
            format!(
                "[X: {} | Y: {} | Z: {}]",
                camera_transform.translation.x,
                camera_transform.translation.y,
                camera_transform.translation.z
            )
            .as_str(),
            Color::WHITE,
            &mut commands,
            &console,
        );
    }
    if keyboard.pressed(KeyCode::KeyD) {
        direction += camera_transform.local_x().as_vec3().normalize();
        console_log(
            format!(
                "[X: {} | Y: {} | Z: {}]",
                camera_transform.translation.x,
                camera_transform.translation.y,
                camera_transform.translation.z
            )
            .as_str(),
            Color::WHITE,
            &mut commands,
            &console,
        );
    }

    if direction != Vec3::ZERO {
        camera_transform.translation +=
            direction.normalize() * freecam_settings.speed * time.delta_secs();
    }

    let delta = mouse_motion.delta;

    let (yaw, pitch, roll) = camera_transform.rotation.to_euler(EulerRot::YXZ);

    let yaw = yaw - delta.x * freecam_settings.sens;
    let pitch = (pitch - delta.y * freecam_settings.sens).clamp(
        -std::f32::consts::FRAC_PI_2 + 0.01,
        std::f32::consts::FRAC_PI_2 - 0.01,
    );

    camera_transform.rotation = Quat::from_euler(EulerRot::YXZ, yaw, pitch, roll);
    orto_to_perspective(&mut cam_projection);
}
