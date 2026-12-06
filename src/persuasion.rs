use bevy::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetClass {
    Civilian,
    Police,
    Vip { recruitable: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PersuadeResult {
    TemporaryFollower,
    PermanentAsset,
    Failed,
}

pub fn persuade(
    intelligence: f32,
    resistance: f32,
    roll: f32,
    class: TargetClass,
) -> PersuadeResult {
    let intelligence = intelligence.clamp(0.0, 1.0);
    let resistance = resistance.clamp(0.0, 1.0);
    let roll = roll.clamp(0.0, 1.0);
    let chance = (0.25 + 0.75 * intelligence) * (1.0 - resistance);
    if roll >= chance {
        return PersuadeResult::Failed;
    }
    match class {
        TargetClass::Civilian | TargetClass::Police => PersuadeResult::TemporaryFollower,
        TargetClass::Vip { recruitable: true } => PersuadeResult::PermanentAsset,
        TargetClass::Vip { recruitable: false } => PersuadeResult::TemporaryFollower,
    }
}

#[derive(Resource, Clone, Copy, Debug)]
pub struct PersuaderArmed(pub bool);

#[derive(Resource, Clone, Copy, Debug)]
pub struct PersuadeRoll(pub f32);

#[derive(Component, Clone, Copy, Debug)]
pub struct PersuadeTarget {
    pub class: TargetClass,
    pub resistance: f32,
}

pub fn grants_permanent_asset(result: PersuadeResult) -> bool {
    matches!(result, PersuadeResult::PermanentAsset)
}

pub struct PersuasionPlugin;

impl Plugin for PersuasionPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(PersuaderArmed(false))
            .insert_resource(PersuadeRoll(0.0))
            .add_systems(
                Update,
                arm_persuader.run_if(in_state(crate::flow::AppFlow::Mission)),
            )
            .add_systems(PostUpdate, persuade_instead_of_firing);
    }
}

fn arm_persuader(keys: Option<Res<ButtonInput<KeyCode>>>, mut armed: ResMut<PersuaderArmed>) {
    let Some(keys) = keys else {
        return;
    };
    if keys.just_pressed(KeyCode::KeyF) {
        armed.0 = true;
    }
}

fn persuade_instead_of_firing(
    mut commands: Commands,
    roll: Res<PersuadeRoll>,
    agents: Query<
        (Entity, &Transform, &crate::components::DrugLevels),
        With<crate::components::Selection>,
    >,
    targets: Query<(Entity, &Transform, &PersuadeTarget)>,
    mut armed: ResMut<PersuaderArmed>,
) {
    if !armed.0 {
        return;
    }
    let Some((agent, origin, drugs)) = agents.iter().next() else {
        return;
    };
    let Some((target, transform, class)) = targets.iter().min_by(|left, right| {
        let left_distance = left.1.translation.distance(origin.translation);
        let right_distance = right.1.translation.distance(origin.translation);
        left_distance.total_cmp(&right_distance)
    }) else {
        return;
    };
    if transform.translation.distance(origin.translation) > 8.0 {
        return;
    }
    let result = persuade(drugs.intelligence, class.resistance, roll.0, class.class);
    match result {
        PersuadeResult::PermanentAsset => {
            commands
                .entity(target)
                .insert(crate::components::PermanentAsset);
        }
        PersuadeResult::TemporaryFollower => {
            commands
                .entity(target)
                .insert(crate::components::Follower { owner: agent });
        }
        PersuadeResult::Failed => {}
    }
    commands.entity(agent).remove::<crate::components::Firing>();
    armed.0 = false;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persuade_vip_civilian_and_failed_roll() {
        assert_eq!(
            persuade(1.0, 0.0, 0.0, TargetClass::Vip { recruitable: true }),
            PersuadeResult::PermanentAsset
        );
        assert_eq!(
            persuade(1.0, 0.0, 0.0, TargetClass::Civilian),
            PersuadeResult::TemporaryFollower
        );
        assert_eq!(
            persuade(1.0, 0.0, 0.0, TargetClass::Police),
            PersuadeResult::TemporaryFollower
        );
        assert_eq!(
            persuade(1.0, 0.0, 0.0, TargetClass::Vip { recruitable: false }),
            PersuadeResult::TemporaryFollower
        );
        assert_eq!(
            persuade(1.0, 0.0, 1.0, TargetClass::Vip { recruitable: true }),
            PersuadeResult::Failed
        );
        assert_eq!(
            persuade(0.0, 0.0, 0.9, TargetClass::Civilian),
            PersuadeResult::Failed
        );
        assert!(grants_permanent_asset(persuade(
            1.0,
            0.0,
            0.0,
            TargetClass::Vip { recruitable: true }
        )));
        assert!(!grants_permanent_asset(persuade(
            1.0,
            0.0,
            0.0,
            TargetClass::Civilian
        )));
    }
}
