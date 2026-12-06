use bevy::prelude::*;

use crate::components::{Hostile, Police};
use crate::events::{AlertPulse, Damage, Explosion};
use crate::flow::AppFlow;

pub struct AiPlugin;

impl Plugin for AiPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Alert(0.0))
            .add_systems(OnEnter(AppFlow::Mission), spawn_police)
            .add_systems(FixedUpdate, (fold_alert, step_police_minds));
    }
}

#[derive(Resource, Clone, Copy, Debug)]
pub struct Alert(pub f32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PoliceState {
    Patrol,
    Alerted,
    Engage,
    Search,
}

#[derive(Component, Clone, Copy, Debug)]
pub struct PoliceMind {
    pub state: PoliceState,
    pub search_remaining: f32,
    pub threshold: f32,
    pub weapon_range: f32,
    pub distance: f32,
    pub line_of_sight: bool,
}

pub fn integrate_alert(alert: f32, pulse: f32, decay_per_second: f32, dt: f32) -> f32 {
    (alert + pulse - decay_per_second * dt).max(0.0)
}

#[allow(clippy::too_many_arguments)]
pub fn step_police(
    state: PoliceState,
    alert: f32,
    threshold: f32,
    distance: f32,
    weapon_range: f32,
    has_line_of_sight: bool,
    search_remaining: f32,
    dt: f32,
) -> (PoliceState, f32) {
    match state {
        PoliceState::Patrol if alert >= threshold => (PoliceState::Alerted, search_remaining),
        PoliceState::Alerted if distance <= weapon_range && has_line_of_sight => {
            (PoliceState::Engage, search_remaining)
        }
        PoliceState::Engage if !has_line_of_sight => (PoliceState::Search, 4.0),
        PoliceState::Search => {
            let left = search_remaining - dt;
            if left <= 0.0 {
                (PoliceState::Patrol, 0.0)
            } else {
                (PoliceState::Search, left)
            }
        }
        other => (other, search_remaining),
    }
}

/// On the harbor street, inside the default isometric frame once the camera eases onto the squad.
pub const POLICE_SPAWN: Vec3 = Vec3::new(3.0, 1.1, 7.0);

fn spawn_police(mut commands: Commands, police: Query<(), With<Police>>) {
    if !police.is_empty() {
        return;
    }
    commands.spawn((
        Police,
        Hostile,
        Transform::from_translation(POLICE_SPAWN),
        PoliceMind {
            state: PoliceState::Patrol,
            search_remaining: 0.0,
            threshold: 0.2,
            weapon_range: 12.0,
            distance: 100.0,
            line_of_sight: false,
        },
    ));
}

fn fold_alert(
    mut alert: ResMut<Alert>,
    time: Res<Time<Fixed>>,
    config: Option<Res<crate::city::CityConfig>>,
    mut pulses: MessageReader<AlertPulse>,
    mut damage: MessageReader<Damage>,
    mut explosions: MessageReader<Explosion>,
) {
    let decay = config
        .as_deref()
        .map(|config| config.alert_decay_per_second)
        .unwrap_or(0.05);
    let mut pulse = 0.0;
    for event in pulses.read() {
        pulse += event.amount;
    }
    for event in damage.read() {
        pulse += event.amount * 0.01;
    }
    for event in explosions.read() {
        pulse += event.radius;
    }
    alert.0 = integrate_alert(alert.0, pulse, decay, time.delta_secs());
}

fn step_police_minds(alert: Res<Alert>, mut minds: Query<&mut PoliceMind>, time: Res<Time<Fixed>>) {
    let dt = time.delta_secs();
    for mut mind in &mut minds {
        let (state, remaining) = step_police(
            mind.state,
            alert.0,
            mind.threshold,
            mind.distance,
            mind.weapon_range,
            mind.line_of_sight,
            mind.search_remaining,
            dt,
        );
        mind.state = state;
        mind.search_remaining = remaining;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patrol_becomes_alerted_when_the_alert_crosses_the_threshold() {
        let (state, _) = step_police(PoliceState::Patrol, 0.5, 0.2, 30.0, 12.0, false, 0.0, 0.1);
        assert_eq!(state, PoliceState::Alerted);
        let (still, _) = step_police(PoliceState::Patrol, 0.1, 0.2, 30.0, 12.0, false, 0.0, 0.1);
        assert_eq!(still, PoliceState::Patrol);
        let (engage, _) = step_police(PoliceState::Alerted, 0.5, 0.2, 4.0, 12.0, true, 0.0, 0.1);
        assert_eq!(engage, PoliceState::Engage);
        let (search, remaining) =
            step_police(PoliceState::Engage, 0.5, 0.2, 4.0, 12.0, false, 0.0, 0.1);
        assert_eq!(search, PoliceState::Search);
        assert_eq!(remaining, 4.0);
        let (done, left) = step_police(PoliceState::Search, 0.0, 0.2, 4.0, 12.0, false, 0.05, 0.1);
        assert_eq!(done, PoliceState::Patrol);
        assert_eq!(left, 0.0);
        assert_eq!(integrate_alert(0.2, 0.1, 0.05, 1.0), 0.25);
        assert_eq!(integrate_alert(0.01, 0.0, 0.05, 1.0), 0.0);
    }
}
