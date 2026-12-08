//! Camera for the city block: the same rig, eased onto the walker, with right-angle turns.

use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::prelude::*;

use super::{IsometricRig, rig_projection, rig_transform};
use crate::agents::walker::{SPAWN, Walker};

const MIN_ORTHO: f32 = 8.0;
const MAX_ORTHO: f32 = 48.0;

pub(crate) fn block_rig() -> IsometricRig {
    IsometricRig {
        focus: SPAWN + Vec3::Y * 1.2,
        ortho_scale: 14.0,
        distance: 40.0,
        ..IsometricRig::default()
    }
}

/// Flattened camera forward and right. Right is `forward × up`.
pub(crate) fn camera_axes(rig: &IsometricRig) -> (Vec3, Vec3) {
    let camera = rig_transform(rig);
    let mut forward = camera.forward().as_vec3();
    forward.y = 0.0;
    let forward = forward.normalize_or_zero();
    let right = forward.cross(Vec3::Y).normalize_or_zero();
    (forward, right)
}

/// Direction from the focus toward the camera, flattened. Read from [`rig_transform`].
pub(crate) fn camera_planar_offset(rig: &IsometricRig) -> Vec3 {
    let camera = rig_transform(rig);
    let mut to_camera = camera.translation - rig.focus;
    to_camera.y = 0.0;
    to_camera.normalize_or_zero()
}

pub(crate) fn spawn_block_camera(mut commands: Commands) {
    let rig = block_rig();
    commands.spawn((
        Camera3d::default(),
        IsDefaultUiCamera,
        AmbientLight {
            color: Color::srgb(0.75, 0.82, 0.9),
            brightness: 60.0,
            ..default()
        },
        rig_projection(&rig),
        rig_transform(&rig),
    ));
}

pub(crate) fn zoom(mut rig: ResMut<IsometricRig>, scroll: Option<Res<AccumulatedMouseScroll>>) {
    let Some(scroll) = scroll else {
        return;
    };
    if scroll.delta.y == 0.0 {
        return;
    }
    rig.ortho_scale = (rig.ortho_scale - scroll.delta.y).clamp(MIN_ORTHO, MAX_ORTHO);
}

pub(crate) fn follow_walker(
    mut rig: ResMut<IsometricRig>,
    walker: Query<&Transform, With<Walker>>,
    time: Res<Time>,
) {
    let Ok(walker) = walker.single() else {
        return;
    };
    let target = walker.translation + Vec3::Y * 1.2;
    let blend = 1.0 - (-8.0 * time.delta_secs()).exp();
    rig.focus = rig.focus.lerp(target, blend);
}

pub(crate) fn sync_camera(
    rig: Res<IsometricRig>,
    mut cameras: Query<(&mut Transform, &mut Projection), With<Camera3d>>,
) {
    for (mut transform, mut projection) in &mut cameras {
        *transform = rig_transform(&rig);
        if let Projection::Orthographic(ortho) = &mut *projection {
            ortho.scale = rig.ortho_scale;
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Turn {
    Left,
    Right,
}

/// Q orbits the camera toward its left. E orbits it toward its right.
pub(crate) fn turn_yaw(yaw: f32, turn: Turn) -> f32 {
    let step = match turn {
        Turn::Left => -90.0,
        Turn::Right => 90.0,
    };
    (yaw + step).rem_euclid(360.0)
}

pub(crate) fn turn_camera(keys: Res<ButtonInput<KeyCode>>, mut rig: ResMut<IsometricRig>) {
    let mut yaw = rig.yaw_degrees;
    if keys.just_pressed(KeyCode::KeyQ) {
        yaw = turn_yaw(yaw, Turn::Left);
    }
    if keys.just_pressed(KeyCode::KeyE) {
        yaw = turn_yaw(yaw, Turn::Right);
    }
    rig.yaw_degrees = yaw;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::walker::{KeyWish, wish_direction};

    #[test]
    fn flattened_forward_cross_up_is_world_right() {
        let forward = Vec3::new(0.0, 0.0, -1.0);
        let right = forward.cross(Vec3::Y);
        assert!((right - Vec3::X).length() < 1e-4);
    }

    #[test]
    fn q_and_e_orbit_the_camera_by_a_right_angle() {
        let rig = block_rig();
        let (_forward, right) = camera_axes(&rig);
        let mut left = rig;
        left.yaw_degrees = turn_yaw(rig.yaw_degrees, Turn::Left);
        let left_offset = rig_transform(&left).translation - left.focus;
        let left_flat = Vec3::new(left_offset.x, 0.0, left_offset.z).normalize();
        assert!(left_flat.dot(-right) > 0.99);
        let (left_forward, _) = camera_axes(&left);
        assert!(left_forward.dot(right) > 0.99);

        let mut right_rig = rig;
        right_rig.yaw_degrees = turn_yaw(rig.yaw_degrees, Turn::Right);
        let right_offset = rig_transform(&right_rig).translation - right_rig.focus;
        let right_flat = Vec3::new(right_offset.x, 0.0, right_offset.z).normalize();
        assert!(right_flat.dot(right) > 0.99);
        let wish = wish_direction(
            KeyWish {
                forward: false,
                back: false,
                left: false,
                right: true,
            },
            camera_axes(&right_rig).0,
            camera_axes(&right_rig).1,
        );
        assert!(wish.dot(camera_axes(&right_rig).1) > 0.99);
        assert!((turn_yaw(45.0, Turn::Left) - 315.0).abs() < 1e-3);
        assert!((turn_yaw(45.0, Turn::Right) - 135.0).abs() < 1e-3);
    }
}
