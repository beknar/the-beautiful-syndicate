//! Clips for the walker's body: idle, walk, run, and the retargeted pistol and rifle shots.
//!
//! Idle, walk, and run leave the root bone on the bind rest, which maps local +Z to
//! world +Y. The run clip's pelvis sits forward of that root; planting its translation
//! on the idle hips keeps a stop from sliding backward.

use std::time::Duration;

use bevy::animation::{AnimationTargetId, animated_field};
use bevy::prelude::*;

use super::walker::{Gait, PlayerAvatar, Walker};
use crate::asset_folder;
use crate::combat::range::{COMBAT_DIR, Weapon};

/// Extra yaw baked into each clip, measured by where the root rotation sends local +Z.
/// All three clips keep the bind rest (local +Z → world +Y). A euler "yaw" of that
/// quaternion is a decomposition artifact, not a turn of the mesh.
pub(crate) const IDLE_CLIP_YAW: f32 = 0.0;
pub(crate) const WALK_CLIP_YAW: f32 = 0.0;
pub(crate) const RUN_CLIP_YAW: f32 = 0.0;

#[derive(Resource, Default)]
pub(crate) struct WarriorClips {
    pub(crate) gltf: Handle<Gltf>,
    idle: Option<Handle<AnimationClip>>,
    walk: Option<Handle<AnimationClip>>,
    run: Option<Handle<AnimationClip>>,
}

struct ClipSet {
    idle: Handle<AnimationClip>,
    walk: Handle<AnimationClip>,
    run: Handle<AnimationClip>,
}

impl WarriorClips {
    fn ready(&self) -> Option<ClipSet> {
        Some(ClipSet {
            idle: self.idle.clone()?,
            walk: self.walk.clone()?,
            run: self.run.clone()?,
        })
    }
}

/// Fire clips retargeted onto the Warrior3 armature. Absent until `fire.glb` loads.
#[derive(Resource, Default)]
pub(crate) struct FireClips {
    gltf: Option<Handle<Gltf>>,
    pub(crate) pistol: Option<Handle<AnimationClip>>,
    pub(crate) rifle: Option<Handle<AnimationClip>>,
    settled: bool,
}

#[derive(Component)]
pub(crate) struct ClipNodes {
    idle: AnimationNodeIndex,
    walk: AnimationNodeIndex,
    run: AnimationNodeIndex,
    pistol: Option<AnimationNodeIndex>,
    rifle: Option<AnimationNodeIndex>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pose {
    Gait(Gait),
    Pistol,
    Rifle,
}

#[derive(Component)]
pub(crate) struct ShownPose(Option<Pose>);

/// Shot id last started on this avatar. A new id replays the same fire pose.
#[derive(Component)]
pub(crate) struct ShownShot(u32);

pub(crate) fn clip_yaw(gait: Gait) -> f32 {
    match gait {
        Gait::Idle => IDLE_CLIP_YAW,
        Gait::Walk => WALK_CLIP_YAW,
        Gait::Run => RUN_CLIP_YAW,
    }
}

pub(crate) fn request_fire_clips(server: Res<AssetServer>, mut fire: ResMut<FireClips>) {
    if asset_folder().join(COMBAT_DIR).join("fire.glb").is_file() {
        fire.gltf = Some(server.load(format!("{COMBAT_DIR}/fire.glb")));
    }
}

pub(crate) fn load_fire_clips(mut fire: ResMut<FireClips>, assets: Res<Assets<Gltf>>) {
    if fire.settled {
        return;
    }
    let Some(handle) = fire.gltf.clone() else {
        fire.settled = true;
        return;
    };
    let Some(gltf) = assets.get(&handle) else {
        return;
    };
    for (name, clip) in &gltf.named_animations {
        let name = name.to_ascii_lowercase();
        if name.contains("pistol") {
            fire.pistol = Some(clip.clone());
        } else if name.contains("rifle") {
            fire.rifle = Some(clip.clone());
        }
    }
    if fire.pistol.is_none() || fire.rifle.is_none() {
        bevy::log::warn!("fire.glb is missing a pistol or rifle clip");
    }
    fire.settled = true;
}

pub(crate) fn load_clips(mut clips: ResMut<WarriorClips>, assets: Res<Assets<Gltf>>) {
    if clips.idle.is_some() {
        return;
    }
    let Some(gltf) = assets.get(&clips.gltf) else {
        return;
    };
    for (name, handle) in &gltf.named_animations {
        let name = name.to_ascii_lowercase();
        if name.starts_with("idle") {
            clips.idle = Some(handle.clone());
        } else if name.starts_with("walk") {
            clips.walk = Some(handle.clone());
        } else if name.starts_with("run") {
            clips.run = Some(handle.clone());
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn arm_avatar(
    mut commands: Commands,
    clips: Res<WarriorClips>,
    fire: Res<FireClips>,
    planted: Res<RunPlanted>,
    children: Query<&Children>,
    avatars: Query<Entity, With<PlayerAvatar>>,
    players: Query<(), With<AnimationPlayer>>,
    armed: Query<(), With<ClipNodes>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    if !planted.0 || !fire.settled {
        return;
    }
    let Some(set) = clips.ready() else {
        return;
    };
    for avatar in &avatars {
        for entity in children.iter_descendants(avatar) {
            if players.get(entity).is_err() || armed.get(entity).is_ok() {
                continue;
            }
            let mut handles = vec![set.idle.clone(), set.walk.clone(), set.run.clone()];
            let pistol_at = fire.pistol.clone().map(|handle| {
                handles.push(handle);
                handles.len() - 1
            });
            let rifle_at = fire.rifle.clone().map(|handle| {
                handles.push(handle);
                handles.len() - 1
            });
            let (graph, nodes) = AnimationGraph::from_clips(handles);
            commands.entity(entity).insert((
                AnimationGraphHandle(graphs.add(graph)),
                AnimationTransitions::new(),
                ClipNodes {
                    idle: nodes[0],
                    walk: nodes[1],
                    run: nodes[2],
                    pistol: pistol_at.map(|index| nodes[index]),
                    rifle: rifle_at.map(|index| nodes[index]),
                },
                ShownPose(None),
                ShownShot(0),
            ));
        }
    }
}

pub(crate) fn drive_animation(
    walker: Query<&Walker>,
    mut anims: Query<(
        &ClipNodes,
        &mut ShownPose,
        &mut ShownShot,
        &mut AnimationTransitions,
        &mut AnimationPlayer,
    )>,
) {
    let Ok(walker) = walker.single() else {
        return;
    };
    for (nodes, mut shown, mut shown_shot, mut transitions, mut player) in &mut anims {
        let pose = fire_pose(walker, nodes);
        if !fire_pose_changed(shown.0, shown_shot.0, pose, walker.shot) {
            continue;
        }
        shown.0 = Some(pose);
        shown_shot.0 = walker.shot;
        let node = match pose {
            Pose::Gait(Gait::Idle) => nodes.idle,
            Pose::Gait(Gait::Walk) => nodes.walk,
            Pose::Gait(Gait::Run) => nodes.run,
            Pose::Pistol => nodes.pistol.unwrap_or(nodes.idle),
            Pose::Rifle => nodes.rifle.unwrap_or(nodes.idle),
        };
        let blend = match pose {
            Pose::Pistol | Pose::Rifle => FIRE_BLEND,
            Pose::Gait(_) => GAIT_BLEND,
        };
        let playing = transitions.play(&mut player, node, Duration::from_secs_f32(blend));
        if matches!(pose, Pose::Gait(_)) {
            playing.repeat();
        }
    }
}

const GAIT_BLEND: f32 = 0.12;
/// The blend into a shot clip. It must finish, a frame after the click, well inside the
/// clip's steady aim, so the gun is fully up and still when it fires at `SHOT_AT`.
const FIRE_BLEND: f32 = 0.06;

fn fire_pose(walker: &Walker, nodes: &ClipNodes) -> Pose {
    if walker.fire_left > 0.0 {
        match walker.weapon {
            Weapon::Pistol if nodes.pistol.is_some() => return Pose::Pistol,
            Weapon::Rifle if nodes.rifle.is_some() => return Pose::Rifle,
            _ => {}
        }
    }
    Pose::Gait(walker.gait)
}

/// A repeated click keeps the same pose enum. The shot id is what restarts the clip.
fn fire_pose_changed(shown: Option<Pose>, shown_shot: u32, pose: Pose, shot: u32) -> bool {
    if shown != Some(pose) {
        return true;
    }
    shown_shot != shot && matches!(pose, Pose::Pistol | Pose::Rifle)
}

/// Run pelvis X is forward of the idle hips (root rest sends local +X to parent +Z, and
/// local +Z to parent +Y). Put the hips over the idle baseline so the blend does not slide,
/// but keep the run's own height and bob: it crouches lower than idle, and lifting it to the
/// idle height floated her about 15 cm above the street.
fn plant_pelvis_sample(idle: Vec3, sample: Vec3) -> Vec3 {
    Vec3::new(idle.x, idle.y, sample.z)
}

#[derive(Resource, Default)]
pub(crate) struct RunPlanted(bool);

/// Rebase every run translation that does not already sit on the idle pose.
///
/// The clip's own target ids are used. Looking the pelvis up by entity name
/// misses the curve when that id is not the one stored on the clip, and the
/// early-out then leaves the hips a half-metre forward of the idle pose.
pub(crate) fn plant_run_clip(
    clips: Res<WarriorClips>,
    mut assets: ResMut<Assets<AnimationClip>>,
    mut planted: ResMut<RunPlanted>,
) {
    if planted.0 {
        return;
    }
    let (Some(idle_handle), Some(run_handle)) = (clips.idle.clone(), clips.run.clone()) else {
        return;
    };
    let Some(idle_clip) = assets.get(&idle_handle) else {
        return;
    };
    let Some(run_clip) = assets.get(&run_handle) else {
        return;
    };
    let targets: Vec<AnimationTargetId> = run_clip.curves().keys().copied().collect();
    let mut edits = Vec::new();
    for target in targets {
        let Some(idle_t) =
            idle_clip.sample_clamped(animated_field!(Transform::translation), target, 0.0)
        else {
            continue;
        };
        let Some(run_start) =
            run_clip.sample_clamped(animated_field!(Transform::translation), target, 0.0)
        else {
            continue;
        };
        if (run_start - idle_t).length() < 0.02 {
            continue;
        }
        let duration = run_clip.duration().max(1.0 / 60.0);
        let steps = 31;
        let mut keys = Vec::with_capacity(steps);
        let mut complete = true;
        for i in 0..steps {
            let t = duration * (i as f32) / (steps as f32 - 1.0);
            let Some(sample) =
                run_clip.sample_clamped(animated_field!(Transform::translation), target, t)
            else {
                complete = false;
                break;
            };
            keys.push((t, plant_pelvis_sample(idle_t, sample)));
        }
        if complete && let Ok(curve) = UnevenSampleAutoCurve::new(keys) {
            edits.push((target, curve));
        }
    }
    if edits.is_empty() {
        bevy::log::info!("run translations already match the idle pose");
        planted.0 = true;
        return;
    }
    bevy::log::info!(
        "planted {} run translation curves onto the idle hips",
        edits.len()
    );
    let Some(mut run_clip) = assets.get_mut(&run_handle) else {
        return;
    };
    let property = animated_field!(Transform::translation);
    for (target, curve) in edits {
        let Some(curves) = run_clip.curves_for_target_mut(target) else {
            continue;
        };
        curves.retain(|curve| curve.0.evaluator_id() != property.evaluator_id());
        curves.push(VariableCurve::new(AnimatableCurve::new(
            animated_field!(Transform::translation),
            curve,
        )));
    }
    planted.0 = true;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::walker::heading_for;

    #[test]
    fn heading_keeps_each_clip_front_on_the_travel_direction() {
        let north = Vec3::Z;
        assert!(heading_for(north, WALK_CLIP_YAW).abs() < 1e-4);
        assert!(heading_for(north, RUN_CLIP_YAW).abs() < 1e-4);
        assert!(heading_for(north, IDLE_CLIP_YAW).abs() < 1e-4);
        // Screen-left travel is (−X, +Z) under this camera. Its heading is −π/4,
        // which is the travel yaw, so the run pose stays pointed along travel.
        let screen_left = Vec3::new(-1.0, 0.0, 1.0);
        let left_heading = heading_for(screen_left, RUN_CLIP_YAW);
        assert!((left_heading + std::f32::consts::FRAC_PI_4).abs() < 1e-4);
        let screen_right = Vec3::new(1.0, 0.0, -1.0);
        let right_heading = heading_for(screen_right, RUN_CLIP_YAW);
        assert!((right_heading - std::f32::consts::FRAC_PI_4 * 3.0).abs() < 1e-4);
        let east = heading_for(Vec3::X, WALK_CLIP_YAW);
        assert!((east - std::f32::consts::FRAC_PI_2).abs() < 1e-4);
    }

    #[test]
    fn stopping_a_run_does_not_slide_the_hips_backward() {
        // Root rest. Local +X becomes parent +Z, which is forward when the parent yaw is 0.
        let root = Quat::from_xyzw(-0.5, -0.5, -0.5, 0.5);
        assert!((root * Vec3::X - Vec3::Z).length() < 1e-4);
        let idle = Vec3::new(0.0, 0.0, 0.577);
        let start = Vec3::new(0.555, -0.032, 0.494);
        let later = Vec3::new(0.555, -0.032, 0.520);
        let offset = root * (start - idle);
        assert!(offset.z > 0.5);
        let planted_start = plant_pelvis_sample(idle, start);
        // No forward or sideways offset from the idle hips.
        assert!((root * (planted_start - idle)).with_y(0.0).length() < 1e-3);
        let planted_later = plant_pelvis_sample(idle, later);
        assert!((planted_later.z - later.z).abs() < 1e-4);
    }

    #[test]
    fn a_planted_run_keeps_its_feet_on_the_street() {
        // Local +Z is up (root rest). The run crouches 8 cm (model units) lower than idle; its
        // hips keep that height, or the whole body would float that far above the street.
        let root = Quat::from_xyzw(-0.5, -0.5, -0.5, 0.5);
        assert!((root * Vec3::Z - Vec3::Y).length() < 1e-4);
        let idle = Vec3::new(0.0, 0.0, 0.577);
        let start = Vec3::new(0.555, -0.032, 0.494);
        for sample in [start, Vec3::new(0.555, -0.032, 0.520)] {
            let planted = plant_pelvis_sample(idle, sample);
            assert!(((root * planted).y - (root * sample).y).abs() < 1e-5);
        }
    }

    #[test]
    fn the_gun_is_up_before_it_fires() {
        // The clip starts a frame after the click (drive_animation runs in the next Update).
        let one_frame = 1.0 / 30.0;
        assert!(one_frame + FIRE_BLEND < crate::combat::range::SHOT_AT);
    }

    #[test]
    fn a_second_shot_replays_the_same_fire_pose() {
        assert!(fire_pose_changed(None, 0, Pose::Pistol, 1));
        assert!(!fire_pose_changed(Some(Pose::Pistol), 1, Pose::Pistol, 1));
        assert!(fire_pose_changed(Some(Pose::Pistol), 1, Pose::Pistol, 2));
        assert!(fire_pose_changed(
            Some(Pose::Pistol),
            2,
            Pose::Gait(Gait::Idle),
            2
        ));
        assert!(!fire_pose_changed(
            Some(Pose::Gait(Gait::Idle)),
            1,
            Pose::Gait(Gait::Idle),
            2
        ));
    }
}
