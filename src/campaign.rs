use std::collections::HashMap;

use bevy::prelude::*;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::ron_asset::parse_ron;

#[derive(Resource, Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
pub struct Economy {
    pub revolt_at: f32,
    pub unrest_gain: f32,
    pub calm_per_tick: f32,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct TerritorySim {
    pub id: String,
    pub base_income: f32,
    pub tax_rate: f32,
    pub unrest: f32,
    pub in_revolt: bool,
    pub owner: String,
    pub active_mission: bool,
}

/// Income is `base_income * tax_rate` only when unrest stays below `revolt_at` after this tick.
pub fn tax_tick(territory: &mut TerritorySim, economy: &Economy) -> f32 {
    let mut income = if territory.unrest < economy.revolt_at {
        territory.base_income * territory.tax_rate
    } else {
        0.0
    };
    territory.unrest += territory.tax_rate * economy.unrest_gain;
    if !territory.active_mission {
        territory.unrest -= economy.calm_per_tick;
    }
    if territory.unrest < 0.0 {
        territory.unrest = 0.0;
    }
    if territory.unrest >= economy.revolt_at {
        territory.in_revolt = true;
        income = 0.0;
    }
    income
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct AgentRecord {
    pub id: String,
    pub name: String,
    pub living: bool,
    pub weapon: String,
    pub cybernetic: String,
    pub adrenaline: f32,
    pub perception: f32,
    pub intelligence: f32,
}

pub fn mark_dead(roster: &mut [AgentRecord], id: &str) {
    for agent in roster.iter_mut() {
        if agent.id == id {
            agent.living = false;
        }
    }
}

pub fn briefing_roster(roster: &[AgentRecord]) -> Vec<AgentRecord> {
    roster
        .iter()
        .filter(|agent| agent.living)
        .cloned()
        .collect()
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct ResearchNode {
    pub id: String,
    pub cost: u32,
    pub unlock: String,
}

pub fn complete_research(
    points: &mut u32,
    completed: &mut Vec<String>,
    node: &ResearchNode,
) -> bool {
    if completed.iter().any(|id| id == &node.id) || *points < node.cost {
        return false;
    }
    *points -= node.cost;
    completed.push(node.id.clone());
    true
}

/// Marks the research node mapped from `captured`, if any, without spending points.
pub fn reverse_engineer(
    captured: &str,
    map: &HashMap<String, String>,
    completed: &mut Vec<String>,
) -> bool {
    let Some(node_id) = map.get(captured) else {
        return false;
    };
    if completed.iter().any(|id| id == node_id) {
        return false;
    }
    completed.push(node_id.clone());
    true
}

pub fn load_reverse_map(text: &str) -> HashMap<String, String> {
    parse_ron(text).unwrap_or_else(|err| panic!("reverse engineering map: {err}"))
}

#[derive(Resource, Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct CampaignState {
    pub funds: u32,
    pub research_points: u32,
    pub completed: Vec<String>,
    pub roster: Vec<AgentRecord>,
    pub territories: Vec<TerritorySim>,
    pub inventory: Vec<String>,
}

#[derive(Resource, Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct MissionReport {
    pub success: bool,
    pub funds: u32,
    pub research: u32,
    pub dead: Vec<String>,
    pub captures: Vec<String>,
    pub territory: String,
    pub claim_owner: String,
}

pub fn tax_all(state: &mut CampaignState, economy: &Economy) {
    for territory in &mut state.territories {
        tax_tick(territory, economy);
    }
}

#[derive(Resource, Clone, Debug)]
pub struct SavePath(pub String);

impl Default for SavePath {
    fn default() -> Self {
        Self("saves/campaign.ron".to_string())
    }
}

pub fn save_campaign_string(state: &CampaignState) -> String {
    ron::ser::to_string_pretty(state, ron::ser::PrettyConfig::default())
        .unwrap_or_else(|err| panic!("campaign save: {err}"))
}

pub fn write_campaign_file(state: &CampaignState, path: &std::path::Path) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, save_campaign_string(state))
}

pub fn commit_report(state: &mut CampaignState, report: &MissionReport) {
    if !report.success {
        return;
    }
    state.funds = state.funds.saturating_add(report.funds);
    state.research_points = state.research_points.saturating_add(report.research);
    if let Some(territory) = state
        .territories
        .iter_mut()
        .find(|territory| territory.id == report.territory)
    {
        territory.owner = report.claim_owner.clone();
        territory.in_revolt = false;
    }
    for id in &report.dead {
        mark_dead(&mut state.roster, id);
    }
    let reverse = load_reverse_map(include_str!("../assets/data/reverse_engineering.ron"));
    for capture in &report.captures {
        state.inventory.push(capture.clone());
        reverse_engineer(capture, &reverse, &mut state.completed);
    }
}

#[derive(Resource, Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct ResearchCatalog {
    pub nodes: Vec<ResearchNode>,
}

#[derive(Resource, Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Roster {
    pub agents: Vec<AgentRecord>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct TerritoryDef {
    pub id: String,
    pub display_name: String,
    pub base_income: f32,
    pub tax_rate: f32,
    pub owner: String,
    pub mission: String,
}

impl TerritoryDef {
    fn to_sim(&self) -> TerritorySim {
        TerritorySim {
            id: self.id.clone(),
            base_income: self.base_income,
            tax_rate: self.tax_rate,
            unrest: 0.0,
            in_revolt: false,
            owner: self.owner.clone(),
            active_mission: false,
        }
    }
}

#[derive(Resource, Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Territories {
    pub territories: Vec<TerritoryDef>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Corporation {
    pub id: String,
    pub color: [f32; 3],
}

#[derive(Resource, Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Corporations {
    pub corporations: Vec<Corporation>,
}

#[derive(Resource, Clone, Debug)]
pub struct ReverseEngineering {
    pub map: HashMap<String, String>,
}

pub struct CampaignPlugin;

impl Plugin for CampaignPlugin {
    fn build(&self, app: &mut App) {
        let economy: Economy =
            must_parse(include_str!("../assets/data/economy.ron"), "economy.ron");
        let research: ResearchCatalog =
            must_parse(include_str!("../assets/data/research.ron"), "research.ron");
        let reverse = ReverseEngineering {
            map: load_reverse_map(include_str!("../assets/data/reverse_engineering.ron")),
        };
        let roster: Roster = must_parse(include_str!("../assets/data/roster.ron"), "roster.ron");
        let territories: Territories = must_parse(
            include_str!("../assets/data/territories.ron"),
            "territories.ron",
        );
        let corporations: Corporations = must_parse(
            include_str!("../assets/data/corporations.ron"),
            "corporations.ron",
        );
        let state = CampaignState {
            funds: 0,
            research_points: 0,
            completed: Vec::new(),
            roster: roster.agents.clone(),
            territories: territories
                .territories
                .iter()
                .map(TerritoryDef::to_sim)
                .collect(),
            inventory: Vec::new(),
        };
        app.insert_resource(economy)
            .insert_resource(research)
            .insert_resource(reverse)
            .insert_resource(roster)
            .insert_resource(territories)
            .insert_resource(corporations)
            .insert_resource(state)
            .init_resource::<SavePath>()
            .add_systems(OnExit(crate::flow::AppFlow::WorldMap), persist_on_leave_map)
            .add_systems(OnEnter(crate::flow::AppFlow::Aftermath), persist_aftermath);
    }
}

fn persist_on_leave_map(
    mut state: ResMut<CampaignState>,
    economy: Res<Economy>,
    path: Res<SavePath>,
) {
    tax_all(&mut state, &economy);
    let _ = write_campaign_file(&state, std::path::Path::new(&path.0));
}

fn persist_aftermath(
    mut state: ResMut<CampaignState>,
    report: Option<Res<MissionReport>>,
    path: Res<SavePath>,
) {
    if let Some(report) = report.as_deref() {
        commit_report(&mut state, report);
    }
    let _ = write_campaign_file(&state, std::path::Path::new(&path.0));
}

fn must_parse<T: DeserializeOwned>(text: &str, label: &str) -> T {
    parse_ron(text).unwrap_or_else(|err| panic!("{label}: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn economy() -> Economy {
        Economy {
            revolt_at: 0.75,
            unrest_gain: 0.25,
            calm_per_tick: 0.0,
        }
    }

    fn territory(unrest: f32, active_mission: bool) -> TerritorySim {
        TerritorySim {
            id: "harbor".to_string(),
            base_income: 100.0,
            tax_rate: 0.5,
            unrest,
            in_revolt: false,
            owner: "rival".to_string(),
            active_mission,
        }
    }

    fn agent(id: &str, name: &str) -> AgentRecord {
        AgentRecord {
            id: id.to_string(),
            name: name.to_string(),
            living: true,
            weapon: "pistol".to_string(),
            cybernetic: String::new(),
            adrenaline: 0.0,
            perception: 0.0,
            intelligence: 0.0,
        }
    }

    #[test]
    fn tax_tick_returns_income_below_revolt() {
        let mut territory = territory(0.0, true);
        let income = tax_tick(&mut territory, &economy());
        assert_eq!(income, 50.0);
        assert_eq!(territory.unrest, 0.125);
        assert!(!territory.in_revolt);
    }

    #[test]
    fn tax_tick_crossing_revolt_yields_zero() {
        let economy = Economy {
            revolt_at: 0.5,
            unrest_gain: 0.5,
            calm_per_tick: 0.25,
        };
        let mut territory = territory(0.25, true);
        territory.tax_rate = 1.0;
        let income = tax_tick(&mut territory, &economy);
        assert_eq!(income, 0.0);
        assert!(territory.in_revolt);
        assert!(territory.unrest >= economy.revolt_at);
    }

    #[test]
    fn tax_tick_clamps_unrest_at_zero_when_calming() {
        let economy = Economy {
            revolt_at: 0.75,
            unrest_gain: 0.0,
            calm_per_tick: 0.5,
        };
        let mut territory = territory(0.25, false);
        territory.tax_rate = 0.0;
        let income = tax_tick(&mut territory, &economy);
        assert_eq!(income, 0.0);
        assert_eq!(territory.unrest, 0.0);
        assert!(!territory.in_revolt);
    }

    #[test]
    fn briefing_roster_omits_marked_dead_agent() {
        let mut roster = vec![agent("a1", "Ada"), agent("a2", "Brill")];
        mark_dead(&mut roster, "a2");
        mark_dead(&mut roster, "missing");
        let living = briefing_roster(&roster);
        assert_eq!(living.len(), 1);
        assert_eq!(living[0].id, "a1");
        assert!(living[0].living);
        assert!(!roster[1].living);
    }

    #[test]
    fn reverse_engineer_adds_mapped_id_without_spending_points() {
        let map = load_reverse_map(include_str!("../assets/data/reverse_engineering.ron"));
        let points = 4u32;
        let mut completed = Vec::new();
        assert!(reverse_engineer("captured_sidearm", &map, &mut completed));
        assert_eq!(completed, vec!["sidearm".to_string()]);
        assert_eq!(points, 4);
        assert!(!reverse_engineer("captured_sidearm", &map, &mut completed));
        assert_eq!(completed.len(), 1);
        assert!(!reverse_engineer("unknown", &map, &mut completed));
    }

    #[test]
    fn complete_research_spends_points_once() {
        let node = ResearchNode {
            id: "sidearm".to_string(),
            cost: 10,
            unlock: "weapon_sidearm".to_string(),
        };
        let mut points = 9u32;
        let mut completed = Vec::new();
        assert!(!complete_research(&mut points, &mut completed, &node));
        assert_eq!(points, 9);
        assert!(completed.is_empty());
        points = 12;
        assert!(complete_research(&mut points, &mut completed, &node));
        assert_eq!(points, 2);
        assert_eq!(completed, vec!["sidearm".to_string()]);
        assert!(!complete_research(&mut points, &mut completed, &node));
        assert_eq!(points, 2);
    }

    #[test]
    fn commit_report_claims_territory_and_drops_dead_agent() {
        let mut state = CampaignState {
            funds: 7,
            research_points: 3,
            completed: Vec::new(),
            roster: vec![agent("a1", "Ada"), agent("a2", "Brill"), agent("a3", "Cin")],
            territories: vec![TerritorySim {
                in_revolt: true,
                ..territory(0.9, false)
            }],
            inventory: Vec::new(),
        };
        let report = MissionReport {
            success: true,
            funds: 50,
            research: 5,
            dead: vec!["a2".to_string()],
            captures: vec!["captured_sidearm".to_string()],
            territory: "harbor".to_string(),
            claim_owner: "player".to_string(),
        };
        commit_report(&mut state, &report);
        assert_eq!(state.funds, 57);
        assert_eq!(state.research_points, 8);
        assert_eq!(state.territories[0].owner, "player");
        assert!(!state.territories[0].in_revolt);
        let living: Vec<_> = briefing_roster(&state.roster)
            .into_iter()
            .map(|agent| agent.id)
            .collect();
        assert_eq!(living, vec!["a1".to_string(), "a3".to_string()]);
        assert_eq!(state.inventory, vec!["captured_sidearm".to_string()]);
        assert_eq!(state.completed, vec!["sidearm".to_string()]);
    }

    #[test]
    fn leaving_the_map_and_a_successful_report_persist() {
        let economy = Economy {
            revolt_at: 0.75,
            unrest_gain: 0.05,
            calm_per_tick: 0.0,
        };
        let mut state = CampaignState {
            funds: 10,
            research_points: 0,
            completed: Vec::new(),
            roster: vec![agent("a1", "Ada"), agent("a2", "Brill")],
            territories: vec![territory(0.0, false)],
            inventory: Vec::new(),
        };
        state.territories[0].tax_rate = 0.2;
        state.territories[0].base_income = 100.0;
        tax_all(&mut state, &economy);
        assert!(state.territories[0].unrest > 0.0);
        let path = std::env::temp_dir().join("tbs-campaign-pr8.ron");
        write_campaign_file(&state, &path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("harbor"));
        let _ = std::fs::remove_file(&path);
        let report = MissionReport {
            success: true,
            funds: 50,
            research: 0,
            dead: vec!["a2".into()],
            captures: Vec::new(),
            territory: "harbor".into(),
            claim_owner: "player".into(),
        };
        commit_report(&mut state, &report);
        assert_eq!(state.territories[0].owner, "player");
        let living: Vec<_> = briefing_roster(&state.roster)
            .into_iter()
            .map(|agent| agent.id)
            .collect();
        assert_eq!(living, vec!["a1".to_string()]);
    }

    #[test]
    fn campaign_data_files_parse() {
        let economy: Economy = parse_ron(include_str!("../assets/data/economy.ron")).unwrap();
        assert_eq!(economy.revolt_at, 0.75);
        assert_eq!(economy.unrest_gain, 0.05);
        assert_eq!(economy.calm_per_tick, 0.01);

        let research: ResearchCatalog =
            parse_ron(include_str!("../assets/data/research.ron")).unwrap();
        assert_eq!(
            research.nodes,
            vec![ResearchNode {
                id: "sidearm".to_string(),
                cost: 10,
                unlock: "weapon_sidearm".to_string(),
            }]
        );

        let reverse: HashMap<String, String> =
            parse_ron(include_str!("../assets/data/reverse_engineering.ron")).unwrap();
        assert_eq!(
            reverse.get("captured_sidearm").map(String::as_str),
            Some("sidearm")
        );

        let roster: Roster = parse_ron(include_str!("../assets/data/roster.ron")).unwrap();
        assert_eq!(roster.agents.len(), 4);
        let names: Vec<_> = roster
            .agents
            .iter()
            .map(|agent| agent.name.as_str())
            .collect();
        assert_eq!(names, vec!["Ada", "Brill", "Cin", "Dex"]);
        assert!(roster.agents.iter().all(|agent| agent.living));
        assert!(roster.agents.iter().all(|agent| agent.weapon == "pistol"));
        assert!(roster.agents.iter().all(|agent| {
            agent.adrenaline == 0.2 && agent.perception == 0.2 && agent.intelligence == 0.2
        }));
        assert_eq!(roster.agents[0].id, "a1");
        assert_eq!(roster.agents[0].cybernetic, "persuadertron");
        assert!(
            roster.agents[1..]
                .iter()
                .all(|agent| agent.cybernetic.is_empty())
        );
        assert_eq!(roster.agents[3].id, "a4");

        let territories: Territories =
            parse_ron(include_str!("../assets/data/territories.ron")).unwrap();
        assert_eq!(territories.territories.len(), 1);
        let harbor = &territories.territories[0];
        assert_eq!(harbor.id, "harbor");
        assert_eq!(harbor.display_name, "Harbor");
        assert_eq!(harbor.base_income, 100.0);
        assert_eq!(harbor.tax_rate, 0.2);
        assert_eq!(harbor.owner, "rival");
        assert_eq!(harbor.mission, "vertical_slice");

        let corporations: Corporations =
            parse_ron(include_str!("../assets/data/corporations.ron")).unwrap();
        assert_eq!(corporations.corporations.len(), 2);
        assert_eq!(corporations.corporations[0].id, "player");
        assert_eq!(corporations.corporations[0].color, [0.1, 0.8, 0.7]);
        assert_eq!(corporations.corporations[1].id, "rival");
        assert_eq!(corporations.corporations[1].color, [0.8, 0.2, 0.3]);
    }
}
