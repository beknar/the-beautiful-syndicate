//! Clips for the walker's body: idle, walk, run, and the retargeted pistol and rifle shots.
//!
//! Idle, walk, and run leave the root bone on the bind rest, which maps local +Z to
//! world +Y. The run clip's pelvis sits forward of that root; planting its translation
//! on the idle hips keeps a stop from sliding backward.

use bevy::animation::{ActiveAnimation, AnimationTargetId, animated_field};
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

/// Fire clips authored for the Warrior3 armature. Absent until `fire.glb` loads.
#[derive(Resource, Default)]
pub(crate) struct FireClips {
    gltf: Option<Handle<Gltf>>,
    pub(crate) pistol: Option<Handle<AnimationClip>>,
    pub(crate) rifle: Option<Handle<AnimationClip>>,
    /// The rifle square to the target, for the upper body on the move. The pistol's
    /// isosceles stance is already square, so its one clip serves both.
    rifle_moving: Option<Handle<AnimationClip>>,
    settled: bool,
}

/// Mask groups. A node masks the groups whose bits it sets: the legs-only gait nodes mask
/// the upper body, the upper-body shot nodes mask the legs.
const LOWER_BODY: u32 = 0;
const UPPER_BODY: u32 = 1;
/// The bone that starts the upper body. It and everything under it (the rest of the spine,
/// both arms, the neck, and the head) belong to `UPPER_BODY`.
const UPPER_ROOT: &str = "spine_01";
/// Spine bones that share the torso's twist toward a target on the move, and their shares.
const TWIST_BONES: [(&str, f32); 3] = [("spine_01", 0.3), ("spine_02", 0.3), ("spine_03", 0.4)];

#[derive(Component)]
pub(crate) struct ClipNodes {
    idle: AnimationNodeIndex,
    walk: AnimationNodeIndex,
    run: AnimationNodeIndex,
    pistol: Option<AnimationNodeIndex>,
    rifle: Option<AnimationNodeIndex>,
    /// The gait clips with the upper body masked out.
    idle_legs: AnimationNodeIndex,
    walk_legs: AnimationNodeIndex,
    run_legs: AnimationNodeIndex,
    /// The shot clips with the legs masked out.
    pistol_upper: Option<AnimationNodeIndex>,
    rifle_upper: Option<AnimationNodeIndex>,
}

impl ClipNodes {
    /// The node that plays the same gait clip over the other body region, so a gait carries
    /// on at the same step when a shot on the move starts or ends.
    fn twin_of(&self, node: AnimationNodeIndex) -> Option<AnimationNodeIndex> {
        [
            (self.idle, self.idle_legs),
            (self.walk, self.walk_legs),
            (self.run, self.run_legs),
        ]
        .into_iter()
        .find_map(|(full, legs)| {
            if full == node {
                Some(legs)
            } else if legs == node {
                Some(full)
            } else {
                None
            }
        })
    }

    /// The nodes a pose plays, each with whether it loops.
    fn for_pose(&self, pose: Pose) -> Vec<(AnimationNodeIndex, bool)> {
        let gait = |gait| match gait {
            Gait::Idle => self.idle,
            Gait::Walk => self.walk,
            Gait::Run => self.run,
        };
        let shot = |weapon| match weapon {
            Weapon::Pistol => self.pistol,
            Weapon::Rifle => self.rifle,
        };
        let upper = |weapon| match weapon {
            Weapon::Pistol => self.pistol_upper,
            Weapon::Rifle => self.rifle_upper,
        };
        match pose {
            Pose::Gait(g) => vec![(gait(g), true)],
            Pose::Shot(weapon) => vec![(shot(weapon).unwrap_or(self.idle), false)],
            Pose::MovingShot(g, weapon) => {
                let legs = match g {
                    Gait::Idle => self.idle_legs,
                    Gait::Walk => self.walk_legs,
                    Gait::Run => self.run_legs,
                };
                match upper(weapon) {
                    Some(upper) => vec![(legs, true), (upper, false)],
                    None => vec![(gait(g), true)],
                }
            }
        }
    }
}

/// The spine bones that twist toward a target on the move, with their shares of the twist.
#[derive(Component)]
pub(crate) struct TwistBones(Vec<(Entity, f32)>);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pose {
    Gait(Gait),
    /// A shot standing still: one full-body clip.
    Shot(Weapon),
    /// A shot on the move: the legs keep the gait, the upper body plays the shot.
    MovingShot(Gait, Weapon),
}

/// Shot id last started on this avatar. A new id replays the shot clip.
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
        match name.to_ascii_lowercase().as_str() {
            "pistol_shot" => fire.pistol = Some(clip.clone()),
            "rifle_shot" => fire.rifle = Some(clip.clone()),
            "rifle_shot_move" => fire.rifle_moving = Some(clip.clone()),
            _ => {}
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
    bones: Query<(&Name, &AnimationTargetId)>,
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
            let mut graph = AnimationGraph::new();
            let root = graph.root;
            // Every bone joins the lower body except the upper root and what hangs from it.
            let upper_root = children.iter_descendants(entity).find(|bone| {
                bones
                    .get(*bone)
                    .is_ok_and(|(name, _)| name.as_str() == UPPER_ROOT)
            });
            let upper: Vec<Entity> = upper_root
                .into_iter()
                .flat_map(|bone| std::iter::once(bone).chain(children.iter_descendants(bone)))
                .collect();
            for bone in std::iter::once(entity).chain(children.iter_descendants(entity)) {
                if let Ok((_, target)) = bones.get(bone) {
                    let group = if upper.contains(&bone) {
                        UPPER_BODY
                    } else {
                        LOWER_BODY
                    };
                    graph.add_target_to_mask_group(*target, group);
                }
            }
            let twist = TWIST_BONES
                .iter()
                .filter_map(|(name, share)| {
                    upper
                        .iter()
                        .find(|bone| bones.get(**bone).is_ok_and(|(n, _)| n.as_str() == *name))
                        .map(|bone| (*bone, *share))
                })
                .collect();
            let full = |graph: &mut AnimationGraph, clip: &Handle<AnimationClip>| {
                graph.add_clip(clip.clone(), 1.0, root)
            };
            let legs = |graph: &mut AnimationGraph, clip: &Handle<AnimationClip>| {
                graph.add_clip_with_mask(clip.clone(), 1 << UPPER_BODY, 1.0, root)
            };
            let upper_only = |graph: &mut AnimationGraph, clip: &Handle<AnimationClip>| {
                graph.add_clip_with_mask(clip.clone(), 1 << LOWER_BODY, 1.0, root)
            };
            let nodes = ClipNodes {
                idle: full(&mut graph, &set.idle),
                walk: full(&mut graph, &set.walk),
                run: full(&mut graph, &set.run),
                pistol: fire.pistol.as_ref().map(|clip| full(&mut graph, clip)),
                rifle: fire.rifle.as_ref().map(|clip| full(&mut graph, clip)),
                idle_legs: legs(&mut graph, &set.idle),
                walk_legs: legs(&mut graph, &set.walk),
                run_legs: legs(&mut graph, &set.run),
                pistol_upper: fire
                    .pistol
                    .as_ref()
                    .map(|clip| upper_only(&mut graph, clip)),
                rifle_upper: fire
                    .rifle_moving
                    .as_ref()
                    .map(|clip| upper_only(&mut graph, clip)),
            };
            commands.entity(entity).insert((
                AnimationGraphHandle(graphs.add(graph)),
                nodes,
                TwistBones(twist),
                ShownShot(0),
            ));
        }
    }
}

pub(crate) fn drive_animation(
    time: Res<Time>,
    walker: Query<&Walker>,
    mut anims: Query<(&ClipNodes, &mut ShownShot, &mut AnimationPlayer)>,
) {
    let Ok(walker) = walker.single() else {
        return;
    };
    let dt = time.delta_secs();
    for (nodes, mut shown_shot, mut player) in &mut anims {
        let pose = pose_for(
            walker.fire_left,
            walker.gait,
            walker.weapon,
            walker.moving_shot,
        );
        let wanted = nodes.for_pose(pose);
        let new_shot = shown_shot.0 != walker.shot && !matches!(pose, Pose::Gait(_));
        if new_shot {
            shown_shot.0 = walker.shot;
        }
        for &(node, looping) in &wanted {
            if !player.is_playing_animation(node) {
                // A gait picks up its twin's step, so the legs do not skip.
                let step = nodes
                    .twin_of(node)
                    .and_then(|twin| player.animation(twin))
                    .map(ActiveAnimation::seek_time);
                let started = player.play(node);
                started.set_weight(0.0);
                if looping {
                    started.repeat();
                }
                if let Some(step) = step {
                    started.seek_to(step);
                }
            } else if new_shot
                && !looping
                && let Some(active) = player.animation_mut(node)
            {
                active.replay();
            }
        }
        let blend = if matches!(pose, Pose::Gait(_)) {
            GAIT_BLEND
        } else {
            FIRE_BLEND
        };
        // Backing away plays the walk and run in reverse; they loop, so the step wraps.
        let gait_speed = if walker.backward { -1.0 } else { 1.0 };
        let gaits = [nodes.walk, nodes.run, nodes.walk_legs, nodes.run_legs];
        let mut finished = Vec::new();
        for (node, active) in player.playing_animations_mut() {
            if gaits.contains(node) {
                active.set_speed(gait_speed);
            }
            let target = if wanted.iter().any(|(want, _)| want == node) {
                1.0
            } else {
                0.0
            };
            let weight = step_weight(active.weight(), target, dt, blend);
            active.set_weight(weight);
            if target == 0.0 && weight == 0.0 {
                finished.push(*node);
            }
        }
        for node in finished {
            player.stop(node);
        }
    }
}

const GAIT_BLEND: f32 = 0.12;
/// The blend into a shot clip. It must finish, a frame after the click, well inside the
/// clip's steady aim, so the gun is fully up and still when it fires at `SHOT_AT`.
const FIRE_BLEND: f32 = 0.06;

/// What the body plays: a gait; a shot standing; or, when the walker kept moving to shoot, a
/// shot over the gait's legs. A moving shot stays layered if she stops before it ends, or the
/// full-body clip would restart the kick and drop the torso's turn toward the stand.
fn pose_for(fire_left: f32, gait: Gait, weapon: Weapon, moving_shot: bool) -> Pose {
    if fire_left <= 0.0 {
        return Pose::Gait(gait);
    }
    if moving_shot {
        Pose::MovingShot(gait, weapon)
    } else {
        Pose::Shot(weapon)
    }
}

/// Moves a clip weight toward its target, all the way over `blend` seconds.
fn step_weight(current: f32, target: f32, dt: f32, blend: f32) -> f32 {
    let step = if blend > 0.0 { dt / blend } else { 1.0 };
    if current < target {
        (current + step).min(target)
    } else {
        (current - step).max(target)
    }
}

/// Twists the torso toward the target on a shot on the move, after the clips have posed it
/// and before transforms propagate. The twist is about world up, shared down the spine, and
/// scaled by the upper-body shot's weight so it eases in and out with the shot.
pub(crate) fn twist_torso(
    walker: Query<&Walker>,
    players: Query<(&ClipNodes, &TwistBones, &AnimationPlayer)>,
    mut bones: Query<(&mut Transform, &ChildOf)>,
    globals: Query<&GlobalTransform>,
) {
    let Ok(walker) = walker.single() else {
        return;
    };
    for (nodes, twist, player) in &players {
        let shot_weight = [nodes.pistol_upper, nodes.rifle_upper]
            .into_iter()
            .flatten()
            .filter_map(|node| player.animation(node))
            .map(ActiveAnimation::weight)
            .fold(0.0, f32::max);
        let angle = walker.twist * shot_weight;
        if angle.abs() < 1e-4 {
            continue;
        }
        for &(bone, share) in &twist.0 {
            let Ok((mut transform, parent)) = bones.get_mut(bone) else {
                continue;
            };
            // World up in the parent's frame. Last frame's parent rotation is close enough:
            // the twist is about world up, which turning the parent about up leaves alone.
            let Ok(parent) = globals.get(parent.parent()) else {
                continue;
            };
            let up = parent.rotation().inverse() * Vec3::Y;
            transform.rotation = Quat::from_axis_angle(up, angle * share) * transform.rotation;
        }
    }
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
    fn a_shot_on_the_move_keeps_the_legs_walking() {
        use Weapon::{Pistol, Rifle};
        assert_eq!(
            pose_for(0.0, Gait::Walk, Rifle, true),
            Pose::Gait(Gait::Walk)
        );
        assert_eq!(
            pose_for(0.3, Gait::Run, Rifle, true),
            Pose::MovingShot(Gait::Run, Rifle)
        );
        // She stopped partway through a shot on the move: still the layered shot, idle legs.
        assert_eq!(
            pose_for(0.3, Gait::Idle, Pistol, true),
            Pose::MovingShot(Gait::Idle, Pistol)
        );
        // Standing, or a shot that stopped her to turn, plays the full-body shot.
        assert_eq!(pose_for(0.3, Gait::Idle, Pistol, false), Pose::Shot(Pistol));
        assert_eq!(pose_for(0.3, Gait::Walk, Pistol, false), Pose::Shot(Pistol));
    }

    #[test]
    fn clip_weights_blend_over_the_blend_time() {
        let mut weight = 0.0;
        for _ in 0..3 {
            weight = step_weight(weight, 1.0, 0.02, FIRE_BLEND);
        }
        assert!((weight - 1.0).abs() < 1e-5);
        assert!((step_weight(1.0, 0.0, 0.06, GAIT_BLEND) - 0.5).abs() < 1e-5);
        assert_eq!(step_weight(0.2, 0.0, 1.0, GAIT_BLEND), 0.0);
    }

    #[test]
    fn the_masks_split_the_body_at_the_spine() {
        // Legs-only gait nodes mask the upper body; upper-body shot nodes mask the legs, so no
        // bone is driven by both in a shot on the move.
        let legs_mask: u64 = 1 << UPPER_BODY;
        let upper_mask: u64 = 1 << LOWER_BODY;
        assert_eq!(legs_mask & upper_mask, 0);
        assert_eq!(legs_mask | upper_mask, 0b11);
        assert_eq!(TWIST_BONES[0].0, UPPER_ROOT);
        let shares: f32 = TWIST_BONES.iter().map(|(_, share)| share).sum();
        assert!((shares - 1.0).abs() < 1e-5);
    }
}
