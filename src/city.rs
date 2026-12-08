pub mod block;
pub mod interiors;

use std::collections::HashMap;

use bevy::ecs::hierarchy::ChildOf;
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;
use serde::Deserialize;

use crate::components::{Civilian, CommandeerOrder, Door, Health, Seat, SquadMember, Vehicle};
use crate::events::WalkDirty;
use crate::flow::AppFlow;
use crate::navigation::{Grid, Surface};
use crate::ron_asset::parse_ron;

pub struct CityPlugin;

impl Plugin for CityPlugin {
    fn build(&self, app: &mut App) {
        let config: CityConfig =
            parse_ron(include_str!("../assets/data/city.ron")).expect("city.ron");
        let schedule: HarborSchedule =
            parse_ron(include_str!("../assets/data/schedules/harbor.ron"))
                .expect("harbor schedule");
        let lane: HarborLane =
            parse_ron(include_str!("../assets/data/lanes/harbor.ron")).expect("harbor lane");
        app.insert_resource(config)
            .insert_resource(schedule)
            .insert_resource(lane)
            .add_systems(OnEnter(AppFlow::Mission), spawn_city_actors)
            .add_systems(FixedUpdate, (step_civilians, seek_lane, apply_commandeer));
    }
}

#[derive(Deserialize, Clone, Copy, Debug, Resource)]
pub struct CityConfig {
    pub cell_size: f32,
    pub alert_decay_per_second: f32,
    pub police_cap: usize,
    pub despawn_distance: f32,
}

#[derive(Deserialize, Clone, Debug, Resource)]
pub struct HarborSchedule {
    pub spawn: [i32; 2],
    pub waypoints: Vec<[i32; 2]>,
    pub start: f32,
    pub end: f32,
}

impl HarborSchedule {
    pub fn active(&self, time: f32) -> bool {
        time >= self.start && time < self.end
    }

    pub fn spawn_cell(&self) -> IVec2 {
        IVec2::new(self.spawn[0], self.spawn[1])
    }

    pub fn waypoint(&self, index: usize) -> Option<IVec2> {
        self.waypoints
            .get(index)
            .map(|cell| IVec2::new(cell[0], cell[1]))
    }
}

#[derive(Deserialize, Clone, Debug, Resource)]
pub struct HarborLane {
    pub points: Vec<[f32; 3]>,
    pub speed: f32,
}

#[derive(Component, Clone, Debug)]
pub struct LaneSeek {
    pub points: Vec<Vec3>,
    pub index: usize,
    pub speed: f32,
    pub enabled: bool,
}

#[derive(Component, Clone, Copy, Debug)]
pub struct CivilianRoute {
    pub waypoint: usize,
}

pub fn commandeer_flags(seek: &mut LaneSeek) {
    seek.enabled = false;
}

pub fn vehicle_impulse(current_health: f32) -> Option<f32> {
    if current_health <= 0.0 {
        Some(8.0)
    } else {
        None
    }
}

/// One civilian while the shift is active and none exist yet.
pub fn should_spawn_civilian(shift_active: bool, existing: usize) -> bool {
    shift_active && existing == 0
}

pub fn civilian_step(cell: IVec2, field: &[IVec2], width: i32) -> Option<IVec2> {
    if width <= 0 || cell.x < 0 || cell.y < 0 {
        return None;
    }
    let index = (cell.y * width + cell.x) as usize;
    let step = *field.get(index)?;
    if step == IVec2::ZERO {
        None
    } else {
        Some(cell + step)
    }
}

pub fn toggle_door(grid: &mut Grid, door: &mut Door) -> WalkDirty {
    door.open = !door.open;
    if let Some(cell) = grid.cell_mut(door.cell) {
        if door.open {
            cell.blocked = false;
            cell.surface = Surface::Walk;
        } else {
            cell.blocked = true;
        }
    }
    WalkDirty {
        min: door.cell,
        max: door.cell,
    }
}

pub fn facility_storey_cells() -> [(IVec2, i32); 2] {
    [(IVec2::new(2, 2), 0), (IVec2::new(2, 3), 1)]
}

pub fn apply_storey_walk(grid: &mut Grid) {
    for (pos, _) in facility_storey_cells() {
        if let Some(cell) = grid.cell_mut(pos) {
            cell.surface = Surface::Walk;
            cell.slope = 0.0;
            cell.blocked = false;
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct SpatialHash {
    buckets: HashMap<IVec2, Vec<Entity>>,
}

impl SpatialHash {
    pub fn insert(&mut self, cell: IVec2, entity: Entity) {
        self.buckets.entry(cell).or_default().push(entity);
    }

    pub fn neighbors(&self, cell: IVec2) -> Vec<Entity> {
        let mut found = Vec::new();
        for y in -1..=1 {
            for x in -1..=1 {
                if let Some(bucket) = self.buckets.get(&(cell + IVec2::new(x, y))) {
                    found.extend(bucket.iter().copied());
                }
            }
        }
        found
    }
}

fn spawn_city_actors(
    mut commands: Commands,
    civilians: Query<(), With<Civilian>>,
    vehicles: Query<(), With<Vehicle>>,
    doors: Query<(), With<Door>>,
    schedule: Res<HarborSchedule>,
    lane: Res<HarborLane>,
    mut grid: ResMut<Grid>,
) {
    if should_spawn_civilian(schedule.active(0.0), civilians.iter().count()) {
        let cell = schedule.spawn_cell();
        commands.spawn((
            Civilian,
            CivilianRoute { waypoint: 0 },
            SquadMember {
                id: "civilian-harbor".to_string(),
            },
            Transform::from_xyz(cell.x as f32, 1.1, cell.y as f32),
            RigidBody::KinematicPositionBased,
            Collider::capsule_y(0.8, 0.3),
            KinematicCharacterController::default(),
        ));
    }
    if vehicles.is_empty() {
        let points: Vec<Vec3> = lane
            .points
            .iter()
            .map(|point| Vec3::new(point[0], point[1], point[2]))
            .collect();
        let origin = points.first().copied().unwrap_or(Vec3::new(0.0, 0.5, 8.0));
        let vehicle = commands
            .spawn((
                Vehicle,
                Health {
                    current: 100.0,
                    max: 100.0,
                },
                Transform::from_translation(origin + Vec3::Y * 0.5),
                RigidBody::Dynamic,
                Collider::cuboid(0.9, 0.4, 1.8),
                Velocity::default(),
                LaneSeek {
                    points,
                    index: 0,
                    speed: lane.speed,
                    enabled: true,
                },
            ))
            .id();
        commands.spawn((Seat, Transform::from_xyz(0.0, 0.6, 0.0), ChildOf(vehicle)));
    }
    if doors.is_empty() {
        let cell = IVec2::new(3, 1);
        if let Some(ground) = grid.cell_mut(cell) {
            ground.blocked = true;
            ground.surface = Surface::Walk;
        }
        commands.spawn(Door { cell, open: false });
    }
}

fn step_civilians(
    time: Res<Time<Fixed>>,
    grid: Res<Grid>,
    schedule: Res<HarborSchedule>,
    mut civilians: Query<
        (
            &Transform,
            &mut KinematicCharacterController,
            &mut CivilianRoute,
        ),
        With<Civilian>,
    >,
) {
    let Some(goal) = schedule.waypoint(0) else {
        return;
    };
    let field = crate::navigation::flow_field(&grid, goal);
    let dt = time.delta_secs();
    for (transform, mut controller, mut route) in &mut civilians {
        let cell = IVec2::new(
            transform.translation.x.round() as i32,
            transform.translation.z.round() as i32,
        );
        if cell == goal {
            route.waypoint = 1;
        }
        let Some(next) = civilian_step(cell, &field, grid.width) else {
            controller.translation = Some(Vec3::new(0.0, -2.0 * dt, 0.0));
            continue;
        };
        let target = Vec3::new(next.x as f32, transform.translation.y, next.y as f32);
        let mut delta = target - transform.translation;
        delta.y = -2.0 * dt;
        let flat = Vec2::new(delta.x, delta.z);
        let scale = if flat.length() > 1.0 {
            1.0 / flat.length()
        } else {
            1.0
        };
        controller.translation = Some(Vec3::new(
            delta.x * scale * dt * 2.0,
            delta.y,
            delta.z * scale * dt * 2.0,
        ));
    }
}

fn seek_lane(mut vehicles: Query<(&mut LaneSeek, &mut Velocity, &Transform), With<Vehicle>>) {
    for (mut seek, mut velocity, transform) in &mut vehicles {
        if !seek.enabled {
            velocity.linear = Vec3::ZERO;
            continue;
        }
        let Some(target) = seek.points.get(seek.index).copied() else {
            velocity.linear = Vec3::ZERO;
            continue;
        };
        let to_target = target - transform.translation;
        let flat = Vec3::new(to_target.x, 0.0, to_target.z);
        if flat.length() < 0.4 {
            seek.index = (seek.index + 1).min(seek.points.len().saturating_sub(1));
            continue;
        }
        let direction = flat.normalize_or_zero();
        velocity.linear = direction * seek.speed;
    }
}

fn apply_commandeer(
    mut commands: Commands,
    orders: Query<(Entity, &CommandeerOrder)>,
    mut seeks: Query<&mut LaneSeek>,
    seats: Query<(Entity, &ChildOf), With<Seat>>,
) {
    for (agent, order) in &orders {
        if let Ok(mut seek) = seeks.get_mut(order.vehicle) {
            commandeer_flags(&mut seek);
        }
        if let Some((seat, _)) = seats.iter().find(|(_, parent)| parent.0 == order.vehicle) {
            commands.entity(agent).insert(ChildOf(seat));
        }
        commands.entity(agent).remove::<CommandeerOrder>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigation::{astar, repath_if_dirty};

    #[test]
    fn harbor_files_parse_and_one_civilian_is_spawned() {
        let config: CityConfig = parse_ron(include_str!("../assets/data/city.ron")).unwrap();
        assert_eq!(config.cell_size, 4.0);
        assert_eq!(config.alert_decay_per_second, 0.05);
        assert_eq!(config.police_cap, 24);
        assert_eq!(config.despawn_distance, 80.0);

        let schedule: HarborSchedule =
            parse_ron(include_str!("../assets/data/schedules/harbor.ron")).unwrap();
        assert!(schedule.active(0.0));
        assert_eq!(schedule.spawn_cell(), IVec2::new(1, 1));
        assert_eq!(schedule.waypoint(0), Some(IVec2::new(4, 1)));
        assert!(should_spawn_civilian(schedule.active(0.0), 0));
        assert!(!should_spawn_civilian(schedule.active(0.0), 1));

        let lane: HarborLane = parse_ron(include_str!("../assets/data/lanes/harbor.ron")).unwrap();
        assert!(lane.points.len() >= 2);
        assert_eq!(lane.speed, 6.0);
    }

    #[test]
    fn commandeer_disables_lane_seek_and_a_wreck_has_impulse() {
        let mut seek = LaneSeek {
            points: vec![Vec3::ZERO, Vec3::X],
            index: 0,
            speed: 6.0,
            enabled: true,
        };
        commandeer_flags(&mut seek);
        assert!(!seek.enabled);
        assert_eq!(vehicle_impulse(100.0), None);
        assert_eq!(vehicle_impulse(0.0), Some(8.0));
    }

    #[test]
    fn opening_a_blocked_door_puts_the_cell_on_the_path() {
        let mut grid = Grid::walkable(5, 3, 4);
        let door_cell = IVec2::new(2, 1);
        let straight = astar(&grid, IVec2::new(0, 1), IVec2::new(4, 1)).unwrap();
        assert!(straight.contains(&door_cell));
        grid.cell_mut(door_cell).unwrap().blocked = true;
        let around = astar(&grid, IVec2::new(0, 1), IVec2::new(4, 1)).unwrap();
        assert!(!around.contains(&door_cell));
        assert!(repath_if_dirty(&straight, &[door_cell]));

        let mut door = Door {
            cell: door_cell,
            open: false,
        };
        let dirty = toggle_door(&mut grid, &mut door);
        assert!(door.open);
        assert_eq!(dirty.min, door_cell);
        let through = astar(&grid, IVec2::new(0, 1), IVec2::new(4, 1)).unwrap();
        assert!(through.contains(&door_cell));
        assert!(grid.is_open(door_cell));
    }

    #[test]
    fn facility_storeys_are_walkable_and_neighbors_share_a_hash() {
        let mut grid = Grid::walkable(8, 8, 4);
        apply_storey_walk(&mut grid);
        for (cell, storey) in facility_storey_cells() {
            assert!(grid.is_open(cell), "storey {storey}");
        }
        let mut hash = SpatialHash::default();
        let first = Entity::from_raw_u32(1).unwrap();
        let second = Entity::from_raw_u32(2).unwrap();
        hash.insert(IVec2::new(4, 4), first);
        hash.insert(IVec2::new(5, 4), second);
        let found = hash.neighbors(IVec2::new(4, 4));
        assert!(found.contains(&first));
        assert!(found.contains(&second));
    }

    #[test]
    fn civilian_step_follows_the_flow_field() {
        let grid = Grid::walkable(4, 1, 4);
        let field = crate::navigation::flow_field(&grid, IVec2::new(3, 0));
        assert_eq!(
            civilian_step(IVec2::new(1, 0), &field, grid.width),
            Some(IVec2::new(2, 0))
        );
    }
}
