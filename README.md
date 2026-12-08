# The Beautiful Syndicate

Isometric real-time tactics. You are an executive of a megacorporation. Governments exist and barely matter. You send a squad of up to four augmented agents into a city, take a territory, and live with the tax, the research, and the agents who did not come back.

The tone is rain, neon, and dense streets. Combat, the Persuadertron, and collateral damage are all legitimate tools.

This repository is public: https://github.com/beknar/the-beautiful-syndicate

## Status

The `graphics` branch opens on a city block instead of the world map: the Warrior walks there with the mouse or WASD, and R toggles run. The Weapon buttons at the bottom left, or keys 1 and 2, equip the pistol or the rifle; right click locks a range target and left click fires the equipped gun at it, and Space fires straight ahead. Walking or running, she keeps moving while she shoots and turns her torso toward a locked target. Moving away from a locked target in range, she backs off facing it, so she can retreat while firing; right click the target again to unlock it and turn round. The game binary otherwise covers phases 1 through 4: the isometric squad, modular destruction, the harbor city, and the campaign loop from world map to aftermath. Off that branch, the window starts on the world map. Enter, or the button on the panel, opens the briefing and then the mission. The mission uses Kenney characters and streets, plays the audio manifest, and draws a minimap. The release exe resolves that asset folder from the project tree, so launching it from `target/release` still loads the meshes. `check-imports` remains the catalog tool. It checks the import tables and does not start the game.

```text
cargo test
cargo build --release
cargo run --release
```

The release game is `target/release/the-beautiful-syndicate`. Windowed play is the check for the camera and the mouse. Headless `cargo test` covers the rules.

To inspect a model and its animation clips, run `python tools/model-viewer/serve.py --open`. It is a three.js page on `127.0.0.1:8765` that lists every `.glb` under `assets/`, including the gitignored exports, and plays, scrubs, and slows each clip, with the game's orthographic camera angle as one view.

The Warrior's shot clips are generated, not hand-keyed. `node tools/fire-clips/build_fire_clips.js` writes the gitignored `assets/third-party/combat/fire.glb`: `pistol_shot` (an isosceles stance), `rifle_shot` (a standing rifle position), `rifle_shot_move` (the rifle square to the target, played over the legs of a walk or run), and `knife_stab_1..3` retargeted from `MartialArtist3.glb`. It prints the rifle grip that `gun_grip` in `src/combat/range.rs` and the model viewer must match. `node tools/fire-clips/build_magazine.js` writes the committed `assets/models/rifle_magazine.glb`, and `node tools/fire-clips/fix_rifle_material.js` gives the exported rifle its gunmetal material.

## Documents

| Document | Role |
| --- | --- |
| [SPEC.txt](SPEC.txt) | Source brief: fantasy, systems, technology, asset locations. |
| [requirements.md](requirements.md) | Testable requirements and phase acceptance checks. |
| [design.md](design.md) | Module layout, data, simulation, and the defaults the spec left open. |
| [AGENTS.md](AGENTS.md) | Workflow for coding agents: stack, assets, tests, and git rules. |

When the spec changes, update the requirements in the same change.

## Technology

- Language: Rust
- Engine: [Bevy](https://bevyengine.org/) 0.20
- Physics: [`bevy_rapier3d`](https://rapier.rs/) 0.37, after confirming it tracks that Bevy release
- Models: glTF / GLB

The design records the exact pins and what to do if the Rapier crate's Bevy dependency differs.

## Gameplay

1. **World map.** Choose a territory. Owned territories pay tax. Tax them too hard and they revolt.
2. **Briefing.** Pick up to four agents. Equip weapons and cybernetics. Set Adrenaline, Perception, and Intelligence.
3. **Mission.** Drop into the city. Move with the left mouse button, aim and fire with the right. Complete the objective in real time.
4. **Aftermath.** Claim the territory, collect funds and research, and return survivors to storage. The dead stay dead.

Missions cover assassination, persuasion, kidnapping, extraction, facility destruction, area denial, escort, and theft of data or weapons. Cities keep their own schedules: civilians, traffic, and police. Buildings are modular and can be broken. Debris blocks paths, and the squad paths around it.

## Building

Rust edition 2024. `cargo` is the build. The game crate is `the-beautiful-syndicate`, and the catalog binary is `check-imports`.

```text
cargo fmt
cargo clippy -- -D warnings
cargo test
cargo run
```

## Assets

Purchased art and audio stay on the local machine under `I:\game assets`. They are not part of this repository. The 3D packs this game may draw from are classified in [all3dassets.md](https://github.com/beknar/claude-ue5/blob/main/docs/all3dassets.md). Use rows labeled **Not UE only**. Audio evidence is inventoried in [third-party-audio-survey.md](https://github.com/beknar/tbc-rust/blob/main/docs/third-party-audio-survey.md). That survey is not a license and does not permit uploading the clips.

Original UI and original meshes made for this game can live in the repo, with a provenance note. Converted library files belong in a gitignored local folder, described in [design.md](design.md).

2D images that the libraries do not include are made on the local Invoke server at `http://192.168.1.35:9090/`. New 3D pieces are made in the local Blender install.

## License

The source license has not been chosen. Third-party asset licenses are separate and are not granted by cloning this repo.

## Contributing

Humans and agents follow [AGENTS.md](AGENTS.md). Implement the current phase, keep third-party bytes out of commits, and extend the game with data files when the design already names a data file for that content.
