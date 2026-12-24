//! The steps of `stairs` and the hole they need in the floor above.

use super::RoomSpec;
use super::f;
use super::house::{Flights, Rect, Stairs};

/// Head room a stair needs under the ceiling.
const HEAD: f32 = 2.0;
const TREAD: f32 = 0.26;
const RISE: f32 = 0.19;

/// The steps of one stair as (plan, top height), from the floor of its storey.
pub(super) fn steps(r: &RoomSpec, s: &Stairs, rise: f32) -> Result<Vec<(Rect, f32)>, String> {
    let n = ((rise / RISE).ceil() as usize).clamp(3, 60);
    let step = rise / n as f32;
    let (t, w) = (TREAD, s.width);
    let treads = n - 1;
    // (u0, u1, v0, v1, level): u runs along the first wall from the corner, v away from it
    let mut list: Vec<(f32, f32, f32, f32, usize)> = Vec::new();
    match s.kind {
        Flights::Straight => {
            for i in 0..treads {
                list.push((i as f32 * t, (i + 1) as f32 * t, 0.0, w, i + 1));
            }
        }
        Flights::L | Flights::U => {
            // one of the treads is the landing
            let m1 = (treads - 1) / 2;
            let m2 = treads - 1 - m1;
            for i in 1..=m1 {
                let back = (m1 - i) as f32 * t;
                list.push(if s.kind == Flights::L {
                    (0.0, w, w + back, w + back + t, i)
                } else {
                    (w + back, w + back + t, w, 2.0 * w, i)
                });
            }
            list.push((0.0, w, 0.0, if s.kind == Flights::L { w } else { 2.0 * w }, m1 + 1));
            for j in 1..=m2 {
                let at = w + (j - 1) as f32 * t;
                list.push((at, at + t, 0.0, w, m1 + 1 + j));
            }
        }
    }
    let (u, v) = list.iter().fold((0.0f32, 0.0f32), |a, b| (a.0.max(b.1), a.1.max(b.3)));
    let (long, across) = if s.along_x { (r.w, r.d) } else { (r.d, r.w) };
    if u > long + 1e-4 || v > across + 1e-4 {
        return Err(format!("the stairs need {} x {} m, the room has {} x {} m", f(u), f(v), f(long), f(across)));
    }
    let (cx, cz) = s.corner;
    Ok(list
        .into_iter()
        .map(|(u0, u1, v0, v1, level)| {
            // from the corner into the room
            let span = |side: f32, half: f32, a: f32, b: f32| {
                if side < 0.0 { (-half + a, -half + b) } else { (half - b, half - a) }
            };
            let ((x0, x1), (z0, z1)) = if s.along_x {
                (span(cx, r.w / 2.0, u0, u1), span(cz, r.d / 2.0, v0, v1))
            } else {
                (span(cx, r.w / 2.0, v0, v1), span(cz, r.d / 2.0, u0, u1))
            };
            ([x0, x1, z0, z1], level as f32 * step)
        })
        .collect())
}

/// The hole the steps need in the floor above a storey of height `h`.
pub(super) fn hole(steps: &[(Rect, f32)], h: f32) -> Option<Rect> {
    steps
        .iter()
        .filter(|s| s.1 + HEAD > h)
        .map(|s| s.0)
        .reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].max(b[3])])
}
