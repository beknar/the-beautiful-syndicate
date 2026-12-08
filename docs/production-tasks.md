# Production tasks

Tracked work to turn the phase 1–4 build into a Syndicate-style squad game. Source: the repository analysis of 2026-12-07 on the `graphics` branch. Check a box in the same change that finishes the work. Add a line under the task when a decision changes its scope.

Status keys: `[ ]` open, `[~]` in progress, `[x]` done.

## 1. One game, not two

`run()` on `graphics` starts the city-block prototype only. `add_game_plugins` (world map, briefing, mission) runs in tests. The prototype re-implemented collision, shooting, doors, and building layout beside the campaign systems.

- [x] **1a. Move `src/graphics.rs` into the owning modules.** Behavior unchanged. Camera code to `camera::block`, the walker to `agents::walker`, clips to `agents::animation`, the warrior body and stand-ins to `agents::body`, street and building shells to `city::block`, furniture to `city::interiors`, range targets, guns, and tracers to `combat::range`, the x-ray silhouette to `presentation::xray`, and the hint line to `ui::block_hud`. `CityBlockPlugin` in `lib.rs` keeps the old schedule order.
- [ ] **1b. Replace hand-written collision with Rapier and the walkability grid.** Retire `collide_move` / `push_volumes` and `shot_stop` in favor of the kinematic character controller, static colliders on the shell walls, and Rapier rays. Door toggles write `WalkDirty`.
- [ ] **1c. Move the block layout into RON.** `city_pieces`, `building_shells`, `kit_spec`, and `interior_props` become a sidecar under `assets/data/` keyed by vault mesh name, with source paths so the export can be repeated.
- [x] **1d. Load the Warrior from the project.** `Warrior3.glb` is copied into gitignored `assets/third-party/warrior/` from `claude-ue5 project assets\ai models` (an approved folder) and loads through the normal asset folder. The hardcoded `E:\code\tbc-rust\...` asset source is gone. Missing files still warn and fall back to the stand-in.
- [ ] **1e. Run the campaign flow with the block visuals.** One `run()`. World map → briefing → mission in the city block, the squad using the animated body (with `NoFrustumCulling`, which the Warrior proves works for skinning).

## 2. Wire the tested systems into the running game

- [ ] **2a. Explosions.** A weapon or charge writes `Explosion`. Damage falloff, Rapier impulse, crater, alert.
- [ ] **2b. Rigid-body debris.** `spawn_debris` creates Rapier bodies under `DebrisBudget`, not only bookkeeping. Destroyed pieces lose their collider.
- [ ] **2c. Navigation in play.** Destruction, doors, and settled debris write `WalkDirty`. The grid rebuilds one dirty chunk per tick.
- [ ] **2d. Agents pathfind.** `MoveOrder` runs `hierarchical_astar` and follows waypoints. Repath when the path crosses a dirty cell.
- [ ] **2e. Police that act.** Update `PoliceMind.distance` and `line_of_sight` each tick, give police `Health`, a body, movement along the grid, and the shared fire components.

## 3. Data, not constants

- [ ] **3a. Weapons in RON.** Range, damage, rate, spread, ammo, splash, hitscan or projectile. Replace `HITSCAN_DAMAGE`, `ACQUIRE_RANGE`, and the range-test `LOCK_RANGE` / `SHOOT_RANGE`.
- [ ] **3b. Drugs drive the body.** Move speed, aim spread, perception radius, and persuasion read the `drugs.ron` multipliers.

## 4. Asset hygiene

- [~] **4a. Record the graphics-branch exports.** `assets/third-party/{city-block,interiors,combat}` get rows in `assets/data/imports/third-party.tsv` (source path, node names, scale) and a check against the 3D classification. The warrior rows are in.
- [x] **4b. Confirm the Warrior's source and license.** The same file is in `claude-ue5 project assets\ai models`, licensed CC BY 4.0 by its README. Credited in `CREDITS.md`. The asset survey had set that set aside for look; the graphics branch uses it as the stand-in agent body.

## 5. Squad play

- [ ] **5a. Box and group selection,** formation moves, a per-agent HUD.
- [ ] **5b. Weapon roster:** pistol, SMG, minigun, flamer, gauss, laser, with feel tuned in data.
- [ ] **5c. Rival agents** with perception, line of sight, and death states.
- [ ] **5d. Crowds:** civilians toward the 200 simulated cap on flow fields and the spatial grid, fleeing on witness events.
- [ ] **5e. Persuadertron loop:** growing follower crowds, followers picking up dropped weapons.
- [ ] **5f. Drivable vehicles** as a primary control path.

## 6. Presentation

- [ ] **6a. Hit and death feedback,** impact particles, explosion effects.
- [ ] **6b. Rain and neon** per district palette.

## 7. Content and campaign

- [ ] **7a. Territories and missions** beyond the harbor (owner to decide count and map).
- [ ] **7b. Rival corporations** on the world map.
- [ ] **7c. Campaign ending condition** (open item in requirements).
