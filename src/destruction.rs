use bevy::prelude::*;
use bevy_rapier3d::prelude::{Collider, RigidBody};
use serde::Deserialize;

use crate::assets::{PlacedPiece, placed_pieces};
use crate::components::{
    BuildingPiece, CollapseEnabled, Health, MaterialKind, PieceRole, Supports,
};
use crate::flow::AppFlow;

pub struct DestructionPlugin;

impl Plugin for DestructionPlugin {
    fn build(&self, app: &mut App) {
        let tuning: MaterialTuning =
            ron::from_str(include_str!("../assets/data/materials.ron")).expect("materials.ron");
        let perf: PerfBudget =
            ron::from_str(include_str!("../assets/data/perf.ron")).expect("perf.ron");
        let debris_cap = perf.debris_cap;
        let palette: DistrictPalette =
            ron::from_str(include_str!("../assets/data/palettes/harbor.ron"))
                .expect("harbor palette");
        app.insert_resource(CollapseEnabled(false))
            .insert_resource(tuning)
            .insert_resource(perf)
            .insert_resource(palette)
            .insert_resource(DebrisBudget::new(debris_cap))
            .add_systems(Startup, load_and_spawn_facility)
            .add_systems(
                OnEnter(AppFlow::Mission),
                (load_and_spawn_facility, enable_collapse),
            )
            .add_systems(FixedUpdate, collapse_supports)
            .add_systems(Update, (hide_upper_storeys, hide_destroyed).chain());
    }
}

fn enable_collapse(mut enabled: ResMut<CollapseEnabled>) {
    enabled.0 = true;
}

#[derive(Deserialize, Clone, Debug, Resource)]
pub struct MaterialTuning {
    pub damaged_at: DamagedAt,
    pub unsupported_hit: f32,
    pub floor_roof_extra: f32,
}

#[derive(Deserialize, Clone, Debug)]
pub struct DamagedAt {
    pub concrete: f32,
    pub glass: f32,
    pub metal: f32,
    pub composite: f32,
}

impl DamagedAt {
    pub fn of(&self, material: MaterialKind) -> f32 {
        match material {
            MaterialKind::Concrete => self.concrete,
            MaterialKind::Glass => self.glass,
            MaterialKind::Metal => self.metal,
            MaterialKind::Composite => self.composite,
        }
    }
}

#[derive(Deserialize, Clone, Debug, Resource)]
pub struct PerfBudget {
    pub debris_cap: usize,
    pub civilian_cap: usize,
    pub police_cap: usize,
    pub dirty_chunks_per_tick: usize,
}

#[derive(Clone, Debug, PartialEq, Resource)]
pub struct FacilityPieces {
    pub pieces: Vec<Piece>,
    pub translations: Vec<[f32; 3]>,
}

impl FacilityPieces {
    fn from_placed(placed: &[PlacedPiece]) -> Self {
        Self {
            pieces: placed.iter().map(|item| item.piece.clone()).collect(),
            translations: placed.iter().map(|item| item.translation).collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub name: String,
    pub role: PieceRole,
    pub material: MaterialKind,
    pub health: f32,
    pub max_health: f32,
    pub storey: i32,
    pub supports: Vec<String>,
    pub damaged: bool,
    pub alive: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Intact,
    Damaged,
    Destroyed,
}

pub fn stage(health: f32, max_health: f32, damaged_at_fraction: f32) -> Stage {
    if health <= 0.0 {
        return Stage::Destroyed;
    }
    let fraction = if max_health > 0.0 {
        health / max_health
    } else {
        1.0
    };
    if fraction > damaged_at_fraction {
        Stage::Intact
    } else {
        Stage::Damaged
    }
}

pub fn apply_damage(piece: &mut Piece, amount: f32, damaged_at: f32) {
    piece.health = (piece.health - amount).max(0.0);
    match stage(piece.health, piece.max_health, damaged_at) {
        Stage::Intact => {
            piece.damaged = false;
            piece.alive = true;
        }
        Stage::Damaged => {
            piece.damaged = true;
            piece.alive = true;
        }
        Stage::Destroyed => {
            piece.health = 0.0;
            piece.damaged = false;
            piece.alive = false;
        }
    }
}

pub fn apply_support_loss(
    pieces: &mut [Piece],
    removed_name: &str,
    unsupported_hit: f32,
    floor_roof_extra: f32,
) {
    let mut alive_names = Vec::new();
    for piece in pieces.iter_mut() {
        if piece.name == removed_name {
            piece.alive = false;
        }
        if piece.alive {
            alive_names.push(piece.name.clone());
        }
    }
    for piece in pieces.iter_mut() {
        if !piece.alive || !piece.supports.iter().any(|support| support == removed_name) {
            continue;
        }
        let mut hit = unsupported_hit;
        let floor_or_roof = matches!(piece.role, PieceRole::Floor | PieceRole::Roof);
        let still_supported = piece
            .supports
            .iter()
            .any(|support| alive_names.iter().any(|name| name == support));
        if floor_or_roof && !still_supported {
            hit += floor_roof_extra;
        }
        piece.health = (piece.health - hit).max(0.0);
        if piece.health <= 0.0 {
            piece.health = 0.0;
            piece.alive = false;
            piece.damaged = false;
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Debris {
    pub id: u64,
    pub age: f32,
    pub lifetime: f32,
    pub cell: (i32, i32),
    pub settled: bool,
}

#[derive(Clone, Debug, Resource)]
pub struct DebrisBudget {
    pub cap: usize,
    pub next_id: u64,
    pub live: Vec<Debris>,
    pub blocked_until: Vec<(i32, i32, f32)>,
}

impl DebrisBudget {
    pub fn new(cap: usize) -> Self {
        Self {
            cap,
            next_id: 0,
            live: Vec::new(),
            blocked_until: Vec::new(),
        }
    }
}

pub fn spawn_debris(budget: &mut DebrisBudget, cell: (i32, i32), lifetime: f32, count: usize) {
    for _ in 0..count {
        budget.live.push(Debris {
            id: budget.next_id,
            age: 0.0,
            lifetime,
            cell,
            settled: true,
        });
        budget.next_id = budget.next_id.saturating_add(1);
    }
    // Over the cap, drop the oldest settled body. Its cell stays blocked for the
    // lifetime that was left; this call does not expire that block.
    while budget.live.len() > budget.cap {
        let Some(index) = oldest_settled(&budget.live) else {
            break;
        };
        let removed = budget.live.remove(index);
        let remaining = (removed.lifetime - removed.age).max(0.0);
        budget
            .blocked_until
            .push((removed.cell.0, removed.cell.1, remaining));
    }
}

fn oldest_settled(live: &[Debris]) -> Option<usize> {
    live.iter()
        .enumerate()
        .filter(|(_, debris)| debris.settled)
        .min_by_key(|(_, debris)| debris.id)
        .map(|(index, _)| index)
}

pub fn tick_blocks(blocked: &mut Vec<(i32, i32, f32)>, dt: f32) {
    for entry in blocked.iter_mut() {
        entry.2 -= dt;
    }
    blocked.retain(|(_, _, remaining)| *remaining > 0.0);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Street,
    Walk,
    Blocked,
    Water,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundCell {
    pub height: f32,
    pub surface: Surface,
    pub blocked: bool,
}

pub fn crater(
    cells: &mut [GroundCell],
    width: i32,
    origin: (i32, i32),
    radius: i32,
    walk_slope: f32,
) -> ((i32, i32), (i32, i32)) {
    if width <= 0 || cells.is_empty() || radius < 0 {
        return (origin, origin);
    }
    let width_us = width as usize;
    let height = cells.len() / width_us;
    let radius = radius as i64;
    let inner = radius / 2;
    let mut dirty_min = (i32::MAX, i32::MAX);
    let mut dirty_max = (i32::MIN, i32::MIN);
    let mut any = false;
    for y in 0..height {
        for x in 0..width_us {
            let dx = x as i64 - origin.0 as i64;
            let dy = y as i64 - origin.1 as i64;
            let dist2 = dx * dx + dy * dy;
            if dist2 > radius * radius {
                continue;
            }
            let cell = &mut cells[y * width_us + x];
            cell.height -= 0.4;
            if dist2 <= inner * inner {
                cell.height -= 0.8;
            }
            any = true;
            let xi = x as i32;
            let yi = y as i32;
            dirty_min = (dirty_min.0.min(xi), dirty_min.1.min(yi));
            dirty_max = (dirty_max.0.max(xi), dirty_max.1.max(yi));
        }
    }
    for y in 0..height {
        for x in 0..width_us {
            let h = cells[y * width_us + x].height;
            let steep = [
                (x as i32 - 1, y as i32),
                (x as i32 + 1, y as i32),
                (x as i32, y as i32 - 1),
                (x as i32, y as i32 + 1),
            ]
            .into_iter()
            .filter(|(nx, ny)| {
                *nx >= 0 && *ny >= 0 && (*nx as usize) < width_us && (*ny as usize) < height
            })
            .any(|(nx, ny)| {
                let neighbor = cells[ny as usize * width_us + nx as usize].height;
                (h - neighbor).abs() > walk_slope
            });
            if !steep {
                continue;
            }
            cells[y * width_us + x].blocked = true;
            any = true;
            let xi = x as i32;
            let yi = y as i32;
            dirty_min = (dirty_min.0.min(xi), dirty_min.1.min(yi));
            dirty_max = (dirty_max.0.max(xi), dirty_max.1.max(yi));
        }
    }
    if any {
        (dirty_min, dirty_max)
    } else {
        (origin, origin)
    }
}

pub trait GroundCollider {
    fn colliders(&self, cells: &[GroundCell]) -> Vec<(f32, f32)>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct HeightFieldBuilder;

impl GroundCollider for HeightFieldBuilder {
    fn colliders(&self, cells: &[GroundCell]) -> Vec<(f32, f32)> {
        cells
            .iter()
            .filter(|cell| cell.blocked)
            .map(|cell| (cell.height, 1.0))
            .collect()
    }
}

fn load_and_spawn_facility(
    mut commands: Commands,
    loaded: Option<Res<FacilityPieces>>,
    existing: Query<(), With<BuildingPiece>>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
    palette: Option<Res<DistrictPalette>>,
) {
    let (pieces, translations) = if let Some(loaded) = loaded.as_ref() {
        (loaded.pieces.clone(), loaded.translations.clone())
    } else {
        let placed =
            placed_pieces(include_str!("../assets/models/facility.gltf")).expect("facility.gltf");
        let facility = FacilityPieces::from_placed(&placed);
        let cloned = (facility.pieces.clone(), facility.translations.clone());
        commands.insert_resource(facility);
        cloned
    };
    if !existing.is_empty() {
        return;
    }
    let Some(meshes) = meshes.as_deref_mut() else {
        return;
    };
    spawn_piece_visuals(
        &mut commands,
        meshes,
        materials.as_deref_mut(),
        &pieces,
        &translations,
        palette.as_deref(),
    );
}

fn spawn_piece_visuals(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mut materials: Option<&mut Assets<StandardMaterial>>,
    pieces: &[Piece],
    translations: &[[f32; 3]],
    palette: Option<&DistrictPalette>,
) {
    let mut spawned = Vec::with_capacity(pieces.len());
    for (index, piece) in pieces.iter().enumerate() {
        let (sx, sy, sz) = piece_extents(piece.role);
        let mesh = Mesh3d(meshes.add(Mesh::from(Cuboid::new(sx, sy, sz))));
        let [x, y, z] = translations.get(index).copied().unwrap_or([0.0, 0.0, 0.0]);
        let mut entity = commands.spawn((
            Name::new(piece.name.clone()),
            BuildingPiece {
                name: piece.name.clone(),
                role: piece.role,
                storey: piece.storey,
            },
            Health {
                current: piece.health,
                max: piece.max_health,
            },
            piece.material,
            Transform::from_xyz(x, y, z),
            Visibility::Visible,
            mesh,
            RigidBody::Fixed,
            Collider::cuboid(sx * 0.5, sy * 0.5, sz * 0.5),
        ));
        if let Some(materials) = materials.as_mut() {
            entity.insert(MeshMaterial3d(materials.add(StandardMaterial {
                base_color: color_for(piece.material, palette),
                ..default()
            })));
        }
        spawned.push((entity.id(), piece.supports.clone()));
    }
    let names: Vec<(String, Entity)> = pieces
        .iter()
        .zip(spawned.iter())
        .map(|(piece, (entity, _))| (piece.name.clone(), *entity))
        .collect();
    for (entity, supports) in spawned {
        let links = supports
            .iter()
            .filter_map(|name| names.iter().find(|(candidate, _)| candidate == name))
            .map(|(_, entity)| *entity)
            .collect();
        commands.entity(entity).insert(Supports(links));
    }
}

fn piece_extents(role: PieceRole) -> (f32, f32, f32) {
    match role {
        PieceRole::Wall => (0.4, 3.0, 4.0),
        PieceRole::Floor => (6.0, 0.2, 6.0),
        PieceRole::Window => (1.4, 1.2, 0.1),
        PieceRole::Beam => (4.0, 0.3, 0.3),
        PieceRole::Roof => (8.0, 0.25, 8.0),
        PieceRole::Door => (1.2, 2.2, 0.15),
        PieceRole::Prop => (0.6, 0.6, 0.6),
    }
}

#[derive(Deserialize, Clone, Debug, Resource)]
pub struct DistrictPalette {
    pub base: [[f32; 3]; 3],
    pub neon: [f32; 3],
    pub wet_roughness: [f32; 2],
}

pub fn palette_color(material: MaterialKind, palette: &DistrictPalette) -> Color {
    let rgb = match material {
        MaterialKind::Concrete => palette.base[2],
        MaterialKind::Glass => palette.neon,
        MaterialKind::Metal => palette.base[1],
        MaterialKind::Composite => palette.base[0],
    };
    Color::srgb(rgb[0], rgb[1], rgb[2])
}

/// A shell piece above the selected storey is hidden. This does not change the orthographic rig.
pub fn shell_visible(piece_storey: i32, selected_storey: i32) -> bool {
    piece_storey <= selected_storey
}

fn material_color(material: MaterialKind) -> Color {
    match material {
        MaterialKind::Concrete => Color::srgb(0.45, 0.45, 0.48),
        MaterialKind::Glass => Color::srgb(0.55, 0.75, 0.85),
        MaterialKind::Metal => Color::srgb(0.55, 0.58, 0.62),
        MaterialKind::Composite => Color::srgb(0.32, 0.30, 0.28),
    }
}

fn color_for(material: MaterialKind, palette: Option<&DistrictPalette>) -> Color {
    match palette {
        Some(palette) => palette_color(material, palette),
        None => material_color(material),
    }
}

fn hide_destroyed(mut pieces: Query<(&Health, &mut Visibility), With<BuildingPiece>>) {
    for (health, mut visibility) in &mut pieces {
        if health.current <= 0.0 {
            *visibility = Visibility::Hidden;
        }
    }
}

fn hide_upper_storeys(
    selected: Query<&crate::components::Storey, With<crate::components::Selection>>,
    mut shells: Query<(&BuildingPiece, &mut Visibility)>,
) {
    let Some(storey) = selected.iter().map(|storey| storey.0).min() else {
        return;
    };
    for (piece, mut visibility) in &mut shells {
        *visibility = if shell_visible(piece.storey, storey) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

// Support loss runs only after a mission turns collapse on. The default is off.
fn collapse_supports(
    enabled: Res<CollapseEnabled>,
    tuning: Res<MaterialTuning>,
    mut facility: Option<ResMut<FacilityPieces>>,
    mut applied: Local<Vec<String>>,
) {
    if !enabled.0 {
        return;
    }
    let Some(facility) = facility.as_mut() else {
        return;
    };
    let pending: Vec<String> = facility
        .pieces
        .iter()
        .filter(|piece| !piece.alive && !applied.contains(&piece.name))
        .map(|piece| piece.name.clone())
        .collect();
    for name in pending {
        apply_support_loss(
            &mut facility.pieces,
            &name,
            tuning.unsupported_hit,
            tuning.floor_roof_extra,
        );
        applied.push(name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::PieceRole;

    fn sample(name: &str, role: PieceRole, supports: Vec<String>) -> Piece {
        Piece {
            name: name.to_string(),
            role,
            material: MaterialKind::Concrete,
            health: 100.0,
            max_health: 100.0,
            storey: 0,
            supports,
            damaged: false,
            alive: true,
        }
    }

    #[test]
    fn damage_stages_are_intact_damaged_and_destroyed() {
        assert_eq!(stage(100.0, 100.0, 0.5), Stage::Intact);
        assert_eq!(stage(51.0, 100.0, 0.5), Stage::Intact);
        assert_eq!(stage(50.0, 100.0, 0.5), Stage::Damaged);
        assert_eq!(stage(1.0, 100.0, 0.5), Stage::Damaged);
        assert_eq!(stage(0.0, 100.0, 0.5), Stage::Destroyed);
        assert_eq!(stage(-4.0, 100.0, 0.5), Stage::Destroyed);

        let mut piece = sample("wall", PieceRole::Wall, Vec::new());
        apply_damage(&mut piece, 40.0, 0.5);
        assert_eq!(piece.health, 60.0);
        assert!(!piece.damaged);
        assert!(piece.alive);

        apply_damage(&mut piece, 20.0, 0.5);
        assert_eq!(piece.health, 40.0);
        assert!(piece.damaged);
        assert!(piece.alive);

        apply_damage(&mut piece, 100.0, 0.5);
        assert_eq!(piece.health, 0.0);
        assert!(!piece.damaged);
        assert!(!piece.alive);
    }

    #[test]
    fn support_loss_hits_dependents_and_unsupported_floors() {
        let mut pieces = vec![
            sample("piece_bank_beam_0", PieceRole::Beam, vec![]),
            sample(
                "piece_bank_wall_0",
                PieceRole::Wall,
                vec!["piece_bank_beam_0".into()],
            ),
            sample(
                "piece_bank_floor_0",
                PieceRole::Floor,
                vec!["piece_bank_wall_0".into()],
            ),
            sample(
                "piece_bank_roof_0",
                PieceRole::Roof,
                vec!["piece_bank_wall_0".into(), "piece_bank_wall_1".into()],
            ),
            sample("piece_bank_wall_1", PieceRole::Wall, vec![]),
        ];
        apply_support_loss(&mut pieces, "piece_bank_beam_0", 25.0, 40.0);
        assert_eq!(pieces[1].health, 75.0);
        assert!(pieces[1].alive);
        assert_eq!(pieces[2].health, 100.0);
        assert!(!pieces[0].alive);

        pieces[1].alive = false;
        pieces[1].health = 0.0;
        apply_support_loss(&mut pieces, "piece_bank_wall_0", 25.0, 40.0);
        assert_eq!(pieces[2].health, 35.0);
        assert_eq!(pieces[3].health, 75.0);
    }

    #[test]
    fn spawn_debris_over_cap_keeps_the_dropped_cell_blocked() {
        let mut budget = DebrisBudget::new(1);
        spawn_debris(&mut budget, (4, 5), 8.0, 1);
        budget.live[0].age = 3.0;
        budget.live[0].settled = true;
        spawn_debris(&mut budget, (6, 7), 8.0, 1);
        assert_eq!(budget.live.len(), 1);
        assert_eq!(budget.live[0].cell, (6, 7));
        assert_eq!(budget.blocked_until, vec![(4, 5, 5.0)]);
        tick_blocks(&mut budget.blocked_until, 0.0);
        assert_eq!(budget.blocked_until, vec![(4, 5, 5.0)]);
        tick_blocks(&mut budget.blocked_until, 5.0);
        assert!(budget.blocked_until.is_empty());

        let mut mixed = DebrisBudget::new(2);
        mixed.live.push(Debris {
            id: 1,
            age: 0.0,
            lifetime: 4.0,
            cell: (1, 1),
            settled: false,
        });
        mixed.next_id = 2;
        spawn_debris(&mut mixed, (2, 2), 4.0, 1);
        mixed
            .live
            .iter_mut()
            .find(|debris| debris.cell == (2, 2))
            .unwrap()
            .age = 0.5;
        spawn_debris(&mut mixed, (3, 3), 9.0, 1);
        assert!(mixed.live.iter().any(|debris| debris.cell == (1, 1)));
        assert!(mixed.live.iter().all(|debris| debris.cell != (2, 2)));
        assert_eq!(mixed.blocked_until, vec![(2, 2, 3.5)]);
    }

    #[test]
    fn crater_marks_an_inner_cell_blocked() {
        let mut cells = vec![
            GroundCell {
                height: 2.0,
                surface: Surface::Street,
                blocked: false,
            };
            49
        ];
        let (min, max) = crater(&mut cells, 7, (3, 3), 2, 0.5);
        assert!(min.0 <= 3 && min.1 <= 3);
        assert!(max.0 >= 3 && max.1 >= 3);
        let inner_blocked = (0..49).any(|index| {
            let x = (index % 7) as i64 - 3;
            let y = (index / 7) as i64 - 3;
            x * x + y * y <= 1 && cells[index].blocked
        });
        assert!(inner_blocked);
        assert!((cells[3 * 7 + 3].height - 0.8).abs() < 1e-4);
        assert!((cells[3 * 7 + 5].height - 1.6).abs() < 1e-4);
    }

    #[test]
    fn height_field_builder_returns_a_blocked_cell() {
        let cells = [
            GroundCell {
                height: 1.5,
                surface: Surface::Walk,
                blocked: false,
            },
            GroundCell {
                height: 0.3,
                surface: Surface::Street,
                blocked: true,
            },
        ];
        let entries = HeightFieldBuilder.colliders(&cells);
        assert_eq!(entries, vec![(0.3, 1.0)]);
    }

    #[test]
    fn shipped_tuning_and_facility_load() {
        let tuning: MaterialTuning =
            ron::from_str(include_str!("../assets/data/materials.ron")).unwrap();
        assert_eq!(tuning.damaged_at.concrete, 0.5);
        assert_eq!(tuning.damaged_at.glass, 0.4);
        assert_eq!(tuning.damaged_at.metal, 0.6);
        assert_eq!(tuning.damaged_at.composite, 0.5);
        assert_eq!(tuning.unsupported_hit, 25.0);
        assert_eq!(tuning.floor_roof_extra, 40.0);
        assert_eq!(tuning.damaged_at.of(MaterialKind::Glass), 0.4);

        let perf: PerfBudget = ron::from_str(include_str!("../assets/data/perf.ron")).unwrap();
        assert_eq!(perf.debris_cap, 128);
        assert_eq!(perf.civilian_cap, 200);
        assert_eq!(perf.police_cap, 24);
        assert_eq!(perf.dirty_chunks_per_tick, 1);

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .init_state::<AppFlow>()
            .add_plugins(DestructionPlugin);
        app.update();
        let world = app.world();
        assert!(!world.resource::<CollapseEnabled>().0);
        let facility = world.resource::<FacilityPieces>();
        assert!(
            facility
                .pieces
                .iter()
                .any(|piece| piece.name == "piece_bank_wall_0")
        );
        assert_eq!(world.resource::<DebrisBudget>().cap, 128);
    }

    #[test]
    fn palette_colors_glass_with_neon_and_hides_the_roof_above_the_agent() {
        let palette: DistrictPalette =
            ron::from_str(include_str!("../assets/data/palettes/harbor.ron")).unwrap();
        assert_eq!(palette.neon, [0.1, 0.8, 0.7]);
        assert_eq!(palette.wet_roughness, [0.15, 0.45]);
        let glass = palette_color(MaterialKind::Glass, &palette);
        let Color::Srgba(glass) = glass else {
            panic!("palette color is srgb");
        };
        assert!((glass.red - 0.1).abs() < 1e-4);
        assert!(shell_visible(0, 0));
        assert!(!shell_visible(1, 0));
        assert!(shell_visible(1, 1));
    }
}
