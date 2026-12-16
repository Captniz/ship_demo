use bevy::prelude::*;

#[derive(Component, Default, Clone, Copy, Debug)]
pub struct ShowAxes;

#[allow(unused)]
pub fn draw_entity_axes(mut gizmos: Gizmos, query: Query<(&GlobalTransform, &ShowAxes)>) {
    for (transform, _) in &query {
        let origin = transform.translation();
        let rotation = transform.rotation();
        let length = 10.0;

        // X axis: red
        gizmos.line(
            origin,
            origin + rotation * Vec3::X * length,
            Color::srgb(1.0, 0.0, 0.0),
        );

        // Y axis: green
        gizmos.line(
            origin,
            origin + rotation * Vec3::Y * length,
            Color::srgb(0.0, 1.0, 0.0),
        );

        // Z axis: blue
        gizmos.line(
            origin,
            origin + rotation * Vec3::Z * length,
            Color::srgb(0.0, 0.0, 1.0),
        );

        // Forward: local -Z
        let forward = rotation * Vec3::NEG_Z;
        let forward_position = origin + forward * length;

        // Yellow dot at the forward endpoint
        gizmos.sphere(forward_position, 0.08, Color::srgb(1.0, 1.0, 0.0));
    }
}
