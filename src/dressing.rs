use bevy::gltf::GltfAssetLabel;
use bevy::prelude::*;
use bevy::world_serialization::WorldAssetRoot;

use crate::components::{Civilian, Police, SquadMember, Vehicle};
use crate::flow::AppFlow;

/// Kenney mini-character mesh height, in metres, from the POSITION accessor.
const MESH_HEIGHT: f32 = 0.671;
/// Squad capsules stand with their origin 1.1 m above the street.
const FOOT_DROP: f32 = 1.1;
const TARGET_HEIGHT: f32 = 1.8;

pub const CHARACTER_SCALE: f32 = TARGET_HEIGHT / MESH_HEIGHT;

pub const SQUAD_CHARACTERS: [&str; 4] = [
    "kenney/mini-characters/character-male-a.glb",
    "kenney/mini-characters/character-female-a.glb",
    "kenney/mini-characters/character-male-b.glb",
    "kenney/mini-characters/character-female-b.glb",
];
pub const CIVILIAN_CHARACTER: &str = "kenney/mini-characters/character-female-c.glb";
pub const POLICE_CHARACTER: &str = "kenney/mini-characters/character-male-c.glb";
pub const SEDAN: &str = "kenney/car-kit/Models/GLB format/sedan.glb";

const ROAD_STRAIGHT: &str = "kenney/city-kit-roads/Models/GLB format/road-straight.glb";
const ROAD_CROSS: &str = "kenney/city-kit-roads/Models/GLB format/road-crossroad.glb";
const BUILDING_A: &str = "kenney/city-kit-commercial/Models/GLB format/building-a.glb";
const BUILDING_D: &str = "kenney/city-kit-commercial/Models/GLB format/building-d.glb";
const BUILDING_E: &str = "kenney/city-kit-commercial/Models/GLB format/building-e.glb";
const BUILDING_LOW: &str = "kenney/city-kit-commercial/Models/GLB format/low-detail-building-a.glb";
const LIGHT: &str = "kenney/city-kit-roads/Models/GLB format/light-square.glb";
const CONE: &str = "kenney/city-kit-roads/Models/GLB format/construction-cone.glb";

/// One Kenney prop in the harbor street. Scale turns the 1 m road tiles into 4 m tiles.
#[derive(Clone, Debug, PartialEq)]
pub struct StreetProp {
    pub path: &'static str,
    pub translation: Vec3,
    pub scale: f32,
    pub yaw: f32,
}

pub struct DressingPlugin;

impl Plugin for DressingPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppFlow::Mission), (spawn_streets, dress_actors));
    }
}

#[derive(Component)]
struct Dressed;

#[derive(Component)]
struct StreetRoot;

pub fn character_for_index(index: usize) -> &'static str {
    SQUAD_CHARACTERS[index % SQUAD_CHARACTERS.len()]
}

/// The facility occupies roughly x,z in `-6..=6`. Street props stay outside that box.
pub fn clears_facility(position: Vec3) -> bool {
    position.x.abs() > 6.0 || position.z.abs() > 6.0
}

pub fn harbor_streets() -> Vec<StreetProp> {
    let mut props = Vec::new();
    let road_y = 0.02;
    for step in -2..=5 {
        let x = step as f32 * 4.0;
        let cross = (x - 12.0).abs() < 0.1;
        props.push(StreetProp {
            path: if cross { ROAD_CROSS } else { ROAD_STRAIGHT },
            translation: Vec3::new(x, road_y, 12.0),
            scale: 4.0,
            yaw: 0.0,
        });
    }
    for step in -1..=5 {
        let z = step as f32 * 4.0;
        if (z - 12.0).abs() < 0.1 {
            continue;
        }
        props.push(StreetProp {
            path: ROAD_STRAIGHT,
            translation: Vec3::new(12.0, road_y, z),
            scale: 4.0,
            yaw: std::f32::consts::FRAC_PI_2,
        });
    }
    let blocks = [
        (BUILDING_A, Vec3::new(-6.0, 0.0, 20.0), 8.0),
        (BUILDING_D, Vec3::new(4.0, 0.0, 20.0), 8.0),
        (BUILDING_E, Vec3::new(22.0, 0.0, 12.0), 8.0),
        (BUILDING_LOW, Vec3::new(22.0, 0.0, 2.0), 8.0),
        (LIGHT, Vec3::new(-2.0, 0.0, 16.0), 4.0),
        (LIGHT, Vec3::new(16.0, 0.0, 16.0), 4.0),
        (CONE, Vec3::new(8.0, 0.0, 8.0), 3.0),
    ];
    for (path, translation, scale) in blocks {
        props.push(StreetProp {
            path,
            translation,
            scale,
            yaw: 0.0,
        });
    }
    props
}

fn scene_root(server: &AssetServer, path: &'static str) -> impl Bundle {
    (
        WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(path))),
        Visibility::default(),
    )
}

fn spawn_streets(
    mut commands: Commands,
    server: Option<Res<AssetServer>>,
    streets: Query<(), With<StreetRoot>>,
) {
    if streets.iter().next().is_some() {
        return;
    }
    let Some(server) = server else {
        return;
    };
    let root = commands
        .spawn((StreetRoot, Transform::default(), Visibility::default()))
        .id();
    for prop in harbor_streets() {
        commands.entity(root).with_children(|parent| {
            parent.spawn((
                scene_root(&server, prop.path),
                Transform {
                    translation: prop.translation,
                    rotation: Quat::from_rotation_y(prop.yaw),
                    scale: Vec3::splat(prop.scale),
                },
            ));
        });
    }
}

type UndressedSquad<'w, 's> =
    Query<'w, 's, (Entity, &'static SquadMember), (Without<Dressed>, Without<Civilian>)>;

fn dress_actors(
    mut commands: Commands,
    server: Option<Res<AssetServer>>,
    squad: UndressedSquad,
    civilians: Query<Entity, (With<Civilian>, Without<Dressed>)>,
    police: Query<Entity, (With<Police>, Without<Dressed>)>,
    vehicles: Query<Entity, (With<Vehicle>, Without<Dressed>)>,
) {
    let Some(server) = server else {
        return;
    };
    for (entity, member) in &squad {
        let index = member
            .id
            .trim_start_matches('a')
            .parse::<usize>()
            .unwrap_or(1)
            .saturating_sub(1);
        attach_character(
            &mut commands,
            &server,
            entity,
            character_for_index(index),
            FOOT_DROP,
            CHARACTER_SCALE,
        );
    }
    for entity in &civilians {
        attach_character(
            &mut commands,
            &server,
            entity,
            CIVILIAN_CHARACTER,
            FOOT_DROP,
            CHARACTER_SCALE,
        );
    }
    for entity in &police {
        attach_character(
            &mut commands,
            &server,
            entity,
            POLICE_CHARACTER,
            FOOT_DROP,
            CHARACTER_SCALE,
        );
    }
    for entity in &vehicles {
        commands
            .entity(entity)
            .insert(Dressed)
            .with_children(|parent| {
                parent.spawn((
                    scene_root(&server, SEDAN),
                    Transform {
                        translation: Vec3::new(0.0, -0.5, 0.0),
                        scale: Vec3::splat(1.8),
                        ..default()
                    },
                ));
            });
    }
}

fn attach_character(
    commands: &mut Commands,
    server: &AssetServer,
    entity: Entity,
    path: &'static str,
    foot_drop: f32,
    scale: f32,
) {
    commands
        .entity(entity)
        .insert(Dressed)
        .with_children(|parent| {
            parent.spawn((
                scene_root(server, path),
                Transform {
                    translation: Vec3::new(0.0, -foot_drop, 0.0),
                    scale: Vec3::splat(scale),
                    ..default()
                },
            ));
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_and_streets_are_on_disk_and_clear_the_facility() {
        assert!((CHARACTER_SCALE * MESH_HEIGHT - TARGET_HEIGHT).abs() < 0.001);
        assert!(
            std::path::Path::new("assets/kenney/mini-characters/character-male-a.glb").exists()
        );
        assert!(
            std::path::Path::new(
                "assets/kenney/city-kit-roads/Models/GLB format/road-straight.glb"
            )
            .exists()
        );
        let streets = harbor_streets();
        assert!(streets.len() > 8);
        assert!(
            streets
                .iter()
                .any(|prop| prop.path.ends_with("road-crossroad.glb"))
        );
        assert!(streets.iter().all(|prop| clears_facility(prop.translation)));
        assert_eq!(character_for_index(0), SQUAD_CHARACTERS[0]);
        assert_eq!(character_for_index(4), SQUAD_CHARACTERS[0]);
    }
}
