use std::path::{Path, PathBuf};

use bevy::asset::AssetPlugin;
use bevy::gltf::{GltfPlugin, GltfSkinnedMeshBoundsPolicy};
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
            })
            // Bind-pose bounds sit away from the posed body, so the skinned
            // mesh is frustum-culled from the first frame and never draws.
            // Skip that cull. The body is one mesh.
            .set(GltfPlugin {
                skinned_mesh_bounds_policy: GltfSkinnedMeshBoundsPolicy::NoFrustumCulling,
                ..GltfPlugin::default()
            }),
    )
    .insert_resource(ClearColor(Color::srgb(0.45, 0.62, 0.78)))
    .add_plugins(CityBlockPlugin);
    app.run();
}

/// The isometric city block: one walker, the vault street, four enterable shells, and a range.
///
/// Systems live in the modules that own their components. This plugin only fixes their
/// order, which matters: clips load and plant before the avatar is armed, the camera
/// settles before shells open, and the silhouette is decided before stand-ins retire.
pub struct CityBlockPlugin;

impl Plugin for CityBlockPlugin {
    fn build(&self, app: &mut App) {
        use agents::{animation, body, walker};
        use camera::block as block_camera;
        use city::{block, interiors};
        use combat::range;
        use presentation::xray;
        use ui::block_hud;

        app.add_plugins(MaterialPlugin::<xray::SilhouetteMaterial>::default())
            .insert_resource(block_camera::block_rig())
            .init_resource::<animation::WarriorClips>()
            .init_resource::<animation::FireClips>()
            .init_resource::<animation::RunPlanted>()
            .init_resource::<block::DoorStates>()
            .init_resource::<range::ShotFxAssets>()
            .add_systems(
                Startup,
                (
                    walker::spawn_walker,
                    animation::request_fire_clips,
                    block_camera::spawn_block_camera,
                    block::spawn_block,
                    interiors::spawn_interiors,
                    range::spawn_targets,
                    block_hud::spawn_hint,
                    block_hud::spawn_weapon_choice,
                ),
            )
            .add_systems(
                Update,
                (
                    animation::load_clips,
                    animation::plant_run_clip,
                    animation::load_fire_clips,
                    animation::arm_avatar,
                    xray::prepare_xray,
                    xray::attach_xray,
                    block_camera::turn_camera,
                    block_camera::zoom,
                    block_camera::follow_walker,
                    block_camera::sync_camera,
                    animation::drive_animation,
                    block_hud::refresh_hint,
                    block_hud::show_weapon_choice,
                    block::tile_ground,
                    block::double_side_city,
                    block::open_shells,
                    xray::show_xray,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (
                    interiors::seat_props,
                    range::attach_guns,
                    range::show_equipped_gun,
                    range::sway_targets,
                    range::play_shot_fx,
                    body::load_warrior,
                    body::show_bind_copy,
                    body::hold_preview,
                    body::sync_stand_in,
                )
                    .after(xray::show_xray),
            )
            .add_systems(
                PostUpdate,
                // Over the clips' pose, before it reaches the skin.
                animation::twist_torso
                    .after(bevy::app::AnimationSystems)
                    .before(bevy::transform::TransformSystems::Propagate),
            )
            .add_systems(
                PostUpdate,
                // After propagation, so a shot leaves from the muzzle where this frame's pose
                // put it.
                (walker::walk_input, range::fire_pending_shots)
                    .chain()
                    .after(bevy::transform::TransformSystems::Propagate),
            )
            .add_observer(block_hud::on_weapon_choice);
    }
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
