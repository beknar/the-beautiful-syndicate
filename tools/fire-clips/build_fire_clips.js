// Builds assets/third-party/combat/fire.glb: the Warrior3 armature with no mesh, plus
//   pistol_shot, rifle_shot  authored here: a two-arm IK aim with one recoil kick,
//                            ending on the aim so the one-shot clip holds it;
//   rifle_shot_move          rifle_shot square to the target, for the upper body while
//                            the legs walk or run (the game masks its hips and legs);
//   knife_stab_1..3          MartialArtist3's Stab1..3 (CC BY 4.0), retargeted.
//
// Retargeting copies each bone's turn from its own rest pose in world space, not its
// local rotation. MartialArtist3 rests with her arms down and Warrior3 in a T pose, so
// copying local rotations (what the first fire.glb did) points the arms 50-90 degrees off.
//
// usage: node tools/fire-clips/build_fire_clips.js [assets dir]
const fs = require('fs');
const path = require('path');
const g = require('./glb.js');

const ASSETS = path.resolve(process.argv[2] || path.join(__dirname, '..', '..', 'assets'));
const WARRIOR = path.join(ASSETS, 'third-party', 'warrior', 'warrior-play.glb');
const STABS = path.join(ASSETS, 'third-party', 'reference', 'MartialArtist3.glb');
const OUT = path.join(ASSETS, 'third-party', 'combat', 'fire.glb');
const FPS = 30;

// ---- math ---------------------------------------------------------------------------
const { qmul, qinv, qrot, qnorm, qslerp, vadd, vsub, vmul, vnorm, vdot } = g;
const vlen = (a) => Math.hypot(...a);
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const axisAngle = (axis, deg) => {
  const h = (deg * Math.PI) / 360, s = Math.sin(h), n = vnorm(axis);
  return [n[0] * s, n[1] * s, n[2] * s, Math.cos(h)];
};
function fromTo(u, v) {
  u = vnorm(u); v = vnorm(v);
  const d = vdot(u, v);
  if (d < -0.999999) {
    const ortho = Math.abs(u[0]) < 0.9 ? cross(u, [1, 0, 0]) : cross(u, [0, 1, 0]);
    return axisAngle(ortho, 180);
  }
  const c = cross(u, v);
  return qnorm([c[0], c[1], c[2], 1 + d]);
}
/// Rotation whose local +Y lands on `y` and local +Z as near `z` as y allows.
function basis(y, z) {
  y = vnorm(y);
  const x = vnorm(cross(y, z));
  z = cross(x, y);
  // Matrix with columns x, y, z to a quaternion.
  const [m00, m10, m20] = x, [m01, m11, m21] = y, [m02, m12, m22] = z;
  const tr = m00 + m11 + m22;
  let q;
  if (tr > 0) { const s = Math.sqrt(tr + 1) * 2; q = [(m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, s / 4]; }
  else if (m00 > m11 && m00 > m22) { const s = Math.sqrt(1 + m00 - m11 - m22) * 2; q = [s / 4, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s]; }
  else if (m11 > m22) { const s = Math.sqrt(1 + m11 - m00 - m22) * 2; q = [(m01 + m10) / s, s / 4, (m12 + m21) / s, (m02 - m20) / s]; }
  else { const s = Math.sqrt(1 + m22 - m00 - m11) * 2; q = [(m02 + m20) / s, (m12 + m21) / s, s / 4, (m10 - m01) / s]; }
  return qnorm(q);
}
const smooth = (t) => t * t * (3 - 2 * t);

// ---- the Warrior armature -------------------------------------------------------------
const warrior = g.readGlb(WARRIOR);
const skel = g.skeleton(warrior);
const id = (name) => {
  const n = skel.byName.get(name);
  if (!n) throw new Error(`Warrior3 has no bone ${name}`);
  return n.index;
};
const order = []; // parents before children
{
  const seen = new Set();
  const visit = (i) => { if (seen.has(i)) return; const p = skel.nodes[i].parent; if (p >= 0) visit(p); seen.add(i); order.push(i); };
  skel.nodes.forEach((_, i) => visit(i));
}
const clone = (pose) => pose.map((l) => ({ t: [...l.t], r: [...l.r], s: [...l.s] }));
function setWorldRot(pose, i, q) {
  const p = skel.nodes[i].parent;
  const parent = p < 0 ? [0, 0, 0, 1] : g.world(skel, pose)[p].r;
  pose[i].r = qnorm(qmul(qinv(parent), q));
}
const restWorld = g.world(skel, g.pose(skel, null, 0));
const idle = g.clips(warrior).find((c) => c.name.startsWith('idle'));
if (!idle) throw new Error('warrior-play.glb has no idle clip');
const BASE = g.pose(skel, idle, 0);

// ---- two-bone IK ------------------------------------------------------------------------
const restLocal = (i) => g.pose(skel, null, 0)[i].r;
const armLength = (side) => {
  const p = (n) => restWorld[id(`${n}_${side}`)].p;
  return vlen(vsub(p('lowerarm'), p('upperarm'))) + vlen(vsub(p('hand'), p('lowerarm')));
};

/// Places upper arm, forearm and hand so the wrist sits on `target` with the elbow toward
/// `pole`, then turns the hand to `hand` (world).
///
/// The arm swings from its T-pose rest, not from the idle, so the upper arm does not roll:
/// swung forward, the elbow pit faces in, as on a straight shooting arm. The wrist's roll is
/// shared down the forearm (elbow 30%, the forearm twist bone 65%, the hand the rest) so the
/// skin does not wring at the elbow or the wrist.
function reach(pose, side, target, pole, hand) {
  const up = id(`upperarm_${side}`), low = id(`lowerarm_${side}`), wr = id(`hand_${side}`);
  const upTwist = id(`upperarm_twist_01_${side}`), lowTwist = id(`lowerarm_twist_01_${side}`);
  for (const i of [up, low, wr, upTwist, lowTwist]) pose[i].r = restLocal(i);
  let w = g.world(skel, pose);
  const S = w[up].p;
  const a = vlen(vsub(w[low].p, S)), b = vlen(vsub(w[wr].p, w[low].p));
  const d = vsub(target, S);
  const dist = Math.min(Math.max(vlen(d), Math.abs(a - b) + 1e-4), (a + b) * 0.999);
  const dh = vnorm(d);
  const cosA = (a * a + dist * dist - b * b) / (2 * a * dist);
  const sinA = Math.sqrt(Math.max(0, 1 - cosA * cosA));
  const toPole = vsub(pole, S);
  const perp = vnorm(vsub(toPole, vmul(dh, vdot(toPole, dh))));
  const E = vadd(S, vadd(vmul(dh, a * cosA), vmul(perp, a * sinA)));
  const T = vadd(S, vmul(dh, dist));

  setWorldRot(pose, up, qmul(fromTo(vsub(w[low].p, S), vsub(E, S)), w[up].r));
  w = g.world(skel, pose);
  setWorldRot(pose, low, qmul(fromTo(vsub(w[wr].p, w[low].p), vsub(T, E)), w[low].r));
  w = g.world(skel, pose);

  const axis = vnorm(vsub(w[wr].p, w[low].p));
  const rel = qmul(hand, qinv(w[wr].r));
  const proj = vdot([rel[0], rel[1], rel[2]], axis);
  const twist = qnorm([axis[0] * proj, axis[1] * proj, axis[2] * proj, rel[3]]);
  setWorldRot(pose, low, qmul(qslerp([0, 0, 0, 1], twist, 0.3), w[low].r));
  w = g.world(skel, pose);
  setWorldRot(pose, lowTwist, qmul(qslerp([0, 0, 0, 1], twist, 0.35), w[lowTwist].r));
  setWorldRot(pose, wr, hand);
  return vlen(d) / (a + b); // over 1: the target was out of reach and the wrist stops short

}

/// Curls each finger toward the palm, by the degrees given for its three joints.
/// Each finger bends about its own knuckle line (its first segment across the palm's
/// normal), so the fingers stay side by side instead of folding into one another.
function curl(pose, side, angles) {
  for (const [f, joints] of Object.entries(angles)) {
    let w = g.world(skel, pose);
    const palm = qrot(w[id(`hand_${side}`)].r, [0, 0, -1]); // the back of either hand is its +Z
    const first = id(`${f}_01_${side}`), second = id(`${f}_02_${side}`);
    const knuckle = vnorm(cross(vsub(w[second].p, w[first].p), palm));
    joints.forEach((deg, k) => {
      const i = id(`${f}_0${k + 1}_${side}`);
      w = g.world(skel, pose);
      setWorldRot(pose, i, qmul(axisAngle(knuckle, deg), w[i].r));
    });
  }
}

/// Turns a bone about a world axis, on top of its current pose.
function turn(pose, name, axis, deg) {
  const i = id(name);
  setWorldRot(pose, i, qmul(axisAngle(axis, deg), g.world(skel, pose)[i].r));
}

// ---- the authored gun clips --------------------------------------------------------------
// Character space: +Z is her front, +Y up, her right is -X. Units are the armature's
// (Warrior3 stands 1 unit tall; the game scales her to 1.8 m). A turn about +X leans forward.
// The game scales Warrior3 (0.9995 units tall) to 1.8 m; a gun mesh is in metres.
const CHARACTER_SCALE = 1.8 / 0.9995;
// Each shot clip opens with a steady aim: the game blends into the clip over that time, fires
// at its end (SHOT_AT in src/combat/range.rs), and only then does the kick play.
const READY = 0.12;
const kickCurve = (gun, t) => {
  const s = t - READY;
  if (s <= 0) return 0;
  return s < gun.kickAt
    ? smooth(s / gun.kickAt)
    : 1 - smooth(Math.min(1, (s - gun.kickAt) / (gun.duration - gun.kickAt)));
};

// Isosceles stance and the thumbs-forward grip: both arms straight and locked, torso square
// and leaning from the hips, head tipped toward the sights. The support hand's heel fills the
// left side of the grip, angled about 45 degrees down, its fingers wrapped over the strong
// hand's and its thumb along the frame toward the target, under the strong thumb.
// The pistol in the strong hand, in hand_r's frame (fingers +Y, thumb side -X, back of the
// hand +Z; armature units). Measured from pistol.glb at this scale: the slide is the top
// 0.035, the grip runs 0.054 down from the frame and 0.033 front to back, the backstrap at
// mesh z -0.028. The web of the hand sits on the backstrap, the slide just above the hand,
// the bore 12 degrees above the knuckles (the grip angle), the gun's left flank against the
// palm. src/combat/range.rs `gun_grip` must match: the build prints it.
const PISTOL_GRIP = (() => {
  const a = (12 * Math.PI) / 180, c = Math.cos(a), s = Math.sin(a);
  // Columns: where gun X (its left), gun Y (up) and gun Z (the bore) point in the hand.
  const cols = [[0, 0, -1], [-c, -s, 0], [-s, c, 0]];
  return { cols, rot: basis(cols[1], cols[2]), offset: [-0.025, 0.065, -0.022], scale: 1.5 };
})();

// Isosceles stance and the thumbs-forward grip: both arms straight and locked, torso square
// and leaning from the hips, head tipped toward the sights. The support hand's heel fills the
// left side of the grip, angled about 45 degrees down, its fingers wrapped over the strong
// hand's and its thumb along the frame toward the target, under the strong thumb.
const PISTOL = {
  duration: 0.33, kickAt: 0.04,
  rise: 0.04, // wrists above the shoulders: the sights come up toward the eyes
  extend: 0.99, // of full reach: locked, a hair short of the IK's limit
  // Support hand, in the gun's frame (X its left, Y up, Z the bore): fingers forward and in
  // round the front strap, the hand canted 45 degrees so its back faces down and out to the
  // left and its palm presses the left panel from below; the wrist sits under the strong wrist.
  leftHand: basis([-0.45, 0.15, 0.88], [0.7, -0.7, 0]),
  leftPalm: [0, 0.05, -0.016], // the heel of the support palm, in hand_l's frame
  leftPanel: [0.02, -0.012, -0.03], // where it rests: the grip's left panel, in the gun's frame
  strong: { index: [8, 32, 14], middle: [72, 85, 38], ring: [74, 85, 38], pinky: [76, 85, 38] },
  support: { index: [50, 58, 28], middle: [52, 60, 30], ring: [54, 60, 30], pinky: [56, 60, 30] },
  thumbs: [0, -0.08, 1], // both thumbs along the frame at the target, in the gun's frame
  lean: 7, headTip: 10,
  kick: { lift: 0.01, back: 0.006, pitch: 11 },
};

/// Lays a thumb along a world direction from its base joint.
function pointThumb(pose, side, dir) {
  const a = id(`thumb_01_${side}`), b = id(`thumb_03_${side}`);
  const w = g.world(skel, pose);
  setWorldRot(pose, a, qmul(fromTo(vsub(w[b].p, w[a].p), dir), w[a].r));
}

function pistolFrame(t) {
  const P = PISTOL, G = PISTOL_GRIP, k = kickCurve(P, t);
  const pose = clone(BASE);
  turn(pose, 'spine_01', [1, 0, 0], P.lean * 0.5);
  turn(pose, 'spine_02', [1, 0, 0], P.lean * 0.5 - 1.5 * k); // the chest gives a little to the kick
  turn(pose, 'neck_01', [1, 0, 0], P.headTip * 0.4);
  turn(pose, 'head', [1, 0, 0], P.headTip * 0.6);
  const w = g.world(skel, pose);
  const S = w[id('upperarm_r')].p, SL = w[id('upperarm_l')].p;
  const L = armLength('r') * P.extend, LL = armLength('l');
  const gunRot = axisAngle([-1, 0, 0], P.kick.pitch * k); // the muzzle flips up about the wrist
  const rightHand = qmul(gunRot, qinv(G.rot));
  const leftHand = qmul(gunRot, P.leftHand);
  const place = (wristX, kick) => {
    const dx = wristX - S[0], dy = P.rise;
    const aim = [wristX, S[1] + dy, S[2] + Math.sqrt(L * L - dx * dx - dy * dy)];
    const right = vadd(aim, [0, P.kick.lift * kick, -P.kick.back * kick]);
    const gunPos = vadd(right, qrot(rightHand, G.offset));
    const left = vsub(vadd(gunPos, qrot(gunRot, P.leftPanel)), qrot(leftHand, P.leftPalm));
    return { right, left };
  };
  // Both arms locked: slide the gun across until the support arm, too, is at `extend`.
  let lo = S[0], hi = SL[0];
  for (let i = 0; i < 40; i++) {
    const mid = (lo + hi) / 2;
    if (vlen(vsub(place(mid, 0).left, SL)) > LL * P.extend) lo = mid; else hi = mid;
  }
  const { right, left } = place((lo + hi) / 2, k);
  const rightPole = vadd(S, [-0.1, -0.2, 0]), leftPole = vadd(SL, [0.1, -0.2, 0]);
  const reachR = reach(pose, 'r', right, rightPole, rightHand);
  const reachL = reach(pose, 'l', left, leftPole, leftHand);
  curl(pose, 'r', P.strong);
  curl(pose, 'l', P.support);
  pointThumb(pose, 'r', qrot(gunRot, P.thumbs));
  pointThumb(pose, 'l', qrot(gunRot, P.thumbs));
  if (t === 0) {
    console.log(`pistol: right arm at ${(reachR * 100).toFixed(1)}% of reach, left at ${(reachL * 100).toFixed(1)}%, wrist x ${((lo + hi) / 2).toFixed(3)}`);
    const f = (v) => v.map((x) => +x.toFixed(4)).join(', ');
    console.log(`pistol gun_grip: translation (${f(G.offset)}), columns (${G.cols.map(f).join(') (')}), scale ${G.scale} / CHARACTER_SCALE`);
  }
  return pose;
}

// The web of the strong hand, in hand_r's frame: where the pistol's backstrap top sits.
const WEB = vadd(PISTOL_GRIP.offset, qrot(PISTOL_GRIP.rot, vmul([0, -0.005, -0.033], PISTOL_GRIP.scale / CHARACTER_SCALE)));

// The rifle in the strong hand, in hand_r's frame. Measured from rifle.glb (metres): the muzzle
// is mesh -X at x -0.655 and the butt at x +0.26; mesh +Y is up (bore y 0.10, top rail 0.14);
// it is 0.08 wide along mesh Z. In the centre plane, the lower receiver's underside is at
// y 0.045; the pistol grip hangs from it to y -0.065, raked back 21 degrees: its front edge runs
// from x -0.05 at the top to -0.035 at y 0, its back edge from x 0.0 to +0.02. The trigger blade
// hangs from the receiver at x -0.07, its curve between y 0.018 and 0.035, inside a guard whose
// floor is at y 0.01. Her hand is long (14 cm wrist to knuckles), so it is placed by its index
// knuckle: beside the top front of the grip, on its right side, the knuckle line down the grip
// and the palm on the right panel; the fingers wrap the front strap, the index finger reaches
// the trigger.
const RIFLE_MESH = {
  indexKnuckle: [-0.036, 0.041, -0.022],
  trigger: [-0.069, 0.026, 0],
  handTilt: 2, // the bore above the knuckles' line through the hand
  // The grip's centre line at height y (metres), and the half-width of the grip.
  gripCentre: (y) => -0.0075 - y * 0.37,
  gripHalfWidth: 0.014,
};
const RIFLE_GRIP = (() => {
  // The hand lies flatter than the grip's rake (the index finger runs out along the frame to the
  // trigger), so the lower fingers wrap further round the raked grip.
  const a = (RIFLE_MESH.handTilt * Math.PI) / 180, c = Math.cos(a), s = Math.sin(a);
  const tilted = basis([-c, -s, 0], [0, 0, -1]); // mesh Y up on the thumb side, mesh Z to the palm
  const scale = 1;
  const hand = restWorld[id('hand_r')];
  const local = (n) => qrot(qinv(hand.r), vsub(restWorld[id(n)].p, hand.p)); // hand-local, at rest
  const knuckle = local('index_01_r');
  // Her knuckle line slants across the back of the hand (the pinky's sits nearer its back), so
  // roll the hand about its length until that line runs straight down the grip, the palm flat
  // on the panel.
  const line = vsub(local('pinky_01_r'), knuckle);
  const roll = axisAngle([0, 1, 0], (Math.atan2(line[2], line[0]) * 180) / Math.PI);
  const rot = qmul(qinv(roll), tilted);
  // Columns: where mesh X (toward the butt), Y (up) and Z (its left) point in the hand.
  const cols = [[1, 0, 0], [0, 1, 0], [0, 0, 1]].map((v) => qrot(rot, v));
  const onMesh = vmul(RIFLE_MESH.indexKnuckle, scale / CHARACTER_SCALE);
  return { cols, rot, scale, offset: vsub(knuckle, qrot(rot, onMesh)) };
})();

/// The tip of a finger, or the pad just behind it, in world space.
function fingerTip(pose, side, f, back = 0) {
  const w = g.world(skel, pose);
  const a = id(`${f}_02_${side}`), b = id(`${f}_03_${side}`);
  // The last bone's line: from 02 to 03 at rest, carried by 03's turn from rest.
  const restDir = vnorm(vsub(restWorld[b].p, restWorld[a].p));
  const dir = qrot(qmul(w[b].r, qinv(restWorld[b].r)), restDir);
  return vadd(w[b].p, vmul(dir, 0.016 - back));
}

/// Curls one finger by the joint angles that score lowest; `shapes` lists the candidates.
function fitFinger(pose, side, f, shapes, score) {
  let best = null, bestScore = Infinity;
  for (const joints of shapes) {
    const trial = clone(pose);
    curl(trial, side, { [f]: joints });
    const sc = score(trial);
    if (sc < bestScore) { bestScore = sc; best = joints; }
  }
  curl(pose, side, { [f]: best });
  return best;
}

// Standing rifle position (hunter-ed.com's standing position, and the reference picture): feet
// shoulder-width and turned away from the target, the body bladed so the support side leads;
// the butt in the strong shoulder's pocket, the head turned back to the target and laid over
// onto the stock; the strong hand on the pistol grip, index finger on the trigger, its elbow
// down; the support arm under the rifle, its forend resting in the support palm, that elbow
// down toward the ribs.
const RIFLE = {
  duration: 0.23, kickAt: 0.03,
  blade: 45, // degrees the body turns away (support side toward the target): hips 30, chest 15
  headTurn: 45, headTip: 24, headLay: 16, // back to the target, down to the sights, onto the stock
  butt: [0.26, 0.05, 0], // the butt's point in the shoulder pocket (mesh metres): its middle
  pocketDrop: 0.012, // the pocket below the shoulder joint: the stock sits low on the shoulder
  forend: [-0.45, -0.22], // where the support palm can sit along the handguard (mesh x, metres)
  forendUnder: 0.059, // the handguard's underside (mesh y, metres)
  supportReach: 0.9, // of full reach: the support elbow bent, the forearm under the rifle
  // Support hand, in the rifle's frame at rest (X her left, Y up, Z the bore): palm up under the
  // forend, fingers forward and round its right side, thumb along its left.
  leftHand: basis([-0.55, 0.2, 0.8], [0, -1, 0]),
  leftPalm: [0, 0.045, -0.018], // the middle of the support palm's skin, in hand_l's frame
  support: { index: [42, 58, 30], middle: [46, 62, 32], ring: [48, 62, 32], pinky: [52, 62, 32] },
  thumb: [0, 0, 1],
  kick: { back: 0.012, pitch: 4 },
};

// The rifle on the move: the game leaves the hips to the walk or run, so the bladed stance
// (two thirds of it in the hips) would swing the rifle off the target. Square to the target
// instead, the head straight down the sights.
const RIFLE_MOVING = { ...RIFLE, blade: 0, headTurn: 0 };

function rifleFrame(t, R = RIFLE) {
  const G = RIFLE_GRIP, k = kickCurve(R, t);
  const pose = clone(BASE);
  const Y = [0, 1, 0];
  // Turning away to the right (support side forward) is a negative turn about +Y.
  turn(pose, 'pelvis', Y, -R.blade * (2 / 3));
  turn(pose, 'spine_02', Y, -R.blade / 3);
  turn(pose, 'spine_03', [-1, 0, 0], 1.5 * k); // the chest rocks back with the kick
  turn(pose, 'neck_01', Y, R.headTurn * 0.4);
  turn(pose, 'head', Y, R.headTurn * 0.6);
  turn(pose, 'head', [1, 0, 0], R.headTip);
  turn(pose, 'head', [0, 0, 1], R.headLay); // lays her right cheek toward the stock
  let w = g.world(skel, pose);

  // The shoulder pocket: in from the shoulder joint, on the front of the chest.
  const chest = qmul(w[id('spine_03')].r, qinv(restWorld[id('spine_03')].r)); // its turn from rest
  const inward = qrot(chest, [1, 0, 0]), front = qrot(chest, [0, 0, 1]);
  const S = w[id('upperarm_r')].p, SL = w[id('upperarm_l')].p;
  const pocket = vadd(vadd(S, vmul(inward, 0.02)), vadd(vmul(front, 0.035), [0, -R.pocketDrop, 0]));

  // The rifle: level along +Z with its butt in the pocket; the kick drives it back into the
  // shoulder and lifts the muzzle about the butt.
  const u = 1 / CHARACTER_SCALE; // metres to armature units
  const level = basis([0, 1, 0], [1, 0, 0]); // mesh Y up, mesh Z to her left, mesh -X forward
  const rot = qmul(axisAngle([-1, 0, 0], R.kick.pitch * k), level);
  const buttAt = vadd(pocket, [0, 0, -R.kick.back * k]);
  const origin = vsub(buttAt, qrot(rot, vmul(R.butt, u)));
  const at = (p) => vadd(origin, qrot(rot, vmul(p, u)));

  const rightHand = qmul(rot, qinv(G.rot));
  const right = vsub(origin, qrot(rightHand, G.offset));
  const leftHand = qmul(qmul(rot, qinv(level)), R.leftHand);
  const leftAt = (x) => vsub(at([x, R.forendUnder, 0]), qrot(leftHand, R.leftPalm));
  // Slide the support palm along the handguard to where her arm is bent as wanted.
  const LL = armLength('l') * R.supportReach;
  let lo = R.forend[1], hi = R.forend[0];
  for (let i = 0; i < 40; i++) {
    const mid = (lo + hi) / 2;
    if (vlen(vsub(leftAt(mid), SL)) < LL) lo = mid; else hi = mid;
  }
  const forendX = (lo + hi) / 2;
  const left = leftAt(forendX);

  const rightPole = vadd(S, [-0.05, -0.3, 0.02]); // the strong elbow down
  const leftPole = vadd(SL, [-0.03, -0.3, 0.05]); // the support elbow down, under the rifle
  const reachR = reach(pose, 'r', right, rightPole, rightHand);
  const reachL = reach(pose, 'l', left, leftPole, leftHand);

  // Fit the strong fingers to the rifle: the index finger's pad onto the trigger, the others
  // closed round the grip, their tips on its far (left) side. The hand holds the rifle the same
  // way in every frame, so the fit from the first frame serves them all.
  const M = RIFLE_MESH;
  const toMesh = (p) => vmul(qrot(qinv(rot), vsub(p, origin)), 1 / u);
  if (!R.fitted) {
    const triggerAt = at(M.trigger);
    const indexShapes = [];
    for (let a = -10; a <= 40; a += 5) for (let b = 0; b <= 100; b += 5) for (let c = 0; c <= 70; c += 5) indexShapes.push([a, b, c]);
    const wrapShapes = [];
    for (let a = -10; a <= 70; a += 5) for (let b = 0; b <= 100; b += 5) wrapShapes.push([a, b, b * 0.45]);
    const trial = clone(pose);
    R.fitted = { index: fitFinger(trial, 'r', 'index', indexShapes, (p) => vlen(vsub(fingerTip(p, 'r', 'index', 0.008), triggerAt))) };
    for (const f of ['middle', 'ring', 'pinky']) {
      R.fitted[f] = fitFinger(trial, 'r', f, wrapShapes, (p) => {
        const tip = toMesh(fingerTip(p, 'r', f));
        // On the grip's left face, level with where the tip ended, toward its middle front-to-back.
        const want = [M.gripCentre(tip[1]), tip[1], M.gripHalfWidth + 0.004];
        return vlen(vsub(tip, want));
      });
    }
  }
  curl(pose, 'r', R.fitted);
  const { index, ...wraps } = R.fitted;
  curl(pose, 'l', R.support);
  pointThumb(pose, 'l', qrot(rot, qrot(qinv(level), R.thumb)));
  if (t === 0 && R === RIFLE) {
    console.log(`rifle: right arm at ${(reachR * 100).toFixed(1)}% of reach, left at ${(reachL * 100).toFixed(1)}%, support palm at mesh x ${forendX.toFixed(3)} m`);
    const pad = toMesh(fingerTip(pose, 'r', 'index', 0.008)).map((v) => v.toFixed(3));
    const wp = g.world(skel, pose);
    const onRifle = (n) => toMesh(wp[id(n)].p).map((v) => v.toFixed(3)).join(',');
    console.log(`rifle hand on the mesh: wrist ${onRifle('hand_r')}, index ${['index_01_r', 'index_02_r', 'index_03_r'].map(onRifle).join(' > ')}, pinky_01 ${onRifle('pinky_01_r')}`);
    console.log(`rifle fingers: index ${index} (pad at mesh ${pad}, trigger ${M.trigger}); ${Object.entries(wraps).map(([f, j]) => `${f} ${j}`).join('; ')}`);
    const f = (v) => v.map((x) => +x.toFixed(4)).join(', ');
    console.log(`rifle gun_grip: translation (${f(G.offset)}), columns (${G.cols.map(f).join(') (')}), scale ${G.scale} / CHARACTER_SCALE`);
  }
  return pose;
}

function bake(name, duration, frameAt) {
  const n = Math.max(2, Math.round(duration * FPS) + 1);
  const times = [], frames = [];
  for (let i = 0; i < n; i++) { const t = (duration * i) / (n - 1); times.push(t); frames.push(frameAt(t)); }
  return { name, times, frames };
}

// ---- the retargeted knife clips ------------------------------------------------------------
// Each Warrior3 bone and the MartialArtist3 bone whose turn it takes. MartialArtist3 has five
// spine bones and two neck bones to Warrior3's three and one.
function boneMap(src) {
  const map = new Map();
  for (const n of skel.nodes) if (src.byName.has(n.name)) map.set(n.name, n.name);
  map.set('spine_02', 'spine_03');
  map.set('spine_03', 'spine_05');
  map.set('neck_01', 'neck_02');
  for (const skip of ['root', 'Armature', 'neutral_bone']) map.delete(skip);
  return map;
}
function retarget(srcGltf, clipName, outName) {
  const src = g.skeleton(srcGltf);
  const clip = g.clips(srcGltf).find((c) => c.name === clipName);
  if (!clip) throw new Error(`no clip ${clipName}`);
  const srcRest = g.world(src, g.pose(src, null, 0));
  const map = boneMap(src);
  const pel = id('pelvis'), srcPel = src.byName.get('pelvis').index;
  const heightRatio = restWorld[pel].p[1] / srcRest[srcPel].p[1];
  // The turn that lays each Warrior3 bone along its namesake's rest line (her T pose onto the
  // source's arms-down rest). A bone with no mapped child (a fingertip, the head) takes its parent's.
  const align = new Map();
  for (const i of order) {
    const from = map.get(skel.nodes[i].name);
    const parent = skel.nodes[i].parent;
    const inherited = align.get(parent) || [0, 0, 0, 1];
    if (!from) { align.set(i, inherited); continue; }
    // A torso bone's line runs up the spine, not out to a clavicle or a thigh.
    const kids = skel.nodes.filter((n) => n.parent === i && map.has(n.name));
    const child = kids.find((n) => /^(spine|neck|head)/.test(n.name)) || kids.find((n) => !/^(clavicle|thigh)/.test(n.name)) || kids[0];
    if (!child) { align.set(i, inherited); continue; }
    const s = src.byName.get(from).index, sc = src.byName.get(map.get(child.name)).index;
    const dt = vsub(restWorld[child.index].p, restWorld[i].p);
    const ds = vsub(srcRest[sc].p, srcRest[s].p);
    align.set(i, vlen(dt) < 1e-6 || vlen(ds) < 1e-6 ? inherited : fromTo(dt, ds));
  }
  return bake(outName, clip.duration, (t) => {
    const sw = g.world(src, g.pose(src, clip, t));
    const pose = g.pose(skel, null, 0);
    for (const i of order) {
      const name = skel.nodes[i].name;
      const from = map.get(name);
      if (!from) continue;
      const s = src.byName.get(from).index;
      const turn = qmul(sw[s].r, qinv(srcRest[s].r));
      setWorldRot(pose, i, qmul(turn, qmul(align.get(i), restWorld[i].r)));
    }
    // The pelvis travels as hers does, scaled to Warrior3's height.
    const move = vmul(vsub(sw[srcPel].p, srcRest[srcPel].p), heightRatio);
    const parent = g.world(skel, pose)[skel.nodes[pel].parent];
    pose[pel].t = vadd(skel.nodes[pel].t, qrot(qinv(parent.r), move));
    return pose;
  });
}

// ---- GLB writer -------------------------------------------------------------------------------
function writeGlb(clips) {
  // Keep the armature's node tree, without the mesh node, so the paths of node names from the
  // scene root match warrior-play.glb's (Bevy binds clips by that path).
  const keep = warrior.json.nodes.map((n) => n.mesh === undefined);
  const remap = new Map();
  warrior.json.nodes.forEach((n, i) => { if (keep[i]) remap.set(i, remap.size); });
  const nodes = warrior.json.nodes.filter((_, i) => keep[i]).map((n) => {
    const out = { name: n.name };
    for (const k of ['translation', 'rotation', 'scale']) if (n[k]) out[k] = n[k];
    const children = (n.children || []).filter((c) => keep[c]).map((c) => remap.get(c));
    if (children.length) out.children = children;
    return out;
  });
  const scene = warrior.json.scenes[warrior.json.scene || 0];
  const json = {
    asset: { version: '2.0', generator: 'tools/fire-clips/build_fire_clips.js' },
    scene: 0,
    scenes: [{ name: scene.name || 'Scene', nodes: scene.nodes.filter((i) => keep[i]).map((i) => remap.get(i)) }],
    nodes, buffers: [], bufferViews: [], accessors: [], animations: [],
  };
  const chunks = [];
  let offset = 0;
  const addAccessor = (values, type, extra = {}) => {
    const flat = Float32Array.from(values.flat());
    const bytes = Buffer.from(flat.buffer);
    json.bufferViews.push({ buffer: 0, byteOffset: offset, byteLength: bytes.length });
    chunks.push(bytes); offset += bytes.length;
    json.accessors.push({ bufferView: json.bufferViews.length - 1, componentType: 5126, count: values.length, type, ...extra });
    return json.accessors.length - 1;
  };
  const pel = id('pelvis');
  for (const clip of clips) {
    const input = addAccessor(clip.times, 'SCALAR', { min: [clip.times[0]], max: [clip.times[clip.times.length - 1]] });
    const anim = { name: clip.name, samplers: [], channels: [] };
    for (const i of order) {
      const name = skel.nodes[i].name;
      if (!remap.has(i) || name === 'Armature') continue;
      // Keep each frame's quaternion on the same side as the last one so slerp takes the short way.
      const rots = [];
      for (const f of clip.frames) {
        let q = f[i].r;
        const prev = rots[rots.length - 1];
        if (prev && vdot(prev, q) < 0) q = q.map((v) => -v);
        rots.push(q);
      }
      anim.samplers.push({ input, output: addAccessor(rots, 'VEC4'), interpolation: 'LINEAR' });
      anim.channels.push({ sampler: anim.samplers.length - 1, target: { node: remap.get(i), path: 'rotation' } });
      if (i === pel) {
        anim.samplers.push({ input, output: addAccessor(clip.frames.map((f) => f[i].t), 'VEC3'), interpolation: 'LINEAR' });
        anim.channels.push({ sampler: anim.samplers.length - 1, target: { node: remap.get(i), path: 'translation' } });
      }
    }
    json.animations.push(anim);
  }
  const bin = Buffer.concat(chunks);
  json.buffers.push({ byteLength: bin.length });
  let text = Buffer.from(JSON.stringify(json));
  text = Buffer.concat([text, Buffer.alloc((4 - (text.length % 4)) % 4, 0x20)]);
  const binPad = Buffer.concat([bin, Buffer.alloc((4 - (bin.length % 4)) % 4)]);
  const header = Buffer.alloc(12);
  header.writeUInt32LE(0x46546c67, 0); header.writeUInt32LE(2, 4);
  header.writeUInt32LE(12 + 8 + text.length + 8 + binPad.length, 8);
  const chunk = (len, type) => { const b = Buffer.alloc(8); b.writeUInt32LE(len, 0); b.writeUInt32LE(type, 4); return b; };
  return Buffer.concat([header, chunk(text.length, 0x4e4f534a), text, chunk(binPad.length, 0x004e4942), binPad]);
}

// ---- main -------------------------------------------------------------------------------------
const clips = [
  bake('pistol_shot', READY + PISTOL.duration, pistolFrame),
  bake('rifle_shot', READY + RIFLE.duration, rifleFrame),
  bake('rifle_shot_move', READY + RIFLE.duration, (t) => rifleFrame(t, RIFLE_MOVING)),
];
if (fs.existsSync(STABS)) {
  const stabs = g.readGlb(STABS);
  for (const k of [1, 2, 3]) clips.push(retarget(stabs, `Stab${k}`, `knife_stab_${k}`));
} else {
  console.warn(`skipping the knife clips: ${STABS} is missing`);
}
fs.mkdirSync(path.dirname(OUT), { recursive: true });
fs.writeFileSync(OUT, writeGlb(clips));
console.log(`wrote ${OUT}: ${clips.map((c) => `${c.name} (${c.times[c.times.length - 1].toFixed(2)} s)`).join(', ')}`);
