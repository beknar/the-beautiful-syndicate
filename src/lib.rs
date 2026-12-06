use std::path::{Path, PathBuf};

use bevy::asset::AssetPlugin;
use bevy::asset::io::AssetSourceBuilder;
use bevy::asset::io::file::FileAssetReader;
use bevy::prelude::*;
use bevy::window::WindowPlugin;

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
pub mod graphics;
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
    // Warrior3 stays outside the repo. The source is registered before AssetPlugin
    // so `warrior://Warrior3.glb` is an approved folder, not an open disk path.
    app.register_asset_source(
        "warrior",
        AssetSourceBuilder::new(|| {
            Box::new(FileAssetReader::new(
                r"E:\code\tbc-rust\claude-ue5\ai models",
            ))
        }),
    );
    // An absolute folder, so double-clicking target/release/the-beautiful-syndicate.exe
    // still loads Kenney meshes. Bevy otherwise uses the exe directory, which has no assets/.
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "The Beautiful Syndicate".into(),
                    ..default()
                }),
                ..default()
            })
            .set(AssetPlugin {
                file_path: asset_folder().to_string_lossy().into_owned(),
                ..default()
            }),
    )
    .insert_resource(ClearColor(Color::srgb(0.45, 0.62, 0.78)))
    .add_plugins(graphics::GraphicsPlugin);
    app.run();
}

/// Directory that contains `models/` and `kenney/`.
///
/// `cargo run` sets `CARGO_MANIFEST_DIR` only for that process. A launched exe does not,
/// and Bevy then reads `assets` next to the executable (`target/release`).
pub fn asset_folder() -> PathBuf {
    if let Ok(root) = std::env::var("BEVY_ASSET_ROOT") {
        return PathBuf::from(root);
    }
    let baked = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    if baked.join("models").is_dir() {
        return baked;
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
        && let Some(found) = find_assets_ascending(dir)
    {
        return found;
    }
    if let Ok(cwd) = std::env::current_dir()
        && let Some(found) = find_assets_ascending(&cwd)
    {
        return found;
    }
    PathBuf::from("assets")
}

/// Walk from `start` toward the filesystem root until `assets/models` exists.
pub fn find_assets_ascending(start: &Path) -> Option<PathBuf> {
    let mut current = Some(start);
    while let Some(dir) = current {
        let assets = dir.join("assets");
        if assets.join("models").is_dir() {
            return Some(assets);
        }
        current = dir.parent();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_rapier3d::prelude::*;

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

    #[test]
    fn asset_folder_is_the_project_assets_tree() {
        let folder = asset_folder();
        assert!(folder.join("models").is_dir(), "{}", folder.display());
        assert!(folder.join("kenney").is_dir(), "{}", folder.display());
    }

    #[test]
    fn assets_are_found_walking_up_from_the_release_directory() {
        let release = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/release");
        let found = find_assets_ascending(&release).expect("assets above target/release");
        assert!(found.join("models").is_dir());
        assert_eq!(found, asset_folder());
    }
}
