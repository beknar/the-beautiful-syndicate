//! City-block view for the `graphics` branch.
//!
//! The character is Tripo's `Warrior3.glb` (bind front is +Z: the toe bones point +Z).
//! Idle, walk, and run leave the root bone on the bind rest, which maps local +Z to
//! world +Y. Facing is parent yaw only. The street is the Modern City vault
//! (`ModernCic7d29e63edceV2`), which the heaven JSON does not path out. Those meshes
//! are centimetres, with the kit's base-color textures embedded. The surround plane
//! uses the road texture when that export is present.

use std::time::Duration;

use bevy::asset::AssetEvent;
use bevy::gltf::GltfAssetLabel;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::prelude::*;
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
const MIN_ORTHO: f32 = 8.0;
const MAX_ORTHO: f32 = 48.0;

/// Vault meshes are authored in centimetres.
const CITY_SCALE: f32 = 0.01;
const CITY_DIR: &str = "third-party/city-block/Meshes";
/// Asphalt/concrete from the road kit. Gitignored with the rest of the vault export.
const GROUND_TEX: &str = "third-party/city-block/Textures/ground.png";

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
        app.insert_resource(block_rig())
            .init_resource::<WarriorClips>()
            .add_systems(Startup, (spawn_world, spawn_hint))
            .add_systems(
                Update,
                (
                    load_clips,
                    arm_avatar,
                    zoom,
                    follow_walker,
                    sync_camera,
                    drive_animation,
                    refresh_hint,
                    tile_ground,
                )
                    .chain(),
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

#[derive(Component)]
struct Walker {
    running: bool,
    destination: Option<Vec3>,
    gait: Gait,
    facing: Vec3,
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

#[derive(Component)]
struct ClipNodes {
    idle: AnimationNodeIndex,
    walk: AnimationNodeIndex,
    run: AnimationNodeIndex,
}

#[derive(Component)]
struct ShownGait(Option<Gait>);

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
    // Storefronts face the crossing. North faces -Z, south faces +Z.
    facade_storefront(&mut pieces, 16.2, 15.1, std::f32::consts::PI);
    facade_storefront(&mut pieces, -16.2, -15.1, 0.0);
    // Side streets. East faces -X, west faces +X.
    facade_block(&mut pieces, 15.3, -std::f32::consts::FRAC_PI_2);
    facade_block(&mut pieces, -15.3, std::f32::consts::FRAC_PI_2);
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

fn facade_storefront(pieces: &mut Vec<Piece>, door_z: f32, wall_z: f32, yaw: f32) {
    let door_min = Vec3::new(-800.0, -250.0, -120.1);
    let door_max = Vec3::new(0.0, 700.0, 111.9);
    let wall_min = Vec3::new(-400.0, -250.0, -8.6);
    let wall_max = Vec3::new(0.0, 700.0, 2.9);
    let window_min = Vec3::new(-400.0, -250.0, -8.6);
    let window_max = Vec3::new(0.0, 700.0, 0.2);
    let top_min = Vec3::new(-400.0, 0.0, -38.2);
    let top_max = Vec3::new(0.0, 400.0, 0.0);
    let roof_min = Vec3::new(-400.0, -1.4, -99.9);
    let roof_max = Vec3::new(0.0, 98.8, 0.3);
    pieces.push(Piece {
        file: "SM_MM00252-GroundFloor_H_Door_03_Large.glb",
        center: Vec2::new(0.0, door_z),
        floor_y: 0.0,
        yaw,
        local_min: door_min,
        local_max: door_max,
    });
    for x in [-6.0_f32, 6.0] {
        pieces.push(Piece {
            file: "SM_MM00252-GroundFloor_H_GridWall_01.glb",
            center: Vec2::new(x, wall_z),
            floor_y: 0.0,
            yaw,
            local_min: wall_min,
            local_max: wall_max,
        });
    }
    for x in [-10.0_f32, 10.0] {
        pieces.push(Piece {
            file: "SM_MM00252-GroundFloor_H_Windows_01.glb",
            center: Vec2::new(x, wall_z),
            floor_y: 0.0,
            yaw,
            local_min: window_min,
            local_max: window_max,
        });
    }
    for x in [-6.0_f32, -2.0, 2.0, 6.0, -10.0, 10.0] {
        pieces.push(Piece {
            file: "SM_MM00252-Top_Floor_01.glb",
            center: Vec2::new(x, wall_z),
            floor_y: 9.5,
            yaw,
            local_min: top_min,
            local_max: top_max,
        });
        pieces.push(Piece {
            file: "SM_MM00252-Roof_Trim_01.glb",
            center: Vec2::new(x, wall_z),
            floor_y: 13.5,
            yaw,
            local_min: roof_min,
            local_max: roof_max,
        });
    }
}

fn facade_block(pieces: &mut Vec<Piece>, x_center: f32, yaw: f32) {
    let ground_min = Vec3::new(-400.0, -300.0, -10.0);
    let ground_max = Vec3::new(0.0, 400.0, 18.5);
    let upper_min = Vec3::new(-400.0, 0.0, -14.9);
    let upper_max = Vec3::new(0.0, 400.0, 18.5);
    let roof_min = Vec3::new(-200.0, 0.0, -48.0);
    let roof_max = Vec3::new(0.0, 81.2, 0.0);
    for (index, z) in [-6.0_f32, -2.0, 2.0, 6.0].into_iter().enumerate() {
        let file = if index == 1 {
            "SM_MM00249_Building_02_Ground_Door.glb"
        } else {
            "SM_MM00249_Building_02_Ground_Wall.glb"
        };
        pieces.push(Piece {
            file,
            center: Vec2::new(x_center, z),
            floor_y: 0.0,
            yaw,
            local_min: ground_min,
            local_max: ground_max,
        });
        pieces.push(Piece {
            file: "SM_MM00249_Building_02_Window.glb",
            center: Vec2::new(x_center, z),
            floor_y: 7.0,
            yaw,
            local_min: upper_min,
            local_max: upper_max,
        });
        if index % 2 == 0 {
            pieces.push(Piece {
                file: "SM_MM00249_Building_02_Roof_Trim_Tall.glb",
                center: Vec2::new(x_center, z),
                floor_y: 11.0,
                yaw,
                local_min: roof_min,
                local_max: roof_max,
            });
        }
    }
}

fn spawn_world(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut clips: ResMut<WarriorClips>,
) {
    clips.gltf = server.load(WARRIOR);
    commands
        .spawn((
            Walker {
                running: false,
                destination: None,
                gait: Gait::Idle,
                facing: Vec3::Z,
            },
            Transform::from_translation(SPAWN).with_scale(Vec3::splat(CHARACTER_SCALE)),
            Visibility::Visible,
        ))
        .with_children(|parent| {
            // Scale stays on the walker. Spawning the scene replaces this entity's transform.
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
        Text::new("Left click or WASD to walk. R toggles run."),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::srgb(0.93, 0.95, 0.97)),
        GaitReadout,
    ));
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

fn arm_avatar(
    mut commands: Commands,
    clips: Res<WarriorClips>,
    children: Query<&Children>,
    avatars: Query<Entity, With<PlayerAvatar>>,
    players: Query<(), With<AnimationPlayer>>,
    armed: Query<(), With<ClipNodes>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    let Some(set) = clips.ready() else {
        return;
    };
    for avatar in &avatars {
        for entity in children.iter_descendants(avatar) {
            if players.get(entity).is_err() || armed.get(entity).is_ok() {
                continue;
            }
            let (graph, nodes) =
                AnimationGraph::from_clips([set.idle.clone(), set.walk.clone(), set.run.clone()]);
            commands.entity(entity).insert((
                AnimationGraphHandle(graphs.add(graph)),
                AnimationTransitions::new(),
                ClipNodes {
                    idle: nodes[0],
                    walk: nodes[1],
                    run: nodes[2],
                },
                ShownGait(None),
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

fn walk_input(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    mut walker: Query<(&mut Transform, &mut Walker)>,
    time: Res<Time>,
    rig: Res<IsometricRig>,
) {
    let Ok((mut transform, mut walker)) = walker.single_mut() else {
        return;
    };
    walker.running = toggle_run(walker.running, keys.just_pressed(KeyCode::KeyR));
    if mouse.just_pressed(MouseButton::Left)
        && let Ok(window) = windows.single()
        && let Some(cursor) = window.cursor_position()
        && let Ok((camera, camera_transform)) = cameras.single()
        && let Ok(ray) = camera.viewport_to_world(camera_transform, cursor)
        && let Some(hit) = ground_hit(ray.origin, ray.direction.as_vec3())
    {
        walker.destination = Some(hit);
    }
    let (forward, right) = camera_axes(&rig);
    let wish = wish_direction(
        KeyWish {
            forward: keys.pressed(KeyCode::KeyW),
            back: keys.pressed(KeyCode::KeyS),
            left: keys.pressed(KeyCode::KeyA),
            right: keys.pressed(KeyCode::KeyD),
        },
        forward,
        right,
    );
    let step = step_move(
        transform.translation,
        walker.destination,
        wish,
        walker.running,
        time.delta_secs(),
    );
    transform.translation = step.position;
    walker.destination = step.destination;
    walker.gait = step.gait;
    if let Some(travel) = step.travel {
        walker.facing = travel;
    }
    transform.rotation = Quat::from_rotation_y(heading_for(walker.facing, clip_yaw(walker.gait)));
}

fn drive_animation(
    walker: Query<&Walker>,
    mut anims: Query<(
        &ClipNodes,
        &mut ShownGait,
        &mut AnimationTransitions,
        &mut AnimationPlayer,
    )>,
) {
    let Ok(walker) = walker.single() else {
        return;
    };
    for (nodes, mut shown, mut transitions, mut player) in &mut anims {
        if shown.0 == Some(walker.gait) {
            continue;
        }
        shown.0 = Some(walker.gait);
        let node = match walker.gait {
            Gait::Idle => nodes.idle,
            Gait::Walk => nodes.walk,
            Gait::Run => nodes.run,
        };
        transitions
            .play(&mut player, node, Duration::from_secs_f32(0.18))
            .repeat();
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
        *line = Text::new(format!(
            "Left click or WASD to walk. R toggles run (now {mode}). {gait}."
        ));
    }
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
        assert!(
            (right_heading - std::f32::consts::FRAC_PI_4 * 3.0).abs() < 1e-4
                || (right_heading + std::f32::consts::FRAC_PI_4).abs() < 1e-4
        );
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
        assert!(pieces.len() > 20);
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
}
