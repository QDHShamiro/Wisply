//! Stress under a load: voxels of the built model, where it is held, where the force pushes,
//! and what the worst places are.

use crate::pipeline::Model;

use super::fem::{self, Elastic, Grid, Problem};
use super::mech::{self, Class, Mech};
use super::solid::{P3, Solid, add, len, mul, p3, sub, unit};
use super::voxel::{self, Voxels};

pub const DEFAULT_CELLS: usize = 10_000;

#[derive(Clone, Debug)]
pub struct Load {
    pub part: String,
    pub newtons: f64,
    /// scene coordinates; without it the force spreads over the side it pushes on
    pub at: Option<P3>,
    /// direction of the force
    pub dir: P3,
}

#[derive(Clone, Debug)]
pub struct Setup {
    pub loads: Vec<Load>,
    /// a side ("bottom", "back", ...) or a part name
    pub fix: String,
    /// one material for everything (`mat=`), else each part's own
    pub mat: Option<Mech>,
    /// printed plastic: share of infill, 0..1
    pub infill: f64,
    pub nozzle: f64,
    pub cells: usize,
}

pub struct Stress {
    pub grid: Grid,
    /// per grid node
    pub u: Vec<[f64; 3]>,
    pub vm: Vec<f32>,
    pub weight: Vec<f32>,
    /// von Mises stress at the worst place, Pa, and where (model coordinates)
    pub max_vm: f64,
    pub at: P3,
    pub part: String,
    /// largest movement, m
    pub deflection: f64,
    pub strength: f64,
    pub safety: f64,
    pub material: &'static str,
    pub class: Class,
    /// (infill, strength factor against a solid part)
    pub infill: Option<(f64, f64)>,
    pub newtons: f64,
    /// where each force acts (middle of its faces) and its direction
    /// where each load acts, its direction and its force in N
    pub arrows: Vec<(P3, P3, f64)>,
    pub cells: usize,
    pub residual: f64,
    pub notes: Vec<String>,
}

/// An error with the way out of it.
pub type Fail = (String, String);

fn fail<T>(msg: impl Into<String>, hint: impl Into<String>) -> Result<T, Fail> {
    Err((msg.into(), hint.into()))
}

/// Node numbers of a part and everything hanging on it.
pub fn part_nodes(model: &Model, name: &str) -> Result<Vec<bool>, Fail> {
    let hit = |n: &str| n == name;
    let loose = |n: &str| n.eq_ignore_ascii_case(name);
    let exact = model.nodes.iter().any(|n| hit(&n.name));
    let mut keep: Vec<bool> = model.nodes.iter().map(|n| if exact { hit(&n.name) } else { loose(&n.name) }).collect();
    if !keep.iter().any(|k| *k) {
        let names: Vec<&str> = model.nodes.iter().map(|n| n.name.as_str()).take(20).collect();
        return fail(format!("no part named '{name}'"), format!("parts: {}", names.join(", ")));
    }
    // parents come before children
    for i in 0..model.nodes.len() {
        if model.nodes[i].parent.is_some_and(|p| p < keep.len() && keep[p]) {
            keep[i] = true;
        }
    }
    Ok(keep)
}

/// One face of a cell: the axis it looks along and to which side.
#[derive(Clone, Copy)]
struct Face {
    cell: [usize; 3],
    axis: usize,
    up: bool,
}

impl Face {
    fn corners(&self, g: &Grid) -> [usize; 4] {
        let c = g.corners(self.cell[0], self.cell[1], self.cell[2]);
        let mut out = [0; 4];
        let mut n = 0;
        for (a, &v) in c.iter().enumerate() {
            if (a >> self.axis & 1 == 1) == self.up {
                out[n] = v;
                n += 1;
            }
        }
        out
    }
    fn centre(&self, g: &Grid) -> P3 {
        mul(self.corners(g).iter().fold([0.0; 3], |s, &n| add(s, g.node_pos(n))), 0.25)
    }
    fn area(&self, g: &Grid) -> f64 {
        (0..3).filter(|&a| a != self.axis).map(|a| g.x[a][self.cell[a] + 1] - g.x[a][self.cell[a]]).product()
    }
}

fn cells_of(g: &Grid) -> impl Iterator<Item = [usize; 3]> + '_ {
    let n = g.cells();
    (0..g.cell_count()).map(move |c| [c % n[0], c / n[0] % n[1], c / (n[0] * n[1])])
}

/// Faces of the part that are on its outside.
fn open_faces(v: &Voxels, mine: &dyn Fn(usize) -> bool) -> Vec<Face> {
    let n = v.grid.cells();
    let mut out = Vec::new();
    for cell in cells_of(&v.grid) {
        if !mine(v.grid.cell_index(cell[0], cell[1], cell[2])) {
            continue;
        }
        for axis in 0..3 {
            for up in [false, true] {
                let next = if up { Some(cell[axis] + 1).filter(|&x| x < n[axis]) } else { cell[axis].checked_sub(1) };
                let covered = next.is_some_and(|x| {
                    let mut to = cell;
                    to[axis] = x;
                    mine(v.grid.cell_index(to[0], to[1], to[2]))
                });
                if !covered {
                    out.push(Face { cell, axis, up });
                }
            }
        }
    }
    out
}

/// The faces a force pushes on.
fn loaded_faces(v: &Voxels, mine: &dyn Fn(usize) -> bool, load: &Load, shift: P3) -> Vec<Face> {
    let axis = (0..3).max_by(|&a, &b| load.dir[a].abs().total_cmp(&load.dir[b].abs())).unwrap_or(1);
    let up = load.dir[axis] < 0.0;
    let all = open_faces(v, mine);
    let Some(at) = load.at else {
        // the outermost face of every column, seen from where the force comes
        let mut best: std::collections::BTreeMap<(usize, usize), Face> = Default::default();
        for f in all.into_iter().filter(|f| f.axis == axis && f.up == up) {
            let key = (f.cell[(axis + 1) % 3], f.cell[(axis + 2) % 3]);
            let e = best.entry(key).or_insert(f);
            if (up && f.cell[axis] > e.cell[axis]) || (!up && f.cell[axis] < e.cell[axis]) {
                *e = f;
            }
        }
        return best.into_values().collect();
    };
    let point = add(at, shift);
    let dist = |f: &Face| len(sub(f.centre(&v.grid), point));
    let Some(near) = all.iter().copied().min_by(|a, b| {
        // a face looking against the force wins when two are about as near
        let cost = |f: &Face| dist(f) * if f.axis == axis && f.up == up { 1.0 } else { 1.3 };
        cost(a).total_cmp(&cost(b))
    }) else {
        return Vec::new();
    };
    let centre = near.centre(&v.grid);
    let width = near.area(&v.grid).sqrt();
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for f in &all {
        let c = f.centre(&v.grid);
        for a in 0..3 {
            (lo[a], hi[a]) = (lo[a].min(c[a]), hi[a].max(c[a]));
        }
    }
    let span = (0..3).map(|a| hi[a] - lo[a]).fold(0.0, f64::max);
    let radius = (width * 1.5).max(span * 0.03);
    all.into_iter()
        .filter(|f| f.axis == near.axis && f.up == near.up && len(sub(f.centre(&v.grid), centre)) <= radius)
        .collect()
}

fn held_nodes(model: &Model, v: &Voxels, fix: &str) -> Result<Vec<bool>, Fail> {
    let g = &v.grid;
    let mut fixed = vec![false; g.node_count()];
    let side = match fix {
        "bottom" => Some((1, false)),
        "top" => Some((1, true)),
        "left" => Some((0, false)),
        "right" => Some((0, true)),
        "back" => Some((2, false)),
        "front" => Some((2, true)),
        _ => None,
    };
    let is_part = model.nodes.iter().any(|n| n.name == fix);
    if let Some((axis, up)) = side.filter(|_| !is_part) {
        let used: Vec<usize> = cells_of(g)
            .filter(|c| v.cells[g.cell_index(c[0], c[1], c[2])].frac > 0.0)
            .flat_map(|c| g.corners(c[0], c[1], c[2]))
            .collect();
        let at = |n: usize| g.node_pos(n)[axis];
        let edge = used
            .iter()
            .map(|&n| at(n))
            .fold(if up { f64::NEG_INFINITY } else { f64::INFINITY }, |m, x| if up { m.max(x) } else { m.min(x) });
        let slack = (g.x[axis][g.x[axis].len() - 1] - g.x[axis][0]) * 2e-3;
        for n in used {
            if (at(n) - edge).abs() <= slack {
                fixed[n] = true;
            }
        }
    } else {
        let keep = part_nodes(model, fix)?;
        for c in cells_of(g) {
            let i = g.cell_index(c[0], c[1], c[2]);
            if v.cells[i].frac > 0.0 && keep.get(v.part[i] as usize) == Some(&true) {
                for n in g.corners(c[0], c[1], c[2]) {
                    fixed[n] = true;
                }
            }
        }
    }
    Ok(fixed)
}

struct Box3 {
    lo: P3,
    hi: P3,
}

impl Box3 {
    fn of(points: impl Iterator<Item = P3>) -> Box3 {
        let mut b = Box3 { lo: [f64::INFINITY; 3], hi: [f64::NEG_INFINITY; 3] };
        for p in points {
            for a in 0..3 {
                (b.lo[a], b.hi[a]) = (b.lo[a].min(p[a]), b.hi[a].max(p[a]));
            }
        }
        b
    }
    fn distance(&self, p: P3) -> f64 {
        (0..3).map(|a| (self.lo[a] - p[a]).max(p[a] - self.hi[a]).max(0.0).powi(2)).sum::<f64>().sqrt()
    }
}

/// Places next to the held edge, where a perfect clamp makes stresses no real part has:
/// a box around each held patch and how far from it the values are ignored.
fn clamp_zones(v: &Voxels, fixed: &[bool], longest: f64, cell: f64) -> Vec<(Box3, f64)> {
    let g = &v.grid;
    let mut edge = vec![false; fixed.len()];
    for c in cells_of(g) {
        if v.cells[g.cell_index(c[0], c[1], c[2])].frac <= 0.0 {
            continue;
        }
        let k = g.corners(c[0], c[1], c[2]);
        if k.iter().any(|&n| !fixed[n]) {
            for n in k {
                edge[n] |= fixed[n];
            }
        }
    }
    let (w, h, d) = (g.x[0].len(), g.x[1].len(), g.x[2].len());
    let mut zones = Vec::new();
    for start in 0..edge.len() {
        if !edge[start] {
            continue;
        }
        edge[start] = false;
        let mut group = vec![start];
        let mut i = 0;
        while i < group.len() {
            let n = group[i];
            i += 1;
            let at = [n % w, n / w % h, n / (w * h)];
            for o in 0..27usize {
                let to: [Option<usize>; 3] =
                    std::array::from_fn(|a| at[a].checked_add_signed((o / [1, 3, 9][a] % 3) as isize - 1));
                if let [Some(x), Some(y), Some(z)] = to
                    && x < w
                    && y < h
                    && z < d
                    && edge[g.node_index(x, y, z)]
                {
                    edge[g.node_index(x, y, z)] = false;
                    group.push(g.node_index(x, y, z));
                }
            }
        }
        let b = Box3::of(group.iter().map(|&n| g.node_pos(n)));
        let mut size = sub(b.hi, b.lo);
        size.sort_by(f64::total_cmp);
        zones.push((b, (size[1] * 0.25).min(longest * 0.1).max(cell)));
        if zones.len() >= 200 {
            break;
        }
    }
    zones
}

struct Pushed {
    /// N at grid nodes
    forces: Vec<(usize, P3)>,
    /// around concentrated loads
    zones: Vec<Box3>,
    newtons: f64,
    /// the force acts on something soft, so soft places count
    soft: bool,
    arrows: Vec<(P3, P3, f64)>,
}

fn push_loads(model: &Model, v: &Voxels, mechs: &[Mech], fixed: &[bool], list: &[Load]) -> Result<Pushed, Fail> {
    let shift = p3(model.shift);
    let mut out = Pushed { forces: Vec::new(), zones: Vec::new(), newtons: 0.0, soft: false, arrows: Vec::new() };
    for load in list {
        let keep = part_nodes(model, &load.part)?;
        let mine = |c: usize| v.cells[c].frac > 0.0 && keep.get(v.part[c] as usize) == Some(&true);
        let faces = loaded_faces(v, &mine, load, shift);
        let area: f64 = faces.iter().map(|f| f.area(&v.grid)).sum();
        if area <= 0.0 {
            return fail(
                format!("'{}' does not touch what is held", load.part),
                "the loaded part must be connected to the fixed part (no gap)",
            );
        }
        let dir = unit(load.dir);
        let mut on_held = 0.0;
        for f in &faces {
            let share = f.area(&v.grid) / area;
            for n in f.corners(&v.grid) {
                out.forces.push((n, mul(dir, load.newtons * share / 4.0)));
                if fixed[n] {
                    on_held += share / 4.0;
                }
            }
        }
        if on_held > 0.95 {
            return fail(
                format!("the force on '{}' goes straight into the held area", load.part),
                "load a part that is away from the fixing, or choose another fix=",
            );
        }
        if load.at.is_some() {
            out.zones.push(Box3::of(faces.iter().flat_map(|f| f.corners(&v.grid)).map(|n| v.grid.node_pos(n))));
        }
        out.soft |= (0..v.cells.len()).any(|c| mine(c) && mechs[v.cells[c].mat as usize].class == Class::Soft);
        out.newtons += load.newtons;
        let middle = faces.iter().fold([0.0; 3], |s, f| add(s, mul(f.centre(&v.grid), f.area(&v.grid) / area)));
        out.arrows.push((middle, dir, load.newtons));
    }
    Ok(out)
}

/// What the solution says: the worst node, its cell, and the movement.
struct Reading {
    node: usize,
    /// stress over strength there
    ratio: f64,
    c: usize,
    /// solid volume of the voxels, m3
    volume: f64,
    deflection: f64,
    newtons: f64,
}

fn read_off(
    v: &Voxels,
    mechs: &[Mech],
    fixed: &[bool],
    s: &fem::Solution,
    longest: f64,
    load: Pushed,
) -> Result<Reading, Fail> {
    // the cell that says what a node is made of, and how solid it is there
    let g = &v.grid;
    let mut main = vec![(0.0f32, usize::MAX); g.node_count()];
    let mut volume = 0.0;
    let mut widths: Vec<f64> = Vec::new();
    for c in cells_of(g) {
        let i = g.cell_index(c[0], c[1], c[2]);
        if v.cells[i].frac <= 0.0 {
            continue;
        }
        let w: [f64; 3] = std::array::from_fn(|a| g.x[a][c[a] + 1] - g.x[a][c[a]]);
        volume += w[0] * w[1] * w[2] * v.cells[i].frac as f64;
        widths.push(w[0].max(w[1]).max(w[2]));
        for n in g.corners(c[0], c[1], c[2]) {
            if v.cells[i].frac > main[n].0 {
                main[n] = (v.cells[i].frac, i);
            }
        }
    }
    widths.sort_by(f64::total_cmp);
    let cell = widths.get(widths.len() / 2).copied().unwrap_or(0.0);
    let mut zones = clamp_zones(v, fixed, longest, cell);
    zones.extend(load.zones.into_iter().map(|b| (b, cell)));

    let mut deflection = 0.0f64;
    let mut worst: Option<(f64, usize)> = None;
    // second choice for models so small that everything is near an edge
    let mut any: Option<(f64, usize)> = None;
    for n in 0..g.node_count() {
        if s.weight[n] <= 0.0 {
            continue;
        }
        deflection = deflection.max(len(s.u[n]));
        let (frac, c) = main[n];
        if c == usize::MAX {
            continue;
        }
        let m = mechs[v.cells[c].mat as usize];
        if m.class == Class::Soft && !load.soft {
            continue;
        }
        let ratio = s.vm[n] as f64 / m.strength;
        if any.is_none_or(|a| ratio > a.0) {
            any = Some((ratio, n));
        }
        let p = g.node_pos(n);
        if frac < 0.5 || zones.iter().any(|(b, d)| b.distance(p) < *d) {
            continue;
        }
        if worst.is_none_or(|a| ratio > a.0) {
            worst = Some((ratio, n));
        }
    }
    let Some((ratio, node)) = worst.or(any) else {
        return fail("no place to read a stress from", "load a part of a material that can carry");
    };
    Ok(Reading { node, ratio, c: main[node].1, volume, deflection, newtons: load.newtons })
}

pub fn run(model: &Model, solid: &Solid, setup: &Setup) -> Result<Stress, Fail> {
    if solid.tri.is_empty() {
        return fail("the model has no surface to compute", "build a solid part first");
    }
    let mut v = voxel::voxelize(solid, setup.cells);
    if v.filled() == 0 {
        return fail("the model has no volume", "parts need closed surfaces with some thickness");
    }
    let mechs: Vec<Mech> = v
        .materials
        .iter()
        .map(|&m| setup.mat.unwrap_or_else(|| model.mats.get(m as usize).map_or(mech::TABLE[0], mech::of)))
        .collect();
    let fixed = held_nodes(model, &v, &setup.fix)?;
    if !fixed.iter().any(|f| *f) {
        return fail(
            format!("'{}' holds nothing", setup.fix),
            "fix=bottom, or fix=PART with a part that is big enough",
        );
    }
    let mut kept = v.cells.clone();
    fem::joined(&v.grid, &mut kept, &fixed);
    // a whole part or a single piece of one (one book of a row): both are drawn grey, so say which
    let dropped: Vec<String> = (0..model.nodes.len())
        .filter_map(|n| {
            let fill = |cells: &[fem::Cell]| -> f32 {
                cells.iter().zip(&v.part).filter(|&(_, &p)| p as usize == n).map(|(c, _)| c.frac).sum()
            };
            let (all, left) = (fill(&v.cells), fill(&kept));
            // under one percent is a sliver of the voxel grid, not a piece of the model
            (all - left > all * 0.01).then(|| {
                let name = &model.nodes[n].name;
                if left > 0.0 { format!("part of {name}") } else { name.clone() }
            })
        })
        .take(4)
        .collect();
    v.cells = kept;

    let mut pushed = push_loads(model, &v, &mechs, &fixed, &setup.loads)?;
    let problem = Problem {
        grid: v.grid.clone(),
        cells: v.cells.clone(),
        mats: mechs.iter().map(|m| Elastic { e: m.e, nu: m.nu }).collect(),
        fixed: fixed.clone(),
        loads: std::mem::take(&mut pushed.forces),
    };
    let s = fem::solve(&problem).map_err(|e| (e, "check that the parts touch and are not paper thin".to_string()))?;

    let arrows = pushed.arrows.clone();
    let read = read_off(&v, &mechs, &fixed, &s, solid.size, pushed)?;
    let Reading { node, ratio, c, volume, deflection, newtons } = read;
    let m = mechs[v.cells[c].mat as usize];

    let mut notes = Vec::new();
    if !dropped.is_empty() {
        notes.push(format!("not attached to the fixing, left out (grey): {}", dropped.join(", ")));
    }
    if m.class == Class::Wood {
        notes.push("wood: along-grain values; across the grain it is about 20 x weaker".into());
    }
    if m.class == Class::Soft {
        notes.push("soft material: it gives way long before it breaks".into());
    }
    if s.residual > 1e-3 {
        notes.push("very uneven cells, the numbers are rough".into());
    }
    if deflection > solid.size * 0.1 {
        notes.push("bends so far that the linear model no longer holds".into());
    }
    let printed = m.class == Class::Plastic && solid.size <= 0.5;
    let infill = printed.then(|| {
        let wall = solid.area() * 3.0 * setup.nozzle;
        let shell = (wall / volume.max(1e-12)).min(1.0);
        let fill = setup.infill.clamp(0.0, 1.0);
        (fill, shell + (1.0 - shell) * fill.powf(1.5))
    });
    let safety = if ratio > 0.0 { 1.0 / ratio } else { f64::INFINITY };
    let g = &v.grid;
    Ok(Stress {
        max_vm: s.vm[node] as f64,
        at: g.node_pos(node),
        part: model.nodes.get(v.part[c] as usize).map(|n| n.name.clone()).unwrap_or_default(),
        deflection,
        strength: m.strength,
        safety,
        material: m.name,
        class: m.class,
        infill,
        newtons,
        arrows,
        cells: v.filled(),
        residual: s.residual,
        notes,
        u: s.u,
        vm: s.vm,
        weight: s.weight,
        grid: v.grid,
    })
}

impl Stress {
    /// Stress (Pa) and movement (m) at a point of the model, from the solid nodes around it.
    pub fn sample(&self, p: P3) -> Option<(f64, P3)> {
        let g = &self.grid;
        let n = g.cells();
        let at: [usize; 3] =
            std::array::from_fn(|a| g.x[a].partition_point(|&v| v <= p[a]).saturating_sub(1).min(n[a] - 1));
        // the cell around the point first, then its neighbours (the point is on a surface)
        for o in [13usize, 4, 10, 12, 14, 16, 22, 1, 3, 5, 7, 9, 11, 15, 17, 19, 21, 23, 25, 0, 2, 6, 8, 18, 20, 24, 26]
        {
            let to: [Option<usize>; 3] = std::array::from_fn(|a| {
                at[a].checked_add_signed((o / [1, 3, 9][a] % 3) as isize - 1).filter(|&v| v < n[a])
            });
            let [Some(i), Some(j), Some(k)] = to else { continue };
            let t: [f64; 3] = std::array::from_fn(|a| {
                let c = [i, j, k][a];
                ((p[a] - g.x[a][c]) / (g.x[a][c + 1] - g.x[a][c])).clamp(0.0, 1.0)
            });
            let (mut sum, mut vm, mut u) = (0.0, 0.0, [0.0; 3]);
            for (c, node) in g.corners(i, j, k).into_iter().enumerate() {
                if self.weight[node] <= 0.0 {
                    continue;
                }
                let w: f64 = (0..3).map(|a| if c >> a & 1 == 1 { t[a] } else { 1.0 - t[a] }).product::<f64>() + 1e-6;
                sum += w;
                vm += w * self.vm[node] as f64;
                u = add(u, mul(self.u[node], w));
            }
            if sum > 0.01 {
                return Some((vm / sum, mul(u, 1.0 / sum)));
            }
        }
        None
    }
}
