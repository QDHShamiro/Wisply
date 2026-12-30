//! Will it print: closed surfaces, wall thickness, gaps at joints, overhangs, loose pieces,
//! size against the bed, best way up, material used.

use rayon::prelude::*;

use crate::math::{FastMap, v3};
use crate::pipeline::Model;

use super::solid::{P3, Sample, Solid, add, dot, len, mul, p3, sub};

#[derive(Clone, Debug)]
pub struct Options {
    pub resin: bool,
    /// bed width, bed depth, build height in mm
    pub bed: [f64; 3],
    /// mm
    pub nozzle: f64,
    pub infill: f64,
    /// kg/m3
    pub density: f64,
}

impl Default for Options {
    fn default() -> Options {
        Options { resin: false, bed: [220.0, 220.0, 250.0], nozzle: 0.4, infill: 0.2, density: 1240.0 }
    }
}

impl Options {
    /// thinnest wall that comes out: two lines of the nozzle, or what resin survives washing
    pub fn min_wall(&self) -> f64 {
        if self.resin { 0.6 } else { self.nozzle * 2.0 }
    }
    /// smallest gap that stays a gap
    pub fn min_gap(&self) -> f64 {
        if self.resin { 0.15 } else { 0.3 }
    }
}

#[derive(Clone, Debug)]
pub struct Spot {
    pub part: String,
    /// scene coordinates in m
    pub at: P3,
}

#[derive(Clone, Debug)]
pub struct Print {
    pub open_edges: usize,
    pub open_at: Option<Spot>,
    /// thinnest wall in mm
    pub wall: Option<(f64, Spot)>,
    /// smallest gap between parts that move against each other, mm, and the other part
    pub gap: Option<(f64, String, Spot)>,
    /// area hanging at more than 45 degrees, mm2
    pub overhang: f64,
    pub overhang_at: Option<Spot>,
    /// pieces that hang in the air: how far above the bed in mm
    pub floating: Vec<(f64, Spot)>,
    /// model width, depth, height in mm as written
    pub size: [f64; 3],
    /// some way up fits the bed
    pub fits: bool,
    /// how to turn it ("" = as written), with its overhang area in mm2 and height in mm
    pub turn: &'static str,
    pub turned_overhang: f64,
    pub turned_height: f64,
    /// cm3 of solid model
    pub volume: f64,
    /// filament: grams and metres of 1.75 mm; resin: grams of solid
    pub grams: f64,
    pub metres: f64,
    pub notes: Vec<String>,
}

/// Edges that are not shared by two triangles running opposite ways.
fn open_edges(model: &Model) -> (usize, Option<(usize, P3)>) {
    let mut total = 0;
    let mut first = None;
    for (ni, n) in model.nodes.iter().enumerate() {
        let mut ids: FastMap<(i64, i64, i64), u32> = FastMap::default();
        let mut at = Vec::new();
        let mut edges: Vec<(u32, u32, i32)> = Vec::new();
        for pr in model.prims(ni).iter() {
            for c in pr.mesh.idx.chunks_exact(3) {
                let t: [u32; 3] = std::array::from_fn(|k| {
                    let p = pr.mesh.pos[c[k] as usize] + n.pos;
                    *ids.entry(crate::mesh::qkey(p)).or_insert_with(|| {
                        at.push(p3(p));
                        at.len() as u32 - 1
                    })
                });
                for k in 0..3 {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    if a != b {
                        edges.push(if a < b { (a, b, 1) } else { (b, a, -1) });
                    }
                }
            }
        }
        edges.sort_unstable();
        for group in edges.chunk_by(|x, y| (x.0, x.1) == (y.0, y.1)) {
            if group.iter().map(|e| e.2).sum::<i32>() != 0 {
                total += 1;
                first = first.or(Some((ni, at[group[0].0 as usize])));
            }
        }
    }
    (total, first)
}

/// Samples of the surface that are on the outside of the union (not buried in another body).
pub fn outside(solid: &Solid, samples: Vec<Sample>) -> Vec<Sample> {
    let eps = solid.tol * 10.0;
    let keep: Vec<bool> =
        samples.par_iter().map_init(Vec::new, |buf, s| !solid.inside(add(s.p, mul(s.n, eps)), buf)).collect();
    samples.into_iter().zip(keep).filter_map(|(s, k)| k.then_some(s)).collect()
}

/// Thinnest place with some area to it: (thickness in m, sample).
fn thinnest_wall(solid: &Solid, surface: &[Sample]) -> Option<(f64, Sample)> {
    let eps = solid.tol * 10.0;
    let mut found: Vec<(f64, usize)> = surface
        .par_iter()
        .enumerate()
        .map_init(Vec::new, |buf, (i, s)| {
            let inward = mul(s.n, -1.0);
            let (t, tri) = solid.way_out(add(s.p, mul(inward, eps)), inward, buf)?;
            // only faces that look away from each other make a wall (not the two sides of a corner)
            (dot(solid.normal[tri as usize], s.n) < -0.7).then_some((t + eps, i))
        })
        .flatten()
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let total: f64 = surface.iter().map(|s| s.area).sum();
    let enough = 4e-6f64.min(total * 0.01);
    let mut area = 0.0;
    for &(t, i) in &found {
        area += surface[i].area;
        if area >= enough {
            return Some((t, surface[i]));
        }
    }
    found.last().map(|&(t, i)| (t, surface[i]))
}

/// Parts that move against each other, as groups: the closest they come.
fn joint_gap(model: &Model, solid: &Solid, surface: &[Sample]) -> Option<(f64, u32, u32, P3)> {
    let rig = crate::motion::Rig::of(model)?;
    let group: Vec<usize> = (0..model.nodes.len()).map(|i| rig.mover(i).map_or(0, |m| m + 1)).collect();
    let max = 0.002;
    let near: Vec<Option<(f64, u32, u32, P3)>> = surface
        .par_iter()
        .map(|s| {
            let node = solid.node[s.tri as usize];
            let mine = group[node as usize];
            // moving parts look at everything else; the rest is covered from their side
            if mine == 0 {
                return None;
            }
            let other = |i: usize| group[solid.node[i] as usize] != mine;
            let (d, tri) = solid.closest(s.p, max, other)?;
            // inside the other body: they overlap
            let into = dot(sub(s.p, solid.tri[tri as usize][0]), solid.normal[tri as usize]) < -solid.tol;
            Some((if into { 0.0 } else { d }, node, solid.node[tri as usize], s.p))
        })
        .collect();
    near.into_iter().flatten().min_by(|a, b| a.0.total_cmp(&b.0))
}

fn root(up: &[u32], mut x: u32) -> u32 {
    while up[x as usize] != x {
        x = up[x as usize];
    }
    x
}

fn join(up: &mut [u32], a: u32, b: u32) {
    let (a, b) = (root(up, a), root(up, b));
    if a != b {
        up[a.max(b) as usize] = a.min(b);
    }
}

const MAX_SHELLS: usize = 4000;

/// Bodies that neither reach the bed nor touch a body that does: (part, lowest point).
fn floating(solid: &Solid, samples: &[Sample]) -> Option<Vec<(u32, P3)>> {
    let shells = solid.shell.iter().map(|&s| s as usize + 1).max().unwrap_or(0);
    if shells > MAX_SHELLS {
        return None;
    }
    let touch = 5e-5;
    let mut up: Vec<u32> = (0..shells as u32).collect();
    // vertices and face points that lie on or in reach of another body
    let points = solid
        .tri
        .iter()
        .enumerate()
        .flat_map(|(i, t)| t.iter().map(move |&p| (p, i)))
        .chain(samples.iter().map(|s| (s.p, s.tri as usize)));
    for (p, tri) in points {
        let me = solid.shell[tri];
        for _ in 0..8 {
            let mine = root(&up, me);
            let Some((_, other)) = solid.closest(p, touch, |i| root(&up, solid.shell[i]) != mine) else { break };
            join(&mut up, me, solid.shell[other as usize]);
        }
    }
    // edges that run through another body's surface
    let mut hits = Vec::new();
    for (i, t) in solid.tri.iter().enumerate() {
        let me = solid.shell[i];
        for k in 0..3 {
            let e = sub(t[(k + 1) % 3], t[k]);
            let l = len(e);
            if l <= 0.0 {
                continue;
            }
            solid.hits(t[k], mul(e, 1.0 / l), (0.0, l), &mut hits);
            for h in &hits {
                join(&mut up, me, solid.shell[h.tri as usize]);
            }
        }
    }
    let mut low = vec![(f64::INFINITY, [0.0; 3], 0u32); shells];
    let mut volume = vec![0.0f64; shells];
    for (i, t) in solid.tri.iter().enumerate() {
        let s = solid.shell[i] as usize;
        volume[s] += dot(t[0], super::solid::cross(t[1], t[2]));
        for &p in t {
            if p[1] < low[s].0 {
                low[s] = (p[1], p, solid.node[i]);
            }
        }
    }
    // a body wholly inside another one touches nothing but is not loose
    for s in 0..shells {
        if volume[s] <= 0.0 || !low[s].0.is_finite() {
            continue;
        }
        solid.hits(low[s].1, [0.577_41, 0.577_29, 0.577_35], (0.0, f64::INFINITY), &mut hits);
        let mut winding: FastMap<u32, i32> = FastMap::default();
        for h in &hits {
            *winding.entry(solid.shell[h.tri as usize]).or_insert(0) += if h.exit { 1 } else { -1 };
        }
        let mut around: Vec<u32> = winding.into_iter().filter(|w| w.1 > 0 && w.0 != s as u32).map(|w| w.0).collect();
        around.sort_unstable();
        for o in around {
            join(&mut up, s as u32, o);
        }
    }
    let bed = solid.min()[1];
    let mut body = vec![(f64::INFINITY, [0.0; 3], 0u32); shells];
    for s in 0..shells {
        // inward facing shells are the walls of a cavity, not pieces
        if volume[s] > 0.0 {
            let r = root(&up, s as u32) as usize;
            if low[s].0 < body[r].0 {
                body[r] = low[s];
            }
        }
    }
    Some(body.into_iter().filter(|b| b.0.is_finite() && b.0 - bed > 2e-4).map(|b| (b.2, b.1)).collect())
}

const COS45: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// Area that hangs when `up` points to the sky (m2), and per part with its weighted middle.
fn overhang(solid: &Solid, surface: &[Sample], up: P3) -> (f64, Vec<(f64, P3)>) {
    let floor = solid.tri.iter().flatten().map(|&p| dot(p, up)).fold(f64::INFINITY, f64::min);
    let mut per = vec![(0.0, [0.0; 3]); solid.pieces.len()];
    let mut total = 0.0;
    for s in surface {
        if dot(s.n, up) < -(COS45 + 0.01) && dot(s.p, up) - floor > 3e-4 {
            total += s.area;
            let e = &mut per[solid.node[s.tri as usize] as usize];
            e.0 += s.area;
            e.1 = add(e.1, mul(s.p, s.area));
        }
    }
    (total, per)
}

const TURNS: [(&str, P3); 6] = [
    ("", [0.0, 1.0, 0.0]),
    ("rotate 180 about x", [0.0, -1.0, 0.0]),
    ("rotate 90 about z", [1.0, 0.0, 0.0]),
    ("rotate -90 about z", [-1.0, 0.0, 0.0]),
    ("rotate -90 about x", [0.0, 0.0, 1.0]),
    ("rotate 90 about x", [0.0, 0.0, -1.0]),
];

pub fn run(model: &Model, solid: &Solid, o: &Options) -> Print {
    let shift = p3(model.shift);
    let name = |n: u32| solid.pieces.get(n as usize).map(|p| p.name.clone()).unwrap_or_default();
    let spot = |n: u32, p: P3| Spot { part: name(n), at: sub(p, shift) };
    let mut notes = Vec::new();
    let (open, open_first) = open_edges(model);
    let samples = solid.samples(solid.size / 250.0, 60_000);
    let surface = outside(solid, samples);

    let wall = thinnest_wall(solid, &surface).map(|(t, s)| (t * 1000.0, spot(solid.node[s.tri as usize], s.p)));
    let gap = joint_gap(model, solid, &surface).map(|(d, a, b, p)| (d * 1000.0, name(b), spot(a, p)));

    let (area, per) = overhang(solid, &surface, [0.0, 1.0, 0.0]);
    let worst =
        (0..per.len()).filter(|&i| per[i].0 > 0.0).max_by(|&a, &b| per[a].0.total_cmp(&per[b].0).then(b.cmp(&a)));
    let overhang_at = worst.map(|i| spot(i as u32, mul(per[i].1, 1.0 / per[i].0)));

    let coarse = solid.samples(solid.size / 60.0, 8_000);
    let loose = floating(solid, &coarse).unwrap_or_else(|| {
        notes.push("too many separate bodies to look for loose ones".into());
        Vec::new()
    });
    let floor = solid.min()[1];
    let floating: Vec<(f64, Spot)> = loose.into_iter().map(|(n, p)| ((p[1] - floor) * 1000.0, spot(n, p))).collect();

    let extent = sub(solid.max(), solid.min()).map(|v| (v * 1000.0).max(0.0));
    let size = [extent[0], extent[2], extent[1]];
    let fits_way = |up: P3| {
        let a = (0..3).find(|&a| up[a] != 0.0).unwrap_or(1);
        let (u, v) = (extent[(a + 1) % 3], extent[(a + 2) % 3]);
        let [bx, by, bz] = o.bed;
        let slack = 1e-3;
        extent[a] <= bz + slack && ((u <= bx + slack && v <= by + slack) || (v <= bx + slack && u <= by + slack))
    };
    let mut best: Option<(f64, f64, &'static str)> = None;
    for (turn, up) in TURNS {
        if !fits_way(up) {
            continue;
        }
        let a = (0..3).find(|&a| up[a] != 0.0).unwrap_or(1);
        let (hang, height) = (overhang(solid, &surface, up).0 * 1e6, extent[a]);
        // a clearly smaller overhang, else a clearly lower print
        let better = best.is_none_or(|(h, t, _)| hang < h * 0.95 - 1.0 || (hang <= h * 1.05 + 1.0 && height < t * 0.8));
        if better {
            best = Some((hang, height, turn));
        }
    }
    let fits = best.is_some();
    let (turned_overhang, turned_height, turn) = best.unwrap_or((area * 1e6, extent[1], ""));

    let volume = super::stand::mass(solid, |_| 1.0).volume;
    // walls of three lines and the infill inside them
    let shell = if o.resin {
        1.0
    } else {
        (surface.iter().map(|s| s.area).sum::<f64>() * 3.0 * o.nozzle / 1000.0 / volume.max(1e-15)).min(1.0)
    };
    let used = volume * (shell + (1.0 - shell) * o.infill);
    let filament = std::f64::consts::PI * (0.001_75f64 / 2.0).powi(2);
    Print {
        open_edges: open,
        open_at: open_first.map(|(n, p)| spot(n as u32, p)),
        wall,
        gap,
        overhang: area * 1e6,
        overhang_at,
        floating,
        size,
        fits,
        turn,
        turned_overhang,
        turned_height,
        volume: volume * 1e6,
        grams: used * o.density * 1000.0,
        metres: if o.resin { 0.0 } else { used / filament },
        notes,
    }
}

/// Places in model space as the `at x y z` of a scene line.
pub fn place(p: P3) -> String {
    let v = v3(p[0] as f32, p[1] as f32, p[2] as f32);
    let f = |x: f32| {
        let s = format!("{x:.3}");
        let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
        if s == "-0" { "0".into() } else { s }
    };
    format!("{} {} {}", f(v.x), f(v.y), f(v.z))
}
