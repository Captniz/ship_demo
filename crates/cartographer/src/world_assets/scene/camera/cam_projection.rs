use bevy::{
    camera::{OrthographicProjection, PerspectiveProjection, Projection, ScalingMode},
    utils::default,
};

pub fn perspective_to_orto(cam_projection: &mut Projection) {
    if matches!(cam_projection, Projection::Perspective(_)) {
        *cam_projection = Projection::Orthographic(OrthographicProjection {
            scale: 1.0,
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: 600.0,
            },
            ..OrthographicProjection::default_3d()
        });
    }
}

pub fn orto_to_perspective(cam_projection: &mut Projection) {
    if matches!(cam_projection, Projection::Orthographic(_)) {
        *cam_projection = Projection::Perspective(PerspectiveProjection {
            fov: std::f32::consts::FRAC_PI_2,
            near: 0.1,
            far: 1000.0,
            ..default()
        });
    }
}
