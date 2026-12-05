use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::ron_asset::parse_ron;

#[derive(Resource, Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
pub struct DrugCurves {
    pub step: f32,
    pub decay_per_second: f32,
    pub adrenaline_speed: f32,
    pub perception_radius: f32,
    pub intelligence_persuasion: f32,
    pub intelligence_research: f32,
}

pub fn inject(level: f32, step: f32) -> f32 {
    (level + step).clamp(0.0, 1.0)
}

pub fn decay(level: f32, decay_per_second: f32, dt: f32) -> f32 {
    (level - decay_per_second * dt).clamp(0.0, 1.0)
}

pub fn speed_multiplier(adrenaline: f32, curves: &DrugCurves) -> f32 {
    1.0 + adrenaline * curves.adrenaline_speed
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrugHotkey {
    Adrenaline,
    Perception,
    Intelligence,
}

pub fn apply_drug_hotkey(
    levels: &mut crate::components::DrugLevels,
    key: DrugHotkey,
    step: f32,
) {
    match key {
        DrugHotkey::Adrenaline => levels.adrenaline = inject(levels.adrenaline, step),
        DrugHotkey::Perception => levels.perception = inject(levels.perception, step),
        DrugHotkey::Intelligence => levels.intelligence = inject(levels.intelligence, step),
    }
}

pub struct DrugsPlugin;

impl Plugin for DrugsPlugin {
    fn build(&self, app: &mut App) {
        let curves: DrugCurves =
            parse_ron(include_str!("../assets/data/drugs.ron")).expect("drugs.ron");
        app.insert_resource(curves);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inject_clamps_at_one_and_decay_clamps_at_zero() {
        assert_eq!(inject(0.9, 0.25), 1.0);
        assert_eq!(inject(0.0, 0.25), 0.25);
        assert_eq!(decay(0.01, 0.5, 1.0), 0.0);
        assert_eq!(decay(1.0, 0.25, 1.0), 0.75);
        let curves = DrugCurves {
            step: 0.25,
            decay_per_second: 0.02,
            adrenaline_speed: 0.5,
            perception_radius: 8.0,
            intelligence_persuasion: 0.5,
            intelligence_research: 0.25,
        };
        assert_eq!(speed_multiplier(1.0, &curves), 1.5);

        let mut levels = crate::components::DrugLevels::default();
        apply_drug_hotkey(&mut levels, DrugHotkey::Adrenaline, 0.25);
        assert_eq!(levels.adrenaline, 0.25);
        apply_drug_hotkey(&mut levels, DrugHotkey::Adrenaline, 1.0);
        assert_eq!(levels.adrenaline, 1.0);
        apply_drug_hotkey(&mut levels, DrugHotkey::Perception, 0.25);
        apply_drug_hotkey(&mut levels, DrugHotkey::Intelligence, 0.25);
        assert_eq!(levels.perception, 0.25);
        assert_eq!(levels.intelligence, 0.25);
    }

    #[test]
    fn drugs_ron_parses() {
        let curves: DrugCurves = parse_ron(include_str!("../assets/data/drugs.ron")).unwrap();
        assert_eq!(curves.step, 0.25);
        assert_eq!(curves.decay_per_second, 0.02);
        assert_eq!(curves.adrenaline_speed, 0.5);
        assert_eq!(curves.perception_radius, 8.0);
        assert_eq!(curves.intelligence_persuasion, 0.5);
        assert_eq!(curves.intelligence_research, 0.25);
    }
}
