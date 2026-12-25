//! 2D booleans for `ext` and `lathe` outlines.
//! Items that do not interact keep their exact polygons; anything else (holes that cross the
//! outline, overlapping adds, `&`, profiles left of the lathe axis) is traced from the outline
//! distance with 2D dual contouring, so corners stay sharp.

use crate::exact::{point_in_poly, seg_cross};
use crate::math::FastMap;
use crate::scene::{Item2, Op, Shape2, signed_area};
use crate::sdf::Region;

type P2 = [f32; 2];

fn bbox(p: &[P2]) -> (P2, P2) {
    let mut mn = [f32::MAX; 2];
    let mut mx = [f32::MIN; 2];
    for q in p {
        for k in 0..2 {
            mn[k] = mn[k].min(q[k]);
            mx[k] = mx[k].max(q[k]);
        }
    }
    (mn, mx)
}

fn apart(a: &(P2, P2), b: &(P2, P2)) -> bool {
    a.1[0] < b.0[0] || b.1[0] < a.0[0] || a.1[1] < b.0[1] || b.1[1] < a.0[1]
}

fn crosses(a: &[P2], b: &[P2]) -> bool {
    for i in 0..a.len() {
        let (p1, p2) = (a[i], a[(i + 1) % a.len()]);
        for j in 0..b.len() {
            if seg_cross(p1, p2, b[j], b[(j + 1) % b.len()]) {
                return true;
            }
        }
    }
    false
}

/// Where an outline runs across itself.
pub(crate) fn tangle(p: &[P2]) -> Option<P2> {
    let n = p.len();
    let side = |i: usize| (p[i], p[(i + 1) % n]);
    for i in 0..n {
        let (a, b) = side(i);
        let (lo, hi) = (a[1].min(b[1]), a[1].max(b[1]));
        for j in i + 2..n {
            let (c, d) = side(j);
            if c[1].max(d[1]) < lo || c[1].min(d[1]) > hi || (i == 0 && j == n - 1) || !seg_cross(a, b, c, d) {
                continue;
            }
            let (r, s) = ([b[0] - a[0], b[1] - a[1]], [d[0] - c[0], d[1] - c[1]]);
            let t = ((c[0] - a[0]) * s[1] - (c[1] - a[1]) * s[0]) / (r[0] * s[1] - r[1] * s[0]);
            return Some([a[0] + r[0] * t, a[1] + r[1] * t]);
        }
    }
    None
}

/// The plain polygons are exact: adds apart, every hole strictly inside one add, holes apart,
/// no `&`, no add after a hole. With `lathe` also nothing left of the axis.
pub fn simple(shape: &Shape2, seg: usize, lathe: bool) -> bool {
    let mut adds: Vec<Vec<P2>> = vec![];
    let mut subs: Vec<Vec<P2>> = vec![];
    for it in &shape.items {
        let p = it.polygon(seg);
        if matches!(it.item, Item2::Poly(_)) && tangle(&p).is_some() {
            return false;
        }
        match it.op {
            Op::Add if subs.is_empty() => adds.push(p),
            Op::Sub => subs.push(p),
            _ => return false,
        }
    }
    if lathe && adds.iter().chain(&subs).flatten().any(|q| q[0] < -1e-6) {
        return false;
    }
    let ab: Vec<_> = adds.iter().map(|p| bbox(p)).collect();
    for i in 0..ab.len() {
        for j in 0..i {
            if !apart(&ab[i], &ab[j]) {
                return false;
            }
        }
    }
    let sb: Vec<_> = subs.iter().map(|p| bbox(p)).collect();
    for (i, h) in subs.iter().enumerate() {
        for j in 0..i {
            if !apart(&sb[i], &sb[j]) {
                return false;
            }
        }
        let owner = adds.iter().filter(|a| h.iter().all(|q| point_in_poly(*q, a))).count();
        if owner != 1 || adds.iter().any(|a| crosses(h, a)) {
            return false;
        }
        if lathe {
            return false; // a hole in a lathe profile is a hidden cavity: trace it
        }
    }
    true
}

/// Closed loops of the shape: outer loops counter-clockwise, holes clockwise. Cut exactly; only
/// outlines too tangled for that are traced. `n` and `clip_x` as in [`contour`].
pub fn loops(shape: &Shape2, seg: usize, n: usize, clip_x: bool) -> Vec<Vec<P2>> {
    exact_loops(shape, seg, clip_x).unwrap_or_else(|| contour(shape, seg, n, clip_x))
}

/// The loops of the shape with every corner where the outlines have it; `None` = too tangled.
pub fn exact_loops(shape: &Shape2, seg: usize, clip_x: bool) -> Option<Vec<Vec<P2>>> {
    let mut items: Vec<(Op, Vec<P2>)> = shape.items.iter().map(|it| (it.op, it.polygon(seg))).collect();
    if !clip_x {
        return crate::cut2::loops(&items);
    }
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for (_, p) in &items {
        let b = bbox(p);
        for k in 0..2 {
            (lo[k], hi[k]) = (lo[k].min(b.0[k]), hi[k].max(b.1[k]));
        }
    }
    let far = (hi[0] - lo[0]).max(hi[1] - lo[1]);
    let (x, y0, y1) = (hi[0] + far, lo[1] - far, hi[1] + far);
    items.push((Op::Int, vec![[0.0, y0], [x, y0], [x, y1], [0.0, y1]]));
    let mut l = crate::cut2::loops(&items)?;
    let near = l.iter().flatten().fold(0.0f32, |m, p| m.max(p[0])) * 1e-5;
    for p in l.iter_mut().flatten().filter(|p| p[0].abs() < near) {
        p[0] = 0.0;
    }
    Some(l)
}

/// The loops of the shape, traced from its outline distance.
/// `n` = grid cells along the longer side; `clip_x` keeps only x >= 0 (lathe profiles).
pub fn contour(shape: &Shape2, seg: usize, n: usize, clip_x: bool) -> Vec<Vec<P2>> {
    let mut reg = Region::new(shape, seg);
    reg.index();
    let f = |p: P2| {
        let d = reg.dist(p);
        if clip_x { d.max(-p[0]) } else { d }
    };
    let (mut mn, mx) = shape.bounds();
    if clip_x {
        mn[0] = mn[0].max(0.0);
    }
    let size = (mx[0] - mn[0]).max(mx[1] - mn[1]).max(1e-6);
    let h = size / n as f32;
    let o = [mn[0] - 2.0 * h, mn[1] - 2.0 * h];
    const B: usize = 4;
    let nx = (((mx[0] - mn[0]) / h).ceil() as usize + 4).div_ceil(B) * B;
    let ny = (((mx[1] - mn[1]) / h).ceil() as usize + 4).div_ceil(B) * B;
    let at = |i: usize, j: usize| [o[0] + i as f32 * h, o[1] + j as f32 * h];
    let w = nx + 1;
    let d = sample(&f, nx, ny, B, h, &at);
    let inside = |i: usize, j: usize| d[j * w + i] < 0.0;
    let eg = h * 0.01;
    let grad = |p: P2, fp: f32| {
        let gx = f([p[0] + eg, p[1]]) - fp;
        let gy = f([p[0], p[1] + eg]) - fp;
        let l = (gx * gx + gy * gy).sqrt().max(1e-12);
        [gx / l, gy / l]
    };
    // zero crossing on a grid edge (regula falsi), with its normal
    let hit = |a: P2, b: P2, da: f32, db: f32| {
        let (mut lo, mut hi, mut dl, mut dh) = (a, b, da, db);
        let mut p = a;
        let mut dp = da;
        for _ in 0..4 {
            let t = (dl / (dl - dh)).clamp(0.05, 0.95);
            p = [lo[0] + (hi[0] - lo[0]) * t, lo[1] + (hi[1] - lo[1]) * t];
            dp = f(p);
            if dp.abs() < h * 1e-4 {
                break;
            }
            if (dp < 0.0) == (dl < 0.0) {
                lo = p;
                dl = dp;
            } else {
                hi = p;
                dh = dp;
            }
        }
        (p, grad(p, dp))
    };
    // hits on horizontal (k=0) and vertical (k=1) grid edges, each computed once
    let mut hits: FastMap<(usize, usize, u8), (P2, P2)> = FastMap::default();
    for j in 0..=ny {
        for i in 0..=nx {
            let da = d[j * w + i];
            if i < nx && (da < 0.0) != (d[j * w + i + 1] < 0.0) {
                hits.insert((i, j, 0), hit(at(i, j), at(i + 1, j), da, d[j * w + i + 1]));
            }
            if j < ny && (da < 0.0) != (d[(j + 1) * w + i] < 0.0) {
                hits.insert((i, j, 1), hit(at(i, j), at(i, j + 1), da, d[(j + 1) * w + i]));
            }
        }
    }
    // one vertex per boundary cell (QEF of the edge hits)
    let mut vid = vec![u32::MAX; nx * ny];
    let mut verts: Vec<P2> = vec![];
    for j in 0..ny {
        for i in 0..nx {
            let mut pts: Vec<(P2, P2)> = vec![];
            for key in [(i, j, 0u8), (i, j + 1, 0), (i, j, 1), (i + 1, j, 1)] {
                if let Some(x) = hits.get(&key) {
                    pts.push(*x);
                }
            }
            if pts.is_empty() {
                continue;
            }
            let m = pts.iter().fold([0.0, 0.0], |s, (p, _)| [s[0] + p[0], s[1] + p[1]]);
            let m = [m[0] / pts.len() as f32, m[1] / pts.len() as f32];
            let (mut a, mut b, mut cc, mut r0, mut r1) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for (p, nn) in &pts {
                let k = nn[0] * (p[0] - m[0]) + nn[1] * (p[1] - m[1]);
                a += nn[0] * nn[0];
                b += nn[0] * nn[1];
                cc += nn[1] * nn[1];
                r0 += nn[0] * k;
                r1 += nn[1] * k;
            }
            let lam = 0.02;
            let (a, cc) = (a + lam, cc + lam);
            let det = a * cc - b * b;
            let mut v = m;
            if det.abs() > 1e-9 {
                let x = [(cc * r0 - b * r1) / det, (a * r1 - b * r0) / det];
                let q = [m[0] + x[0], m[1] + x[1]];
                let (lo, hi) = (at(i, j), at(i + 1, j + 1));
                let g = h * 0.25;
                if q[0] > lo[0] - g && q[0] < hi[0] + g && q[1] > lo[1] - g && q[1] < hi[1] + g {
                    v = q;
                }
            }
            if clip_x && v[0] < h * 0.05 {
                v[0] = 0.0;
            }
            vid[j * nx + i] = verts.len() as u32;
            verts.push(v);
        }
    }
    // directed segments (inside on the left)
    let mut out: Vec<Vec<u32>> = vec![vec![]; verts.len()];
    let cell = |i: usize, j: usize| vid[j * nx + i];
    for j in 1..ny {
        for i in 0..nx {
            if inside(i, j) != inside(i + 1, j) {
                let (lo, up) = (cell(i, j - 1), cell(i, j));
                if inside(i, j) { out[lo as usize].push(up) } else { out[up as usize].push(lo) }
            }
        }
    }
    for j in 0..ny {
        for i in 1..nx {
            if inside(i, j) != inside(i, j + 1) {
                let (l, r) = (cell(i - 1, j), cell(i, j));
                if inside(i, j) { out[r as usize].push(l) } else { out[l as usize].push(r) }
            }
        }
    }
    let mut loops = vec![];
    for s in 0..verts.len() {
        while let Some(mut cur) = out[s].pop() {
            let mut lp = vec![verts[s]];
            let mut guard = 0;
            while cur as usize != s && guard < verts.len() + 4 {
                lp.push(verts[cur as usize]);
                match out[cur as usize].pop() {
                    Some(nx) => cur = nx,
                    None => break,
                }
                guard += 1;
            }
            let lp = simplify(&lp, h * 0.08);
            if lp.len() >= 3 && signed_area(&lp).abs() > h * h * 0.5 {
                loops.push(lp);
            }
        }
    }
    loops
}

/// Distance at every grid corner; blocks of BxB cells far from the outline only get a sign.
fn sample(
    f: &impl Fn(P2) -> f32,
    nx: usize,
    ny: usize,
    b: usize,
    h: f32,
    at: &impl Fn(usize, usize) -> P2,
) -> Vec<f32> {
    let w = nx + 1;
    let mut d = vec![f32::NAN; w * (ny + 1)];
    let (cx, cy) = (nx / b, ny / b);
    let mut coarse = Vec::with_capacity((cx + 1) * (cy + 1));
    for j in 0..=cy {
        for i in 0..=cx {
            let v = f(at(i * b, j * b));
            d[j * b * w + i * b] = v;
            coarse.push(v);
        }
    }
    let far = b as f32 * h * 1.42;
    let mut fill = vec![];
    for j in 0..cy {
        for i in 0..cx {
            let c = [
                coarse[j * (cx + 1) + i],
                coarse[j * (cx + 1) + i + 1],
                coarse[(j + 1) * (cx + 1) + i],
                coarse[(j + 1) * (cx + 1) + i + 1],
            ];
            if c.iter().all(|v| *v > far) || c.iter().all(|v| *v < -far) {
                fill.push((i, j, c[0].signum() * far));
                continue;
            }
            for jj in j * b..=(j + 1) * b {
                for ii in i * b..=(i + 1) * b {
                    if d[jj * w + ii].is_nan() {
                        d[jj * w + ii] = f(at(ii, jj));
                    }
                }
            }
        }
    }
    for (i, j, v) in fill {
        for jj in j * b..=(j + 1) * b {
            for ii in i * b..=(i + 1) * b {
                if d[jj * w + ii].is_nan() {
                    d[jj * w + ii] = v;
                }
            }
        }
    }
    d
}

/// Douglas-Peucker on a closed loop.
fn simplify(p: &[P2], eps: f32) -> Vec<P2> {
    let n = p.len();
    if n < 4 {
        return p.to_vec();
    }
    let far = (1..n)
        .max_by(|&a, &b| {
            let da = (p[a][0] - p[0][0]).powi(2) + (p[a][1] - p[0][1]).powi(2);
            let db = (p[b][0] - p[0][0]).powi(2) + (p[b][1] - p[0][1]).powi(2);
            da.total_cmp(&db)
        })
        .unwrap_or(1);
    let mut keep = vec![false; n + 1];
    keep[0] = true;
    keep[far] = true;
    keep[n] = true;
    let at = |i: usize| p[i % n];
    let mut stack = vec![(0, far), (far, n)];
    while let Some((a, b)) = stack.pop() {
        if b <= a + 1 {
            continue;
        }
        let (pa, pb) = (at(a), at(b));
        let e = [pb[0] - pa[0], pb[1] - pa[1]];
        let l = (e[0] * e[0] + e[1] * e[1]).sqrt().max(1e-12);
        let (mut best, mut bi) = (0.0, a);
        for i in a + 1..b {
            let q = at(i);
            let dd = ((q[0] - pa[0]) * e[1] - (q[1] - pa[1]) * e[0]).abs() / l;
            if dd > best {
                best = dd;
                bi = i;
            }
        }
        if best > eps {
            keep[bi] = true;
            stack.push((a, bi));
            stack.push((bi, b));
        }
    }
    (0..n).filter(|&i| keep[i]).map(|i| p[i]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Item2, Shape2Item};

    fn it(op: Op, item: Item2, at: P2) -> Shape2Item {
        Shape2Item { op, item, at, rot: 0.0 }
    }

    #[test]
    fn notch_keeps_corners() {
        // 1x1 square with a 0.2x0.4 notch cut into its right side
        let s = Shape2 {
            items: vec![
                it(Op::Add, Item2::Rect { w: 1.0, h: 1.0 }, [0.0, 0.0]),
                it(Op::Sub, Item2::Rect { w: 0.4, h: 0.2 }, [0.5, 0.0]),
            ],
        };
        assert!(!simple(&s, 32, false));
        let l = contour(&s, 32, 100, false);
        assert_eq!(l.len(), 1);
        let a = signed_area(&l[0]);
        assert!((a - (1.0 - 0.04)).abs() < 2e-3, "area {a}");
        assert!(l[0].len() <= 12, "{} points", l[0].len());
    }

    #[test]
    fn a_tangled_outline_is_found_at_its_crossing() {
        let bow = [[0.0, 0.0], [1.0, 1.0], [1.0, 0.0], [0.0, 1.0]];
        let at = tangle(&bow).unwrap();
        assert!((at[0] - 0.5).abs() < 1e-6 && (at[1] - 0.5).abs() < 1e-6, "{at:?}");
        assert_eq!(tangle(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]), None);
        // a notch goes in and out again, that is no crossing
        let notch = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.6, 1.0], [0.6, 0.4], [0.4, 0.4], [0.4, 1.0], [0.0, 1.0]];
        assert_eq!(tangle(&notch), None);
        let s = Shape2 { items: vec![it(Op::Add, Item2::Poly(bow.to_vec()), [0.0, 0.0])] };
        assert!(!simple(&s, 32, false));
    }

    #[test]
    fn vase_profile() {
        let s = Shape2 {
            items: vec![
                it(Op::Add, Item2::Rect { w: 0.2, h: 0.4 }, [0.1, 0.2]),
                it(Op::Sub, Item2::Rect { w: 0.15, h: 0.35 }, [0.1, 0.25]),
            ],
        };
        let l = contour(&s, 32, 100, true);
        assert_eq!(l.len(), 1);
        assert!(l[0].iter().all(|p| p[0] >= 0.0));
        assert!(l[0].len() <= 10, "{:?}", l[0]);
    }
}

#[cfg(test)]
mod bench {
    use super::*;
    use crate::scene::{Item2, Shape2Item};
    #[test]
    #[ignore]
    fn bench_contour() {
        let it = |op, item, at| Shape2Item { op, item, at, rot: 0.0 };
        let s = Shape2 {
            items: vec![
                it(Op::Add, Item2::Rect { w: 0.4, h: 0.3 }, [0.0, 0.0]),
                it(Op::Sub, Item2::Rect { w: 0.1, h: 0.1 }, [0.2, 0.0]),
                it(Op::Sub, Item2::Circle { r: 0.05 }, [-0.05, 0.05]),
            ],
        };
        let t = std::time::Instant::now();
        let l = contour(&s, 32, 160, false);
        let t1 = t.elapsed();
        let r = crate::exact::shell(&crate::scene::Prim::Ext { shape: s, h: 0.1 }, 0.0, 0.0, None, 1.0, 1.0).unwrap();
        eprintln!(
            "contour {t1:?} loops {:?} shell {:?} tris {}",
            l.iter().map(|l| l.len()).collect::<Vec<_>>(),
            t.elapsed(),
            r.tri.len()
        );
    }
}
