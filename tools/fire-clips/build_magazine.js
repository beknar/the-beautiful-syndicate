// Builds an original curved box magazine for the rifle: assets/models/rifle_magazine.glb.
//
// The rifle pack (FPS Automatic Rifle 01) ships no magazine, and its rifle.glb has an open
// magazine well. This mesh is made for this game, in metres, in the rifle's own frame (its
// scene root: mesh -X toward the muzzle, +Y up, +Z to the rifle's left), so it sits in the well
// when it is a child of the rifle with no transform of its own.
//
// Measured from rifle.glb: the well's walls run from x -0.19 to -0.107 and z -0.019 to +0.019;
// its open lip is at y 0.02 (0.025 at the front). The magazine's top rides inside it, hidden.
//
// usage: node tools/fire-clips/build_magazine.js [assets dir]
const fs = require('fs');
const path = require('path');

const ASSETS = path.resolve(process.argv[2] || path.join(__dirname, '..', '..', 'assets'));
const OUT = path.join(ASSETS, 'models', 'rifle_magazine.glb');

const MAG = {
  centreX: -0.1485, // the middle of the well, front to back
  top: 0.038, // inside the well
  straight: 0.04, // the straight run before it curves
  curved: 0.13, // the curved run below the well
  bend: 16, // degrees it curves forward over that run
  depth: 0.066, // front to back
  width: 0.025, // side to side
  chamfer: 0.002,
  rib: 0.0012, // the pressed ribs along each side stand out this far
  ribHalf: 0.012, // and run this far either side of the middle
  floor: { thick: 0.007, grow: 0.004 }, // the floor plate, larger than the body all round
  stations: 24,
};

/// A chamfered rectangle (depth u, width v) with a rib on each side, counter-clockwise.
function profile(depth, width, chamfer, rib, ribHalf) {
  const d = depth / 2, w = width / 2, c = chamfer;
  const pts = [
    [-d, -w + c], [-d + c, -w], [-ribHalf - rib, -w], [-ribHalf, -w - rib], [ribHalf, -w - rib], [ribHalf + rib, -w],
    [d - c, -w], [d, -w + c], [d, w - c], [d - c, w],
    [ribHalf + rib, w], [ribHalf, w + rib], [-ribHalf, w + rib], [-ribHalf - rib, w],
    [-d + c, w], [-d, w - c],
  ];
  return rib > 0 ? pts : pts.filter((_, i) => ![2, 3, 4, 5, 10, 11, 12, 13].includes(i));
}

/// The magazine's centre line at distance s from its top: point, tangent and the depth axis.
function station(s) {
  const { centreX: x, top, straight } = MAG;
  if (s <= straight) return { c: [x, top - s, 0], t: [0, -1, 0], n: [1, 0, 0] };
  const R = MAG.curved / ((MAG.bend * Math.PI) / 180);
  const phi = (s - straight) / R;
  // It curves toward the muzzle (-X): the centre of the bend lies forward of the well.
  return {
    c: [x - R + R * Math.cos(phi), top - straight - R * Math.sin(phi), 0],
    t: [-Math.sin(phi), -Math.cos(phi), 0],
    n: [Math.cos(phi), -Math.sin(phi), 0],
  };
}

const positions = [], normals = [], indices = [];
const sub = (a, b) => a.map((v, i) => v - b[i]);
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const norm = (a) => { const l = Math.hypot(...a) || 1; return a.map((v) => v / l); };
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

/// One flat-shaded polygon, wound so its normal points away from `inside`.
function face(pts, inside) {
  let n = norm(cross(sub(pts[1], pts[0]), sub(pts[2], pts[0])));
  const mid = pts.reduce((m, p) => m.map((v, i) => v + p[i] / pts.length), [0, 0, 0]);
  if (dot(n, sub(mid, inside)) < 0) { pts = pts.slice().reverse(); n = n.map((v) => -v); }
  const base = positions.length;
  for (const p of pts) { positions.push(p); normals.push(n); }
  for (let i = 1; i + 1 < pts.length; i++) indices.push(base, base + i, base + i + 1);
}

/// Sweeps a profile along the centre line from s0 to s1, capping both ends.
function sweep(prof, s0, s1, count) {
  const rings = [];
  for (let k = 0; k <= count; k++) {
    const s = s0 + ((s1 - s0) * k) / count;
    const st = station(s);
    rings.push({ c: st.c, t: st.t, pts: prof.map(([u, v]) => st.c.map((c, i) => c + u * st.n[i] + v * [0, 0, 1][i])) });
  }
  for (let k = 0; k < count; k++) {
    const a = rings[k], b = rings[k + 1];
    const inside = a.c.map((v, i) => (v + b.c[i]) / 2);
    for (let i = 0; i < prof.length; i++) {
      const j = (i + 1) % prof.length;
      face([a.pts[i], a.pts[j], b.pts[j], b.pts[i]], inside);
    }
  }
  const first = rings[0], last = rings[count];
  face(first.pts, first.c.map((v, i) => v + first.t[i]));
  face(last.pts, last.c.map((v, i) => v - last.t[i]));
}

const length = MAG.straight + MAG.curved;
sweep(profile(MAG.depth, MAG.width, MAG.chamfer, MAG.rib, MAG.ribHalf), 0, length, MAG.stations);
const g = MAG.floor.grow;
// The floor plate: a short, larger collar at the bottom, its front lip standing proud.
sweep(profile(MAG.depth + 2 * g, MAG.width + g, MAG.chamfer * 1.5, 0, 0), length - 0.001, length + MAG.floor.thick, 1);

// ---- GLB ----
const f32 = (rows) => Buffer.from(new Float32Array(rows.flat()).buffer);
const posBuf = f32(positions), nrmBuf = f32(normals);
const idxBuf = Buffer.from(new Uint16Array(indices).buffer);
const pad = (b) => Buffer.concat([b, Buffer.alloc((4 - (b.length % 4)) % 4)]);
const bin = Buffer.concat([pad(posBuf), pad(nrmBuf), pad(idxBuf)]);
const lo = [0, 1, 2].map((i) => Math.min(...positions.map((p) => p[i])));
const hi = [0, 1, 2].map((i) => Math.max(...positions.map((p) => p[i])));
const json = {
  asset: { version: '2.0', generator: 'tools/fire-clips/build_magazine.js' },
  scene: 0,
  scenes: [{ name: 'Scene', nodes: [0] }],
  nodes: [{ name: 'magazine', mesh: 0 }],
  meshes: [{ name: 'rifle_magazine', primitives: [{ attributes: { POSITION: 0, NORMAL: 1 }, indices: 2, material: 0 }] }],
  materials: [{ name: 'Magazine', pbrMetallicRoughness: { baseColorFactor: [0.06, 0.06, 0.065, 1], metallicFactor: 0.55, roughnessFactor: 0.5 } }],
  buffers: [{ byteLength: bin.length }],
  bufferViews: [
    { buffer: 0, byteOffset: 0, byteLength: posBuf.length, target: 34962 },
    { buffer: 0, byteOffset: pad(posBuf).length, byteLength: nrmBuf.length, target: 34962 },
    { buffer: 0, byteOffset: pad(posBuf).length + pad(nrmBuf).length, byteLength: idxBuf.length, target: 34963 },
  ],
  accessors: [
    { bufferView: 0, componentType: 5126, count: positions.length, type: 'VEC3', min: lo, max: hi },
    { bufferView: 1, componentType: 5126, count: normals.length, type: 'VEC3' },
    { bufferView: 2, componentType: 5123, count: indices.length, type: 'SCALAR' },
  ],
};
let text = Buffer.from(JSON.stringify(json));
text = Buffer.concat([text, Buffer.alloc((4 - (text.length % 4)) % 4, 0x20)]);
const header = Buffer.alloc(12);
header.writeUInt32LE(0x46546c67, 0); header.writeUInt32LE(2, 4);
header.writeUInt32LE(12 + 8 + text.length + 8 + bin.length, 8);
const chunk = (len, type) => { const b = Buffer.alloc(8); b.writeUInt32LE(len, 0); b.writeUInt32LE(type, 4); return b; };
fs.mkdirSync(path.dirname(OUT), { recursive: true });
fs.writeFileSync(OUT, Buffer.concat([header, chunk(text.length, 0x4e4f534a), text, chunk(bin.length, 0x004e4942), bin]));
const f = (v) => v.map((x) => x.toFixed(3)).join(', ');
console.log(`wrote ${OUT}: ${indices.length / 3} triangles, bounds (${f(lo)}) to (${f(hi)})`);
