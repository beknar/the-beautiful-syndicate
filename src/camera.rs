pub mod block;

use bevy::camera::ScalingMode;
use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::prelude::*;

const MIN_ORTHO_SCALE: f32 = 6.0;
const MAX_ORTHO_SCALE: f32 = 24.0;
const FOCUS_EASE: f32 = 8.0;

/// Fixed Syndicate view. Yaw and pitch stay at these values for the whole mission.
#[derive(Resource, Clone, Copy, Debug)]
pub struct IsometricRig {
    pub yaw_degrees: f32,
    pub pitch_degrees: f32,
    pub distance: f32,
    pub ortho_scale: f32,
    pub focus: Vec3,
}

impl Default for IsometricRig {
    fn default() -> Self {
        Self {
            yaw_degrees: 45.0,
            pitch_degrees: 35.0,
            distance: 40.0,
            ortho_scale: 12.0,
            focus: Vec3::ZERO,
        }
    }
}

#[derive(Component)]
pub struct IsometricCamera;

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<IsometricRig>()
            .add_systems(Startup, spawn_camera)
            .add_systems(Update, (zoom_camera, ease_focus, sync_camera).chain());
    }
}

/// Offset from the focus. Pitch is elevation above the horizontal plane.
pub fn rig_transform(rig: &IsometricRig) -> Transform {
    let yaw = rig.yaw_degrees.to_radians();
    let pitch = rig.pitch_degrees.to_radians();
    let distance = rig.distance;
    let offset = Vec3::new(
        distance * pitch.cos() * yaw.sin(),
        distance * pitch.sin(),
        distance * pitch.cos() * yaw.cos(),
    );
    Transform::from_translation(rig.focus + offset).looking_at(rig.focus, Vec3::Y)
}

/// Orthographic projection. `ortho_scale` is the visible world height.
pub fn rig_projection(rig: &IsometricRig) -> Projection {
    Projection::Orthographic(OrthographicProjection {
        scale: rig.ortho_scale,
        near: 0.1,
        far: 400.0,
        scaling_mode: ScalingMode::FixedVertical {
            viewport_height: 1.0,
        },
        ..OrthographicProjection::default_3d()
    })
}

/// `point` is inside the orthographic view. `aspect` is window width / height.
///
/// The axes come from [`rig_transform`], the same camera the game draws with.
pub fn frame_contains(rig: &IsometricRig, point: Vec3, aspect: f32) -> bool {
    let camera = rig_transform(rig);
    let delta = point - rig.focus;
    let half_height = rig.ortho_scale * 0.5;
    let half_width = half_height * aspect;
    camera.right().dot(delta).abs() <= half_width && camera.up().dot(delta).abs() <= half_height
}

fn spawn_camera(mut commands: Commands, rig: Res<IsometricRig>) {
    commands.spawn((
        IsometricCamera,
        Camera3d::default(),
        IsDefaultUiCamera,
        AmbientLight {
            color: Color::srgb(0.75, 0.84, 0.9),
            brightness: 280.0,
            ..default()
        },
        rig_projection(&rig),
        rig_transform(&rig),
    ));
    commands.spawn((
        DirectionalLight {
            illuminance: 50_000.0,
            ..default()
        },
        Transform::from_xyz(12.0, 24.0, 12.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

fn zoom_camera(mut rig: ResMut<IsometricRig>, scroll: Option<Res<AccumulatedMouseScroll>>) {
    let Some(scroll) = scroll else {
        return;
    };
    if scroll.delta.y == 0.0 {
        return;
    }
    rig.ortho_scale = (rig.ortho_scale - scroll.delta.y).clamp(MIN_ORTHO_SCALE, MAX_ORTHO_SCALE);
}

fn ease_focus(
    mut rig: ResMut<IsometricRig>,
    selected: Query<&Transform, With<crate::components::Selection>>,
    time: Res<Time>,
) {
    let mut sum = Vec3::ZERO;
    let mut count = 0;
    for transform in &selected {
        sum += transform.translation;
        count += 1;
    }
    if count == 0 {
        return;
    }
    let target = sum / count as f32;
    let blend = 1.0 - (-FOCUS_EASE * time.delta_secs()).exp();
    rig.focus = rig.focus.lerp(target, blend);
}

fn sync_camera(
    rig: Res<IsometricRig>,
    mut cameras: Query<(&mut Transform, &mut Projection), With<IsometricCamera>>,
) {
    for (mut transform, mut projection) in &mut cameras {
        *transform = rig_transform(&rig);
        if let Projection::Orthographic(ortho) = &mut *projection {
            ortho.scale = rig.ortho_scale;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_rig_looks_down_at_the_focus() {
        let rig = IsometricRig::default();
        let transform = rig_transform(&rig);
        assert!(transform.translation.y > rig.focus.y);
        let to_focus = (rig.focus - transform.translation).normalize();
        assert!(transform.forward().dot(to_focus) > 0.99);

        let Projection::Orthographic(projection) = rig_projection(&rig) else {
            panic!("rig projection is orthographic");
        };
        assert_eq!(projection.scale, 12.0);
    }
}
