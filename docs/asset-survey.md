# Asset survey

Surveyed 2026-12-05 for The Beautiful Syndicate. This record is the input to the imports in [asset-import-plan.md](asset-import-plan.md). A pack is imported only when it matches the game and a runtime file (GLB, or audio the game can decode) is actually on disk.

## Graphical roots

The spec names two graphical roots.

| Root | What is there | Import decision |
| --- | --- | --- |
| `I:\game assets\3d fab library data cache\VaultCache` | Fab packs, mostly Unreal `.uasset` and `.umap` | Cyberpunk and city candidates have no FBX, GLB, or glTF. Not imported. |
| `I:\game assets\3d fab library data cache\claude-ue5 project assets` | `ai models` GLB, `SourceArt` FBX/GLB, `Content` Unreal data | Dystopia soldier FBX is imported locally and converted to GLB. Fantasy and creature sets are not. |

### VaultCache candidates with no runnable mesh

These folders were scanned for `.fbx`, `.glb`, and `.gltf`. Every one returned zero files. They stay in the library.

CyberPun02c607ed3009V1, CyberCha9bf8a0143a9dV1, CityAsse375cd8a08247V1, CityofGodac11992298aV3, CityofHe7fe3b1e13294V1, CityScoo84ce25eae0a2V2, NeoTokyo2322afac33f8V1, SlumAllef8babb7d3002V1, Dystopia32ae709130f8V1, NPCDysto63a1cd454c27V1, DataCentc5d76ba66050V1, ServerRo72fa641d1322V1, OfficeAs2457ca246d83V1, OfficeEn76f472a094f8V1, Graffiti1d5daeab5349V1, SedanCareb2951ab985dV2, SUV01Drif12ed5c71532V2, Vehicles11faeac7de2dV1, Vehicles64798d362a7bV1, BulletIm7a29221f4760V1, MuzzleFl760443e5fe87V1, MuzzleFlc941f56fe3f5V2, Explosio033d9287b72aV2, DebrisIm67deda51509bV1, DebrisImd831d1e5a82aV2, Warehous7e371bf75594V1, Warehous9a3b440ef7a3V1, Warehousbd3699b9bc5bV1, Warehousf87b8b865839V1, RooftopA56137217ded8V1, ParkingG6c7f2d9f9356V1, GasStati1b750d22f5c8V1, Synthwavda4aea851936V1, Quarantid68819234a95V1, SafeHous6d14483e0ce6V1, Alleyway3473f3c9e188V2, and the Industrial, FPS weapon, SciFi, Military, PostApoc, Modular street, Roads, Lighting, and NPC character folders with the same result.

Other VaultCache packs do contain FBX (the 1900s industrial set and an abandoned airport, seen in a sample). They are the wrong place and the wrong century for this game, so they were not imported.

### Project-asset sources

| Set | Files | Decision |
| --- | --- | --- |
| `SourceArt\dystopia_soldier02\SK_Dystopia_Soldier_02.fbx` | 29.3 MB skinned mesh | Import locally. Convert to GLB. Public repo does not receive the bytes. |
| `SourceArt\dystopia_soldier02_src\Animations` | Idle, walk, shot, reload, hit, death, plus many more | Import the six clips named in the plan. Leave the rest in the library. |
| `SourceArt\fab_unity` | 141 files, insects and humanoid monsters | Rejected. Wrong content. |
| `SourceArt\ai models` and `old models` | CC BY fantasy humanoids and animals | Rejected for look. Available later if a mission needs a non-human. |
| `Content\` | Unreal cooked content | Rejected. Not a Bevy runtime format. |

### Kenney, committed

`I:\game assets\kenney game assets all-in-1\Kenney Game Assets All-in-1 3.4.0` is CC0 (`License.txt` in each kit, Creative Commons Zero). This directory is on the asset disk named by the spec, and it is outside the two graphical roots. Those roots do not contain a runnable city or weapon mesh, so this CC0 set is the graphical import the public repository can hold.

Imported kits: City Kit Roads, City Kit Commercial, City Kit Industrial, Car Kit, Weapon Pack, Blaster Kit, UI Pack Sci-fi.

Left in the library: Suburban, fantasy, castle, nature, and the FBX/OBJ/DAE copies of the imported meshes. Runtime files are the GLB and the PNG textures.

## Audio

Audio is taken from directories under `I:\game assets` that are not the 3D library names. The [third-party audio survey](https://github.com/beknar/tbc-rust/blob/main/docs/third-party-audio-survey.md) covers a different, mostly fantasy, set. This game's short list is below. Purchased bytes are not committed.

| Library | Why it is here | Decision |
| --- | --- | --- |
| Kenney Audio: Sci-Fi Sounds, Interface Sounds, UI Audio, Impact Sounds, Foley Sounds, Digital Audio, Music Loops | CC0, small OGG, covers weapons, UI, footsteps, and stingers | Committed |
| Sonniss GDC 2026, The Noisery City Rain | One exterior rain-and-traffic bed, 87 MB | Local copy of that one file |
| Sonniss, Rich Glitch | Two UI glitch stingers | Local copy |
| Sonniss, Moaning Metal | One designed metal hit | Local copy |
| GameDev Market, Stormwave Sci-Fi Sound Effects Bundle | 4,633 files, 1.9 GB, including weapons, footsteps, UI, doors, vehicles | Local copy of the named clips in the plan. Cartoon, underwater, monsters, and voices are not copied. |
| GameDev Market, Sci Fi Fantasy Music | Action and cantina loops, about 15 to 25 MB each | Local copy of `Action - Inferior Design LOOP.wav` only |
| Mighty Game Music, Ambience - Science Fiction | Phat Phrog loops, full takes and 3-minute edits | Local copy of `1 - Phat Phrog Studios - Science Fiction Ambience - 3 Minute.mp3` |
| `I:\game assets\fonts\28 Days Later.ttf` | No license file beside it | Not imported |

## License boundary

Committed files are CC0 Kenney files plus the TSV that lists them. `assets/third-party/` is gitignored and holds the dystopia GLBs and the commercial audio. The import TSVs record source path, destination, license, and whether the file is committed.
