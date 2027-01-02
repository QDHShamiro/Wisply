//! Layers that stand in 3D: where they show and which one is in front.

use motion_core::space::dot;
use motion_core::{Clip, Plane, View};

use crate::shutter::Place;

pub const UNIFORM_BYTES: u64 = 160;

/// The plane of clip `c` for its 2D placement `p` at local time `local`.
pub fn plane(c: &Clip, p: &Place, local: f64, canvas: (u32, u32), scale: f64) -> Plane {
    let tr = &c.transform;
    let turn = c.animate.pose(local, c.duration).turn;
    Plane::new(
        [p.center[0] - f64::from(canvas.0) / 2.0, p.center[1] - f64::from(canvas.1) / 2.0, tr.z.at(local) * scale],
        p.size,
        [(tr.anchor_x.at(local) - 0.5) * p.size[0], (tr.anchor_y.at(local) - 0.5) * p.size[1]],
        p.rot,
        [tr.rotation_x.at(local) + turn[0], tr.rotation_y.at(local) + turn[1]],
        tr.thickness.at(local).max(0.0) * scale,
    )
}

/// The corners on the canvas, in pixels. `None` when one is behind the camera.
pub fn corners(plane: &Plane, view: &View, canvas: (u32, u32)) -> Option<Vec<[f64; 2]>> {
    let mid = [f64::from(canvas.0) / 2.0, f64::from(canvas.1) / 2.0];
    let at = |p| view.shows(p).map(|(q, _)| [q[0] + mid[0], q[1] + mid[1]]);
    plane.corners().into_iter().map(at).collect()
}

pub fn travel(a: &Option<Vec<[f64; 2]>>, b: &Option<Vec<[f64; 2]>>) -> f64 {
    let (Some(a), Some(b)) = (a, b) else { return 0.0 };
    a.iter().zip(b).map(|(p, q)| (p[0] - q[0]).hypot(p[1] - q[1])).fold(0.0, f64::max)
}

/// The pixels the points cover, cut to the canvas: x, y, width, height.
/// `None` when nothing of them shows.
pub fn area(points: &[[f64; 2]], canvas: (u32, u32)) -> Option<[u32; 4]> {
    let span = |i: usize, max: u32| {
        let lo = points.iter().map(|p| p[i]).fold(f64::MAX, f64::min) - 2.0;
        let hi = points.iter().map(|p| p[i]).fold(f64::MIN, f64::max) + 2.0;
        let (lo, hi) = (lo.floor().clamp(0.0, f64::from(max)), hi.ceil().clamp(0.0, f64::from(max)));
        (hi > lo).then_some((lo as u32, (hi - lo) as u32))
    };
    let ((x, w), (y, h)) = (span(0, canvas.0)?, span(1, canvas.1)?);
    Some([x, y, w, h])
}

/// Slices that make a thick layer look solid: one for about every pixel its
/// back shows beside its front.
pub fn slices(corners: &Option<Vec<[f64; 2]>>, thick: f64) -> f64 {
    if thick <= 0.0 {
        return 0.0;
    }
    let Some(c) = corners else { return 64.0 };
    let apart = (0..4).map(|i| (c[i][0] - c[i + 4][0]).hypot(c[i][1] - c[i + 4][1])).fold(0.0, f64::max);
    apart.ceil().clamp(1.0, 96.0)
}

pub fn uniform(
    p: &Plane,
    v: &View,
    canvas: (u32, u32),
    (opacity, crop, slices): (f64, [f64; 4], f64),
    side: Option<[f32; 4]>,
) -> [f32; 40] {
    let side = side.map_or([0.0; 4], |s| [s[0], s[1], s[2], 1.0]);
    let rows = [
        [v.eye[0], v.eye[1], v.eye[2], slices],
        [v.right[0], v.right[1], v.right[2], v.focal],
        [v.down[0], v.down[1], v.down[2], opacity.clamp(0.0, 1.0)],
        [v.back[0], v.back[1], v.back[2], p.thick],
        [p.mid[0], p.mid[1], p.mid[2], p.size[0]],
        [p.u[0], p.u[1], p.u[2], p.size[1]],
        [p.v[0], p.v[1], p.v[2], v.light],
        crop,
        side.map(f64::from),
        [f64::from(canvas.0), f64::from(canvas.1), 0.0, 0.0],
    ];
    let mut out = [0.0; 40];
    for (o, v) in out.iter_mut().zip(rows.iter().flatten()) {
        *o = *v as f32;
    }
    out
}

/// True when `a` has to be drawn after `b`, seen from the camera.
fn before(a: &Plane, b: &Plane, v: &View) -> bool {
    let gap = |p: &Plane, q: &Plane| dot([0, 1, 2].map(|i| p.mid[i] - q.mid[i]), q.n);
    let near = |p: &Plane, q: &Plane| {
        let eye = dot([0, 1, 2].map(|i| v.eye[i] - q.mid[i]), q.n);
        gap(p, q) * eye.signum() > 0.05
    };
    if gap(a, b).abs() <= 0.05 && gap(b, a).abs() <= 0.05 {
        return false;
    }
    match (near(a, b), near(b, a)) {
        (true, false) => true,
        (false, true) => false,
        _ => {
            let far = |p: &Plane| dot([0, 1, 2].map(|i| v.eye[i] - p.mid[i]), v.back);
            far(a) < far(b) - 0.05
        }
    }
}

/// Draw order of layers that follow each other: far ones first. Layers in
/// the same plane keep their order.
pub fn order(planes: &[Plane], view: &View) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for (i, p) in planes.iter().enumerate() {
        let mut at = out.len();
        while at > 0 && before(&planes[out[at - 1]], p, view) {
            at -= 1;
        }
        out.insert(at, i);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use motion_core::{Anim, Camera};

    fn flat(x: f64, z: f64, turn: f64) -> Plane {
        Plane::new([x, 0.0, z], [200.0, 200.0], [0.0; 2], 0.0, [0.0, turn], 0.0)
    }

    fn from(orbit: f64) -> View {
        Camera { orbit: Anim::Const(orbit), ..Camera::default() }.view(0.0, 1080.0, 1.0)
    }

    #[test]
    fn near_layers_are_drawn_last() {
        let list = [flat(0.0, 100.0, 0.0), flat(0.0, -300.0, 0.0), flat(0.0, 0.0, 0.0)];
        assert_eq!(order(&list, &from(0.0)), [1, 2, 0]);
        assert_eq!(order(&list, &from(180.0)), [0, 2, 1]);
    }

    #[test]
    fn layers_in_one_plane_keep_their_order() {
        let list = [flat(0.0, 0.0, 0.0), flat(-400.0, 0.0, 0.0), flat(400.0, 0.0, 0.0)];
        for orbit in [-60.0, 0.0, 60.0] {
            assert_eq!(order(&list, &from(orbit)), [0, 1, 2], "{orbit}");
        }
    }

    #[test]
    fn the_faces_of_a_box_you_see_are_drawn_last() {
        let list = [flat(0.0, 100.0, 0.0), flat(100.0, 0.0, 90.0), flat(0.0, -100.0, 180.0), flat(-100.0, 0.0, -90.0)];
        for (orbit, seen) in [(30.0, [0, 1]), (80.0, [0, 1]), (120.0, [1, 2]), (-40.0, [0, 3])] {
            let mut last = order(&list, &from(orbit))[2..].to_vec();
            last.sort();
            assert_eq!(last, seen, "{orbit}");
        }
    }

    #[test]
    fn the_area_stays_on_the_canvas() {
        let c = corners(&flat(0.0, 0.0, 0.0), &from(0.0), (1920, 1080)).unwrap();
        assert_eq!(area(&c, (1920, 1080)), Some([858, 438, 204, 204]));
        let gone = corners(&flat(5000.0, 0.0, 0.0), &from(0.0), (1920, 1080)).unwrap();
        assert_eq!(area(&gone, (1920, 1080)), None);
        assert_eq!(slices(&Some(c), 0.0), 0.0);
    }
}
