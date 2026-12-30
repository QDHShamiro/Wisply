//! Young bodies come out of the morphs with knees a finger wide outside the line from thigh to
//! ankle; in anything that shows the leg this reads as bags or bow legs.

use crate::math::{V3, v3};

/// Slices a leg is measured in, from the ankle to the middle of the thigh.
const N: usize = 10;

/// Moves the slices of each leg level so that their middles run straight from the thigh to the
/// ankle, seen from the front and, for a leg that needed it, from the side too. `chains` holds
/// per side hip, knee, ankle and the share every vertex has in that leg. Returns per side where
/// the knee joint belongs (x, z) if the leg was moved: a joint off the line would bend a standing
/// leg.
pub(super) fn straighten(pos: &mut [V3], chains: &[([V3; 3], Vec<f32>, Vec<bool>)]) -> Vec<Option<(f32, f32)>> {
    let mut joints = vec![None; chains.len()];
    for (([hip, knee, ankle], share, body), joint) in chains.iter().zip(&mut joints) {
        let (y0, y1) = (ankle.y, (hip.y + knee.y) * 0.5);
        if y1 - y0 <= 1e-4 {
            continue;
        }
        let step = (y1 - y0) / N as f32;
        let mut span = [[(f32::MAX, f32::MIN); 2]; N];
        let leg = pos.iter().zip(share).zip(body).filter(|((p, w), b)| **b && **w > 0.5 && p.y >= y0 && p.y <= y1);
        for ((p, _), _) in leg {
            let k = (((p.y - y0) / step) as usize).min(N - 1);
            for (s, v) in span[k].iter_mut().zip([p.x, p.z]) {
                *s = (s.0.min(v), s.1.max(v));
            }
        }
        if span.iter().any(|s| s[0].0 > s[0].1) {
            continue;
        }
        // how far each slice middle lies off the line from the first to the last
        let off = [0, 1].map(|axis| {
            let mid = span.map(|s| (s[axis].0 + s[axis].1) * 0.5);
            let off: [f32; N] =
                std::array::from_fn(|k| mid[k] - mid[0] - (mid[N - 1] - mid[0]) * k as f32 / (N - 1) as f32);
            off
        });
        // grown legs are straight enough; a small rest is how legs are
        if off[0].iter().all(|o| o.abs() < 0.025 * (y1 - y0)) {
            continue;
        }
        let part = (hip.y - knee.y) / (hip.y - ankle.y);
        *joint = Some((hip.x + (ankle.x - hip.x) * part, hip.z + (ankle.z - hip.z) * part));
        for (p, &w) in pos.iter_mut().zip(share) {
            let t = ((p.y - y0) / step - 0.5).clamp(0.0, (N - 1) as f32);
            let k = (t as usize).min(N - 2);
            let o = off.map(|off| off[k] + (off[k + 1] - off[k]) * (t - k as f32));
            *p += v3(-o[0] * w, 0.0, -o[1] * w);
        }
    }
    joints
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_leg_with_an_outward_knee_gets_straight_and_a_straight_one_stays() {
        let leg = [v3(0.1, 1.0, 0.0), v3(0.15, 0.5, 0.0), v3(0.2, 0.0, 0.0)];
        // two rails along a leg that bulges by `bend` at the knee
        let rails = |bend: f32| -> Vec<V3> {
            (0..=60)
                .flat_map(|i| {
                    let y = 0.75 * i as f32 / 60.0;
                    let x = 0.2 - 0.1 * y + bend * (1.0 - (y - 0.4).abs() / 0.4).max(0.0);
                    [v3(x - 0.03, y, 0.0), v3(x + 0.03, y, 0.0)]
                })
                .collect()
        };
        let worst = |p: &[V3]| p.iter().map(|q| ((q.x - (0.2 - 0.1 * q.y)).abs() - 0.03).abs()).fold(0.0, f32::max);
        let mut bent = rails(0.06);
        let share = vec![1.0; bent.len()];
        let joints = straighten(&mut bent, &[(leg, share.clone(), vec![true; share.len()])]);
        assert!((joints[0].unwrap().0 - 0.15).abs() < 1e-5);
        assert!(worst(&bent) < 0.02, "{}", worst(&bent));
        let mut straight = rails(0.0);
        assert_eq!(straighten(&mut straight, &[(leg, share.clone(), vec![true; share.len()])]), [None]);
        assert!(straight.iter().zip(rails(0.0)).all(|(a, b)| a.x == b.x));
    }
}
