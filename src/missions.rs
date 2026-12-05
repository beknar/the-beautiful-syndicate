use std::collections::HashSet;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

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
        });
    }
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
}
