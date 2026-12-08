pub mod block_hud;

use bevy::prelude::*;
use bevy::ui_widgets::{Activate, ActivateOnPress, Button};

use crate::campaign::{AgentRecord, CampaignState, MissionReport, briefing_roster};
use crate::city::toggle_door;
use crate::components::{
    Civilian, CommandeerOrder, Door, DrugLevels, Health, Hostile, Selection, SquadMember, Vehicle,
};
use crate::drugs::DrugCurves;
use crate::flow::AppFlow;
use crate::missions::{MissionCatalog, MissionDef, MissionOutcome, Outcome};
use crate::navigation::Grid;

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppFlow::WorldMap), show_world_map)
            .add_systems(OnEnter(AppFlow::Briefing), show_briefing)
            .add_systems(OnEnter(AppFlow::Mission), (reset_outcome, show_hud))
            .add_systems(OnEnter(AppFlow::Aftermath), show_aftermath)
            .add_systems(
                Update,
                (
                    confirm_flow,
                    finish_mission,
                    refresh_hud,
                    draw_minimap,
                    commandeer_nearest,
                    toggle_nearest_door,
                ),
            )
            .add_observer(on_flow_button);
    }
}

#[derive(Component)]
pub struct Minimap;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum MinimapDot {
    Extract,
    Squad,
    Threat,
}

#[derive(Component)]
pub struct WorldMapScreen;

#[derive(Component)]
pub struct BriefingScreen;

#[derive(Component)]
pub struct MissionHud;

#[derive(Component)]
pub struct AftermathScreen;

#[derive(Component)]
struct HudReadout;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum FlowAction {
    Briefing,
    Mission,
    WorldMap,
}

#[derive(Component, Clone, Debug)]
pub struct ScreenCopy(pub String);

const ACCENT: Color = Color::srgb(0.1, 0.8, 0.7);
const PANEL: Color = Color::srgba(0.03, 0.05, 0.07, 0.9);

pub const MINIMAP_ORIGIN_X: f32 = -4.0;
pub const MINIMAP_ORIGIN_Z: f32 = -4.0;
pub const MINIMAP_SPAN: f32 = 24.0;
pub const MINIMAP_PX: f32 = 180.0;
pub const EXTRACT_X: f32 = 6.0;
pub const EXTRACT_Z: f32 = 6.0;

pub fn world_map_lines(state: &CampaignState) -> Vec<String> {
    state
        .territories
        .iter()
        .map(|territory| {
            let mut line = format!(
                "{} {} income {:.0} unrest {:.2}",
                territory.id,
                territory.owner,
                territory.base_income * territory.tax_rate,
                territory.unrest
            );
            if territory.in_revolt {
                line.push_str(" revolt");
            }
            line
        })
        .collect()
}

pub fn briefing_lines(roster: &[AgentRecord]) -> Vec<String> {
    briefing_roster(roster)
        .into_iter()
        .take(4)
        .map(|agent| format!("{} {} {}", agent.name, agent.weapon, agent.cybernetic))
        .collect()
}

pub fn hud_line(health: f32, drugs: &DrugLevels) -> String {
    format!(
        "health {health:.0} adrenaline {:.2} perception {:.2} intelligence {:.2}",
        drugs.adrenaline, drugs.perception, drugs.intelligence
    )
}

pub fn minimap_line(objective: &str, threat_inside: bool) -> String {
    if threat_inside {
        format!("minimap {objective} threat")
    } else {
        format!("minimap {objective}")
    }
}

pub fn nearest_within(distances: &[(Entity, f32)], limit: f32) -> Option<Entity> {
    distances
        .iter()
        .filter(|(_, distance)| *distance <= limit)
        .min_by(|left, right| left.1.total_cmp(&right.1))
        .map(|(entity, _)| *entity)
}

pub fn aftermath_lines(state: &CampaignState) -> Vec<String> {
    let mut lines = vec![format!("funds {}", state.funds)];
    for territory in &state.territories {
        lines.push(format!("{} owner {}", territory.id, territory.owner));
    }
    lines
}

pub fn flow_after_confirm(flow: AppFlow) -> Option<AppFlow> {
    match flow {
        AppFlow::WorldMap => Some(AppFlow::Briefing),
        AppFlow::Briefing => Some(AppFlow::Mission),
        AppFlow::Aftermath => Some(AppFlow::WorldMap),
        AppFlow::Mission => None,
    }
}

pub fn should_finish(saw_squad: bool, outcome: Outcome) -> bool {
    saw_squad && matches!(outcome, Outcome::Success | Outcome::Failure)
}

pub fn mission_report(success: bool, mission: &MissionDef, dead: Vec<String>) -> MissionReport {
    MissionReport {
        success,
        funds: mission.rewards.funds,
        research: mission.rewards.research,
        dead,
        captures: mission.captures.clone(),
        territory: mission.territory.clone(),
        claim_owner: "player".into(),
    }
}

/// Maps a world x/z point into the minimap panel. North is up.
pub fn minimap_offset(world_x: f32, world_z: f32) -> Option<Vec2> {
    let u = (world_x - MINIMAP_ORIGIN_X) / MINIMAP_SPAN;
    let v = (world_z - MINIMAP_ORIGIN_Z) / MINIMAP_SPAN;
    if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
        return None;
    }
    Some(Vec2::new(u * MINIMAP_PX, (1.0 - v) * MINIMAP_PX))
}

pub fn threat_radius(perception: f32, base: f32) -> f32 {
    base * (1.0 + perception.max(0.0))
}

pub fn show_threat(distance: f32, radius: f32) -> bool {
    distance <= radius
}

fn clear_screens(commands: &mut Commands, screens: &Query<Entity, With<ScreenCopy>>) {
    for entity in screens {
        commands.entity(entity).despawn();
    }
}

fn body_text(text: String) -> impl Bundle {
    (
        Text::new(text),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::srgb(0.86, 0.93, 0.91)),
    )
}

fn panel() -> Node {
    Node {
        width: Val::Px(460.0),
        padding: UiRect::all(Val::Px(16.0)),
        margin: UiRect::all(Val::Px(18.0)),
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(10.0),
        ..default()
    }
}

fn labeled_button(
    parent: &mut bevy::ecs::relationship::RelatedSpawnerCommands<bevy::ecs::hierarchy::ChildOf>,
    label: &str,
    action: FlowAction,
) {
    parent
        .spawn((
            Button,
            ActivateOnPress,
            action,
            Node {
                padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                ..default()
            },
            BackgroundColor(Color::srgb(0.08, 0.32, 0.3)),
        ))
        .with_children(|button| {
            button.spawn((
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(18.0),
                    ..default()
                },
                TextColor(ACCENT),
            ));
        });
}

fn show_world_map(
    mut commands: Commands,
    state: Option<Res<CampaignState>>,
    screens: Query<Entity, With<ScreenCopy>>,
) {
    clear_screens(&mut commands, &screens);
    let lines = state
        .as_ref()
        .map(|state| world_map_lines(state).join("\n"))
        .unwrap_or_else(|| "harbor".to_string());
    let visible = format!("{lines}\nEnter opens the briefing.");
    commands
        .spawn((
            WorldMapScreen,
            ScreenCopy(lines),
            panel(),
            BackgroundColor(PANEL),
        ))
        .with_children(|parent| {
            parent.spawn(body_text(visible));
            labeled_button(parent, "Open briefing", FlowAction::Briefing);
        });
}

fn show_briefing(
    mut commands: Commands,
    state: Option<Res<CampaignState>>,
    screens: Query<Entity, With<ScreenCopy>>,
) {
    clear_screens(&mut commands, &screens);
    let lines = state
        .as_ref()
        .map(|state| briefing_lines(&state.roster).join("\n"))
        .unwrap_or_default();
    let visible = format!(
        "{lines}\nLeft click moves the squad. Right click aims and fires.\nEnter starts the mission."
    );
    commands
        .spawn((
            BriefingScreen,
            ScreenCopy(lines),
            panel(),
            BackgroundColor(PANEL),
        ))
        .with_children(|parent| {
            parent.spawn(body_text(visible));
            labeled_button(parent, "Start mission", FlowAction::Mission);
        });
}

fn show_hud(mut commands: Commands, screens: Query<Entity, With<ScreenCopy>>) {
    clear_screens(&mut commands, &screens);
    let text = format!(
        "{}\n{}",
        hud_line(100.0, &DrugLevels::default()),
        minimap_line("extract", false)
    );
    commands
        .spawn((
            MissionHud,
            ScreenCopy(text.clone()),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|parent| {
            parent
                .spawn((
                    BackgroundColor(PANEL),
                    Node {
                        width: Val::Px(460.0),
                        position_type: PositionType::Absolute,
                        left: Val::Px(18.0),
                        top: Val::Px(18.0),
                        padding: UiRect::all(Val::Px(12.0)),
                        ..default()
                    },
                ))
                .with_children(|hud| {
                    hud.spawn((
                        HudReadout,
                        Text::new(format!(
                            "{text}\nQ W E R stances. 1 2 3 drugs. F persuader. G vehicle. T door."
                        )),
                        TextFont {
                            font_size: FontSize::Px(16.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.86, 0.93, 0.91)),
                    ));
                });
            parent
                .spawn((
                    Minimap,
                    Node {
                        position_type: PositionType::Absolute,
                        right: Val::Px(18.0),
                        bottom: Val::Px(18.0),
                        width: Val::Px(MINIMAP_PX),
                        height: Val::Px(MINIMAP_PX),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.02, 0.04, 0.05, 0.82)),
                ))
                .with_children(|map| {
                    for index in 1..4 {
                        let at = index as f32 * MINIMAP_PX / 4.0;
                        map.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: Val::Px(0.0),
                                top: Val::Px(at),
                                width: Val::Percent(100.0),
                                height: Val::Px(1.0),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.1, 0.8, 0.7, 0.25)),
                        ));
                        map.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: Val::Px(at),
                                top: Val::Px(0.0),
                                width: Val::Px(1.0),
                                height: Val::Percent(100.0),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.1, 0.8, 0.7, 0.25)),
                        ));
                    }
                });
        });
}

fn show_aftermath(
    mut commands: Commands,
    state: Option<Res<CampaignState>>,
    screens: Query<Entity, With<ScreenCopy>>,
) {
    clear_screens(&mut commands, &screens);
    let lines = state
        .as_ref()
        .map(|state| aftermath_lines(state).join("\n"))
        .unwrap_or_else(|| "aftermath".to_string());
    let visible = format!("{lines}\nEnter returns to the world map.");
    commands
        .spawn((
            AftermathScreen,
            ScreenCopy(lines),
            panel(),
            BackgroundColor(PANEL),
        ))
        .with_children(|parent| {
            parent.spawn(body_text(visible));
            labeled_button(parent, "World map", FlowAction::WorldMap);
        });
}

fn reset_outcome(outcome: Option<ResMut<MissionOutcome>>) {
    if let Some(mut outcome) = outcome {
        outcome.0 = Outcome::Ongoing;
    }
}

fn confirm_flow(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    state: Option<Res<State<AppFlow>>>,
    next: Option<ResMut<NextState<AppFlow>>>,
) {
    let (Some(keys), Some(state), Some(mut next)) = (keys, state, next) else {
        return;
    };
    if !keys.just_pressed(KeyCode::Enter) && !keys.just_pressed(KeyCode::NumpadEnter) {
        return;
    }
    if let Some(flow) = flow_after_confirm(*state.get()) {
        next.set(flow);
    }
}

fn on_flow_button(
    activate: On<Activate>,
    actions: Query<&FlowAction>,
    mut next: Option<ResMut<NextState<AppFlow>>>,
) {
    let Some(next) = next.as_deref_mut() else {
        return;
    };
    let Ok(action) = actions.get(activate.entity) else {
        return;
    };
    let flow = match action {
        FlowAction::Briefing => AppFlow::Briefing,
        FlowAction::Mission => AppFlow::Mission,
        FlowAction::WorldMap => AppFlow::WorldMap,
    };
    next.set(flow);
}

fn finish_mission(
    state: Option<Res<State<AppFlow>>>,
    outcome: Option<Res<MissionOutcome>>,
    catalog: Option<Res<MissionCatalog>>,
    healths: Query<(&SquadMember, &Health), Without<Civilian>>,
    next: Option<ResMut<NextState<AppFlow>>>,
    mut commands: Commands,
    mut saw_squad: Local<bool>,
) {
    let (Some(state), Some(mut next)) = (state, next) else {
        return;
    };
    if *state.get() != AppFlow::Mission {
        *saw_squad = false;
        return;
    }
    if healths.iter().next().is_some() {
        *saw_squad = true;
    }
    let Some(outcome) = outcome else {
        return;
    };
    if !should_finish(*saw_squad, outcome.0) {
        return;
    }
    if let Some(catalog) = catalog.as_deref()
        && let Some(mission) = catalog.get("vertical_slice")
    {
        let dead = healths
            .iter()
            .filter(|(_, health)| health.current <= 0.0)
            .map(|(member, _)| member.id.clone())
            .collect();
        commands.insert_resource(mission_report(outcome.0 == Outcome::Success, mission, dead));
    }
    next.set(AppFlow::Aftermath);
}

fn refresh_hud(
    state: Option<Res<State<AppFlow>>>,
    agents: Query<(&Health, &DrugLevels), With<Selection>>,
    mut lines: Query<&mut Text, With<HudReadout>>,
) {
    if state.is_some_and(|state| *state.get() != AppFlow::Mission) {
        return;
    }
    let Some((health, drugs)) = agents.iter().next() else {
        return;
    };
    let text = format!(
        "{}\n{}\nQ W E R stances. 1 2 3 drugs. F persuader. G vehicle. T door.",
        hud_line(health.current, drugs),
        minimap_line("extract", false)
    );
    for mut line in &mut lines {
        *line = Text::new(text.clone());
    }
}

type MinimapSquad<'w, 's> = Query<
    'w,
    's,
    (&'static Transform, &'static DrugLevels),
    (With<SquadMember>, Without<Civilian>),
>;

fn draw_minimap(
    mut commands: Commands,
    state: Option<Res<State<AppFlow>>>,
    dots: Query<Entity, With<MinimapDot>>,
    panels: Query<Entity, With<Minimap>>,
    hostiles: Query<&Transform, With<Hostile>>,
    squad: MinimapSquad,
    curves: Option<Res<DrugCurves>>,
) {
    if state.is_some_and(|state| *state.get() != AppFlow::Mission) {
        return;
    }
    for entity in &dots {
        commands.entity(entity).despawn();
    }
    let Ok(panel) = panels.single() else {
        return;
    };
    let base = curves
        .as_deref()
        .map(|curves| curves.perception_radius)
        .unwrap_or(8.0);
    let mut radius = threat_radius(0.0, base);
    let mut origins = Vec::new();
    for (transform, drugs) in &squad {
        origins.push(transform.translation);
        radius = radius.max(threat_radius(drugs.perception, base));
    }
    commands.entity(panel).with_children(|parent| {
        if let Some(point) = minimap_offset(EXTRACT_X, EXTRACT_Z) {
            parent.spawn(dot(point, 10.0, ACCENT, MinimapDot::Extract));
        }
        for origin in &origins {
            if let Some(point) = minimap_offset(origin.x, origin.z) {
                parent.spawn(dot(
                    point,
                    6.0,
                    Color::srgb(0.9, 0.93, 0.95),
                    MinimapDot::Squad,
                ));
            }
        }
        for hostile in &hostiles {
            let distance = origins
                .iter()
                .map(|origin| {
                    let offset = hostile.translation - *origin;
                    Vec2::new(offset.x, offset.z).length()
                })
                .fold(f32::MAX, f32::min);
            if !show_threat(distance, radius) {
                continue;
            }
            if let Some(point) = minimap_offset(hostile.translation.x, hostile.translation.z) {
                parent.spawn(dot(
                    point,
                    7.0,
                    Color::srgb(0.8, 0.2, 0.3),
                    MinimapDot::Threat,
                ));
            }
        }
    });
}

fn dot(point: Vec2, size: f32, color: Color, kind: MinimapDot) -> impl Bundle {
    (
        kind,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px((point.x - size * 0.5).max(0.0)),
            top: Val::Px((point.y - size * 0.5).max(0.0)),
            width: Val::Px(size),
            height: Val::Px(size),
            ..default()
        },
        BackgroundColor(color),
    )
}

fn commandeer_nearest(
    mut commands: Commands,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    agents: Query<(Entity, &Transform), With<Selection>>,
    vehicles: Query<(Entity, &Transform), With<Vehicle>>,
) {
    let Some(keys) = keys else {
        return;
    };
    if !keys.just_pressed(KeyCode::KeyG) {
        return;
    }
    let Some((agent, origin)) = agents.iter().next() else {
        return;
    };
    let distances: Vec<_> = vehicles
        .iter()
        .map(|(vehicle, transform)| (vehicle, origin.translation.distance(transform.translation)))
        .collect();
    if let Some(vehicle) = nearest_within(&distances, 3.0) {
        commands.entity(agent).insert(CommandeerOrder { vehicle });
    }
}

fn toggle_nearest_door(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    agents: Query<&Transform, With<Selection>>,
    mut doors: Query<(Entity, &mut Door)>,
    mut grid: Option<ResMut<Grid>>,
) {
    let Some(keys) = keys else {
        return;
    };
    if !keys.just_pressed(KeyCode::KeyT) {
        return;
    }
    let Some(grid) = grid.as_deref_mut() else {
        return;
    };
    let Some(origin) = agents.iter().next() else {
        return;
    };
    let distances: Vec<(Entity, f32)> = doors
        .iter()
        .map(|(entity, door)| {
            let at = Vec3::new(door.cell.x as f32, origin.translation.y, door.cell.y as f32);
            (entity, origin.translation.distance(at))
        })
        .collect();
    let Some(entity) = nearest_within(&distances, 2.0) else {
        return;
    };
    if let Ok((_, mut door)) = doors.get_mut(entity) {
        let _ = toggle_door(grid, &mut door);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::campaign::{AgentRecord, TerritorySim};

    fn sample_state() -> CampaignState {
        CampaignState {
            funds: 12,
            research_points: 0,
            completed: Vec::new(),
            roster: vec![AgentRecord {
                id: "a1".into(),
                name: "Ada".into(),
                living: true,
                weapon: "pistol".into(),
                cybernetic: "persuadertron".into(),
                adrenaline: 0.2,
                perception: 0.2,
                intelligence: 0.2,
            }],
            territories: vec![TerritorySim {
                id: "harbor".into(),
                base_income: 100.0,
                tax_rate: 0.2,
                unrest: 0.1,
                in_revolt: false,
                owner: "rival".into(),
                active_mission: false,
            }],
            inventory: Vec::new(),
        }
    }

    #[test]
    fn lines_name_the_territory_and_hide_a_dead_agent() {
        let state = sample_state();
        let map = world_map_lines(&state).join(" ");
        assert!(map.contains("harbor"));
        assert!(map.contains("rival"));
        assert!(!map.contains("revolt"));
        let mut revolt = state.clone();
        revolt.territories[0].in_revolt = true;
        assert!(world_map_lines(&revolt).join(" ").contains("revolt"));
        let mut dead = state.clone();
        dead.roster[0].living = false;
        assert!(briefing_lines(&dead.roster).is_empty());
        assert!(briefing_lines(&state.roster)[0].contains("Ada"));
        assert!(hud_line(80.0, &DrugLevels::default()).contains("health 80"));
        assert_eq!(minimap_line("extract", true), "minimap extract threat");
        let near = Entity::from_raw_u32(1).unwrap();
        let far = Entity::from_raw_u32(2).unwrap();
        assert_eq!(nearest_within(&[(far, 4.0), (near, 1.5)], 3.0), Some(near));
        assert!(nearest_within(&[(far, 4.0)], 3.0).is_none());
        assert!(aftermath_lines(&state).join(" ").contains("rival"));
    }

    #[test]
    fn world_map_then_briefing_swaps_markers() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .init_state::<AppFlow>()
            .insert_resource(sample_state())
            .add_plugins(UiPlugin);
        app.update();
        let copy = app
            .world_mut()
            .query::<&ScreenCopy>()
            .single(app.world())
            .unwrap()
            .0
            .clone();
        assert!(copy.contains("harbor"));
        assert!(
            app.world_mut()
                .query::<&WorldMapScreen>()
                .single(app.world())
                .is_ok()
        );

        app.world_mut()
            .resource_mut::<NextState<AppFlow>>()
            .set(AppFlow::Briefing);
        app.update();
        assert!(
            app.world_mut()
                .query::<&WorldMapScreen>()
                .single(app.world())
                .is_err()
        );
        let briefing = app
            .world_mut()
            .query::<&ScreenCopy>()
            .single(app.world())
            .unwrap()
            .0
            .clone();
        assert!(briefing.contains("Ada"));
        assert!(
            app.world_mut()
                .query::<&BriefingScreen>()
                .single(app.world())
                .is_ok()
        );
    }

    #[test]
    fn confirm_advances_the_map_and_the_minimap_places_the_extract() {
        assert_eq!(
            flow_after_confirm(AppFlow::WorldMap),
            Some(AppFlow::Briefing)
        );
        assert_eq!(
            flow_after_confirm(AppFlow::Briefing),
            Some(AppFlow::Mission)
        );
        assert_eq!(flow_after_confirm(AppFlow::Mission), None);
        assert!(should_finish(true, Outcome::Success));
        assert!(!should_finish(false, Outcome::Failure));
        let point = minimap_offset(EXTRACT_X, EXTRACT_Z).expect("extract");
        assert!(point.x > 0.0 && point.x < MINIMAP_PX);
        assert!(point.y > 0.0 && point.y < MINIMAP_PX);
        assert!(minimap_offset(-40.0, 0.0).is_none());
        assert!(show_threat(9.0, threat_radius(0.2, 8.0)));
        assert!(!show_threat(20.0, threat_radius(0.2, 8.0)));
    }
}
