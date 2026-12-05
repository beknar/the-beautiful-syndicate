# Asset import plan

Survey date: 2026-12-05. This plan selects assets for The Beautiful Syndicate, imports them into the working tree, and records every import. It implements the asset rules in [SPEC.txt](../SPEC.txt), [requirements.md](../requirements.md), and [design.md](../design.md).

The public repository stays free of purchased pack bytes. CC0 files are committed. Everything else is copied under `assets/third-party/`, gitignored, and listed in the import record.

## What the disk actually contains

Allowed graphical roots from the spec:

- `I:\game assets\3d fab library data cache\VaultCache`
- `I:\game assets\3d fab library data cache\claude-ue5 project assets`

The cyberpunk, city, weapon, and vehicle packs in VaultCache (Cyberpunk City, Cyber Characters, City Assets Kit, Neo Tokyo, Slum Alley, Dystopia, Data Center, sedan, SUV, FPS weapons, and the other folders named in the survey) contain `.uasset` and `.umap` files. A full scan of those candidate folders found **zero** `.fbx`, `.glb`, or `.gltf` files. Bevy cannot load `.uasset`. Those packs are surveyed and **not imported**.

`claude-ue5 project assets\SourceArt` has FBX and GLB. The files that match this game are the dystopia soldier mesh and a short animation set. `SourceArt\fab_unity` is insects and monsters. The `ai models` GLBs are CC BY fantasy characters. Both are the wrong look, so they are not imported.

Kenney's All-in-1 3.4.0 pack lives at `I:\game assets\kenney game assets all-in-1\Kenney Game Assets All-in-1 3.4.0`. Its per-pack `License.txt` files are Creative Commons Zero. The city, car, weapon, blaster, and sci-fi UI kits ship as GLB plus PNG. That is the graphical set this public repo can legally contain. It is a low-poly prototype stand-in for the uasset cyberpunk packs, and it is the set the shipping binary can rely on without a private library.

Audio that fits the game and is **not** CC0 stays local. The useful libraries are the Sonniss GDC 2026 packs, the Stormwave sci-fi SFX bundle under GameDev Market, one Phat Phrog science-fiction ambience, and one action music loop.

## Selection

### Committed graphics (CC0 Kenney GLB, PNG, and the kit license)

Runtime format is GLB. FBX, OBJ, MTL, and DAE copies of the same meshes are left in the library.

| Role | Kit | Destination |
| --- | --- | --- |
| Streets | City Kit - Roads | `assets/kenney/city-kit-roads/` |
| Commercial blocks | City Kit - Commercial | `assets/kenney/city-kit-commercial/` |
| Industrial blocks | City Kit - Industrial | `assets/kenney/city-kit-industrial/` |
| Vehicles | Car Kit | `assets/kenney/car-kit/` |
| Ballistic weapons | Weapon Pack | `assets/kenney/weapon-pack/` |
| Energy weapons | Blaster Kit | `assets/kenney/blaster-kit/` |
| Corporate HUD | UI Pack - Sci-fi (PNG, SVG, TTF, license) | `assets/kenney/ui-sci-fi/` |

Suburban, fantasy, castle, and nature kits are not imported.

### Committed audio (CC0 Kenney OGG plus license)

| Role | Kit | Destination |
| --- | --- | --- |
| Weapons and machines | Sci-Fi Sounds | `assets/kenney/audio/sci-fi-sounds/` |
| UI | Interface Sounds and UI Audio | `assets/kenney/audio/interface-sounds/`, `assets/kenney/audio/ui-audio/` |
| Impacts | Impact Sounds | `assets/kenney/audio/impact-sounds/` |
| Movement | Foley Sounds | `assets/kenney/audio/foley-sounds/` |
| Devices | Digital Audio | `assets/kenney/audio/digital-audio/` |
| Stingers | Music Loops | `assets/kenney/audio/music-loops/` |

### Local-only graphics

Converted with Blender 5.1 (`C:\Program Files\Blender Foundation\Blender 5.1\blender.exe`) from FBX to GLB. Bytes stay in `assets/third-party/agents/dystopia-soldier/`.

| Source | Output |
| --- | --- |
| `SourceArt\dystopia_soldier02\SK_Dystopia_Soldier_02.fbx` | `dystopia-soldier.glb` |
| `...\Animations\Dystopia_Soldier_02@Idle_01.FBX` | `idle.glb` |
| `...\Dystopia_Soldier_02@02_Walk.FBX` | `walk.glb` |
| `...\Dystopia_Soldier_02@02_Shot.FBX` | `shot.glb` |
| `...\Dystopia_Soldier_02@02_Reload.FBX` | `reload.glb` |
| `...\Dystopia_Soldier_02@Get_Hit.FBX` | `hit.glb` |
| `...\Dystopia_Soldier_02@Dead_01.FBX` | `dead.glb` |

Source root: `I:\game assets\3d fab library data cache\claude-ue5 project assets\SourceArt`.

### Local-only audio

Copied as-is. Not committed.

Stormwave root: `I:\game assets\gamedevmarket assets\Sci Fi Sound Effects Bundle\Stormwave Audio Sci-Fi Sound Effects Bundle`. Shot, foley, step, UI, impact, door, ambience, and vehicle files live in a subcategory under that role folder (for example `Weapons\Ballistic Weapons\`). The import script finds each basename under the Stormwave root.

| Role | File |
| --- | --- |
| Rain bed | `I:\game assets\gdc 2026 soniss audio\The Noisery - City Rain\RAINConc_Rain Medium Exterior Splatter City Traffic 6_The Noisery_City Rain.wav` |
| UI glitch | `The Noisery - Rich Glitch\UIGlitch_Designed_Glitch_Corrupted_Data Error_The Noisery_Rich Glitch_06.wav` |
| UI glitch | `The Noisery - Rich Glitch\UIGlitch_User interface_Glitch_High_Electronic_The Noisery_Rich Glitch_05.wav` |
| Metal hit | `The Noisery - Moaning Metal\DSGNImpt_Metal Hit Thud Thump Low Ring Geofon 1_The Noisery_Moaning Metal.wav` |
| Ambience | `mighty game music pack\Ambience - Science Fiction\1 - Phat Phrog Studios - Science Fiction Ambience - 3 Minute.mp3` |
| Music bed | `gamedevmarket assets\Sci Fi Fantasy Music\Sci Fi Fantasy Music\Action - Inferior Design LOOP.wav` |
| Shots | `Weapons\Sci-Fi Small Ballistic Weapon Shot 4.wav`, `Weapons\Sci-Fi Cyber Weapon Shot 1.wav`, `Weapons\Small Laser Weapon Shot 1.wav`, `Weapons\Sci-Fi Grenade Launcher Shot 1.wav` |
| Weapon foley | `Weapons\Sci-Fi Weapon Magazine Insert 1.wav`, `Weapons\Sci-Fi Weapon No Ammo 1.wav` |
| Steps | `Footsteps\Warehouse Metal Floor Footstep 1.wav`, `Footsteps\Heavy Metal Platform Footstep 1.wav` |
| UI | `Interface\Sci-Fi Interface Synthetic Button 1.wav`, `Interface\Sci-Fi Hi-Tech Interface Hover Sound 1.wav` |
| Impacts | `Impacts\Game Futuristic Impact Sound 17.wav`, `Impacts\Game Futuristic Impact Sound 11.wav` |
| Doors | `Doors\Game Futuristic Door Sound 1.wav` |
| Ambience | `Ambiences\Dark Sci-Fi Background Loop 1.wav`, `Ambiences\Sci-Fi Dark Industrial Background Ambience Loop 2.wav` |
| Vehicle UI | `Vehicles\Sci-Fi Spaceship Interface Mechanical Switch 2.wav` |

Cartoon, underwater, monster, and voice folders are not imported. The 87 MB city-rain file is the one rain bed. The other three City Rain files are larger weather variants and stay in the library.

## Record format

Each import PR writes one TSV with a header:

```text
role	dest	source	license	committed
```

`dest` is relative to the repo root. `committed` is `yes` or `no`. The shipping binary reads every `assets/data/imports/*.tsv`.

| Reader rule | Behavior |
| --- | --- |
| `committed=yes` and file missing | Exit code 1 |
| `committed=no` and file missing | Warning, exit 0, unless `TBS_REQUIRE_LOCAL=1` |
| `TBS_REQUIRE_LOCAL=1` and a local file is missing | Exit code 1 |

The release build on this machine uses `TBS_REQUIRE_LOCAL=1`. A GitHub checkout without the private libraries still compiles.

## PR plan

PRs land on `main` of https://github.com/beknar/the-beautiful-syndicate. Squash-merge each one. The shipping binary is built once, after the last PR is on `main`.

### PR 1: Add the asset catalog binary and gitignore

- Files: `.gitignore`, `Cargo.toml`, `src/main.rs`, `assets/data/imports/.gitkeep`
- Dependencies: none
- Description: Rust package `the-beautiful-syndicate` (edition 2024, std only). The binary reads `assets/data/imports/*.tsv` and applies the reader rules above. `.gitignore` excludes `assets/third-party/`, `saves/`, and `target/`. An empty import directory is valid and the binary exits 0.

### PR 2: Record the asset survey

- Files: `docs/asset-survey.md`
- Dependencies: none
- Description: The survey in this plan, written as the lasting record: roots searched, uasset packs rejected, Kenney kits accepted, audio libraries accepted, and the explicit rejections (fantasy GLBs, insects, suburban kit, unlicensed `28 Days Later.ttf`).

### PR 3: Import Kenney graphical kits

- Files: `assets/kenney/**` for the seven graphics kits, `assets/data/imports/kenney-graphics.tsv`, `docs/imports/kenney-graphics.md`
- Dependencies: none (no overlap with PR 1)
- Description: Copy GLB, PNG, and `License.txt` from the six mesh kits. Copy PNG, SVG, TTF, and `License.txt` from the sci-fi UI kit. Write one TSV row per copied file with `committed=yes`. The markdown summary counts files and bytes per kit and names the CC0 license.

### PR 4: Import Kenney audio kits

- Files: `assets/kenney/audio/**`, `assets/data/imports/kenney-audio.tsv`, `docs/imports/kenney-audio.md`
- Dependencies: none
- Description: Copy OGG files and each kit's `License.txt`. Same TSV shape. No music from commercial packs in this PR.

### PR 5: Import local-only agent and audio

- Files: `tools/import_third_party.ps1`, `tools/fbx_to_glb.py`, `assets/data/imports/third-party.tsv`, `docs/imports/third-party.md`, `.gitignore` only if PR 1 has not already ignored `assets/third-party/`
- Dependencies: PR 1 (the ignore rule must be on the branch before the copy, so the GLB and WAV bytes are not committed)
- Description: Run the script. It copies the audio files listed above into `assets/third-party/audio/` and converts the seven dystopia FBX files to GLB under `assets/third-party/agents/dystopia-soldier/`. The TSV rows use `committed=no`. The markdown lists every dest path, byte size, source, and license note (Fab or bundle, not redistributable). `git status` must show no files under `assets/third-party/`.

PR 2, PR 3, and PR 4 do not share files with each other or with PR 1. They can be implemented in parallel. PR 5 starts after PR 1 is merged, because its branch must contain the gitignore.

## Shipping binary

After PR 5 is merged:

```text
cargo build --release
$env:TBS_REQUIRE_LOCAL = "1"
.\target\release\the-beautiful-syndicate.exe
```

The executable is the catalog checker for this plan. The Bevy game in the design is a later milestone. This plan does not add Bevy.

## Review

Reviewed against the spec, the license survey, and the PR split before implementation.

| Finding | Resolution |
| --- | --- |
| VaultCache cyberpunk packs cannot be imported as glTF. | Recorded as surveyed and rejected. The import uses Kenney GLB and the dystopia FBX that actually exist. |
| Kenney is outside the two graphical directories named in the spec. | Called out here. REQ-ASSET-1 still allows `I:\game assets`. The two named directories have no runnable mesh for these roles. CC0 Kenney is the set that may enter a public repo. |
| Commercial audio and the dystopia soldier must not be pushed. | PR 5 depends on the gitignore and checks `git status` before commit. |
| Importing FBX and GLB of the same Kenney mesh doubles the PR. | Graphics PRs copy GLB and textures only. |
| A Bevy binary is the long-term shipping game, and it is not buildable from an asset import alone. Rust was not installed on this machine at survey time. | This plan's release binary is the std-only catalog tool. Rustup is installed so `cargo build --release` can run after the last merge. |
| PR 3 and PR 4 both writing one shared manifest would conflict. | Separate TSV files. The binary reads the directory. |
| City rain is 87 MB. | One file, local only. The other three rain files stay in the Sonniss folder. |
| Several Stormwave clips are one folder deeper than the role directory. | The import script resolves each basename under the Stormwave root. The plan names the file, not a guessed flat path. |

No open review issues remain.
