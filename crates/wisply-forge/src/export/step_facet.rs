//! Triangle meshes as solids of flat faces: coplanar neighbours merge into one face, straight
//! runs of edges into one edge, inner surfaces become cavities.

use super::step::{Curve, Edge, Face, P, Solid, Surf, add, cross, dot, mul, norm, point_mm, sub};
use crate::mesh::Raw;
use std::collections::HashMap;

/// How far a corner may lie off its flat face or straight edge (mm); below the file's accuracy.
const FLAT: f64 = 5e-4;
/// A closed surface around less than this (mm3) is a meshing crumb.
const DUST: f64 = 1e-2;

type Tri = ([usize; 3], usize);
/// Per triangle side: the triangle and side that run the other way.
type Twins = Vec<[Option<(usize, usize)>; 3]>;

/// Solids of triangle meshes with a material each (model space, metres). `weld`: corners at the
/// same place are one corner (needed when a surface was split by material or shading).
pub fn solids(raws: &[(usize, Raw)], weld: bool) -> Vec<Solid> {
    let mut pos: Vec<P> = Vec::new();
    let mut tri: Vec<Tri> = Vec::new();
    let mut seen: HashMap<[i64; 3], usize> = HashMap::new();
    for (mat, r) in raws {
        let ids: Vec<usize> = r
            .pos
            .iter()
            .map(|p| {
                let q = point_mm(*p);
                let mut new = || {
                    pos.push(q);
                    pos.len() - 1
                };
                if weld { *seen.entry(q.map(|x| (x * 1e4).round() as i64)).or_insert_with(new) } else { new() }
            })
            .collect();
        for t in &r.tri {
            let t = t.map(|v| ids[v as usize]);
            let n = cross(sub(pos[t[1]], pos[t[0]]), sub(pos[t[2]], pos[t[0]]));
            if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] && dot(n, n) > 0.0 {
                tri.push((t, *mat));
            }
        }
    }
    split_fans(&mut pos, &mut tri);
    let mut out: Vec<Solid> = Vec::new();
    let mut voids: Vec<Solid> = Vec::new();
    for c in components(&pos, &tri) {
        let t: Vec<Tri> = c.iter().map(|i| tri[*i]).collect();
        let (s, vol) = (component(&pos, &t), volume(&pos, &t));
        match s.closed {
            true if vol.abs() < DUST => {}
            true if vol < 0.0 => voids.push(s),
            _ => out.push(s),
        }
    }
    for v in voids {
        let (lo, hi) = bounds(&v);
        let size = |s: &Solid| {
            let (a, b) = bounds(s);
            dot(sub(b, a), sub(b, a))
        };
        let holds = |s: &&mut Solid| {
            let (a, b) = bounds(s);
            s.closed && (0..3).all(|k| a[k] <= lo[k] && b[k] >= hi[k])
        };
        match out.iter_mut().filter(holds).min_by(|a, b| size(a).total_cmp(&size(b))) {
            Some(s) => {
                let (nv, ne) = (s.verts.len(), s.edges.len());
                s.verts.extend(v.verts);
                s.edges.extend(v.edges.into_iter().map(|e| Edge { a: e.a + nv, b: e.b + nv, ..e }));
                for mut sh in v.shells {
                    for l in sh.iter_mut().flat_map(|f| f.loops.iter_mut()).flatten() {
                        l.0 += ne;
                    }
                    s.shells.push(sh);
                }
            }
            // an inside-out body on its own: keep the surface
            None => out.push(Solid { closed: false, ..v }),
        }
    }
    out
}

fn bounds(s: &Solid) -> (P, P) {
    s.verts.iter().fold(([f64::MAX; 3], [f64::MIN; 3]), |(a, b), p| {
        ([0, 1, 2].map(|k| a[k].min(p[k])), [0, 1, 2].map(|k| b[k].max(p[k])))
    })
}

fn volume(pos: &[P], t: &[Tri]) -> f64 {
    t.iter().map(|(t, _)| dot(pos[t[0]], cross(pos[t[1]], pos[t[2]]))).sum::<f64>() / 6.0
}

/// Triangles joined by their edges, in the order of their first one.
fn components(pos: &[P], tri: &[Tri]) -> Vec<Vec<usize>> {
    let twin = twins(pos, tri);
    let mut comp = vec![usize::MAX; tri.len()];
    let mut out: Vec<Vec<usize>> = Vec::new();
    for s in 0..tri.len() {
        if comp[s] != usize::MAX {
            continue;
        }
        let id = out.len();
        comp[s] = id;
        let mut list = vec![s];
        let mut k = 0;
        while k < list.len() {
            for n in twin[list[k]].into_iter().flatten() {
                if comp[n.0] == usize::MAX {
                    comp[n.0] = id;
                    list.push(n.0);
                }
            }
            k += 1;
        }
        list.sort_unstable();
        out.push(list);
    }
    out
}

/// Where more than two triangles meet at an edge (bodies touching there), a triangle belongs to
/// the one across the material.
fn twins(pos: &[P], tri: &[Tri]) -> Twins {
    let mut map: HashMap<(usize, usize), Vec<(usize, usize)>> = HashMap::with_capacity(tri.len() * 3);
    for (i, (t, _)) in tri.iter().enumerate() {
        for k in 0..3 {
            map.entry((t[k], t[(k + 1) % 3])).or_default().push((i, k));
        }
    }
    let mut out: Twins = vec![[None; 3]; tri.len()];
    let mut join = |p: (usize, usize), q: (usize, usize)| {
        out[p.0][p.1] = Some(q);
        out[q.0][q.1] = Some(p);
    };
    for (i, (t, _)) in tri.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let (Some(back), there) = (map.get(&(b, a)), &map[&(a, b)]) else { continue };
            if there[0] != (i, k) || a > b || there.len() != back.len() {
                continue;
            }
            if there.len() == 1 {
                join(there[0], back[0]);
                continue;
            }
            let d = norm(sub(pos[b], pos[a]));
            let far = |s: &(usize, usize)| {
                let w = sub(pos[tri[s.0].0[(s.1 + 2) % 3]], pos[a]);
                norm(sub(w, mul(d, dot(w, d))))
            };
            let mut left = back.clone();
            for s in there {
                // the material lies clockwise about a -> b, seen from b
                let x = far(s);
                let y = cross(d, x);
                let turn = |q: &(usize, usize)| {
                    let w = far(q);
                    (-dot(w, y).atan2(dot(w, x))).rem_euclid(std::f64::consts::TAU)
                };
                let Some(n) = (0..left.len()).min_by(|p, q| turn(&left[*p]).total_cmp(&turn(&left[*q]))) else { break };
                join(*s, left.remove(n));
            }
        }
    }
    out
}

/// Give every fan of triangles around a corner its own corner, so that each edge has two sides.
fn split_fans(pos: &mut Vec<P>, tri: &mut [Tri]) {
    let twin = twins(pos, tri);
    let mut fan = vec![[usize::MAX; 3]; tri.len()];
    let mut taken = vec![false; pos.len()];
    for i in 0..tri.len() {
        for k in 0..3 {
            if fan[i][k] != usize::MAX {
                continue;
            }
            let v = tri[i].0[k];
            let id = if std::mem::replace(&mut taken[v], true) {
                pos.push(pos[v]);
                taken.push(true);
                pos.len() - 1
            } else {
                v
            };
            // both ways around the corner
            for back in [false, true] {
                let (mut t, mut c) = (i, k);
                loop {
                    fan[t][c] = id;
                    let side = if back { c } else { (c + 2) % 3 };
                    let Some((n, s)) = twin[t][side] else { break };
                    (t, c) = (n, if back { (s + 1) % 3 } else { s });
                    if fan[t][c] == id {
                        break;
                    }
                }
            }
        }
    }
    for (t, f) in tri.iter_mut().zip(fan) {
        t.0 = f;
    }
}

/// Group neighbouring triangles that lie in one plane; `split` triangles stay alone.
fn planes(pos: &[P], tri: &[Tri], twin: &Twins, split: &[bool]) -> Vec<usize> {
    let area: Vec<P> = tri.iter().map(|(t, _)| cross(sub(pos[t[1]], pos[t[0]]), sub(pos[t[2]], pos[t[0]]))).collect();
    let mut order: Vec<usize> = (0..tri.len()).collect();
    order.sort_by(|a, b| dot(area[*b], area[*b]).total_cmp(&dot(area[*a], area[*a])).then(a.cmp(b)));
    let mut group = vec![usize::MAX; tri.len()];
    let mut n = 0;
    for s in order {
        if group[s] != usize::MAX {
            continue;
        }
        group[s] = n;
        let (o, nn) = (pos[tri[s].0[0]], norm(area[s]));
        let mut stack = if split[s] { Vec::new() } else { vec![s] };
        while let Some(i) = stack.pop() {
            for (j, _) in twin[i].into_iter().flatten() {
                let ok = group[j] == usize::MAX
                    && !split[j]
                    && tri[j].1 == tri[s].1
                    && dot(norm(area[j]), nn) > 0.9
                    && tri[j].0.iter().all(|v| dot(sub(pos[*v], o), nn).abs() < FLAT);
                if ok {
                    group[j] = n;
                    stack.push(j);
                }
            }
        }
        n += 1;
    }
    group
}

fn component(pos: &[P], tri: &[Tri]) -> Solid {
    let twin = twins(pos, tri);
    let closed = twin.iter().flatten().all(Option::is_some);
    let mut split = vec![false; tri.len()];
    loop {
        match faces(pos, tri, &twin, &split, closed) {
            Ok(s) => return s,
            Err(bad) => {
                // a merged face came out broken: keep its triangles
                let before = split.iter().filter(|s| **s).count();
                bad.iter().for_each(|t| split[*t] = true);
                if split.iter().filter(|s| **s).count() == before {
                    split.iter_mut().for_each(|s| *s = true);
                }
            }
        }
    }
}

/// Merged faces, or the triangles of groups that do not make a clean face.
fn faces(pos: &[P], tri: &[Tri], twin: &Twins, split: &[bool], closed: bool) -> Result<Solid, Vec<usize>> {
    let group = planes(pos, tri, twin, split);
    let n = group.iter().max().map_or(0, |m| m + 1);
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, g) in group.iter().enumerate() {
        members[*g].push(i);
    }
    let border = |i: usize, k: usize| twin[i][k].is_none_or(|(j, _)| group[j] != group[i]);
    // boundary loops as triangle sides, walking around each corner inside the group
    let mut loops: Vec<Vec<Vec<(usize, usize)>>> = vec![Vec::new(); n];
    let mut used = vec![[false; 3]; tri.len()];
    for (g, m) in members.iter().enumerate() {
        for &i in m {
            for k in 0..3 {
                if used[i][k] || !border(i, k) {
                    continue;
                }
                let mut l = Vec::new();
                let (mut t, mut s) = (i, k);
                while !used[t][s] {
                    used[t][s] = true;
                    l.push((t, s));
                    s = (s + 1) % 3;
                    while !border(t, s) {
                        let Some((a, b)) = twin[t][s] else { break };
                        (t, s) = (a, (b + 1) % 3);
                    }
                }
                loops[g].push(l);
            }
        }
    }
    let from = |(t, s): (usize, usize)| tri[t].0[s];
    // corners where only two border edges meet in a straight line can go
    let mut deg: HashMap<usize, Vec<usize>> = HashMap::new();
    for l in loops.iter().flatten() {
        for (i, e) in l.iter().enumerate() {
            let (a, b) = (from(*e), from(l[(i + 1) % l.len()]));
            for (v, w) in [(a, b), (b, a)] {
                let list = deg.entry(v).or_default();
                if !list.contains(&w) {
                    list.push(w);
                }
            }
        }
    }
    let straight = |v: usize| {
        let d = &deg[&v];
        d.len() == 2 && dot(norm(sub(pos[v], pos[d[0]])), norm(sub(pos[d[1]], pos[v]))) > 0.99999
    };
    let mut keep: HashMap<usize, bool> = deg.keys().map(|v| (*v, !straight(*v))).collect();
    for l in loops.iter().flatten() {
        thin_out(pos, &l.iter().map(|e| from(*e)).collect::<Vec<_>>(), &mut keep);
    }
    // every loop needs three corners
    loop {
        let mut again = false;
        for l in loops.iter().flatten() {
            if l.iter().filter(|e| keep[&from(**e)]).count() < 3 {
                for e in l {
                    if !std::mem::replace(keep.get_mut(&from(*e)).unwrap_or(&mut true), true) {
                        again = true;
                    }
                }
            }
        }
        if !again {
            break;
        }
    }
    let mut out = Solid { closed, ..Default::default() };
    let mut vid: HashMap<usize, usize> = HashMap::new();
    let mut eid: HashMap<(usize, usize), usize> = HashMap::new();
    let mut shell = Vec::with_capacity(n);
    let mut bad = Vec::new();
    let mut paint: HashMap<usize, usize> = HashMap::new();
    for (g, m) in members.iter().enumerate() {
        let mat = tri[m[0]].1;
        *paint.entry(mat).or_default() += m.len();
        let nn = norm(m.iter().fold([0.0; 3], |a, i| {
            let t = tri[*i].0;
            add(a, cross(sub(pos[t[1]], pos[t[0]]), sub(pos[t[2]], pos[t[0]])))
        }));
        let mut rings: Vec<(f64, Vec<(usize, bool)>, usize)> = Vec::new();
        let mut centre = ([0.0; 3], 0.0);
        for l in &loops[g] {
            let k = l.len();
            let v: Vec<usize> = l.iter().map(|e| from(*e)).collect();
            let kept: Vec<usize> = (0..k).filter(|i| keep[&v[*i]]).collect();
            let o = pos[v[0]];
            let a = kept
                .iter()
                .enumerate()
                .map(|(x, i)| cross(sub(pos[v[*i]], o), sub(pos[v[kept[(x + 1) % kept.len()]]], o)))
                .fold([0.0; 3], add);
            let mut ring = Vec::new();
            for (x, &i) in kept.iter().enumerate() {
                let j = kept[(x + 1) % kept.len()];
                let mut vert = |v: usize| {
                    *vid.entry(v).or_insert_with(|| {
                        out.verts.push(pos[v]);
                        out.verts.len() - 1
                    })
                };
                let (a, b) = (vert(v[i]), vert(v[j]));
                centre = (add(centre.0, pos[v[i]]), centre.1 + 1.0);
                // an edge is known by its first step from either end
                let (there, back) = ((v[i], v[(i + 1) % k]), (v[j], v[(j + k - 1) % k]));
                let shared = closed || twin[l[i].0][l[i].1].is_some();
                match eid.get(&back).filter(|_| shared) {
                    Some(e) => ring.push((*e, false)),
                    None => {
                        out.edges.push(Edge { a, b, curve: Curve::Line });
                        eid.insert(there, out.edges.len() - 1);
                        ring.push((out.edges.len() - 1, true));
                    }
                }
            }
            rings.push((dot(a, nn), ring, kept.len()));
        }
        rings.sort_by(|a, b| b.0.total_cmp(&a.0));
        let clean = rings.len() == 1 || (rings[0].0 > 0.0 && rings[1..].iter().all(|r| r.0 < 0.0));
        if m.len() > 1 && !(clean && rings[0].0 > 0.0) {
            bad.extend(m.iter().copied());
        }
        let o = mul(centre.0, 1.0 / centre.1);
        let far = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
            .into_iter()
            .min_by(|a, b| dot(*a, nn).abs().total_cmp(&dot(*b, nn).abs()))
            .unwrap_or([1.0, 0.0, 0.0]);
        let x = norm(sub(far, mul(nn, dot(far, nn))));
        let loops = rings.into_iter().map(|r| r.1).collect();
        shell.push(Face { surf: Surf::Plane { o, n: nn, x }, same: true, loops, mat });
    }
    if !bad.is_empty() {
        return Err(bad);
    }
    out.mat = paint.into_iter().max_by_key(|(m, n)| (*n, std::cmp::Reverse(*m))).map_or(0, |x| x.0);
    out.shells.push(shell);
    Ok(out)
}

/// Bring back corners of nearly straight runs that would lie off the new edge.
fn thin_out(pos: &[P], v: &[usize], keep: &mut HashMap<usize, bool>) {
    let n = v.len();
    let hard: Vec<usize> = (0..n).filter(|i| keep[&v[*i]]).collect();
    for (x, &i) in hard.iter().enumerate() {
        let j = if x + 1 < hard.len() { hard[x + 1] } else { hard[0] + n };
        let mut todo = vec![(i, j)];
        while let Some((i, j)) = todo.pop() {
            let (a, b) = (pos[v[i % n]], pos[v[j % n]]);
            let d = norm(sub(b, a));
            let off = |k: usize| {
                let w = sub(pos[v[k % n]], a);
                let e = sub(w, mul(d, dot(w, d)));
                dot(e, e).sqrt()
            };
            let worst = (i + 1..j).map(|k| (off(k), k)).max_by(|p, q| p.0.total_cmp(&q.0).then(q.1.cmp(&p.1)));
            if let Some((e, k)) = worst
                && e > FLAT
            {
                keep.insert(v[k % n], true);
                todo.extend([(i, k), (k, j)]);
            }
        }
    }
}
