// The rifle.glb export lost its textures and kept emissiveFactor [1, 1, 1], so it drew as
// flat white. This replaces that material with untextured gunmetal, in place.
//
// usage: node tools/fire-clips/fix_rifle_material.js [assets dir]
const fs = require('fs');
const path = require('path');
const g = require('./glb.js');

const ASSETS = path.resolve(process.argv[2] || path.join(__dirname, '..', '..', 'assets'));
const FILE = path.join(ASSETS, 'third-party', 'combat', 'rifle.glb');
const { json, bin } = g.readGlb(FILE);

json.materials = json.materials.map((m) => ({
  name: m.name,
  doubleSided: m.doubleSided,
  pbrMetallicRoughness: { baseColorFactor: [0.09, 0.09, 0.1, 1], metallicFactor: 0.7, roughnessFactor: 0.45 },
}));
delete json.extensionsUsed;

let text = Buffer.from(JSON.stringify(json));
text = Buffer.concat([text, Buffer.alloc((4 - (text.length % 4)) % 4, 0x20)]);
const binPad = Buffer.concat([bin, Buffer.alloc((4 - (bin.length % 4)) % 4)]);
const header = Buffer.alloc(12);
header.writeUInt32LE(0x46546c67, 0); header.writeUInt32LE(2, 4);
header.writeUInt32LE(12 + 8 + text.length + 8 + binPad.length, 8);
const chunk = (len, type) => { const b = Buffer.alloc(8); b.writeUInt32LE(len, 0); b.writeUInt32LE(type, 4); return b; };
fs.writeFileSync(FILE, Buffer.concat([header, chunk(text.length, 0x4e4f534a), text, chunk(binPad.length, 0x004e4942), binPad]));
console.log(`gunmetal material written to ${FILE}`);
