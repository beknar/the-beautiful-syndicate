# Requirements

Derived from [SPEC.txt](SPEC.txt). That file is the source brief. This document restates it as testable requirements. A requirement is in scope only when it appears here or in the spec. Numeric balance, geography, and the campaign ending are listed under [Open items](#open-items) because the spec leaves them unset.

## 1. Product

The player is an executive of a megacorporation. Governments exist and are largely ineffective. The player commands a squad of up to four cybernetically augmented agents and expands corporate control of the planet one territory at a time. Play is real-time urban violence, persuasion, and technological superiority.

The game is a single-player desktop title. The spec defines one player and one machine.

## 2. Technology constraints

| ID | Requirement |
| --- | --- |
| CON-TECH-1 | The game is a Rust project on the Bevy engine. |
| CON-TECH-2 | Physics uses `bevy_rapier3d` (Rapier): characters, vehicles, explosions, debris, and structural collapse. |
| CON-TECH-3 | Runtime 3D assets are glTF or GLB, loaded with Bevy's `bevy_gltf` loader. |
| CON-TECH-4 | Source art may be authored in any tool. Blender is the recommended authoring tool. FBX sources are converted to glTF before runtime use. |
| CON-TECH-5 | Agents, civilians, projectiles, building pieces, and debris are Bevy entities. |
| CON-TECH-6 | The repository is the public GitHub repo [beknar/the-beautiful-syndicate](https://github.com/beknar/the-beautiful-syndicate). |

Version pins and module layout are design choices in [design.md](design.md).

## 3. Presentation

| ID | Requirement |
| --- | --- |
| REQ-VIS-1 | The camera is a fixed isometric view implemented as a Bevy 3D camera with an orthographic projection, at a slight elevation in the classic Syndicate angle. |
| REQ-VIS-2 | Agents, modular building pieces, vehicles, props, and debris are glTF/GLB models. |
| REQ-VIS-3 | Cities read as rain-slick cyberpunk: neon, dense crowds, elevated infrastructure, and modern materials. Each district uses a limited palette. |
| REQ-VIS-4 | Multi-story interiors sort by real 3D depth under the orthographic camera. |

## 4. Campaign loop

The game repeats four phases.

| ID | Requirement |
| --- | --- |
| REQ-LOOP-1 | **World map.** The player selects a territory. |
| REQ-LOOP-2 | Controlled territories generate tax revenue. |
| REQ-LOOP-3 | Over-taxation can trigger a revolt in that territory. |
| REQ-LOOP-4 | **Briefing and loadout.** The player chooses up to four agents, equips weapons and cybernetics, and sets drug levels. |
| REQ-LOOP-5 | **Mission.** The squad drops into the city and completes an objective in real time. |
| REQ-LOOP-6 | **Aftermath.** A successful mission claims the territory, awards funds and research, and returns surviving agents to storage. |
| REQ-LOOP-7 | An agent who is lost is permanently dead and leaves the roster. |

Campaign state that later missions depend on (owned territories, funds, research, living agents, stored gear) persists across the loop.

## 5. Agent control

| ID | Requirement |
| --- | --- |
| REQ-CTL-1 | The player directly controls one to four agents. Each agent is a Bevy entity with a Rapier character controller or a kinematic body. |
| REQ-CTL-2 | Left-click orders movement for the current selection, which may be one agent or the group. |
| REQ-CTL-3 | Right-click aims and fires. |
| REQ-CTL-4 | Each agent has a stance: Aggressive, Defensive, Follow, or Hold. |
| REQ-CTL-5 | The Persuadertron converts civilians, police, or VIPs into temporary followers or permanent assets. |
| REQ-CTL-6 | Drugs modulate three stats: Adrenaline, Perception, and Intelligence. The player sets levels in the briefing and can inject during a mission. |

## 6. Mission objectives

| ID | Requirement |
| --- | --- |
| REQ-MIS-1 | The game supports these objective kinds: assassination, persuasion, kidnapping, extraction, facility destruction, area denial, escort, data theft, and weapon theft. |
| REQ-MIS-2 | Objectives are data. They are loaded as Bevy assets (resources or components), so a new mission does not require a code change to the objective checker. |

## 7. Progression and economy

| ID | Requirement |
| --- | --- |
| REQ-ECO-1 | Tax income arrives from conquered territories. |
| REQ-ECO-2 | A research tree unlocks weapons, cybernetics, and drug formulas. |
| REQ-ECO-3 | Agent death is permanent (same fact as REQ-LOOP-7, owned here as a progression rule). |
| REQ-ECO-4 | Captured equipment can be reverse-engineered into tech and gear. |

## 8. City simulation

| ID | Requirement |
| --- | --- |
| REQ-CITY-1 | Cities are living: civilians follow schedules, traffic moves, and police respond to events. |
| REQ-CITY-2 | Vehicles are full Rapier rigid bodies. The player can commandeer a vehicle or destroy it. |
| REQ-CITY-3 | Buildings have multiple levels and enterable interiors. |
| REQ-CITY-4 | Collateral damage is unrestricted. Civilians, police, property, and the squad can all be harmed, and that harm is available as a tactic. |

## 9. Destruction

Buildings use a hybrid of modular pieces and physics. The spec recommends this for performance and control, and it is the required approach.

| ID | Requirement |
| --- | --- |
| REQ-DES-1 | A building is modular glTF pieces (wall segments, floors, windows, structural beams, roofs). Each piece is a Bevy entity with health, a material type, and optional structural dependency links. |
| REQ-DES-2 | Light damage swaps the piece's material or mesh for a damaged glTF variant. |
| REQ-DES-3 | Heavy damage despawns the piece and spawns Rapier rigid-body debris from broken glTF fragments or simple colliders. |
| REQ-DES-4 | Structural failure collapses progressively: supports are removed and forces are applied to connected pieces. |
| REQ-DES-5 | Streets and terrain are a tilemap or chunked height data. Explosions create craters by changing height or tiles and spawning debris colliders. |
| REQ-DES-6 | Rapier sparse voxel colliders are available for free-form ground destruction where the tile or height representation is insufficient. |
| REQ-DES-7 | Explosions apply impulses to vehicles and props. Debris they spawn can block paths. |
| REQ-DES-8 | The navigation mesh or walkability grid updates when destruction changes where agents can walk. |

glTF scene hierarchy and node names identify pieces. Rapier simulates debris, explosions, and vehicles.

## 10. Pathfinding and AI

| ID | Requirement |
| --- | --- |
| REQ-AI-1 | Navigation is dynamic (a grid or a navmesh) and reacts to destruction. |
| REQ-AI-2 | Civilian crowds use hierarchical pathfinding or flow fields. |
| REQ-AI-3 | Player agents and civilians pathfind on the updated navigation data. |
| REQ-AI-4 | Police and rival agents use simple, reactive AI. |

## 11. User interface

| ID | Requirement |
| --- | --- |
| REQ-UI-1 | The interface is a clean corporate UI, built with Bevy UI or a dedicated UI crate. |
| REQ-UI-2 | Each agent shows health and the three drug stats. |
| REQ-UI-3 | A minimap shows threats and objective markers. |
| REQ-UI-4 | Drug injection and stance changes are available from hotkeys during a mission. |
| REQ-UI-5 | The world map color-codes territories by the corporation that controls them. |

## 12. Performance

| ID | Requirement |
| --- | --- |
| REQ-PERF-1 | Crowds are spatially partitioned. |
| REQ-PERF-2 | The count of active physics debris is limited. |
| REQ-PERF-3 | Navigation updates run asynchronously or in batches. |

## 13. Assets and licensing

The spec names the machines and documents below. They are requirements on contributors and agents.

| ID | Requirement |
| --- | --- |
| REQ-ASSET-1 | Use assets already on disk under `I:\game assets`. |
| REQ-ASSET-2 | Graphical 3D assets come from `I:\game assets\3d fab library data cache\VaultCache` and `I:\game assets\3d fab library data cache\claude-ue5 project assets`. |
| REQ-ASSET-3 | Audio and music come from directories under `I:\game assets` whose names are not 3D library names. |
| REQ-ASSET-4 | 2D assets the libraries do not supply are created on the local image server at `http://192.168.1.35:9090/`. |
| REQ-ASSET-5 | 3D assets the libraries do not supply are created in the local Blender install through its MCP server. |
| REQ-ASSET-6 | 3D pack classification is [all3dassets.md](https://github.com/beknar/claude-ue5/blob/main/docs/all3dassets.md). A pack is usable in this Bevy game when that survey labels it **Not UE only**. Packs labeled **UE only** or **Unknown** stay unused. The survey of 2026-12-02 reported 0 UE only, 1220 Not UE only, and 13 Unknown, and it states that those third-party packs must not be committed. |
| REQ-ASSET-7 | Audio pack evidence is [third-party-audio-survey.md](https://github.com/beknar/tbc-rust/blob/main/docs/third-party-audio-survey.md). That survey is an evidence inventory of 13 libraries. It is not a legal opinion and it does not grant redistribution. Purchase terms stay private and out of git. |

Local libraries are read-only. The game reads them or reads a local export. The public repository stores original project files: code, data, UI produced for this game, and original Blender exports. Third-party mesh, texture, and audio bytes stay out of git.

## 14. Delivery phases

The spec's implementation order is the required delivery sequence. A later phase starts after the previous phase is playable.

| ID | Phase | Done when |
| --- | --- | --- |
| REQ-PHASE-1 | Bevy, the orthographic isometric camera, and basic agent movement and selection. | The player can select agents and move them in an isometric 3D view. |
| REQ-PHASE-2 | glTF modular buildings and Rapier destruction (swap, despawn, debris). | A building assembled from glTF pieces takes light and heavy damage as in REQ-DES-2 and REQ-DES-3. |
| REQ-PHASE-3 | Living city and dynamic pathfinding. | Civilians, vehicles, and police inhabit a city, and paths change after destruction. |
| REQ-PHASE-4 | Missions, research, world map, and polish. | The campaign loop in section 4 runs, including weather, particles, and progressive collapse. |

Polish named in phase 4 includes weather, particles, and progressive collapse (REQ-DES-4).

## 15. Acceptance checks

These checks are the minimum bar for the matching phase. Balance numbers are fixtures in the test, not implied design of the final economy.

**Phase 1**

- An orthographic 3D camera holds a fixed isometric angle while agents move.
- Left-click moves the selection. The selection can be one agent or several, up to four.
- Right-click aims the selection at the clicked point.
- Agents collide with the ground through Rapier and do not fall through it.

**Phase 2**

- A building loads from glTF pieces identified by node name.
- Damage below the heavy threshold changes the piece's material or mesh.
- Damage that destroys a piece removes it and spawns rigid-body debris.
- An explosion on a street changes walkable ground and leaves a crater collider.

**Phase 3**

- Civilians spawn and move on a schedule.
- Vehicles are dynamic rigid bodies and can be entered.
- Police move toward gunfire or an explosion.
- After a wall is removed, a new path crosses the opening.

**Phase 4**

- The player can select a territory, equip up to four agents, finish a data-driven objective, and see the territory change owner.
- Tax income increases funds. A fixture tax rate above the revolt threshold marks that territory in revolt.
- An agent reduced to zero health is absent from the next briefing.
- A captured weapon can be reverse-engineered into a research unlock.
- The minimap shows the active objective and at least one threat.
- Drug hotkeys change the three drug stats during a mission.

## 16. Open items

The spec does not decide these. [design.md](design.md) may choose an engineering default and must label it as a default. Product defaults stay easy to replace with data.

- Tax formula, revolt threshold, and what a revolt does to income and missions.
- Drug curves: how Adrenaline, Perception, and Intelligence change movement, aim, and tool use.
- Contents of the research tree and the stats of weapons and cybernetics.
- How many territories exist and what the planet map looks like.
- The condition that ends the campaign.
- Length of a city day, and the civilian and traffic schedules.
- Which corporations appear on the world map besides the player.
- Source-code license. The repo is public. A `LICENSE` file waits for the owner.

## 17. Traceability

| Spec section | Requirements |
| --- | --- |
| 1 High concept | Section 1 |
| 2 Visual and technical presentation | REQ-VIS-1..4 |
| 3 Core gameplay loop | REQ-LOOP-1..7 |
| 4 Agent control and systems | REQ-CTL-1..6 |
| 5 Mission objectives | REQ-MIS-1..2 |
| 6 Progression and economy | REQ-ECO-1..4 |
| 7 City simulation | REQ-CITY-1..4 |
| 8 Destruction | REQ-DES-1..8 |
| 9 Pathfinding and AI | REQ-AI-1..4 |
| 10 User interface | REQ-UI-1..5 |
| 11 Technical architecture | CON-TECH-1..5, REQ-PERF-1..3 |
| 12 Implementation phases | REQ-PHASE-1..4 |
| 13 Assets | REQ-ASSET-1..7 |
| Github repo | CON-TECH-6 |
