pub mod xray;

use bevy::prelude::*;

use crate::flow::AppFlow;
use crate::missions::MissionCatalog;

pub const RAIN_CAP: usize = 64;
pub const IMPACT_CAP: usize = 128;

pub struct PresentationPlugin;

impl Plugin for PresentationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ParticleCounts>()
            .add_systems(OnEnter(AppFlow::Mission), arm_weather)
            .add_systems(Update, cap_impacts);
    }
}

#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct ParticleCounts {
    pub rain: usize,
    pub impacts: usize,
}

#[derive(Component)]
pub struct RainParticle;

#[derive(Component)]
pub struct ImpactParticle;

pub fn spawn_budget(wanted: usize, alive: usize, cap: usize) -> usize {
    cap.saturating_sub(alive).min(wanted)
}

fn arm_weather(
    mut commands: Commands,
    catalog: Option<Res<MissionCatalog>>,
    existing: Query<(), With<RainParticle>>,
    mut counts: ResMut<ParticleCounts>,
) {
    let rain = catalog
        .as_ref()
        .and_then(|catalog| catalog.get("vertical_slice"))
        .is_some_and(|mission| mission.rain);
    if !rain {
        return;
    }
    let spawn = spawn_budget(RAIN_CAP, existing.iter().count(), RAIN_CAP);
    counts.rain = existing.iter().count() + spawn;
    for _ in 0..spawn {
        commands.spawn(RainParticle);
    }
}

fn cap_impacts(mut counts: ResMut<ParticleCounts>, impacts: Query<(), With<ImpactParticle>>) {
    counts.impacts = impacts.iter().count().min(IMPACT_CAP);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rain_and_impacts_stay_inside_the_cap() {
        assert_eq!(spawn_budget(100, 0, RAIN_CAP), RAIN_CAP);
        assert_eq!(spawn_budget(10, 60, RAIN_CAP), 4);
        assert_eq!(spawn_budget(4, IMPACT_CAP, IMPACT_CAP), 0);
    }
}
