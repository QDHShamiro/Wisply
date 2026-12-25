//! The size a comment near the top asks for. A model a tenth or a quarter off is pressed to it where no shape
//! suffers: all three sizes off alike, or one side of a model whose round things run along that side.

use crate::math::{Aabb, V3, v3};
use crate::motion::Drive;
use crate::scene::{Body, Prim, Scene};

/// Less than this beside the asked size was meant roughly, more than that is another model.
const OFF: (f32, f32) = (0.06, 0.35);
/// A thing this small beside the whole side only moves, it keeps its shape.
const SMALL: f32 = 0.08;

/// Presses the model to the size line `text` asks for. Returns what was done.
pub fn fit(scene: &mut Scene, text: &str) -> Option<String> {
    let bodies = || scene.parts.iter().flat_map(|p| &p.bodies);
    let other = !scene.humans.is_empty() || !scene.creatures.is_empty() || !scene.photos.is_empty();
    if other || scene.world || !scene.decals.is_empty() || scene.parts.iter().any(|p| p.of.is_some()) {
        return None;
    }
    if bodies().any(|b| b.gear.is_some() || matches!(b.prim, Prim::Mesh(_)) || !b.copies.iter().all(square)) {
        return None;
    }
    let (line, ways) = crate::faults::asked_in(text)?;
    let mut all = Aabb::EMPTY;
    for b in bodies().filter(|b| b.op == crate::scene::Op::Add) {
        let own = b.prim.local_bounds();
        all = b.copies.iter().fold(all, |a, c| a.union(&own.transform(c)));
    }
    if all.is_empty() {
        return None;
    }
    let got = all.size().arr();
    // factor per side that is off, 1 where it is right or not asked
    let factors = |want: &[Option<f32>; 3]| {
        [0, 1, 2].map(|k| match want[k] {
            Some(w) if got[k] > 1e-4 && crate::faults::is_off(want, &got, k) => w / got[k],
            _ => 1.0,
        })
    };
    let worst = |f: &[f32; 3]| f.iter().map(|f| (f - 1.0).abs()).fold(0.0, f32::max);
    let want = ways.iter().min_by(|a, b| worst(&factors(a)).total_cmp(&worst(&factors(b))))?;
    let f = factors(want);
    if !(OFF.0..=OFF.1).contains(&worst(&f)) {
        return None;
    }
    let asked: Vec<usize> = (0..3).filter(|&k| want[k].is_some()).collect();
    let alike = asked.len() == 3 && asked.iter().all(|&k| (f[k] / f[asked[0]] - 1.0).abs() < 0.025);
    let s = if alike {
        V3::splat((f[0] * f[1] * f[2]).cbrt())
    } else {
        let mut one = (0..3).filter(|&k| f[k] != 1.0);
        let (Some(k), None) = (one.next(), one.next()) else { return None };
        if !bodies().all(|b| stretches(b, k, got[k])) {
            return None;
        }
        let mut s = [1.0; 3];
        s[k] = f[k];
        v3(s[0], s[1], s[2])
    };
    let mid = all.center();
    let foot = v3(mid.x, all.min.y, mid.z);
    let at = |p: V3| foot + (p - foot).mul(s);
    for part in &mut scene.parts {
        part.pivot = part.pivot.map(at);
        for b in &mut part.bodies {
            let own = b.prim.local_bounds();
            for c in &mut b.copies {
                let size = own.transform(c).size().arr();
                if !alike && (0..3).any(|k| s.arr()[k] != 1.0 && size[k] < got[k] * SMALL) {
                    let centre = c.apply(own.center());
                    c.t += at(centre) - centre;
                } else {
                    for (row, k) in c.m.iter_mut().zip(s.arr()) {
                        row.iter_mut().for_each(|v| *v *= k);
                    }
                    c.t = at(c.t);
                }
            }
        }
    }
    for j in &mut scene.motion.joints {
        j.at = at(j.at);
        let way = j.axis.mul(s).len();
        if let (true, Drive::To { from, to, .. }) = (j.slide, &mut j.drive) {
            (*from, *to) = (*from * way, *to * way);
        }
    }
    let r = |v: f32| crate::lang::fmt_num((v * 1000.0).round() / 1000.0);
    let list: Vec<String> = (0..3)
        .filter(|&k| f[k] != 1.0)
        .map(|k| format!("{} {} -> {}", ["w", "h", "d"][k], r(got[k]), r(want[k].unwrap_or(0.0))))
        .collect();
    let how = if alike { "all scaled" } else { "stretched" };
    Some(format!("size of line {}: {how}, {}", line + 1, list.join(", ")))
}

/// Turned by right angles only.
pub(crate) fn square(x: &crate::math::Xf) -> bool {
    let row = |r: &[f32; 3]| {
        let big = r.iter().fold(0.0f32, |a, v| a.max(v.abs()));
        r.iter().filter(|v| v.abs() > big * 1e-3).count() <= 1
    };
    x.m.iter().all(row)
}

/// May this body be longer along world axis `k`: flat-sided, round along `k`, or small.
fn stretches(b: &Body, k: usize, side: f32) -> bool {
    let own = b.prim.local_bounds();
    b.copies.iter().all(|c| {
        // the axis of the shape that points along k
        let j = (0..3).max_by(|&a, &z| c.m[k][a].abs().total_cmp(&c.m[k][z].abs())).unwrap_or(1);
        let fits = match b.prim {
            Prim::Box { .. } | Prim::Wedge { .. } | Prim::Plane { .. } => true,
            Prim::Cyl { .. } | Prim::Cone { .. } | Prim::Tube { .. } | Prim::Lathe { .. } => j == 1,
            Prim::Ext { .. } => j == 2,
            _ => false,
        };
        fits || own.transform(c).size().arr()[k] < side * SMALL
    })
}
