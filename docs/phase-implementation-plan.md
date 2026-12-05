# Phase 1–4 implementation plan

Implements REQ-PHASE-1 through REQ-PHASE-4 from [requirements.md](../requirements.md), using the module layout and defaults in [design.md](../design.md). The asset-import plan is already on `main`. This plan starts the game.

The public repository stays free of purchased pack bytes. CC0 Kenney files already in the tree stay. New meshes in this plan are original glTF authored for this project. Purchased audio stays under `assets/third-party/` and is referenced, not committed.

## Pins

Confirmed on 2026-12-05 from the crates.io metadata for `bevy_rapier3d` 0.37.0: that crate depends on `bevy` 0.20. Use these pins. Leave Rapier's default features off. They pull the debug renderer, which asks for gizmo resources the headless tests do not install.

| Crate | Version |
| --- | --- |
| `bevy` | 0.20 |
| `bevy_rapier3d` | 0.37, default features off, feature `dim3` |
| `ron` | 0.12 |
| `serde` | 1 |

Rust edition stays 2024. Do not add a `LICENSE` file.

Bevy 0.17 and later use `Message`, `MessageWriter`, and `MessageReader` for buffered signals. Gameplay signals in this plan are messages. Observer `Event` types are not the channel between systems. If a symbol in this plan does not exist in the pinned docs, use the 0.20 name that does the same job and record it in the PR.

## Shape

One library, two binaries:

- `the-beautiful-syndicate` is the game and the shipping binary. `src/main.rs` calls `the_beautiful_syndicate::run()`.
- `check-imports` is the existing catalog checker, moved out of `src/main.rs` into `src/catalog.rs` and `src/bin/check_imports.rs`. Its tests stay. This is a default: the design named one binary before the catalog tool existed. The game keeps the design's binary name.

`src/main.rs` registers plugins in the design order and then does not change: DefaultPlugins, Rapier, assets, campaign, navigation, city, destruction, agents, combat, drugs, persuasion, AI, missions, camera, audio, presentation, UI.

`presentation` is the one module the design does not name. Rain, impact particles, and the particle cap live there so `ui.rs` stays screens and `audio.rs` stays buses.

Shared components, orders, and message structs live in `src/components.rs` and `src/events.rs`, created by PR 2. Later PRs add systems in their own files. They do not edit `src/main.rs`. A later PR may edit a module that an earlier PR created only after that earlier PR is merged.

`AppFlow` is `WorldMap`, `Briefing`, `Mission`, `Aftermath`. PR 2 starts the app in `Mission` with a flat ground plane so phase 1 is playable before the menus exist. PR 8 switches the startup state to `WorldMap`.

Simulation systems run in `FixedUpdate`. Input, camera, and UI run in `Update`.

Headless tests construct the app with `MinimalPlugins` plus the game plugins and Rapier. They do not open a window. Systems that need a GPU stay covered by the acceptance list below and by `cargo build --release`.

## Shared types (PR 2)

`src/components.rs` defines the structs later systems use. Fields match the design. No systems yet.

- `Health { current: f32, max: f32 }`
- `MaterialKind` enum: `Concrete`, `Glass`, `Metal`, `Composite`
- `PieceRole` enum: `Wall`, `Floor`, `Window`, `Beam`, `Roof`, `Door`, `Prop`
- `BuildingPiece { name: String, role: PieceRole, storey: i32 }`
- `Supports(Vec<Entity>)` filled after names resolve
- `Stance` enum: `Aggressive`, `Defensive`, `Follow`, `Hold`
- `DrugLevels { adrenaline, perception, intelligence }` each `0.0..=1.0`
- `MoveOrder { point: Vec3 }`, `AimOrder { point: Vec3 }`, `Firing`
- `Selection`, `SquadMember { id: String }`, `FollowLeader`
- `MissionTarget(String)`, `HasPersuadertron`, `Follower { owner: Entity }`, `PermanentAsset`
- `Vehicle`, `Seat`, `Civilian`, `Police`, `Hostile`
- `Door { cell: IVec2, open: bool }`
- `CommandeerOrder { vehicle: Entity }`
- `Storey(i32)` on building shell nodes that hide when the selection is below them

`src/events.rs` messages:

- `Damage { target: Entity, amount: f32 }`
- `Explosion { origin: Vec3, radius: f32, impulse: f32 }`
- `WalkDirty { min: IVec2, max: IVec2 }`
- `AlertPulse { amount: f32 }`

`src/ron_asset.rs` is a generic RON `AssetLoader`. Each plugin registers its own asset type. Tests may parse RON with `ron::from_str` and skip the asset server.

`CollapseEnabled(bool)` defaults to `false` in PR 5. PR 9 inserts `CollapseEnabled(true)` when a mission starts. The support graph and `apply_support_loss` exist in PR 5 either way.

`GroundCollider` is a trait with one implementation, the height-field builder. There is no voxel builder in this plan.

## Acceptance map

| Check | PR |
| --- | --- |
| Orthographic isometric camera holds a fixed angle | 3 |
| Left-click moves one agent or a selection of up to four | 3 |
| Right-click aims the selection | 3 |
| Agents collide with the ground and do not fall through it | 3 |
| Building loads from glTF pieces identified by node name | 5 |
| Damage below the heavy threshold swaps material or mesh | 5 |
| Damage that destroys a piece despawns it and spawns rigid-body debris | 5 |
| Explosion on a street changes walkable ground and leaves a crater collider | 5 |
| Civilians spawn and move on a schedule | 7 |
| Vehicles are dynamic rigid bodies and can be entered | 7 |
| Police move toward gunfire or an explosion | 7 |
| After a wall is removed, a new path crosses the opening | 6 and 7 |
| Select a territory, equip up to four agents, finish an objective, owner changes | 8 and 9 |
| Tax income and a revolt fixture | 4, committed by 8 |
| Dead agent is absent from the next briefing | 4 and 8 |
| Captured weapon reverse-engineers into a research unlock | 4 and 9 |
| Minimap shows the objective and one threat | 9 |
| Drug hotkeys change the three stats during a mission | 8 |
| All nine objective kinds load as data and the checker accepts them | 4 and 9 |
| Persuadertron: civilian becomes a temporary follower, VIP can become a permanent asset | 4 and 9 |
| Rain, impact particle cap, progressive collapse, audio manifest | 9 |

## Data files

Placeholder numbers live in RON. The acceptance tests pass their own fixtures into the pure functions. They do not lock the shipped numbers.

| File | Contents |
| --- | --- |
| `assets/data/economy.ron` | `base` income multiplier inputs, `revolt_at`, `unrest_gain`, `calm_per_tick` |
| `assets/data/drugs.ron` | inject step, decay per second, speed/spread/radius/persuasion/research multipliers |
| `assets/data/materials.ron` | `damaged_at` fraction per material, unsupported hit, floor/roof extra hit |
| `assets/data/perf.ron` | debris cap 128, civilian sim cap 200, police cap 24, one dirty chunk per tick |
| `assets/data/research.ron` | one node that unlocks a weapon |
| `assets/data/reverse_engineering.ron` | captured weapon id maps to that research node |
| `assets/data/roster.ron` | four living agents |
| `assets/data/territories.ron` | one territory, `harbor`, with a mission id and base income |
| `assets/data/corporations.ron` | player corp and one rival, each with a color |
| `assets/data/city.ron` | cell size, alert decay, police cap scale, despawn distance |
| `assets/data/schedules/harbor.ron` | one civilian shift: spawn, two waypoints, clock interval |
| `assets/data/lanes/harbor.ron` | one polyline of lane points and a target speed |
| `assets/data/missions/vertical_slice.ron` | facility destruction plus extraction, rain flag, one capture |
| `assets/data/missions/all_kinds.ron` | one objective of each of the nine kinds |
| `assets/data/buildings/facility.ron` | sidecar fields for the original glTF, keyed by node name |
| `assets/data/audio_manifest.ron` | source library id, creator, gitignored path. No audio bytes |
| `assets/data/palettes/harbor.ron` | base colors, neon accent, wet roughness |

`assets/models/facility.gltf` is an original glTF. Node names use `piece_bank_{role}_{index}` and `extras.tbs` carries health, material, supports, and storey. Include a wall, floor, window, beam, roof, and door across two storeys. One world unit is one metre. The building fits in about a 12 metre box. `assets/PROVENANCE.md` records tool `hand-authored glTF`, date `2026-12-05`, source `original phase-2 placeholder`.

Phase 1 agents are code-built capsules, as the design allows. The controller does not change if a later mesh replaces the visual.

Audio manifest rows point at files already listed in `assets/data/imports/third-party.tsv` (rain, one weapon shot, one UI click, one music loop). `CREDITS.md` names the creators. Missing files warn and do not crash.

## Behavior contracts

**Camera.** `IsometricRig` holds yaw 45, pitch 35, distance 40, ortho scale 12, and a focus point. `rig_transform` places a `Camera3d` with an orthographic projection. Yaw and pitch do not change at runtime. Focus eases toward the selection centroid. Wheel zoom clamps ortho scale to `6..=24`.

**Agents.** Up to four squad members. Left-click on an agent selects that agent. Shift-click toggles membership and never exceeds four. Left-click on the ground writes `MoveOrder` on the selection. Right-click writes `AimOrder` and `Firing` while the button is held. A new order of the same type replaces the old one. Stance hotkeys arrive in PR 8. Until then the stance is `Aggressive`. Movement uses a Rapier kinematic character controller. The ground is a static collider. A fixed-update test spawns one agent above the ground and asserts the capsule bottom stays above the collider after 30 steps.

**Combat.** On `Firing`, a Rapier ray from the agent toward `AimOrder.point` writes `Damage` to the first `Health` hit. Range, damage, and spread read weapon fields. Aggressive stance acquires the nearest `Hostile` inside range when no order is active. Defensive and Hold fire only when ordered or when a hostile is inside a short radius. Follow moves toward `FollowLeader`.

**Economy.** `tax_tick(territory, economy) -> (income, unrest, in_revolt)` uses `income = base_income * tax_rate` while unrest is below `revolt_at`, then adds `tax_rate * unrest_gain` and subtracts `calm_per_tick` when the territory is not the active mission. Crossing `revolt_at` sets revolt, zeroes income.

**Research.** Completing a node spends research points and records the unlock. Reverse engineering a captured item id marks the mapped node complete without spending points.

**Roster.** `briefing_roster` returns living agents only. Zero health sets `living = false`.

**Missions.** `evaluate(objectives, world) -> Outcome` is a pure function. Success when every required objective is met and one squad member is alive. Failure when every squad member is dead, or a required escort or kidnap target is dead. Kinds: assassination (target dead), persuasion (target persuaded), kidnapping (target inside the extraction volume), extraction (a living squad member inside the volume), facility destruction (tagged piece health is 0), area denial (destroyed count), escort (escort entity inside the zone and alive), data theft and weapon theft (item picked up). The world passed in is an in-memory struct, not the Bevy world, so the test does not need entities.

**Persuasion.** `persuade(intelligence, resistance, roll) -> bool`. On success a civilian or police record becomes a temporary follower. A VIP tagged recruitable becomes a permanent asset record. The roll is an argument so the test does not draw randomness.

**Drugs.** `inject` adds the step and clamps to 1. `decay` subtracts `decay_per_second * dt` and clamps to 0. Adrenaline multiplies move speed. The other two multipliers are stored on the agent for perception radius, persuasion, and research.

**Destruction.** Fraction above `damaged_at` stays intact. Above 0 and at or below `damaged_at` swaps to the damaged material. At 0 the piece is removed and debris bodies spawn until `DebrisBudget`. Over budget, the oldest settled body is removed and its cell stays blocked until the remaining lifetime expires. `apply_support_loss` damages pieces that listed the removed piece. An explosion lowers height in the inner cells, marks steep cells blocked, and asks the height-field builder for crater colliders.

**Navigation.** A cell is open when its surface is walk or street, slope is inside the limit, and no blocked flag is set. `astar` returns a path around a blocked cell. Opening that cell and marking it dirty changes the path. Hierarchical search uses chunk summaries for long paths and plain A* inside a chunk. Flow fields store a direction per cell for one goal. At most one dirty chunk rebuilds per fixed tick.

**City.** One civilian follows the harbor schedule waypoints by sampling the flow field. One vehicle is a dynamic rigid body that seeks the next lane point. `Commandeer` parents a squad member to the seat, disables the lane seek, and turns move orders into throttle along the order. Destroying the vehicle writes an impulse. `Alert` rises on `AlertPulse` and falls over time. Police state machine: Patrol, Alerted, Engage, Search, Patrol. Gunfire and explosions emit `AlertPulse`. A uniform grid indexes civilians and police. Door use toggles the door cell and writes `WalkDirty`.

**Campaign screens.** World map lists the territory tinted by owner color, income, unrest, and a revolt badge. Briefing shows living agents, at most four selectable, a weapon, a cybernetic, and three drug levels. Aftermath shows survivors, dead agents, funds, research, captures, and the territory owner. Entering aftermath writes `saves/campaign.ron` and commits the roster, funds, research, and owner. The save directory is gitignored.

**Hotkeys.** `1`, `2`, and `3` inject adrenaline, perception, and intelligence. `Q`, `W`, `E`, and `R` set Aggressive, Defensive, Follow, and Hold. `F` is persuader mode: the next right-click on a civilian, police officer, or VIP runs persuasion instead of a shot. `G` commandeers the nearest vehicle inside 3 metres. `T` toggles the nearest door inside 2 metres.

**Phase 4 mission.** Startup state is `WorldMap`. Choosing harbor opens briefing. Starting the mission spawns the facility, the squad at the drop point, one civilian on the schedule, one vehicle on the lane, and one police officer. Destroying `piece_bank_wall_0` meets facility destruction. A squad member inside the extraction volume meets extraction. Aftermath sets the owner to the player corp. Rain is on for this mission: capped particles, a wetness parameter, dimmer ambient light. The minimap draws the walk bounds, the extraction marker, and one hostile inside the perception radius. Impact particles use the same cap style as debris.

## PR plan

### PR 1: Record the phase implementation plan

- Files: `docs/phase-implementation-plan.md`
- Dependencies: none
- Description: Add this plan. No code.

### PR 2: Add the Bevy shell and keep the catalog binary

- Files: `Cargo.toml`, `Cargo.lock`, `src/lib.rs`, `src/main.rs`, `src/catalog.rs`, `src/bin/check_imports.rs`, `src/components.rs`, `src/events.rs`, `src/flow.rs`, `src/ron_asset.rs`, `src/camera.rs`, `src/agents.rs`, `src/combat.rs`, `src/drugs.rs`, `src/persuasion.rs`, `src/missions.rs`, `src/campaign.rs`, `src/city.rs`, `src/destruction.rs`, `src/navigation.rs`, `src/ai.rs`, `src/ui.rs`, `src/audio.rs`, `src/presentation.rs`, `src/assets.rs`
- Dependencies: none
- Description: Pin Bevy 0.20 and `bevy_rapier3d` 0.37. Move the catalog checker and its tests into the library and the `check-imports` binary. `run()` registers the plugins in design order plus `PresentationPlugin`. Domain modules are empty plugins. `AppFlow` defaults to `Mission`. Commit `Cargo.lock`. A headless test builds the app with `MinimalPlugins`, Rapier, and the game plugins, and runs one update. `cargo test` passes, including the existing catalog tests.

### PR 3: Phase 1 camera, agents, and aim

- Files: `src/camera.rs`, `src/agents.rs`, `src/combat.rs`
- Dependencies: PR 2
- Description: Implement the camera, capsule agents, selection, move, aim, and hitscan contracts. Spawn a static ground collider and up to four capsules when entering `Mission` only when no roster resource is loaded. PR 9 replaces that fallback with the roster drop. Tests cover `rig_transform` (orthographic, yaw 45, pitch 35), selection never exceeding four, order replacement, and the agent remaining on the ground after 30 fixed steps.

### PR 4: Campaign rules, drugs, objectives, and RON

- Files: `src/campaign.rs`, `src/drugs.rs`, `src/missions.rs`, `src/persuasion.rs`, `assets/data/economy.ron`, `assets/data/drugs.ron`, `assets/data/research.ron`, `assets/data/reverse_engineering.ron`, `assets/data/roster.ron`, `assets/data/territories.ron`, `assets/data/corporations.ron`, `assets/data/missions/vertical_slice.ron`, `assets/data/missions/all_kinds.ron`
- Dependencies: PR 2
- Description: Implement the pure economy, research, roster, drug, objective, and persuasion functions. Load the RON files in the matching plugins. Tests cover tax and revolt, each objective kind succeeding and failing, permadeath omitted from the briefing roster, reverse engineering, drug clamp and decay, and both persuasion outcomes.

### PR 5: Modular building, damage, debris, and craters

- Files: `src/destruction.rs`, `src/assets.rs`, `assets/models/facility.gltf`, `assets/data/materials.ron`, `assets/data/buildings/facility.ron`, `assets/data/perf.ron`, `assets/PROVENANCE.md`
- Dependencies: PR 2
- Description: Import `piece_` nodes into entities with health, material, role, and supports. Apply the damage thresholds, debris budget, and crater height edits. `apply_support_loss` is tested and the collapse system runs only while `CollapseEnabled` is true. The default is false. Tests cover the intact, damaged, and destroyed thresholds, support damage, the debris cap, and a crater cell becoming blocked.

### PR 6: Walkability grid and pathfinding

- Files: `src/navigation.rs`
- Dependencies: PR 2
- Description: Implement the grid, A*, chunk summaries, flow fields, and one dirty chunk per tick. Tests cover a blocked cell changing an A* path and a dirty open cell changing it back.

### PR 7: Living city

- Files: `src/city.rs`, `src/ai.rs`, `assets/data/city.ron`, `assets/data/schedules/harbor.ron`, `assets/data/lanes/harbor.ron`
- Dependencies: PR 3, PR 5, PR 6
- Description: Spawn one civilian on the harbor schedule, one dynamic vehicle, and police that follow the state machine toward an alert. `commandeer(agent, vehicle)` parents the agent to the seat and disables lane seek. The `G` key that inserts `CommandeerOrder` is PR 9. Index civilians and police in a uniform grid. Using a door toggles its cell. Removing a wall or opening a door writes `WalkDirty`, and a repath crosses the opened cell. The facility's two storeys are walkable cells. Tests cover the police transition into Alerted, the schedule spawning one civilian, commandeer disabling lane seek, and the repath.

### PR 8: World map, briefing, aftermath, and hotkeys

- Files: `src/ui.rs`, `src/flow.rs`, `src/campaign.rs`, `src/drugs.rs`, `src/agents.rs`
- Dependencies: PR 3, PR 4
- Description: Startup state becomes `WorldMap`. The four screens and the mission HUD meet the UI contract. Drug and stance hotkeys write the components. Aftermath, and leaving the world map, commit tax, roster, and ownership through the PR 4 functions and write `saves/campaign.ron`. A test drives the pure commit function: a successful report claims the territory and drops a dead agent from the next roster. UI widgets are asserted by the text and marker components they spawn in a headless app, not by pixels.

### PR 9: Mission content, persuader, minimap, and polish

- Files: `src/missions.rs`, `src/persuasion.rs`, `src/ui.rs`, `src/presentation.rs`, `src/audio.rs`, `src/destruction.rs`, `assets/data/audio_manifest.ron`, `assets/data/palettes/harbor.ron`, `CREDITS.md`, `README.md`, `AGENTS.md`
- Dependencies: PR 5, PR 7, PR 8
- Description: Entering `Mission` spawns the vertical slice from the roster and removes the phase 1 fallback squad. The objective checker runs on the live mission. Persuader mode, the `G` commandeer binding, and door use are on. The minimap, rain, impact particles, and `CollapseEnabled(true)` are on. Building materials sample `assets/data/palettes/harbor.ron`. Shell nodes above the selected agent's storey hide, and the orthographic camera does not change. The audio plugin reads the manifest and warns when a gitignored file is absent. `README.md` and `AGENTS.md` say the game binary covers phases 1–4 and that `check-imports` remains the catalog tool. Tests cover a headless mission step where destroying the tagged piece and standing in the extraction volume produces success, and a persuasion success that marks a recruitable VIP as a permanent asset.

PR 3, PR 4, PR 5, and PR 6 do not share files. Implement them in parallel after PR 2 merges. PR 7 waits for PR 3, PR 5, and PR 6. PR 8 waits for PR 3 and PR 4, so it can run in parallel with PR 7. PR 9 waits for PR 5, PR 7, and PR 8.

## Shipping binary

After PR 9 is merged:

```text
cargo test
cargo build --release
```

The shipping binary is `target/release/the-beautiful-syndicate.exe`. It is the Bevy game. `target/release/check-imports.exe` still checks the import catalogs. Run it with `TBS_REQUIRE_LOCAL=1` when the local third-party files are on disk.

A windowed playthrough is manual. The automated bar is `cargo test` and a release build.

## Review

Reviewed against REQ-PHASE-1..4, the acceptance checks in requirements.md section 15, the design module list, and the license boundary before implementation.

| Finding | Resolution |
| --- | --- |
| The current binary is the catalog checker, and the design names one game binary. | The game takes `the-beautiful-syndicate`. The checker moves to `check-imports`. |
| `bevy_rapier3d` 0.37 might not track Bevy 0.20. | Crates.io metadata for 0.37.0 depends on `bevy` 0.20. Pin both. |
| Parallel PRs would collide in `main.rs`. | PR 2 registers every plugin. Later PRs edit their own modules. |
| Buffered Bevy signals changed name. | Use `Message` and `MessageWriter`. |
| Kenney city kits are CC0 but their nodes have no `extras.tbs`. | The acceptance building is an original `facility.gltf`. Kenney files stay unused by these systems. |
| REQ-DES-6 asks for sparse voxels. | The design defers the voxel builder. This plan ships the trait and the height-field builder only. |
| Progressive collapse is phase 4, and the support graph is phase 2. | `apply_support_loss` lands in PR 5. The system stays off until PR 9. |
| Phase 1 agents are not glTF, and REQ-VIS-2 names glTF agents. | The design's phase 1 placeholder is the code capsule. Buildings, debris boxes, and the vehicle are glTF or code meshes as specified. The vehicle is a code mesh on a dynamic body so phase 3 does not wait on another pack. |
| Audio bytes must not be committed. | The manifest stores paths. `CREDITS.md` stores creators. |
| `Cargo.lock` was left untracked by the catalog tool. | PR 2 commits it with the game dependencies. |
| README and AGENTS still say there is no game crate. | PR 9 updates both after the loop exists. |
| A Bevy window cannot be the CI playthrough. | Headless tests cover the acceptance rules. The release build is the shipping check. |
| Phase 1 fallback squad would double-spawn once the roster exists. | The fallback runs only when no roster is loaded. PR 9 spawns the roster and does not spawn the fallback. |
| Interiors and roof hiding are requirements and were not assigned. | The facility has two storeys. PR 7 toggles door cells. PR 9 hides shell nodes above the selected storey without changing the projection. |
| Commandeer input and city logic would land in one file from two PRs. | PR 7 owns `commandeer`. PR 9 binds `G` to `CommandeerOrder`. |
| Leaving the world map must save, not only aftermath. | PR 8 writes `saves/campaign.ron` on aftermath and when leaving the world map. |

No open review issues remain.
