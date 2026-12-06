use bevy::prelude::*;
use bevy::window::WindowPlugin;
use bevy_rapier3d::prelude::*;

pub mod agents;
pub mod ai;
pub mod assets;
pub mod audio;
pub mod camera;
pub mod campaign;
pub mod catalog;
pub mod city;
pub mod combat;
pub mod components;
pub mod destruction;
pub mod dressing;
pub mod drugs;
pub mod events;
pub mod flow;
pub mod missions;
pub mod navigation;
pub mod persuasion;
pub mod presentation;
pub mod ron_asset;
pub mod ui;

pub fn add_game_plugins(app: &mut App) {
    app.add_plugins((
        flow::FlowPlugin,
        assets::AssetsPlugin,
        campaign::CampaignPlugin,
        navigation::NavigationPlugin,
        city::CityPlugin,
        destruction::DestructionPlugin,
        agents::AgentsPlugin,
        combat::CombatPlugin,
    ))
    .add_plugins((
        drugs::DrugsPlugin,
        persuasion::PersuasionPlugin,
        ai::AiPlugin,
        missions::MissionsPlugin,
        camera::CameraPlugin,
        audio::AudioPlugin,
        presentation::PresentationPlugin,
        ui::UiPlugin,
        dressing::DressingPlugin,
    ));
}

pub fn run() {
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "The Beautiful Syndicate".into(),
            ..default()
        }),
        ..default()
    }))
    .insert_resource(ClearColor(Color::srgb(0.02, 0.03, 0.05)))
    .add_plugins(RapierPhysicsPlugin::<NoUserData>::default());
    add_game_plugins(&mut app);
    app.run();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headless_app_updates_once() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            bevy::state::app::StatesPlugin,
        ))
        .add_plugins(RapierPhysicsPlugin::<NoUserData>::default());
        add_game_plugins(&mut app);
        app.update();
    }
}
