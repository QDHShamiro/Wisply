//! Exact cuts: `-` and `&` work on the meshes of the bodies, so a wall keeps the thickness that was
//! written, a flush cut goes all the way through and edges stay sharp at every size. Bodies without
//! an exact mesh (and smooth blends) go to the grid mesher in `sdf` instead.

use crate::exact;
use crate::math::{Aabb, V3, Xf, v3};
use crate::mesh::Raw;
use crate::scene::{Op, Part};
use boolmesh::prelude::{Manifold, OpType, compute_boolean};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// A hole gets at least this many sides: its rim is looked at from close by.
const HOLE_SEG: u32 = 16;

/// One copy of a body as a closed mesh in model space.
struct Leaf {
    op: Op,
    body: usize,
    /// how many cut lines come before it: adds of one run belong together
    run: usize,
    raw: Raw,
    bb: Aabb,
    vol: f64,
}

/// The bodies marked in `on` (adds that a cutter touches, and the cutters), cut in the order they
/// were written: per material one closed shell with the body it belongs to. `None` = a body has no
/// exact mesh or a check failed.
pub fn cut(part: &Part, on: &[bool], detail: f32, unit: f32) -> Option<Vec<(usize, Raw)>> {
    let mut leaves = leaves(part, on, detail, unit)?;
    let tol = snap(&mut leaves);
    // bodies of one material become one shell; the first one stands for all
    let mut groups: Vec<(String, usize)> = Vec::new();
    let key = |b: usize| {
        let m = part.bodies[b].mat.as_ref().unwrap_or(&part.mat);
        // a gradient runs along one body
        if m.fade.is_empty() { m.key() } else { format!("{}#{b}", m.key()) }
    };
    for l in leaves.iter().filter(|l| l.op == Op::Add) {
        let k = key(l.body);
        if !groups.iter().any(|g| g.0 == k) {
            groups.push((k, l.body));
        }
    }
    let mut out = Vec::new();
    for (k, first) in &groups {
        let own: Vec<bool> = leaves.iter().map(|l| l.op == Op::Add && key(l.body) == *k).collect();
        let raw = fold(&leaves, &own, tol)?;
        if !raw.tri.is_empty() {
            out.extend(colour_cuts(part, &leaves, *first, raw, tol));
        }
    }
    Some(out)
}

/// `- box ... mat=red`: the faces a cutter with its own material left behind get that material.
fn colour_cuts(part: &Part, leaves: &[Leaf], first: usize, mut raw: Raw, tol: f32) -> Vec<(usize, Raw)> {
    let tools: Vec<&Leaf> = leaves.iter().filter(|l| l.op == Op::Sub && part.bodies[l.body].mat.is_some()).collect();
    if tools.is_empty() {
        return vec![(first, raw)];
    }
    let near = 6.0 * tol;
    let plane = |p: [V3; 3]| {
        let n = (p[1] - p[0]).cross(p[2] - p[0]).norm();
        (n, n.dot(p[0]))
    };
    let faces: Vec<(usize, Vec<(V3, f32, [V3; 3])>)> = tools
        .iter()
        .map(|l| {
            let f = l.raw.tri.iter().map(|t| t.map(|i| l.raw.pos[i as usize]));
            (l.body, f.map(|p| (plane(p).0, plane(p).1, p)).collect())
        })
        .collect();
    let of = |t: &[u32; 3]| {
        let p = t.map(|i| raw.pos[i as usize]);
        let (n, mid) = (plane(p).0, (p[0] + p[1] + p[2]) / 3.0);
        // a cut face looks the other way than the cutter's
        let on = |(m, d, q): &(V3, f32, [V3; 3])| {
            n.dot(*m) < -0.999
                && p.iter().all(|p| (m.dot(*p) - d).abs() < near)
                && (0..3)
                    .all(|k| (q[(k + 1) % 3] - q[k]).cross(mid - q[k]).dot(*m) >= -near * (q[(k + 1) % 3] - q[k]).len())
        };
        let hit = |(l, (_, f)): &(&&Leaf, &(usize, Vec<_>))| {
            meet(&l.bb, &Aabb { min: mid, max: mid }, -near) && f.iter().any(on)
        };
        tools.iter().zip(&faces).rev().find(hit).map_or(first, |(l, _)| l.body)
    };
    let whose: Vec<usize> = raw.tri.iter().map(of).collect();
    let tri = std::mem::take(&mut raw.tri);
    let mut out: Vec<(usize, Raw)> = Vec::new();
    for (t, b) in tri.into_iter().zip(whose) {
        match out.iter_mut().find(|o| o.0 == b) {
            Some(o) => o.1.tri.push(t),
            None => out.push((b, Raw { pos: raw.pos.clone(), tri: vec![t] })),
        }
    }
    for o in &mut out {
        crate::pipeline::compact(&mut o.1);
    }
    out
}

fn leaves(part: &Part, on: &[bool], detail: f32, unit: f32) -> Option<Vec<Leaf>> {
    let segs = segments(part, on, detail, unit);
    let mut v: Vec<Leaf> = Vec::new();
    for (i, b) in part.bodies.iter().enumerate().filter(|(i, _)| on[*i]) {
        let shell = exact::body(b, b.round, b.bevel, segs[i].or(b.seg), detail, unit)?;
        let mid = shell.bounds().center();
        let half = shell.bounds().size() * 0.5;
        for c in &b.copies {
            let mut raw = shell.clone();
            if b.op == Op::Sub && !square(c) {
                // turned coordinates differ in the last digit: a hair more depth, or a flush cut leaves a film
                let hair = tolerance(b.prim.local_bounds().transform(c)) * 3.0;
                let k = [0, 1, 2].map(|a| {
                    let axis = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)][a];
                    1.0 + hair / (half.arr()[a] * c.dir(axis).len()).max(hair)
                });
                for p in raw.pos.iter_mut() {
                    *p = mid + (*p - mid).mul(V3::from(k));
                }
            }
            raw.transform(c);
            v.push(Leaf { op: b.op, body: i, run: 0, bb: raw.bounds(), vol: size(&raw)[0], raw });
        }
    }
    // the first body must add, like in the grid mesher
    let i = v.iter().position(|l| l.op == Op::Add)?;
    v[..=i].rotate_right(1);
    let mut run = 0;
    for l in v.iter_mut() {
        run += usize::from(l.op != Op::Add);
        l.run = run;
    }
    Some(v)
}

/// Turned by quarter turns only?
fn square(x: &Xf) -> bool {
    x.m.iter().all(|row| row.iter().filter(|c| c.abs() > 1e-6).count() <= 1)
}

/// What rounding may have moved a coordinate by (f32, a few steps).
fn tolerance(b: Aabb) -> f32 {
    (b.min.abs().max(b.max.abs()).max_elem() * 5e-7).max(2e-7)
}

/// Circle segments per body. Round bodies on one axis (a cup and its inside) share the finer count,
/// so that their flats lie parallel and a thin wall is equally thick all around.
fn segments(part: &Part, on: &[bool], detail: f32, unit: f32) -> Vec<Option<u32>> {
    let auto = |i: usize| {
        let b = &part.bodies[i];
        let r = exact::round_radius(&b.prim).filter(|_| on[i] && b.seg.is_none())?;
        let n = exact::auto_seg(r, detail, unit / b.scale_max());
        Some(if b.op == Op::Sub && detail >= 0.45 { n.max(HOLE_SEG) } else { n })
    };
    let n: Vec<Option<u32>> = (0..part.bodies.len()).map(auto).collect();
    let axis = |i: usize| part.bodies[i].copies.first().map(|c| (c.t, c.dir(v3(0.0, 1.0, 0.0)).norm()));
    (0..n.len())
        .map(|i| {
            let (own, (o, d)) = (n[i]?, axis(i)?);
            let same = |j: &usize| {
                axis(*j).is_some_and(|(p, e)| {
                    let near = 1e-3 * exact::round_radius(&part.bodies[*j].prim).unwrap_or(0.0);
                    d.cross(e).len() < 1e-4 && (p - o).cross(d).len() <= near.max(1e-6)
                })
            };
            Some((0..n.len()).filter(|j| n[*j].is_some()).filter(same).filter_map(|j| n[j]).fold(own, u32::max))
        })
        .collect()
}

/// Give coordinates that only differ by rounding the same value, so faces that were written flush
/// are flush. Returns the largest such difference.
fn snap(leaves: &mut [Leaf]) -> f32 {
    let all = leaves.iter().fold(Aabb::EMPTY, |a, l| a.union(&l.bb));
    let tol = tolerance(all);
    for axis in 0..3 {
        let get = |p: &V3| p.arr()[axis];
        let mut xs: Vec<f32> = leaves.iter().flat_map(|l| l.raw.pos.iter().map(get)).collect();
        xs.sort_unstable_by(f32::total_cmp);
        xs.dedup();
        let mut to = Vec::with_capacity(xs.len());
        let mut start = f32::MIN;
        for x in &xs {
            if *x - start > tol {
                start = *x;
            }
            to.push(start);
        }
        for p in leaves.iter_mut().flat_map(|l| l.raw.pos.iter_mut()) {
            let c = match axis {
                0 => &mut p.x,
                1 => &mut p.y,
                _ => &mut p.z,
            };
            *c = to[xs.partition_point(|x| *x < *c)];
        }
    }
    for l in leaves.iter_mut() {
        l.bb = l.raw.bounds();
    }
    tol
}

/// Do two boxes share more than a touch?
fn meet(a: &Aabb, b: &Aabb, gap: f32) -> bool {
    let (lo, hi) = (a.min.max(b.min), a.max.min(b.max));
    (hi - lo).min_elem() > gap
}

/// All steps for the adds marked `own`: runs of adds, holes and `&` in the order of the leaves.
fn fold(leaves: &[Leaf], own: &[bool], tol: f32) -> Option<Raw> {
    let mut s = Solid { m: None, vol: 0.0, tol };
    let mut i = 0;
    while i < leaves.len() {
        let op = leaves[i].op;
        let n = leaves[i..].iter().take_while(|l| l.op == op).count();
        let range = i..i + n;
        i += n;
        match op {
            Op::Add => {
                s.apply(Op::Add, range.clone().filter(|j| own[*j]).map(|j| &leaves[j]).collect())?;
                // where two materials overlap, the smaller body stays whole
                let given = |j: &usize| {
                    let f = &leaves[*j];
                    let mut over = (0..leaves.len()).filter(|i| own[*i] && meet(&leaves[*i].bb, &f.bb, 0.0));
                    !own[*j] && over.clone().any(|i| leaves[i].run <= f.run) && over.all(|i| leaves[i].vol > f.vol)
                };
                s.apply(Op::Sub, range.filter(given).map(|j| &leaves[j]).collect())?;
            }
            Op::Sub => s.apply(Op::Sub, range.map(|j| &leaves[j]).collect())?,
            // every `&` copy cuts on its own
            Op::Int => {
                for j in range {
                    s.apply(Op::Int, vec![&leaves[j]])?;
                }
            }
        }
    }
    s.finish()
}

/// The solid so far.
struct Solid {
    m: Option<Manifold>,
    vol: f64,
    tol: f32,
}

impl Solid {
    /// Unite with, or take off, all `with`. Bodies apart from each other go in one step.
    fn apply(&mut self, op: Op, with: Vec<&Leaf>) -> Option<()> {
        let mut steps: Vec<Vec<&Leaf>> = Vec::new();
        for l in with {
            match steps.iter_mut().find(|s| s.iter().all(|o| !meet(&l.bb, &o.bb, -4.0 * self.tol))) {
                Some(s) => s.push(l),
                None => steps.push(vec![l]),
            }
        }
        for step in steps {
            self.step(op, step)?;
        }
        Some(())
    }

    fn step(&mut self, op: Op, mut with: Vec<&Leaf>) -> Option<()> {
        let Some(m) = self.m.take() else {
            if op == Op::Add {
                let m = solid(&with)?;
                self.vol = volume(&m);
                self.m = Some(m);
            }
            return Some(());
        };
        if op == Op::Sub {
            let (lo, hi) = (m.bb.min, m.bb.max);
            let bb =
                Aabb { min: v3(lo.x as f32, lo.y as f32, lo.z as f32), max: v3(hi.x as f32, hi.y as f32, hi.z as f32) };
            with.retain(|l| meet(&l.bb, &bb, 4.0 * self.tol));
        }
        if with.is_empty() {
            self.m = Some(m);
            return Some(());
        }
        let tool = solid(&with)?;
        let (a, b) = (self.vol, volume(&tool));
        let kind = match op {
            Op::Add => OpType::Add,
            Op::Sub => OpType::Subtract,
            Op::Int => OpType::Intersect,
        };
        // the library checks its own steps with asserts; a broken input must not end the program
        let got = catch_unwind(AssertUnwindSafe(|| compute_boolean(&m, &tool, kind))).ok()?;
        let got = match got {
            Ok(g) => Some(g),
            // nothing left is an answer, too
            Err(e) if e.contains("empty") => None,
            Err(_) => return None,
        };
        self.vol = got.as_ref().map_or(0.0, volume);
        let (lo, hi) = match op {
            Op::Add => (a.max(b), a + b),
            Op::Sub => (a - b, a),
            Op::Int => (0.0, a.min(b)),
        };
        let slack = 1e-4 * (a + b);
        self.m = got;
        (lo - slack..=hi + slack).contains(&self.vol).then_some(())
    }

    fn finish(self) -> Option<Raw> {
        let Some(m) = self.m else { return Some(Raw::default()) };
        let mut raw = Raw {
            pos: m.ps.iter().map(|p| v3(p.x as f32, p.y as f32, p.z as f32)).collect(),
            tri: m.hs.as_chunks::<3>().0.iter().map(|h| [0, 1, 2].map(|k| h[k].tail as u32)).collect(),
        };
        let want = self.vol - drop_films(&mut raw, self.tol);
        raw.weld();
        if raw.tri.is_empty() {
            return Some(Raw::default());
        }
        (raw.is_closed() && (size(&raw)[0] - want).abs() <= 1e-3 * want.abs() + 1e-12).then_some(raw)
    }
}

/// Bodies that lie apart, as one input of the library.
fn solid(l: &[&Leaf]) -> Option<Manifold> {
    let pos: Vec<f64> = l.iter().flat_map(|l| l.raw.pos.iter().flat_map(|p| p.arr().map(f64::from))).collect();
    let mut idx = Vec::with_capacity(l.iter().map(|l| l.raw.tri.len() * 3).sum());
    let mut base = 0;
    for l in l {
        idx.extend(l.raw.tri.iter().flatten().map(|i| base + *i as usize));
        base += l.raw.pos.len();
    }
    catch_unwind(AssertUnwindSafe(|| Manifold::new(&pos, &idx))).ok()?.ok()
}

fn volume(m: &Manifold) -> f64 {
    let o = m.ps.first().copied().unwrap_or_default();
    let tri = |h: &[usize; 3]| {
        let [a, b, c] = h.map(|i| m.ps[i] - o);
        a.dot(b.cross(c))
    };
    m.hs.as_chunks::<3>().0.iter().map(|h| tri(&[h[0].tail, h[1].tail, h[2].tail])).sum::<f64>() / 6.0
}

/// Six-fold volume seen from `o`, and twice the area, of one triangle.
fn tri_size(raw: &Raw, t: &[u32; 3], o: V3) -> [f64; 2] {
    let [a, b, c] = t
        .map(|i| (raw.pos[i as usize].arr(), o.arr()))
        .map(|(p, o)| [0, 1, 2].map(|k| f64::from(p[k]) - f64::from(o[k])));
    let cross =
        |u: [f64; 3], v: [f64; 3]| [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let dot = |u: [f64; 3], v: [f64; 3]| u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
    let sub = |u: [f64; 3], v: [f64; 3]| [0, 1, 2].map(|k| u[k] - v[k]);
    let n = cross(sub(b, a), sub(c, a));
    [dot(a, cross(b, c)), dot(n, n).sqrt()]
}

/// Volume and area of a closed mesh.
fn size(raw: &Raw) -> [f64; 2] {
    let o = raw.pos.first().copied().unwrap_or(V3::ZERO);
    let s = raw.tri.iter().map(|t| tri_size(raw, t, o)).fold([0.0; 2], |a, b| [a[0] + b[0], a[1] + b[1]]);
    [s[0] / 6.0, s[1] / 2.0]
}

fn root(up: &mut [u32], mut i: u32) -> u32 {
    while up[i as usize] != i {
        up[i as usize] = up[up[i as usize] as usize];
        i = up[i as usize];
    }
    i
}

/// Take away loose pieces that are only as thick as the rounding; returns their volume.
fn drop_films(raw: &mut Raw, tol: f32) -> f64 {
    let mut up: Vec<u32> = (0..raw.pos.len() as u32).collect();
    for t in &raw.tri {
        let a = root(&mut up, t[0]);
        for k in [t[1], t[2]] {
            let b = root(&mut up, k);
            up[b as usize] = a;
        }
    }
    let piece: Vec<usize> = raw.tri.iter().map(|t| root(&mut up, t[0]) as usize).collect();
    let mut sum = vec![[0.0f64; 2]; raw.pos.len()];
    for (t, p) in raw.tri.iter().zip(&piece) {
        let [v, a] = tri_size(raw, t, raw.pos[*p]);
        sum[*p] = [sum[*p][0] + v / 6.0, sum[*p][1] + a / 2.0];
    }
    // a film of thickness d has the volume d * area / 2
    let film = |s: &[f64; 2]| s[0].abs() <= f64::from(tol) * 2.0 * s[1];
    let mut at = piece.iter();
    raw.tri.retain(|_| at.next().is_some_and(|p| !film(&sum[*p])));
    sum.iter().filter(|s| s[1] > 0.0 && film(s)).map(|s| s[0]).sum()
}
