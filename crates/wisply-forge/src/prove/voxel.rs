//! A solid as a rectilinear grid of cells. Grid planes sit on the large flat faces, so a
//! board or a wall gets cells of exactly its thickness.

use std::collections::BTreeMap;

use super::fem::{Cell, Grid};
use super::solid::Solid;

/// Total cells of the grid, empty ones included: caps memory for any model.
const MAX_GRID: usize = 1_200_000;

pub struct Voxels {
    pub grid: Grid,
    /// share of every cell that is solid, `mat` = index into `materials`
    pub cells: Vec<Cell>,
    /// part (node) that fills most of each cell
    pub part: Vec<u32>,
    /// model material index for every `Cell::mat`
    pub materials: Vec<u32>,
}

impl Voxels {
    pub fn filled(&self) -> usize {
        self.cells.iter().filter(|c| c.frac > 0.0).count()
    }
}

/// Grid lines of one axis: the ends, the big faces across it, then even steps of `h` or less.
fn axis(solid: &Solid, a: usize, h: f64) -> Vec<f64> {
    let (lo, hi) = (solid.min()[a], solid.max()[a]);
    let quantum = (solid.size * 1e-6).max(1e-9);
    let mut faces: BTreeMap<i64, (f64, f64)> = BTreeMap::new();
    for (t, n) in solid.tri.iter().zip(&solid.normal) {
        if n[a].abs() > 0.999_99 {
            let at = t[0][a];
            let area =
                super::solid::len(super::solid::cross(super::solid::sub(t[1], t[0]), super::solid::sub(t[2], t[0])));
            let e = faces.entry((at / quantum).round() as i64).or_insert((at, 0.0));
            e.1 += area;
        }
    }
    let mut order: Vec<(f64, f64)> = faces.into_values().collect();
    order.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.total_cmp(&b.0)));
    let gap = h * 0.2;
    let mut lines = vec![lo, hi];
    for (at, area) in order {
        if lines.len() >= 300 {
            break;
        }
        // tiny faces (screw heads, trim) are not worth a plane
        if area > h * h && lines.iter().all(|l| (l - at).abs() >= gap) {
            lines.push(at);
        }
    }
    lines.sort_by(f64::total_cmp);
    let mut out = vec![lo];
    for w in lines.windows(2) {
        let n = (((w[1] - w[0]) / h - 0.05).ceil().max(1.0) as usize).min(2000);
        out.extend((1..=n).map(|i| if i == n { w[1] } else { w[0] + (w[1] - w[0]) * i as f64 / n as f64 }));
    }
    out
}

fn fill(solid: &Solid, grid: Grid, ss: usize) -> Voxels {
    let n = grid.cells();
    let mut materials: Vec<u32> = Vec::new();
    // per cell: volume, and the volume of its biggest owner
    let mut vol = vec![0.0f32; grid.cell_count()];
    let mut best = vec![(0.0f32, u32::MAX); grid.cell_count()];
    let z = grid.x[2].clone();
    let mut column: Vec<Vec<(u32, f32)>> = vec![Vec::new(); n[2]];
    let mut current = None;
    let mut flush = |at: (usize, usize), column: &mut Vec<Vec<(u32, f32)>>| {
        for (k, c) in column.iter_mut().enumerate() {
            let cell = grid.cell_index(at.0, at.1, k);
            for &(tri, v) in c.iter() {
                vol[cell] += v;
                if v > best[cell].0 {
                    best[cell] = (v, tri);
                }
            }
            c.clear();
        }
    };
    solid.columns(&grid.x[0], &grid.x[1], ss, |i, j, area, a, b, tri| {
        if current != Some((i, j)) {
            if let Some(at) = current {
                flush(at, &mut column);
            }
            current = Some((i, j));
        }
        let mut k = z.partition_point(|&v| v <= a).saturating_sub(1);
        while k < n[2] && z[k] < b {
            let v = ((b.min(z[k + 1]) - a.max(z[k])).max(0.0) * area) as f32;
            if v > 0.0 {
                let (node, mat) = (solid.node[tri as usize], solid.mat[tri as usize]);
                match column[k].iter_mut().find(|e| solid.node[e.0 as usize] == node && solid.mat[e.0 as usize] == mat)
                {
                    Some(e) => e.1 += v,
                    None => column[k].push((tri, v)),
                }
            }
            k += 1;
        }
    });
    if let Some(at) = current {
        flush(at, &mut column);
    }
    let mut cells = vec![Cell::default(); grid.cell_count()];
    let mut part = vec![u32::MAX; grid.cell_count()];
    for k in 0..n[2] {
        for j in 0..n[1] {
            for i in 0..n[0] {
                let c = grid.cell_index(i, j, k);
                let x = &grid.x;
                let full = (x[0][i + 1] - x[0][i]) * (x[1][j + 1] - x[1][j]) * (x[2][k + 1] - x[2][k]);
                let frac = (vol[c] as f64 / full.max(1e-30)).min(1.0);
                // slivers add nothing but trouble to the solver
                if frac < 0.06 {
                    continue;
                }
                let tri = best[c].1 as usize;
                let m = solid.mat[tri];
                let at = materials.iter().position(|&v| v == m).unwrap_or_else(|| {
                    materials.push(m);
                    materials.len() - 1
                });
                part[c] = solid.node[tri];
                cells[c] = Cell { mat: at.min(255) as u8, frac: if frac > 0.995 { 1.0 } else { frac as f32 } };
            }
        }
    }
    Voxels { grid, cells, part, materials }
}

/// Voxels of `solid` with about `budget` filled cells.
pub fn voxelize(solid: &Solid, budget: usize) -> Voxels {
    let budget = budget.clamp(200, 250_000);
    let volume: f64 =
        solid.tri.iter().map(|t| super::solid::dot(t[0], super::solid::cross(t[1], t[2])) / 6.0).sum::<f64>().abs();
    let size = solid.size;
    let mut h = (volume / budget as f64).cbrt().clamp(size / 400.0, size / 16.0);
    let mut tries = 0;
    loop {
        let grid = Grid { x: std::array::from_fn(|a| axis(solid, a, h)) };
        if grid.cell_count() > MAX_GRID && tries < 12 {
            h *= 1.25;
            tries += 1;
            continue;
        }
        let v = fill(solid, grid, 3);
        if v.filled() <= budget * 2 || tries >= 12 {
            return v;
        }
        h *= (v.filled() as f64 / budget as f64).cbrt().max(1.15);
        tries += 1;
    }
}
