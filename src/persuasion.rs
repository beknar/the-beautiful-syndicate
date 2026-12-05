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

pub struct PersuasionPlugin;

impl Plugin for PersuasionPlugin {
    fn build(&self, _app: &mut App) {}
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
    }
}
