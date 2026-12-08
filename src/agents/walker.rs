//! The city-block walker: one character driven by click or WASD, with run, doors, and aimed shots.
//!
//! Facing is parent yaw only. The body is a child scene (see [`super::body`]), so the
//! person scale stays on this entity.

use bevy::camera::visibility::NoFrustumCulling;
use bevy::gltf::GltfAssetLabel;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy::world_serialization::WorldAssetRoot;

use super::animation::{FireClips, WarriorClips, clip_yaw};
use super::body::{BIND_PREVIEW, BindPreview, BodyStandIn, PLAY_BODY};
use crate::asset_folder;
use crate::camera::IsometricRig;
use crate::camera::block::camera_axes;
use crate::city::block::{DoorStates, STREET_Y, collide_move, solid_volumes, toggle_nearby_door};
use crate::combat::range::{LOCK_RANGE, RangeTarget, SHOOT_RANGE, Weapon, shot_stop, spawn_tracer};

/// Mesh height of Warrior3, from the POSITION accessor. Scaled up to a person.
pub(crate) const MESH_HEIGHT: f32 = 0.9995;
pub(crate) const TARGET_HEIGHT: f32 = 1.8;
pub(crate) const CHARACTER_SCALE: f32 = TARGET_HEIGHT / MESH_HEIGHT;

pub(crate) const WALK_SPEED: f32 = 1.6;
pub(crate) const RUN_SPEED: f32 = 4.6;
const ARRIVE: f32 = 0.2;
/// Walker circle used by the building walls. Doors stay wider than two of these.
pub(crate) const BODY_RADIUS: f32 = 0.35;

pub(crate) const SPAWN: Vec3 = Vec3::new(0.0, STREET_Y, 0.0);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Gait {
    Idle,
    Walk,
    Run,
}

#[derive(Component)]
pub(crate) struct Walker {
    pub(crate) running: bool,
    pub(crate) destination: Option<Vec3>,
    pub(crate) gait: Gait,
    pub(crate) facing: Vec3,
    pub(crate) weapon: Weapon,
    /// Locked range target, if the walker is aiming at one.
    pub(crate) lock: Option<Entity>,
    /// Seconds left on the current shot. Movement yields to the fire pose.
    pub(crate) fire_left: f32,
    /// Increments on each accepted shot so the one-shot clip replays.
    pub(crate) shot: u32,
}

/// The child that carries the playing body scene.
#[derive(Component)]
pub(crate) struct PlayerAvatar;

#[derive(Clone, Copy, Debug)]
pub(crate) struct KeyWish {
    pub(crate) forward: bool,
    pub(crate) back: bool,
    pub(crate) left: bool,
    pub(crate) right: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct MoveStep {
    pub(crate) position: Vec3,
    pub(crate) destination: Option<Vec3>,
    pub(crate) gait: Gait,
    pub(crate) travel: Option<Vec3>,
}

pub(crate) fn wish_direction(keys: KeyWish, forward: Vec3, right: Vec3) -> Vec3 {
    let mut wish = Vec3::ZERO;
    if keys.forward {
        wish += forward;
    }
    if keys.back {
        wish -= forward;
    }
    if keys.right {
        wish += right;
    }
    if keys.left {
        wish -= right;
    }
    Vec3::new(wish.x, 0.0, wish.z).normalize_or_zero()
}

pub(crate) fn toggle_run(running: bool, pressed: bool) -> bool {
    if pressed { !running } else { running }
}

/// Parent yaw so the clip's animated front, which starts as bind +Z, matches `travel`.
pub(crate) fn heading_for(travel: Vec3, clip_yaw: f32) -> f32 {
    let planar = Vec3::new(travel.x, 0.0, travel.z);
    if planar.length_squared() < 1e-8 {
        return 0.0;
    }
    planar.x.atan2(planar.z) - clip_yaw
}

pub(crate) fn ground_hit(origin: Vec3, direction: Vec3) -> Option<Vec3> {
    if direction.y.abs() < 1e-5 {
        return None;
    }
    let t = (STREET_Y - origin.y) / direction.y;
    if t < 0.0 {
        return None;
    }
    let hit = origin + direction * t;
    Some(Vec3::new(hit.x, STREET_Y, hit.z))
}

pub(crate) fn step_move(
    position: Vec3,
    destination: Option<Vec3>,
    wish: Vec3,
    running: bool,
    dt: f32,
) -> MoveStep {
    let speed = if running { RUN_SPEED } else { WALK_SPEED };
    if wish.length_squared() > 0.0 {
        let travel = wish.normalize_or_zero();
        return MoveStep {
            position: Vec3::new(position.x, STREET_Y, position.z) + travel * speed * dt,
            destination: None,
            gait: if running { Gait::Run } else { Gait::Walk },
            travel: Some(travel),
        };
    }
    let Some(dest) = destination else {
        return MoveStep {
            position: Vec3::new(position.x, STREET_Y, position.z),
            destination: None,
            gait: Gait::Idle,
            travel: None,
        };
    };
    let mut offset = dest - position;
    offset.y = 0.0;
    let distance = offset.length();
    if distance <= ARRIVE {
        return MoveStep {
            position: Vec3::new(dest.x, STREET_Y, dest.z),
            destination: None,
            gait: Gait::Idle,
            travel: None,
        };
    }
    let travel = offset / distance;
    let step = speed * dt;
    if step >= distance {
        return MoveStep {
            position: Vec3::new(dest.x, STREET_Y, dest.z),
            destination: None,
            gait: Gait::Idle,
            travel: Some(travel),
        };
    }
    MoveStep {
        position: Vec3::new(position.x, STREET_Y, position.z) + travel * step,
        destination: Some(Vec3::new(dest.x, STREET_Y, dest.z)),
        gait: if running { Gait::Run } else { Gait::Walk },
        travel: Some(travel),
    }
}

pub(crate) fn spawn_walker(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut clips: ResMut<WarriorClips>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // The still is on screen while the skinned file specializes. The play
    // file uses the 1024 texture, so it does not wait out an 8192 decode.
    let preview = asset_folder()
        .join(BIND_PREVIEW)
        .is_file()
        .then(|| server.load(GltfAssetLabel::Scene(0).from_asset(BIND_PREVIEW)));
    let play = asset_folder().join(PLAY_BODY).is_file().then(|| {
        clips.gltf = server.load(PLAY_BODY);
        server.load(GltfAssetLabel::Scene(0).from_asset(PLAY_BODY))
    });
    commands
        .spawn((
            Walker {
                running: false,
                destination: None,
                gait: Gait::Idle,
                facing: Vec3::Z,
                weapon: Weapon::Pistol,
                lock: None,
                fire_left: 0.0,
                shot: 0,
            },
            Transform::from_translation(SPAWN).with_scale(Vec3::splat(CHARACTER_SCALE)),
            Visibility::Visible,
        ))
        .with_children(|parent| {
            // Scale stays on the walker. The scene is a child of this entity.
            if let Some(scene) = play {
                parent.spawn((
                    PlayerAvatar,
                    WorldAssetRoot(scene),
                    Transform::IDENTITY,
                    Visibility::Visible,
                ));
            } else {
                parent.spawn((PlayerAvatar, Transform::IDENTITY, Visibility::Visible));
            }
            // Same parent and identity mount as the avatar. Bind front stays +Z.
            if let Some(scene) = preview {
                parent.spawn((
                    BindPreview,
                    WorldAssetRoot(scene),
                    Transform::IDENTITY,
                    Visibility::Visible,
                ));
            }
            // Covers the gap until the bind mesh exists. Walker scale makes this
            // about person-sized. It leaves once that mesh is in the scene.
            parent.spawn((
                BodyStandIn,
                Mesh3d(meshes.add(Capsule3d::new(0.16, 0.72))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: Color::srgb(0.75, 0.62, 0.52),
                    perceptual_roughness: 0.65,
                    ..default()
                })),
                Transform::from_xyz(0.0, 0.52, 0.0),
                NoFrustumCulling,
                Visibility::Visible,
            ));
        });
}

type AimedTarget<'a> = (Entity, &'a Transform);

#[allow(clippy::too_many_arguments)]
pub(crate) fn walk_input(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    mut walker: Query<(&mut Transform, &mut Walker)>,
    targets: Query<AimedTarget, (With<RangeTarget>, Without<Walker>)>,
    time: Res<Time>,
    rig: Res<IsometricRig>,
    mut doors: ResMut<DoorStates>,
    fire: Res<FireClips>,
    clips: Res<Assets<AnimationClip>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    hud: Query<&Hovered>,
) {
    let Ok((mut transform, mut walker)) = walker.single_mut() else {
        return;
    };
    // A click on a HUD button (the weapon choice) is not a click on the street.
    let on_hud = hud.iter().any(Hovered::get);
    let clicked = |button| !on_hud && mouse.just_pressed(button);
    let dt = time.delta_secs();
    walker.fire_left = (walker.fire_left - dt).max(0.0);
    walker.running = toggle_run(walker.running, keys.just_pressed(KeyCode::KeyR));
    if keys.just_pressed(KeyCode::Digit1) {
        walker.weapon = Weapon::Pistol;
    }
    if keys.just_pressed(KeyCode::Digit2) {
        walker.weapon = Weapon::Rifle;
    }
    if keys.just_pressed(KeyCode::KeyF) {
        let feet = Vec2::new(transform.translation.x, transform.translation.z);
        toggle_nearby_door(&mut doors.open, feet);
    }
    if walker
        .lock
        .is_some_and(|locked| targets.get(locked).is_err())
    {
        walker.lock = None;
    }
    if clicked(MouseButton::Right) {
        let feet = Vec2::new(transform.translation.x, transform.translation.z);
        let nearest = targets.iter().filter_map(|(entity, target)| {
            let spot = Vec2::new(target.translation.x, target.translation.z);
            let distance = feet.distance(spot);
            (distance <= LOCK_RANGE).then_some((entity, distance))
        });
        let pick = nearest
            .min_by(|left, right| {
                left.1
                    .partial_cmp(&right.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(entity, _)| entity);
        walker.lock = match (walker.lock, pick) {
            (Some(current), Some(next)) if current == next => None,
            (_, next) => next,
        };
    }
    let locked_point = walker.lock.and_then(|entity| {
        targets
            .get(entity)
            .ok()
            .map(|(_, target)| target.translation)
    });
    let shoot = clicked(MouseButton::Left)
        && locked_point.is_some_and(|point| {
            let flat = Vec2::new(
                point.x - transform.translation.x,
                point.z - transform.translation.z,
            );
            flat.length() <= SHOOT_RANGE
        });
    if shoot {
        walker.destination = None;
        let handle = match walker.weapon {
            Weapon::Pistol => fire.pistol.as_ref(),
            Weapon::Rifle => fire.rifle.as_ref(),
        };
        let duration = handle
            .and_then(|handle| clips.get(handle))
            .map(|clip| clip.duration())
            .unwrap_or(0.6)
            .clamp(0.25, 2.5);
        walker.shot = walker.shot.wrapping_add(1);
        walker.fire_left = duration;
        if let Some(point) = locked_point {
            let from = transform.translation + Vec3::Y * 1.35;
            let to = shot_stop(
                from,
                Vec3::new(point.x, STREET_Y + 1.25, point.z),
                transform.translation,
                &rig,
                &doors.open,
            );
            spawn_tracer(&mut commands, &mut meshes, &mut materials, from, to);
        }
    } else if clicked(MouseButton::Left)
        && let Ok(window) = windows.single()
        && let Some(cursor) = window.cursor_position()
        && let Ok((camera, camera_transform)) = cameras.single()
        && let Ok(ray) = camera.viewport_to_world(camera_transform, cursor)
        && let Some(hit) = ground_hit(ray.origin, ray.direction.as_vec3())
    {
        walker.destination = Some(hit);
    }
    let (forward, right) = camera_axes(&rig);
    let mut wish = wish_direction(
        KeyWish {
            forward: keys.pressed(KeyCode::KeyW),
            back: keys.pressed(KeyCode::KeyS),
            left: keys.pressed(KeyCode::KeyA),
            right: keys.pressed(KeyCode::KeyD),
        },
        forward,
        right,
    );
    if walker.fire_left > 0.0 {
        wish = Vec3::ZERO;
        walker.destination = None;
    }
    let step = step_move(
        transform.translation,
        walker.destination,
        wish,
        walker.running,
        dt,
    );
    transform.translation = collide_move(
        transform.translation,
        step.position,
        &solid_volumes(&doors.open),
    );
    walker.destination = step.destination;
    walker.gait = step.gait;
    if walker.fire_left > 0.0
        && let Some(point) = locked_point
    {
        let mut toward = point - transform.translation;
        toward.y = 0.0;
        if toward.length_squared() > 1e-6 {
            walker.facing = toward.normalize();
        }
    } else if let Some(point) = locked_point.filter(|_| step.travel.is_none()) {
        let mut toward = point - transform.translation;
        toward.y = 0.0;
        if toward.length_squared() > 1e-6 {
            walker.facing = toward.normalize();
        }
    } else if let Some(travel) = step.travel {
        walker.facing = travel;
    }
    transform.rotation = Quat::from_rotation_y(heading_for(walker.facing, clip_yaw(walker.gait)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::rig_transform;

    #[test]
    fn wasd_follows_the_isometric_camera() {
        let rig = IsometricRig::default();
        let (forward, right) = camera_axes(&rig);
        assert!((forward.length() - 1.0).abs() < 1e-4);
        assert!(forward.dot(right).abs() < 1e-4);
        let ahead = wish_direction(
            KeyWish {
                forward: true,
                back: false,
                left: false,
                right: false,
            },
            forward,
            right,
        );
        let strafe = wish_direction(
            KeyWish {
                forward: false,
                back: false,
                left: false,
                right: true,
            },
            forward,
            right,
        );
        assert!(ahead.dot(forward) > 0.99);
        assert!(strafe.dot(right) > 0.99);
        // The axes come from rig_transform, not a second yaw formula.
        let camera = rig_transform(&rig);
        let mut camera_forward = camera.forward().as_vec3();
        camera_forward.y = 0.0;
        assert!(ahead.dot(camera_forward.normalize()) > 0.99);
    }

    #[test]
    fn click_walks_wasd_overrides_and_run_is_faster() {
        let start = Vec3::new(0.0, 1.0, 0.0);
        let dest = Some(Vec3::new(10.0, 0.0, 0.0));
        let walked = step_move(start, dest, Vec3::ZERO, false, 1.0);
        assert!((walked.position.x - WALK_SPEED).abs() < 1e-3);
        assert_eq!(walked.gait, Gait::Walk);
        let ran = step_move(start, dest, Vec3::ZERO, true, 1.0);
        assert!((ran.position.x - RUN_SPEED).abs() < 1e-3);
        assert_eq!(ran.gait, Gait::Run);
        let arrived = step_move(Vec3::new(9.9, 0.0, 0.0), dest, Vec3::ZERO, false, 1.0);
        assert!(arrived.destination.is_none());
        assert_eq!(arrived.gait, Gait::Idle);
        let keyed = step_move(start, dest, Vec3::X, false, 1.0);
        assert!(keyed.destination.is_none());
        assert!(keyed.position.x > 0.0);
        assert!(toggle_run(false, true));
        assert!(!toggle_run(true, true));
        assert!(!toggle_run(false, false));
    }

    #[test]
    fn ground_ray_hits_the_street_and_the_body_is_person_height() {
        let hit = ground_hit(Vec3::new(0.0, 10.0, 0.0), Vec3::new(1.0, -1.0, 0.0)).unwrap();
        assert!((hit - Vec3::new(10.0 - STREET_Y, STREET_Y, 0.0)).length() < 1e-3);
        assert!(ground_hit(Vec3::Y, Vec3::Y).is_none());
        assert!((CHARACTER_SCALE * MESH_HEIGHT - TARGET_HEIGHT).abs() < 1e-3);
    }
}
