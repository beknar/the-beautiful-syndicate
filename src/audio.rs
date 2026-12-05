use std::path::Path;

use bevy::prelude::*;
use serde::Deserialize;

use crate::ron_asset::parse_ron;

pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        let manifest: AudioManifest =
            parse_ron(include_str!("../assets/data/audio_manifest.ron")).expect("audio manifest");
        app.insert_resource(manifest).add_systems(Startup, warn_missing_clips);
    }
}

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
    }
}
