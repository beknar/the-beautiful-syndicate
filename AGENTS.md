# AGENTS.md

Instructions for coding agents in this repository. Read [SPEC.txt](SPEC.txt), [requirements.md](requirements.md), and [design.md](design.md) before changing the game. The spec is the brief. The requirements are the testable restatement. The design is the engineering plan, including defaults the spec left open.

The game is **The Beautiful Syndicate**: an isometric real-time tactics game in Rust and Bevy. The public repo is https://github.com/beknar/the-beautiful-syndicate.

## Current state

Phases 1 through 4 are in the game binary `the-beautiful-syndicate`. `check-imports` remains the catalog tool for `assets/data/imports`. Do not fold that checker back into the game binary.

The shipping check is `cargo test` and `cargo build --release`. On the `graphics` branch, `run()` opens the city block: one character, a fixed isometric camera, click or WASD to walk, R to toggle run, and a Pistol/Rifle choice (HUD buttons or keys 1 and 2). `CityBlockPlugin` in `lib.rs` only orders that view's systems. They live in `camera::block`, `agents::{walker, animation, body}`, `city::{block, interiors}`, `combat::range`, `presentation::xray`, and `ui::block_hud`. Open work is tracked in [docs/production-tasks.md](docs/production-tasks.md). The campaign window (world map, briefing, mission) is still what `add_game_plugins` builds, and the tests use that. Off this branch, the window opens on the world map. Enter, or the on-screen button, reaches the briefing and then the mission. The mission shows Kenney characters and streets, plays audio, and draws a minimap. Those characters are the standing bind pose: this slice does not play their clips, and leaving the joint attributes on the mesh selects a skinned pipeline that aborts. The asset folder is the project `assets` directory even when the exe is launched from `target/release` (Bevy would otherwise look beside the executable). A windowed launch is still the check for the camera, the mouse, and anything that needs a GPU.

## Stack

- Rust, edition 2024, one Cargo package as laid out in the design.
- Bevy 0.20 and `bevy_rapier3d` 0.37. Before writing `Cargo.toml`, confirm that the Rapier crate depends on Bevy 0.20. If it does not, use the newest `bevy_rapier3d` that does.
- Runtime meshes are glTF/GLB through `bevy_gltf`.
- Authored game data is RON under `assets/data/`.
- Simulation runs in `FixedUpdate`. Input, camera, and UI run in `Update`.

Follow the module list, app states, and component names in the design. If a Bevy 0.20 API name differs from the design's description, use the API in the pinned Bevy docs and keep the behavior.

## Product rules that are easy to break

- The squad size is one to four agents.
- Lost agents are permanently dead.
- Left-click moves the selection. Right-click aims and fires.
- Stances are Aggressive, Defensive, Follow, and Hold.
- Drug stats are Adrenaline, Perception, and Intelligence.
- Objectives are data. Adding a mission does not require a new objective system.
- Collateral damage applies to the squad, civilians, police, and buildings.
- Buildings are modular pieces with health, a material, and optional structural links.
- Light damage swaps a mesh or material. Heavy damage despawns the piece and spawns Rapier debris.
- Navigation updates when destruction changes walkable space.
- The camera is a fixed orthographic isometric 3D camera.

Balance numbers live in RON. Put a placeholder in data and document it. Do not hardcode a tax rate or a drug curve in a system when the design names a data file.

The source license is unset. Do not add a `LICENSE` file until the owner names one.

## Assets

Local libraries are read-only. Do not modify files under `I:\game assets`.

| Need | Source |
| --- | --- |
| Graphical 3D | `I:\game assets\3d fab library data cache\VaultCache` and `I:\game assets\3d fab library data cache\claude-ue5 project assets` |
| Audio and music | Directories under `I:\game assets` that are not the 3D libraries, checked against the audio survey |
| Missing 2D | Invoke at `http://192.168.1.35:9090/` |
| Missing 3D | The local Blender install and its MCP server |

3D classification: [all3dassets.md](https://github.com/beknar/claude-ue5/blob/main/docs/all3dassets.md). Use a pack only when its row says **Not UE only**. Leave **UE only** and **Unknown** unused. Unknown includes engine mannequins and starter content that rode along inside a pack.

Audio evidence: [third-party-audio-survey.md](https://github.com/beknar/tbc-rust/blob/main/docs/third-party-audio-survey.md). That file is an inventory, not a license grant. Keep purchase receipts and license PDFs out of git. When a clip is wired into the game, add the creator to `CREDITS.md` and the source path to `assets/data/audio_manifest.ron`.

### What may be committed

- Code, RON, and these documents.
- UI images and meshes made for this game, with a line in `assets/PROVENANCE.md` (tool, date, prompt or source file).
- Sidecar RON that *describes* a third-party glTF by node name.

### What stays out of git

- Anything from the Fab vault, CGAxis, KitBash, Humble, Fanatical, or other purchased packs, including converted GLBs and WAVs.
- `assets/third-party/` (gitignore it).
- `saves/`.
- Invoke intermediates and model weights.

Exported third-party files live in `assets/third-party/` on the machine that has the libraries. Record the source path and node names in the sidecar so the export can be repeated.

One world unit is one metre. Normalize scale in Blender before export.

## 2D images (Invoke)

The server observed on 2026-12-05 was Invoke Community Edition 6.9.0. Re-read `http://192.168.1.35:9090/openapi.json` before calling it. Schemas move.

- Swagger UI: `http://192.168.1.35:9090/docs`
- Enqueue: `POST /api/v1/queue/default/enqueue_batch` with a body matching `Body_enqueue_batch` (`batch` is required).
- Poll: `GET /api/v1/queue/default/i/{item_id}` until the item completes.
- Download: `GET /api/v1/images/i/{image_name}/full`
- List models: `GET /api/v2/models/`

Use a text-to-image graph for a general model. Prefer, in order, **Z-Image Turbo** or **FLUX.1 schnell** for drafts, and **FLUX.1 dev**, **FLUX.1 Krea dev**, **Juggernaut XL**, or **Dreamshaper** for a final UI asset. Skip checkpoints whose names advertise adult content. This game's 2D needs are corporate UI, icons, map markers, and agent portraits.

Save finals under `assets/ui/` and record the model name and prompt in `assets/PROVENANCE.md`.

## 3D (Blender MCP)

Use the connected Blender MCP server to build a mesh the allowed libraries do not contain.

- Start with addon status and scene info.
- Look up shader nodes by type, never by name. Names are localized.
- Read enum identifiers from Blender before assigning them. Do not hardcode them.
- Set `scene.render.engine` inside `try/except TypeError` and read the valid engines from the error.
- Put material color on the shader node inputs. `material.diffuse_color` only affects the viewport.
- After import or generation, size the object from its world bounding box and place it on the ground. Imports arrive at arbitrary scale.
- Export GLB into `assets/models/` for original work, or into `assets/third-party/` when the source is a library pack.

`generate_3d` spends a credit. `generate_image` and `generate_video` cost money. Downloads through Poly Haven, Sketchfab, or Poly Pizza add a license this repo has not accepted. Do that work only when the user explicitly asks. Prefer a library piece labeled Not UE only, then an original Blender mesh.

## Build and test

Once the package exists:

```text
cargo fmt
cargo clippy -- -D warnings
cargo test
cargo run
```

Add the pure tests named in the design (economy, objective checker, destruction thresholds, path dirtying, permadeath, persuasion) in the same change as the system they cover. A windowed `cargo run` is the check for camera, picking, and anything that needs a GPU. Say so in the summary when that run did not happen.

This is a native game. Browser verification does not apply.

## How to change the code

- Match the surrounding module's style once code exists. Prefer the names in the design (`AppFlow`, `BuildingPiece`, `DrugLevels`, `IsometricRig`) so later phases can find them.
- Keep systems small and in the module that owns the component.
- Put new content in RON. A new mission file is the usual change for a new level.
- Comments explain a constraint the code cannot show, such as a Rapier collision group chosen to match the walkability sampler.
- Do not add a dependency for a problem the standard library, Bevy, or Rapier already solves.
- Do not introduce a second UI crate, a navmesh bake, or sparse voxel ground unless the design's condition for that work is true and the current phase calls for it.

## Git

The repo stays public. Commit on a branch. Do not force-push. Do not commit third-party bytes, secrets, license PDFs, or save files.

A commit that adds art or audio also adds the provenance or credit line. A commit that adds a system also adds the test the design names for that system, or states why the check is manual.

## Priority when documents disagree

1. A direct instruction from the user in the current session.
2. [SPEC.txt](SPEC.txt) for product behavior.
3. [requirements.md](requirements.md) for what "done" means.
4. [design.md](design.md) for structure and defaults.
5. This file for agent workflow.

If the spec and the requirements drift, update the requirements in the same change so they match the spec. If a design default blocks a requirement, change the design and record the new default in its key decisions table.
