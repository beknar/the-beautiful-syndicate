//! The city block: one crossing of the Modern City vault (`ModernCic7d29e63edceV2`)
//! with four corner plots. Each plot is a closed volume (four textured walls and a
//! roof) built from those kit meshes, with one door toward the crossing.
//!
//! Walls also exist as boxes ([`Volume`]) so the walker and shots can stop on them.

use bevy::asset::AssetEvent;
use bevy::gltf::GltfAssetLabel;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap};
use bevy::prelude::*;
use bevy::world_serialization::WorldAssetRoot;

use crate::agents::walker::{BODY_RADIUS, Walker, heading_for};
use crate::asset_folder;
use crate::camera::block::{block_rig, camera_planar_offset};
use crate::camera::{IsometricRig, rig_transform};

/// Vault meshes are authored in centimetres.
pub(crate) const CITY_SCALE: f32 = 0.01;
const CITY_DIR: &str = "third-party/city-block/Meshes";
/// Asphalt/concrete from the road kit. Gitignored with the rest of the vault export.
const GROUND_TEX: &str = "third-party/city-block/Textures/ground.png";
/// Top of the intersection mesh. The vault roads are 15 cm thick.
pub(crate) const STREET_Y: f32 = 0.15;
/// Wall thickness past the footprint edge, outward then inward.
const WALL_OUTSET: f32 = 0.12;
const WALL_INSET: f32 = 0.45;
/// How close the walker must stand to swing a door.
const DOOR_REACH: f32 = 2.4;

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
pub(crate) enum ShellPart {
    Roof,
    /// Outward normal on the ground plane. The mesh's local +Z is that front.
    Wall(Vec3),
}

#[derive(Component)]
pub(crate) struct BuildingShell {
    index: u8,
    min: Vec2,
    max: Vec2,
}

#[derive(Component, Clone, Copy)]
pub(crate) struct ShellLink {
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

/// Which shells the feet stand inside. Those shells drop their roof and camera-facing walls.
pub(crate) fn shells_holding(feet: Vec3) -> [bool; 4] {
    let feet_xz = Vec2::new(feet.x, feet.z);
    let mut open = [false; 4];
    for shell in building_shells() {
        if shell_contains(shell.min, shell_max(&shell), feet_xz) {
            open[shell.index as usize] = true;
        }
    }
    open
}

/// Inside a shell, the roof and every wall facing the camera are hidden.
pub(crate) fn part_visible(part: ShellPart, inside: bool, to_camera: Vec3) -> bool {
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
pub(crate) struct Volume {
    pub(crate) min: Vec3,
    pub(crate) max: Vec3,
    pub(crate) shell: u8,
    pub(crate) part: ShellPart,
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

pub(crate) fn solid_volumes(open: &[bool; 4]) -> Vec<Volume> {
    let mut volumes = building_volumes();
    for portal in door_portals() {
        if !open[portal.shell as usize] {
            volumes.push(closed_door_volume(&portal));
        }
    }
    volumes
}

/// Toggle the doorway the walker is standing at. Returns whether one changed.
pub(crate) fn toggle_nearby_door(open: &mut [bool; 4], pos: Vec2) -> bool {
    let portals = door_portals();
    let Some(index) = nearest_portal(pos, &portals) else {
        return false;
    };
    let shell = portals[index].shell as usize;
    open[shell] = !open[shell];
    true
}

#[derive(Resource, Default)]
pub(crate) struct DoorStates {
    pub(crate) open: [bool; 4],
}

#[derive(Component)]
pub(crate) struct DoorLeaf {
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
pub(crate) fn collide_move(from: Vec3, to: Vec3, volumes: &[Volume]) -> Vec3 {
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
pub(crate) fn segment_entry(origin: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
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

/// True when a visible wall, roof, or closed door sits on the orthographic ray from the chest toward the camera.
pub(crate) fn character_occluded(feet: Vec3, rig: &IsometricRig, doors_open: &[bool; 4]) -> bool {
    let camera = rig_transform(rig);
    let to_camera = (camera.translation - rig.focus).normalize_or_zero();
    if to_camera.length_squared() < 0.5 {
        return false;
    }
    let planar = camera_planar_offset(rig);
    let open = shells_holding(feet);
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

#[derive(Resource)]
pub(crate) struct GroundTexture(Handle<Image>);

const SUN_SHADOW_MAP: usize = 4096;
/// In shadow-map texels. Bevy's default (1.8) pushed the walker's shadow off her feet.
const SUN_NORMAL_BIAS: f32 = 0.6;

/// Shadow cascades fitted to the block camera, which looks at the street from `distance`
/// metres. Bevy's defaults run four cascades out to 150 m, the first ending at 10 m, so the
/// street fell in a coarse slice and the walker's shadow came out blurred and detached. The
/// first cascade here holds the street round the camera's focus; the second, the far side
/// of a zoomed-out view.
pub(crate) fn sun_cascades(distance: f32) -> CascadeShadowConfigBuilder {
    CascadeShadowConfigBuilder {
        num_cascades: 2,
        minimum_distance: distance - 25.0,
        first_cascade_far_bound: distance + 15.0,
        maximum_distance: distance + 70.0,
        ..default()
    }
}

/// Ground plane, sun, streets, and the four shells with their floors and roofs.
pub(crate) fn spawn_block(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(DirectionalLightShadowMap {
        size: SUN_SHADOW_MAP,
    });
    commands.spawn((
        DirectionalLight {
            illuminance: 6_000.0,
            shadow_maps_enabled: true,
            shadow_normal_bias: SUN_NORMAL_BIAS,
            ..default()
        },
        sun_cascades(block_rig().distance).build(),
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

pub(crate) fn tile_ground(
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

pub(crate) fn double_side_city(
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

pub(crate) fn open_shells(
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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::agents::walker::SPAWN;
    use crate::camera::block::{Turn, block_rig, turn_yaw};

    #[test]
    fn the_walkers_shadow_falls_in_the_sharp_cascade() {
        // The camera follows the walker, so her feet sit near its focus. Their view depth,
        // and the street a few metres round her, must fall inside the first cascade.
        let rig = block_rig();
        let camera = rig_transform(&rig);
        let cascades = sun_cascades(rig.distance);
        for offset in [
            Vec3::ZERO,
            Vec3::X * 6.0,
            Vec3::Z * -6.0,
            Vec3::new(4.0, 3.0, 4.0),
        ] {
            let depth = (SPAWN + offset - camera.translation).dot(camera.forward().as_vec3());
            assert!(
                depth > cascades.minimum_distance + 5.0
                    && depth < cascades.first_cascade_far_bound - 5.0,
                "depth {depth} outside the first cascade"
            );
        }
    }

    #[test]
    fn pieces_sit_on_the_floor() {
        let placed = piece_transform(
            Vec2::ZERO,
            0.0,
            Vec3::new(-400.0, -250.0, -120.0),
            Vec3::new(0.0, 700.0, 112.0),
            0.0,
        );
        let bottom = placed.translation.y + (-250.0) * CITY_SCALE;
        assert!(bottom.abs() < 1e-3);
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
}
