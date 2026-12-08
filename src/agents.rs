pub mod animation;
pub mod body;
pub mod walker;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_rapier3d::prelude::*;

use crate::camera::IsometricCamera;
use crate::components::{
    AimOrder, DrugLevels, Firing, FollowLeader, Health, MoveOrder, Selection, SquadMember, Stance,
};
use crate::drugs::{DrugCurves, DrugHotkey, apply_drug_hotkey};
use crate::flow::AppFlow;

const MOVE_SPEED: f32 = 4.0;
const SPEED_FACTOR: f32 = 1.0;
const STOP_DISTANCE: f32 = 0.3;
const GROUND_STICK: f32 = 2.0;
pub const CAPSULE_HALF_HEIGHT: f32 = 0.8;
pub const CAPSULE_RADIUS: f32 = 0.3;
const GROUND_HALF: Vec3 = Vec3::new(20.0, 0.5, 20.0);
const PICK_RANGE: f32 = 400.0;
/// Gap kept under the feet. A downward step that starts inside the controller's skin
/// misses the floor and is applied whole, which tunnels a 1 m slab.
const FOOT_CLEARANCE: f32 = 0.01;

#[derive(Clone, Debug, PartialEq)]
pub enum ClickResult {
    Select(Vec<String>),
    Move(Vec3),
}

pub struct AgentsPlugin;

impl Plugin for AgentsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (spawn_fallback_squad, handle_pointer)
                .chain()
                .run_if(in_state(AppFlow::Mission)),
        )
        .add_systems(FixedUpdate, (follow_leaders, move_squad).chain())
        .add_systems(
            PostUpdate,
            keep_feet_on_ground.before(PhysicsSet::SyncBackend),
        )
        .add_systems(
            Update,
            apply_mission_hotkeys.run_if(in_state(AppFlow::Mission)),
        );
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StanceHotkey {
    Aggressive,
    Defensive,
    Follow,
    Hold,
}

pub fn stance_from_hotkey(key: StanceHotkey) -> Stance {
    match key {
        StanceHotkey::Aggressive => Stance::Aggressive,
        StanceHotkey::Defensive => Stance::Defensive,
        StanceHotkey::Follow => Stance::Follow,
        StanceHotkey::Hold => Stance::Hold,
    }
}

fn apply_mission_hotkeys(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    curves: Option<Res<DrugCurves>>,
    mut agents: Query<(&mut DrugLevels, &mut Stance), With<Selection>>,
) {
    let Some(keys) = keys else {
        return;
    };
    let step = curves.as_deref().map(|curves| curves.step).unwrap_or(0.25);
    for (mut levels, mut stance) in &mut agents {
        if keys.just_pressed(KeyCode::Digit1) {
            apply_drug_hotkey(&mut levels, DrugHotkey::Adrenaline, step);
        }
        if keys.just_pressed(KeyCode::Digit2) {
            apply_drug_hotkey(&mut levels, DrugHotkey::Perception, step);
        }
        if keys.just_pressed(KeyCode::Digit3) {
            apply_drug_hotkey(&mut levels, DrugHotkey::Intelligence, step);
        }
        if keys.just_pressed(KeyCode::KeyQ) {
            *stance = stance_from_hotkey(StanceHotkey::Aggressive);
        }
        if keys.just_pressed(KeyCode::KeyW) {
            *stance = stance_from_hotkey(StanceHotkey::Defensive);
        }
        if keys.just_pressed(KeyCode::KeyE) {
            *stance = stance_from_hotkey(StanceHotkey::Follow);
        }
        if keys.just_pressed(KeyCode::KeyR) {
            *stance = stance_from_hotkey(StanceHotkey::Hold);
        }
    }
}

pub fn apply_click(
    selected: &[String],
    hit_agent: Option<&str>,
    shift: bool,
    ground: Option<Vec3>,
) -> ClickResult {
    if let Some(id) = hit_agent {
        if shift {
            ClickResult::Select(toggle_selection(selected, id))
        } else {
            ClickResult::Select(vec![id.to_string()])
        }
    } else if let Some(point) = ground
        && !selected.is_empty()
    {
        ClickResult::Move(point)
    } else {
        ClickResult::Select(cap_selection(selected))
    }
}

fn cap_selection(selected: &[String]) -> Vec<String> {
    selected.iter().take(4).cloned().collect()
}

fn toggle_selection(selected: &[String], id: &str) -> Vec<String> {
    let mut ids = cap_selection(selected);
    if let Some(index) = ids.iter().position(|existing| existing == id) {
        ids.remove(index);
    } else if ids.len() < 4 {
        ids.push(id.to_string());
    }
    ids
}

/// Horizontal step toward `target`. `None` means the agent is already within the stop distance.
pub fn planar_move_delta(position: Vec3, target: Vec3, speed: f32, dt: f32) -> Option<Vec3> {
    let mut to_target = target - position;
    to_target.y = 0.0;
    let distance = to_target.length();
    if distance <= STOP_DISTANCE {
        return None;
    }
    let step = (speed * dt).min(distance);
    let mut delta = to_target / distance * step;
    delta.y = -GROUND_STICK * dt;
    Some(delta)
}

pub fn follow_point(follower: Vec3, leader: Vec3) -> Option<Vec3> {
    let offset = Vec3::new(leader.x - follower.x, 0.0, leader.z - follower.z);
    if offset.length() <= STOP_DISTANCE {
        None
    } else {
        Some(Vec3::new(leader.x, follower.y, leader.z))
    }
}

fn spawn_fallback_squad(
    mut commands: Commands,
    agents: Query<(), With<SquadMember>>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
) {
    if !agents.is_empty() {
        return;
    }

    let ground_visual = visual_handles(
        meshes.as_deref_mut(),
        materials.as_deref_mut(),
        Cuboid::new(
            GROUND_HALF.x * 2.0,
            GROUND_HALF.y * 2.0,
            GROUND_HALF.z * 2.0,
        ),
        Color::srgb(0.16, 0.17, 0.19),
    );
    {
        let mut ground = commands.spawn((
            Transform::from_xyz(0.0, -GROUND_HALF.y, 0.0),
            RigidBody::Fixed,
            Collider::cuboid(GROUND_HALF.x, GROUND_HALF.y, GROUND_HALF.z),
        ));
        if let Some((mesh, material)) = ground_visual {
            ground.insert((Mesh3d(mesh), MeshMaterial3d(material)));
        }
    }

    let capsule_mesh = meshes.as_deref_mut().map(|meshes| {
        meshes.add(Capsule3d {
            radius: CAPSULE_RADIUS,
            half_length: CAPSULE_HALF_HEIGHT,
        })
    });
    let colors = [
        Color::srgb(0.1, 0.82, 0.74),
        Color::srgb(0.93, 0.42, 0.22),
        Color::srgb(0.42, 0.52, 0.95),
        Color::srgb(0.86, 0.74, 0.22),
    ];
    let feet = CAPSULE_HALF_HEIGHT + CAPSULE_RADIUS;
    for (index, color) in colors.iter().enumerate() {
        let x = (index as f32 - 1.5) * 2.0;
        let material = materials.as_deref_mut().map(|materials| {
            materials.add(StandardMaterial {
                base_color: *color,
                ..default()
            })
        });
        let mut agent = commands.spawn((
            Transform::from_xyz(x, feet, 0.0),
            RigidBody::KinematicPositionBased,
            Collider::capsule_y(CAPSULE_HALF_HEIGHT, CAPSULE_RADIUS),
            KinematicCharacterController::default(),
            SquadMember {
                id: format!("a{}", index + 1),
            },
            Health {
                current: 100.0,
                max: 100.0,
            },
            Stance::Aggressive,
            DrugLevels::default(),
        ));
        if let (Some(mesh), Some(material)) = (capsule_mesh.clone(), material) {
            agent.insert((Mesh3d(mesh), MeshMaterial3d(material)));
        }
    }
}

fn visual_handles(
    meshes: Option<&mut Assets<Mesh>>,
    materials: Option<&mut Assets<StandardMaterial>>,
    mesh: impl Into<Mesh>,
    color: Color,
) -> Option<(Handle<Mesh>, Handle<StandardMaterial>)> {
    Some((
        meshes?.add(mesh),
        materials?.add(StandardMaterial {
            base_color: color,
            ..default()
        }),
    ))
}

#[derive(SystemParam)]
struct PointerWorld<'w, 's> {
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    cameras: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<IsometricCamera>>,
    rapier: ReadRapierContext<'w, 's>,
    squad: Query<'w, 's, (Entity, &'static SquadMember, Has<Selection>)>,
    leaders: Query<'w, 's, Entity, With<FollowLeader>>,
}

fn handle_pointer(
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    world: PointerWorld,
    mut commands: Commands,
) {
    let Some(mouse) = mouse else {
        return;
    };
    let left = mouse.just_pressed(MouseButton::Left);
    let right = mouse.pressed(MouseButton::Right);
    let release_right = mouse.just_released(MouseButton::Right);
    if !left && !right && !release_right {
        return;
    }

    let shift = keys
        .is_some_and(|keys| keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight));
    let mut members = Vec::new();
    let mut selected_ids = Vec::new();
    for (entity, member, selected) in &world.squad {
        members.push((entity, member.id.clone()));
        if selected {
            selected_ids.push(member.id.clone());
        }
    }
    let leader_entities: Vec<Entity> = world.leaders.iter().collect();
    let ray = cursor_ray(&world.windows, &world.cameras);
    let hit = ray.as_ref().map(|ray| pick(ray, &world.rapier, &members));

    if left && let Some((hit_agent, ground)) = hit.clone() {
        match apply_click(&selected_ids, hit_agent.as_deref(), shift, ground) {
            ClickResult::Select(ids) => {
                set_selection(&mut commands, &members, &ids);
                selected_ids = ids;
            }
            ClickResult::Move(point) => {
                issue_move(
                    &mut commands,
                    &members,
                    &selected_ids,
                    &leader_entities,
                    point,
                );
            }
        }
    }

    if right {
        let point = hit.and_then(|(_, ground)| ground);
        for (entity, id) in &members {
            if selected_ids.iter().any(|selected| selected == id) {
                commands.entity(*entity).insert(Firing);
                if let Some(point) = point {
                    commands.entity(*entity).insert(AimOrder { point });
                }
            } else {
                commands.entity(*entity).remove::<Firing>();
            }
        }
    } else if release_right {
        for (entity, _) in &members {
            commands.entity(*entity).remove::<Firing>();
        }
    }
}

fn set_selection(commands: &mut Commands, members: &[(Entity, String)], ids: &[String]) {
    for (entity, id) in members {
        if ids.iter().any(|selected| selected == id) {
            commands.entity(*entity).insert(Selection);
        } else {
            commands.entity(*entity).remove::<Selection>();
        }
    }
}

fn issue_move(
    commands: &mut Commands,
    members: &[(Entity, String)],
    selected_ids: &[String],
    leaders: &[Entity],
    point: Vec3,
) {
    let mut leader = None;
    for (entity, id) in members {
        if selected_ids.iter().any(|selected| selected == id) {
            commands.entity(*entity).insert(MoveOrder { point });
            leader.get_or_insert(*entity);
        }
    }
    let Some(leader) = leader else {
        return;
    };
    for entity in leaders {
        if *entity != leader {
            commands.entity(*entity).remove::<FollowLeader>();
        }
    }
    commands.entity(leader).insert(FollowLeader);
}

fn cursor_ray(
    windows: &Query<&Window, With<PrimaryWindow>>,
    cameras: &Query<(&Camera, &GlobalTransform), With<IsometricCamera>>,
) -> Option<Ray3d> {
    let cursor = windows.single().ok()?.cursor_position()?;
    let (camera, transform) = cameras.single().ok()?;
    camera.viewport_to_world(transform, cursor).ok()
}

fn pick(
    ray: &Ray3d,
    rapier: &ReadRapierContext,
    members: &[(Entity, String)],
) -> (Option<String>, Option<Vec3>) {
    let direction: Vec3 = ray.direction.into();
    if let Ok(context) = rapier.single()
        && let Some((hit, toi)) = context.cast_ray(
            ray.origin,
            direction,
            PICK_RANGE,
            true,
            QueryFilter::default(),
        )
    {
        let point = ray.origin + direction * toi;
        let agent = members
            .iter()
            .find(|(entity, _)| *entity == hit)
            .map(|(_, id)| id.clone());
        return (agent, Some(point));
    }
    (None, ground_point(ray, direction))
}

fn ground_point(ray: &Ray3d, direction: Vec3) -> Option<Vec3> {
    if direction.y.abs() <= f32::EPSILON {
        return None;
    }
    let toi = -ray.origin.y / direction.y;
    if toi < 0.0 {
        return None;
    }
    Some(ray.origin + direction * toi)
}

fn follow_leaders(
    mut commands: Commands,
    leaders: Query<(Entity, &Transform), With<FollowLeader>>,
    followers: Query<(Entity, &Transform, &Stance), With<SquadMember>>,
) {
    let Some((leader_entity, leader_transform)) = leaders.iter().next() else {
        return;
    };
    let leader_pos = leader_transform.translation;
    for (entity, transform, stance) in &followers {
        if *stance != Stance::Follow || entity == leader_entity {
            continue;
        }
        if let Some(point) = follow_point(transform.translation, leader_pos) {
            commands.entity(entity).insert(MoveOrder { point });
        } else {
            commands.entity(entity).remove::<MoveOrder>();
        }
    }
}

fn keep_feet_on_ground(
    rapier: ReadRapierContext,
    mut agents: Query<(
        Entity,
        &Transform,
        &Collider,
        &mut KinematicCharacterController,
        Option<&KinematicCharacterControllerOutput>,
    )>,
) {
    let context = rapier.single().ok();
    for (entity, transform, collider, mut controller, output) in &mut agents {
        let Some(mut delta) = controller.translation else {
            continue;
        };
        if delta.y >= 0.0 {
            continue;
        }
        // Once the feet have landed, never feed the controller a step taller than the slab.
        let mut allowed_down = if output.is_some_and(|output| output.grounded) {
            FOOT_CLEARANCE
        } else {
            -delta.y
        };
        if let Some(context) = context.as_ref() {
            let filter = QueryFilter::default()
                .exclude_collider(entity)
                .exclude_rigid_body(entity);
            if let Some((_, hit)) = context.cast_shape(
                transform.translation,
                transform.rotation,
                Vec3::NEG_Y,
                collider,
                ShapeCastOptions {
                    max_time_of_impact: -delta.y,
                    target_distance: 0.0,
                    stop_at_penetration: true,
                    compute_impact_geometry_on_penetration: true,
                },
                filter,
            ) {
                allowed_down = allowed_down.min((hit.time_of_impact - FOOT_CLEARANCE).max(0.0));
            }
        }
        if -delta.y <= allowed_down {
            continue;
        }
        delta.y = -allowed_down;
        controller.translation = Some(delta);
    }
}

fn move_squad(
    time: Res<Time<Fixed>>,
    mut commands: Commands,
    mut agents: Query<(
        Entity,
        &Transform,
        &mut KinematicCharacterController,
        Option<&MoveOrder>,
    )>,
) {
    let dt = time.delta_secs();
    let speed = MOVE_SPEED * SPEED_FACTOR;
    for (entity, transform, mut controller, order) in &mut agents {
        let Some(order) = order else {
            continue;
        };
        if let Some(delta) = planar_move_delta(transform.translation, order.point, speed, dt) {
            controller.translation = Some(delta);
        } else {
            commands.entity(entity).remove::<MoveOrder>();
            controller.translation = Some(Vec3::new(0.0, -GROUND_STICK * dt, 0.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    #[test]
    fn selection_never_exceeds_four_and_move_replaces() {
        let mut ids = Vec::new();
        for name in ["a1", "a2", "a3", "a4", "a5"] {
            match apply_click(&ids, Some(name), true, None) {
                ClickResult::Select(next) => ids = next,
                ClickResult::Move(_) => panic!("shift-click on an agent selects"),
            }
            assert!(ids.len() <= 4);
        }
        assert_eq!(ids.len(), 4);
        assert!(!ids.iter().any(|id| id == "a5"));

        match apply_click(&ids, Some("a2"), true, None) {
            ClickResult::Select(next) => {
                assert_eq!(next.len(), 3);
                assert!(!next.iter().any(|id| id == "a2"));
                ids = next;
            }
            ClickResult::Move(_) => panic!("shift toggles"),
        }
        match apply_click(&ids, Some("a2"), true, None) {
            ClickResult::Select(next) => {
                assert_eq!(next.len(), 4);
                assert!(next.iter().any(|id| id == "a2"));
            }
            ClickResult::Move(_) => panic!("shift toggles back on"),
        }

        let selected = vec!["a1".to_string(), "a3".to_string()];
        match apply_click(&selected, Some("a4"), false, None) {
            ClickResult::Select(next) => assert_eq!(next, vec!["a4".to_string()]),
            ClickResult::Move(_) => panic!("a plain click replaces the selection"),
        }

        let first = match apply_click(&selected, None, false, Some(Vec3::new(1.0, 0.0, 2.0))) {
            ClickResult::Move(point) => MoveOrder { point },
            ClickResult::Select(_) => panic!("ground click moves"),
        };
        let second = match apply_click(&selected, None, false, Some(Vec3::new(6.0, 0.0, -3.0))) {
            ClickResult::Move(point) => MoveOrder { point },
            ClickResult::Select(_) => panic!("a second ground click moves"),
        };
        assert_eq!(second.point, Vec3::new(6.0, 0.0, -3.0));
        assert_ne!(first.point, second.point);

        assert!(matches!(
            apply_click(&[], None, false, Some(Vec3::ZERO)),
            ClickResult::Select(ids) if ids.is_empty()
        ));
    }

    #[test]
    fn move_delta_stops_inside_arrival_and_sticks_down() {
        assert!(planar_move_delta(Vec3::ZERO, Vec3::new(0.2, 3.0, 0.0), 4.0, 1.0 / 60.0).is_none());
        let delta = planar_move_delta(Vec3::ZERO, Vec3::new(10.0, 5.0, 0.0), 4.0, 0.5).unwrap();
        assert!((delta.x - 2.0).abs() < 1e-4);
        assert_eq!(delta.z, 0.0);
        assert!(delta.y < 0.0);
        assert_eq!(
            follow_point(Vec3::ZERO, Vec3::new(2.0, 4.0, 0.0)),
            Some(Vec3::new(2.0, 0.0, 0.0))
        );
        assert!(follow_point(Vec3::ZERO, Vec3::new(0.1, 1.0, 0.0)).is_none());
        assert_eq!(
            stance_from_hotkey(StanceHotkey::Aggressive),
            Stance::Aggressive
        );
        assert_eq!(
            stance_from_hotkey(StanceHotkey::Defensive),
            Stance::Defensive
        );
        assert_eq!(stance_from_hotkey(StanceHotkey::Follow), Stance::Follow);
        assert_eq!(stance_from_hotkey(StanceHotkey::Hold), Stance::Hold);
    }

    #[test]
    fn capsule_does_not_fall_through_the_ground() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            bevy::state::app::StatesPlugin,
        ))
        .add_plugins(RapierPhysicsPlugin::<NoUserData>::default())
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 60.0,
        )));
        crate::add_game_plugins(&mut app);

        app.world_mut().spawn((
            Transform::from_xyz(0.0, -0.5, 0.0),
            RigidBody::Fixed,
            Collider::cuboid(20.0, 0.5, 20.0),
        ));
        let agent = app
            .world_mut()
            .spawn((
                Transform::from_xyz(0.0, 4.0, 0.0),
                RigidBody::KinematicPositionBased,
                Collider::capsule_y(CAPSULE_HALF_HEIGHT, CAPSULE_RADIUS),
                KinematicCharacterController::default(),
                SquadMember {
                    id: "probe".to_string(),
                },
            ))
            .id();

        for _ in 0..30 {
            {
                let mut controller = app
                    .world_mut()
                    .get_mut::<KinematicCharacterController>(agent)
                    .unwrap();
                controller.translation = Some(Vec3::new(0.0, -1.0, 0.0));
            }
            app.update();
        }

        let y = app.world().get::<Transform>(agent).unwrap().translation.y;
        assert!(
            (0.2..3.0).contains(&y),
            "capsule should rest on the ground, y was {y}"
        );
    }
}
