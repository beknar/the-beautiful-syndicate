use bevy::prelude::*;

use crate::campaign::{briefing_roster, AgentRecord, CampaignState};
use crate::components::DrugLevels;
use crate::flow::AppFlow;

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppFlow::WorldMap), show_world_map)
            .add_systems(OnEnter(AppFlow::Briefing), show_briefing)
            .add_systems(OnEnter(AppFlow::Mission), show_hud)
            .add_systems(OnEnter(AppFlow::Aftermath), show_aftermath);
    }
}

#[derive(Component)]
pub struct WorldMapScreen;

#[derive(Component)]
pub struct BriefingScreen;

#[derive(Component)]
pub struct MissionHud;

#[derive(Component)]
pub struct AftermathScreen;

#[derive(Component, Clone, Debug)]
pub struct ScreenCopy(pub String);

pub fn world_map_lines(state: &CampaignState) -> Vec<String> {
    state
        .territories
        .iter()
        .map(|territory| {
            let mut line = format!(
                "{} {} income {:.0} unrest {:.2}",
                territory.id, territory.owner, territory.base_income * territory.tax_rate, territory.unrest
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
        .map(|agent| {
            format!(
                "{} {} {}",
                agent.name, agent.weapon, agent.cybernetic
            )
        })
        .collect()
}

pub fn hud_line(health: f32, drugs: &DrugLevels) -> String {
    format!(
        "health {health:.0} adrenaline {:.2} perception {:.2} intelligence {:.2}",
        drugs.adrenaline, drugs.perception, drugs.intelligence
    )
}

pub fn aftermath_lines(state: &CampaignState) -> Vec<String> {
    let mut lines = vec![format!("funds {}", state.funds)];
    for territory in &state.territories {
        lines.push(format!("{} owner {}", territory.id, territory.owner));
    }
    lines
}

fn clear_screens(commands: &mut Commands, screens: &Query<Entity, With<ScreenCopy>>) {
    for entity in screens {
        commands.entity(entity).despawn();
    }
}

fn show_world_map(
    mut commands: Commands,
    state: Option<Res<CampaignState>>,
    screens: Query<Entity, With<ScreenCopy>>,
) {
    clear_screens(&mut commands, &screens);
    let text = state
        .as_ref()
        .map(|state| world_map_lines(state).join("\n"))
        .unwrap_or_else(|| "harbor".to_string());
    commands.spawn((WorldMapScreen, ScreenCopy(text)));
}

fn show_briefing(
    mut commands: Commands,
    state: Option<Res<CampaignState>>,
    screens: Query<Entity, With<ScreenCopy>>,
) {
    clear_screens(&mut commands, &screens);
    let text = state
        .as_ref()
        .map(|state| briefing_lines(&state.roster).join("\n"))
        .unwrap_or_default();
    commands.spawn((BriefingScreen, ScreenCopy(text)));
}

fn show_hud(
    mut commands: Commands,
    screens: Query<Entity, With<ScreenCopy>>,
) {
    clear_screens(&mut commands, &screens);
    let text = hud_line(100.0, &DrugLevels::default());
    commands.spawn((MissionHud, ScreenCopy(text)));
}

fn show_aftermath(
    mut commands: Commands,
    state: Option<Res<CampaignState>>,
    screens: Query<Entity, With<ScreenCopy>>,
) {
    clear_screens(&mut commands, &screens);
    let text = state
        .as_ref()
        .map(|state| aftermath_lines(state).join("\n"))
        .unwrap_or_else(|| "aftermath".to_string());
    commands.spawn((AftermathScreen, ScreenCopy(text)));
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
}
