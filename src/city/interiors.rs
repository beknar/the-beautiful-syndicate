//! One furnished room in each city-block shell. Each prop is planted on the floor once
//! its meshes have bounds, because vault imports arrive with arbitrary pivots.

use bevy::camera::primitives::Aabb;
use bevy::gltf::GltfAssetLabel;
use bevy::prelude::*;
use bevy::world_serialization::WorldAssetRoot;

use super::block::{CITY_SCALE, STREET_Y};
use crate::agents::walker::heading_for;
use crate::asset_folder;

/// Interior and motel static meshes. Gitignored with the rest of the vault export.
const INTERIOR_DIR: &str = "third-party/interiors";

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

/// Where a prop should rest once its bounds are known. Not the vehicle `Seat` in `components`.
#[derive(Component)]
pub(crate) struct PropSeat {
    center: Vec2,
    yaw: f32,
    scale: f32,
    /// Metres above the street after the mesh bottom is planted. Lamps use the table top.
    lift: f32,
}

#[derive(Component)]
pub(crate) struct Seated;

pub(crate) fn spawn_interiors(mut commands: Commands, server: Res<AssetServer>) {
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
            PropSeat {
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

pub(crate) fn seat_props(
    mut commands: Commands,
    children: Query<&Children>,
    mut roots: Query<(Entity, &PropSeat, &mut Transform), Without<Seated>>,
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
