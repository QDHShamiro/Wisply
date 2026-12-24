//! What the `creature` line can add to any kind: horns and a row of back spikes.

use super::parts;
use super::sculpt::{Paint, Sculpt};
use crate::math::{V3, v3};
use crate::mesh::Mesh;

/// Two horns sweeping back from the top of the skull; `size` 1 = about one head length.
pub(super) fn horns(s: &mut Sculpt, size: f32) {
    let Some((h, bone)) = s.head else { return };
    if size <= 0.01 {
        return;
    }
    let mut m = Mesh::default();
    for sx in [1.0f32, -1.0] {
        let root = h.p(0.16, 0.02, sx * 0.09);
        let out = (v3(sx * 0.45, 0.0, 0.0) + h.u * 0.9).norm();
        let base = s.hit(root, out, h.len).unwrap_or(root) - out * h.d(0.05);
        let len = h.d(0.8) * size;
        let mid = base + (h.u * 0.55 - h.f * 0.45 + v3(sx * 0.2, 0.0, 0.0)) * len;
        let tip = base + (h.u * 0.45 - h.f * 1.05 + v3(sx * 0.32, 0.0, 0.0)) * len;
        m.append(&parts::thorn(base, mid, tip, h.d(0.065) * size.sqrt(), 7, 7));
    }
    s.shell("horns", m, Paint::Horn, Some(bone));
}

/// Flat pointed scales along the ridge of the back; `size` 1 = 0.8 of the body's half height.
pub(super) fn crest(s: &mut Sculpt, size: f32) {
    if size <= 0.01 || s.spine.len() < 2 {
        return;
    }
    let spine = s.spine.clone();
    let mut m = Mesh::default();
    let up = v3(0.0, 1.0, 0.0);
    let mut walked = 0.0f32;
    let mut count = 0;
    for w in spine.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = (b.0 - a.0).len();
        let dir = (b.0 - a.0) / len.max(1e-6);
        while count < 60 {
            let t = walked / len.max(1e-6);
            if t > 1.0 {
                break;
            }
            let c = a.0.lerp(b.0, t);
            let r = a.1 + (b.1 - a.1) * t;
            let tall = size * r.max(0.03) * 0.62;
            walked += (tall * 1.05).max(0.06);
            let Some(top) = s.hit(c, up, r * 4.0 + 0.5) else { continue };
            // the spine list runs from the tail to the head: spikes lean towards the tail
            let back: V3 = -dir;
            let base = top - up * (0.3 * tall);
            let tip = top + up * tall + back * (0.75 * tall);
            let mid = top + up * (0.75 * tall);
            let path: Vec<(V3, f32, f32)> = (0..=3)
                .map(|i| {
                    let f = i as f32 / 3.0;
                    let p = base.lerp(mid, f).lerp(mid.lerp(tip, f), f);
                    let k = (1.0 - f).powf(0.8).max(0.04);
                    (p, tall * 0.12 * k, tall * 0.45 * k)
                })
                .collect();
            m.append(&parts::tube(&path, 4, Some(v3(1.0, 0.0, 0.0))));
            count += 1;
        }
        walked -= len;
        walked = walked.max(0.0);
    }
    s.shell("spikes", m, Paint::Mark, None);
}
