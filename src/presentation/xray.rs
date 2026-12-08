//! Gold silhouette on the walker's skinned body while a visible wall or roof hides it.

use bevy::camera::visibility::NoFrustumCulling;
use bevy::material::specialize::SpecializedMeshPipelineError;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::mesh::skinning::SkinnedMesh;
use bevy::pbr::{
    ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline,
};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, CompareFunction, RenderPipelineDescriptor};

use crate::agents::walker::{PlayerAvatar, Walker};
use crate::camera::IsometricRig;
use crate::city::block::{DoorStates, character_occluded};

/// Depth-always extension on the one skinned mesh.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub(crate) struct XrayExtension {}

impl MaterialExtension for XrayExtension {
    fn alpha_mode() -> Option<AlphaMode> {
        // After the opaque buildings, so depth-compare Always can cover them.
        Some(AlphaMode::Blend)
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(depth) = descriptor.depth_stencil.as_mut() {
            depth.depth_write_enabled = Some(false);
            depth.depth_compare = Some(CompareFunction::Always);
        }
        Ok(())
    }
}

pub(crate) type SilhouetteMaterial = ExtendedMaterial<StandardMaterial, XrayExtension>;
type TexturedMaterial = MeshMaterial3d<StandardMaterial>;
type GoldMaterial = MeshMaterial3d<SilhouetteMaterial>;
type ShownBody<'a> = (
    Entity,
    &'a BodyMaterial,
    &'a ViewVisibility,
    Has<XrayOutline>,
    Option<&'a SilhouetteGate>,
);

/// Live means occlusion is the only thing that changes the material.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SilhouetteGate {
    Live,
}

#[derive(Component)]
pub(crate) struct XrayOutline;

#[derive(Component)]
pub(crate) struct XraySource;

/// The glTF material, kept so the body can come back when the wall no longer hides it.
#[derive(Component)]
pub(crate) struct BodyMaterial(pub(crate) Handle<StandardMaterial>);

#[derive(Resource)]
pub(crate) struct XrayMaterial(Handle<SilhouetteMaterial>);

// `StandardMaterial` is wide enough that the extended asset type trips clippy.
#[allow(clippy::type_complexity)]
pub(crate) fn prepare_xray(
    mut commands: Commands,
    mut materials: ResMut<Assets<SilhouetteMaterial>>,
    mut ready: Local<bool>,
) {
    if *ready {
        return;
    }
    *ready = true;
    commands.insert_resource(XrayMaterial(materials.add(SilhouetteMaterial {
        base: StandardMaterial {
            base_color: Color::srgb(1.0, 0.78, 0.22),
            unlit: true,
            cull_mode: None,
            alpha_mode: AlphaMode::Blend,
            ..default()
        },
        extension: XrayExtension {},
    })));
}

#[allow(clippy::type_complexity)]
pub(crate) fn attach_xray(
    mut commands: Commands,
    avatars: Query<Entity, With<PlayerAvatar>>,
    children: Query<&Children>,
    meshes: Query<&MeshMaterial3d<StandardMaterial>, (With<SkinnedMesh>, Without<BodyMaterial>)>,
) {
    // One skinned mesh. Query `MeshMaterial3d` directly.
    for avatar in &avatars {
        for entity in children.iter_descendants(avatar) {
            let Ok(material) = meshes.get(entity) else {
                continue;
            };
            commands.entity(entity).insert((
                XraySource,
                NoFrustumCulling,
                BodyMaterial(material.0.clone()),
            ));
        }
    }
}

/// Gold body only while a visible wall or roof hides it. The textured material
/// is put back as soon as the wall is gone, so the gold cannot stay painted on.
#[allow(clippy::too_many_arguments)]
pub(crate) fn show_xray(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
    rig: Res<IsometricRig>,
    doors: Res<DoorStates>,
    xray: Option<Res<XrayMaterial>>,
    walker: Query<&Transform, With<Walker>>,
    meshes: Query<ShownBody, (With<SkinnedMesh>, With<BodyMaterial>)>,
) {
    let Some(xray) = xray else {
        return;
    };
    let Ok(walker) = walker.single() else {
        return;
    };
    let occluded = character_occluded(walker.translation, &rig, &doors.open);
    for (entity, body, visible, outlined, gate) in &meshes {
        // A material change while the mesh is culled is dropped by extract.
        if !visible.get() {
            continue;
        }
        let mut entity = commands.entity(entity);
        match gate {
            // Leave the glTF material in place. Swapping it on the first
            // visible frame recompiles the skinned pipeline and the mesh
            // sits in the bind T-pose until that finishes.
            None => {
                entity.insert(SilhouetteGate::Live);
            }
            Some(SilhouetteGate::Live) => {
                if occluded && !outlined {
                    entity
                        .remove::<TexturedMaterial>()
                        .insert((MeshMaterial3d(xray.0.clone()), XrayOutline));
                } else if !occluded && outlined {
                    restore_textured(&mut entity, &mut materials, body);
                }
            }
        }
    }
}

/// A fresh material handle so the skinned uniform rebuilds.
fn restore_textured(
    entity: &mut EntityCommands,
    materials: &mut Assets<StandardMaterial>,
    body: &BodyMaterial,
) {
    let source = materials.get(&body.0).cloned().unwrap_or_default();
    let handle = materials.add(source);
    entity
        .remove::<GoldMaterial>()
        .remove::<XrayOutline>()
        .insert(MeshMaterial3d(handle));
}
