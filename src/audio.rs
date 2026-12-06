use std::path::Path;

use bevy::audio::Volume;
use bevy::prelude::*;
use bevy::ui_widgets::Activate;
use serde::Deserialize;

use crate::flow::AppFlow;
use crate::missions::MissionCatalog;
use crate::ron_asset::parse_ron;

pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        let manifest: AudioManifest =
            parse_ron(include_str!("../assets/data/audio_manifest.ron")).expect("audio manifest");
        app.insert_resource(manifest)
            .add_systems(Startup, warn_missing_clips)
            .add_systems(Update, (play_held_loops, play_weapon_shot, stop_held_loops))
            .add_observer(play_ui_click);
    }
}

#[derive(Component)]
struct HeldClip(String);

#[derive(Clone, Debug, Deserialize, Resource)]
pub struct AudioManifest {
    pub clips: Vec<AudioClip>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AudioClip {
    pub id: String,
    pub bus: String,
    pub library: String,
    pub creator: String,
    pub path: String,
}

pub fn missing_clip_warnings(manifest: &AudioManifest) -> Vec<String> {
    manifest
        .clips
        .iter()
        .filter(|clip| !Path::new(&clip.path).exists())
        .map(|clip| format!("audio clip {} is missing at {}", clip.id, clip.path))
        .collect()
}

fn warn_missing_clips(manifest: Res<AudioManifest>) {
    for warning in missing_clip_warnings(&manifest) {
        bevy::log::warn!("{warning}");
    }
}

pub fn strip_assets_prefix(path: &str) -> String {
    path.strip_prefix("assets/")
        .unwrap_or(path)
        .replace('\\', "/")
}

pub fn fallback_clip(id: &str) -> Option<&'static str> {
    match id {
        "music" => Some("kenney/audio/music-loops/Loops/Flowing Rocks.ogg"),
        "weapon_shot" => Some("kenney/audio/sci-fi-sounds/Audio/laserLarge_000.ogg"),
        "ui_click" => Some("kenney/audio/ui-audio/Audio/click1.ogg"),
        _ => None,
    }
}

pub fn resolve_clip(manifest: &AudioManifest, id: &str) -> Option<String> {
    if let Some(clip) = manifest.clips.iter().find(|clip| clip.id == id)
        && Path::new(&clip.path).exists()
    {
        return Some(strip_assets_prefix(&clip.path));
    }
    let fallback = fallback_clip(id)?;
    let disk = format!("assets/{fallback}");
    Path::new(&disk).exists().then(|| fallback.to_string())
}

fn spawn_player(
    commands: &mut Commands,
    server: &AssetServer,
    path: String,
    settings: PlaybackSettings,
    held: Option<&str>,
) {
    let mut entity = commands.spawn((AudioPlayer::new(server.load(path)), settings));
    if let Some(id) = held {
        entity.insert(HeldClip(id.to_string()));
    }
}

fn play_held_loops(
    mut commands: Commands,
    server: Option<Res<AssetServer>>,
    manifest: Res<AudioManifest>,
    state: Option<Res<State<AppFlow>>>,
    catalog: Option<Res<MissionCatalog>>,
    playing: Query<&HeldClip>,
) {
    let (Some(server), Some(state)) = (server, state) else {
        return;
    };
    if *state.get() != AppFlow::Mission {
        return;
    }
    let playing: Vec<String> = playing.iter().map(|clip| clip.0.clone()).collect();
    if !playing.iter().any(|id| id == "music")
        && let Some(path) = resolve_clip(&manifest, "music")
    {
        spawn_player(
            &mut commands,
            &server,
            path,
            PlaybackSettings::LOOP.with_volume(Volume::Linear(0.35)),
            Some("music"),
        );
    }
    let rain = catalog
        .as_deref()
        .and_then(|catalog| catalog.get("vertical_slice"))
        .is_some_and(|mission| mission.rain);
    if rain
        && !playing.iter().any(|id| id == "rain")
        && let Some(path) = resolve_clip(&manifest, "rain")
    {
        spawn_player(
            &mut commands,
            &server,
            path,
            PlaybackSettings::LOOP.with_volume(Volume::Linear(0.4)),
            Some("rain"),
        );
    }
}

fn stop_held_loops(
    mut commands: Commands,
    state: Option<Res<State<AppFlow>>>,
    playing: Query<(Entity, &HeldClip)>,
) {
    let Some(state) = state else {
        return;
    };
    if *state.get() == AppFlow::Mission {
        return;
    }
    for (entity, _) in &playing {
        commands.entity(entity).despawn();
    }
}

fn play_weapon_shot(
    mut commands: Commands,
    server: Option<Res<AssetServer>>,
    manifest: Res<AudioManifest>,
    state: Option<Res<State<AppFlow>>>,
    fired: Query<(), Added<crate::components::Firing>>,
) {
    let (Some(server), Some(state)) = (server, state) else {
        return;
    };
    if *state.get() != AppFlow::Mission || fired.is_empty() {
        return;
    }
    let Some(path) = resolve_clip(&manifest, "weapon_shot") else {
        return;
    };
    spawn_player(
        &mut commands,
        &server,
        path,
        PlaybackSettings::DESPAWN.with_volume(Volume::Linear(0.7)),
        None,
    );
}

fn play_ui_click(
    activate: On<Activate>,
    mut commands: Commands,
    server: Option<Res<AssetServer>>,
    manifest: Option<Res<AudioManifest>>,
) {
    let (Some(server), Some(manifest)) = (server, manifest) else {
        return;
    };
    let _ = activate.entity;
    let Some(path) = resolve_clip(&manifest, "ui_click") else {
        return;
    };
    spawn_player(
        &mut commands,
        &server,
        path,
        PlaybackSettings::DESPAWN.with_volume(Volume::Linear(0.55)),
        None,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_names_four_clips_and_a_missing_file_warns() {
        let manifest: AudioManifest =
            parse_ron(include_str!("../assets/data/audio_manifest.ron")).unwrap();
        assert_eq!(manifest.clips.len(), 4);
        assert!(manifest.clips.iter().any(|clip| clip.id == "rain"));
        assert!(manifest.clips.iter().any(|clip| clip.id == "weapon_shot"));
        assert!(manifest.clips.iter().any(|clip| clip.id == "ui_click"));
        assert!(manifest.clips.iter().any(|clip| clip.bus == "music"));
        let missing = AudioManifest {
            clips: vec![AudioClip {
                id: "gone".into(),
                bus: "effects".into(),
                library: "test".into(),
                creator: "test".into(),
                path: "assets/third-party/audio/does-not-exist.wav".into(),
            }],
        };
        let warnings = missing_clip_warnings(&missing);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("gone"));
        assert_eq!(
            strip_assets_prefix("assets/third-party/audio/rain/city.wav"),
            "third-party/audio/rain/city.wav"
        );
        assert!(fallback_clip("music").is_some());
        assert!(fallback_clip("rain").is_none());
        assert!(
            resolve_clip(&manifest, "music").is_some()
                || resolve_clip(&AudioManifest { clips: Vec::new() }, "music").is_some()
        );
    }
}
