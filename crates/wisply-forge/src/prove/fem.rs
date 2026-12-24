//! Linear elastic voxel finite elements on a rectilinear grid: 8-node hexahedra with
//! incompatible modes, solved directly ([`super::chol`]).
//!
//! Why incompatible modes (Wilson): a plain trilinear brick "locks" in bending and is far too
//! stiff with one or two elements across a board. These elements give pure bending exactly.
//! Every sum runs in a fixed order, so the result is the same for any number of threads.

use rayon::prelude::*;

use super::chol;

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

/// One solid cell.
struct Elem {
    node: [u32; 8],
    kind: u32,
    frac: f64,
}

/// Only the solid cells and their nodes.
struct Mesh {
    elems: Vec<Elem>,
    /// compact node -> grid node
    node: Vec<usize>,
}

impl Mesh {
    fn new(grid: &Grid, cells: &[Cell], kind_of: &[u32]) -> Mesh {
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
        Mesh { elems, node }
    }

    /// `K u`, three values per compact node.
    fn mul(&self, kinds: &[Kind], u: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; u.len()];
        for e in &self.elems {
            let k = &kinds[e.kind as usize].k;
            let x: [f64; 24] = std::array::from_fn(|i| u[e.node[i / 3] as usize * 3 + i % 3]);
            for (r, row) in k.chunks_exact(24).enumerate() {
                out[e.node[r / 3] as usize * 3 + r % 3] += e.frac * row.iter().zip(&x).map(|(k, x)| k * x).sum::<f64>();
            }
        }
        out
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// Element kinds: one per box size and material that occurs.
fn kinds_for(g: &Grid, cells: &[Cell], mats: &[Elastic], kinds: &mut Vec<Kind>) -> Vec<u32> {
    let n = g.cells();
    let span = (0..3).map(|a| g.x[a][n[a]] - g.x[a][0]).fold(0.0f64, f64::max);
    // widths that differ only by rounding share one matrix
    let q = |w: f64| (w / span.max(1e-30) * 1e7).round() as i64;
    let mut seen = std::collections::BTreeMap::new();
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

/// Solve `K u = f`. Every solid cell must be joined by faces to a held node, otherwise the
/// loose piece can move freely and there is no answer ([`joined`] removes such pieces).
pub fn solve(p: &Problem) -> Result<Solution, String> {
    let mut kinds: Vec<Kind> = Vec::new();
    let kind_of = kinds_for(&p.grid, &p.cells, &p.mats, &mut kinds);
    let mesh = Mesh::new(&p.grid, &p.cells, &kind_of);
    if mesh.elems.is_empty() {
        return Err("nothing solid to compute".into());
    }
    if !mesh.node.iter().any(|&g| p.fixed[g]) {
        return Err("nothing is held".into());
    }
    // the unknowns are the nodes that are not held
    let mut free = vec![None; mesh.node.len()];
    let mut at = Vec::new();
    let (width, height) = (p.grid.x[0].len(), p.grid.x[1].len());
    for (c, &g) in mesh.node.iter().enumerate() {
        if !p.fixed[g] {
            free[c] = Some(at.len() as u32);
            at.push([(g % width) as u32, (g / width % height) as u32, (g / (width * height)) as u32]);
        }
    }
    let elems: Vec<chol::Elem> = mesh
        .elems
        .iter()
        .map(|e| chol::Elem { node: e.node.map(|n| free[n as usize]), k: &kinds[e.kind as usize].k, scale: e.frac })
        .collect();
    let mut compact = vec![None; p.grid.node_count()];
    for (c, &g) in mesh.node.iter().enumerate() {
        compact[g] = free[c];
    }
    let mut f = vec![0.0; at.len() * 3];
    for &(g, v) in &p.loads {
        if let Some(n) = compact.get(g).copied().flatten() {
            for a in 0..3 {
                f[3 * n as usize + a] += v[a];
            }
        }
    }
    let x = chol::Factor::new(&at, &elems)?.solve(&f);
    let mut u = vec![0.0; mesh.node.len() * 3];
    for (c, n) in free.iter().enumerate() {
        if let Some(n) = n {
            u[3 * c..3 * c + 3].copy_from_slice(&x[3 * *n as usize..][..3]);
        }
    }
    if u.iter().any(|v| !v.is_finite()) {
        return Err("the equations have no finite answer".into());
    }
    // what is left over, on the free nodes
    let mut left = mesh.mul(&kinds, &u);
    for (c, &g) in mesh.node.iter().enumerate() {
        for a in 0..3 {
            left[3 * c + a] = match compact[g] {
                Some(n) => f[3 * n as usize + a] - left[3 * c + a],
                None => 0.0,
            };
        }
    }
    let load = dot(&f, &f).sqrt();
    let residual = if load > 0.0 { dot(&left, &left).sqrt() / load } else { 0.0 };
    Ok(results(p, &mesh, &kinds, &u, residual))
}

/// Displacements and nodal stresses on the grid.
fn results(p: &Problem, lv: &Mesh, kinds: &[Kind], u: &[f64], residual: f64) -> Solution {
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
    Solution { u: out, vm, weight: solid, residual }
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
                "cantilever L/h={slender}: {:.4} mm, formula {:.4} mm, {:+.1}%",
                tip * 1e3,
                want * 1e3,
                off * 100.0
            );
            assert!(off.abs() < 0.10, "L/h={slender}: {off}");
            assert!(s.residual < 1e-6, "residual {}", s.residual);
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
        assert!(a.u.iter().zip(&b.u).all(|(a, b)| a == b) && a.vm == b.vm);
        assert!(a.residual < 1e-6, "{}", a.residual);
        println!("81x9x9 nodes: residual {:.1e}", a.residual);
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
