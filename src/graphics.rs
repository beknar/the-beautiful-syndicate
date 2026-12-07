//! City-block view for the `graphics` branch.
//!
//! The character is Tripo's `Warrior3.glb` (bind front is +Z: the toe bones point +Z).
//! Idle, walk, and run leave the root bone on the bind rest, which maps local +Z to
//! world +Y. Facing is parent yaw only. The run clip's pelvis sits forward of that
//! root; planting its translation on the idle hips keeps a stop from sliding backward.
//! The street is the Modern City vault (`ModernCic7d29e63edceV2`). Corner plots are
//! closed volumes (four textured walls and a roof) built from those kit meshes.

use std::time::Duration;

use bevy::animation::{AnimationTargetId, animated_field};
use bevy::asset::AssetEvent;
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::gltf::GltfAssetLabel;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::material::specialize::SpecializedMeshPipelineError;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::mesh::skinning::SkinnedMesh;
use bevy::pbr::{
    ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline,
};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, CompareFunction, RenderPipelineDescriptor};
use bevy::window::PrimaryWindow;
use bevy::world_serialization::WorldAssetRoot;

use crate::asset_folder;
use crate::camera::{IsometricRig, rig_projection, rig_transform};

/// Registered in `run` from `E:\code\tbc-rust\claude-ue5\ai models`.
const WARRIOR: &str = "warrior://Warrior3.glb";
/// Mesh height of Warrior3, from the POSITION accessor. Scaled up to a person.
const MESH_HEIGHT: f32 = 0.9995;
const TARGET_HEIGHT: f32 = 1.8;
const CHARACTER_SCALE: f32 = TARGET_HEIGHT / MESH_HEIGHT;

/// Extra yaw baked into each clip, measured by where the root rotation sends local +Z.
/// All three clips keep the bind rest (local +Z → world +Y). A euler "yaw" of that
/// quaternion is a decomposition artifact, not a turn of the mesh.
const IDLE_CLIP_YAW: f32 = 0.0;
const WALK_CLIP_YAW: f32 = 0.0;
const RUN_CLIP_YAW: f32 = 0.0;

const WALK_SPEED: f32 = 1.6;
const RUN_SPEED: f32 = 4.6;
const ARRIVE: f32 = 0.2;
/// Walker circle used by the building walls. Doors stay wider than two of these.
const BODY_RADIUS: f32 = 0.35;
/// Wall thickness past the footprint edge, outward then inward.
const WALL_OUTSET: f32 = 0.12;
const WALL_INSET: f32 = 0.45;
const MIN_ORTHO: f32 = 8.0;
const MAX_ORTHO: f32 = 48.0;

/// Vault meshes are authored in centimetres.
const CITY_SCALE: f32 = 0.01;
const CITY_DIR: &str = "third-party/city-block/Meshes";
/// Interior and motel static meshes. Gitignored with the rest of the vault export.
const INTERIOR_DIR: &str = "third-party/interiors";
/// Retargeted fire clips plus the pistol and rifle meshes.
const COMBAT_DIR: &str = "third-party/combat";
/// Asphalt/concrete from the road kit. Gitignored with the rest of the vault export.
const GROUND_TEX: &str = "third-party/city-block/Textures/ground.png";
/// How close the walker must stand to swing a door.
const DOOR_REACH: f32 = 2.4;
const LOCK_RANGE: f32 = 22.0;
const SHOOT_RANGE: f32 = 28.0;

/// Top of the intersection mesh. The vault roads are 15 cm thick.
const STREET_Y: f32 = 0.15;
const SPAWN: Vec3 = Vec3::new(0.0, STREET_Y, 0.0);

fn block_rig() -> IsometricRig {
    IsometricRig {
        focus: SPAWN + Vec3::Y * 1.2,
        ortho_scale: 14.0,
        distance: 40.0,
        ..IsometricRig::default()
    }
}

pub struct GraphicsPlugin;

impl Plugin for GraphicsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<SilhouetteMaterial>::default())
            .insert_resource(block_rig())
            .init_resource::<WarriorClips>()
            .init_resource::<FireClips>()
            .init_resource::<RunPlanted>()
            .init_resource::<DoorStates>()
            .add_systems(Startup, (spawn_world, spawn_hint))
            .add_systems(
                Update,
                (
                    load_clips,
                    plant_run_clip,
                    load_fire_clips,
                    arm_avatar,
                    prepare_xray,
                    attach_xray,
                    turn_camera,
                    zoom,
                    follow_walker,
                    sync_camera,
                    drive_animation,
                    refresh_hint,
                    tile_ground,
                    double_side_city,
                    open_shells,
                    show_xray,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (seat_props, attach_guns, show_equipped_gun, fade_tracers).after(show_xray),
            )
            .add_systems(
                PostUpdate,
                walk_input.after(bevy::transform::TransformSystems::Propagate),
            );
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Gait {
    Idle,
    Walk,
    Run,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Weapon {
    Pistol,
    Rifle,
}

#[derive(Component)]
struct Walker {
    running: bool,
    destination: Option<Vec3>,
    gait: Gait,
    facing: Vec3,
    weapon: Weapon,
    /// Locked range target, if the walker is aiming at one.
    lock: Option<Entity>,
    /// Seconds left on the current shot. Movement yields to the fire pose.
    fire_left: f32,
    /// Increments on each accepted shot so the one-shot clip replays.
    shot: u32,
}

#[derive(Component)]
struct PlayerAvatar;

#[derive(Component)]
struct GaitReadout;

#[derive(Resource, Default)]
struct WarriorClips {
    gltf: Handle<Gltf>,
    idle: Option<Handle<AnimationClip>>,
    walk: Option<Handle<AnimationClip>>,
    run: Option<Handle<AnimationClip>>,
}

struct ClipSet {
    idle: Handle<AnimationClip>,
    walk: Handle<AnimationClip>,
    run: Handle<AnimationClip>,
}

impl WarriorClips {
    fn ready(&self) -> Option<ClipSet> {
        Some(ClipSet {
            idle: self.idle.clone()?,
            walk: self.walk.clone()?,
            run: self.run.clone()?,
        })
    }
}

/// Fire clips retargeted onto the Warrior3 armature. Absent until `fire.glb` loads.
#[derive(Resource, Default)]
struct FireClips {
    gltf: Option<Handle<Gltf>>,
    pistol: Option<Handle<AnimationClip>>,
    rifle: Option<Handle<AnimationClip>>,
    settled: bool,
}

#[derive(Component)]
struct ClipNodes {
    idle: AnimationNodeIndex,
    walk: AnimationNodeIndex,
    run: AnimationNodeIndex,
    pistol: Option<AnimationNodeIndex>,
    rifle: Option<AnimationNodeIndex>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pose {
    Gait(Gait),
    Pistol,
    Rifle,
}

#[derive(Component)]
struct ShownPose(Option<Pose>);

/// Shot id last started on this avatar. A new id replays the same fire pose.
#[derive(Component)]
struct ShownShot(u32);

#[derive(Clone, Copy, Debug)]
struct KeyWish {
    forward: bool,
    back: bool,
    left: bool,
    right: bool,
}

#[derive(Clone, Copy, Debug)]
struct MoveStep {
    position: Vec3,
    destination: Option<Vec3>,
    gait: Gait,
    travel: Option<Vec3>,
}

/// Flattened camera forward and right. Right is `forward × up`.
fn camera_axes(rig: &IsometricRig) -> (Vec3, Vec3) {
    let camera = rig_transform(rig);
    let mut forward = camera.forward().as_vec3();
    forward.y = 0.0;
    let forward = forward.normalize_or_zero();
    let right = forward.cross(Vec3::Y).normalize_or_zero();
    (forward, right)
}

fn wish_direction(keys: KeyWish, forward: Vec3, right: Vec3) -> Vec3 {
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

fn toggle_run(running: bool, pressed: bool) -> bool {
    if pressed { !running } else { running }
}

/// Parent yaw so the clip's animated front, which starts as bind +Z, matches `travel`.
fn heading_for(travel: Vec3, clip_yaw: f32) -> f32 {
    let planar = Vec3::new(travel.x, 0.0, travel.z);
    if planar.length_squared() < 1e-8 {
        return 0.0;
    }
    planar.x.atan2(planar.z) - clip_yaw
}

fn clip_yaw(gait: Gait) -> f32 {
    match gait {
        Gait::Idle => IDLE_CLIP_YAW,
        Gait::Walk => WALK_CLIP_YAW,
        Gait::Run => RUN_CLIP_YAW,
    }
}

fn ground_hit(origin: Vec3, direction: Vec3) -> Option<Vec3> {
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

fn step_move(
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

/// Place a centimetre-authored mesh so its bounds sit on `floor_y` and the
/// bounds' centre is `center` on the ground plane. `yaw` is about Y.
fn piece_transform(
    center: Vec2,
    floor_y: f32,
    local_min: Vec3,
    local_max: Vec3,
    yaw: f32,
) -> Transform {
    let rot = Quat::from_rotation_y(yaw);
    let local_center = (local_min + local_max) * 0.5 * CITY_SCALE;
    let rotated = rot * local_center;
    Transform {
        translation: Vec3::new(
            center.x - rotated.x,
            floor_y - local_min.y * CITY_SCALE,
            center.y - rotated.z,
        ),
        rotation: rot,
        scale: Vec3::splat(CITY_SCALE),
    }
}

struct Piece {
    file: &'static str,
    center: Vec2,
    floor_y: f32,
    yaw: f32,
    local_min: Vec3,
    local_max: Vec3,
}

fn city_pieces() -> Vec<Piece> {
    let mut pieces = Vec::new();
    pieces.push(Piece {
        file: "SM_MM00266-3Lane_wp_intersection_01.glb",
        center: Vec2::ZERO,
        floor_y: 0.0,
        yaw: 0.0,
        local_min: Vec3::new(-1420.1, 0.0, -1421.4),
        local_max: Vec3::new(1423.1, 15.0, 1459.9),
    });
    let straight_min = Vec3::new(-1398.3, -0.1, -200.0);
    let straight_max = Vec3::new(1400.0, 15.0, 200.0);
    for (center, yaw) in [
        (Vec2::new(28.2, 0.0), 0.0),
        (Vec2::new(-28.2, 0.0), 0.0),
        (Vec2::new(0.0, 28.2), std::f32::consts::FRAC_PI_2),
        (Vec2::new(0.0, -28.2), -std::f32::consts::FRAC_PI_2),
    ] {
        pieces.push(Piece {
            file: "SM_MM00266-3Lane_wp_Straight_01.glb",
            center,
            floor_y: 0.0,
            yaw,
            local_min: straight_min,
            local_max: straight_max,
        });
    }
    for (file, center, local_min, local_max, yaw) in [
        (
            "SM_MM00268_Bench_1.glb",
            Vec2::new(5.0, 11.0),
            Vec3::new(-126.7, 0.0, -29.3),
            Vec3::new(126.9, 93.4, 34.7),
            0.0,
        ),
        (
            "SM_MM00278_Trashcan_1.glb",
            Vec2::new(8.0, 11.0),
            Vec3::new(-39.2, 0.0, -39.2),
            Vec3::new(39.2, 94.1, 39.2),
            0.0,
        ),
        (
            "SM_MM00281_Fire_Hydrant.glb",
            Vec2::new(-5.0, 11.0),
            Vec3::new(-18.6, 0.0, -23.8),
            Vec3::new(26.3, 94.4, 23.8),
            0.0,
        ),
        (
            "SM_MM00284_Exterior_Light_Streetlight.glb",
            Vec2::new(11.0, 12.5),
            Vec3::new(-15.8, 0.0, -21.6),
            Vec3::new(380.5, 794.2, 21.4),
            std::f32::consts::PI,
        ),
        (
            "SM_MM00274_Bus_Stop.glb",
            Vec2::new(-9.0, 10.5),
            Vec3::new(-70.8, 0.0, -214.5),
            Vec3::new(79.3, 270.4, 214.5),
            std::f32::consts::FRAC_PI_2,
        ),
    ] {
        pieces.push(Piece {
            file,
            center,
            floor_y: 0.0,
            yaw,
            local_min,
            local_max,
        });
    }
    pieces
}

/// One corner volume. `min` is the south-west corner on the ground plane.
/// `door` is the outward normal of the side that opens toward the crossing.
#[derive(Clone, Copy)]
struct Shell {
    index: u8,
    min: Vec2,
    size: Vec2,
    door: Vec3,
    kit: KitKind,
}

#[derive(Clone, Copy)]
enum KitKind {
    Storefront,
    Block,
}

#[derive(Clone, Copy)]
enum ShellPart {
    Roof,
    /// Outward normal on the ground plane. The mesh's local +Z is that front.
    Wall(Vec3),
}

#[derive(Component)]
struct BuildingShell {
    index: u8,
    min: Vec2,
    max: Vec2,
}

#[derive(Component, Clone, Copy)]
struct ShellLink {
    index: u8,
    part: ShellPart,
}

struct Module {
    file: &'static str,
    center: Vec2,
    floor_y: f32,
    yaw: f32,
    local_min: Vec3,
    local_max: Vec3,
    building: u8,
    part: ShellPart,
}

struct KitSpec {
    door_file: &'static str,
    door_width: f32,
    door_min: Vec3,
    door_max: Vec3,
    wall_file: &'static str,
    wall_min: Vec3,
    wall_max: Vec3,
    glass_file: &'static str,
    glass_min: Vec3,
    glass_max: Vec3,
    upper_file: &'static str,
    upper_min: Vec3,
    upper_max: Vec3,
    upper_y: f32,
    trim_file: Option<&'static str>,
    trim_min: Vec3,
    trim_max: Vec3,
    trim_y: f32,
    roof_y: f32,
}

fn kit_spec(kit: KitKind) -> KitSpec {
    match kit {
        KitKind::Storefront => KitSpec {
            door_file: "SM_MM00252-GroundFloor_H_Door_03_Large.glb",
            door_width: 8.0,
            door_min: Vec3::new(-800.0, -250.0, -120.1),
            door_max: Vec3::new(0.0, 700.0, 111.9),
            wall_file: "SM_MM00252-GroundFloor_H_GridWall_01.glb",
            wall_min: Vec3::new(-400.0, -250.0, -8.6),
            wall_max: Vec3::new(0.0, 700.0, 2.9),
            glass_file: "SM_MM00252-GroundFloor_H_Windows_01.glb",
            glass_min: Vec3::new(-400.0, -250.0, -8.6),
            glass_max: Vec3::new(0.0, 700.0, 0.2),
            upper_file: "SM_MM00252-Top_Floor_01.glb",
            upper_min: Vec3::new(-400.0, 0.0, -38.2),
            upper_max: Vec3::new(0.0, 400.0, 0.0),
            upper_y: 9.5,
            trim_file: Some("SM_MM00252-Roof_Trim_01.glb"),
            trim_min: Vec3::new(-400.0, -1.4, -99.9),
            trim_max: Vec3::new(0.0, 98.8, 0.3),
            trim_y: 13.5,
            roof_y: 13.5,
        },
        KitKind::Block => KitSpec {
            door_file: "SM_MM00249_Building_02_Ground_Door.glb",
            door_width: 4.0,
            door_min: Vec3::new(-400.0, -300.0, -10.0),
            door_max: Vec3::new(0.0, 400.0, 18.5),
            wall_file: "SM_MM00249_Building_02_Ground_Wall.glb",
            wall_min: Vec3::new(-400.0, -300.0, -10.0),
            wall_max: Vec3::new(0.0, 400.0, 18.5),
            glass_file: "SM_MM00249_Building_02_Ground_Wall.glb",
            glass_min: Vec3::new(-400.0, -300.0, -10.0),
            glass_max: Vec3::new(0.0, 400.0, 18.5),
            upper_file: "SM_MM00249_Building_02_Window.glb",
            upper_min: Vec3::new(-400.0, 0.0, -14.9),
            upper_max: Vec3::new(0.0, 400.0, 18.5),
            upper_y: 7.0,
            trim_file: None,
            trim_min: Vec3::ZERO,
            trim_max: Vec3::ZERO,
            trim_y: 0.0,
            roof_y: 11.0,
        },
    }
}

/// Plots outside the ±14 m crossing and clear of the 4 m carriageways.
fn building_shells() -> [Shell; 4] {
    [
        Shell {
            index: 0,
            min: Vec2::new(16.0, 16.0),
            size: Vec2::splat(16.0),
            door: -Vec3::Z,
            kit: KitKind::Storefront,
        },
        Shell {
            index: 1,
            min: Vec2::new(-32.0, 16.0),
            size: Vec2::splat(16.0),
            door: -Vec3::Z,
            kit: KitKind::Block,
        },
        Shell {
            index: 2,
            min: Vec2::new(16.0, -32.0),
            size: Vec2::splat(16.0),
            door: Vec3::Z,
            kit: KitKind::Block,
        },
        Shell {
            index: 3,
            min: Vec2::new(-32.0, -32.0),
            size: Vec2::splat(16.0),
            door: Vec3::Z,
            kit: KitKind::Storefront,
        },
    ]
}

fn shell_max(shell: &Shell) -> Vec2 {
    shell.min + shell.size
}

/// `(center offset from the wall's start, width, is_door)`.
///
/// A 4 m door replaces the module nearest the middle, so the 4 m kit tiles the
/// whole wall. A wider door is centered and the flanks stay on the 4 m grid.
fn wall_spans(length: f32, door_width: f32, door: bool) -> Vec<(f32, f32, bool)> {
    if !door || (door_width - 4.0).abs() < 0.1 {
        let mut slots = Vec::new();
        let mut cursor = 0.0;
        while cursor + 3.9 < length {
            slots.push(cursor + 2.0);
            cursor += 4.0;
        }
        let mid = length * 0.5;
        let door_slot = slots
            .iter()
            .enumerate()
            .min_by(|(_, left), (_, right)| {
                (*left - mid)
                    .abs()
                    .partial_cmp(&(*right - mid).abs())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(index, _)| index);
        return slots
            .into_iter()
            .enumerate()
            .map(|(index, center)| (center, 4.0, door && door_slot == Some(index)))
            .collect();
    }
    let mut spans = Vec::new();
    let side = (length - door_width) * 0.5;
    let mut cursor = 0.0;
    while cursor + 3.9 < side {
        spans.push((cursor + 2.0, 4.0, false));
        cursor += 4.0;
    }
    spans.push((side + door_width * 0.5, door_width, true));
    cursor = side + door_width;
    while cursor + 3.9 < length {
        spans.push((cursor + 2.0, 4.0, false));
        cursor += 4.0;
    }
    spans
}

struct PieceMesh {
    file: &'static str,
    floor_y: f32,
    local_min: Vec3,
    local_max: Vec3,
    part: ShellPart,
}

fn push_module(modules: &mut Vec<Module>, shell: &Shell, center: Vec2, yaw: f32, piece: PieceMesh) {
    modules.push(Module {
        file: piece.file,
        center,
        floor_y: piece.floor_y,
        yaw,
        local_min: piece.local_min,
        local_max: piece.local_max,
        building: shell.index,
        part: piece.part,
    });
}

fn push_wall(
    modules: &mut Vec<Module>,
    shell: &Shell,
    outward: Vec3,
    start: Vec2,
    along: Vec2,
    length: f32,
) {
    let kit = kit_spec(shell.kit);
    let door = outward.dot(shell.door) > 0.9;
    let yaw = heading_for(outward, 0.0);
    let wall = ShellPart::Wall(outward);
    for (offset, width, is_door) in wall_spans(length, kit.door_width, door) {
        let center = start + along * offset;
        let ground = if is_door {
            PieceMesh {
                file: kit.door_file,
                floor_y: 0.0,
                local_min: kit.door_min,
                local_max: kit.door_max,
                part: wall,
            }
        } else if door {
            PieceMesh {
                file: kit.wall_file,
                floor_y: 0.0,
                local_min: kit.wall_min,
                local_max: kit.wall_max,
                part: wall,
            }
        } else {
            PieceMesh {
                file: kit.glass_file,
                floor_y: 0.0,
                local_min: kit.glass_min,
                local_max: kit.glass_max,
                part: wall,
            }
        };
        push_module(modules, shell, center, yaw, ground);
        let mut upper = offset - width * 0.5 + 2.0;
        let end = offset + width * 0.5;
        while upper < end - 0.1 {
            let upper_center = start + along * upper;
            push_module(
                modules,
                shell,
                upper_center,
                yaw,
                PieceMesh {
                    file: kit.upper_file,
                    floor_y: kit.upper_y,
                    local_min: kit.upper_min,
                    local_max: kit.upper_max,
                    part: wall,
                },
            );
            if let Some(trim) = kit.trim_file {
                push_module(
                    modules,
                    shell,
                    upper_center,
                    yaw,
                    PieceMesh {
                        file: trim,
                        floor_y: kit.trim_y,
                        local_min: kit.trim_min,
                        local_max: kit.trim_max,
                        part: ShellPart::Roof,
                    },
                );
            }
            upper += 4.0;
        }
    }
}

fn building_modules() -> Vec<Module> {
    let mut modules = Vec::new();
    for shell in building_shells() {
        let x0 = shell.min.x;
        let z0 = shell.min.y;
        let w = shell.size.x;
        let d = shell.size.y;
        push_wall(
            &mut modules,
            &shell,
            -Vec3::Z,
            Vec2::new(x0, z0),
            Vec2::X,
            w,
        );
        push_wall(
            &mut modules,
            &shell,
            Vec3::Z,
            Vec2::new(x0, z0 + d),
            Vec2::X,
            w,
        );
        push_wall(
            &mut modules,
            &shell,
            -Vec3::X,
            Vec2::new(x0, z0),
            Vec2::Y,
            d,
        );
        push_wall(
            &mut modules,
            &shell,
            Vec3::X,
            Vec2::new(x0 + w, z0),
            Vec2::Y,
            d,
        );
    }
    modules
}

fn shell_contains(min: Vec2, max: Vec2, point: Vec2) -> bool {
    point.x > min.x && point.x < max.x && point.y > min.y && point.y < max.y
}

/// Direction from the focus toward the camera, flattened. Read from [`rig_transform`].
fn camera_planar_offset(rig: &IsometricRig) -> Vec3 {
    let camera = rig_transform(rig);
    let mut to_camera = camera.translation - rig.focus;
    to_camera.y = 0.0;
    to_camera.normalize_or_zero()
}

/// Inside a shell, the roof and every wall facing the camera are hidden.
fn part_visible(part: ShellPart, inside: bool, to_camera: Vec3) -> bool {
    if !inside {
        return true;
    }
    match part {
        ShellPart::Roof => false,
        ShellPart::Wall(outward) => outward.dot(to_camera) <= 0.0,
    }
}

/// One solid box. Walls share the footprint edges the meshes sit on. Roofs do not block walking.
#[derive(Clone, Copy)]
struct Volume {
    min: Vec3,
    max: Vec3,
    shell: u8,
    part: ShellPart,
}

fn push_solid(
    volumes: &mut Vec<Volume>,
    shell: &Shell,
    outward: Vec3,
    start: Vec2,
    along: Vec2,
    length: f32,
    top: f32,
) {
    let kit = kit_spec(shell.kit);
    let door = outward.dot(shell.door) > 0.9;
    let inward = Vec2::new(-outward.x, -outward.z);
    for (offset, width, is_door) in wall_spans(length, kit.door_width, door) {
        if is_door {
            continue;
        }
        let center = start + along * offset;
        let half = along * (width * 0.5);
        let a = center - half - inward * WALL_OUTSET;
        let b = center + half + inward * WALL_INSET;
        let min = a.min(b);
        let max = a.max(b);
        volumes.push(Volume {
            min: Vec3::new(min.x, 0.0, min.y),
            max: Vec3::new(max.x, top, max.y),
            shell: shell.index,
            part: ShellPart::Wall(outward),
        });
    }
}

/// Wall and roof boxes. The door span is missing, so the opening matches the mesh.
fn building_volumes() -> Vec<Volume> {
    let mut volumes = Vec::new();
    for shell in building_shells() {
        let kit = kit_spec(shell.kit);
        let top = kit.roof_y + 0.3;
        let x0 = shell.min.x;
        let z0 = shell.min.y;
        let w = shell.size.x;
        let d = shell.size.y;
        push_solid(
            &mut volumes,
            &shell,
            -Vec3::Z,
            Vec2::new(x0, z0),
            Vec2::X,
            w,
            top,
        );
        push_solid(
            &mut volumes,
            &shell,
            Vec3::Z,
            Vec2::new(x0, z0 + d),
            Vec2::X,
            w,
            top,
        );
        push_solid(
            &mut volumes,
            &shell,
            -Vec3::X,
            Vec2::new(x0, z0),
            Vec2::Y,
            d,
            top,
        );
        push_solid(
            &mut volumes,
            &shell,
            Vec3::X,
            Vec2::new(x0 + w, z0),
            Vec2::Y,
            d,
            top,
        );
        let margin = Vec2::splat(0.4);
        let min = shell.min - margin;
        let max = shell_max(&shell) + margin;
        volumes.push(Volume {
            min: Vec3::new(min.x, kit.roof_y, min.y),
            max: Vec3::new(max.x, kit.roof_y + 0.4, max.y),
            shell: shell.index,
            part: ShellPart::Roof,
        });
    }
    volumes
}

#[derive(Clone, Copy)]
struct Portal {
    shell: u8,
    center: Vec2,
    outward: Vec3,
    width: f32,
}

/// The one doorway on each shell, in the same slot the wall meshes use.
fn door_portals() -> Vec<Portal> {
    let mut portals = Vec::new();
    for shell in building_shells() {
        let kit = kit_spec(shell.kit);
        let x0 = shell.min.x;
        let z0 = shell.min.y;
        let w = shell.size.x;
        let d = shell.size.y;
        let walls = [
            (-Vec3::Z, Vec2::new(x0, z0), Vec2::X, w),
            (Vec3::Z, Vec2::new(x0, z0 + d), Vec2::X, w),
            (-Vec3::X, Vec2::new(x0, z0), Vec2::Y, d),
            (Vec3::X, Vec2::new(x0 + w, z0), Vec2::Y, d),
        ];
        for (outward, start, along, length) in walls {
            if outward.dot(shell.door) < 0.9 {
                continue;
            }
            for (offset, width, is_door) in wall_spans(length, kit.door_width, true) {
                if !is_door {
                    continue;
                }
                portals.push(Portal {
                    shell: shell.index,
                    center: start + along * offset,
                    outward,
                    width,
                });
            }
        }
    }
    portals
}

fn portal_axes(portal: &Portal) -> (Vec2, Vec2) {
    let along = Vec2::new(-portal.outward.z, portal.outward.x);
    let inward = Vec2::new(-portal.outward.x, -portal.outward.z);
    (along, inward)
}

/// Distance from a ground point to the door slab.
fn portal_distance(pos: Vec2, portal: &Portal) -> f32 {
    let (along, _) = portal_axes(portal);
    let along_t = (pos - portal.center)
        .dot(along)
        .clamp(-portal.width * 0.5, portal.width * 0.5);
    pos.distance(portal.center + along * along_t)
}

fn nearest_portal(pos: Vec2, portals: &[Portal]) -> Option<usize> {
    portals
        .iter()
        .enumerate()
        .filter_map(|(index, portal)| {
            let distance = portal_distance(pos, portal);
            (distance <= DOOR_REACH).then_some((index, distance))
        })
        .min_by(|left, right| {
            left.1
                .partial_cmp(&right.1)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(index, _)| index)
}

/// Closed doors fill the mesh gap. Open doors leave it out.
fn closed_door_volume(portal: &Portal) -> Volume {
    let (along, inward) = portal_axes(portal);
    let half = along * (portal.width * 0.5);
    let a = portal.center - half - inward * WALL_OUTSET;
    let b = portal.center + half + inward * WALL_INSET;
    let min = a.min(b);
    let max = a.max(b);
    Volume {
        min: Vec3::new(min.x, 0.0, min.y),
        max: Vec3::new(max.x, 2.8, max.y),
        shell: portal.shell,
        part: ShellPart::Wall(portal.outward),
    }
}

fn solid_volumes(open: &[bool; 4]) -> Vec<Volume> {
    let mut volumes = building_volumes();
    for portal in door_portals() {
        if !open[portal.shell as usize] {
            volumes.push(closed_door_volume(&portal));
        }
    }
    volumes
}

/// Toggle the doorway the walker is standing at. Returns whether one changed.
fn toggle_nearby_door(open: &mut [bool; 4], pos: Vec2) -> bool {
    let portals = door_portals();
    let Some(index) = nearest_portal(pos, &portals) else {
        return false;
    };
    let shell = portals[index].shell as usize;
    open[shell] = !open[shell];
    true
}

#[derive(Resource, Default)]
struct DoorStates {
    open: [bool; 4],
}

#[derive(Component)]
struct DoorLeaf {
    shell: u8,
}

fn push_circle(pos: Vec2, radius: f32, min: Vec2, max: Vec2) -> Vec2 {
    let closest = Vec2::new(pos.x.clamp(min.x, max.x), pos.y.clamp(min.y, max.y));
    let away = pos - closest;
    let dist_sq = away.length_squared();
    if dist_sq > 1e-10 {
        let dist = dist_sq.sqrt();
        if dist < radius {
            return pos + away / dist * (radius - dist);
        }
        return pos;
    }
    let left = pos.x - min.x;
    let right = max.x - pos.x;
    let down = pos.y - min.y;
    let up = max.y - pos.y;
    let (pen, dir) = if left <= right && left <= down && left <= up {
        (left, Vec2::new(-1.0, 0.0))
    } else if right <= down && right <= up {
        (right, Vec2::X)
    } else if down <= up {
        (down, Vec2::new(0.0, -1.0))
    } else {
        (up, Vec2::Y)
    };
    pos + dir * (pen + radius)
}

/// Slide `to` out of every wall. Roofs are ignored. A long step is split so it cannot jump a wall.
fn collide_move(from: Vec3, to: Vec3, volumes: &[Volume]) -> Vec3 {
    let mut pos = Vec2::new(from.x, from.z);
    let delta = Vec2::new(to.x - from.x, to.z - from.z);
    let len = delta.length();
    // Thinner than the wall, so a step cannot land on the far side and get pushed through.
    let steps = ((len / 0.15).ceil() as i32).clamp(1, 80);
    let piece = delta / steps as f32;
    for _ in 0..steps {
        pos.x += piece.x;
        pos = push_volumes(pos, volumes);
        pos.y += piece.y;
        pos = push_volumes(pos, volumes);
    }
    Vec3::new(pos.x, STREET_Y, pos.y)
}

fn push_volumes(mut pos: Vec2, volumes: &[Volume]) -> Vec2 {
    for _ in 0..3 {
        for volume in volumes {
            if !matches!(volume.part, ShellPart::Wall(_)) {
                continue;
            }
            pos = push_circle(
                pos,
                BODY_RADIUS,
                Vec2::new(volume.min.x, volume.min.z),
                Vec2::new(volume.max.x, volume.max.z),
            );
        }
    }
    pos
}

fn ray_hits_volume(origin: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> bool {
    segment_entry(origin, dir, min, max).is_some()
}

/// Entry distance along `dir` when the ray meets the box. `dir` is a unit vector.
fn segment_entry(origin: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    let mut t_min: f32 = 0.0;
    let mut t_max: f32 = 80.0;
    for axis in 0..3 {
        let origin_axis = origin[axis];
        let dir_axis = dir[axis];
        if dir_axis.abs() < 1e-8 {
            if origin_axis < min[axis] || origin_axis > max[axis] {
                return None;
            }
            continue;
        }
        let inv = 1.0 / dir_axis;
        let (mut near, mut far) = (
            (min[axis] - origin_axis) * inv,
            (max[axis] - origin_axis) * inv,
        );
        if near > far {
            std::mem::swap(&mut near, &mut far);
        }
        t_min = t_min.max(near);
        t_max = t_max.min(far);
        if t_min > t_max {
            return None;
        }
    }
    (t_min > 0.02 && t_min <= t_max).then_some(t_min)
}

/// Stops a shot on the first still-visible wall, roof, or closed door.
fn shot_stop(from: Vec3, to: Vec3, feet: Vec3, rig: &IsometricRig, doors_open: &[bool; 4]) -> Vec3 {
    let delta = to - from;
    let reach = delta.length();
    if reach < 1e-4 {
        return to;
    }
    let dir = delta / reach;
    let planar = camera_planar_offset(rig);
    let feet_xz = Vec2::new(feet.x, feet.z);
    let mut open = [false; 4];
    for shell in building_shells() {
        if shell_contains(shell.min, shell_max(&shell), feet_xz) {
            open[shell.index as usize] = true;
        }
    }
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

/// True when a visible wall, roof, or closed door sits on the orthographic ray from the chest toward the camera.
fn character_occluded(feet: Vec3, rig: &IsometricRig, doors_open: &[bool; 4]) -> bool {
    let camera = rig_transform(rig);
    let to_camera = (camera.translation - rig.focus).normalize_or_zero();
    if to_camera.length_squared() < 0.5 {
        return false;
    }
    let planar = camera_planar_offset(rig);
    let feet_xz = Vec2::new(feet.x, feet.z);
    let mut open = [false; 4];
    for shell in building_shells() {
        if shell_contains(shell.min, shell_max(&shell), feet_xz) {
            open[shell.index as usize] = true;
        }
    }
    let sample = feet + Vec3::Y;
    for volume in solid_volumes(doors_open) {
        let inside = open.get(volume.shell as usize).copied().unwrap_or(false);
        if !part_visible(volume.part, inside, planar) {
            continue;
        }
        if ray_hits_volume(sample, to_camera, volume.min, volume.max) {
            return true;
        }
    }
    false
}

fn spawn_world(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut clips: ResMut<WarriorClips>,
    mut fire: ResMut<FireClips>,
) {
    clips.gltf = server.load(WARRIOR);
    if asset_folder().join(COMBAT_DIR).join("fire.glb").is_file() {
        fire.gltf = Some(server.load(format!("{COMBAT_DIR}/fire.glb")));
    }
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
            parent.spawn((
                PlayerAvatar,
                WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(WARRIOR))),
                Transform::IDENTITY,
                Visibility::Visible,
            ));
        });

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
    commands.spawn((
        DirectionalLight {
            illuminance: 6_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(18.0, 28.0, 12.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    let mut ground = StandardMaterial {
        base_color: Color::srgb(0.16, 0.17, 0.18),
        perceptual_roughness: 0.95,
        ..default()
    };
    if asset_folder().join(GROUND_TEX).is_file() {
        let image: Handle<Image> = server.load(GROUND_TEX);
        commands.insert_resource(GroundTexture(image.clone()));
        ground.base_color = Color::WHITE;
        ground.base_color_texture = Some(image);
        // The plane is 180 m across. Tile the road texture about every 8 m.
        ground.uv_transform = bevy::math::Affine2::from_scale(Vec2::splat(22.0));
    }
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::new(Vec3::Y, Vec2::splat(90.0)))),
        MeshMaterial3d(materials.add(ground)),
        Transform::from_xyz(0.0, -0.02, 0.0),
    ));

    let folder = asset_folder().join(CITY_DIR);
    for piece in city_pieces() {
        let path = folder.join(piece.file);
        if !path.is_file() {
            bevy::log::warn!("city mesh missing at {}", path.display());
            continue;
        }
        commands.spawn((
            WorldAssetRoot(
                server.load(
                    GltfAssetLabel::Scene(0).from_asset(format!("{CITY_DIR}/{}", piece.file)),
                ),
            ),
            piece_transform(
                piece.center,
                piece.floor_y,
                piece.local_min,
                piece.local_max,
                piece.yaw,
            ),
            Visibility::Visible,
        ));
    }
    let floor_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.45, 0.40, 0.34),
        perceptual_roughness: 0.9,
        ..default()
    });
    let roof_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.33, 0.34, 0.36),
        perceptual_roughness: 0.82,
        ..default()
    });
    for module in building_modules() {
        let path = folder.join(module.file);
        if !path.is_file() {
            bevy::log::warn!("city mesh missing at {}", path.display());
            continue;
        }
        let mut spawned =
            commands.spawn((
                WorldAssetRoot(server.load(
                    GltfAssetLabel::Scene(0).from_asset(format!("{CITY_DIR}/{}", module.file)),
                )),
                piece_transform(
                    module.center,
                    module.floor_y,
                    module.local_min,
                    module.local_max,
                    module.yaw,
                ),
                Visibility::Visible,
                ShellLink {
                    index: module.building,
                    part: module.part,
                },
            ));
        if module.file.contains("Door") && module.floor_y < 0.01 {
            spawned.insert(DoorLeaf {
                shell: module.building,
            });
        }
    }
    spawn_interiors(&mut commands, &server);
    spawn_targets(&mut commands, &mut meshes, &mut materials);
    for shell in building_shells() {
        let max = shell_max(&shell);
        let center = (shell.min + max) * 0.5;
        let kit = kit_spec(shell.kit);
        commands.spawn((
            BuildingShell {
                index: shell.index,
                min: shell.min,
                max,
            },
            Mesh3d(meshes.add(Cuboid::new(shell.size.x - 0.5, 0.06, shell.size.y - 0.5))),
            MeshMaterial3d(floor_material.clone()),
            Transform::from_xyz(center.x, STREET_Y - 0.02, center.y),
            Visibility::Visible,
        ));
        commands.spawn((
            ShellLink {
                index: shell.index,
                part: ShellPart::Roof,
            },
            Mesh3d(meshes.add(Cuboid::new(shell.size.x + 0.8, 0.28, shell.size.y + 0.8))),
            MeshMaterial3d(roof_material.clone()),
            Transform::from_xyz(center.x, kit.roof_y + 0.14, center.y),
            Visibility::Visible,
        ));
    }
}

#[derive(Resource)]
struct GroundTexture(Handle<Image>);

fn tile_ground(
    mut images: ResMut<Assets<Image>>,
    mut events: MessageReader<AssetEvent<Image>>,
    ground: Option<Res<GroundTexture>>,
) {
    let Some(ground) = ground else {
        return;
    };
    for event in events.read() {
        let id = match event {
            AssetEvent::Added { id } | AssetEvent::LoadedWithDependencies { id } => *id,
            _ => continue,
        };
        if id != ground.0.id() {
            continue;
        }
        let Some(mut image) = images.get_mut(id) else {
            continue;
        };
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            ..default()
        });
    }
}

fn spawn_hint(mut commands: Commands) {
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(16.0),
            left: Val::Px(16.0),
            padding: UiRect::all(Val::Px(8.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.05, 0.06, 0.08, 0.72)),
        Text::new(
            "Left click or WASD to walk. R toggles run. Q and E turn the camera. F uses a door.",
        ),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::srgb(0.93, 0.95, 0.97)),
        GaitReadout,
    ));
}

struct Prop {
    file: &'static str,
    center: Vec2,
    yaw: f32,
    /// Vault meshes are centimetres. A metres-authored mesh uses 1.
    scale: f32,
}

/// One furnished room in each shell. The seat system drops each mesh onto the floor.
fn interior_props() -> Vec<Prop> {
    vec![
        // North-east storefront: a dining room.
        Prop {
            file: "SM_MM10698-dining_table.glb",
            center: Vec2::new(24.0, 24.0),
            yaw: 0.0,
            scale: CITY_SCALE,
        },
        Prop {
            file: "SM_MM10698-dining_chair.glb",
            center: Vec2::new(22.2, 24.0),
            yaw: heading_for(Vec3::X, 0.0),
            scale: CITY_SCALE,
        },
        Prop {
            file: "SM_MM10698-dining_chair.glb",
            center: Vec2::new(25.8, 24.0),
            yaw: heading_for(-Vec3::X, 0.0),
            scale: CITY_SCALE,
        },
        Prop {
            file: "SM_MM04959-potted_plant.glb",
            center: Vec2::new(29.0, 29.0),
            yaw: 0.0,
            scale: CITY_SCALE,
        },
        // North-west block: a living room.
        Prop {
            file: "SM_MM03975-sofa.glb",
            center: Vec2::new(-24.0, 28.5),
            yaw: heading_for(-Vec3::Z, 0.0),
            scale: CITY_SCALE,
        },
        Prop {
            file: "SM_MM03757-armchair.glb",
            center: Vec2::new(-28.5, 22.0),
            yaw: heading_for(Vec3::X, 0.0),
            scale: CITY_SCALE,
        },
        Prop {
            file: "SM_MM09624-side_table.glb",
            center: Vec2::new(-22.0, 24.0),
            yaw: 0.0,
            scale: CITY_SCALE,
        },
        Prop {
            file: "SM_MM06321-table_lamp.glb",
            center: Vec2::new(-22.0, 24.0),
            yaw: 0.0,
            scale: CITY_SCALE,
        },
        // South-east block: a bedroom.
        Prop {
            file: "SM_MM01179-bed_Full.glb",
            center: Vec2::new(24.0, -26.0),
            yaw: 0.0,
            scale: CITY_SCALE,
        },
        Prop {
            file: "SM_MM09624-side_table.glb",
            center: Vec2::new(28.5, -22.0),
            yaw: 0.0,
            scale: CITY_SCALE,
        },
        Prop {
            file: "SM_MM06321-table_lamp.glb",
            center: Vec2::new(28.5, -22.0),
            yaw: 0.0,
            scale: CITY_SCALE,
        },
        // South-west storefront: a motel room and a kitchen run.
        Prop {
            file: "SM_Bed.glb",
            center: Vec2::new(-26.0, -27.0),
            yaw: 0.0,
            scale: CITY_SCALE,
        },
        Prop {
            file: "SM_Desk01.glb",
            center: Vec2::new(-20.5, -20.5),
            yaw: heading_for(-Vec3::Z, 0.0),
            scale: CITY_SCALE,
        },
        // The desk is 3 m along Z and 0.7 m along X. Sit on its east side, facing it.
        Prop {
            file: "SM_Chair.glb",
            center: Vec2::new(-19.8, -20.5),
            yaw: heading_for(-Vec3::X, 0.0),
            scale: CITY_SCALE,
        },
        Prop {
            file: "SM_Cabinet.glb",
            center: Vec2::new(-29.0, -20.0),
            yaw: heading_for(Vec3::X, 0.0),
            scale: CITY_SCALE,
        },
        Prop {
            file: "SM_MM01830-kitchen_cabinet.glb",
            center: Vec2::new(-24.0, -29.2),
            yaw: heading_for(Vec3::Z, 0.0),
            scale: CITY_SCALE,
        },
        Prop {
            file: "SM_Armchair.glb",
            center: Vec2::new(-18.8, -26.5),
            yaw: heading_for(-Vec3::X, 0.0),
            scale: CITY_SCALE,
        },
    ]
}

fn spawn_interiors(commands: &mut Commands, server: &AssetServer) {
    let folder = asset_folder().join(INTERIOR_DIR);
    for prop in interior_props() {
        let path = folder.join(prop.file);
        if !path.is_file() {
            bevy::log::warn!("interior mesh missing at {}", path.display());
            continue;
        }
        commands.spawn((
            WorldAssetRoot(server.load(
                GltfAssetLabel::Scene(0).from_asset(format!("{INTERIOR_DIR}/{}", prop.file)),
            )),
            Transform {
                translation: Vec3::new(prop.center.x, STREET_Y, prop.center.y),
                rotation: Quat::from_rotation_y(prop.yaw),
                scale: Vec3::splat(prop.scale),
            },
            Visibility::Visible,
            Seat {
                center: prop.center,
                yaw: prop.yaw,
                scale: prop.scale,
                lift: if prop.file.contains("lamp") {
                    0.62
                } else {
                    0.0
                },
            },
        ));
    }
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
struct RangeTarget;

fn spawn_targets(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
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
        let yaw = heading_for(toward_origin, 0.0);
        commands
            .spawn((
                RangeTarget,
                Transform::from_xyz(spot.x, STREET_Y, spot.y)
                    .with_rotation(Quat::from_rotation_y(yaw)),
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

#[derive(Component)]
struct Seat {
    center: Vec2,
    yaw: f32,
    scale: f32,
    /// Metres above the street after the mesh bottom is planted. Lamps use the table top.
    lift: f32,
}

#[derive(Component)]
struct Seated;

fn seat_props(
    mut commands: Commands,
    children: Query<&Children>,
    mut roots: Query<(Entity, &Seat, &mut Transform), Without<Seated>>,
    meshes: Query<(&GlobalTransform, &Aabb)>,
) {
    for (entity, seat, mut transform) in &mut roots {
        let mut min = Vec3::splat(f32::MAX);
        let mut max = Vec3::splat(f32::MIN);
        let mut any = false;
        for node in children.iter_descendants(entity) {
            let Ok((global, aabb)) = meshes.get(node) else {
                continue;
            };
            any = true;
            let center = Vec3::from(aabb.center);
            let extents = Vec3::from(aabb.half_extents);
            for sx in [-1.0_f32, 1.0] {
                for sy in [-1.0_f32, 1.0] {
                    for sz in [-1.0_f32, 1.0] {
                        let point =
                            global.transform_point(center + Vec3::new(sx, sy, sz) * extents);
                        min = min.min(point);
                        max = max.max(point);
                    }
                }
            }
        }
        if !any {
            continue;
        }
        transform.translation += Vec3::new(
            seat.center.x - (min.x + max.x) * 0.5,
            STREET_Y + seat.lift - min.y,
            seat.center.y - (min.z + max.z) * 0.5,
        );
        transform.rotation = Quat::from_rotation_y(seat.yaw);
        transform.scale = Vec3::splat(seat.scale);
        commands.entity(entity).insert(Seated);
    }
}

fn load_fire_clips(mut fire: ResMut<FireClips>, assets: Res<Assets<Gltf>>) {
    if fire.settled {
        return;
    }
    let Some(handle) = fire.gltf.clone() else {
        fire.settled = true;
        return;
    };
    let Some(gltf) = assets.get(&handle) else {
        return;
    };
    for (name, clip) in &gltf.named_animations {
        let name = name.to_ascii_lowercase();
        if name.contains("pistol") {
            fire.pistol = Some(clip.clone());
        } else if name.contains("rifle") {
            fire.rifle = Some(clip.clone());
        }
    }
    if fire.pistol.is_none() || fire.rifle.is_none() {
        bevy::log::warn!("fire.glb is missing a pistol or rifle clip");
    }
    fire.settled = true;
}

fn load_clips(mut clips: ResMut<WarriorClips>, assets: Res<Assets<Gltf>>) {
    if clips.idle.is_some() {
        return;
    }
    let Some(gltf) = assets.get(&clips.gltf) else {
        return;
    };
    for (name, handle) in &gltf.named_animations {
        let name = name.to_ascii_lowercase();
        if name.starts_with("idle") {
            clips.idle = Some(handle.clone());
        } else if name.starts_with("walk") {
            clips.walk = Some(handle.clone());
        } else if name.starts_with("run") {
            clips.run = Some(handle.clone());
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn arm_avatar(
    mut commands: Commands,
    clips: Res<WarriorClips>,
    fire: Res<FireClips>,
    planted: Res<RunPlanted>,
    children: Query<&Children>,
    avatars: Query<Entity, With<PlayerAvatar>>,
    players: Query<(), With<AnimationPlayer>>,
    armed: Query<(), With<ClipNodes>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    if !planted.0 || !fire.settled {
        return;
    }
    let Some(set) = clips.ready() else {
        return;
    };
    for avatar in &avatars {
        for entity in children.iter_descendants(avatar) {
            if players.get(entity).is_err() || armed.get(entity).is_ok() {
                continue;
            }
            let mut handles = vec![set.idle.clone(), set.walk.clone(), set.run.clone()];
            let pistol_at = fire.pistol.clone().map(|handle| {
                handles.push(handle);
                handles.len() - 1
            });
            let rifle_at = fire.rifle.clone().map(|handle| {
                handles.push(handle);
                handles.len() - 1
            });
            let (graph, nodes) = AnimationGraph::from_clips(handles);
            commands.entity(entity).insert((
                AnimationGraphHandle(graphs.add(graph)),
                AnimationTransitions::new(),
                ClipNodes {
                    idle: nodes[0],
                    walk: nodes[1],
                    run: nodes[2],
                    pistol: pistol_at.map(|index| nodes[index]),
                    rifle: rifle_at.map(|index| nodes[index]),
                },
                ShownPose(None),
                ShownShot(0),
            ));
        }
    }
}

fn zoom(mut rig: ResMut<IsometricRig>, scroll: Option<Res<AccumulatedMouseScroll>>) {
    let Some(scroll) = scroll else {
        return;
    };
    if scroll.delta.y == 0.0 {
        return;
    }
    rig.ortho_scale = (rig.ortho_scale - scroll.delta.y).clamp(MIN_ORTHO, MAX_ORTHO);
}

fn follow_walker(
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

fn sync_camera(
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

type AimedTarget<'a> = (Entity, &'a Transform);

#[allow(clippy::too_many_arguments)]
fn walk_input(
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
) {
    let Ok((mut transform, mut walker)) = walker.single_mut() else {
        return;
    };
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
    if mouse.just_pressed(MouseButton::Right) {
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
    let shoot = mouse.just_pressed(MouseButton::Left)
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
    } else if mouse.just_pressed(MouseButton::Left)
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

fn spawn_tracer(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    from: Vec3,
    to: Vec3,
) {
    let delta = to - from;
    let length = delta.length().max(0.05);
    let mid = from + delta * 0.5;
    commands.spawn((
        Tracer { life: 0.08 },
        Mesh3d(meshes.add(Cuboid::new(0.03, 0.03, 1.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.86, 0.35),
            unlit: true,
            emissive: LinearRgba::rgb(1.0, 0.7, 0.2),
            ..default()
        })),
        Transform::from_translation(mid)
            .looking_at(to, Vec3::Y)
            .with_scale(Vec3::new(1.0, 1.0, length)),
    ));
}

fn drive_animation(
    walker: Query<&Walker>,
    mut anims: Query<(
        &ClipNodes,
        &mut ShownPose,
        &mut ShownShot,
        &mut AnimationTransitions,
        &mut AnimationPlayer,
    )>,
) {
    let Ok(walker) = walker.single() else {
        return;
    };
    for (nodes, mut shown, mut shown_shot, mut transitions, mut player) in &mut anims {
        let pose = fire_pose(walker, nodes);
        if !fire_pose_changed(shown.0, shown_shot.0, pose, walker.shot) {
            continue;
        }
        shown.0 = Some(pose);
        shown_shot.0 = walker.shot;
        let node = match pose {
            Pose::Gait(Gait::Idle) => nodes.idle,
            Pose::Gait(Gait::Walk) => nodes.walk,
            Pose::Gait(Gait::Run) => nodes.run,
            Pose::Pistol => nodes.pistol.unwrap_or(nodes.idle),
            Pose::Rifle => nodes.rifle.unwrap_or(nodes.idle),
        };
        let playing = transitions.play(&mut player, node, Duration::from_secs_f32(0.12));
        if matches!(pose, Pose::Gait(_)) {
            playing.repeat();
        }
    }
}

fn fire_pose(walker: &Walker, nodes: &ClipNodes) -> Pose {
    if walker.fire_left > 0.0 {
        match walker.weapon {
            Weapon::Pistol if nodes.pistol.is_some() => return Pose::Pistol,
            Weapon::Rifle if nodes.rifle.is_some() => return Pose::Rifle,
            _ => {}
        }
    }
    Pose::Gait(walker.gait)
}

/// A repeated click keeps the same pose enum. The shot id is what restarts the clip.
fn fire_pose_changed(shown: Option<Pose>, shown_shot: u32, pose: Pose, shot: u32) -> bool {
    if shown != Some(pose) {
        return true;
    }
    shown_shot != shot && matches!(pose, Pose::Pistol | Pose::Rifle)
}

#[derive(Component)]
struct Tracer {
    life: f32,
}

fn fade_tracers(
    mut commands: Commands,
    time: Res<Time>,
    mut tracers: Query<(Entity, &mut Tracer)>,
) {
    for (entity, mut tracer) in &mut tracers {
        tracer.life -= time.delta_secs();
        if tracer.life <= 0.0 {
            commands.entity(entity).despawn();
        }
    }
}

#[derive(Component)]
struct GunModel {
    weapon: Weapon,
}

#[derive(Component)]
struct GunsAttached;

fn is_right_hand(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let name = name.rsplit([':', '|']).next().unwrap_or(name.as_str());
    name == "hand_r" || name == "righthand" || name == "right_hand"
}

/// Grip on `hand_r`. Fingers point along that bone's local +Y.
///
/// Exported scene bounds: the pistol muzzle is mesh +X and the rifle muzzle is
/// mesh −X. `pistol_shot` finishes with the forearm on parent +Z and that aim
/// on hand local +Z. `rifle_shot` has a straight frame where the aim is hand
/// local +Y. Slide-up is mesh +Y; the twist keeps it off the palm.
/// The child scale cancels the walker's person scale so the mesh stays in metres.
fn gun_grip(weapon: Weapon) -> Transform {
    let scale = 1.0 / CHARACTER_SCALE;
    let (translation, rotation) = match weapon {
        Weapon::Pistol => (
            Vec3::new(0.0, 0.08, 0.02),
            Quat::from_axis_angle(Vec3::Z, std::f32::consts::PI)
                * Quat::from_rotation_arc(Vec3::X, Vec3::Z),
        ),
        Weapon::Rifle => (
            Vec3::new(0.04, 0.06, 0.1),
            Quat::from_mat3(&Mat3::from_cols(
                Vec3::new(0.0, -1.0, 0.0),
                Vec3::new(-1.0, 0.0, 0.0),
                Vec3::new(0.0, 0.0, -1.0),
            )),
        ),
    };
    Transform {
        translation,
        rotation,
        scale: Vec3::splat(scale),
    }
}

fn attach_guns(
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
                parent.spawn((
                    GunModel {
                        weapon: Weapon::Rifle,
                    },
                    WorldAssetRoot(server.load(
                        GltfAssetLabel::Scene(0).from_asset(format!("{COMBAT_DIR}/rifle.glb")),
                    )),
                    gun_grip(Weapon::Rifle),
                    Visibility::Hidden,
                ));
            });
        }
        commands.entity(avatar).insert(GunsAttached);
    }
}

fn show_equipped_gun(walker: Query<&Walker>, mut guns: Query<(&GunModel, &mut Visibility)>) {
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

fn refresh_hint(walker: Query<&Walker>, mut text: Query<&mut Text, With<GaitReadout>>) {
    let Ok(walker) = walker.single() else {
        return;
    };
    let mode = if walker.running { "run" } else { "walk" };
    let gait = match walker.gait {
        Gait::Idle => "standing",
        Gait::Walk => "walking",
        Gait::Run => "running",
    };
    for mut line in &mut text {
        let weapon = match walker.weapon {
            Weapon::Pistol => "pistol",
            Weapon::Rifle => "rifle",
        };
        let aim = if walker.lock.is_some() {
            "locked"
        } else {
            "no target"
        };
        *line = Text::new(format!(
            "WASD or left click walks. R run ({mode}). Q E turn. F door. Right click locks, left click shoots ({weapon}, {aim}). {gait}."
        ));
    }
}

/// Run pelvis X is forward of the idle hips (root rest sends local +X to parent +Z).
/// Keep the vertical bob, and put the hips on the idle baseline so the blend does not slide.
fn plant_pelvis_sample(idle: Vec3, run_at_start: Vec3, sample: Vec3) -> Vec3 {
    Vec3::new(idle.x, idle.y, sample.z + (idle.z - run_at_start.z))
}

#[derive(Resource, Default)]
struct RunPlanted(bool);

/// Rebase every run translation that does not already sit on the idle pose.
///
/// The clip's own target ids are used. Looking the pelvis up by entity name
/// misses the curve when that id is not the one stored on the clip, and the
/// early-out then leaves the hips a half-metre forward of the idle pose.
fn plant_run_clip(
    clips: Res<WarriorClips>,
    mut assets: ResMut<Assets<AnimationClip>>,
    mut planted: ResMut<RunPlanted>,
) {
    if planted.0 {
        return;
    }
    let (Some(idle_handle), Some(run_handle)) = (clips.idle.clone(), clips.run.clone()) else {
        return;
    };
    let Some(idle_clip) = assets.get(&idle_handle) else {
        return;
    };
    let Some(run_clip) = assets.get(&run_handle) else {
        return;
    };
    let targets: Vec<AnimationTargetId> = run_clip.curves().keys().copied().collect();
    let mut edits = Vec::new();
    for target in targets {
        let Some(idle_t) =
            idle_clip.sample_clamped(animated_field!(Transform::translation), target, 0.0)
        else {
            continue;
        };
        let Some(run_start) =
            run_clip.sample_clamped(animated_field!(Transform::translation), target, 0.0)
        else {
            continue;
        };
        if (run_start - idle_t).length() < 0.02 {
            continue;
        }
        let duration = run_clip.duration().max(1.0 / 60.0);
        let steps = 31;
        let mut keys = Vec::with_capacity(steps);
        let mut complete = true;
        for i in 0..steps {
            let t = duration * (i as f32) / (steps as f32 - 1.0);
            let Some(sample) =
                run_clip.sample_clamped(animated_field!(Transform::translation), target, t)
            else {
                complete = false;
                break;
            };
            keys.push((t, plant_pelvis_sample(idle_t, run_start, sample)));
        }
        if complete && let Ok(curve) = UnevenSampleAutoCurve::new(keys) {
            edits.push((target, curve));
        }
    }
    if edits.is_empty() {
        bevy::log::info!("run translations already match the idle pose");
        planted.0 = true;
        return;
    }
    bevy::log::info!(
        "planted {} run translation curves onto the idle hips",
        edits.len()
    );
    let Some(mut run_clip) = assets.get_mut(&run_handle) else {
        return;
    };
    let property = animated_field!(Transform::translation);
    for (target, curve) in edits {
        let Some(curves) = run_clip.curves_for_target_mut(target) else {
            continue;
        };
        curves.retain(|curve| curve.0.evaluator_id() != property.evaluator_id());
        curves.push(VariableCurve::new(AnimatableCurve::new(
            animated_field!(Transform::translation),
            curve,
        )));
    }
    planted.0 = true;
}

#[derive(Clone, Copy)]
enum Turn {
    Left,
    Right,
}

/// Q orbits the camera toward its left. E orbits it toward its right.
fn turn_yaw(yaw: f32, turn: Turn) -> f32 {
    let step = match turn {
        Turn::Left => -90.0,
        Turn::Right => 90.0,
    };
    (yaw + step).rem_euclid(360.0)
}

fn turn_camera(keys: Res<ButtonInput<KeyCode>>, mut rig: ResMut<IsometricRig>) {
    let mut yaw = rig.yaw_degrees;
    if keys.just_pressed(KeyCode::KeyQ) {
        yaw = turn_yaw(yaw, Turn::Left);
    }
    if keys.just_pressed(KeyCode::KeyE) {
        yaw = turn_yaw(yaw, Turn::Right);
    }
    rig.yaw_degrees = yaw;
}

/// Depth-always extension on the one skinned mesh.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
struct XrayExtension {}

impl MaterialExtension for XrayExtension {
    fn alpha_mode() -> Option<AlphaMode> {
        // After the opaque buildings, so depth-compare Always can cover them.
        Some(AlphaMode::Blend)
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(depth) = descriptor.depth_stencil.as_mut() {
            depth.depth_write_enabled = Some(false);
            depth.depth_compare = Some(CompareFunction::Always);
        }
        Ok(())
    }
}

type SilhouetteMaterial = ExtendedMaterial<StandardMaterial, XrayExtension>;
type TexturedMaterial = MeshMaterial3d<StandardMaterial>;
type GoldMaterial = MeshMaterial3d<SilhouetteMaterial>;
type ShownBody<'a> = (
    Entity,
    &'a BodyMaterial,
    &'a ViewVisibility,
    Has<XrayOutline>,
    Option<&'a SilhouetteGate>,
);

/// First visible frame swaps the material type so the GPU uniform is rebuilt.
/// The next frame puts the real material back. After that, only occlusion flips it.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum SilhouetteGate {
    Warming,
    Live,
}

#[derive(Component)]
struct XrayOutline;

#[derive(Component)]
struct XraySource;

/// The glTF material, kept so the body can come back when the wall no longer hides it.
#[derive(Component)]
struct BodyMaterial(Handle<StandardMaterial>);

#[derive(Resource)]
struct XrayMaterial(Handle<SilhouetteMaterial>);

// `StandardMaterial` is wide enough that the extended asset type trips clippy.
#[allow(clippy::type_complexity)]
fn prepare_xray(
    mut commands: Commands,
    mut materials: ResMut<Assets<SilhouetteMaterial>>,
    mut ready: Local<bool>,
) {
    if *ready {
        return;
    }
    *ready = true;
    commands.insert_resource(XrayMaterial(materials.add(SilhouetteMaterial {
        base: StandardMaterial {
            base_color: Color::srgb(1.0, 0.78, 0.22),
            unlit: true,
            cull_mode: None,
            alpha_mode: AlphaMode::Blend,
            ..default()
        },
        extension: XrayExtension {},
    })));
}

#[allow(clippy::type_complexity)]
fn attach_xray(
    mut commands: Commands,
    avatars: Query<Entity, With<PlayerAvatar>>,
    children: Query<&Children>,
    meshes: Query<&MeshMaterial3d<StandardMaterial>, (With<SkinnedMesh>, Without<BodyMaterial>)>,
) {
    // One skinned mesh. Query `MeshMaterial3d` directly.
    for avatar in &avatars {
        for entity in children.iter_descendants(avatar) {
            let Ok(material) = meshes.get(entity) else {
                continue;
            };
            commands.entity(entity).insert((
                XraySource,
                NoFrustumCulling,
                BodyMaterial(material.0.clone()),
            ));
        }
    }
}

fn double_side_city(
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut events: MessageReader<AssetEvent<StandardMaterial>>,
) {
    for event in events.read() {
        let id = match event {
            AssetEvent::Added { id } | AssetEvent::LoadedWithDependencies { id } => *id,
            _ => continue,
        };
        if let Some(mut material) = materials.get_mut(id) {
            material.cull_mode = None;
        }
    }
}

fn open_shells(
    rig: Res<IsometricRig>,
    walker: Query<&Transform, With<Walker>>,
    shells: Query<&BuildingShell>,
    doors: Res<DoorStates>,
    mut parts: Query<(&ShellLink, Option<&DoorLeaf>, &mut Visibility)>,
) {
    let Ok(walker) = walker.single() else {
        return;
    };
    let feet = Vec2::new(walker.translation.x, walker.translation.z);
    let to_camera = camera_planar_offset(&rig);
    let mut open = [false; 4];
    for shell in &shells {
        if (shell.index as usize) < open.len() && shell_contains(shell.min, shell.max, feet) {
            open[shell.index as usize] = true;
        }
    }
    for (link, leaf, mut visibility) in &mut parts {
        let swung = leaf.is_some_and(|leaf| {
            doors
                .open
                .get(leaf.shell as usize)
                .copied()
                .unwrap_or(false)
        });
        let inside = (link.index as usize) < open.len() && open[link.index as usize];
        let next = if swung || !part_visible(link.part, inside, to_camera) {
            Visibility::Hidden
        } else {
            Visibility::Visible
        };
        if *visibility != next {
            *visibility = next;
        }
    }
}

/// Gold body only while a visible wall or roof hides it. The textured material
/// is put back as soon as the wall is gone, so the gold cannot stay painted on.
fn show_xray(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
    rig: Res<IsometricRig>,
    doors: Res<DoorStates>,
    xray: Option<Res<XrayMaterial>>,
    walker: Query<&Transform, With<Walker>>,
    meshes: Query<ShownBody, (With<SkinnedMesh>, With<BodyMaterial>)>,
) {
    let Some(xray) = xray else {
        return;
    };
    let Ok(walker) = walker.single() else {
        return;
    };
    let occluded = character_occluded(walker.translation, &rig, &doors.open);
    for (entity, body, visible, outlined, gate) in &meshes {
        // A material change while the mesh is culled is dropped by extract.
        if !visible.get() {
            continue;
        }
        let mut entity = commands.entity(entity);
        match gate {
            None => {
                entity.remove::<TexturedMaterial>().insert((
                    MeshMaterial3d(xray.0.clone()),
                    XrayOutline,
                    SilhouetteGate::Warming,
                ));
            }
            Some(SilhouetteGate::Warming) => {
                entity.insert(SilhouetteGate::Live);
                if !occluded {
                    restore_textured(&mut entity, &mut materials, body);
                }
            }
            Some(SilhouetteGate::Live) => {
                if occluded && !outlined {
                    entity
                        .remove::<TexturedMaterial>()
                        .insert((MeshMaterial3d(xray.0.clone()), XrayOutline));
                } else if !occluded && outlined {
                    restore_textured(&mut entity, &mut materials, body);
                }
            }
        }
    }
}

/// A fresh material handle so the skinned uniform rebuilds.
fn restore_textured(
    entity: &mut EntityCommands,
    materials: &mut Assets<StandardMaterial>,
    body: &BodyMaterial,
) {
    let source = materials.get(&body.0).cloned().unwrap_or_default();
    let handle = materials.add(source);
    entity
        .remove::<GoldMaterial>()
        .remove::<XrayOutline>()
        .insert(MeshMaterial3d(handle));
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn flattened_forward_cross_up_is_world_right() {
        let forward = Vec3::new(0.0, 0.0, -1.0);
        let right = forward.cross(Vec3::Y);
        assert!((right - Vec3::X).length() < 1e-4);
    }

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
    fn heading_keeps_each_clip_front_on_the_travel_direction() {
        let north = Vec3::Z;
        assert!(heading_for(north, WALK_CLIP_YAW).abs() < 1e-4);
        assert!(heading_for(north, RUN_CLIP_YAW).abs() < 1e-4);
        assert!(heading_for(north, IDLE_CLIP_YAW).abs() < 1e-4);
        // Screen-left travel is (−X, +Z) under this camera. Its heading is −π/4,
        // which is the travel yaw, so the run pose stays pointed along travel.
        let screen_left = Vec3::new(-1.0, 0.0, 1.0);
        let left_heading = heading_for(screen_left, RUN_CLIP_YAW);
        assert!((left_heading + std::f32::consts::FRAC_PI_4).abs() < 1e-4);
        let screen_right = Vec3::new(1.0, 0.0, -1.0);
        let right_heading = heading_for(screen_right, RUN_CLIP_YAW);
        assert!((right_heading - std::f32::consts::FRAC_PI_4 * 3.0).abs() < 1e-4);
        let east = heading_for(Vec3::X, WALK_CLIP_YAW);
        assert!((east - std::f32::consts::FRAC_PI_2).abs() < 1e-4);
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
    fn ground_ray_hits_the_street_and_pieces_sit_on_the_floor() {
        let hit = ground_hit(Vec3::new(0.0, 10.0, 0.0), Vec3::new(1.0, -1.0, 0.0)).unwrap();
        assert!((hit - Vec3::new(10.0 - STREET_Y, STREET_Y, 0.0)).length() < 1e-3);
        assert!(ground_hit(Vec3::Y, Vec3::Y).is_none());
        let placed = piece_transform(
            Vec2::ZERO,
            0.0,
            Vec3::new(-400.0, -250.0, -120.0),
            Vec3::new(0.0, 700.0, 112.0),
            0.0,
        );
        let bottom = placed.translation.y + (-250.0) * CITY_SCALE;
        assert!(bottom.abs() < 1e-3);
        assert!((CHARACTER_SCALE * MESH_HEIGHT - TARGET_HEIGHT).abs() < 1e-3);
    }

    #[test]
    fn city_block_names_the_vault_meshes() {
        let pieces = city_pieces();
        assert!(
            pieces
                .iter()
                .any(|piece| piece.file.contains("intersection"))
        );
        assert!(pieces.iter().any(|piece| piece.file.contains("Straight")));
        assert!(pieces.iter().any(|piece| piece.file.contains("Bus_Stop")));
        let folder = PathBuf::from("assets").join(CITY_DIR);
        // Present on this machine after the vault export. The bytes stay gitignored.
        if folder.is_dir() {
            assert!(folder.join("SM_MM00266-3Lane_wp_Straight_01.glb").is_file());
        }
    }

    #[test]
    fn stopping_a_run_does_not_slide_the_hips_backward() {
        // Root rest. Local +X becomes parent +Z, which is forward when the parent yaw is 0.
        let root = Quat::from_xyzw(-0.5, -0.5, -0.5, 0.5);
        assert!((root * Vec3::X - Vec3::Z).length() < 1e-4);
        let idle = Vec3::new(0.0, 0.0, 0.577);
        let start = Vec3::new(0.555, -0.032, 0.494);
        let later = Vec3::new(0.555, -0.032, 0.520);
        let offset = root * (start - idle);
        assert!(offset.z > 0.5);
        let planted_start = plant_pelvis_sample(idle, start, start);
        assert!((planted_start - idle).length() < 1e-4);
        let planted_later = plant_pelvis_sample(idle, start, later);
        assert!((planted_later.z - (idle.z + 0.026)).abs() < 1e-4);
        assert!((root * (planted_start - idle)).length() < 1e-3);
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

    #[test]
    fn buildings_are_closed_volumes_off_the_roads() {
        let shells = building_shells();
        assert_eq!(shells.len(), 4);
        let modules = building_modules();
        for shell in shells {
            let max = shell_max(&shell);
            let crosses_north_south = shell.min.x < 2.0 && max.x > -2.0;
            let crosses_east_west = shell.min.y < 2.0 && max.y > -2.0;
            assert!(!crosses_north_south && !crosses_east_west);
            assert!(shell_contains(shell.min, max, shell.min + shell.size * 0.5));
            assert!(!shell_contains(shell.min, max, shell.min));
            for outward in [Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z] {
                assert!(modules.iter().any(|module| {
                    module.building == shell.index
                        && matches!(module.part, ShellPart::Wall(normal) if normal.dot(outward) > 0.9)
                }));
            }
        }
        let door = modules
            .iter()
            .find(|module| module.building == 0 && module.file.contains("Door"))
            .unwrap();
        assert!((door.center.x - 24.0).abs() < 1e-3);
        assert!((door.center.y - 16.0).abs() < 1e-3);
        for (length, door_width, door) in [(16.0, 8.0, true), (16.0, 4.0, true), (16.0, 4.0, false)]
        {
            let spans = wall_spans(length, door_width, door);
            let mut covered = 0.0;
            for (center, width, _) in spans {
                assert!((center - width * 0.5 - covered).abs() < 1e-3);
                covered += width;
            }
            assert!((covered - length).abs() < 1e-3);
        }
    }

    #[test]
    fn entering_hides_the_roof_and_the_walls_facing_the_camera() {
        let rig = block_rig();
        let to_camera = camera_planar_offset(&rig);
        assert!(to_camera.x > 0.0 && to_camera.z > 0.0);
        assert!(part_visible(ShellPart::Roof, false, to_camera));
        assert!(!part_visible(ShellPart::Roof, true, to_camera));
        assert!(!part_visible(ShellPart::Wall(Vec3::X), true, to_camera));
        assert!(!part_visible(ShellPart::Wall(Vec3::Z), true, to_camera));
        assert!(part_visible(ShellPart::Wall(-Vec3::X), true, to_camera));
        assert!(part_visible(ShellPart::Wall(-Vec3::Z), true, to_camera));
        let mut turned = rig;
        turned.yaw_degrees = turn_yaw(rig.yaw_degrees, Turn::Left);
        let to_camera = camera_planar_offset(&turned);
        assert!(!part_visible(ShellPart::Wall(-Vec3::X), true, to_camera));
        assert!(!part_visible(ShellPart::Wall(Vec3::Z), true, to_camera));
        assert!(part_visible(ShellPart::Wall(Vec3::X), true, to_camera));
        assert!(part_visible(ShellPart::Wall(-Vec3::Z), true, to_camera));
    }

    #[test]
    fn walls_block_and_doors_let_the_walker_through() {
        let volumes = building_volumes();
        let open = Vec3::new(0.0, STREET_Y, 0.0);
        let crossed = collide_move(open, Vec3::new(6.0, STREET_Y, 0.0), &volumes);
        assert!((crossed.x - 6.0).abs() < 1e-3);
        assert!((crossed.z).abs() < 1e-3);

        // South wall of the north-east storefront, beside the door.
        let into_wall = collide_move(
            Vec3::new(18.0, STREET_Y, 10.0),
            Vec3::new(18.0, STREET_Y, 22.0),
            &volumes,
        );
        assert!(into_wall.z < 16.0);
        // Closed doors fill the gap. An open flag leaves the same slot walkable.
        let closed = solid_volumes(&[false; 4]);
        let opened = solid_volumes(&[true; 4]);
        let shut_door = collide_move(
            Vec3::new(24.0, STREET_Y, 10.0),
            Vec3::new(24.0, STREET_Y, 22.0),
            &closed,
        );
        assert!(shut_door.z < 16.0);
        let through_door = collide_move(
            Vec3::new(24.0, STREET_Y, 10.0),
            Vec3::new(24.0, STREET_Y, 22.0),
            &opened,
        );
        assert!(through_door.z > 20.0);
        let mut doors = [false; 4];
        assert!(toggle_nearby_door(&mut doors, Vec2::new(24.0, 14.0)));
        assert!(doors[0]);
        assert!(!toggle_nearby_door(&mut doors, Vec2::ZERO));
        let inside = collide_move(
            Vec3::new(24.0, STREET_Y, 24.0),
            Vec3::new(26.0, STREET_Y, 26.0),
            &volumes,
        );
        assert!((inside.x - 26.0).abs() < 1e-2);
        assert!((inside.z - 26.0).abs() < 1e-2);
        // 4 m door on the north-west block, south edge. The slot nearest the middle is x=-26.
        let shut_block = collide_move(
            Vec3::new(-26.0, STREET_Y, 10.0),
            Vec3::new(-26.0, STREET_Y, 22.0),
            &closed,
        );
        assert!(shut_block.z < 16.0);
        let block_door = collide_move(
            Vec3::new(-26.0, STREET_Y, 10.0),
            Vec3::new(-26.0, STREET_Y, 22.0),
            &opened,
        );
        assert!(block_door.z > 20.0);
        let block_wall = collide_move(
            Vec3::new(-30.0, STREET_Y, 10.0),
            Vec3::new(-30.0, STREET_Y, 22.0),
            &volumes,
        );
        assert!(block_wall.z < 16.0);
    }

    #[test]
    fn the_outline_is_only_on_while_a_building_hides_the_body() {
        let rig = block_rig();
        let shut = [false; 4];
        assert!(!character_occluded(SPAWN, &rig, &shut));
        // South of the north-east building: that volume is between the body and the camera.
        assert!(character_occluded(
            Vec3::new(24.0, STREET_Y, 8.0),
            &rig,
            &shut
        ));
        // Farther toward the camera than the building, the wall is behind the body.
        assert!(!character_occluded(
            Vec3::new(24.0, STREET_Y, 40.0),
            &rig,
            &shut
        ));
        // Inside, the roof and the camera-facing walls are open, so the rim stays off.
        assert!(!character_occluded(
            Vec3::new(24.0, STREET_Y, 24.0),
            &rig,
            &shut
        ));
    }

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
    fn the_motel_chair_faces_the_desk() {
        let props = interior_props();
        let desk = props
            .iter()
            .find(|prop| prop.file == "SM_Desk01.glb")
            .unwrap();
        let chair = props
            .iter()
            .find(|prop| prop.file == "SM_Chair.glb")
            .unwrap();
        let toward = Vec3::new(
            desk.center.x - chair.center.x,
            0.0,
            desk.center.y - chair.center.y,
        );
        let facing = Quat::from_rotation_y(chair.yaw) * Vec3::Z;
        assert!(facing.dot(toward.normalize()) > 0.9);
    }

    #[test]
    fn gun_muzzles_follow_the_firing_hand() {
        let pistol = gun_grip(Weapon::Pistol).rotation;
        assert!(pistol.mul_vec3(Vec3::X).dot(Vec3::Z) > 0.99);
        assert!(pistol.mul_vec3(Vec3::Y).dot(-Vec3::Y) > 0.99);
        let rifle = gun_grip(Weapon::Rifle).rotation;
        assert!(rifle.mul_vec3(-Vec3::X).dot(Vec3::Y) > 0.99);
        assert!(rifle.mul_vec3(Vec3::Y).dot(-Vec3::X) > 0.99);
    }

    #[test]
    fn a_second_shot_replays_the_same_fire_pose() {
        assert!(fire_pose_changed(None, 0, Pose::Pistol, 1));
        assert!(!fire_pose_changed(Some(Pose::Pistol), 1, Pose::Pistol, 1));
        assert!(fire_pose_changed(Some(Pose::Pistol), 1, Pose::Pistol, 2));
        assert!(fire_pose_changed(
            Some(Pose::Pistol),
            2,
            Pose::Gait(Gait::Idle),
            2
        ));
        assert!(!fire_pose_changed(
            Some(Pose::Gait(Gait::Idle)),
            1,
            Pose::Gait(Gait::Idle),
            2
        ));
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
