//! Range practice on the city block: bullseye stands, the walker's pistol and rifle,
//! and tracers that stop on the first visible wall or closed door.

use bevy::gltf::GltfAssetLabel;
use bevy::prelude::*;
use bevy::world_serialization::WorldAssetRoot;

use crate::agents::walker::{CHARACTER_SCALE, PlayerAvatar, Walker, heading_for};
use crate::asset_folder;
use crate::camera::IsometricRig;
use crate::camera::block::camera_planar_offset;
use crate::city::block::{STREET_Y, part_visible, segment_entry, shells_holding, solid_volumes};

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

#[derive(Component)]
pub(crate) struct Tracer {
    life: f32,
}

pub(crate) fn spawn_tracer(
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

pub(crate) fn fade_tracers(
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
/// the pistol grip). Both clips hold the trigger hand with its fingers (hand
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
