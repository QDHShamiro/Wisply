//! Light inside a `building ... inside`: the lamps of its storeys and what its windows let in.
//! Sun and sky alone leave a room dark, because nothing bounces light around in there.
//! It only works for a camera inside the house, so pictures from outside stay as they were.
//!
//! Shadows are traced against the solid things of the house. The result is kept: on a lattice over
//! the flat surfaces, wide where the light is even and tight at shadows, and on the triangles of
//! round things. Every value depends on its place alone, so thread order changes nothing.

use super::geo::{Geo, Kind, Pose};
use crate::bake::bvh::Bvh;
use crate::env::Env;
use crate::material::Material;
use crate::math::{Aabb, FastMap, V3, Xf, v3};
use std::f32::consts::PI;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// Buildings that get their own light; more would slow every pixel down and swamp 3D viewers.
pub const MAX_HOUSES: usize = 64;

/// Colour of a light bulb (linear).
pub const WARM: V3 = V3 { x: 1.0, y: 0.76, z: 0.52 };

/// Daylight through a pane, as a multiple of the light on a wall outside.
const WINDOW: f32 = 8.0;
/// What a room keeps of its own light after it has bounced around.
const BOUNCE: f32 = 0.8;

/// Spacing of the lattice on flat surfaces in metres, and of the planes it can lie in.
const CELL: f32 = 0.05;
const PLANE: f32 = 0.004;
/// Cells of the lattice that share one wide cell where the light is even, a side.
const WIDE: i32 = 4;
/// Spacing of the kept places on round and tilted things in metres.
const ROUND: f32 = 0.07;
/// Most kept values per house and shard; beyond that they are worked out again.
const KEPT: usize = 30_000;
const SHARDS: usize = 64;
/// Light too weak to be seen casts no rays.
const FAINT: f32 = 0.004;
/// Most occluding triangles of one house.
const MAX_OCCLUDERS: usize = 1_500_000;

#[derive(Clone, Copy, Debug)]
pub struct Lamp {
    /// building coordinates, like everything in a `Plan`
    pub at: V3,
    pub power: f32,
}

/// A window as a source of light.
#[derive(Clone, Copy, Debug)]
pub struct Pane {
    pub at: V3,
    /// out of the house
    pub out: V3,
    /// half width and half height
    pub half: [f32; 2],
}

#[derive(Debug, Default)]
pub struct Storey {
    pub lamps: Vec<Lamp>,
    pub panes: Vec<Pane>,
}

/// The lit rooms of one building shape; copies of the building share it.
#[derive(Debug, Default)]
pub struct Plan {
    /// inner half width and half depth
    pub half: [f32; 2],
    /// floor of the ground storey and height of one storey
    pub base: f32,
    pub height: f32,
    /// how far into the walls a point still belongs to the room (window reveals)
    pub margin: f32,
    pub storeys: Vec<Storey>,
}

impl Plan {
    /// The storey a point of the building is in, `None` outside the rooms.
    fn storey(&self, p: V3) -> Option<usize> {
        let top = self.base + self.storeys.len() as f32 * self.height;
        let inside = p.x.abs() <= self.half[0] + self.margin
            && p.z.abs() <= self.half[1] + self.margin
            && (self.base - 0.2..=top + 0.05).contains(&p.y);
        (inside && !self.storeys.is_empty()).then(|| self.level(p))
    }

    /// The storey at the height of `p`, wherever it is.
    fn level(&self, p: V3) -> usize {
        // a floor lies exactly on its height, rounding must not drop it into the storey below
        let i = ((p.y - self.base + 0.05) / self.height).max(0.0) as usize;
        i.min(self.storeys.len().saturating_sub(1))
    }

    /// Keeps a lattice point out of the slabs and walls around the room, or their dark inside
    /// would bleed into the corners.
    fn inside(&self, i: usize, mut q: V3, skip: usize) -> V3 {
        let near = |v: f32, lo: f32, hi: f32| {
            if v > lo - CELL - 0.01 && v < hi + CELL + 0.01 { v.clamp(lo, hi) } else { v }
        };
        if skip != 0 {
            q.x = near(q.x, -self.half[0] + 0.012, self.half[0] - 0.012);
        }
        if skip != 2 {
            q.z = near(q.z, -self.half[1] + 0.012, self.half[1] - 0.012);
        }
        if skip != 1 {
            let floor = self.base + i as f32 * self.height;
            // the ceiling hangs below the floor above, less so under the roof
            let slab = if i + 1 == self.storeys.len() { 0.12 } else { 0.2 };
            q.y = near(q.y, floor + 0.012, floor + self.height - slab - 0.012);
        }
        q
    }
}

/// One building standing in the world.
#[derive(Clone, Debug)]
pub struct House {
    pub plan: Arc<Plan>,
    /// building coordinates -> world
    pub place: Xf,
    back: Xf,
}

impl House {
    pub fn new(plan: Arc<Plan>, place: Xf) -> House {
        House { plan, place, back: place.inverse() }
    }

    /// The same house after the whole model moved `by`.
    pub fn moved(&self, by: V3) -> House {
        House::new(self.plan.clone(), Xf::translate(by).then(&self.place))
    }
}

/// The light at one place of a room.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    /// what lamps and windows bring, to be multiplied by the colour of the surface
    pub arriving: V3,
    /// how much of the surroundings the place sees, 1 in the open and less in corners and under things
    pub open: f32,
}

impl Spot {
    fn lerp(self, o: Spot, t: f32) -> Spot {
        Spot { arriving: self.arriving.lerp(o.arriving, t), open: self.open + (o.open - self.open) * t }
    }
}

/// Whether the light runs so evenly over a cell that its four corners say it all. `mid`: its middle.
fn even(c: &[Spot; 4], mid: impl FnOnce() -> Spot) -> bool {
    let light = |s: &Spot| s.arriving.x + s.arriving.y + s.arriving.z;
    let ok = |f: &dyn Fn(&Spot) -> f32, bend: f32, mid: Option<&Spot>| {
        let v = [f(&c[0]), f(&c[1]), f(&c[2]), f(&c[3])];
        let (lo, hi) = v.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &x| (lo.min(x), hi.max(x)));
        let mean = v.iter().sum::<f32>() / 4.0;
        hi - lo < 12.0 * bend
            && (v[0] + v[3] - v[1] - v[2]).abs() < 2.0 * bend
            && mid.is_none_or(|m| (f(m) - mean).abs() < bend)
    };
    let bend = 0.014 * c.iter().map(light).fold(0.0, f32::max) + 0.003;
    let all = |mid: Option<&Spot>| ok(&|s| s.open, 0.016, mid) && ok(&light, bend, mid);
    all(None) && all(Some(&mid()))
}

/// Where a pixel lies in the triangles of the film: its triangle and the weights of the corners.
pub type On = (u32, [f32; 3]);

type Lattice = Mutex<FastMap<[i32; 4], Spot>>;

/// What is built for a house once a camera looks into it.
struct Traced {
    bvh: Bvh,
    kept: Vec<Lattice>,
}

/// The solid things that stand still through the film.
struct Solid<'a> {
    geo: &'a Geo,
    mats: &'a [Material],
    pos: Vec<V3>,
    nrm: Vec<V3>,
    moves: Vec<bool>,
}

/// The houses of a scene under its sky.
pub struct Indoor<'a> {
    houses: &'a [House],
    env: &'a Env,
    solid: Option<Solid<'a>>,
    traced: Vec<OnceLock<Traced>>,
}

/// Light on a surface that faces `n` from a source in direction `l`, a little past the edge.
fn facing(n: V3, l: V3) -> f32 {
    ((n.dot(l) + 0.2) / 1.2).max(0.0)
}

/// Directions over the half sphere around `n`, more of them near `n`.
fn around(n: V3, rays: usize) -> impl Iterator<Item = V3> {
    let side = if n.x.abs() < 0.9 { v3(1.0, 0.0, 0.0) } else { v3(0.0, 1.0, 0.0) };
    let a = n.cross(side).norm();
    let b = n.cross(a);
    (0..rays).map(move |i| {
        let u = (i as f32 + 0.5) / rays as f32;
        let (s, c) = (i as f32 * 2.399_963).sin_cos();
        a * (u.sqrt() * c) + b * (u.sqrt() * s) + n * (1.0 - u).sqrt()
    })
}

impl<'a> Indoor<'a> {
    pub fn new(houses: &'a [House], env: &'a Env) -> Indoor<'a> {
        Indoor { houses, env, solid: None, traced: houses.iter().map(|_| OnceLock::new()).collect() }
    }

    /// Lets the things of the film cast shadows: what is in the same place in all `looks`.
    pub fn over(mut self, geo: &'a Geo, mats: &'a [Material], looks: &[Pose]) -> Indoor<'a> {
        if let Some(first) = looks.first().filter(|_| !self.houses.is_empty()) {
            let moves = (0..first.pos.len()).map(|i| looks.iter().any(|l| l.pos[i] != first.pos[i])).collect();
            self.solid = Some(Solid { geo, mats, pos: first.pos.clone(), nrm: first.nrm.clone(), moves });
        }
        self
    }

    fn trace(&self, h: &House) -> Traced {
        let mut tris = Vec::new();
        let p = &h.plan;
        let top = p.base + p.storeys.len() as f32 * p.height;
        let room = Aabb::from_points(&[
            v3(-p.half[0] - 0.5, p.base - 0.3, -p.half[1] - 0.5),
            v3(p.half[0] + 0.5, top + 0.3, p.half[1] + 0.5),
        ])
        .transform(&h.place);
        if let Some(s) = &self.solid {
            for (i, t) in s.geo.tri.iter().enumerate() {
                if tris.len() >= MAX_OCCLUDERS {
                    break;
                }
                let m = &s.mats[s.geo.mat[i] as usize];
                // glass lets the day in, and a lamp shade must not shut in its own light
                if matches!(s.geo.kind[i], Kind::Glass | Kind::Water(_) | Kind::Fall(_))
                    || m.base[3] < 0.99
                    || m.emissive.iter().any(|&e| e > 0.5)
                    || t.iter().any(|&k| s.moves[k as usize])
                {
                    continue;
                }
                let q = t.map(|k| s.pos[k as usize]);
                let (lo, hi) = (q[0].min(q[1]).min(q[2]), q[0].max(q[1]).max(q[2]));
                if (0..3).all(|k| lo[k] <= room.max[k] && hi[k] >= room.min[k]) {
                    tris.push(q);
                }
            }
        }
        Traced { bvh: Bvh::new(tris), kept: (0..SHARDS).map(|_| Lattice::default()).collect() }
    }

    /// The room light at `p` on a surface with normal `n`, `None` unless it and `eye` are in the
    /// same house. `on`: the triangle it is on, so that what is worked out can be kept there.
    pub fn at(&self, p: V3, n: V3, eye: V3, on: Option<On>) -> Option<Spot> {
        self.houses.iter().enumerate().find_map(|(k, h)| {
            let q = h.back.apply(p);
            let storey = h.plan.storey(q)?;
            h.plan.storey(h.back.apply(eye))?;
            let traced = self.traced[k].get_or_init(|| self.trace(h));
            let back = n.dot(eye - p) < 0.0;
            let n = h.back.dir(if back { n * -1.0 } else { n }).norm();
            let axis = (0..3).max_by(|&a, &b| n[a].abs().total_cmp(&n[b].abs())).unwrap_or(1);
            // round things keep it on their triangles; everything flat shares a lattice
            if n[axis].abs() < 0.995 {
                let kept = on.and_then(|on| self.round(h, traced, on, back));
                return Some(kept.unwrap_or_else(|| self.gather(h, traced, storey, q + n * 0.006, n, false)));
            }
            Some(self.lattice(h, traced, q, axis, n[axis] > 0.0))
        })
    }

    /// What is kept under `key`, worked out by `make` the first time.
    fn keep(traced: &Traced, key: [i32; 4], make: impl FnOnce() -> Spot) -> Spot {
        let shard = (key[1].wrapping_mul(7) ^ key[2].wrapping_mul(31) ^ key[3].wrapping_mul(17)) as usize;
        let kept = &traced.kept[shard % SHARDS];
        if let Some(&s) = kept.lock().unwrap_or_else(PoisonError::into_inner).get(&key) {
            return s;
        }
        let s = make();
        let mut map = kept.lock().unwrap_or_else(PoisonError::into_inner);
        if map.len() < KEPT {
            map.insert(key, s);
        }
        s
    }

    /// The light on a triangle that stands still, from places spread evenly over it; small
    /// triangles share those at their corners. `back`: seen from behind.
    fn round(&self, h: &House, traced: &Traced, (tri, w): On, back: bool) -> Option<Spot> {
        let s = self.solid.as_ref()?;
        let t = s.geo.tri[tri as usize].map(|k| k as usize);
        if t.iter().any(|&k| s.moves[k]) {
            return None;
        }
        let (p, n) = (t.map(|k| s.pos[k]), t.map(|k| s.nrm[k]));
        let long = (p[1] - p[0]).len().max((p[2] - p[1]).len()).max((p[0] - p[2]).len());
        let m = (long / ROUND).ceil().clamp(1.0, 128.0);
        let side = i32::from(back);
        let at = |i: f32, j: f32| {
            let c = [1.0 - (i + j) / m, i / m, j / m];
            let key = if m > 1.0 {
                [6 + side, tri as i32, i as i32, j as i32]
            } else {
                [
                    8 + side,
                    t[if i > 0.0 {
                        1
                    } else if j > 0.0 {
                        2
                    } else {
                        0
                    }] as i32,
                    0,
                    0,
                ]
            };
            Self::keep(traced, key, || {
                let q = h.back.apply(p[0] * c[0] + p[1] * c[1] + p[2] * c[2]);
                let n = h.back.dir(n[0] * c[0] + n[1] * c[1] + n[2] * c[2]).norm() * if back { -1.0 } else { 1.0 };
                self.gather(h, traced, h.plan.level(q + n * 0.01), q + n * 0.006, n, false)
            })
        };
        let (u, v) = ((w[1] * m).clamp(0.0, m), (w[2] * m).clamp(0.0, m));
        let (i, j) = (u.floor().min(m - 1.0), v.floor().min(m - 1.0));
        let (a, b) = (u - i, v - j);
        // the small triangle the pixel is in; the far one only exists away from the long edge
        let (o, x, y, a, b) = if a + b <= 1.0 || i + j + 2.0 > m {
            (at(i, j), at(i + 1.0, j), at(i, j + 1.0), a, b)
        } else {
            (at(i + 1.0, j + 1.0), at(i, j + 1.0), at(i + 1.0, j), 1.0 - a, 1.0 - b)
        };
        let c = (1.0 - a - b).max(0.0);
        Some(Spot {
            arriving: o.arriving * c + x.arriving * a + y.arriving * b,
            open: o.open * c + x.open * a + y.open * b,
        })
    }

    fn lattice(&self, h: &House, traced: &Traced, q: V3, axis: usize, up: bool) -> Spot {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        let plane = (q[axis] / PLANE).round() as i32;
        let (fu, fv) = (q[u] / CELL, q[v] / CELL);
        let (iu, iv) = (fu.floor() as i32, fv.floor() as i32);
        let mut n = [0.0; 3];
        n[axis] = if up { 1.0 } else { -1.0 };
        let n = V3::from(n);
        let place = |ku: i32, kv: i32| {
            let key = [(axis * 2 + usize::from(up)) as i32, plane, ku, kv];
            Self::keep(traced, key, || {
                let mut at = [0.0; 3];
                at[axis] = plane as f32 * PLANE;
                at[u] = ku as f32 * CELL;
                at[v] = kv as f32 * CELL;
                let at = V3::from(at);
                let storey = h.plan.level(at + n * 0.01);
                self.gather(h, traced, storey, h.plan.inside(storey, at, axis) + n * 0.006, n, true)
            })
        };
        // four places around the pixel, `step` cells apart
        let around = |step: i32| {
            let (a, b) = (iu.div_euclid(step) * step, iv.div_euclid(step) * step);
            [place(a, b), place(a + step, b), place(a, b + step), place(a + step, b + step)]
        };
        let mix = |c: &[Spot], step: i32| {
            let part = |f: f32, i: i32| (f - (i.div_euclid(step) * step) as f32) / step as f32;
            let (a, b) = (part(fu, iu), part(fv, iv));
            c[0].lerp(c[1], a).lerp(c[2].lerp(c[3], a), b)
        };
        for step in [WIDE, WIDE / 2] {
            let c = around(step);
            let mid = |i: i32| i.div_euclid(step) * step + step / 2;
            if even(&c, || place(mid(iu), mid(iv))) {
                return mix(&c, step);
            }
        }
        mix(&around(1), 1)
    }

    /// Traces one place; `p` and `n` in building coordinates.
    fn gather(&self, h: &House, traced: &Traced, storey: usize, p: V3, n: V3, fine: bool) -> Spot {
        let from = h.place.apply(p);
        let face = h.place.dir(n).norm();
        let clear = |d: V3, reach: f32| !traced.bvh.occluded(from, d, 0.001, reach, face, 0.0);
        let seen = |to: V3| {
            let d = h.place.apply(to) - from;
            let l = d.len();
            f32::from(u8::from(l < 0.04 || clear(d * (1.0 / l), l - 0.02)))
        };
        // first a few rays, and all of them only where those do not agree
        let part = |near: &[V3], rest: &[V3]| {
            let a: f32 = near.iter().map(|&q| seen(q)).sum();
            if a == 0.0 || a == near.len() as f32 {
                return a / near.len() as f32;
            }
            (a + rest.iter().map(|&q| seen(q)).sum::<f32>()) / (near.len() + rest.len()) as f32
        };
        // a near thing darkens more than a far one, in one smooth run, so that wide cells will do
        let rays = if fine { 32 } else { 24 };
        let free = |d: V3| ((traced.bvh.free(from, d, 0.001, 1.4) - 0.15) / 1.25).max(0.0);
        let open = around(face, rays).map(free).sum::<f32>() / rays as f32;

        let plan = &h.plan;
        let room = &plan.storeys[storey];
        let (mut lamps, mut own) = (0.0, 0.0);
        for l in &room.lamps {
            own += l.power;
            let d = l.at - p;
            let r2 = d.dot(d);
            let l_dir = d * (1.0 / r2.sqrt().max(1e-6));
            // shades and ceiling fittings throw most of their light downwards
            let shade = 0.4 + 0.6 * l_dir.y.max(0.0);
            let lit = l.power * shade * facing(n, l_dir) / (r2 + 0.3);
            if lit > FAINT {
                // a bulb has a size, or its shadows are cut with a knife
                let ball = |x: f32, y: f32, z: f32| l.at + v3(x, y, z) * 0.1;
                let half = |s: f32| {
                    let (a, b, c) = (0.94 * s, 0.33 * s, 0.82 * s);
                    [ball(0.0, s, 0.0), ball(a, -b, 0.0), ball(-a * 0.5, -b, c), ball(-a * 0.5, -b, -c)]
                };
                lamps += lit * part(&half(1.0), &half(-1.0));
            }
        }

        let sun = self.env.sun.unwrap_or((v3(0.0, 1.0, 0.0), V3::ZERO));
        let (mut panes, mut glazed) = (V3::ZERO, V3::ZERO);
        for w in &room.panes {
            let out = h.place.dir(w.out).norm();
            // a window to the sunny side lets in more than one to the shady side
            let day = self.env.ambient(out) + sun.1 * (out.dot(sun.0).max(0.0) * 0.3);
            let area = 4.0 * w.half[0] * w.half[1];
            glazed += day * area;
            let d = w.at - p;
            let r2 = d.dot(d);
            let l_dir = d * (1.0 / r2.sqrt().max(1e-6));
            // a disc of the same size: it stays finite right at the glass
            let lit = area * facing(n, l_dir) * l_dir.dot(w.out).max(0.0) / (PI * r2 + area);
            if lit * WINDOW > FAINT {
                let along = v3(w.out.z.abs(), 0.0, w.out.x.abs()) * w.half[0];
                let up = v3(0.0, w.half[1], 0.0);
                let on = |a: f32, b: f32| w.at + along * a + up * b;
                let near = [on(-0.66, -0.5), on(0.0, 0.5), on(0.66, -0.5)];
                panes += day * (lit * part(&near, &[on(-0.66, 0.5), on(0.0, -0.5), on(0.66, 0.5)]));
            }
        }

        // what has bounced around arrives from everywhere, but less into corners
        let floor = 4.0 * plan.half[0] * plan.half[1];
        let bounced = (WARM * own + glazed * (WINDOW * 0.3)) * (BOUNCE / floor.max(4.0));
        let arriving = WARM * lamps + panes * WINDOW + bounced * (0.15 + 0.85 * open);
        Spot { arriving, open: 0.3 + 0.7 * open }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn house() -> House {
        let lamp = Lamp { at: v3(0.0, 2.5, 0.0), power: 2.0 };
        let pane = Pane { at: v3(0.0, 1.8, 3.0), out: v3(0.0, 0.0, 1.0), half: [0.6, 0.6] };
        let storey = Storey { lamps: vec![lamp], panes: vec![pane] };
        let plan = Plan { half: [4.0, 3.0], base: 0.5, height: 2.8, margin: 0.15, storeys: vec![storey] };
        House::new(Arc::new(plan), Xf::translate(v3(10.0, 0.0, 0.0)))
    }

    fn noon() -> Env {
        Env::load(
            &crate::env::EnvSpec { what: "noon".into(), file: false, turn: 0.0, ev: 0.0, bg: true, line: 1 },
            std::path::Path::new("."),
        )
        .unwrap()
    }

    #[test]
    fn only_a_camera_inside_gets_room_light() {
        let houses = [house()];
        let env = noon();
        let rooms = Indoor::new(&houses, &env);
        let (floor, up) = (v3(10.0, 0.5, 0.0), v3(0.0, 1.0, 0.0));
        let lit = rooms.at(floor, up, v3(11.0, 2.0, 1.0), None).unwrap();
        assert!(lit.arriving.x > 0.05 && lit.arriving.x < 4.0, "{lit:?}");
        assert!(rooms.at(floor, up, v3(10.0, 2.0, 9.0), None).is_none());
        // the outer face of the wall is past the margin
        assert!(rooms.at(v3(14.3, 2.0, 0.0), up, v3(11.0, 2.0, 1.0), None).is_none());
    }

    #[test]
    fn a_board_over_the_floor_shades_it() {
        let houses = [house()];
        let env = noon();
        let (eye, up) = (v3(11.0, 2.0, 1.0), v3(0.0, 1.0, 0.0));
        let open = Indoor::new(&houses, &env).at(v3(10.0, 0.5, 0.0), up, eye, None).unwrap();
        let mut under = Indoor::new(&houses, &env);
        // stands in for the furniture that `over` would collect
        let y = 0.9;
        let c = [v3(9.0, y, -1.0), v3(11.0, y, -1.0), v3(11.0, y, 1.0), v3(9.0, y, 1.0)];
        let board = vec![[c[0], c[1], c[2]], [c[0], c[2], c[3]]];
        let kept = (0..SHARDS).map(|_| Lattice::default()).collect();
        under.traced[0] = OnceLock::from(Traced { bvh: Bvh::new(board), kept });
        let dark = under.at(v3(10.0, 0.5, 0.0), up, eye, None).unwrap();
        assert!(dark.open < open.open - 0.3, "{dark:?} {open:?}");
        assert!(dark.arriving.x < open.arriving.x * 0.5, "{dark:?} {open:?}");
    }
}
