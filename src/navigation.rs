use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, VecDeque};

use bevy::prelude::*;

/// Walkable slope limit from the design. Steeper cells stay closed.
pub const SLOPE_LIMIT: f32 = 0.5;

const CARDINAL: [IVec2; 4] = [
    IVec2::new(1, 0),
    IVec2::new(-1, 0),
    IVec2::new(0, 1),
    IVec2::new(0, -1),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Street,
    Walk,
    Blocked,
    Water,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub surface: Surface,
    pub slope: f32,
    pub blocked: bool,
}

impl Cell {
    pub fn is_open(&self) -> bool {
        matches!(self.surface, Surface::Street | Surface::Walk)
            && self.slope <= SLOPE_LIMIT
            && !self.blocked
    }
}

#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Grid {
    pub width: i32,
    pub height: i32,
    pub cells: Vec<Cell>,
    pub chunk: i32,
}

impl Grid {
    pub fn walkable(width: i32, height: i32, chunk: i32) -> Self {
        let width = width.max(0);
        let height = height.max(0);
        let count = (width as usize).saturating_mul(height as usize);
        Self {
            width,
            height,
            cells: vec![
                Cell {
                    surface: Surface::Walk,
                    slope: 0.0,
                    blocked: false,
                };
                count
            ],
            chunk,
        }
    }

    pub fn index(&self, pos: IVec2) -> Option<usize> {
        let x = usize::try_from(pos.x).ok()?;
        let y = usize::try_from(pos.y).ok()?;
        let width = usize::try_from(self.width).ok()?;
        let height = usize::try_from(self.height).ok()?;
        if x >= width || y >= height {
            return None;
        }
        let index = y * width + x;
        (index < self.cells.len()).then_some(index)
    }

    pub fn cell(&self, pos: IVec2) -> Option<&Cell> {
        self.index(pos).map(|index| &self.cells[index])
    }

    pub fn cell_mut(&mut self, pos: IVec2) -> Option<&mut Cell> {
        self.index(pos).map(|index| &mut self.cells[index])
    }

    pub fn is_open(&self, pos: IVec2) -> bool {
        self.cell(pos).is_some_and(Cell::is_open)
    }

    pub fn chunk_coord(&self, pos: IVec2) -> IVec2 {
        let size = self.chunk_size();
        IVec2::new(pos.x.div_euclid(size), pos.y.div_euclid(size))
    }

    fn chunk_size(&self) -> i32 {
        self.chunk.max(1)
    }

    fn chunk_span(&self, length: i32) -> i32 {
        let size = self.chunk_size();
        if length <= 0 {
            0
        } else {
            (length + size - 1) / size
        }
    }

    fn chunk_in_bounds(&self, chunk: IVec2) -> bool {
        chunk.x >= 0
            && chunk.y >= 0
            && chunk.x < self.chunk_span(self.width)
            && chunk.y < self.chunk_span(self.height)
    }

    fn chunk_is_open(&self, chunk: IVec2) -> bool {
        if !self.chunk_in_bounds(chunk) {
            return false;
        }
        let size = self.chunk_size();
        let origin_x = chunk.x * size;
        let origin_y = chunk.y * size;
        for y in origin_y..origin_y + size {
            for x in origin_x..origin_x + size {
                if self.is_open(IVec2::new(x, y)) {
                    return true;
                }
            }
        }
        false
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct SearchNode {
    f: i32,
    g: i32,
    pos: IVec2,
}

impl Ord for SearchNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f
            .cmp(&self.f)
            .then_with(|| self.g.cmp(&other.g))
            .then_with(|| self.pos.x.cmp(&other.pos.x))
            .then_with(|| self.pos.y.cmp(&other.pos.y))
    }
}

impl PartialOrd for SearchNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

pub fn astar(grid: &Grid, start: IVec2, goal: IVec2) -> Option<Vec<IVec2>> {
    astar_limited(grid, start, goal, |_| true)
}

pub fn hierarchical_astar(grid: &Grid, start: IVec2, goal: IVec2) -> Option<Vec<IVec2>> {
    if !grid.is_open(start) || !grid.is_open(goal) {
        return None;
    }
    // A grid that does not span two chunks has no chunk boundary to summarize.
    if grid.chunk_span(grid.width) < 2 && grid.chunk_span(grid.height) < 2 {
        return astar(grid, start, goal);
    }
    let start_chunk = grid.chunk_coord(start);
    let goal_chunk = grid.chunk_coord(goal);
    if start_chunk == goal_chunk {
        return astar_limited(grid, start, goal, |cell| {
            grid.chunk_coord(cell) == start_chunk
        })
        .or_else(|| astar(grid, start, goal));
    }
    let Some(chunk_path) = search(start_chunk, goal_chunk, |chunk| {
        chunk_neighbors(grid, chunk)
    }) else {
        return astar(grid, start, goal);
    };
    stitch(grid, start, goal, &chunk_path).or_else(|| astar(grid, start, goal))
}

pub fn flow_field(grid: &Grid, goal: IVec2) -> Vec<IVec2> {
    let mut field = vec![IVec2::ZERO; grid.cells.len()];
    let Some(goal_index) = grid.index(goal) else {
        return field;
    };
    let mut seen = vec![false; grid.cells.len()];
    seen[goal_index] = true;
    let mut queue = VecDeque::new();
    queue.push_back(goal);
    while let Some(pos) = queue.pop_front() {
        for step in CARDINAL {
            let next = pos + step;
            let Some(index) = grid.index(next) else {
                continue;
            };
            if seen[index] || !grid.is_open(next) {
                continue;
            }
            seen[index] = true;
            field[index] = pos - next;
            queue.push_back(next);
        }
    }
    field
}

#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct Dirty {
    pub chunks: Vec<IVec2>,
}

pub fn take_one_chunk(dirty: &mut Dirty) -> Option<IVec2> {
    if dirty.chunks.is_empty() {
        None
    } else {
        Some(dirty.chunks.remove(0))
    }
}

pub fn apply_walk_dirty(
    grid: &mut Grid,
    dirty: &mut Dirty,
    min: IVec2,
    max: IVec2,
    blocked_cells: &[IVec2],
) {
    let lo_x = min.x.min(max.x);
    let lo_y = min.y.min(max.y);
    let hi_x = min.x.max(max.x);
    let hi_y = min.y.max(max.y);
    for cell in blocked_cells {
        if cell.x < lo_x || cell.y < lo_y || cell.x > hi_x || cell.y > hi_y {
            continue;
        }
        let Some(index) = grid.index(*cell) else {
            continue;
        };
        let chunk = grid.chunk_coord(*cell);
        grid.cells[index].blocked = true;
        if !dirty.chunks.contains(&chunk) {
            dirty.chunks.push(chunk);
        }
    }
}

pub fn repath_if_dirty(path: &[IVec2], dirty_cells: &[IVec2]) -> bool {
    path.iter().any(|cell| dirty_cells.contains(cell))
}

pub struct NavigationPlugin;

impl Plugin for NavigationPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Grid::walkable(16, 16, 4))
            .init_resource::<Dirty>()
            .add_systems(FixedUpdate, consume_one_dirty_chunk);
    }
}

// Perf budget: at most one dirty chunk is retired per fixed tick.
fn consume_one_dirty_chunk(mut dirty: ResMut<Dirty>) {
    let _ = take_one_chunk(&mut dirty);
}

fn astar_limited(
    grid: &Grid,
    start: IVec2,
    goal: IVec2,
    allow: impl Fn(IVec2) -> bool,
) -> Option<Vec<IVec2>> {
    if !grid.is_open(start) || !grid.is_open(goal) || !allow(start) || !allow(goal) {
        return None;
    }
    search(start, goal, |pos| open_steps(grid, pos, &allow))
}

fn open_steps(grid: &Grid, pos: IVec2, allow: &impl Fn(IVec2) -> bool) -> Vec<IVec2> {
    let mut nexts = Vec::with_capacity(4);
    for step in CARDINAL {
        let next = pos + step;
        if grid.is_open(next) && allow(next) {
            nexts.push(next);
        }
    }
    nexts
}

fn search(
    start: IVec2,
    goal: IVec2,
    mut neighbors: impl FnMut(IVec2) -> Vec<IVec2>,
) -> Option<Vec<IVec2>> {
    if start == goal {
        return Some(vec![start]);
    }
    let mut open = BinaryHeap::new();
    let mut g_score = HashMap::from([(start, 0)]);
    let mut parent = HashMap::new();
    open.push(SearchNode {
        f: manhattan(start, goal),
        g: 0,
        pos: start,
    });
    while let Some(node) = open.pop() {
        if node.g != g_score.get(&node.pos).copied().unwrap_or(i32::MAX) {
            continue;
        }
        if node.pos == goal {
            return reconstruct(&parent, start, goal);
        }
        for next in neighbors(node.pos) {
            let next_g = node.g + 1;
            if next_g < g_score.get(&next).copied().unwrap_or(i32::MAX) {
                parent.insert(next, node.pos);
                g_score.insert(next, next_g);
                open.push(SearchNode {
                    f: next_g + manhattan(next, goal),
                    g: next_g,
                    pos: next,
                });
            }
        }
    }
    None
}

fn reconstruct(parent: &HashMap<IVec2, IVec2>, start: IVec2, goal: IVec2) -> Option<Vec<IVec2>> {
    let mut path = vec![goal];
    let mut cursor = goal;
    while cursor != start {
        cursor = *parent.get(&cursor)?;
        path.push(cursor);
        if path.len() > parent.len() + 1 {
            return None;
        }
    }
    path.reverse();
    Some(path)
}

fn manhattan(a: IVec2, b: IVec2) -> i32 {
    (a.x - b.x).abs() + (a.y - b.y).abs()
}

fn chunk_neighbors(grid: &Grid, chunk: IVec2) -> Vec<IVec2> {
    let mut nexts = Vec::with_capacity(4);
    for step in CARDINAL {
        let next = chunk + step;
        if grid.chunk_is_open(next) && !portals(grid, chunk, next).is_empty() {
            nexts.push(next);
        }
    }
    nexts
}

fn portals(grid: &Grid, from: IVec2, to: IVec2) -> Vec<(IVec2, IVec2)> {
    let delta = to - from;
    let size = grid.chunk_size();
    let (exit_origin, step_into, along) = if delta == IVec2::new(1, 0) {
        (
            IVec2::new((from.x + 1) * size - 1, from.y * size),
            IVec2::new(1, 0),
            IVec2::new(0, 1),
        )
    } else if delta == IVec2::new(-1, 0) {
        (
            IVec2::new(from.x * size, from.y * size),
            IVec2::new(-1, 0),
            IVec2::new(0, 1),
        )
    } else if delta == IVec2::new(0, 1) {
        (
            IVec2::new(from.x * size, (from.y + 1) * size - 1),
            IVec2::new(0, 1),
            IVec2::new(1, 0),
        )
    } else if delta == IVec2::new(0, -1) {
        (
            IVec2::new(from.x * size, from.y * size),
            IVec2::new(0, -1),
            IVec2::new(1, 0),
        )
    } else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for offset in 0..size {
        let exit = exit_origin + along * offset;
        let entry = exit + step_into;
        if grid.chunk_coord(exit) == from
            && grid.chunk_coord(entry) == to
            && grid.is_open(exit)
            && grid.is_open(entry)
        {
            found.push((exit, entry));
        }
    }
    found
}

fn stitch(grid: &Grid, start: IVec2, goal: IVec2, chunks: &[IVec2]) -> Option<Vec<IVec2>> {
    if chunks.is_empty() {
        return None;
    }
    let mut path = vec![start];
    let mut pos = start;
    for pair in chunks.windows(2) {
        let from = pair[0];
        let to = pair[1];
        let mut gates = portals(grid, from, to);
        gates
            .sort_by_key(|(exit, entry)| (manhattan(*exit, pos), exit.x, exit.y, entry.x, entry.y));
        let mut moved = false;
        for (exit, entry) in gates {
            let Some(segment) =
                astar_limited(grid, pos, exit, |cell| grid.chunk_coord(cell) == from)
            else {
                continue;
            };
            append_segment(&mut path, segment);
            if path.last().copied() != Some(entry) {
                path.push(entry);
            }
            pos = entry;
            moved = true;
            break;
        }
        if !moved {
            return None;
        }
    }
    let last = *chunks.last()?;
    let segment = astar_limited(grid, pos, goal, |cell| grid.chunk_coord(cell) == last)?;
    append_segment(&mut path, segment);
    Some(path)
}

fn append_segment(path: &mut Vec<IVec2>, segment: Vec<IVec2>) {
    let skip = usize::from(path.last() == segment.first());
    path.extend(segment.into_iter().skip(skip));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_cardinal_path(path: &[IVec2], start: IVec2, goal: IVec2) {
        assert_eq!(path.first().copied(), Some(start));
        assert_eq!(path.last().copied(), Some(goal));
        for pair in path.windows(2) {
            let step = pair[1] - pair[0];
            assert_eq!(step.x.abs() + step.y.abs(), 1);
        }
    }

    #[test]
    fn blocked_center_cell_changes_the_path() {
        let mut grid = Grid::walkable(5, 3, 4);
        let start = IVec2::new(0, 1);
        let goal = IVec2::new(4, 1);
        let center = IVec2::new(2, 1);
        let open_path = astar(&grid, start, goal).expect("open path");
        assert!(open_path.contains(&center));

        grid.cell_mut(center).unwrap().blocked = true;
        let blocked_path = astar(&grid, start, goal).expect("path around the block");
        assert!(!blocked_path.contains(&center));
        assert_cardinal_path(&blocked_path, start, goal);
    }

    #[test]
    fn opening_a_dirty_cell_restores_the_straight_path() {
        let mut grid = Grid::walkable(5, 3, 4);
        let start = IVec2::new(0, 1);
        let goal = IVec2::new(4, 1);
        let center = IVec2::new(2, 1);
        let mut dirty = Dirty::default();
        apply_walk_dirty(&mut grid, &mut dirty, center, center, &[center]);
        let around = astar(&grid, start, goal).expect("path around the block");
        assert!(!around.contains(&center));
        assert_eq!(around.last().copied(), Some(goal));

        grid.cell_mut(center).unwrap().blocked = false;
        let chunk = grid.chunk_coord(center);
        if !dirty.chunks.contains(&chunk) {
            dirty.chunks.push(chunk);
        }
        let straight = astar(&grid, start, goal).expect("straight path");
        let expected: Vec<IVec2> = (0..5).map(|x| IVec2::new(x, 1)).collect();
        assert_eq!(straight, expected);
        assert!(straight.contains(&center));
        assert!(repath_if_dirty(&straight, &[center]));
    }

    #[test]
    fn flow_field_neighbor_points_at_the_goal() {
        let mut grid = Grid::walkable(3, 3, 3);
        let blocked = IVec2::new(0, 0);
        grid.cell_mut(blocked).unwrap().blocked = true;
        let goal = IVec2::new(2, 1);
        let neighbor = IVec2::new(1, 1);
        let field = flow_field(&grid, goal);
        assert_eq!(field[grid.index(neighbor).unwrap()], goal - neighbor);
        assert_eq!(field[grid.index(goal).unwrap()], IVec2::ZERO);
        assert_eq!(field[grid.index(blocked).unwrap()], IVec2::ZERO);
    }

    #[test]
    fn take_one_chunk_returns_one_and_leaves_the_rest() {
        let mut dirty = Dirty {
            chunks: vec![IVec2::new(0, 0), IVec2::new(1, 0), IVec2::new(1, 1)],
        };
        let taken = take_one_chunk(&mut dirty).expect("a chunk");
        assert_eq!(taken, IVec2::new(0, 0));
        assert_eq!(dirty.chunks, vec![IVec2::new(1, 0), IVec2::new(1, 1)]);
        assert!(take_one_chunk(&mut Dirty::default()).is_none());
    }

    #[test]
    fn hierarchical_astar_avoids_a_fully_blocked_chunk() {
        let chunk_size = 4;
        let mut grid = Grid::walkable(12, 12, chunk_size);
        let blocked_chunk = IVec2::new(1, 1);
        let mut blocked_cells = Vec::new();
        for y in 0..chunk_size {
            for x in 0..chunk_size {
                let cell = IVec2::new(
                    blocked_chunk.x * chunk_size + x,
                    blocked_chunk.y * chunk_size + y,
                );
                let slot = grid.cell_mut(cell).unwrap();
                slot.surface = Surface::Blocked;
                slot.blocked = true;
                assert!(!grid.is_open(cell));
                blocked_cells.push(cell);
            }
        }
        assert!(!grid.chunk_is_open(blocked_chunk));

        let start = IVec2::new(0, 6);
        let goal = IVec2::new(11, 6);
        assert_ne!(grid.chunk_coord(start), grid.chunk_coord(goal));
        let path = hierarchical_astar(&grid, start, goal).expect("path around the chunk");
        assert_cardinal_path(&path, start, goal);
        for cell in &path {
            assert_ne!(grid.chunk_coord(*cell), blocked_chunk);
            assert!(!blocked_cells.contains(cell));
            assert!(grid.is_open(*cell));
        }
    }
}
