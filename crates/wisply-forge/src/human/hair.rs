//! Hair that hangs: a curtain of long hair, a ponytail or a braid down the back, and a cloud of
//! curls. The scalp cap itself stays in `build`; these pieces go on top of it.
//!
//! The body is read as a radial height map around the vertical head axis (`Radial`): for every
//! angle (0 = straight back) and height the largest body radius. Hair lies on that surface plus a
//! small gap and falls straight down from the widest point above, so it drapes over the back of
//! the head and the shoulder blades without cutting into them.

use crate::math::{V3, v3};
use crate::mesh::Mesh;
use std::f32::consts::PI;

/// Where the head is.
#[derive(Clone, Copy)]
pub struct HeadFrame {
    /// head centre (x, z) at eye height
    pub c: V3,
    pub fwd: V3,
    pub side: V3,
    /// top of the skull
    pub crown: f32,
    /// base of the neck (top of the shoulders)
    pub neck: f32,
}

impl HeadFrame {
    /// Horizontal direction at angle `t` (0 = back, +pi/2 = `side`).
    fn dir(&self, t: f32) -> V3 {
        self.fwd * -t.cos() + self.side * t.sin()
    }
}

/// The angle at which the strand that leaves the head at angle `t` hangs at height `y`. Strands fall
/// straight down: kept at one angle they would spread over the shoulders like a cape.
pub(super) fn gathered(hf: &HeadFrame, t: f32, y: f32) -> f32 {
    t * (1.0 - 0.42 * smooth(hf.neck + 0.09, hf.neck - 0.07, y))
}

/// Largest body radius per (angle, height) bin.
pub struct Radial {
    n: usize,
    y0: f32,
    dy: f32,
    rows: usize,
    r: Vec<f32>,
}

impl Radial {
    /// `pts` are the body points hair may rest on (head, neck, torso; no arms).
    pub fn new(pts: &[V3], hf: &HeadFrame, y_low: f32) -> Radial {
        let (n, dy) = (72usize, 0.01f32);
        let y0 = hf.crown + 0.02;
        let rows = (((y0 - y_low) / dy).ceil() as usize).max(2);
        let mut r = vec![0f32; n * rows];
        for p in pts {
            let d = *p - hf.c;
            let (a, b) = (-d.dot(hf.fwd), d.dot(hf.side));
            let t = b.atan2(a);
            let j = (((t + PI) / (2.0 * PI)) * n as f32) as usize % n;
            let i = ((y0 - p.y) / dy).floor();
            if i < 0.0 || i as usize >= rows {
                continue;
            }
            let k = i as usize * n + j;
            r[k] = r[k].max((a * a + b * b).sqrt());
        }
        // empty bins: the neighbours in angle, then the row above
        for i in 0..rows {
            for _ in 0..3 {
                let row: Vec<f32> = r[i * n..(i + 1) * n].to_vec();
                for j in 0..n {
                    if row[j] == 0.0 {
                        let v = row[(j + n - 1) % n].max(row[(j + 1) % n]);
                        r[i * n + j] = v;
                    }
                }
            }
        }
        Radial { n, y0, dy, rows, r }
    }

    /// Body radius at angle `t` and height `y` (0 above the head).
    pub fn at(&self, t: f32, y: f32) -> f32 {
        let j = (((t + PI) / (2.0 * PI)) * self.n as f32) as usize % self.n;
        let i = ((self.y0 - y) / self.dy).floor();
        if i < 0.0 {
            return 0.0;
        }
        let i = (i as usize).min(self.rows - 1);
        // a little smoothing over the neighbour angles and rows
        let g = |ii: usize, jj: usize| self.r[ii.min(self.rows - 1) * self.n + jj % self.n];
        let mut m = 0f32;
        for ii in [i.saturating_sub(1), i, i + 1] {
            m = m.max(g(ii, j + self.n - 1)).max(g(ii, j)).max(g(ii, j + 1));
        }
        m
    }
}

pub(super) fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Flip triangles whose face normal points towards `inner(centroid)`.
pub(super) fn orient(m: &mut Mesh, inner: &dyn Fn(V3) -> V3) {
    for t in m.idx.chunks_exact_mut(3) {
        let (a, b, c) = (m.pos[t[0] as usize], m.pos[t[1] as usize], m.pos[t[2] as usize]);
        let n = (b - a).cross(c - a);
        let mid = (a + b + c) / 3.0;
        if n.dot(mid - inner(mid)) < 0.0 {
            t.swap(1, 2);
        }
    }
}

pub(super) fn normals(m: &mut Mesh) {
    let mut n = vec![V3::ZERO; m.pos.len()];
    for t in m.idx.chunks_exact(3) {
        let (a, b, c) = (m.pos[t[0] as usize], m.pos[t[1] as usize], m.pos[t[2] as usize]);
        let f = (b - a).cross(c - a);
        for &k in t {
            n[k as usize] += f;
        }
    }
    m.nrm = n.into_iter().map(|x| if x.len() > 1e-12 { x.norm() } else { v3(0.0, 1.0, 0.0) }).collect();
}

/// A curtain of long hair from the crown down to `y_end` at the back; the sides end on the
/// shoulders, the front stays open for the face.
/// `detail` 1 is the film mesh; game models pass less and get fewer columns and rows.
pub fn curtain(rad: &Radial, hf: &HeadFrame, y_end: f32, detail: f32) -> Mesh {
    // ends beside the ears: further forward it would wrap round the jaw and show its inside
    let half = 100f32.to_radians();
    let nt = (56.0 * detail).round().max(16.0) as usize;
    let dy = 0.012 / detail.max(0.2);
    let top = hf.crown + 0.004;
    let rows = (((top - y_end) / dy).ceil() as usize + 4).max(4);
    // the ends: long at the back, resting on the shoulders at the sides, a little ragged
    let end_of = |t: f32| {
        let back = y_end + 0.008 * (t * 7.0).sin() + 0.005 * (t * 13.0 + 1.0).sin()
            - 0.04 * (1.0 - (t / 0.6).powi(2)).max(0.0);
        let shoulder = (hf.neck - 0.04).max(y_end).min(y_end + 0.09);
        back + (shoulder - back) * smooth(70f32.to_radians(), 100f32.to_radians(), t.abs())
    };
    // radius of a column at every row when it hangs free; a side column that would have to step
    // out onto the shoulder ends just above it
    let gap_at = |y: f32| 0.006 + 0.002 * smooth(hf.neck + 0.05, hf.neck - 0.1, y);
    let cols: Vec<f32> = (0..=nt).map(|j| -half + 2.0 * half * j as f32 / nt as f32).collect();
    let mut ends: Vec<f32> = cols
        .iter()
        .map(|&t| {
            let mut ye = end_of(t);
            let mut prev = 0f32;
            for i in 0..rows {
                let y = top - dy * i as f32;
                if y <= ye {
                    break;
                }
                let want = rad.at(gathered(hf, t, y), y) + gap_at(y);
                if i > 0 && y < hf.neck + 0.04 && t.abs() > 55f32.to_radians() && want > prev + 1.5 * dy {
                    ye = ye.max(y + dy);
                    break;
                }
                prev = want.max(prev - 0.12 * dy);
            }
            ye
        })
        .collect();
    // even ends: no single long strands between short ones
    for _ in 0..3 {
        let e = ends.clone();
        for j in 0..=nt {
            let (l, r) = (e[j.saturating_sub(1)], e[(j + 1).min(nt)]);
            ends[j] = 0.25 * l + 0.5 * e[j] + 0.25 * r;
        }
    }
    let mut m = Mesh::default();
    for (j, &t) in cols.iter().enumerate() {
        let mut ye = ends[j];
        let (mut prev, mut last_y) = (0f32, top);
        for i in 0..rows {
            let mut y = (top - dy * i as f32).max(ye);
            // on the head the hair hugs the skull; below it falls from the widest point above
            let fall = prev - 0.12 * dy;
            // past its end a column stays put: letting it creep inwards would leave a shelf
            let done = i > 0 && y > last_y - 1e-6;
            let mut r = if done { prev } else { (rad.at(gathered(hf, t, y), y) + gap_at(y)).max(fall) };
            if i > 0 && y < hf.neck + 0.04 && t.abs() > 55f32.to_radians() && r > prev + 0.9 * dy {
                // it would cut into the shoulder: the strand ends on it
                ye = last_y;
                y = last_y;
                r = prev;
            }
            prev = r;
            last_y = y;
            // strands: fine grooves, a little more volume towards the ends
            let r = r + 0.0012 * (t * 38.0).sin() + 0.002 * smooth(hf.neck, y_end, y);
            m.pos.push(hf.c + hf.dir(gathered(hf, t, y)) * r + v3(0.0, y - hf.c.y, 0.0));
            m.uv.push([j as f32 / nt as f32, y]);
        }
    }
    for j in 0..nt as u32 {
        for i in 0..rows as u32 - 1 {
            let a = j * rows as u32 + i;
            let b = a + rows as u32;
            for t in [[a, b, a + 1], [a + 1, b, b + 1]] {
                let (p, q, r) = (m.pos[t[0] as usize], m.pos[t[1] as usize], m.pos[t[2] as usize]);
                if (q - p).cross(r - p).len() > 1e-9 {
                    m.idx.extend_from_slice(&t);
                }
            }
        }
    }
    let axis = hf.c;
    orient(&mut m, &|q| v3(axis.x, q.y, axis.z));
    normals(&mut m);
    m
}

/// Radius of a curtain at an angle and a height; None below the end of that column.
pub fn curtain_radius(m: &Mesh, hf: &HeadFrame, t: f32, y: f32) -> Option<f32> {
    let radius = |p: V3| {
        let d = p - hf.c;
        d.x.hypot(d.z)
    };
    // the column whose direction is nearest, then the two rows around the height
    let dir = hf.dir(t);
    let facing = |p: &V3| v3(p.x - hf.c.x, 0.0, p.z - hf.c.z).norm().dot(dir);
    let mut best: Option<(f32, f32)> = None;
    for tri in m.idx.chunks_exact(3) {
        for k in 0..3 {
            let (a, b) = (m.pos[tri[k] as usize], m.pos[tri[(k + 1) % 3] as usize]);
            if (a.y - y) * (b.y - y) > 0.0 || (a.y - b.y).abs() < 1e-6 {
                continue;
            }
            let q = a + (b - a) * ((y - a.y) / (b.y - a.y));
            let f = facing(&q);
            if best.is_none_or(|x| f > x.0) {
                best = Some((f, radius(q)));
            }
        }
    }
    best.filter(|x| x.0 > 0.995).map(|x| x.1)
}

/// The path of a tail from the back of the head down the back: (point, radius) pairs.
pub(super) fn tail_path(rad: &Radial, hf: &HeadFrame, len: f32, r0: f32) -> Vec<(V3, f32)> {
    let y0 = hf.c.y + 0.035;
    let mut d = rad.at(0.0, y0) - 0.01;
    let steps = (len / 0.015).ceil() as usize;
    let height = |k: usize| y0 - len * k as f32 / steps as f32;
    // widest just below the band, then a long taper to a soft tip
    let thick = |k: usize| {
        let s = k as f32 / steps as f32;
        r0 * (0.8 + 0.45 * smooth(0.0, 0.15, s)) * (1.0 - 0.75 * smooth(0.5, 1.0, s))
    };
    let mut far: Vec<f32> = (0..=steps)
        .map(|k| {
            // it swings out over the back of the head and then hangs on the back
            d = (rad.at(0.0, height(k)) + thick(k) + 0.004).max(d - 0.25 * 0.015);
            if k == 0 {
                d = rad.at(0.0, y0) - 0.005;
            }
            d
        })
        .collect();
    // the shoulders push it out from below: it leaves the neck in a bow, not with a corner
    for k in (1..steps).rev() {
        far[k] = far[k].max(far[k + 1] - 0.35 * 0.015);
    }
    for _ in 0..4 {
        let f = far.clone();
        for k in 2..steps {
            far[k] = f[k].max((f[k - 1] + f[k + 1]) * 0.5);
        }
    }
    (0..=steps).map(|k| (hf.c - hf.fwd * far[k] + v3(0.0, height(k) - hf.c.y, 0.0), thick(k))).collect()
}

/// A ponytail (`braid = false`) or a single braid down the back.
pub fn tail(rad: &Radial, hf: &HeadFrame, braid: bool) -> Mesh {
    let (len, r0) = if braid { (0.42, 0.024) } else { (0.34, 0.03) };
    let path = tail_path(rad, hf, len, r0);
    let ns = 12usize;
    let mut m = Mesh::default();
    let mut s_acc = 0f32;
    for (k, &(p, r)) in path.iter().enumerate() {
        let nx = path[(k + 1).min(path.len() - 1)].0;
        let pv = path[k.saturating_sub(1)].0;
        let tng = (nx - pv).norm();
        let u = hf.side;
        let w = tng.cross(u).norm();
        if k > 0 {
            s_acc += (p - pv).len();
        }
        // a braid: lobes that swap sides every 2.2 cm and pinch between them
        let (c, rr) = if braid {
            let ph = s_acc / 0.022 * PI;
            let lobe = 0.62 + 0.38 * ph.sin().abs();
            (p + u * (r * 0.3 * ph.cos().signum() * ph.sin().abs()), r * lobe)
        } else {
            (p, r)
        };
        for i in 0..ns {
            let a = 2.0 * PI * i as f32 / ns as f32;
            m.pos.push(c + (u * a.cos() + w * a.sin()) * rr);
            m.uv.push([i as f32 / ns as f32, s_acc]);
        }
    }
    let ring = ns as u32;
    for k in 0..path.len() as u32 - 1 {
        for i in 0..ring {
            let (a, b) = (k * ring + i, k * ring + (i + 1) % ring);
            m.idx.extend_from_slice(&[a, b, a + ring, b, b + ring, a + ring]);
        }
    }
    // close the tip
    let tip = path.last().map_or(V3::ZERO, |x| x.0) - v3(0.0, 0.012, 0.0);
    let t = m.pos.len() as u32;
    m.pos.push(tip);
    m.uv.push([0.5, s_acc + 0.012]);
    let last = (path.len() as u32 - 1) * ring;
    for i in 0..ring {
        m.idx.extend_from_slice(&[last + i, last + (i + 1) % ring, t]);
    }
    let pts: Vec<V3> = path.iter().map(|x| x.0).collect();
    orient(&mut m, &|q| {
        let k = (0..pts.len()).min_by(|&a, &b| (pts[a] - q).len().total_cmp(&(pts[b] - q).len())).unwrap_or(0);
        pts[k]
    });
    normals(&mut m);
    m
}

/// Small balls of hair spread over a hair shell: curls. `size` is the ball radius.
/// Replaced by the lock styles; kept for its test.
#[cfg(test)]
pub fn curls(shell: &Mesh, size: f32) -> Mesh {
    let spacing = size * 1.25;
    let mut picked: Vec<(V3, V3)> = Vec::new();
    let cell = |p: V3| ((p.x / spacing).floor() as i32, (p.y / spacing).floor() as i32, (p.z / spacing).floor() as i32);
    let mut grid: crate::math::FastMap<(i32, i32, i32), Vec<usize>> = Default::default();
    for (k, &p) in shell.pos.iter().enumerate() {
        let (cx, cy, cz) = cell(p);
        let near = (0..27).any(|n| {
            let key = (cx + n % 3 - 1, cy + n / 3 % 3 - 1, cz + n / 9 - 1);
            grid.get(&key).is_some_and(|v| v.iter().any(|&o| (picked[o].0 - p).len() < spacing))
        });
        if !near {
            grid.entry((cx, cy, cz)).or_default().push(picked.len());
            picked.push((p, shell.nrm.get(k).copied().unwrap_or(v3(0.0, 1.0, 0.0))));
        }
    }
    // one low ball: an octahedron split once (32 triangles)
    let mut ball = Mesh::default();
    let base = [
        v3(1.0, 0.0, 0.0),
        v3(-1.0, 0.0, 0.0),
        v3(0.0, 1.0, 0.0),
        v3(0.0, -1.0, 0.0),
        v3(0.0, 0.0, 1.0),
        v3(0.0, 0.0, -1.0),
    ];
    let faces = [[0, 2, 4], [2, 1, 4], [1, 3, 4], [3, 0, 4], [2, 0, 5], [1, 2, 5], [3, 1, 5], [0, 3, 5]];
    for f in faces {
        let (a, b, c) = (base[f[0]], base[f[1]], base[f[2]]);
        let (ab, bc, ca) = ((a + b).norm(), (b + c).norm(), (c + a).norm());
        for t in [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]] {
            for q in t {
                ball.pos.push(q);
                ball.nrm.push(q);
                ball.uv.push([0.0, 0.0]);
                ball.idx.push(ball.pos.len() as u32 - 1);
            }
        }
    }
    let mut m = Mesh::default();
    for (k, (p, n)) in picked.iter().enumerate() {
        let h = ((k as u32).wrapping_mul(2_654_435_761) >> 16) as f32 / 65535.0;
        let r = size * (0.85 + 0.35 * h);
        let o = m.pos.len() as u32;
        for (q, qn) in ball.pos.iter().zip(&ball.nrm) {
            // a curl is a little flat along the shell normal
            let flat = *q - *n * (q.dot(*n) * 0.25);
            m.pos.push(*p + *n * (r * 0.35) + flat * r);
            m.nrm.push(*qn);
            m.uv.push([h, 0.0]);
        }
        m.idx.extend(ball.idx.iter().map(|i| i + o));
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A body made of a sphere head over a box torso.
    fn body() -> (Vec<V3>, HeadFrame) {
        let mut pts = Vec::new();
        for i in 0..40 {
            for j in 0..40 {
                let (a, b) = (PI * i as f32 / 39.0, 2.0 * PI * j as f32 / 40.0);
                pts.push(v3(a.sin() * b.cos() * 0.09, 1.6 + a.cos() * 0.11, a.sin() * b.sin() * 0.1));
                // torso 1.0 .. 1.45, 0.36 wide, 0.22 deep
                let y = 1.0 + 0.45 * i as f32 / 39.0;
                pts.push(v3(b.cos() * 0.18, y, b.sin() * 0.11));
            }
        }
        let hf = HeadFrame {
            c: v3(0.0, 1.6, 0.0),
            fwd: v3(0.0, 0.0, 1.0),
            side: v3(1.0, 0.0, 0.0),
            crown: 1.71,
            neck: 1.45,
        };
        (pts, hf)
    }

    #[test]
    fn long_hair_lies_outside_the_body_and_reaches_down_the_back() {
        let (pts, hf) = body();
        let rad = Radial::new(&pts, &hf, 1.0);
        let m = curtain(&rad, &hf, 1.2, 1.0);
        let low = m.pos.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        assert!(low < 1.24, "ends at {low}");
        // nothing of the hair is inside the head sphere or the torso
        for p in &m.pos {
            let h = ((p.x / 0.09).powi(2) + ((p.y - 1.6) / 0.11).powi(2) + (p.z / 0.1).powi(2)).sqrt();
            assert!(h > 1.0, "inside the head at {p:?}");
            if p.y < 1.44 {
                assert!((p.x / 0.18).powi(2) + (p.z / 0.11).powi(2) > 1.0, "inside the torso at {p:?}");
            }
        }
        // the face stays free: no hair in front of the face
        assert!(m.pos.iter().all(|p| !(p.z > 0.08 && p.x.abs() < 0.04 && p.y < 1.68 && p.y > 1.5)));
        // faces point away from the axis
        for t in m.idx.chunks_exact(3) {
            let (a, b, c) = (m.pos[t[0] as usize], m.pos[t[1] as usize], m.pos[t[2] as usize]);
            let mid = (a + b + c) / 3.0;
            assert!((b - a).cross(c - a).dot(v3(mid.x, 0.0, mid.z)) >= 0.0);
        }
    }

    #[test]
    fn ponytail_and_braid_hang_behind_the_back() {
        let (pts, hf) = body();
        let rad = Radial::new(&pts, &hf, 1.0);
        for braid in [false, true] {
            let m = tail(&rad, &hf, braid);
            assert!(m.tri_count() > 200);
            let low = m.pos.iter().map(|p| p.y).fold(f32::MAX, f32::min);
            assert!(low < 1.35, "tail ends at {low}");
            // below the head every point is behind the torso
            for p in m.pos.iter().filter(|p| p.y < 1.44) {
                assert!(p.z < -0.1, "tail cuts the back at {p:?}");
            }
        }
    }

    #[test]
    fn curls_cover_a_shell_with_spaced_balls() {
        let mut shell = Mesh::default();
        for i in 0..30 {
            for j in 0..30 {
                let p = v3(i as f32 * 0.005, 1.7, j as f32 * 0.005);
                shell.pos.push(p);
                shell.nrm.push(v3(0.0, 1.0, 0.0));
            }
        }
        let m = curls(&shell, 0.016);
        let balls = m.pos.len() / 96;
        assert!((20..=60).contains(&balls), "{balls} balls");
        assert!(m.pos.iter().all(|p| p.y > 1.69));
    }
}
