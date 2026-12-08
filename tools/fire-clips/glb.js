// Minimal glTF reader with quaternion math: rest pose, clip sampling, world joint positions.
const fs = require('fs');

function readGlb(path) {
  const b = fs.readFileSync(path);
  const jsonLen = b.readUInt32LE(12);
  const json = JSON.parse(b.slice(20, 20 + jsonLen).toString());
  const binStart = 20 + jsonLen + 8;
  const binLen = b.readUInt32LE(20 + jsonLen);
  const bin = b.slice(binStart, binStart + binLen);
  return { json, bin };
}

const COMPONENTS = { SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4, MAT4: 16 };
function accessor(gltf, index) {
  const a = gltf.json.accessors[index];
  const view = gltf.json.bufferViews[a.bufferView];
  const n = COMPONENTS[a.type];
  if (a.componentType !== 5126) throw new Error(`accessor ${index} not float`);
  const stride = view.byteStride || n * 4;
  const base = (view.byteOffset || 0) + (a.byteOffset || 0);
  const out = [];
  for (let i = 0; i < a.count; i++) {
    const row = [];
    for (let k = 0; k < n; k++) row.push(gltf.bin.readFloatLE(base + i * stride + k * 4));
    out.push(n === 1 ? row[0] : row);
  }
  return out;
}

// Quaternions are [x, y, z, w].
const qmul = (a, b) => [
  a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
  a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
  a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
  a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
];
const qinv = (q) => [-q[0], -q[1], -q[2], q[3]];
const qnorm = (q) => { const l = Math.hypot(...q); return q.map((v) => v / l); };
function qrot(q, v) {
  const p = qmul(qmul(q, [v[0], v[1], v[2], 0]), qinv(q));
  return [p[0], p[1], p[2]];
}
function qslerp(a, b, t) {
  let d = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
  if (d < 0) { b = b.map((v) => -v); d = -d; }
  if (d > 0.9995) return qnorm(a.map((v, i) => v + (b[i] - v) * t));
  const th = Math.acos(d), s = Math.sin(th);
  return a.map((v, i) => (v * Math.sin((1 - t) * th) + b[i] * Math.sin(t * th)) / s);
}
const qangle = (a, b) => {
  const d = Math.abs(a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]);
  return 2 * Math.acos(Math.min(1, d)) * 180 / Math.PI;
};
const vadd = (a, b) => a.map((v, i) => v + b[i]);
const vsub = (a, b) => a.map((v, i) => v - b[i]);
const vmul = (a, s) => a.map((v) => v * s);
const vnorm = (a) => { const l = Math.hypot(...a) || 1; return a.map((v) => v / l); };
const vdot = (a, b) => a.reduce((s, v, i) => s + v * b[i], 0);

function skeleton(gltf) {
  const nodes = gltf.json.nodes.map((n, i) => ({
    index: i, name: n.name, parent: -1,
    t: n.translation || [0, 0, 0], r: n.rotation || [0, 0, 0, 1], s: n.scale || [1, 1, 1],
  }));
  gltf.json.nodes.forEach((n, i) => (n.children || []).forEach((c) => { nodes[c].parent = i; }));
  const byName = new Map(nodes.map((n) => [n.name, n]));
  return { nodes, byName };
}

function clips(gltf) {
  return (gltf.json.animations || []).map((anim) => {
    const tracks = new Map();
    let duration = 0;
    for (const ch of anim.channels) {
      const sampler = anim.samplers[ch.sampler];
      const times = accessor(gltf, sampler.input);
      const values = accessor(gltf, sampler.output);
      duration = Math.max(duration, times[times.length - 1]);
      const key = ch.target.node;
      if (!tracks.has(key)) tracks.set(key, {});
      tracks.get(key)[ch.target.path] = { times, values, interp: sampler.interpolation || 'LINEAR' };
    }
    return { name: anim.name, duration, tracks, anim };
  });
}

function sample(track, t, isRot) {
  const { times, values } = track;
  if (t <= times[0]) return values[0];
  if (t >= times[times.length - 1]) return values[values.length - 1];
  let i = 0;
  while (times[i + 1] < t) i++;
  const f = (t - times[i]) / (times[i + 1] - times[i]);
  return isRot ? qslerp(values[i], values[i + 1], f) : values[i].map((v, k) => v + (values[i + 1][k] - v) * f);
}

/// Local TRS per node at time t (rest where the clip has no track).
function pose(skel, clip, t) {
  return skel.nodes.map((n) => {
    const tr = clip?.tracks.get(n.index) || {};
    return {
      t: tr.translation ? sample(tr.translation, t, false) : n.t,
      r: tr.rotation ? sample(tr.rotation, t, true) : n.r,
      s: tr.scale ? sample(tr.scale, t, false) : n.s,
    };
  });
}

/// World rotation and position per node. Scale is folded into positions only.
function world(skel, local) {
  const out = new Array(skel.nodes.length);
  const visit = (i) => {
    if (out[i]) return out[i];
    const n = skel.nodes[i], l = local[i];
    if (n.parent < 0) { out[i] = { r: l.r, p: l.t, s: l.s }; return out[i]; }
    const p = visit(n.parent);
    const scaled = l.t.map((v, k) => v * p.s[k]);
    out[i] = { r: qmul(p.r, l.r), p: vadd(p.p, qrot(p.r, scaled)), s: p.s.map((v, k) => v * l.s[k]) };
    return out[i];
  };
  skel.nodes.forEach((_, i) => visit(i));
  return out;
}

module.exports = { readGlb, accessor, skeleton, clips, pose, world, qmul, qinv, qrot, qnorm, qslerp, qangle, vadd, vsub, vmul, vnorm, vdot };
