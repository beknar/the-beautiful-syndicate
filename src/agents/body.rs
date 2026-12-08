//! The walker's visible body: Tripo's `Warrior3.glb` (bind front is +Z: the toe bones
//! point +Z), plus the stand-ins that cover the frames before the skinned mesh draws.

use bevy::asset::LoadState;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::gltf::GltfAssetLabel;
use bevy::mesh::skinning::SkinnedMesh;
use bevy::prelude::*;
use bevy::world_serialization::{WorldAsset, WorldAssetRoot};

use super::animation::{ClipNodes, WarriorClips};
use super::walker::{Gait, PlayerAvatar, Walker};
use crate::presentation::xray::BodyMaterial;

/// Copied from `claude-ue5 project assets\ai models` (Tripo, CC BY 4.0). Gitignored under
/// third-party with the two reduced copies below, which are made from this file.
/// The source path is in `assets/data/imports/third-party.tsv`.
const WARRIOR: &str = "third-party/warrior/Warrior3.glb";
/// Idle pose of Warrior3 with the color texture reduced to 1024.
/// Gitignored under third-party. The source glb's image is 8192 square, and
/// decoding that is what kept her off the first frames of a launch.
pub(crate) const BIND_PREVIEW: &str = "third-party/warrior/warrior-bind.glb";
/// Skinned Warrior3 with idle, walk, and run, and the same 1024 texture.
/// This is the body that plays. The source file is only a fallback.
pub(crate) const PLAY_BODY: &str = "third-party/warrior/warrior-play.glb";

/// Beige capsule at the spawn until a real bind mesh exists.
#[derive(Component)]
pub(crate) struct BodyStandIn;

/// Joint-free copy of Warrior3, parented like the avatar so it draws at once.
#[derive(Component)]
pub(crate) struct BindPreview;

/// Static copy of the skinned mesh, used when the preview file is absent.
#[derive(Component)]
pub(crate) struct BindStandIn;

/// The skinned mesh already has a static copy.
#[derive(Component)]
pub(crate) struct BindCopied;

/// Fallback when `warrior-play.glb` is missing. The 8192 source waits until
/// the idle preview is in, so that decode does not block the first frames.
pub(crate) fn load_warrior(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut clips: ResMut<WarriorClips>,
    previews: Query<&WorldAssetRoot, With<BindPreview>>,
    avatars: Query<Entity, (With<PlayerAvatar>, Without<WorldAssetRoot>)>,
    mut started: Local<bool>,
) {
    if *started || clips.gltf != Handle::<Gltf>::default() {
        *started = true;
        return;
    }
    let waiting = previews.iter().any(|root| {
        matches!(
            server.load_state(root.0.id()),
            LoadState::Loading | LoadState::NotLoaded
        )
    });
    if waiting {
        return;
    }
    *started = true;
    clips.gltf = server.load(WARRIOR);
    let scene: Handle<WorldAsset> = server.load(GltfAssetLabel::Scene(0).from_asset(WARRIOR));
    for entity in &avatars {
        commands
            .entity(entity)
            .insert(WorldAssetRoot(scene.clone()));
    }
}

type BindSource<'a> = (
    Entity,
    &'a ChildOf,
    &'a Transform,
    &'a Mesh3d,
    Option<&'a MeshMaterial3d<StandardMaterial>>,
    Option<&'a BodyMaterial>,
);

/// Static bind mesh so the body draws before the skinned pipeline specializes.
pub(crate) fn show_bind_copy(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    previews: Query<(), With<BindPreview>>,
    bodies: Query<BindSource, (With<SkinnedMesh>, Without<BindCopied>)>,
) {
    // The preview file is the same pose. A second copy would z-fight it.
    if !previews.is_empty() {
        return;
    }
    for (entity, child_of, transform, mesh, textured, body) in &bodies {
        let Some(source) = meshes.get(mesh).cloned() else {
            continue;
        };
        let Some(handle) = textured
            .map(|material| material.0.clone())
            .or_else(|| body.map(|material| material.0.clone()))
        else {
            continue;
        };
        let mut baked = source;
        baked.remove_attribute(Mesh::ATTRIBUTE_JOINT_INDEX);
        baked.remove_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT);
        let baked = meshes.add(baked);
        let parent = child_of.parent();
        commands.entity(entity).insert(BindCopied);
        commands.entity(parent).with_children(|parent| {
            parent.spawn((
                BindStandIn,
                Mesh3d(baked),
                MeshMaterial3d(handle),
                *transform,
                NoFrustumCulling,
                Visibility::Visible,
            ));
        });
    }
}

pub(crate) fn hold_preview(
    mut commands: Commands,
    previews: Query<Entity, With<BindPreview>>,
    children: Query<&Children>,
    meshes: Query<Entity, (With<Mesh3d>, Without<NoFrustumCulling>)>,
) {
    for preview in &previews {
        for child in children.iter_descendants(preview) {
            if let Ok(entity) = meshes.get(child) {
                commands.entity(entity).insert(NoFrustumCulling);
            }
        }
    }
}

/// The still bind meshes that cover the skinned body's first frames.
type StillBody = Or<(With<BindStandIn>, With<BindPreview>)>;

/// Capsule leaves when a bind mesh exists. The bind mesh leaves once the
/// skinned body has been in view long enough to rasterize (~200 frames).
///
/// Until then the bind mesh holds the idle pose over the skinned body. Standing, the two
/// coincide; walking, running, or shooting, its still legs would show beside the moving ones.
/// So once the skinned body is armed and in view, the bind mesh hides while she moves or fires.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sync_stand_in(
    mut commands: Commands,
    walker: Query<&Walker>,
    armed: Query<(), With<ClipNodes>>,
    mut shown: Query<&mut Visibility, StillBody>,
    bodies: Query<&ViewVisibility, (With<SkinnedMesh>, With<BodyMaterial>)>,
    capsules: Query<Entity, With<BodyStandIn>>,
    copies: Query<Entity, With<BindStandIn>>,
    previews: Query<Entity, With<BindPreview>>,
    children: Query<&Children>,
    meshes: Query<(), With<Mesh3d>>,
    mut seen: Local<u32>,
) {
    if bodies.iter().any(|visible| visible.get()) {
        *seen += 1;
    }
    let preview_ready = previews.iter().any(|entity| {
        children
            .iter_descendants(entity)
            .any(|child| meshes.get(child).is_ok())
    });
    if preview_ready || !copies.is_empty() {
        for entity in &capsules {
            commands.entity(entity).despawn();
        }
    }
    let posed = *seen > 0 && !armed.is_empty();
    let still = walker
        .iter()
        .all(|walker| walker.gait == Gait::Idle && walker.fire_left <= 0.0);
    let wanted = if posed && !still {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    for mut visibility in &mut shown {
        visibility.set_if_neq(wanted);
    }
    // The bind T-pose draws before the posed skin. Keep the idle still over
    // it until the posed mesh has had time to take over.
    if *seen < 360 {
        return;
    }
    for entity in &copies {
        commands.entity(entity).despawn();
    }
    for entity in &previews {
        commands.entity(entity).despawn();
    }
}
