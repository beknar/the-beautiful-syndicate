use std::collections::HashSet;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use bevy_rapier3d::prelude::{Collider, KinematicCharacterController, RigidBody};

use crate::campaign::Roster;
use crate::components::{
    Civilian, DrugLevels, HasPersuadertron, Health, Selection, SquadMember, Stance, Storey,
};
use crate::ron_asset::parse_ron;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum ObjectiveKind {
    Assassination,
    Persuasion,
    Kidnapping,
    Extraction,
    FacilityDestruction,
    AreaDenial,
    Escort,
    DataTheft,
    WeaponTheft,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Objective {
    pub id: String,
    pub kind: ObjectiveKind,
    pub target: String,
    pub count: u32,
    pub required: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MissionWorld {
    pub squad_alive: u32,
    pub dead: HashSet<String>,
    pub persuaded: HashSet<String>,
    pub in_volume: HashSet<String>,
    pub destroyed: HashSet<String>,
    pub picked_up: HashSet<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Success,
    Failure,
    Ongoing,
}

pub fn evaluate(objectives: &[Objective], world: &MissionWorld) -> Outcome {
    if world.squad_alive == 0 {
        return Outcome::Failure;
    }
    let required_target_lost = objectives.iter().any(|objective| {
        objective.required
            && matches!(
                objective.kind,
                ObjectiveKind::Kidnapping | ObjectiveKind::Escort
            )
            && world.dead.contains(&objective.target)
    });
    if required_target_lost {
        return Outcome::Failure;
    }
    let required_met = objectives
        .iter()
        .filter(|objective| objective.required)
        .all(|objective| objective_met(objective, world));
    if required_met {
        Outcome::Success
    } else {
        Outcome::Ongoing
    }
}

fn objective_met(objective: &Objective, world: &MissionWorld) -> bool {
    match objective.kind {
        ObjectiveKind::Assassination => world.dead.contains(&objective.target),
        ObjectiveKind::Persuasion => world.persuaded.contains(&objective.target),
        ObjectiveKind::Kidnapping => world.in_volume.contains(&objective.target),
        // Authored extraction targets use the squad marker name "squad".
        ObjectiveKind::Extraction => world.in_volume.contains(&objective.target),
        ObjectiveKind::FacilityDestruction => world.destroyed.contains(&objective.target),
        ObjectiveKind::AreaDenial => world.destroyed.len() >= objective.count as usize,
        ObjectiveKind::Escort => {
            world.in_volume.contains(&objective.target) && !world.dead.contains(&objective.target)
        }
        ObjectiveKind::DataTheft | ObjectiveKind::WeaponTheft => {
            world.picked_up.contains(&objective.target)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct MissionRewards {
    pub funds: u32,
    pub research: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct MissionDef {
    pub id: String,
    pub territory: String,
    pub objectives: Vec<Objective>,
    pub rewards: MissionRewards,
    pub captures: Vec<String>,
    pub rain: bool,
}

#[derive(Resource, Clone, Debug)]
pub struct MissionCatalog {
    pub missions: Vec<MissionDef>,
}

impl MissionCatalog {
    pub fn get(&self, id: &str) -> Option<&MissionDef> {
        self.missions.iter().find(|mission| mission.id == id)
    }
}

pub struct MissionsPlugin;

impl Plugin for MissionsPlugin {
    fn build(&self, app: &mut App) {
        let vertical_slice: MissionDef =
            parse_ron(include_str!("../assets/data/missions/vertical_slice.ron"))
                .expect("vertical_slice.ron");
        let all_kinds: MissionDef =
            parse_ron(include_str!("../assets/data/missions/all_kinds.ron"))
                .expect("all_kinds.ron");
        app.insert_resource(MissionCatalog {
            missions: vec![vertical_slice, all_kinds],
        })
        .insert_resource(MissionOutcome(Outcome::Ongoing))
        .add_systems(OnEnter(crate::flow::AppFlow::Mission), spawn_roster_squad)
        .add_systems(FixedUpdate, track_vertical_slice);
    }
}

#[derive(Component)]
struct MissionGround;

/// Squad line on the gray ground, just this side of the facility slab (slab ends at z = 3).
pub const SQUAD_SPAWN_Z: f32 = 4.5;

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MissionOutcome(pub Outcome);

fn spawn_roster_squad(
    mut commands: Commands,
    squad: Query<(), (With<SquadMember>, Without<Civilian>)>,
    ground: Query<(), With<MissionGround>>,
    roster: Option<Res<Roster>>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
) {
    let Some(roster) = roster else {
        return;
    };
    if ground.is_empty() {
        let mut entity = commands.spawn((
            MissionGround,
            Transform::from_xyz(0.0, -0.5, 0.0),
            RigidBody::Fixed,
            Collider::cuboid(20.0, 0.5, 20.0),
        ));
        if let (Some(meshes), Some(materials)) = (meshes.as_deref_mut(), materials.as_deref_mut()) {
            let mesh = meshes.add(Mesh::from(Cuboid::new(40.0, 1.0, 40.0)));
            let material = materials.add(StandardMaterial {
                base_color: Color::srgb(0.11, 0.12, 0.13),
                perceptual_roughness: 0.9,
                ..default()
            });
            entity.insert((Mesh3d(mesh), MeshMaterial3d(material)));
        }
    }
    if !squad.is_empty() {
        return;
    }
    for (index, agent) in roster
        .agents
        .iter()
        .filter(|agent| agent.living)
        .take(4)
        .enumerate()
    {
        let x = (index as f32 - 1.5) * 2.0;
        let mut entity = commands.spawn((
            SquadMember {
                id: agent.id.clone(),
            },
            Name::new(agent.name.clone()),
            Transform::from_xyz(x, 1.1, SQUAD_SPAWN_Z),
            RigidBody::KinematicPositionBased,
            Collider::capsule_y(0.8, 0.3),
            KinematicCharacterController::default(),
            Health {
                current: 100.0,
                max: 100.0,
            },
            Stance::Aggressive,
            DrugLevels {
                adrenaline: agent.adrenaline,
                perception: agent.perception,
                intelligence: agent.intelligence,
            },
            Storey(0),
            Selection,
        ));
        if agent.cybernetic == "persuadertron" {
            entity.insert(HasPersuadertron);
        }
    }
}

fn track_vertical_slice(
    catalog: Res<MissionCatalog>,
    mut outcome: ResMut<MissionOutcome>,
    pieces: Query<(&crate::components::BuildingPiece, &Health)>,
    squad: Query<&Transform, With<SquadMember>>,
) {
    let Some(mission) = catalog.get("vertical_slice") else {
        return;
    };
    let mut world = MissionWorld {
        squad_alive: squad.iter().count() as u32,
        ..Default::default()
    };
    for (piece, health) in &pieces {
        if health.current <= 0.0 {
            world.destroyed.insert(piece.name.clone());
        }
    }
    let volume = Vec3::new(6.0, 0.0, 6.0);
    if squad.iter().any(|transform| {
        let flat = transform.translation - volume;
        flat.x.abs() <= 2.0 && flat.z.abs() <= 2.0
    }) {
        world.in_volume.insert("squad".to_string());
    }
    outcome.0 = evaluate(&mission.objectives, &world);
}

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: [ObjectiveKind; 9] = [
        ObjectiveKind::Assassination,
        ObjectiveKind::Persuasion,
        ObjectiveKind::Kidnapping,
        ObjectiveKind::Extraction,
        ObjectiveKind::FacilityDestruction,
        ObjectiveKind::AreaDenial,
        ObjectiveKind::Escort,
        ObjectiveKind::DataTheft,
        ObjectiveKind::WeaponTheft,
    ];

    fn target_for(kind: ObjectiveKind) -> &'static str {
        match kind {
            ObjectiveKind::Extraction => "squad",
            ObjectiveKind::AreaDenial => "plaza",
            _ => "target",
        }
    }

    fn objective(kind: ObjectiveKind) -> Objective {
        Objective {
            id: format!("{kind:?}"),
            kind,
            target: target_for(kind).to_string(),
            count: 1,
            required: true,
        }
    }

    fn met_world(kind: ObjectiveKind) -> MissionWorld {
        let target = target_for(kind).to_string();
        let mut world = MissionWorld {
            squad_alive: 2,
            ..Default::default()
        };
        match kind {
            ObjectiveKind::Assassination => {
                world.dead.insert(target);
            }
            ObjectiveKind::Persuasion => {
                world.persuaded.insert(target);
            }
            ObjectiveKind::Kidnapping | ObjectiveKind::Extraction | ObjectiveKind::Escort => {
                world.in_volume.insert(target);
            }
            ObjectiveKind::FacilityDestruction | ObjectiveKind::AreaDenial => {
                world.destroyed.insert(target);
            }
            ObjectiveKind::DataTheft | ObjectiveKind::WeaponTheft => {
                world.picked_up.insert(target);
            }
        }
        world
    }

    #[test]
    fn each_objective_kind_succeeds_and_fails() {
        for kind in KINDS {
            let objective = objective(kind);
            let met = met_world(kind);
            assert_eq!(
                evaluate(std::slice::from_ref(&objective), &met),
                Outcome::Success,
                "{kind:?} should succeed"
            );
            let unmet = MissionWorld {
                squad_alive: 2,
                ..Default::default()
            };
            assert_eq!(
                evaluate(std::slice::from_ref(&objective), &unmet),
                Outcome::Ongoing,
                "{kind:?} should stay ongoing"
            );
            let wiped = MissionWorld {
                squad_alive: 0,
                ..met
            };
            assert_eq!(
                evaluate(std::slice::from_ref(&objective), &wiped),
                Outcome::Failure,
                "{kind:?} should fail when the squad is wiped"
            );
        }
    }

    #[test]
    fn dead_required_escort_fails_while_the_squad_lives() {
        let escort = objective(ObjectiveKind::Escort);
        let world = MissionWorld {
            squad_alive: 3,
            dead: HashSet::from([escort.target.clone()]),
            in_volume: HashSet::from([escort.target.clone()]),
            ..Default::default()
        };
        assert_eq!(evaluate(&[escort], &world), Outcome::Failure);
    }

    #[test]
    fn dead_required_kidnap_target_fails_while_the_squad_lives() {
        let kidnap = objective(ObjectiveKind::Kidnapping);
        let world = MissionWorld {
            squad_alive: 1,
            dead: HashSet::from([kidnap.target.clone()]),
            ..Default::default()
        };
        assert_eq!(evaluate(&[kidnap], &world), Outcome::Failure);
    }

    #[test]
    fn optional_dead_escort_does_not_fail_a_met_required_objective() {
        let mut assassination = objective(ObjectiveKind::Assassination);
        assassination.target = "ceo".to_string();
        let escort = Objective {
            required: false,
            ..objective(ObjectiveKind::Escort)
        };
        let world = MissionWorld {
            squad_alive: 1,
            dead: HashSet::from([assassination.target.clone(), escort.target.clone()]),
            ..Default::default()
        };
        assert_eq!(evaluate(&[assassination, escort], &world), Outcome::Success);
    }

    #[test]
    fn mission_files_parse() {
        let vertical: MissionDef =
            parse_ron(include_str!("../assets/data/missions/vertical_slice.ron")).unwrap();
        assert_eq!(vertical.id, "vertical_slice");
        assert_eq!(vertical.territory, "harbor");
        assert!(vertical.rain);
        assert_eq!(vertical.rewards.funds, 50);
        assert_eq!(vertical.rewards.research, 5);
        assert_eq!(vertical.captures, vec!["captured_sidearm".to_string()]);
        assert_eq!(vertical.objectives.len(), 2);
        assert_eq!(
            vertical.objectives[0].kind,
            ObjectiveKind::FacilityDestruction
        );
        assert_eq!(vertical.objectives[0].target, "piece_bank_wall_0");
        assert!(vertical.objectives[0].required);
        assert_eq!(vertical.objectives[1].kind, ObjectiveKind::Extraction);
        assert_eq!(vertical.objectives[1].target, "squad");
        assert!(vertical.objectives[1].required);

        let all_kinds: MissionDef =
            parse_ron(include_str!("../assets/data/missions/all_kinds.ron")).unwrap();
        assert_eq!(all_kinds.objectives.len(), KINDS.len());
        let loaded: Vec<_> = all_kinds
            .objectives
            .iter()
            .map(|objective| objective.kind)
            .collect();
        assert_eq!(loaded, KINDS);
        assert!(
            all_kinds
                .objectives
                .iter()
                .all(|objective| objective.required)
        );
        let mut targets: Vec<_> = all_kinds
            .objectives
            .iter()
            .map(|objective| objective.target.as_str())
            .collect();
        targets.sort_unstable();
        targets.dedup();
        assert_eq!(targets.len(), KINDS.len());
    }

    #[test]
    fn destroying_the_wall_and_standing_in_the_volume_succeeds() {
        let mission: MissionDef =
            parse_ron(include_str!("../assets/data/missions/vertical_slice.ron")).unwrap();
        let ongoing = MissionWorld {
            squad_alive: 1,
            ..Default::default()
        };
        assert_eq!(evaluate(&mission.objectives, &ongoing), Outcome::Ongoing);
        let mut done = ongoing;
        done.destroyed.insert("piece_bank_wall_0".to_string());
        done.in_volume.insert("squad".to_string());
        assert_eq!(evaluate(&mission.objectives, &done), Outcome::Success);
        done.squad_alive = 0;
        assert_eq!(evaluate(&mission.objectives, &done), Outcome::Failure);
    }
}
