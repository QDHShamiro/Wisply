//! Linear elastic voxel finite elements on a rectilinear grid: 8-node hexahedra with
//! incompatible modes, matrix-free conjugate gradients preconditioned by geometric multigrid.
//!
//! Why incompatible modes (Wilson): a plain trilinear brick "locks" in bending and is far too
//! stiff with one or two elements across a board. These elements give pure bending exactly.
//! Every sum runs in a fixed order, so the result is the same for any number of threads.

use rayon::prelude::*;

/// Isotropic material (Pa).
#[derive(Clone, Copy, Debug)]
pub struct Elastic {
    pub e: f64,
    pub nu: f64,
}

/// One grid cell: material and the share of it that is solid (0 = empty).
#[derive(Clone, Copy, Debug, Default)]
pub struct Cell {
    pub mat: u8,
    pub frac: f32,
}

/// Node coordinates along each axis. Cell (i, j, k) spans `x[i]..x[i+1]` and so on.
#[derive(Clone, Debug)]
pub struct Grid {
    pub x: [Vec<f64>; 3],
}

impl Grid {
    pub fn cells(&self) -> [usize; 3] {
        [self.x[0].len() - 1, self.x[1].len() - 1, self.x[2].len() - 1]
    }
    pub fn cell_count(&self) -> usize {
        self.cells().iter().product()
    }
    pub fn node_count(&self) -> usize {
        self.x.iter().map(Vec::len).product()
    }
    pub fn cell_index(&self, i: usize, j: usize, k: usize) -> usize {
        let n = self.cells();
        i + n[0] * (j + n[1] * k)
    }
    pub fn node_index(&self, i: usize, j: usize, k: usize) -> usize {
        i + self.x[0].len() * (j + self.x[1].len() * k)
    }
    pub fn node_pos(&self, n: usize) -> [f64; 3] {
        let (a, b) = (self.x[0].len(), self.x[1].len());
        [self.x[0][n % a], self.x[1][n / a % b], self.x[2][n / (a * b)]]
    }
    /// Grid indices of the 8 corners of a cell, in local order (bit 0 = x, 1 = y, 2 = z).
    pub fn corners(&self, i: usize, j: usize, k: usize) -> [usize; 8] {
        std::array::from_fn(|a| self.node_index(i + (a & 1), j + (a >> 1 & 1), k + (a >> 2)))
    }
}

pub struct Problem {
    pub grid: Grid,
    /// one per cell of the grid
    pub cells: Vec<Cell>,
    pub mats: Vec<Elastic>,
    /// one per grid node: held in all three directions
    pub fixed: Vec<bool>,
    /// forces in N at grid nodes
    pub loads: Vec<(usize, [f64; 3])>,
}

pub struct Solution {
    /// displacement of every grid node in m (zero where there is no solid)
    pub u: Vec<[f64; 3]>,
    /// von Mises stress at every grid node in Pa, averaged over the cells around it
    pub vm: Vec<f32>,
    /// solid around each node (sum of the cell shares, 0 = no solid)
    pub weight: Vec<f32>,
    pub iterations: usize,
    /// remaining residual relative to the load
    pub residual: f64,
}

/// Element matrix of one box size and material, after the incompatible modes are condensed.
struct Kind {
    /// 24 x 24 stiffness, row major
    k: Vec<f64>,
    /// 9 x 24: the mode amplitudes are `-t * u`
    t: Vec<f64>,
    size: [f64; 3],
    mat: usize,
}

fn d_matrix(m: Elastic) -> [[f64; 6]; 6] {
    let lam = m.e * m.nu / ((1.0 + m.nu) * (1.0 - 2.0 * m.nu));
    let mu = m.e / (2.0 * (1.0 + m.nu));
    let mut d = [[0.0; 6]; 6];
    for i in 0..3 {
        for j in 0..3 {
            d[i][j] = lam + if i == j { 2.0 * mu } else { 0.0 };
        }
        d[i + 3][i + 3] = mu;
    }
    d
}

/// Strain (xx yy zz xy yz zx) of one displacement component `c` of a shape with gradient `g`.
fn strain_of(g: [f64; 3], c: usize) -> [f64; 6] {
    let mut s = [0.0; 6];
    s[c] = g[c];
    match c {
        0 => (s[3], s[5]) = (g[1], g[2]),
        1 => (s[3], s[4]) = (g[0], g[2]),
        _ => (s[4], s[5]) = (g[1], g[0]),
    }
    s
}

/// Columns of B (24 node dofs, then 9 mode dofs) at the local point `q` in -1..1.
fn b_columns(size: [f64; 3], q: [f64; 3]) -> [[f64; 6]; 33] {
    let mut b = [[0.0; 6]; 33];
    for a in 0..8 {
        let s: [f64; 3] = std::array::from_fn(|i| if a >> i & 1 == 1 { 1.0 } else { -1.0 });
        let f: [f64; 3] = std::array::from_fn(|i| 1.0 + s[i] * q[i]);
        let g = [
            s[0] * f[1] * f[2] / 8.0 * 2.0 / size[0],
            f[0] * s[1] * f[2] / 8.0 * 2.0 / size[1],
            f[0] * f[1] * s[2] / 8.0 * 2.0 / size[2],
        ];
        for c in 0..3 {
            b[3 * a + c] = strain_of(g, c);
        }
    }
    // modes 1 - q_m^2: the bending shapes a trilinear brick lacks
    for m in 0..3 {
        let mut g = [0.0; 3];
        g[m] = -2.0 * q[m] * 2.0 / size[m];
        for c in 0..3 {
            b[24 + 3 * m + c] = strain_of(g, c);
        }
    }
    b
}

fn element(size: [f64; 3], m: Elastic, mat: usize) -> Kind {
    let d = d_matrix(m);
    let mut full = vec![0.0f64; 33 * 33];
    let g = 1.0 / 3.0f64.sqrt();
    let w = size[0] * size[1] * size[2] / 8.0;
    for p in 0..8 {
        let q: [f64; 3] = std::array::from_fn(|i| if p >> i & 1 == 1 { g } else { -g });
        let b = b_columns(size, q);
        let db: Vec<[f64; 6]> =
            b.iter().map(|col| std::array::from_fn(|r| (0..6).map(|s| d[r][s] * col[s]).sum())).collect();
        for r in 0..33 {
            for c in 0..33 {
                full[r * 33 + c] += w * (0..6).map(|s| b[r][s] * db[c][s]).sum::<f64>();
            }
        }
    }
    // t = Kaa^-1 Kau (Gauss elimination, Kaa is positive definite)
    let mut aa = vec![0.0f64; 81];
    let mut t = vec![0.0f64; 9 * 24];
    for r in 0..9 {
        for c in 0..9 {
            aa[r * 9 + c] = full[(24 + r) * 33 + 24 + c];
        }
        for c in 0..24 {
            t[r * 24 + c] = full[(24 + r) * 33 + c];
        }
    }
    for p in 0..9 {
        let piv = aa[p * 9 + p];
        for c in 0..9 {
            aa[p * 9 + c] /= piv;
        }
        for c in 0..24 {
            t[p * 24 + c] /= piv;
        }
        for r in 0..9 {
            let f = aa[r * 9 + p];
            if r == p || f == 0.0 {
                continue;
            }
            for c in 0..9 {
                aa[r * 9 + c] -= f * aa[p * 9 + c];
            }
            for c in 0..24 {
                t[r * 24 + c] -= f * t[p * 24 + c];
            }
        }
    }
    let mut k = vec![0.0f64; 576];
    for r in 0..24 {
        for c in 0..24 {
            let cond: f64 = (0..9).map(|a| full[r * 33 + 24 + a] * t[a * 24 + c]).sum();
            k[r * 24 + c] = full[r * 33 + c] - cond;
        }
    }
    Kind { k, t, size, mat }
}

/// One solid cell of a level.
struct Elem {
    node: [u32; 8],
    kind: u32,
    frac: f64,
}

/// The grid of one multigrid level with only the solid cells and their nodes.
struct Level {
    grid: Grid,
    cells: Vec<Cell>,
    elems: Vec<Elem>,
    /// compact node -> grid node
    node: Vec<usize>,
    /// cells around each compact node: (element, corner)
    adj_at: Vec<u32>,
    adj: Vec<(u32, u8)>,
    fixed: Vec<bool>,
    /// inverse of the 3 x 3 diagonal block of every node
    inv: Vec<[f64; 9]>,
    omega: f64,
    /// to the coarser level: (coarse node, weight) of every fine node, and the reverse lists
    up: Vec<(u32, f64)>,
    up_at: Vec<u32>,
    down_at: Vec<u32>,
    down: Vec<(u32, f64)>,
}

const CHUNK: usize = 256;

impl Level {
    fn new(grid: Grid, cells: Vec<Cell>, held: &[bool], kinds: &[Kind], kind_of: &[u32]) -> Level {
        let n = grid.cells();
        let mut id = vec![u32::MAX; grid.node_count()];
        let mut node = Vec::new();
        let mut elems = Vec::new();
        for k in 0..n[2] {
            for j in 0..n[1] {
                for i in 0..n[0] {
                    let c = grid.cell_index(i, j, k);
                    if cells[c].frac <= 0.0 {
                        continue;
                    }
                    let nodes = grid.corners(i, j, k).map(|g| {
                        if id[g] == u32::MAX {
                            id[g] = node.len() as u32;
                            node.push(g);
                        }
                        id[g]
                    });
                    elems.push(Elem { node: nodes, kind: kind_of[c], frac: cells[c].frac as f64 });
                }
            }
        }
        let mut adj_at = vec![0u32; node.len() + 1];
        for e in &elems {
            for &v in &e.node {
                adj_at[v as usize + 1] += 1;
            }
        }
        for i in 0..node.len() {
            adj_at[i + 1] += adj_at[i];
        }
        let mut fill = adj_at.clone();
        let mut adj = vec![(0u32, 0u8); elems.len() * 8];
        for (ei, e) in elems.iter().enumerate() {
            for (a, &v) in e.node.iter().enumerate() {
                adj[fill[v as usize] as usize] = (ei as u32, a as u8);
                fill[v as usize] += 1;
            }
        }
        let fixed: Vec<bool> = node.iter().map(|&g| held[g]).collect();
        let inv: Vec<[f64; 9]> = (0..node.len())
            .into_par_iter()
            .map(|v| {
                if fixed[v] {
                    return [0.0; 9];
                }
                let mut b = [0.0; 9];
                for &(e, a) in &adj[adj_at[v] as usize..adj_at[v + 1] as usize] {
                    let (e, a) = (&elems[e as usize], a as usize);
                    let k = &kinds[e.kind as usize].k;
                    for r in 0..3 {
                        for c in 0..3 {
                            b[r * 3 + c] += e.frac * k[(3 * a + r) * 24 + 3 * a + c];
                        }
                    }
                }
                invert3(b)
            })
            .collect();
        Level {
            grid,
            cells,
            elems,
            node,
            adj_at,
            adj,
            fixed,
            inv,
            omega: 0.5,
            up: Vec::new(),
            up_at: Vec::new(),
            down_at: Vec::new(),
            down: Vec::new(),
        }
    }

    fn dofs(&self) -> usize {
        self.node.len() * 3
    }

    /// `out = K u` (held dofs stay 0). Each node gathers from its own cells: no shared writes.
    fn mul(&self, kinds: &[Kind], u: &[f64], out: &mut [f64]) {
        out.par_chunks_mut(3 * CHUNK).enumerate().for_each(|(ch, part)| {
            for (i, o) in part.chunks_mut(3).enumerate() {
                let v = ch * CHUNK + i;
                let mut s = [0.0f64; 3];
                if !self.fixed[v] {
                    for &(e, a) in &self.adj[self.adj_at[v] as usize..self.adj_at[v + 1] as usize] {
                        let (e, a) = (&self.elems[e as usize], a as usize);
                        let k = &kinds[e.kind as usize].k;
                        let mut x = [0.0f64; 24];
                        for (b, &n) in e.node.iter().enumerate() {
                            let n = n as usize * 3;
                            x[3 * b..3 * b + 3].copy_from_slice(&u[n..n + 3]);
                        }
                        for (r, s) in s.iter_mut().enumerate() {
                            let row = &k[(3 * a + r) * 24..(3 * a + r + 1) * 24];
                            let mut t = 0.0;
                            for c in 0..24 {
                                t += row[c] * x[c];
                            }
                            *s += e.frac * t;
                        }
                    }
                }
                o.copy_from_slice(&s);
            }
        });
    }

    /// `x += omega D^-1 (rhs - K x)`
    fn smooth(&self, kinds: &[Kind], rhs: &[f64], x: &mut [f64], tmp: &mut [f64]) {
        self.mul(kinds, x, tmp);
        x.par_chunks_mut(3).enumerate().for_each(|(v, x)| {
            let m = &self.inv[v];
            let r: [f64; 3] = std::array::from_fn(|c| rhs[3 * v + c] - tmp[3 * v + c]);
            for c in 0..3 {
                x[c] += self.omega * (m[3 * c] * r[0] + m[3 * c + 1] * r[1] + m[3 * c + 2] * r[2]);
            }
        });
    }

    /// Damping from the largest eigenvalue of D^-1 K (power iteration with a fixed start).
    fn tune(&mut self, kinds: &[Kind]) {
        let n = self.dofs();
        let mut x: Vec<f64> =
            (0..n)
                .map(|i| {
                    if self.fixed[i / 3] { 0.0 } else { (crate::math::hash32(i as u32) as f64 / u32::MAX as f64) - 0.5 }
                })
                .collect();
        let mut y = vec![0.0; n];
        let mut top = 1.0;
        for _ in 0..12 {
            let len = dot(&x, &x).sqrt();
            if len.is_nan() || len <= 0.0 {
                break;
            }
            x.iter_mut().for_each(|v| *v /= len);
            self.mul(kinds, &x, &mut y);
            x.par_chunks_mut(3).enumerate().for_each(|(v, x)| {
                let m = &self.inv[v];
                for c in 0..3 {
                    x[c] = m[3 * c] * y[3 * v] + m[3 * c + 1] * y[3 * v + 1] + m[3 * c + 2] * y[3 * v + 2];
                }
            });
            top = dot(&x, &x).sqrt();
        }
        self.omega = (1.3 / (1.1 * top).max(1e-9)).min(1.0);
    }
}

fn invert3(m: [f64; 9]) -> [f64; 9] {
    let c = [
        m[4] * m[8] - m[5] * m[7],
        m[2] * m[7] - m[1] * m[8],
        m[1] * m[5] - m[2] * m[4],
        m[5] * m[6] - m[3] * m[8],
        m[0] * m[8] - m[2] * m[6],
        m[2] * m[3] - m[0] * m[5],
        m[3] * m[7] - m[4] * m[6],
        m[1] * m[6] - m[0] * m[7],
        m[0] * m[4] - m[1] * m[3],
    ];
    let det = m[0] * c[0] + m[1] * c[3] + m[2] * c[6];
    if det == 0.0 || !det.is_finite() {
        return [0.0; 9];
    }
    c.map(|v| v / det)
}

/// Dot product with fixed chunks, so the rounding does not depend on the thread count.
fn dot(a: &[f64], b: &[f64]) -> f64 {
    let parts: Vec<f64> =
        a.par_chunks(4096).zip(b.par_chunks(4096)).map(|(a, b)| a.iter().zip(b).map(|(a, b)| a * b).sum()).collect();
    parts.iter().sum()
}

/// Dense Cholesky factor of the free dofs of the coarsest level.
struct Direct {
    free: Vec<usize>,
    l: Vec<f64>,
}

impl Direct {
    fn new(lv: &Level, kinds: &[Kind]) -> Direct {
        let free: Vec<usize> = (0..lv.dofs()).filter(|d| !lv.fixed[d / 3]).collect();
        let n = free.len();
        let mut at = vec![usize::MAX; lv.dofs()];
        for (i, &d) in free.iter().enumerate() {
            at[d] = i;
        }
        let mut a = vec![0.0f64; n * n];
        for e in &lv.elems {
            let k = &kinds[e.kind as usize].k;
            for r in 0..24 {
                let i = at[e.node[r / 3] as usize * 3 + r % 3];
                if i == usize::MAX {
                    continue;
                }
                for c in 0..24 {
                    let j = at[e.node[c / 3] as usize * 3 + c % 3];
                    if j != usize::MAX {
                        a[i * n + j] += e.frac * k[r * 24 + c];
                    }
                }
            }
        }
        let top = (0..n).map(|i| a[i * n + i]).fold(0.0f64, f64::max);
        for j in 0..n {
            let s: f64 = (0..j).map(|k| a[j * n + k] * a[j * n + k]).sum();
            let d = (a[j * n + j] - s).max(top * 1e-12).sqrt().max(f64::MIN_POSITIVE);
            a[j * n + j] = d;
            for i in j + 1..n {
                let s: f64 = a[i * n..i * n + j].iter().zip(&a[j * n..j * n + j]).map(|(x, y)| x * y).sum();
                a[i * n + j] = (a[i * n + j] - s) / d;
            }
        }
        Direct { free, l: a }
    }

    fn solve(&self, b: &[f64], x: &mut [f64]) {
        let n = self.free.len();
        let l = &self.l;
        let mut y = vec![0.0; n];
        for i in 0..n {
            let s: f64 = (0..i).map(|k| l[i * n + k] * y[k]).sum();
            y[i] = (b[self.free[i]] - s) / l[i * n + i];
        }
        for i in (0..n).rev() {
            let s: f64 = (i + 1..n).map(|k| l[k * n + i] * y[k]).sum();
            y[i] = (y[i] - s) / l[i * n + i];
        }
        x.fill(0.0);
        for (i, &d) in self.free.iter().enumerate() {
            x[d] = y[i];
        }
    }
}

struct Multigrid {
    levels: Vec<Level>,
    direct: Option<Direct>,
}

/// Small enough for a dense factorisation.
const DIRECT_DOFS: usize = 900;

impl Multigrid {
    fn cycle(&self, kinds: &[Kind], at: usize, rhs: &[f64], x: &mut [f64]) {
        let lv = &self.levels[at];
        let n = lv.dofs();
        let mut tmp = vec![0.0; n];
        x.fill(0.0);
        if at + 1 == self.levels.len() {
            match &self.direct {
                Some(d) => d.solve(rhs, x),
                None => (0..60).for_each(|_| lv.smooth(kinds, rhs, x, &mut tmp)),
            }
            return;
        }
        for _ in 0..2 {
            lv.smooth(kinds, rhs, x, &mut tmp);
        }
        lv.mul(kinds, x, &mut tmp);
        let res: Vec<f64> = rhs.iter().zip(&tmp).map(|(a, b)| a - b).collect();
        let coarse = &self.levels[at + 1];
        let mut down = vec![0.0; coarse.dofs()];
        down.par_chunks_mut(3).enumerate().for_each(|(c, out)| {
            if coarse.fixed[c] {
                return;
            }
            for &(f, w) in &lv.down[lv.down_at[c] as usize..lv.down_at[c + 1] as usize] {
                let f = f as usize;
                if !lv.fixed[f] {
                    for a in 0..3 {
                        out[a] += w * res[3 * f + a];
                    }
                }
            }
        });
        let mut fix = vec![0.0; coarse.dofs()];
        self.cycle(kinds, at + 1, &down, &mut fix);
        x.par_chunks_mut(3).enumerate().for_each(|(f, x)| {
            if lv.fixed[f] {
                return;
            }
            for &(c, w) in &lv.up[lv.up_at[f] as usize..lv.up_at[f + 1] as usize] {
                for a in 0..3 {
                    x[a] += w * fix[3 * c as usize + a];
                }
            }
        });
        for _ in 0..2 {
            lv.smooth(kinds, rhs, x, &mut tmp);
        }
    }
}

/// Which axes to halve next: the finely divided ones first, so cells stay close to cubes.
fn coarsen_axes(g: &Grid) -> [bool; 3] {
    let n = g.cells();
    let typical: [f64; 3] = std::array::from_fn(|a| (g.x[a][n[a]] - g.x[a][0]) / n[a] as f64);
    let small = (0..3).filter(|&a| n[a] > 1).map(|a| typical[a]).fold(f64::INFINITY, f64::min);
    std::array::from_fn(|a| n[a] > 1 && typical[a] <= small * 1.6)
}

/// Grid with every second node line removed along the chosen axes, and for every old node line
/// the two new ones it lies between: (index, index, share of the second).
fn coarse_axis(x: &[f64], halve: bool) -> (Vec<f64>, Vec<(usize, usize, f64)>, Vec<usize>) {
    let n = x.len() - 1;
    let keep: Vec<usize> = if halve { (0..n).step_by(2).chain([n]).collect() } else { (0..=n).collect() };
    let coarse: Vec<f64> = keep.iter().map(|&i| x[i]).collect();
    let mut between = Vec::with_capacity(x.len());
    let mut c = 0;
    for i in 0..x.len() {
        while c + 1 < keep.len() && keep[c + 1] <= i {
            c += 1;
        }
        if keep[c] == i {
            between.push((c, c, 0.0));
        } else {
            between.push((c, c + 1, (x[i] - coarse[c]) / (coarse[c + 1] - coarse[c])));
        }
    }
    // coarse cell of every fine cell
    let cell = (0..n).map(|i| between[i].0).collect();
    (coarse, between, cell)
}

/// Element kinds of a level: one per box size and material that occurs.
fn kinds_for(g: &Grid, cells: &[Cell], mats: &[Elastic], kinds: &mut Vec<Kind>) -> Vec<u32> {
    let n = g.cells();
    let span = (0..3).map(|a| g.x[a][n[a]] - g.x[a][0]).fold(0.0f64, f64::max);
    // widths that differ only by rounding share one matrix
    let q = |w: f64| (w / span.max(1e-30) * 1e7).round() as i64;
    let mut seen: std::collections::BTreeMap<(i64, i64, i64, u8), u32> = kinds
        .iter()
        .enumerate()
        .map(|(i, k)| ((q(k.size[0]), q(k.size[1]), q(k.size[2]), k.mat as u8), i as u32))
        .collect();
    let mut of = vec![0u32; cells.len()];
    for k in 0..n[2] {
        for j in 0..n[1] {
            for i in 0..n[0] {
                let c = g.cell_index(i, j, k);
                if cells[c].frac <= 0.0 {
                    continue;
                }
                let size = [g.x[0][i + 1] - g.x[0][i], g.x[1][j + 1] - g.x[1][j], g.x[2][k + 1] - g.x[2][k]];
                let m = cells[c].mat;
                of[c] = *seen.entry((q(size[0]), q(size[1]), q(size[2]), m)).or_insert_with(|| {
                    kinds.push(element(size, mats[m as usize], m as usize));
                    kinds.len() as u32 - 1
                });
            }
        }
    }
    of
}

/// The next coarser level of `fine`, with the transfer weights stored in `fine`.
fn coarsen(fine: &mut Level, held: &[bool], mats: &[Elastic], kinds: &mut Vec<Kind>) -> Option<(Level, Vec<bool>)> {
    let axes = coarsen_axes(&fine.grid);
    if !axes.iter().any(|a| *a) {
        return None;
    }
    let parts: Vec<_> = (0..3).map(|a| coarse_axis(&fine.grid.x[a], axes[a])).collect();
    let grid = Grid { x: std::array::from_fn(|a| parts[a].0.clone()) };
    let n = fine.grid.cells();
    let mut vol = vec![0.0f64; grid.cell_count()];
    let mut best: Vec<(f64, u8)> = vec![(0.0, 0); grid.cell_count()];
    for k in 0..n[2] {
        for j in 0..n[1] {
            for i in 0..n[0] {
                let cell = fine.cells[fine.grid.cell_index(i, j, k)];
                if cell.frac <= 0.0 {
                    continue;
                }
                let x = &fine.grid.x;
                let v = cell.frac as f64 * (x[0][i + 1] - x[0][i]) * (x[1][j + 1] - x[1][j]) * (x[2][k + 1] - x[2][k]);
                let c = grid.cell_index(parts[0].2[i], parts[1].2[j], parts[2].2[k]);
                vol[c] += v;
                if v > best[c].0 {
                    best[c] = (v, cell.mat);
                }
            }
        }
    }
    let m = grid.cells();
    let mut cells = vec![Cell::default(); grid.cell_count()];
    for k in 0..m[2] {
        for j in 0..m[1] {
            for i in 0..m[0] {
                let c = grid.cell_index(i, j, k);
                if vol[c] > 0.0 {
                    let x = &grid.x;
                    let full = (x[0][i + 1] - x[0][i]) * (x[1][j + 1] - x[1][j]) * (x[2][k + 1] - x[2][k]);
                    cells[c] = Cell { mat: best[c].1, frac: (vol[c] / full).min(1.0) as f32 };
                }
            }
        }
    }
    // a coarse node is held when the fine node in the same place is
    let mut coarse_held = vec![false; grid.node_count()];
    let fine_at: [Vec<usize>; 3] = std::array::from_fn(|a| {
        parts[a].0.iter().map(|x| fine.grid.x[a].iter().position(|f| f == x).unwrap_or(0)).collect()
    });
    for k in 0..grid.x[2].len() {
        for j in 0..grid.x[1].len() {
            for i in 0..grid.x[0].len() {
                coarse_held[grid.node_index(i, j, k)] =
                    held[fine.grid.node_index(fine_at[0][i], fine_at[1][j], fine_at[2][k])];
            }
        }
    }
    let kind_of = kinds_for(&grid, &cells, mats, kinds);
    let coarse = Level::new(grid, cells, &coarse_held, kinds, &kind_of);
    let mut id = vec![u32::MAX; coarse.grid.node_count()];
    for (c, &g) in coarse.node.iter().enumerate() {
        id[g] = c as u32;
    }
    let width = fine.grid.x[0].len();
    let height = fine.grid.x[1].len();
    fine.up_at = vec![0];
    for &g in &fine.node {
        let ijk = [g % width, g / width % height, g / (width * height)];
        let b: [(usize, usize, f64); 3] = std::array::from_fn(|a| parts[a].1[ijk[a]]);
        for corner in 0..8 {
            let mut w = 1.0;
            let at: [usize; 3] = std::array::from_fn(|a| {
                let second = corner >> a & 1 == 1;
                w *= if second { b[a].2 } else { 1.0 - b[a].2 };
                if second { b[a].1 } else { b[a].0 }
            });
            if w > 0.0 {
                let c = id[coarse.grid.node_index(at[0], at[1], at[2])];
                if c != u32::MAX {
                    fine.up.push((c, w));
                }
            }
        }
        fine.up_at.push(fine.up.len() as u32);
    }
    let mut down_at = vec![0u32; coarse.node.len() + 1];
    for &(c, _) in &fine.up {
        down_at[c as usize + 1] += 1;
    }
    for i in 0..coarse.node.len() {
        down_at[i + 1] += down_at[i];
    }
    let mut fill = down_at.clone();
    let mut down = vec![(0u32, 0.0); fine.up.len()];
    for f in 0..fine.node.len() {
        for &(c, w) in &fine.up[fine.up_at[f] as usize..fine.up_at[f + 1] as usize] {
            down[fill[c as usize] as usize] = (f as u32, w);
            fill[c as usize] += 1;
        }
    }
    fine.down_at = down_at;
    fine.down = down;
    Some((coarse, coarse_held))
}

/// Solve `K u = f`. Every solid cell must be joined by faces to a held node, otherwise the
/// loose piece can move freely and there is no answer ([`joined`] removes such pieces).
pub fn solve(p: &Problem) -> Result<Solution, String> {
    let mut kinds: Vec<Kind> = Vec::new();
    let kind_of = kinds_for(&p.grid, &p.cells, &p.mats, &mut kinds);
    let top = Level::new(p.grid.clone(), p.cells.clone(), &p.fixed, &kinds, &kind_of);
    if top.elems.is_empty() {
        return Err("nothing solid to compute".into());
    }
    if !top.fixed.iter().any(|f| *f) {
        return Err("nothing is held".into());
    }
    let n = top.dofs();
    let mut f = vec![0.0; n];
    {
        let mut id = vec![usize::MAX; p.grid.node_count()];
        for (c, &g) in top.node.iter().enumerate() {
            id[g] = c;
        }
        for &(g, v) in &p.loads {
            let c = id.get(g).copied().unwrap_or(usize::MAX);
            if c != usize::MAX && !top.fixed[c] {
                for a in 0..3 {
                    f[3 * c + a] += v[a];
                }
            }
        }
    }
    let mut levels = vec![top];
    let mut held = p.fixed.clone();
    while levels.last().is_some_and(|l| l.dofs() > DIRECT_DOFS) && levels.len() < 16 {
        let Some(last) = levels.last_mut() else { break };
        let Some((next, next_held)) = coarsen(last, &held, &p.mats, &mut kinds) else { break };
        held = next_held;
        levels.push(next);
    }
    for l in &mut levels {
        l.tune(&kinds);
    }
    let direct = levels.last().filter(|l| l.dofs() <= DIRECT_DOFS * 4).map(|l| Direct::new(l, &kinds));
    let mg = Multigrid { levels, direct };
    let fine = &mg.levels[0];

    // preconditioned conjugate gradients
    let mut u = vec![0.0; n];
    let mut r = f.clone();
    let mut z = vec![0.0; n];
    let mut q = vec![0.0; n];
    mg.cycle(&kinds, 0, &r, &mut z);
    let mut d = z.clone();
    let mut rz = dot(&r, &z);
    let load = dot(&f, &f).sqrt();
    let mut rel = if load > 0.0 { 1.0 } else { 0.0 };
    let mut it = 0;
    while it < MAX_ITERATIONS && rel > TOLERANCE {
        fine.mul(&kinds, &d, &mut q);
        let dq = dot(&d, &q);
        if dq.is_nan() || dq <= 0.0 {
            break;
        }
        let alpha = rz / dq;
        u.par_iter_mut().zip(&d).for_each(|(u, d)| *u += alpha * d);
        r.par_iter_mut().zip(&q).for_each(|(r, q)| *r -= alpha * q);
        it += 1;
        rel = dot(&r, &r).sqrt() / load;
        if !rel.is_finite() || rel <= TOLERANCE {
            break;
        }
        mg.cycle(&kinds, 0, &r, &mut z);
        let next = dot(&r, &z);
        let beta = next / rz;
        rz = next;
        d.par_iter_mut().zip(&z).for_each(|(d, z)| *d = z + beta * *d);
    }
    if !rel.is_finite() || u.iter().any(|v| !v.is_finite()) {
        return Err("the solver did not converge".into());
    }
    Ok(results(p, fine, &kinds, &u, it, rel))
}

const MAX_ITERATIONS: usize = 600;
const TOLERANCE: f64 = 1e-6;

/// Displacements and nodal stresses on the grid.
fn results(p: &Problem, lv: &Level, kinds: &[Kind], u: &[f64], iterations: usize, residual: f64) -> Solution {
    let nn = p.grid.node_count();
    let mut out = vec![[0.0; 3]; nn];
    for (c, &g) in lv.node.iter().enumerate() {
        out[g] = [u[3 * c], u[3 * c + 1], u[3 * c + 2]];
    }
    // stress at the corners of every cell (the surface lies there), with the mode strains
    let corner: Vec<[[f64; 6]; 8]> = lv
        .elems
        .par_iter()
        .map(|e| {
            let k = &kinds[e.kind as usize];
            let mut x = [0.0; 33];
            for (b, &n) in e.node.iter().enumerate() {
                let n = n as usize * 3;
                x[3 * b..3 * b + 3].copy_from_slice(&u[n..n + 3]);
            }
            for a in 0..9 {
                x[24 + a] = -(0..24).map(|c| k.t[a * 24 + c] * x[c]).sum::<f64>();
            }
            let d = d_matrix(p.mats[k.mat]);
            std::array::from_fn(|a| {
                let q = std::array::from_fn(|i| if a >> i & 1 == 1 { 1.0 } else { -1.0 });
                let b = b_columns(k.size, q);
                let strain: [f64; 6] = std::array::from_fn(|s| (0..33).map(|c| b[c][s] * x[c]).sum());
                std::array::from_fn(|r| (0..6).map(|s| d[r][s] * strain[s]).sum())
            })
        })
        .collect();
    let mut sum = vec![[0.0f64; 6]; lv.node.len()];
    let mut weight = vec![0.0f64; lv.node.len()];
    for (e, stress) in lv.elems.iter().zip(&corner) {
        for (a, &n) in e.node.iter().enumerate() {
            let n = n as usize;
            weight[n] += e.frac;
            for s in 0..6 {
                sum[n][s] += e.frac * stress[a][s];
            }
        }
    }
    let mut vm = vec![0.0f32; nn];
    let mut solid = vec![0.0f32; nn];
    for (c, &g) in lv.node.iter().enumerate() {
        let w = weight[c];
        if w > 0.0 {
            vm[g] = von_mises(sum[c].map(|v| v / w)) as f32;
            solid[g] = w as f32;
        }
    }
    Solution { u: out, vm, weight: solid, iterations, residual }
}

pub fn von_mises(s: [f64; 6]) -> f64 {
    let [x, y, z, xy, yz, zx] = s;
    (0.5 * ((x - y).powi(2) + (y - z).powi(2) + (z - x).powi(2)) + 3.0 * (xy * xy + yz * yz + zx * zx)).sqrt()
}

/// Empty every cell that is not joined by faces to a cell touching a held node.
pub fn joined(grid: &Grid, cells: &mut [Cell], fixed: &[bool]) {
    let n = grid.cells();
    let mut seen = vec![false; cells.len()];
    let mut stack = Vec::new();
    for k in 0..n[2] {
        for j in 0..n[1] {
            for i in 0..n[0] {
                let c = grid.cell_index(i, j, k);
                if cells[c].frac > 0.0 && grid.corners(i, j, k).iter().any(|&v| fixed[v]) {
                    seen[c] = true;
                    stack.push([i, j, k]);
                }
            }
        }
    }
    while let Some(at) = stack.pop() {
        for a in 0..3 {
            for step in [-1isize, 1] {
                let Some(v) = at[a].checked_add_signed(step).filter(|v| *v < n[a]) else { continue };
                let mut to = at;
                to[a] = v;
                let c = grid.cell_index(to[0], to[1], to[2]);
                if !seen[c] && cells[c].frac > 0.0 {
                    seen[c] = true;
                    stack.push(to);
                }
            }
        }
    }
    for (c, s) in cells.iter_mut().zip(seen) {
        if !s {
            *c = Cell::default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A solid box beam `len x h x w` along x with `n` cells, held at x = 0, forces on the end.
    fn beam(len: f64, h: f64, w: f64, n: [usize; 3], force: [f64; 3], m: Elastic) -> Problem {
        let line = |l: f64, c: usize| (0..=c).map(|i| l * i as f64 / c as f64).collect::<Vec<_>>();
        let grid = Grid { x: [line(len, n[0]), line(h, n[1]), line(w, n[2])] };
        let cells = vec![Cell { mat: 0, frac: 1.0 }; grid.cell_count()];
        let fixed = (0..grid.node_count()).map(|i| grid.node_pos(i)[0] == 0.0).collect();
        // a uniform load on the end face: a quarter of each face to each of its corners
        let mut loads = Vec::new();
        for k in 0..n[2] {
            for j in 0..n[1] {
                for c in 0..4 {
                    let share = 1.0 / (4 * n[1] * n[2]) as f64;
                    loads.push((grid.node_index(n[0], j + (c & 1), k + (c >> 1)), force.map(|f| f * share)));
                }
            }
        }
        Problem { grid, cells, mats: vec![m], fixed, loads }
    }

    const STEEL: Elastic = Elastic { e: 200e9, nu: 0.3 };

    #[test]
    fn element_is_free_of_rigid_motion_and_symmetric() {
        let k = element([0.01, 0.02, 0.005], STEEL, 0).k;
        let top = k.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        for r in 0..24 {
            for c in 0..24 {
                assert!((k[r * 24 + c] - k[c * 24 + r]).abs() < top * 1e-9, "sym {r} {c}");
            }
            // moving all nodes by the same amount costs nothing
            for axis in 0..3 {
                let s: f64 = (0..8).map(|a| k[r * 24 + 3 * a + axis]).sum();
                assert!(s.abs() < top * 1e-9, "rigid {r} {axis}: {s}");
            }
        }
    }

    #[test]
    fn cantilever_tip_deflection_matches_beam_theory() {
        let (h, w, p) = (0.02, 0.02, 100.0);
        for slender in [5.0, 10.0, 20.0] {
            let len = slender * h;
            let n = [(len / h * 4.0) as usize, 4, 4];
            let s = solve(&beam(len, h, w, n, [0.0, -p, 0.0], STEEL)).unwrap();
            let tip = s.u.iter().map(|u| -u[1]).fold(0.0, f64::max);
            let i = w * h * h * h / 12.0;
            let g = STEEL.e / (2.0 * (1.0 + STEEL.nu));
            // Timoshenko: bending plus shear with kappa = 5/6
            let want = p * len.powi(3) / (3.0 * STEEL.e * i) + p * len / (5.0 / 6.0 * g * w * h);
            let off = tip / want - 1.0;
            println!(
                "cantilever L/h={slender}: {:.4} mm, formula {:.4} mm, {:+.1}%, {} it",
                tip * 1e3,
                want * 1e3,
                off * 100.0,
                s.iterations
            );
            assert!(off.abs() < 0.10, "L/h={slender}: {off}");
            assert!(s.residual <= TOLERANCE, "residual {}", s.residual);
        }
    }

    #[test]
    fn one_cell_across_a_beam_does_not_lock() {
        let (len, h, p) = (0.2, 0.01, 10.0);
        let s = solve(&beam(len, h, h, [20, 1, 1], [0.0, -p, 0.0], STEEL)).unwrap();
        let tip = s.u.iter().map(|u| -u[1]).fold(0.0, f64::max);
        let want = p * len.powi(3) / (3.0 * STEEL.e * h.powi(4) / 12.0);
        assert!((tip / want - 1.0).abs() < 0.10, "{tip} {want}");
    }

    #[test]
    fn bending_stress_one_height_from_the_wall() {
        let (len, h, w, p) = (0.2, 0.02, 0.02, 100.0);
        let pr = beam(len, h, w, [40, 4, 4], [0.0, -p, 0.0], STEEL);
        let s = solve(&pr).unwrap();
        let worst = (0..pr.grid.node_count())
            .filter(|&n| (pr.grid.node_pos(n)[0] - h).abs() < 1e-9)
            .map(|n| s.vm[n] as f64)
            .fold(0.0, f64::max);
        let want = p * (len - h) * (h / 2.0) / (w * h * h * h / 12.0);
        println!("bending stress at x=h: {:.2} MPa, formula {:.2} MPa", worst / 1e6, want / 1e6);
        assert!((worst / want - 1.0).abs() < 0.10, "{worst} {want}");
    }

    #[test]
    fn axial_bar_stretches_like_the_formula() {
        let (len, a, p) = (0.2, 0.02, 1000.0);
        let pr = beam(len, a, a, [20, 2, 2], [p, 0.0, 0.0], STEEL);
        let s = solve(&pr).unwrap();
        let tip = (0..pr.grid.node_count()).map(|n| s.u[n][0]).fold(0.0, f64::max);
        let want = p * len / (STEEL.e * a * a);
        let mid = s.vm[pr.grid.node_index(10, 1, 1)] as f64;
        println!("axial: {:.6} mm, formula {:.6} mm, stress {:.3} MPa", tip * 1e3, want * 1e3, mid / 1e6);
        assert!((tip / want - 1.0).abs() < 0.03, "{tip} {want}");
        assert!((mid / (p / (a * a)) - 1.0).abs() < 0.03, "{mid}");
    }

    #[test]
    fn same_result_for_any_thread_count() {
        let pr = beam(0.2, 0.02, 0.02, [80, 8, 8], [0.0, -10.0, 0.0], STEEL);
        let run = |t| rayon::ThreadPoolBuilder::new().num_threads(t).build().unwrap().install(|| solve(&pr).unwrap());
        let (a, b) = (run(1), run(4));
        assert_eq!(a.iterations, b.iterations);
        assert!(a.u.iter().zip(&b.u).all(|(a, b)| a == b) && a.vm == b.vm);
        println!("81x9x9 nodes: {} iterations", a.iterations);
    }

    #[test]
    fn loose_cells_are_dropped() {
        let mut pr = beam(0.3, 0.02, 0.02, [30, 2, 2], [0.0, -1.0, 0.0], STEEL);
        for j in 0..2 {
            for k in 0..2 {
                pr.cells[pr.grid.cell_index(10, j, k)] = Cell::default();
            }
        }
        joined(&pr.grid, &mut pr.cells, &pr.fixed);
        assert_eq!(pr.cells.iter().filter(|c| c.frac > 0.0).count(), 10 * 4);
        assert!(solve(&pr).is_ok());
    }
}
