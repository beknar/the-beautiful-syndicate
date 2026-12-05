# Design

Engineering design for The Beautiful Syndicate. It implements [requirements.md](requirements.md). Product rules stay in the requirements. Choices below are engineering defaults made so an implementer can start. Each default is labeled. Where the spec allows two techniques, this document picks one and says why.

## 1. Shape of the program

One Cargo package, one binary, modules split by domain. The first playable build is small enough that a workspace of many crates would only add path wiring. A module graduates to its own crate when its public API is stable and its tests dominate compile time.

```text
the-beautiful-syndicate/
  Cargo.toml
  src/
    main.rs                 # plugin registration and the app state machine
    camera.rs
    agents.rs               # selection, orders, stances, character bodies
    combat.rs
    drugs.rs
    persuasion.rs
    missions.rs
    campaign.rs             # world map, tax, research, roster, saves
    city.rs                 # schedules, traffic, police alert
    destruction.rs
    navigation.rs
    ai.rs
    ui.rs
    audio.rs
    assets.rs               # glTF piece import and naming
  assets/                   # original files only; see section 11
  assets/data/              # RON missions, research, territories, palettes
  saves/                    # gitignored campaign saves
```

`main.rs` adds plugins in this order: default Bevy plugins, Rapier, assets, campaign, navigation, city, destruction, agents, combat, drugs, persuasion, AI, missions, camera, audio, UI. Simulation systems run in `FixedUpdate`. Input, camera, and UI run in `Update`.

The app state is a Bevy `States` enum:

```text
AppFlow::{WorldMap, Briefing, Mission, Aftermath}
```

Campaign resources live for the whole process. Mission entities are spawned on enter to `Mission` and despawned on exit. The aftermath screen reads a `MissionReport` resource written by the mission systems, then commits roster, funds, research, and territory ownership.

**Default:** Bevy 0.20 and `bevy_rapier3d` 0.37. Confirm that 0.37 declares a dependency on Bevy 0.20 before the first `Cargo.toml`. If it does not, pin the newest `bevy_rapier3d` that does. Rust edition 2024.

**Default:** content files are [RON](https://github.com/ron-rs/ron). They diff cleanly and load through Bevy's asset system with a small serde type per file. JSON is reserved for interchange with external tools.

## 2. Key decisions

| Decision | Choice | Why |
| --- | --- | --- |
| UI toolkit | Bevy UI | REQ-UI-1 allows Bevy UI or another crate. One toolkit keeps input and cameras in the same schedule. Revisit only if a concrete widget cannot be built. |
| Agent bodies | Rapier kinematic character controller | REQ-CTL-1 allows a character controller or a kinematic body. The controller provides ground snap and step offset. Vehicles and debris stay dynamic rigid bodies. |
| Crowd navigation | Walkability grid plus flow fields | REQ-AI-1 allows a grid or a navmesh. Craters and breached walls are local tile edits. Flow fields serve REQ-AI-2 for crowds. Long agent paths use hierarchical chunks of the same grid. A navmesh bake is a later optimization if interiors outgrow the grid. |
| Ground destruction | Height or tile edits first | REQ-DES-5 is the common path. Sparse voxel colliders (REQ-DES-6) wait until a crater cannot be represented as tiles. |
| Building metadata | glTF node name plus `extras` | The spec identifies pieces by hierarchy and node name. `extras` carry health, material, and supports inside project-authored files. Third-party files keep a sidecar RON so the library file stays untouched. |
| Persistence | One RON save per campaign | The loop requires territories, funds, research, and living agents to survive a restart. |
| Third-party bytes | Local export folder, gitignored | REQ-ASSET-6. The public repo cannot hold Fab, marketplace, or bundle files. |
| Players | One local player | The spec describes one executive. There is no networking crate. |

## 3. Campaign data

RON files under `assets/data/` are the authored canon. The save file stores the player's divergence from that canon.

```text
TerritoryId, CorpId, AgentId, ItemId, ResearchId, MissionId   // newtypes over u32 or a string slug
```

**Territory** (authored): id, display name, district palette id, map position, adjacent territory ids, base income, mission id.

**Territory state** (saved): owner corp, tax rate, unrest, in revolt.

**Tax, default formula, data-driven.** Income per tick on the world map is `base_income * tax_rate` while `unrest` is below `revolt_at`. Each tick adds `tax_rate * unrest_gain` to unrest and subtracts `calm_per_tick` while the territory is not selected for a mission. Crossing `revolt_at` sets `in_revolt`, zeroes income, and flags the territory for a revolt mission the player did not schedule. Constants live in `assets/data/economy.ron`. The acceptance fixture in the requirements is a test of this function, not a promise about the shipped numbers.

**Roster.** An `AgentRecord` holds id, name, living flag, equipped weapon, equipped cybernetics, and the drug levels last set at briefing. Permanent death clears `living` and removes the record from the briefing list. The body is not recycled.

**Research.** A node has id, cost in research points, prerequisites, and an unlock enum: `Weapon(ItemId)`, `Cybernetic(ItemId)`, or `DrugFormula(ItemId)`. Points are awarded by the mission report. A node whose unlock is already owned through reverse-engineering is marked complete.

**Reverse engineering.** A mission can list `captures: [ItemId]`. On success the report adds those items to `captured`. A captured item maps through `assets/data/reverse_engineering.ron` to a research node or a gear grant. The briefing can equip granted gear.

**Corporations.** Authored list of corp id, name, and color. The player corp is one entry. The world map tints each territory with its owner's color (REQ-UI-5). Rival squads in a mission use the defending corp id.

**Save.** `saves/campaign.ron` contains funds, research points, completed research ids, roster, territory states, and inventory. The directory is gitignored. Writing happens on entering `Aftermath` and when the player leaves the world map.

## 4. Missions

A mission file is a Bevy asset:

```text
Mission {
  id, territory_id, briefing_text,
  objectives: [Objective],
  drops: [Vec3],                 // squad entry points
  captures: [ItemId],
  rewards: { funds, research },
}
Objective {
  id,
  kind: Assassination | Persuasion | Kidnapping | Extraction
      | FacilityDestruction | AreaDenial | Escort
      | DataTheft | WeaponTheft,
  target: EntityRef,             // slug resolved to an entity at spawn
  count,                         // area denial and multi-target
  required: bool,
}
```

`EntityRef` is a slug on a marker component (`MissionTarget("vip_kane")`), resolved when the city finishes spawning. The checker is one system: it reads objective kind and target state (dead, persuaded, inside the extraction volume, piece destroyed, escorted entity inside the zone, item picked up). Success when every `required` objective is met and at least one squad member is alive. Failure when every squad member is dead, or when a required escort or kidnap target is dead.

The briefing UI writes `SquadLoadout { agents: [AgentId; 1..=4], drugs }` before transitioning to `Mission`. The mission spawns one entity per selected living agent at `drops`.

## 5. Agents, input, and stances

**Selection.** Left-click on an agent selects that agent. Left-click on ground with a selection issues `MoveTo { point }` to every selected agent. A modifier held while clicking agents adds or removes them from the selection. The selection never exceeds the spawned squad.

**Fire.** Right-click on a point or an entity issues `AimAt { point }` and sets `Firing` on the selection while the button is held. The combat system raycasts from the agent toward that point on a fixed tick.

**Stances** are a component, switched by hotkey (REQ-UI-4) for the selection:

| Stance | Behavior |
| --- | --- |
| Aggressive | Complete the current order, then acquire the nearest hostile in weapon range. |
| Defensive | Hold fire until a hostile enters a short radius or the player right-clicks. |
| Follow | Move toward the current follow leader (the first selected agent, or the last agent the player directly moved). |
| Hold | Stay at the current position. Face `AimAt` and fire when ordered or when a hostile enters weapon range. |

Orders are components, not an event bus that systems can miss: `MoveOrder`, `AimOrder`, `Stance`. A new order of the same type replaces the old one.

**Body.** Each agent has a Rapier kinematic character controller, a collider sized to the glTF bounds, and a visual child loaded from the agent glTF. Movement speed, turn rate, and weapon spread read modifiers from the drug component.

**Placeholder.** Phase 1 uses a capsule mesh generated in code so the phase does not wait on a character glTF. The capsule is replaced by a library or Blender model without changing the controller.

## 6. Drugs

```text
DrugLevels { adrenaline, perception, intelligence }  // 0.0 ..= 1.0
```

The briefing sets the starting levels. Mission hotkeys add a step from `assets/data/drugs.ron` and clamp to 1. Levels decay per second by a value in that file. Effects are multipliers, also in that file, so the curves can change without code:

- Adrenaline multiplies move speed and spreads aim.
- Perception multiplies aim tightness and the radius at which hostiles appear on the minimap.
- Intelligence multiplies Persuadertron success chance and research points on a successful capture.

These mappings are defaults. The file is the place to retune them.

## 7. Persuadertron

A cybernetic item flags an agent with `HasPersuadertron`. Right-click on a civilian, police officer, or VIP while the persuader mode hotkey is held runs a check instead of a shot.

The check uses the agent's Intelligence and a per-target resistance on the target. On success:

- Civilians and police gain `Follower { owner, until: mission end }` and path toward the owner. They are temporary.
- A VIP whose objective kind is `Persuasion`, or who is tagged `Recruitable` in data, gains `PermanentAsset`. On mission success the aftermath copies them into storage as an agent or as a campaign asset record. A kidnapped VIP (`Kidnapping`) is a follower who must reach the extraction volume and is not recruited unless also tagged.

Followers use the same walkability grid as civilians. They are valid collateral victims (REQ-CITY-4).

## 8. Combat

Weapons are data: projectile or hitscan, damage, range, rate, spread. Hitscan is a Rapier ray. Projectiles are entities with a velocity and a sensor collider. Both apply a `Damage { amount, kind }` event to the first health component on the hit entity: agent, civilian, police, vehicle, or building piece.

An explosion is a sphere query. It applies damage by distance and a Rapier impulse to dynamic bodies (REQ-DES-7). The same query notifies destruction and navigation.

Rival agents and police share the agent body and the weapon components. Their orders come from AI, the player's from input.

## 9. City

**Clock.** A `CityClock` resource advances during `Mission`. Schedules in RON list shifts: spawn point, route spline or waypoint list, and the clock interval. A spawner maintains the count for the active shift. Despawning happens at route end or when the shift closes, and only for civilians who are off camera beyond a distance in `city.ron`.

**Civilians** are kinematic character controllers with a cheap visual. They follow a flow field toward the current waypoint. They are not dynamic rigid bodies.

**Traffic.** Lane polylines in the city glTF (or a sidecar) carry vehicles. A vehicle is a dynamic rigid body with a controller that seeks the next lane point at a target speed. The player action `Commandeer` on an occupied or empty vehicle parents a squad member to a seat marker, disables the lane controller, and routes move orders into throttle and steer. Destroying the vehicle's health applies an impulse and enables debris (REQ-CITY-2).

**Police.** A global `Alert` rises when combat emits gunfire, an explosion, or a civilian witness event, and falls over time. Stations listed in the city data release police up to a cap that scales with alert. Police AI is the state machine in section 10.

**Interiors.** A building scene contains floor nodes on named storeys. Door pieces are building pieces that also toggle a walkability cell from blocked to open when the player uses them. The camera stays isometric. Near clip and a per-storey hide-roof flag hide the shell above the storey that contains the selected agent, so the interior floor is visible. Depth sorting is the 3D camera (REQ-VIS-4).

**Spatial partition.** A uniform grid over the city, cell size in `city.ron`, indexes civilians and police. Systems that look for neighbors (alert witnesses, crowd avoidance, persuader targeting) query the cell and its neighbors (REQ-PERF-1).

## 10. AI

Police and rival agents share one state machine. Weights differ by data.

```text
Patrol -> Alerted -> Engage -> Search -> Patrol
```

- Patrol follows a waypoint loop.
- Alerted starts on a witness, gunshot, or alert level above the unit's threshold, and paths toward the last known point.
- Engage starts inside weapon range with line of sight, and uses the same fire components as the player.
- Search lasts a fixed time after line of sight breaks, then returns to patrol.

Civilians have no combat state. On a witness event they add alert and retarget their flow field to a flee point authored on the schedule.

Path requests read the walkability grid. Agents use hierarchical A* on chunk summaries for long moves and plain A* inside the current chunk. Crowds sample a flow field that the navigation plugin rebuilds for the active set of crowd goals. The field rebuild is batched: a dirty region is expanded to its chunk and rebuilt across fixed ticks, or on a background task whose result swaps in the next tick (REQ-PERF-3).

## 11. Destruction and navigation

### Piece identity

Project-authored glTF nodes:

```text
name:   piece_{building}_{role}_{index}
role:   wall | floor | window | beam | roof | door | prop
extras.tbs:
  health: f32
  material: concrete | glass | metal | composite
  damaged_scene: "pieces/wall_damaged.glb"    # optional
  supports: ["piece_bank_beam_0"]             # node names this piece holds up
```

Import creates one entity per node that carries `extras.tbs` or the `piece_` prefix. The entity gets `Health`, `MaterialKind`, `BuildingPiece`, a mesh collider, and `Supports(Vec<Entity>)` after names resolve.

Third-party glTF is not rewritten. `assets/data/buildings/{id}.ron` lists the same fields keyed by node name. The library file stays on disk outside git. The RON file is original data and is committed.

### Damage response

| Piece health | Response |
| --- | --- |
| Above `damaged_at` (default 0.5 of max) | Intact mesh and collider. |
| Above 0 and at or below `damaged_at` | Swap to `damaged_scene`, or swap the material to the district damaged variant when no scene is set (REQ-DES-2). |
| At 0 | Despawn the piece. Spawn debris (REQ-DES-3). Notify supports (REQ-DES-4). Mark navigation dirty (REQ-DES-8). |

`damaged_at` is per material in `assets/data/materials.ron`.

Debris prefabs are glTF fragments when the piece names them, otherwise a few box colliders with a simple mesh. Each debris body is a dynamic rigid body with a lifetime and a collision group that blocks the walkability sampler. A resource `DebrisBudget` caps live debris (REQ-PERF-2). Over budget, the oldest settled body is removed and its cell stays blocked until the lifetime that was left on it expires, so a removed visual does not silently reopen a path in the same frame.

### Collapse

When a piece is removed, every piece that lists it in `supports` receives an unsupported impulse and a health hit from `materials.ron`. A piece whose supporting set becomes empty and whose role is `floor` or `roof` takes a larger hit, which pulls neighbors down across subsequent ticks. This is progressive collapse, implemented as health and forces, not as a pre-authored animation.

### Ground

The street is a grid of cells with a height and a surface flag (`street`, `walk`, `blocked`, `water`). An explosion whose footprint intersects the ground lowers height in the inner cells, sets `blocked` where the slope exceeds a walk limit, and spawns crater colliders that match the new height (REQ-DES-5). The sparse voxel path is a second collider builder behind a trait `GroundCollider`. Phase 2 ships the height-field builder only. The voxel builder lands when a content case needs a hole the height field cannot describe.

### Walkability

The grid is the navigation source of truth. A cell is open when its surface is walkable, its slope is inside the limit, and no building collider or settled debris covers it. Dirty rectangles come from destruction, doors, and debris settle events. Agents and civilians repath when their current path crosses a dirty cell.

## 12. Camera

`IsometricRig` is a resource:

```text
yaw_degrees: 45
pitch_degrees: 35      # elevation above the horizontal
distance:    40
ortho_scale: 12
focus:       Vec3      # slides toward the selection centroid
```

The camera entity is a `Camera3d` with an orthographic projection. Its transform is computed from `focus`, yaw, pitch, and distance each frame. The player does not orbit. Pitch and yaw stay at the rig values so the angle remains the fixed Syndicate view (REQ-VIS-1). `focus` eases toward the average position of the selection, clamped to the mission bounds. `ortho_scale` has a short zoom range for readability inside interiors.

35 degrees of elevation and 45 degrees of yaw are the starting angle. They live on the resource so a playtest can retune them without a code change.

Roof hiding (section 9) is a visibility flag on storey nodes. It does not change the projection.

## 13. Presentation

District palettes are RON: a handful of base colors, a neon accent, and a wet-road roughness range. Building materials instance from those colors at load, which keeps a district inside a limited palette (REQ-VIS-3).

Weather in phase 4 is a mission or district flag: rain particles, a wetness parameter on the road material, and a dimmed ambient light. Particles for impacts and explosions use the same cap style as debris so a firefight does not spawn unbounded entities.

Audio is a phase 4 system with three buses: music, effects, voice. Clips are local exports listed in `assets/data/audio_manifest.ron` by source library id from the audio survey, creator, and the gitignored file path. The manifest and a `CREDITS.md` entry are committed. The clip bytes are not.

## 14. User interface

Bevy UI, one screen per `AppFlow`, plus a mission HUD that is spawned with the mission.

- **World map:** territories as colored markers, owner legend, income, unrest, revolt badge.
- **Briefing:** roster of living agents (at most four selectable), weapon, cybernetic, three drug sliders.
- **HUD:** per selected agent, health and the three drug values (REQ-UI-2). Stance buttons and drug hotkeys (REQ-UI-4). Minimap of the walkability bounds with objective markers and threat dots for hostiles inside the perception radius (REQ-UI-3).
- **Aftermath:** killed and surviving agents, funds, research, captures, territory claimed or revolt started.

The corporate look is flat panels, a narrow type ramp, and the player corp color as the accent. Fonts come from `I:\game assets\fonts` when the local license allows, otherwise from a font generated or licensed for this project and stored as an original asset.

## 15. Asset pipeline

```text
I:\game assets\...          read-only libraries
        |  Blender export of the needed pieces
        v
assets/third-party/         gitignored GLB, textures, audio
        |
        v
Bevy AssetServer at runtime

http://192.168.1.35:9090/   Invoke, 2D UI and portraits
local Blender MCP           original meshes the libraries lack
        |
        v
assets/ui/  assets/models/  committed, with a provenance note
```

Rules:

- Graphical 3D sources are only the two directories in REQ-ASSET-2.
- Before an export, the pack's row in [all3dassets.md](https://github.com/beknar/claude-ue5/blob/main/docs/all3dassets.md) must read **Not UE only**. Unknown rows include engine mannequins and bundled starter content. Those stay in the library.
- Audio sources follow REQ-ASSET-3 and the [audio survey](https://github.com/beknar/tbc-rust/blob/main/docs/third-party-audio-survey.md). Record the creator in `CREDITS.md` when a clip is first wired.
- `assets/third-party/` is gitignored. A developer machine populates it with a Blender export. The export settings (source path, node names, scale) are recorded in the building sidecar RON so another machine can repeat them.
- Original Invoke images and original Blender GLBs are the files that may be committed. Each committed art file has a sidecar or a line in `assets/PROVENANCE.md`: tool, date, prompt or source blend file.
- Scale is normalized in Blender so one world unit is one metre. The importer rejects a scene whose bounds are far from that convention and prints the authored size.

Phase 1 and the destruction prototype may use code-built meshes. Phase 2's acceptance building is a real glTF, project-authored if no modular cyberpunk kit is ready in the allowed directories.

## 16. Performance defaults

These are budgets for profiling, stored in `assets/data/perf.ron`, not requirements of a particular GPU.

| Budget | Starting value |
| --- | --- |
| Simulation rate | 60 Hz fixed step |
| Active debris bodies | 128 |
| Simulated civilians in the spatial grid | 200, extras as instanced visuals on the flow field with no collider |
| Active police and rival agents | 24 |
| Nav rebuild | one dirty chunk per fixed tick, or one finished background rebuild swapped per tick |

Crowds beyond the simulated cap keep a visual and a flow-field sample and gain a collider only when they enter the player's perception radius.

## 17. Implementation sequence

Matches REQ-PHASE-1..4. Each step is playable on its own.

**Phase 1.** Package, window, Rapier, isometric rig, capsule agents, selection, left-click move, right-click aim. No city.

**Phase 2.** Piece importer, one modular building, damage swap, debris spawn, crater on a flat grid, debris budget. Collapse graph can be present and unused until phase 4.

**Phase 3.** Grid pathfinding, one civilian schedule, one vehicle lane, police state machine, alert from explosions, repath through a destroyed wall.

**Phase 4.** The four app states, one authored mission of each objective kind as data (a single mission may cover several kinds; the checker must accept all kinds), research and tax, permadeath, persuader, drug hotkeys, minimap, rain, impact particles, progressive collapse, audio manifest.

Suggested first mission for the vertical slice: a facility raid that is won by destroying a tagged piece (`FacilityDestruction`) and extracting, with civilians on one schedule so collateral is visible.

## 18. Tests

| Area | Test |
| --- | --- |
| Economy | Pure function: tax income and revolt flag from a fixture rate. |
| Missions | Objective checker against in-memory worlds: each kind succeeds and fails. |
| Destruction | Health thresholds swap, then despawn. Support removal reduces health of the dependent piece. |
| Navigation | A blocked cell changes an A* path. A dirty cell that opens changes it back. |
| Roster | Zero health marks the agent dead and the briefing query omits them. |
| Persuasion | A successful check on a recruitable VIP writes a permanent asset. A civilian writes a temporary follower. |

Systems that need a GPU are covered by a short manual pass of the acceptance checks in the requirements. Headless tests avoid the renderer.

## 19. Open engineering notes

- Bevy 0.20's scene format (BSN) is not the runtime level format. Levels and pieces stay glTF, as CON-TECH-3 requires. BSN can be reconsidered for UI scenes later.
- The voxel ground builder has an interface and no phase-2 implementation.
- Drug curves, tax numbers, and research contents ship as editable RON with placeholder values until the owner tunes them.
- The source license is unset (requirements, open items). Do not add `LICENSE` as part of implementation.
