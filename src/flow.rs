use bevy::prelude::*;

#[derive(States, Clone, Copy, Eq, PartialEq, Hash, Debug, Default)]
pub enum AppFlow {
    #[default]
    WorldMap,
    Briefing,
    Mission,
    Aftermath,
}

pub struct FlowPlugin;

impl Plugin for FlowPlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<AppFlow>();
        crate::events::register(app);
    }
}
