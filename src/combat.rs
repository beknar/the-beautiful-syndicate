pub mod range;

use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

use crate::components::{AimOrder, Firing, Health, Hostile, SquadMember, Stance};
use crate::events::Damage;

const ACQUIRE_RANGE: f32 = 12.0;
const HITSCAN_RANGE: f32 = 30.0;
const HITSCAN_DAMAGE: f32 = 10.0;

pub struct CombatPlugin;

impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            (acquire_targets, fire_hitscan, apply_hit_damage).chain(),
        );
    }
}

/// Aggressive agents with no aim order take the nearest hostile inside `range`.
/// Defensive, Follow, and Hold do not acquire.
pub fn acquire_aim(
    stance: Stance,
    has_aim: bool,
    origin: Vec3,
    hostiles: &[Vec3],
    range: f32,
) -> Option<Vec3> {
    if stance != Stance::Aggressive || has_aim {
        return None;
    }
    let mut best: Option<(f32, Vec3)> = None;
    for position in hostiles {
        let distance = origin.distance(*position);
        if distance <= range && best.is_none_or(|(best_distance, _)| distance < best_distance) {
            best = Some((distance, *position));
        }
    }
    best.map(|(_, position)| position)
}

fn acquire_targets(
    mut commands: Commands,
    agents: Query<(Entity, &Transform, &Stance, Option<&AimOrder>), With<SquadMember>>,
    hostiles: Query<&Transform, With<Hostile>>,
) {
    let positions: Vec<Vec3> = hostiles
        .iter()
        .map(|transform| transform.translation)
        .collect();
    for (entity, transform, stance, aim) in &agents {
        if let Some(point) = acquire_aim(
            *stance,
            aim.is_some(),
            transform.translation,
            &positions,
            ACQUIRE_RANGE,
        ) {
            commands.entity(entity).insert(AimOrder { point });
        }
    }
}

fn fire_hitscan(
    mut damage: MessageWriter<Damage>,
    rapier: ReadRapierContext,
    firing: Query<(Entity, &Transform, &AimOrder), With<Firing>>,
    health: Query<(), With<Health>>,
) {
    let Ok(context) = rapier.single() else {
        return;
    };
    for (entity, transform, aim) in &firing {
        let origin = transform.translation;
        let delta = aim.point - origin;
        let distance = delta.length();
        if distance <= f32::EPSILON {
            continue;
        }
        let direction = delta / distance;
        let max_toi = (distance + 0.05).min(HITSCAN_RANGE);
        let filter = QueryFilter::default()
            .exclude_rigid_body(entity)
            .exclude_collider(entity);
        let Some((hit, _)) = context.cast_ray(origin, direction, max_toi, true, filter) else {
            continue;
        };
        if hit != entity && health.get(hit).is_ok() {
            damage.write(Damage {
                target: hit,
                amount: HITSCAN_DAMAGE,
            });
        }
    }
}

fn apply_hit_damage(mut hits: MessageReader<Damage>, mut health: Query<&mut Health>) {
    for hit in hits.read() {
        if let Ok(mut health) = health.get_mut(hit.target) {
            health.current = (health.current - hit.amount).max(0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_aggressive_without_an_order_acquires() {
        let origin = Vec3::ZERO;
        let hostiles = [
            Vec3::new(10.0, 0.0, 0.0),
            Vec3::new(3.0, 0.0, 0.0),
            Vec3::new(20.0, 0.0, 0.0),
        ];
        assert_eq!(
            acquire_aim(Stance::Aggressive, false, origin, &hostiles, 12.0),
            Some(Vec3::new(3.0, 0.0, 0.0))
        );
        assert!(acquire_aim(Stance::Aggressive, true, origin, &hostiles, 12.0).is_none());
        assert!(acquire_aim(Stance::Defensive, false, origin, &hostiles, 12.0).is_none());
        assert!(acquire_aim(Stance::Hold, false, origin, &hostiles, 12.0).is_none());
        assert!(acquire_aim(Stance::Follow, false, origin, &hostiles, 12.0).is_none());
    }
}
