//! Outlines from a few points: `curve` runs smoothly through them, `mirror` adds the other half, `bent`
//! is a bowed strip. An instrument body or a vase needs ten points instead of a hundred.

type P = [f64; 2];

/// A curve leaves out every point that is nearer to its neighbours' line than this part of its size.
const THIN: f64 = 4e-4;
/// Points between two given ones before thinning.
const STEPS: usize = 16;

fn dist(a: P, b: P) -> f64 {
    let (x, y) = (a[0] - b[0], a[1] - b[1]);
    (x * x + y * y).sqrt()
}

/// The other half of an outline: mirrored at x = 0. Ends that lie on the line are there once.
pub fn mirrored(p: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mut out = p.to_vec();
    let last = p.len().saturating_sub(1);
    let eps = p.iter().fold(0.0f32, |m, q| m.max(q[0].abs()).max(q[1].abs())) * 1e-5;
    let twice = |i: usize| p[i][0].abs() <= eps && (i == 0 || i == last);
    out.extend((0..p.len()).rev().filter(|&i| !twice(i)).map(|i| [-p[i][0], p[i][1]]));
    out
}

/// Smooth closed outline through `p`. The same point twice is a corner. When both ends lie on x = 0 the
/// curve is one half: `mirror` adds the other one, without it the axis closes it (a vase for `lathe`).
pub fn curve(p: &[[f32; 2]], mirror: bool) -> Vec<[f32; 2]> {
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for q in p {
        for k in 0..2 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    let size = ((hi[0] - lo[0]).max(hi[1] - lo[1]) as f64).max(1e-9);
    let eps = size * 1e-5;
    let mut pts: Vec<(P, bool)> = Vec::new();
    for q in p {
        let q = [q[0] as f64, q[1] as f64];
        match pts.last_mut() {
            Some(l) if dist(l.0, q) <= eps => l.1 = true,
            _ => pts.push((q, false)),
        }
    }
    // the first point written again at the end only closes the outline
    if pts.len() > 3 && dist(pts[0].0, pts[pts.len() - 1].0) <= eps {
        let corner = pts.pop().is_some_and(|l| l.1);
        pts[0].1 |= corner;
    }
    let n = pts.len();
    let axis = |i: usize| (i == 0 || i == n - 1) && pts[i].0[0].abs() <= eps;
    let one_side = pts.iter().all(|q| q.0[0] >= -eps) || pts.iter().all(|q| q.0[0] <= eps);
    let half = n > 1 && one_side && axis(0) && axis(n - 1);
    let mut ring = pts.clone();
    if half || mirror {
        ring.extend((0..n).rev().filter(|&i| !axis(i)).map(|i| ([-pts[i].0[0], pts[i].0[1]], pts[i].1)));
    }
    let m = ring.len();
    let back = |v: Vec<P>| v.into_iter().map(|q| [q[0] as f32, q[1] as f32]).collect::<Vec<_>>();
    if m < 3 {
        return back(ring.into_iter().map(|q| q.0).collect());
    }
    let mut out: Vec<P> = Vec::new();
    for s in 0..if half { n - 1 } else { m } {
        let (a, b) = (ring[s], ring[(s + 1) % m]);
        // at a corner the curve comes in and goes out as if the line went on
        let on = |p: P, q: P| [2.0 * p[0] - q[0], 2.0 * p[1] - q[1]];
        let before = if a.1 { on(a.0, b.0) } else { ring[(s + m - 1) % m].0 };
        let after = if b.1 { on(b.0, a.0) } else { ring[(s + 2) % m].0 };
        out.extend((0..STEPS).map(|j| between(before, a.0, b.0, after, j as f64 / STEPS as f64)));
    }
    if !half {
        // the farthest point from the first cuts the ring into two chains
        let far = (1..out.len()).fold(0, |k, i| if dist(out[i], out[0]) > dist(out[k], out[0]) { i } else { k });
        let mut b = out.split_off(far);
        out.push(b[0]);
        b.push(out[0]);
        let (mut a, mut b) = (thin(&out, size * THIN), thin(&b, size * THIN));
        a.pop();
        b.pop();
        a.extend(b);
        return back(a);
    }
    out.push(ring[n - 1].0);
    let one = back(thin(&out, size * THIN));
    if mirror { mirrored(&one) } else { one }
}

/// Centripetal Catmull-Rom between `b` and `c`: no loops and no swing, however uneven the points are.
fn between(a: P, b: P, c: P, d: P, u: f64) -> P {
    let k = |p: P, q: P| dist(p, q).sqrt().max(1e-9);
    let t1 = k(a, b);
    let t2 = t1 + k(b, c);
    let t3 = t2 + k(c, d);
    let t = t1 + (t2 - t1) * u;
    let mix = |p: P, q: P, from: f64, to: f64| {
        let w = (t - from) / (to - from);
        [p[0] + (q[0] - p[0]) * w, p[1] + (q[1] - p[1]) * w]
    };
    let (x, y, z) = (mix(a, b, 0.0, t1), mix(b, c, t1, t2), mix(c, d, t2, t3));
    mix(mix(x, y, 0.0, t2), mix(y, z, t1, t3), t1, t2)
}

/// Drops points that lie on the line between the ones that stay (Douglas-Peucker).
fn thin(p: &[P], tol: f64) -> Vec<P> {
    let mut keep = vec![false; p.len()];
    keep[0] = true;
    keep[p.len() - 1] = true;
    let mut todo = vec![(0, p.len() - 1)];
    while let Some((a, b)) = todo.pop() {
        let (u, v) = (p[a], [p[b][0] - p[a][0], p[b][1] - p[a][1]]);
        let len = (v[0] * v[0] + v[1] * v[1]).max(1e-30);
        let off = |q: P| {
            let t = (((q[0] - u[0]) * v[0] + (q[1] - u[1]) * v[1]) / len).clamp(0.0, 1.0);
            dist(q, [u[0] + v[0] * t, u[1] + v[1] * t])
        };
        let Some((i, d)) = (a + 1..b).map(|i| (i, off(p[i]))).max_by(|x, y| x.1.total_cmp(&y.1).then(y.0.cmp(&x.0)))
        else {
            continue;
        };
        if d > tol {
            keep[i] = true;
            todo.extend([(a, i), (i, b)]);
        }
    }
    p.iter().zip(keep).filter(|k| k.1).map(|k| *k.0).collect()
}

/// A bent strip (ply shell, leaf spring, shade): `w` wide, `t` thick, its two ends `sag` higher than
/// the middle, which lies at 0,0.
pub fn bent(w: f32, sag: f32, t: f32) -> Vec<[f32; 2]> {
    let (half, t) = (w.abs().max(1e-5) / 2.0, t.abs().max(1e-6) / 2.0);
    let s = if sag.abs() < half * 1e-3 { half * 1e-3 } else { sag.clamp(-half * 0.98, half * 0.98) };
    // circle through the middle and the two ends
    let r = (half * half + s * s) / (2.0 * s);
    let a = (half / r).clamp(-1.0, 1.0).asin();
    const N: usize = 16;
    let side = |off: f32| {
        (0..=N).map(move |i| {
            let b = a * (i as f32 / N as f32 * 2.0 - 1.0);
            [(r - off) * b.sin(), r - (r - off) * b.cos()]
        })
    };
    side(-t).chain(side(t).rev()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_points_make_a_circle() {
        let ring: Vec<[f32; 2]> = (0..8)
            .map(|i| {
                let (s, c) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                [c, s]
            })
            .collect();
        let c = curve(&ring, false);
        assert!((40..=128).contains(&c.len()), "{}", c.len());
        assert!(c.iter().all(|q| ((q[0] * q[0] + q[1] * q[1]).sqrt() - 1.0).abs() < 0.01));
        let mut closed = ring.clone();
        closed.push(ring[0]);
        assert_eq!(curve(&closed, false), c, "closing it by hand changes nothing");
    }

    #[test]
    fn a_half_is_smooth_over_the_axis_and_a_double_point_is_a_corner() {
        let vase = [[0.0, 0.0], [0.05, 0.0], [0.05, 0.0], [0.08, 0.1], [0.03, 0.22], [0.0, 0.25]];
        let half = curve(&vase, false);
        assert_eq!((half[0], half[1]), ([0.0, 0.0], [0.05, 0.0]), "a flat foot with an edge");
        let n = half.len();
        assert_eq!(half[n - 1], [0.0, 0.25]);
        assert!(half.iter().all(|q| q[0] >= 0.0));
        let both = curve(&vase, true);
        assert_eq!(both.len(), 2 * n - 2);
        assert!(both.iter().all(|q| both.contains(&[if q[0] == 0.0 { 0.0 } else { -q[0] }, q[1]])));
        // level at the top: no tip where the halves meet
        let (a, b) = (half[n - 2], half[n - 1]);
        assert!((b[1] - a[1]) / (a[0] - b[0]) < 0.25, "{a:?} {b:?}");
        assert_eq!(mirrored(&[[0.0, 0.0], [1.0, 0.0], [0.5, 2.0]]).len(), 5);
    }

    #[test]
    fn straight_edges_stay_two_points() {
        let square = [[0.0f32, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let twice: Vec<[f32; 2]> = square.iter().flat_map(|q| [*q, *q]).collect();
        let mut c = curve(&twice, false);
        c.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(c, [[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]]);
    }
}
