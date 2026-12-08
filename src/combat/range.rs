//! Range practice on the city block: bullseye stands, the walker's pistol and rifle, and
//! shots fired from the gun's muzzle. A shot shows as a muzzle flash and smoke, stops on the
//! first visible wall or closed door, and rocks and holes the stand it strikes. A bullet
//! leaves no beam.

use std::collections::VecDeque;

use bevy::gltf::GltfAssetLabel;
use bevy::prelude::*;
use bevy::world_serialization::WorldAssetRoot;

use crate::agents::walker::{CHARACTER_SCALE, PlayerAvatar, Walker, heading_for};
use crate::asset_folder;
use crate::camera::IsometricRig;
use crate::camera::block::camera_planar_offset;
use crate::city::block::{
    DoorStates, STREET_Y, part_visible, segment_entry, shells_holding, solid_volumes,
};

/// Retargeted fire clips plus the pistol and rifle meshes.
pub(crate) const COMBAT_DIR: &str = "third-party/combat";
/// An original magazine made for the rifle (`tools/fire-clips/build_magazine.js`); the pack
/// ships none. It is modelled in the rifle's own frame, so it needs no transform.
const RIFLE_MAGAZINE: &str = "models/rifle_magazine.glb";
pub(crate) const LOCK_RANGE: f32 = 22.0;
pub(crate) const SHOOT_RANGE: f32 = 28.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Weapon {
    Pistol,
    Rifle,
}

/// Bullseye stands on the four sidewalk corners, clear of the carriageways.
fn target_spots() -> [Vec2; 4] {
    [
        Vec2::new(8.0, 8.0),
        Vec2::new(-8.0, 8.0),
        Vec2::new(8.0, -8.0),
        Vec2::new(-8.0, -8.0),
    ]
}

#[cfg(test)]
fn nearest_target(origin: Vec2, spots: &[Vec2], max_range: f32) -> Option<usize> {
    spots
        .iter()
        .enumerate()
        .filter_map(|(index, spot)| {
            let distance = origin.distance(*spot);
            (distance <= max_range).then_some((index, distance))
        })
        .min_by(|left, right| {
            left.1
                .partial_cmp(&right.1)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(index, _)| index)
}

#[derive(Component)]
pub(crate) struct RangeTarget;

pub(crate) fn spawn_targets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let board = meshes.add(Cuboid::new(0.9, 0.9, 0.06));
    let stand = meshes.add(Cuboid::new(0.12, 1.1, 0.12));
    let ring = meshes.add(Cuboid::new(0.28, 0.28, 0.08));
    let paper = materials.add(StandardMaterial {
        base_color: Color::srgb(0.92, 0.9, 0.82),
        unlit: true,
        ..default()
    });
    let ink = materials.add(StandardMaterial {
        base_color: Color::srgb(0.75, 0.12, 0.1),
        unlit: true,
        ..default()
    });
    let post = materials.add(StandardMaterial {
        base_color: Color::srgb(0.35, 0.32, 0.28),
        ..default()
    });
    for spot in target_spots() {
        let toward_origin = Vec3::new(-spot.x, 0.0, -spot.y);
        let rest = Quat::from_rotation_y(heading_for(toward_origin, 0.0));
        commands
            .spawn((
                RangeTarget,
                TargetSway {
                    rest,
                    age: SWAY_TIME,
                    kick: 0.0,
                    side: 1.0,
                    holes: VecDeque::new(),
                },
                Transform::from_xyz(spot.x, STREET_Y, spot.y).with_rotation(rest),
                Visibility::Visible,
            ))
            .with_children(|parent| {
                parent.spawn((
                    Mesh3d(stand.clone()),
                    MeshMaterial3d(post.clone()),
                    Transform::from_xyz(0.0, 0.55, 0.0),
                ));
                parent.spawn((
                    Mesh3d(board.clone()),
                    MeshMaterial3d(paper.clone()),
                    Transform::from_xyz(0.0, 1.25, 0.0),
                ));
                parent.spawn((
                    Mesh3d(ring.clone()),
                    MeshMaterial3d(ink.clone()),
                    Transform::from_xyz(0.0, 1.25, 0.04),
                ));
            });
    }
}

/// Stops a shot on the first still-visible wall, roof, or closed door.
pub(crate) fn shot_stop(
    from: Vec3,
    to: Vec3,
    feet: Vec3,
    rig: &IsometricRig,
    doors_open: &[bool; 4],
) -> Vec3 {
    let delta = to - from;
    let reach = delta.length();
    if reach < 1e-4 {
        return to;
    }
    let dir = delta / reach;
    let planar = camera_planar_offset(rig);
    let open = shells_holding(feet);
    let mut best = reach;
    for volume in solid_volumes(doors_open) {
        let inside = open.get(volume.shell as usize).copied().unwrap_or(false);
        if !part_visible(volume.part, inside, planar) {
            continue;
        }
        if let Some(hit) = segment_entry(from, dir, volume.min, volume.max)
            && hit < best
        {
            best = hit;
        }
    }
    from + dir * best
}

/// The shot clips hold a steady aim this long before their kick (`READY` in
/// `tools/fire-clips/build_fire_clips.js`). The game blends into a clip over the same time,
/// so the gun fires once it is up, from wherever its muzzle then is.
pub(crate) const SHOT_AT: f32 = 0.12;

/// The bullseye's height on a stand, and the board's half-thickness and the ring's front.
const BOARD_HEIGHT: f32 = 1.25;
const BOARD_HALF: f32 = 0.45;
const BOARD_FACE: f32 = 0.031;
const RING_FACE: f32 = 0.081;
const RING_HALF: f32 = 0.14;
/// Bullet holes kept on one stand; the oldest goes first.
const HOLES_KEPT: usize = 24;
/// Seconds a struck stand rocks before it settles.
const SWAY_TIME: f32 = 1.2;

/// The muzzle in each gun's own frame (its scene root, before the grip's scale), measured
/// from pistol.glb (the bore low in the slide's front face) and rifle.glb.
fn muzzle(weapon: Weapon) -> Vec3 {
    match weapon {
        Weapon::Pistol => Vec3::new(0.0, 0.026, 0.096),
        Weapon::Rifle => Vec3::new(-0.655, 0.103, 0.0),
    }
}

/// A shot the walker has called for. It fires `wait` seconds later, `SHOT_AT` into its clip,
/// at the stand `target` or, with none, straight along `heading`.
#[derive(Component)]
pub(crate) struct PendingShot {
    pub(crate) weapon: Weapon,
    pub(crate) target: Option<Entity>,
    pub(crate) heading: Vec3,
    pub(crate) wait: f32,
    pub(crate) id: u32,
}

/// A struck stand rocks back on its base and settles; its bullet holes stay.
#[derive(Component)]
pub(crate) struct TargetSway {
    rest: Quat,
    age: f32,
    kick: f32,
    /// +1 when the shot came from the board's front (+Z), −1 from behind.
    side: f32,
    holes: VecDeque<Entity>,
}

/// Where a shot lands on the board, in the stand's frame relative to the bullseye: a
/// golden-angle spiral by shot id, so the holes spread like a group instead of stacking.
fn group_offset(id: u32) -> Vec2 {
    let n = (id % 24) as f32;
    let angle = n * 2.399_963;
    let radius = 0.03 + 0.17 * (n * 0.618_034).fract();
    Vec2::new(angle.cos(), angle.sin()) * radius
}

/// The stand's pitch, in radians, `age` seconds after a hit: it tips away from the shooter
/// and rings down.
fn sway_pitch(age: f32, kick: f32, side: f32) -> f32 {
    if age >= SWAY_TIME {
        return 0.0;
    }
    -side * kick * (-5.0 * age).exp() * (18.0 * age).sin()
}

/// A short-lived piece of a shot: flash, smoke, or dust. It grows, drifts, and fades.
#[derive(Component)]
pub(crate) struct ShotFx {
    age: f32,
    life: f32,
    shape: Vec3,
    grow: (f32, f32),
    drift: Vec3,
    lift: f32,
    /// Starting opacity for a fading puff; `None` for the flash, which only shrinks.
    alpha: Option<f32>,
    light: f32,
}

impl ShotFx {
    fn new(life: f32, shape: Vec3, grow: (f32, f32)) -> Self {
        Self {
            age: 0.0,
            life,
            shape,
            grow,
            drift: Vec3::ZERO,
            lift: 0.0,
            alpha: None,
            light: 0.0,
        }
    }
}

#[derive(Resource)]
pub(crate) struct ShotFxAssets {
    ball: Handle<Mesh>,
    disc: Handle<Mesh>,
    flash: Handle<StandardMaterial>,
    spark: Handle<StandardMaterial>,
    hole: Handle<StandardMaterial>,
}

impl FromWorld for ShotFxAssets {
    fn from_world(world: &mut World) -> Self {
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let ball = meshes.add(Sphere::new(1.0).mesh().uv(12, 8));
        let disc = meshes.add(Cylinder::new(1.0, 1.0));
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        let glow = |color: Color, emissive: LinearRgba| StandardMaterial {
            base_color: color,
            emissive,
            unlit: true,
            ..default()
        };
        Self {
            ball,
            disc,
            flash: materials.add(glow(
                Color::srgb(1.0, 0.86, 0.5),
                LinearRgba::rgb(6.0, 3.6, 1.2),
            )),
            spark: materials.add(glow(
                Color::srgb(1.0, 0.7, 0.35),
                LinearRgba::rgb(4.0, 2.0, 0.6),
            )),
            hole: materials.add(StandardMaterial {
                base_color: Color::srgb(0.07, 0.06, 0.05),
                unlit: true,
                ..default()
            }),
        }
    }
}

/// A transform with its world placement filled in. Shots spawn effects after this frame's
/// transform propagation, so without it a new piece would draw one frame at the origin.
fn placed(transform: Transform) -> (Transform, GlobalTransform) {
    (transform, GlobalTransform::from(transform))
}

/// Two directions across `dir`, for spreading puffs round a line.
fn across(dir: Vec3) -> (Vec3, Vec3) {
    let side = dir.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::X);
    (side, side.cross(dir))
}

fn puff(
    materials: &mut Assets<StandardMaterial>,
    fx: &ShotFxAssets,
    at: Vec3,
    color: Color,
    mut piece: ShotFx,
    alpha: f32,
) -> impl Bundle {
    piece.alpha = Some(alpha);
    (
        Mesh3d(fx.ball.clone()),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: color.with_alpha(alpha),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        })),
        placed(Transform::from_translation(at).with_scale(piece.shape * piece.grow.0)),
        piece,
        bevy::light::NotShadowCaster,
    )
}

/// The muzzle flash, a brief light, and the smoke that rolls out of the bore and rises.
fn spawn_muzzle_fx(
    commands: &mut Commands,
    materials: &mut Assets<StandardMaterial>,
    fx: &ShotFxAssets,
    weapon: Weapon,
    at: Vec3,
    dir: Vec3,
) {
    let size = match weapon {
        Weapon::Pistol => 1.0,
        Weapon::Rifle => 1.4,
    };
    let facing = Transform::from_translation(at).looking_to(dir, Vec3::Y);
    // A round core at the crown and a flame thrown forward along the bore.
    commands.spawn((
        Mesh3d(fx.ball.clone()),
        MeshMaterial3d(fx.flash.clone()),
        placed(facing.with_scale(Vec3::splat(0.035 * size))),
        ShotFx::new(0.05, Vec3::ONE, (0.035 * size, 0.02 * size)),
        bevy::light::NotShadowCaster,
    ));
    commands.spawn((
        Mesh3d(fx.ball.clone()),
        MeshMaterial3d(fx.flash.clone()),
        placed(
            facing
                .with_translation(at + dir * 0.08 * size)
                .with_scale(Vec3::new(0.03, 0.03, 0.1) * size),
        ),
        ShotFx::new(0.04, Vec3::new(0.3, 0.3, 1.0), (0.1 * size, 0.05 * size)),
        bevy::light::NotShadowCaster,
    ));
    commands.spawn((
        PointLight {
            color: Color::srgb(1.0, 0.75, 0.4),
            intensity: 250_000.0 * size,
            range: 4.0,
            shadow_maps_enabled: false,
            ..default()
        },
        placed(Transform::from_translation(at + dir * 0.05)),
        ShotFx {
            light: 250_000.0 * size,
            ..ShotFx::new(0.06, Vec3::ONE, (1.0, 1.0))
        },
    ));
    let (side, up) = across(dir);
    let puffs = match weapon {
        Weapon::Pistol => 4,
        Weapon::Rifle => 6,
    };
    for i in 0..puffs {
        let k = i as f32;
        let swirl = (k * 2.4).cos() * side + (k * 2.4).sin() * up;
        let piece = ShotFx {
            drift: dir * (0.9 - 0.12 * k) * size + swirl * 0.08,
            lift: 0.22 + 0.04 * k,
            ..ShotFx::new(
                0.9 + 0.2 * k,
                Vec3::ONE,
                (0.025 * size, (0.13 + 0.03 * k) * size),
            )
        };
        commands.spawn(puff(
            materials,
            fx,
            at + dir * 0.03 * k,
            Color::srgb(0.82, 0.81, 0.78),
            piece,
            0.42,
        ));
    }
}

/// Dust where a bullet strikes: paper fibre off a board, grit and a spark off a wall.
fn spawn_impact_fx(
    commands: &mut Commands,
    materials: &mut Assets<StandardMaterial>,
    fx: &ShotFxAssets,
    at: Vec3,
    dir: Vec3,
    on_board: bool,
) {
    let (side, up) = across(dir);
    let (color, count, reach, size, life) = if on_board {
        (Color::srgb(0.94, 0.92, 0.85), 5, 1.1, 0.07, 0.4)
    } else {
        (Color::srgb(0.6, 0.56, 0.5), 7, 0.8, 0.18, 0.75)
    };
    for i in 0..count {
        let k = i as f32;
        let swirl = (k * 2.4).cos() * side + (k * 2.4).sin() * up;
        let piece = ShotFx {
            drift: (-dir * 0.8 + swirl * 0.6) * reach,
            lift: if on_board { 0.0 } else { 0.15 },
            ..ShotFx::new(life + 0.05 * k, Vec3::ONE, (0.012, size))
        };
        commands.spawn(puff(materials, fx, at - dir * 0.01, color, piece, 0.6));
    }
    if !on_board {
        commands.spawn((
            Mesh3d(fx.ball.clone()),
            MeshMaterial3d(fx.spark.clone()),
            placed(Transform::from_translation(at - dir * 0.02).with_scale(Vec3::splat(0.03))),
            ShotFx::new(0.05, Vec3::ONE, (0.03, 0.01)),
            bevy::light::NotShadowCaster,
        ));
    }
}

/// The board and the ring standing proud of its front, in the stand's frame.
fn stand_boxes() -> [(Vec3, Vec3); 2] {
    [
        (
            Vec3::new(-BOARD_HALF, BOARD_HEIGHT - BOARD_HALF, -BOARD_FACE),
            Vec3::new(BOARD_HALF, BOARD_HEIGHT + BOARD_HALF, BOARD_FACE),
        ),
        (
            Vec3::new(-RING_HALF, BOARD_HEIGHT - RING_HALF, 0.0),
            Vec3::new(RING_HALF, BOARD_HEIGHT + RING_HALF, RING_FACE),
        ),
    ]
}

/// The first stand a shot meets within `reach`: the stand, where it strikes in the stand's
/// frame, and the side it came from (+1 the front, −1 behind). `stands` are at rest.
fn first_stand_hit(
    from: Vec3,
    dir: Vec3,
    reach: f32,
    stands: impl IntoIterator<Item = (Entity, Transform)>,
) -> Option<(Entity, Vec3, f32)> {
    let mut best: Option<(f32, Entity, Vec3, f32)> = None;
    for (stand, rest) in stands {
        let to_local = rest.compute_affine().inverse();
        let local_from = to_local.transform_point3(from);
        let local_dir = to_local.transform_vector3(dir).normalize_or_zero();
        for (min, max) in stand_boxes() {
            let Some(hit) = segment_entry(local_from, local_dir, min, max) else {
                continue;
            };
            if hit <= reach && best.is_none_or(|(nearest, ..)| hit < nearest) {
                let side = if local_dir.z <= 0.0 { 1.0 } else { -1.0 };
                best = Some((hit, stand, local_from + local_dir * hit, side));
            }
        }
    }
    best.map(|(_, stand, at, side)| (stand, at, side))
}

/// Fires each pending shot once its clip has the gun up, from the equipped gun's muzzle: at
/// the locked stand's board, or straight ahead. It stops on the first visible wall or closed
/// door, or the first stand in its path, which rocks and keeps a hole.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fire_pending_shots(
    mut commands: Commands,
    time: Res<Time>,
    rig: Res<IsometricRig>,
    doors: Res<DoorStates>,
    fx: Res<ShotFxAssets>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut shooters: Query<(Entity, &Transform, &mut PendingShot), Without<RangeTarget>>,
    guns: Query<(&GunModel, &GlobalTransform)>,
    mut stands: Query<(Entity, &Transform, &mut TargetSway), With<RangeTarget>>,
) {
    for (shooter, feet, mut shot) in &mut shooters {
        shot.wait -= time.delta_secs();
        if shot.wait > 0.0 {
            continue;
        }
        commands.entity(shooter).remove::<PendingShot>();
        let from = guns
            .iter()
            .find(|(gun, _)| gun.weapon == shot.weapon)
            .map(|(_, at)| at.transform_point(muzzle(shot.weapon)))
            .unwrap_or(feet.translation + Vec3::Y * 1.35);
        let at_rest = |transform: &Transform, sway: &TargetSway| {
            Transform::from_translation(transform.translation).with_rotation(sway.rest)
        };
        // A locked stand is aimed at a point of the group on its board; a shot ahead flies
        // level along her heading to the end of its range.
        let aim = match shot.target.and_then(|target| stands.get(target).ok()) {
            Some((_, transform, sway)) => {
                let offset = group_offset(shot.id);
                at_rest(transform, sway).transform_point(Vec3::new(
                    offset.x,
                    BOARD_HEIGHT + offset.y,
                    0.0,
                ))
            }
            None => match shot.heading.with_y(0.0).try_normalize() {
                Some(heading) => from + heading * SHOOT_RANGE,
                None => continue,
            },
        };
        let Some(dir) = (aim - from).try_normalize() else {
            continue;
        };
        spawn_muzzle_fx(&mut commands, &mut materials, &fx, shot.weapon, from, dir);
        // Aimed at a board's middle plane, the shot is sure to reach its face.
        let past = aim + dir * BOARD_FACE * 4.0;
        let wall = shot_stop(from, past, feet.translation, &rig, &doors.open);
        let reach = wall.distance(from);
        let rests: Vec<(Entity, Transform)> = stands
            .iter()
            .map(|(entity, transform, sway)| (entity, at_rest(transform, sway)))
            .collect();
        let Some((struck, local, side)) = first_stand_hit(from, dir, reach, rests) else {
            if reach + 1e-3 < past.distance(from) {
                spawn_impact_fx(&mut commands, &mut materials, &fx, wall, dir, false);
            }
            continue;
        };
        let Ok((_, stand, mut sway)) = stands.get_mut(struck) else {
            continue;
        };
        let rest = at_rest(stand, &sway);
        spawn_impact_fx(
            &mut commands,
            &mut materials,
            &fx,
            rest.transform_point(local),
            dir,
            true,
        );
        sway.age = 0.0;
        sway.side = side;
        sway.kick = match shot.weapon {
            Weapon::Pistol => 0.12,
            Weapon::Rifle => 0.22,
        };
        let on_stand = Transform::from_translation(local + Vec3::Z * side * 0.002)
            .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2))
            .with_scale(Vec3::new(0.014, 0.002, 0.014));
        let hole = commands
            .spawn((
                Mesh3d(fx.disc.clone()),
                MeshMaterial3d(fx.hole.clone()),
                on_stand,
                GlobalTransform::from(*stand).mul_transform(on_stand),
                ChildOf(struck),
            ))
            .id();
        sway.holes.push_back(hole);
        if sway.holes.len() > HOLES_KEPT
            && let Some(oldest) = sway.holes.pop_front()
        {
            commands.entity(oldest).despawn();
        }
    }
}
pub(crate) fn sway_targets(time: Res<Time>, mut stands: Query<(&mut Transform, &mut TargetSway)>) {
    for (mut stand, mut sway) in &mut stands {
        if sway.age >= SWAY_TIME {
            continue;
        }
        sway.age = (sway.age + time.delta_secs()).min(SWAY_TIME);
        let pitch = sway_pitch(sway.age, sway.kick, sway.side);
        stand.rotation = sway.rest * Quat::from_rotation_x(pitch);
    }
}

type FxPiece<'a> = (
    Entity,
    &'a mut ShotFx,
    &'a mut Transform,
    Option<&'a MeshMaterial3d<StandardMaterial>>,
    Option<&'a mut PointLight>,
);

pub(crate) fn play_shot_fx(
    mut commands: Commands,
    time: Res<Time>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut pieces: Query<FxPiece>,
) {
    let dt = time.delta_secs();
    for (entity, mut piece, mut transform, material, light) in &mut pieces {
        piece.age += dt;
        if piece.age >= piece.life {
            commands.entity(entity).despawn();
            continue;
        }
        let u = piece.age / piece.life;
        let eased = 1.0 - (1.0 - u) * (1.0 - u);
        let size = piece.grow.0 + (piece.grow.1 - piece.grow.0) * eased;
        transform.scale = piece.shape * size;
        let lift = piece.lift;
        transform.translation += (piece.drift + Vec3::Y * lift) * dt;
        piece.drift *= (1.0 - 3.0 * dt).max(0.0);
        if let Some(alpha) = piece.alpha
            && let Some(handle) = material
            && let Some(mut material) = materials.get_mut(&handle.0)
        {
            material.base_color.set_alpha(alpha * (1.0 - u) * (1.0 - u));
        }
        if let Some(mut light) = light {
            light.intensity = piece.light * (1.0 - u);
        }
    }
}

#[derive(Component)]
pub(crate) struct GunModel {
    weapon: Weapon,
}

#[derive(Component)]
pub(crate) struct GunsAttached;

fn is_right_hand(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let name = name.rsplit([':', '|']).next().unwrap_or(name.as_str());
    name == "hand_r" || name == "righthand" || name == "right_hand"
}

/// The pistol mesh drawn larger than its export: the Warrior's hands are about
/// 1.4 times life size, and at 1:1 the pistol vanished inside her fist.
const PISTOL_SIZE: f32 = 1.5;

/// Grip on `hand_r`, matching the clips `tools/fire-clips` builds (it prints
/// the rifle grip). Both clips hold the trigger hand with its fingers (hand
/// +Y) along the aim, the thumb side (hand −X) up, and the back of the hand
/// (hand +Z) out to her right.
///
/// The pistol muzzle is mesh +Z and its slide mesh +Y. Its bore runs 12°
/// above the knuckles (the grip angle), the web of the hand on the backstrap
/// and the gun's left flank against the palm. The rifle muzzle is mesh −X and
/// its top mesh +Y. Its grip is placed by the index knuckle beside the top
/// front of the pistol grip, so the index pad reaches the trigger; the hand is
/// rolled until its slanted knuckle line runs down the grip. The rifle values
/// are printed by `tools/fire-clips/build_fire_clips.js`. The child scale
/// cancels the walker's person scale so the mesh stays in metres.
fn gun_grip(weapon: Weapon) -> Transform {
    let (translation, rotation, size) = match weapon {
        Weapon::Pistol => {
            let (s, c) = 12f32.to_radians().sin_cos();
            (
                Vec3::new(-0.025, 0.065, -0.022),
                Quat::from_mat3(&Mat3::from_cols(
                    Vec3::new(0.0, 0.0, -1.0),
                    Vec3::new(-c, -s, 0.0),
                    Vec3::new(-s, c, 0.0),
                )),
                PISTOL_SIZE,
            )
        }
        Weapon::Rifle => (
            Vec3::new(0.0099, 0.0623, -0.0094),
            Quat::from_mat3(&Mat3::from_cols(
                Vec3::new(0.0328, -0.9994, 0.0118),
                Vec3::new(-0.9406, -0.0349, -0.3377),
                Vec3::new(0.3379, 0.0, -0.9412),
            ))
            .normalize(),
            1.0,
        ),
    };
    Transform {
        translation,
        rotation,
        scale: Vec3::splat(size / CHARACTER_SCALE),
    }
}

pub(crate) fn attach_guns(
    mut commands: Commands,
    server: Res<AssetServer>,
    children: Query<&Children>,
    names: Query<&Name>,
    avatars: Query<Entity, (With<PlayerAvatar>, Without<GunsAttached>)>,
) {
    let folder = asset_folder().join(COMBAT_DIR);
    let pistol_path = folder.join("pistol.glb");
    let rifle_path = folder.join("rifle.glb");
    let pistol_ready = pistol_path.is_file();
    let rifle_ready = rifle_path.is_file();
    for avatar in &avatars {
        let mut hand = None;
        for entity in children.iter_descendants(avatar) {
            if names
                .get(entity)
                .is_ok_and(|name| is_right_hand(name.as_str()))
            {
                hand = Some(entity);
                break;
            }
        }
        let Some(hand) = hand else {
            continue;
        };
        if pistol_ready {
            commands.entity(hand).with_children(|parent| {
                parent.spawn((
                    GunModel {
                        weapon: Weapon::Pistol,
                    },
                    WorldAssetRoot(server.load(
                        GltfAssetLabel::Scene(0).from_asset(format!("{COMBAT_DIR}/pistol.glb")),
                    )),
                    gun_grip(Weapon::Pistol),
                    Visibility::Visible,
                ));
            });
        }
        if rifle_ready {
            commands.entity(hand).with_children(|parent| {
                parent
                    .spawn((
                        GunModel {
                            weapon: Weapon::Rifle,
                        },
                        WorldAssetRoot(server.load(
                            GltfAssetLabel::Scene(0).from_asset(format!("{COMBAT_DIR}/rifle.glb")),
                        )),
                        gun_grip(Weapon::Rifle),
                        Visibility::Hidden,
                    ))
                    .with_children(|rifle| {
                        rifle.spawn((
                            WorldAssetRoot(
                                server.load(GltfAssetLabel::Scene(0).from_asset(RIFLE_MAGAZINE)),
                            ),
                            Transform::default(),
                            Visibility::Inherited,
                        ));
                    });
            });
        }
        commands.entity(avatar).insert(GunsAttached);
    }
}

pub(crate) fn show_equipped_gun(
    walker: Query<&Walker>,
    mut guns: Query<(&GunModel, &mut Visibility)>,
) {
    let Ok(walker) = walker.single() else {
        return;
    };
    for (gun, mut visibility) in &mut guns {
        let next = if gun.weapon == walker.weapon {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if *visibility != next {
            *visibility = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::block::block_rig;

    #[test]
    fn nearest_target_picks_the_close_stand() {
        let spots = target_spots();
        assert_eq!(
            nearest_target(Vec2::new(7.0, 7.0), &spots, LOCK_RANGE),
            Some(0)
        );
        assert!(nearest_target(Vec2::new(80.0, 80.0), &spots, LOCK_RANGE).is_none());
    }

    #[test]
    fn gun_muzzles_follow_the_firing_hand() {
        // The pistol bore rides 12° above the knuckle line, its slide over the thumb side.
        let pistol = gun_grip(Weapon::Pistol).rotation;
        let bore = pistol.mul_vec3(Vec3::Z);
        assert!((bore.angle_between(Vec3::Y).to_degrees() - 12.0).abs() < 0.1);
        assert!(bore.x < 0.0);
        assert!(pistol.mul_vec3(Vec3::Y).dot(-Vec3::X) > 0.97);
        // The rifle stands upright: its top (mesh +Y) on the thumb side, hand −X, and its
        // bore along the fingers, toward the thumb side.
        let rifle = gun_grip(Weapon::Rifle).rotation;
        let bore = rifle.mul_vec3(-Vec3::X);
        assert!(bore.angle_between(Vec3::Y).to_degrees() < 5.0);
        assert!(bore.x < 0.0);
        assert!(rifle.mul_vec3(Vec3::Y).dot(-Vec3::X) > 0.9);
        assert!(rifle.mul_vec3(Vec3::Z).dot(-Vec3::Z) > 0.9);
    }

    #[test]
    fn shots_leave_from_the_muzzle_ahead_of_the_hand() {
        // In hand_r's frame the fingers (+Y) point along the aim; the muzzle sits well ahead
        // of the grip, not at the body.
        for (weapon, ahead) in [(Weapon::Pistol, 0.1), (Weapon::Rifle, 0.3)] {
            let at = gun_grip(weapon).transform_point(muzzle(weapon));
            assert!(at.y > ahead, "{weapon:?} muzzle at {at}");
        }
    }

    #[test]
    fn a_struck_stand_tips_away_from_the_shooter_and_settles() {
        assert_eq!(sway_pitch(0.0, 0.2, 1.0), 0.0);
        // A hit on the front (+Z) tips the top back toward −Z, a hit from behind the other way.
        assert!(sway_pitch(0.08, 0.2, 1.0) < -0.1);
        assert!(sway_pitch(0.08, 0.2, -1.0) > 0.1);
        assert!(sway_pitch(SWAY_TIME - 0.05, 0.2, 1.0).abs() < 0.01);
        assert_eq!(sway_pitch(SWAY_TIME, 0.2, 1.0), 0.0);
    }

    #[test]
    fn holes_group_round_the_bullseye() {
        for id in 0..48 {
            assert!(group_offset(id).length() <= 0.2 + 1e-4);
        }
        assert_ne!(group_offset(1), group_offset(2));
    }

    #[test]
    fn a_shot_ahead_strikes_the_first_stand_in_its_path() {
        let facing_south = Quat::from_rotation_y(std::f32::consts::PI);
        let near = Entity::from_raw_u32(1).unwrap();
        let far = Entity::from_raw_u32(2).unwrap();
        // Stands face −Z (toward a shooter at the origin), 6 m and 10 m ahead along +Z.
        let stands = [
            (
                far,
                Transform::from_xyz(0.0, 0.0, 10.0).with_rotation(facing_south),
            ),
            (
                near,
                Transform::from_xyz(0.0, 0.0, 6.0).with_rotation(facing_south),
            ),
        ];
        let from = Vec3::new(0.0, BOARD_HEIGHT, 0.0);
        let (struck, local, side) = first_stand_hit(from, Vec3::Z, SHOOT_RANGE, stands).unwrap();
        assert_eq!(struck, near);
        assert_eq!(side, 1.0);
        // It meets the ring proud of the board's front, at the bullseye.
        assert!((local.z - RING_FACE).abs() < 1e-4);
        assert!(local.truncate().distance(Vec2::new(0.0, BOARD_HEIGHT)) < 1e-4);
        // A wall before the stand, or a shot off to the side, strikes nothing.
        assert!(first_stand_hit(from, Vec3::Z, 4.0, stands).is_none());
        assert!(first_stand_hit(from, Vec3::X, SHOOT_RANGE, stands).is_none());
        // From behind, it holes the back.
        let behind = Vec3::new(0.0, BOARD_HEIGHT, 8.0);
        let (struck, local, side) =
            first_stand_hit(behind, Vec3::NEG_Z, SHOOT_RANGE, stands).unwrap();
        assert_eq!((struck, side), (near, -1.0));
        assert!((local.z + BOARD_FACE).abs() < 1e-4);
    }

    #[test]
    fn a_fired_shot_rocks_and_holes_the_stand_without_a_beam() {
        use bevy::ecs::system::RunSystemOnce;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .insert_resource(block_rig())
            .init_resource::<DoorStates>()
            .init_resource::<ShotFxAssets>();
        let world = app.world_mut();
        let rest = Quat::from_rotation_y(heading_for(Vec3::new(-8.0, 0.0, -8.0), 0.0));
        let stand = world
            .spawn((
                RangeTarget,
                TargetSway {
                    rest,
                    age: SWAY_TIME,
                    kick: 0.0,
                    side: 1.0,
                    holes: VecDeque::new(),
                },
                Transform::from_xyz(8.0, STREET_Y, 8.0).with_rotation(rest),
            ))
            .id();
        let shooter = world
            .spawn((
                Transform::from_xyz(4.0, STREET_Y, 4.0),
                PendingShot {
                    weapon: Weapon::Rifle,
                    target: Some(stand),
                    heading: Vec3::Z,
                    wait: 0.0,
                    id: 1,
                },
            ))
            .id();

        world.run_system_once(fire_pending_shots).unwrap();

        assert!(world.get::<PendingShot>(shooter).is_none());
        let sway = world.get::<TargetSway>(stand).unwrap();
        assert_eq!(sway.age, 0.0);
        assert_eq!(sway.holes.len(), 1);
        // Flash, light, smoke, and dust are short-lived pieces, and none is stretched into a
        // beam toward the stand.
        // Each piece is placed where it belongs on the frame it appears, not at the origin.
        let mut placed = world.query_filtered::<(&Transform, &GlobalTransform), With<ShotFx>>();
        for (local, global) in placed.iter(world) {
            assert!(global.translation().distance(local.translation) < 1e-5);
            assert!(global.translation().length() > 1.0);
        }
        let mut holes = world.query_filtered::<&GlobalTransform, With<ChildOf>>();
        let hole = holes.single(world).unwrap().translation();
        assert!(hole.distance(Vec3::new(8.0, STREET_Y + BOARD_HEIGHT, 8.0)) < 0.25);
        let mut pieces = world.query_filtered::<&Transform, (With<ShotFx>, With<Mesh3d>)>();
        assert!(pieces.iter(world).count() > 5);
        assert!(
            pieces
                .iter(world)
                .all(|transform| transform.scale.max_element() < 0.3)
        );
    }

    #[test]
    fn the_rifle_magazine_is_committed() {
        // The rifle itself is a local third-party export, but its magazine is original and
        // ships with the repository.
        assert!(asset_folder().join(RIFLE_MAGAZINE).is_file());
    }

    #[test]
    fn a_shot_stops_on_a_visible_wall_and_a_closed_door() {
        let rig = block_rig();
        let shut = [false; 4];
        let from = Vec3::new(24.0, 1.35, 8.0);
        let into_wall = shot_stop(from, Vec3::new(24.0, 1.25, 24.0), from, &rig, &shut);
        assert!(into_wall.z < 16.2);
        assert!(into_wall.z > 12.0);
        let open = [true; 4];
        let through_door = shot_stop(
            Vec3::new(24.0, 1.35, 10.0),
            Vec3::new(24.0, 1.25, 24.0),
            Vec3::new(24.0, STREET_Y, 10.0),
            &rig,
            &open,
        );
        assert!(through_door.z > 20.0);
        let inside = Vec3::new(24.0, STREET_Y, 24.0);
        let out_the_open_side = shot_stop(
            inside + Vec3::Y * 1.2,
            Vec3::new(24.0, 1.25, 40.0),
            inside,
            &rig,
            &shut,
        );
        assert!(out_the_open_side.z > 36.0);
    }
}
