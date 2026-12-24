//! Sparse Cholesky for the voxel grid: nested dissection along grid planes, then multifrontal
//! elimination. A direct solve cannot stall on thin boards the way an iterative one does.
//! Unknowns are three per node; dense work runs on separate rows, so threads never change a bit.

use rayon::prelude::*;

/// Factor entries (8 bytes each) and widest front allowed: caps memory for any model.
const MAX_ENTRIES: usize = 60_000_000;
const MAX_FRONT: usize = 6_000;
/// Columns eliminated together.
const BLOCK: usize = 32;
/// Groups of nodes this small are not cut further.
const LEAF: usize = 40;

/// One element: its free nodes (`None` = held) and a dense 24 x 24 matrix, times `scale`.
pub struct Elem<'a> {
    pub node: [Option<u32>; 8],
    pub k: &'a [f64],
    pub scale: f64,
}

struct Super {
    /// own nodes are `first..first + own` in elimination order
    first: usize,
    own: usize,
    /// later nodes this front touches, ascending
    bound: Vec<u32>,
    children: Vec<usize>,
    elems: Vec<u32>,
}

pub struct Factor {
    tree: Vec<Super>,
    /// per front: the eliminated columns of all its rows, row major
    l: Vec<Vec<f64>>,
    /// elimination order of every node
    rank: Vec<u32>,
}

/// Cut `ids` by the grid plane with the fewest nodes that still splits them fairly.
fn cut(at: &[[u32; 3]], ids: Vec<u32>, tree: &mut Vec<Super>, order: &mut Vec<u32>) -> usize {
    let mut best: Option<(usize, usize, u32)> = None;
    if ids.len() > LEAF {
        for a in 0..3 {
            let lo = ids.iter().map(|&i| at[i as usize][a]).min().unwrap_or(0);
            let hi = ids.iter().map(|&i| at[i as usize][a]).max().unwrap_or(0);
            let mut count = vec![0usize; (hi - lo + 1) as usize];
            for &i in &ids {
                count[(at[i as usize][a] - lo) as usize] += 1;
            }
            let mut before = 0;
            for (c, &n) in count.iter().enumerate() {
                let smaller = before.min(ids.len() - before - n);
                if smaller * 10 >= ids.len() * 3 && best.is_none_or(|b| n < b.0) {
                    best = Some((n, a, lo + c as u32));
                }
                before += n;
            }
        }
        // no fair plane: the middle one of the longest side
        if best.is_none() {
            let spread = |a: usize| {
                let lo = ids.iter().map(|&i| at[i as usize][a]).min().unwrap_or(0);
                ids.iter().map(|&i| at[i as usize][a]).max().unwrap_or(0) - lo
            };
            let a = (0..3).max_by_key(|&a| spread(a)).unwrap_or(0);
            if spread(a) >= 2 {
                let mut values: Vec<u32> = ids.iter().map(|&i| at[i as usize][a]).collect();
                values.sort_unstable();
                best = Some((0, a, values[values.len() / 2]));
            }
        }
    }
    let (own, children) = match best {
        None => (ids, Vec::new()),
        Some((_, a, plane)) => {
            let side = |want: std::cmp::Ordering| {
                ids.iter().copied().filter(|&i| at[i as usize][a].cmp(&plane) == want).collect::<Vec<u32>>()
            };
            let (left, mid, right) =
                (side(std::cmp::Ordering::Less), side(std::cmp::Ordering::Equal), side(std::cmp::Ordering::Greater));
            let children = [left, right].into_iter().filter(|s| !s.is_empty()).map(|s| cut(at, s, tree, order));
            let children: Vec<usize> = children.collect();
            (mid, children)
        }
    };
    let first = order.len();
    order.extend_from_slice(&own);
    tree.push(Super { first, own: own.len(), bound: Vec::new(), children, elems: Vec::new() });
    tree.len() - 1
}

/// Which nodes each front reaches and which elements it assembles.
fn analyse(at: &[[u32; 3]], elems: &[Elem]) -> Result<(Vec<Super>, Vec<u32>), String> {
    let mut tree = Vec::new();
    let mut order = Vec::new();
    cut(at, (0..at.len() as u32).collect(), &mut tree, &mut order);
    let mut rank = vec![0u32; at.len()];
    for (r, &n) in order.iter().enumerate() {
        rank[n as usize] = r as u32;
    }
    let mut owner = vec![0u32; at.len()];
    for (s, f) in tree.iter().enumerate() {
        owner[f.first..f.first + f.own].fill(s as u32);
    }
    for (e, el) in elems.iter().enumerate() {
        if let Some(low) = el.node.iter().flatten().map(|&n| rank[n as usize]).min() {
            tree[owner[low as usize] as usize].elems.push(e as u32);
        }
    }
    let mut entries = 0usize;
    for s in 0..tree.len() {
        let end = (tree[s].first + tree[s].own) as u32;
        let mut bound: Vec<u32> = tree[s]
            .elems
            .iter()
            .flat_map(|&e| elems[e as usize].node.into_iter().flatten().map(|n| rank[n as usize]))
            .chain(tree[s].children.iter().flat_map(|&c| tree[c].bound.iter().copied()))
            .filter(|&r| r >= end)
            .collect();
        bound.sort_unstable();
        bound.dedup();
        let (p, m) = (tree[s].own * 3, (tree[s].own + bound.len()) * 3);
        entries = entries.saturating_add(m * p);
        if m > MAX_FRONT || entries > MAX_ENTRIES {
            return Err("the grid is too fine to solve in memory: lower cells=".into());
        }
        tree[s].bound = bound;
    }
    Ok((tree, rank))
}

/// Cholesky of the columns `k0..k1`, carried down to the last row.
fn panel(a: &mut [f64], m: usize, k0: usize, k1: usize, diag: &[f64]) {
    for j in k0..k1 {
        let v = a[j * m + j];
        // a vanishing pivot (a part hanging by an edge) holds its dof
        let d = if v > diag[j] * 1e-11 && v.is_finite() { v.sqrt() } else { 1e100 };
        a[j * m + j] = d;
        let col: Vec<f64> = (j + 1..k1)
            .map(|i| {
                a[i * m + j] /= d;
                a[i * m + j]
            })
            .collect();
        let update = |(n, row): (usize, &mut [f64])| {
            let i = j + 1 + n;
            if i >= k1 {
                row[j] /= d;
            }
            let v = row[j];
            for (x, c) in row[j + 1..(i + 1).min(k1)].iter_mut().zip(&col) {
                *x -= v * c;
            }
        };
        let below = &mut a[(j + 1) * m..];
        if (m - j) * (k1 - k0) > 20_000 {
            below.par_chunks_mut(m).enumerate().for_each(update);
        } else {
            below.chunks_mut(m).enumerate().for_each(update);
        }
    }
}

/// Subtract what the columns `k0..k1` mean for everything to their right.
fn trail(a: &mut [f64], m: usize, k0: usize, k1: usize) {
    let (rest, width) = (m - k1, k1 - k0);
    if rest == 0 {
        return;
    }
    // the panel by columns, so every row update runs along contiguous memory
    let mut cols = vec![0.0; rest * width];
    for i in 0..rest {
        for t in 0..width {
            cols[t * rest + i] = a[(k1 + i) * m + k0 + t];
        }
    }
    let update = |(i, row): (usize, &mut [f64])| {
        let (done, tail) = row.split_at_mut(k1);
        let out = &mut tail[..=i];
        let v = &done[k0..k1];
        let mut t = 0;
        while t + 4 <= width {
            let [c0, c1, c2, c3]: [&[f64]; 4] = std::array::from_fn(|n| &cols[(t + n) * rest..][..=i]);
            let (v0, v1, v2, v3) = (v[t], v[t + 1], v[t + 2], v[t + 3]);
            for ((((x, c0), c1), c2), c3) in out.iter_mut().zip(c0).zip(c1).zip(c2).zip(c3) {
                *x -= v0 * c0 + v1 * c1 + v2 * c2 + v3 * c3;
            }
            t += 4;
        }
        while t < width {
            for (x, c) in out.iter_mut().zip(&cols[t * rest..][..=i]) {
                *x -= v[t] * c;
            }
            t += 1;
        }
    };
    if rest * rest * width > 200_000 {
        a[k1 * m..].par_chunks_mut(m).enumerate().for_each(update);
    } else {
        a[k1 * m..].chunks_mut(m).enumerate().for_each(update);
    }
}

/// Eliminate the first `p` columns of the lower triangle of the `m x m` matrix `a`; the rest
/// becomes the Schur complement.
fn eliminate(a: &mut [f64], m: usize, p: usize) {
    let diag: Vec<f64> = (0..p).map(|j| a[j * m + j]).collect();
    for k0 in (0..p).step_by(BLOCK) {
        let k1 = (k0 + BLOCK).min(p);
        panel(a, m, k0, k1, &diag);
        trail(a, m, k0, k1);
    }
}

/// Factor of one subtree: the Schur complement of its root, to be added into the parent.
fn front(tree: &[Super], at: usize, elems: &[Elem], rank: &[u32]) -> (Vec<(usize, Vec<f64>)>, Vec<f64>) {
    let s = &tree[at];
    let done: Vec<_> = s.children.par_iter().map(|&c| front(tree, c, elems, rank)).collect();
    let (p, m) = (s.own * 3, (s.own + s.bound.len()) * 3);
    let end = (s.first + s.own) as u32;
    let local = |r: u32| {
        if r < end { r as usize - s.first } else { s.own + s.bound.partition_point(|&b| b < r) }
    };
    let mut a = vec![0.0f64; m * m];
    for &e in &s.elems {
        let el = &elems[e as usize];
        let to: [Option<usize>; 8] = std::array::from_fn(|i| el.node[i].map(|n| local(rank[n as usize])));
        for (ni, li) in to.iter().enumerate().filter_map(|(i, l)| l.map(|l| (i, l))) {
            for (nj, lj) in to.iter().enumerate().filter_map(|(i, l)| l.map(|l| (i, l))) {
                for r in 0..3 {
                    for c in 0..3 {
                        let (row, col) = (3 * li + r, 3 * lj + c);
                        if col <= row {
                            a[row * m + col] += el.scale * el.k[(3 * ni + r) * 24 + 3 * nj + c];
                        }
                    }
                }
            }
        }
    }
    let mut factors = Vec::new();
    for (&c, (below, schur)) in s.children.iter().zip(done) {
        factors.extend(below);
        let to: Vec<usize> =
            tree[c].bound.iter().flat_map(|&r| (0..3).map(move |d| (r, d))).map(|(r, d)| 3 * local(r) + d).collect();
        let n = to.len();
        for i in 0..n {
            for j in 0..=i {
                a[to[i] * m + to[j]] += schur[i * n + j];
            }
        }
    }
    eliminate(&mut a, m, p);
    let rest = m - p;
    let mut schur = vec![0.0f64; rest * rest];
    for i in 0..rest {
        schur[i * rest..i * rest + i + 1].copy_from_slice(&a[(p + i) * m + p..][..=i]);
    }
    let mut l = Vec::with_capacity(m * p);
    for i in 0..m {
        l.extend_from_slice(&a[i * m..i * m + p]);
    }
    factors.push((at, l));
    (factors, schur)
}

impl Factor {
    /// `at` = grid indices of every free node; `elems` refer to them by position in `at`.
    pub fn new(at: &[[u32; 3]], elems: &[Elem]) -> Result<Factor, String> {
        let (tree, rank) = analyse(at, elems)?;
        let mut l = vec![Vec::new(); tree.len()];
        if let Some(root) = tree.len().checked_sub(1) {
            for (i, f) in front(&tree, root, elems, &rank).0 {
                l[i] = f;
            }
        }
        Ok(Factor { tree, l, rank })
    }

    /// Solve with the right-hand side `b` (three values per node, in the order of `at`).
    pub fn solve(&self, b: &[f64]) -> Vec<f64> {
        let mut x = vec![0.0; b.len()];
        for (n, &r) in self.rank.iter().enumerate() {
            x[3 * r as usize..][..3].copy_from_slice(&b[3 * n..3 * n + 3]);
        }
        // the dofs of a front: its own, then those further up
        let dofs = |s: &Super| {
            let own = s.first * 3..(s.first + s.own) * 3;
            own.chain(s.bound.iter().flat_map(|&r| (0..3).map(move |d| 3 * r as usize + d))).collect::<Vec<_>>()
        };
        for (s, l) in self.tree.iter().zip(&self.l) {
            let (at, p) = (dofs(s), s.own * 3);
            let mut y: Vec<f64> = at[..p].iter().map(|&d| x[d]).collect();
            for j in 0..p {
                let row = &l[j * p..j * p + j];
                y[j] = (y[j] - row.iter().zip(&y).map(|(a, b)| a * b).sum::<f64>()) / l[j * p + j];
            }
            for (i, &d) in at.iter().enumerate().skip(p) {
                x[d] -= l[i * p..(i + 1) * p].iter().zip(&y).map(|(a, b)| a * b).sum::<f64>();
            }
            for (&d, v) in at.iter().zip(y) {
                x[d] = v;
            }
        }
        for (s, l) in self.tree.iter().zip(&self.l).rev() {
            let (at, p) = (dofs(s), s.own * 3);
            let mut y: Vec<f64> = at[..p].iter().map(|&d| x[d]).collect();
            for (i, &d) in at.iter().enumerate().skip(p) {
                for (y, a) in y.iter_mut().zip(&l[i * p..(i + 1) * p]) {
                    *y -= a * x[d];
                }
            }
            for j in (0..p).rev() {
                y[j] /= l[j * p + j];
                let v = y[j];
                for (y, a) in y[..j].iter_mut().zip(&l[j * p..j * p + j]) {
                    *y -= a * v;
                }
            }
            for (&d, v) in at.iter().zip(y) {
                x[d] = v;
            }
        }
        let mut out = vec![0.0; b.len()];
        for (n, &r) in self.rank.iter().enumerate() {
            out[3 * n..3 * n + 3].copy_from_slice(&x[3 * r as usize..][..3]);
        }
        out
    }
}
