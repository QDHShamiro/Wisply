//! Subdivision surface (Catmull-Clark), like Blender's Subdivision Surface modifier: a sharp
//! low-poly shell becomes a smooth limit surface (a box turns into a soft pillow, a stack of boxes
//! into a sculpted blob). Triangle pairs that form a flat quad are merged into that quad first, so a
//! box subdivides symmetrically instead of following its triangle diagonals.
use crate::math::V3;
use crate::mesh::Raw;
use std::collections::HashMap;

/// Quads (or triangles) after subdivision stop growing past this many.
const MAX_FACES: usize = 400_000;

pub fn catmull_clark(raw: &Raw, levels: u32) -> Raw {
    let mut r = raw.clone();
    r.weld();
    let mut faces = quads(&r);
    let mut pos = r.pos;
    for _ in 0..levels.min(4) {
        if faces.iter().map(Vec::len).sum::<usize>() > MAX_FACES {
            break;
        }
        (pos, faces) = step(&pos, &faces);
    }
    let mut tri = Vec::with_capacity(faces.len() * 2);
    for f in &faces {
        if f.len() == 4 {
            // split along the shorter diagonal
            let (a, b, c, d) = (f[0], f[1], f[2], f[3]);
            if (pos[a as usize] - pos[c as usize]).len() <= (pos[b as usize] - pos[d as usize]).len() {
                tri.extend([[a, b, c], [a, c, d]]);
            } else {
                tri.extend([[a, b, d], [b, c, d]]);
            }
        } else {
            for k in 1..f.len() - 1 {
                tri.push([f[0], f[k], f[k + 1]]);
            }
        }
    }
    Raw { pos, tri }
}

fn ekey(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

/// Merge each triangle with the neighbour across its longest edge when both are flat together and
/// that edge is the longest of both (the diagonal of a split rectangle).
fn quads(r: &Raw) -> Vec<Vec<u32>> {
    let p = |i: u32| r.pos[i as usize];
    let mut by_edge: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (i, t) in r.tri.iter().enumerate() {
        for k in 0..3 {
            by_edge.entry(ekey(t[k], t[(k + 1) % 3])).or_default().push(i);
        }
    }
    let normal = |t: &[u32; 3]| (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0])).norm();
    // index k of the longest edge (t[k], t[k+1])
    let longest = |t: &[u32; 3]| {
        let l = |k: usize| (p(t[(k + 1) % 3]) - p(t[k])).len();
        let k = (0..3).max_by(|&a, &b| l(a).total_cmp(&l(b))).unwrap_or(0);
        let others = (0..3).filter(|&j| j != k).map(l).fold(0.0f32, f32::max);
        (k, l(k) > others * 1.0001)
    };
    let mut used = vec![false; r.tri.len()];
    let mut out = Vec::with_capacity(r.tri.len());
    for (i, t) in r.tri.iter().enumerate() {
        if used[i] {
            continue;
        }
        let (k, clear) = longest(t);
        let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
        let mate = by_edge.get(&ekey(a, b)).filter(|v| v.len() == 2).map(|v| if v[0] == i { v[1] } else { v[0] });
        if let Some(j) = mate.filter(|&j| clear && !used[j]) {
            let u = &r.tri[j];
            let (ku, clear_u) = longest(u);
            let shared = ekey(u[ku], u[(ku + 1) % 3]) == ekey(a, b);
            if shared && clear_u && normal(t).dot(normal(u)) > 0.9995 {
                let w = u[(ku + 2) % 3];
                used[i] = true;
                used[j] = true;
                out.push(vec![a, w, b, c]);
                continue;
            }
        }
        used[i] = true;
        out.push(t.to_vec());
    }
    out
}

fn step(pos: &[V3], faces: &[Vec<u32>]) -> (Vec<V3>, Vec<Vec<u32>>) {
    let nv = pos.len();
    let mut eidx: HashMap<(u32, u32), usize> = HashMap::new();
    let mut edges: Vec<((u32, u32), Vec<usize>)> = Vec::new();
    for (fi, f) in faces.iter().enumerate() {
        for k in 0..f.len() {
            let e = ekey(f[k], f[(k + 1) % f.len()]);
            let id = *eidx.entry(e).or_insert_with(|| {
                edges.push((e, Vec::new()));
                edges.len() - 1
            });
            edges[id].1.push(fi);
        }
    }
    let fp: Vec<V3> =
        faces.iter().map(|f| f.iter().fold(V3::ZERO, |s, &v| s + pos[v as usize]) / f.len() as f32).collect();
    let ep: Vec<V3> = edges
        .iter()
        .map(|((a, b), fs)| {
            let mid = (pos[*a as usize] + pos[*b as usize]) * 0.5;
            if fs.len() == 2 { (mid * 2.0 + fp[fs[0]] + fp[fs[1]]) * 0.25 } else { mid }
        })
        .collect();
    // per vertex: sum of adjacent face points, sum of edge midpoints, counts, open edge
    let mut fsum = vec![(V3::ZERO, 0u32); nv];
    let mut esum = vec![(V3::ZERO, 0u32); nv];
    let mut open = vec![false; nv];
    for (fi, f) in faces.iter().enumerate() {
        for &v in f {
            fsum[v as usize].0 += fp[fi];
            fsum[v as usize].1 += 1;
        }
    }
    for ((a, b), fs) in &edges {
        let mid = (pos[*a as usize] + pos[*b as usize]) * 0.5;
        for v in [*a, *b] {
            esum[v as usize].0 += mid;
            esum[v as usize].1 += 1;
            if fs.len() != 2 {
                open[v as usize] = true;
            }
        }
    }
    let mut np: Vec<V3> = (0..nv)
        .map(|v| {
            let n = esum[v].1 as f32;
            if open[v] || n < 3.0 || fsum[v].1 == 0 {
                return pos[v];
            }
            let f = fsum[v].0 / fsum[v].1 as f32;
            let r = esum[v].0 / n;
            (f + r * 2.0 + pos[v] * (n - 3.0)) / n
        })
        .collect();
    np.extend(ep);
    np.extend(fp);
    let (e0, f0) = (nv, nv + edges.len());
    let mut nf = Vec::with_capacity(faces.iter().map(Vec::len).sum());
    for (fi, f) in faces.iter().enumerate() {
        let k = f.len();
        for i in 0..k {
            let next = (e0 + eidx[&ekey(f[i], f[(i + 1) % k])]) as u32;
            let prev = (e0 + eidx[&ekey(f[(i + k - 1) % k], f[i])]) as u32;
            nf.push(vec![f[i], next, (f0 + fi) as u32, prev]);
        }
    }
    (np, nf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v3;

    #[test]
    fn box_becomes_a_closed_symmetric_pillow() {
        let cube = crate::mesh::cube(v3(0.5, 0.5, 0.5));
        let tris0 = cube.tri.len();
        let s = catmull_clark(&cube, 3);
        assert!(s.is_closed(), "subdivided box must stay watertight");
        // 6 quads -> 6 * 4^3 quads -> twice as many triangles
        assert_eq!(s.tri.len(), 6 * 64 * 2, "from {tris0} triangles");
        let b = s.bounds();
        let ext = b.max - b.min;
        // shrinks inside the cage (approximating), same in every axis
        assert!(ext.x < 0.95 && ext.x > 0.6, "{ext:?}");
        assert!((ext.x - ext.y).abs() < 1e-4 && (ext.y - ext.z).abs() < 1e-4, "{ext:?}");
        assert!((b.max.x + b.min.x).abs() < 1e-4);
        // the corners round off: the far corner sits well inside the cube's corner
        let far = s.pos.iter().map(|p| p.len()).fold(0.0f32, f32::max);
        assert!(far < 0.75, "corner {far}");
        assert!(s.volume() > 0.3 && s.volume() < 1.0, "{}", s.volume());
    }

    #[test]
    fn subd_modifier_in_a_scene() {
        let src = "part a\n  box 1 subd 2\n  cyl 0.2 0.5 subd=1 at 1 0 0\n  box 0.3 at -1 0 0\n";
        let r = crate::lang::parse("t.forge", src, &|_| Err(std::io::Error::other("no")), false);
        assert!(r.diags.iter().all(|d| !d.is_error()), "{:?}", r.diags.iter().map(|d| &d.msg).collect::<Vec<_>>());
        let part = &r.scene.parts[0];
        assert_eq!(part.bodies.iter().map(|b| b.subd).collect::<Vec<_>>(), [2, 1, 0]);
        let (groups, _) = crate::pipeline::mesh_part_groups(part, 1.0);
        let body = |i: usize| &groups.iter().find(|g| g.0 == i).expect("meshed").1;
        // the box: 6 quads -> 96 quads -> 192 triangles, closed, corners rounded inside the cage
        assert_eq!(body(0).tri.len(), 192);
        assert!(body(0).is_closed() && body(1).is_closed());
        let e = body(0).bounds();
        assert!(e.max.x < 0.5 && e.max.x > 0.35, "{e:?}");
        // the plain box keeps its sharp corners (micro bevel aside)
        assert!(body(2).bounds().max.x > -0.86);
    }
}
