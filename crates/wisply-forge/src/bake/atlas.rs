//! Lightmap atlas: faces grouped into non-overlapping charts by their main axis, shelf-packed.

use crate::math::V3;
use crate::mesh::Mesh;
use std::collections::HashMap;

/// Projection of a point for the six chart directions (+X -X +Y -Y +Z -Z), seen from outside.
pub(super) fn proj(label: u8, p: V3) -> [f32; 2] {
    match label {
        0 => [-p.z, p.y],
        1 => [p.z, p.y],
        2 => [p.x, -p.z],
        3 => [p.x, p.z],
        4 => [p.x, p.y],
        _ => [-p.x, p.y],
    }
}

fn label_of(n: V3) -> u8 {
    let a = n.abs();
    let (axis, v) = if a.x >= a.y && a.x >= a.z {
        (0, n.x)
    } else if a.y >= a.z {
        (1, n.y)
    } else {
        (2, n.z)
    };
    axis * 2 + u8::from(v < 0.0)
}

pub(super) fn cross2(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// True when the interiors of two 2D triangles overlap (touching edges or corners do not count).
fn tris_overlap(a: &[[f32; 2]; 3], b: &[[f32; 2]; 3], eps: f32) -> bool {
    for t in [a, b] {
        for k in 0..3 {
            let (p, q) = (t[k], t[(k + 1) % 3]);
            let ax = [q[1] - p[1], p[0] - q[0]];
            let pr = |s: &[[f32; 2]; 3]| {
                s.iter()
                    .map(|v| v[0] * ax[0] + v[1] * ax[1])
                    .fold((f32::MAX, f32::MIN), |m, x| (m.0.min(x), m.1.max(x)))
            };
            let (x, y) = (pr(a), pr(b));
            let l = (ax[0] * ax[0] + ax[1] * ax[1]).sqrt() * eps;
            if x.1 <= y.0 + l || y.1 <= x.0 + l {
                return false;
            }
        }
    }
    true
}

/// Charts of one mesh: (direction label, triangles). Neighbours with the same main direction
/// grow one chart as long as their projection stays free of overlaps.
pub(super) fn charts(m: &Mesh) -> Vec<(u8, Vec<u32>)> {
    charts_cut(m, false)
}

/// [`charts`]; with `even` for a smooth organic skin: directions follow the normals averaged over
/// the neighbours (no confetti of one-triangle charts) and no chart grows longer than a seventh of
/// the model, so one long flank does not set the texel size of the whole atlas.
pub(super) fn charts_cut(m: &Mesh, even: bool) -> Vec<(u8, Vec<u32>)> {
    let nt = m.idx.len() / 3;
    let tri = |t: usize| [m.idx[t * 3] as usize, m.idx[t * 3 + 1] as usize, m.idx[t * 3 + 2] as usize];
    let mut weld: HashMap<[i32; 3], u32> = HashMap::new();
    let wid: Vec<u32> = m
        .pos
        .iter()
        .map(|p| {
            let k = [(p.x * 1e5).round() as i32, (p.y * 1e5).round() as i32, (p.z * 1e5).round() as i32];
            let n = weld.len() as u32;
            *weld.entry(k).or_insert(n)
        })
        .collect();
    let mut edges: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    let (mut labels, mut h) = (Vec::with_capacity(nt), 0.0f32);
    for t in 0..nt {
        let [a, b, c] = tri(t);
        labels.push(label_of((m.pos[b] - m.pos[a]).cross(m.pos[c] - m.pos[a])));
        h += (m.pos[b] - m.pos[a]).len();
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let (u, v) = (wid[u], wid[v]);
            edges.entry((u.min(v), u.max(v))).or_default().push(t as u32);
        }
    }
    let cell = (h / nt.max(1) as f32).max(1e-4);
    let mut limit = f32::INFINITY;
    if even {
        smooth_labels(m, &wid, &edges, &mut labels);
        let (mut lo, mut hi) = (V3::splat(f32::MAX), V3::splat(f32::MIN));
        for p in &m.pos {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
        limit = ((hi - lo).max_elem() / 7.0).max(4.0 * cell);
    }
    let mut done = vec![false; nt];
    let mut seen = vec![u32::MAX; nt];
    let mut out = Vec::new();
    for seed in 0..nt {
        if done[seed] {
            continue;
        }
        let ci = out.len() as u32;
        let lab = labels[seed];
        let mut grid: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        let mut list = Vec::new();
        let mut queue = std::collections::VecDeque::from([seed as u32]);
        seen[seed] = ci;
        let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
        while let Some(t) = queue.pop_front() {
            let t = t as usize;
            let vs = tri(t);
            let p2 = vs.map(|v| proj(lab, m.pos[v]));
            let lo = [p2[0][0].min(p2[1][0]).min(p2[2][0]), p2[0][1].min(p2[1][1]).min(p2[2][1])];
            let hi = [p2[0][0].max(p2[1][0]).max(p2[2][0]), p2[0][1].max(p2[1][1]).max(p2[2][1])];
            let (c0, c1) = (
                ((lo[0] / cell).floor() as i32, (lo[1] / cell).floor() as i32),
                ((hi[0] / cell).floor() as i32, (hi[1] / cell).floor() as i32),
            );
            if (c1.0 - c0.0) as i64 * (c1.1 - c0.1) as i64 > 4096 {
                // far bigger than its neighbours (not in the grid): a chart of its own
                if list.is_empty() {
                    done[t] = true;
                    list.push(t as u32);
                    break;
                }
                continue;
            }
            let degenerate = cross2(p2[0], p2[1], p2[2]).abs() < 1e-12;
            let hit = !degenerate
                && (c0.0..=c1.0).any(|x| {
                    (c0.1..=c1.1).any(|y| {
                        grid.get(&(x, y)).is_some_and(|ts| {
                            ts.iter().any(|&o| {
                                let q = tri(o as usize).map(|v| proj(lab, m.pos[v]));
                                tris_overlap(&p2, &q, 1e-5 * cell)
                            })
                        })
                    })
                });
            if hit {
                continue;
            }
            let (low2, high2) = ([low[0].min(lo[0]), low[1].min(lo[1])], [high[0].max(hi[0]), high[1].max(hi[1])]);
            if !list.is_empty() && (high2[0] - low2[0]).max(high2[1] - low2[1]) > limit {
                continue;
            }
            (low, high) = (low2, high2);
            done[t] = true;
            list.push(t as u32);
            for x in c0.0..=c1.0 {
                for y in c0.1..=c1.1 {
                    grid.entry((x, y)).or_default().push(t as u32);
                }
            }
            for (u, v) in [(vs[0], vs[1]), (vs[1], vs[2]), (vs[2], vs[0])] {
                let (u, v) = (wid[u], wid[v]);
                for &o in &edges[&(u.min(v), u.max(v))] {
                    let o = o as usize;
                    if !done[o] && seen[o] != ci && labels[o] == lab {
                        seen[o] = ci;
                        queue.push_back(o as u32);
                    }
                }
            }
        }
        out.push((lab, list));
    }
    out
}

/// Relabel every triangle by the normal averaged over its surroundings, unless that direction
/// would see the triangle nearly edge-on.
fn smooth_labels(m: &Mesh, wid: &[u32], edges: &HashMap<(u32, u32), Vec<u32>>, labels: &mut [u8]) {
    let nt = labels.len();
    let face: Vec<V3> = (0..nt)
        .map(|t| {
            let [a, b, c] = [0, 1, 2].map(|k| m.pos[m.idx[t * 3 + k] as usize]);
            (b - a).cross(c - a)
        })
        .collect();
    let mut avg = face.clone();
    for _ in 0..6 {
        let was = avg.clone();
        for t in 0..nt {
            for k in 0..3 {
                let (u, v) = (wid[m.idx[t * 3 + k] as usize], wid[m.idx[t * 3 + (k + 1) % 3] as usize]);
                for &o in &edges[&(u.min(v), u.max(v))] {
                    if o as usize != t {
                        avg[t] += was[o as usize];
                    }
                }
            }
        }
    }
    for t in 0..nt {
        let lab = label_of(avg[t]);
        let n = face[t];
        let axis = [n.x, -n.x, n.y, -n.y, n.z, -n.z][lab as usize];
        if axis > 0.3 * n.len() {
            labels[t] = lab;
        }
    }
}

/// Shelf-pack rectangles (`w`×`h` texels each, padding included) into `res`×`res`.
fn shelf(sizes: &[[usize; 2]], order: &[usize], res: usize) -> Option<Vec<[usize; 2]>> {
    let mut at = vec![[0usize; 2]; sizes.len()];
    let (mut x, mut y, mut row) = (0, 0, 0);
    for &i in order {
        let [w, h] = sizes[i];
        if w > res {
            return None;
        }
        if x + w > res {
            y += row;
            x = 0;
            row = 0;
        }
        if y + h > res {
            return None;
        }
        at[i] = [x, y];
        x += w;
        row = row.max(h);
    }
    Some(at)
}

/// Texels per metre and the place of every chart (`ext` = chart size in metres).
/// `pad`: empty texels around every chart.
pub(super) fn pack(ext: &[[f32; 2]], res: usize, pad: usize) -> Option<(f32, Vec<[usize; 2]>)> {
    let mut order: Vec<usize> = (0..ext.len()).collect();
    order.sort_by(|&a, &b| ext[b][1].total_cmp(&ext[a][1]).then(a.cmp(&b)));
    let sizes = |s: f32| -> Vec<[usize; 2]> {
        ext.iter()
            .map(|e| [(e[0] * s).ceil() as usize + 1 + 2 * pad, (e[1] * s).ceil() as usize + 1 + 2 * pad])
            .collect()
    };
    let area: f32 = ext.iter().map(|e| e[0] * e[1]).sum();
    let mut s = (0.5 * (res * res) as f32 / area.max(1e-12)).sqrt().min(1e7);
    let mut best = None;
    for _ in 0..200 {
        match shelf(&sizes(s), &order, res) {
            Some(at) => {
                best = Some((s, at));
                s *= 1.03;
            }
            None if best.is_some() => break,
            None => {
                s *= 0.9;
                if s < 1e-6 {
                    break;
                }
            }
        }
    }
    best
}
