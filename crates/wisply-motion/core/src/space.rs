//! 3D: the camera of a video or scene and layers that stand in depth.
//! Space is measured in canvas pixels from the middle: x right, y down,
//! z towards the viewer. The camera at rest shows z = 0 exactly like 2D.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::anim::Anim;
use crate::model::{Clip, Track};
use crate::validate::outside;

/// The camera. It circles round the point it looks at. Keyframe times are
/// seconds from the start of the video or scene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Camera {
    /// The point it looks at, in canvas pixels from the middle.
    #[serde(default, skip_serializing_if = "zero")]
    pub x: Anim,
    /// Down is positive.
    #[serde(default, skip_serializing_if = "zero")]
    pub y: Anim,
    /// Depth of the point it looks at. Negative flies into the picture.
    #[serde(default, skip_serializing_if = "zero")]
    pub z: Anim,
    /// Degrees round the point sideways, positive = seen from the right.
    #[serde(default, skip_serializing_if = "zero")]
    pub orbit: Anim,
    /// Degrees up, positive = seen from above.
    #[serde(default, skip_serializing_if = "zero")]
    pub tilt: Anim,
    /// Turns the picture clockwise, in degrees.
    #[serde(default, skip_serializing_if = "zero")]
    pub roll: Anim,
    /// How close it stands: 1 shows the whole canvas, 2 half of it.
    #[serde(default = "Anim::one", skip_serializing_if = "one")]
    pub zoom: Anim,
    /// Angle of view in degrees: 15 looks flat, 90 has strong depth.
    #[serde(default = "lens", skip_serializing_if = "is_lens")]
    pub lens: Anim,
    /// Blur of what is out of focus, in pixels. 0 = all sharp, 20 is strong.
    #[serde(default, skip_serializing_if = "zero")]
    pub blur: Anim,
    /// Depth that is sharp, relative to the point it looks at.
    #[serde(default, skip_serializing_if = "zero")]
    pub focus: Anim,
    /// How much darker layers get that turn away from the light, 0 to 1.
    #[serde(default, skip_serializing_if = "zero")]
    pub light: Anim,
}

fn zero(a: &Anim) -> bool {
    a.is_const(0.0)
}
fn one(a: &Anim) -> bool {
    a.is_const(1.0)
}
fn lens() -> Anim {
    Anim::Const(40.0)
}
fn is_lens(a: &Anim) -> bool {
    a.is_const(40.0)
}

impl Default for Camera {
    fn default() -> Self {
        let still = || Anim::Const(0.0);
        Camera {
            x: still(),
            y: still(),
            z: still(),
            orbit: still(),
            tilt: still(),
            roll: still(),
            zoom: Anim::one(),
            lens: lens(),
            blur: still(),
            focus: still(),
            light: still(),
        }
    }
}

pub type V3 = [f64; 3];

pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sum(a: V3, k: f64, b: V3, n: f64) -> V3 {
    [0, 1, 2].map(|i| a[i] * k + b[i] * n)
}

/// Where the camera stands at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub eye: V3,
    pub right: V3,
    pub down: V3,
    /// From the point it looks at towards the camera.
    pub back: V3,
    /// Distance at which one unit is one pixel.
    pub focal: f64,
    pub blur: f64,
    /// Distance from the camera that is sharp.
    pub sharp: f64,
    pub light: f64,
}

impl Camera {
    pub const FIELDS: [&'static str; 11] =
        ["x", "y", "z", "orbit", "tilt", "roll", "zoom", "lens", "blur", "focus", "light"];

    pub fn fields_mut(&mut self) -> [&mut Anim; 11] {
        [
            &mut self.x,
            &mut self.y,
            &mut self.z,
            &mut self.orbit,
            &mut self.tilt,
            &mut self.roll,
            &mut self.zoom,
            &mut self.lens,
            &mut self.blur,
            &mut self.focus,
            &mut self.light,
        ]
    }

    fn fields(&self) -> [&Anim; 11] {
        [
            &self.x,
            &self.y,
            &self.z,
            &self.orbit,
            &self.tilt,
            &self.roll,
            &self.zoom,
            &self.lens,
            &self.blur,
            &self.focus,
            &self.light,
        ]
    }

    pub fn field_mut(&mut self, name: &str) -> Option<&mut Anim> {
        let i = Self::FIELDS.iter().position(|f| *f == name)?;
        self.fields_mut().into_iter().nth(i)
    }

    pub fn is_animated(&self) -> bool {
        self.fields().into_iter().any(Anim::is_animated)
    }

    /// The camera at `t` for a canvas `height` pixels high, drawn at `scale`.
    pub fn view(&self, t: f64, height: f64, scale: f64) -> View {
        let focal = height / 2.0 / (self.lens.at(t).clamp(1.0, 150.0) / 2.0).to_radians().tan();
        let far = focal / self.zoom.at(t).max(0.01);
        let (so, co) = self.orbit.at(t).to_radians().sin_cos();
        let (st, ct) = self.tilt.at(t).to_radians().sin_cos();
        let (sr, cr) = self.roll.at(t).to_radians().sin_cos();
        let back = [so * ct, -st, co * ct];
        let side = [co, 0.0, -so];
        let low = [so * st, ct, co * st];
        let at = [self.x.at(t) * scale, self.y.at(t) * scale, self.z.at(t) * scale];
        View {
            eye: sum(at, 1.0, back, far),
            right: sum(side, cr, low, -sr),
            down: sum(side, sr, low, cr),
            back,
            focal,
            blur: self.blur.at(t).max(0.0) * scale,
            sharp: far - self.focus.at(t) * scale,
            light: self.light.at(t).clamp(0.0, 1.0),
        }
    }

    pub fn problems(&self) -> Vec<String> {
        let far = (-1e6, 1e6, "canvas pixels");
        let turn = (-1e5, 1e5, "degrees");
        let limits = [
            far,
            far,
            far,
            turn,
            turn,
            turn,
            (0.01, 1000.0, "1 shows the whole canvas"),
            (1.0, 150.0, "degrees, 40 is normal"),
            (0.0, 300.0, "pixels, 20 is strong"),
            far,
            (0.0, 1.0, "0 is off"),
        ];
        let all = Self::FIELDS.iter().zip(self.fields()).zip(limits);
        all.filter_map(|((name, a), (lo, hi, hint))| {
            let v = outside(a, lo, hi)?;
            Some(format!("camera.{name} is {v}; use a number from {lo} to {hi} ({hint})"))
        })
        .collect()
    }

    pub(crate) fn cut_range(&mut self, from: f64, to: f64) {
        for a in self.fields_mut() {
            if !a.is_animated() {
                continue;
            }
            let (before, after) = (a.at(from), a.at(to));
            let Anim::Keys(keys) = a else { continue };
            let inside = keys.iter().any(|k| k.t > from && k.t < to);
            keys.retain(|k| k.t <= from || k.t >= to);
            for k in keys.iter_mut().filter(|k| k.t >= to) {
                k.t -= to - from;
            }
            if keys.is_empty() {
                *a = Anim::Const(before);
            } else if inside && keys.iter().all(|k| k.t < from) {
                a.set_key(from, after, crate::Ease::Linear);
            }
        }
    }
}

impl View {
    /// Where the point `p` shows: pixels from the middle and its distance.
    pub fn shows(&self, p: V3) -> Option<([f64; 2], f64)> {
        let q = sum(p, 1.0, self.eye, -1.0);
        let depth = -dot(q, self.back);
        let k = self.focal / depth;
        (depth > 1.0).then(|| ([dot(q, self.right) * k, dot(q, self.down) * k], depth))
    }
}

/// A flat layer standing in space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plane {
    pub mid: V3,
    /// Along its width, one unit long.
    pub u: V3,
    /// Along its height.
    pub v: V3,
    pub n: V3,
    pub size: [f64; 2],
    pub thick: f64,
}

impl Plane {
    /// A layer with its middle at `mid` that turns round `pivot` (pixels
    /// from its middle): first `rot` radians in its own plane, then `turn`
    /// degrees round the horizontal and the vertical axis.
    pub fn new(mid: V3, size: [f64; 2], pivot: [f64; 2], rot: f64, turn: [f64; 2], thick: f64) -> Plane {
        let (s, c) = rot.sin_cos();
        let (sx, cx) = turn[0].to_radians().sin_cos();
        let (sy, cy) = turn[1].to_radians().sin_cos();
        let lay = |[x, y, z]: V3| {
            let (y, z) = (y * cx - z * sx, y * sx + z * cx);
            [x * cy + z * sy, y, z * cy - x * sy]
        };
        let (u, v, n) = (lay([c, s, 0.0]), lay([-s, c, 0.0]), lay([0.0, 0.0, 1.0]));
        let flat = [pivot[0] * c - pivot[1] * s, pivot[0] * s + pivot[1] * c, 0.0];
        let turned = sum(u, pivot[0], v, pivot[1]);
        let mid = sum(sum(mid, 1.0, flat, 1.0), 1.0, turned, -1.0);
        Plane { mid, u, v, n, size, thick }
    }

    /// The corners of the front, then those of the back.
    pub fn corners(&self) -> [V3; 8] {
        let (w, h) = (self.size[0] / 2.0, self.size[1] / 2.0);
        let at = |x: f64, y: f64, d: f64| sum(sum(self.mid, 1.0, sum(self.u, x, self.v, y), 1.0), 1.0, self.n, -d);
        let t = self.thick;
        [
            at(-w, -h, 0.0),
            at(w, -h, 0.0),
            at(w, h, 0.0),
            at(-w, h, 0.0),
            at(-w, -h, t),
            at(w, -h, t),
            at(w, h, t),
            at(-w, h, t),
        ]
    }
}

impl Clip {
    /// True when the layer stands in space instead of flat on the canvas.
    pub fn is_3d(&self) -> bool {
        let t = &self.transform;
        !self.adjust
            && (t.three_d
                || [&t.rotation_x, &t.rotation_y, &t.z, &t.thickness].iter().any(|a| !zero(a))
                || self.animate.turns())
    }
}

/// True when a layer of these tracks stands in space.
pub fn has_3d(tracks: &[Track]) -> bool {
    tracks.iter().flat_map(|t| &t.clips).any(Clip::is_3d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Ease, Op, Project, apply};

    fn close(a: [f64; 2], b: [f64; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
    }

    fn project() -> Project {
        let mut p = Project::default();
        let mut c = Clip::new(0.0, 4.0);
        c.id = "c1".into();
        c.color = Some("#ff0000".into());
        p.tracks[0].clips.push(c);
        p
    }

    #[test]
    fn the_camera_at_rest_shows_the_canvas_as_it_is() {
        for lens in [15.0, 40.0, 100.0] {
            let cam = Camera { lens: Anim::Const(lens), ..Camera::default() };
            let v = cam.view(0.0, 1080.0, 1.0);
            let (at, _) = v.shows([300.0, -200.0, 0.0]).unwrap();
            assert!(close(at, [300.0, -200.0]), "{lens}: {at:?}");
        }
    }

    #[test]
    fn zoom_orbit_tilt_and_roll_go_the_right_way() {
        let at = |cam: Camera, p: V3| cam.view(0.0, 1080.0, 1.0).shows(p).unwrap().0;
        let set = |name: &str, v: f64| {
            let mut c = Camera::default();
            *c.field_mut(name).unwrap() = Anim::Const(v);
            c
        };
        assert!(close(at(set("zoom", 2.0), [100.0, 50.0, 0.0]), [200.0, 100.0]));
        assert!(close(at(set("roll", 90.0), [100.0, 0.0, 0.0]), [0.0, 100.0]));
        assert!(at(set("orbit", 30.0), [0.0, 0.0, 100.0])[0] < -10.0);
        assert!(at(set("tilt", 30.0), [0.0, 0.0, 100.0])[1] > 10.0);
        assert!(close(at(set("x", 40.0), [40.0, 0.0, 0.0]), [0.0, 0.0]));
        assert!(at(Camera::default(), [100.0, 0.0, 300.0])[0] > 120.0);
        assert!(set("zoom", 1.0).view(0.0, 1080.0, 1.0).shows([0.0, 0.0, 9e4]).is_none());
    }

    #[test]
    fn a_plane_turns_round_its_pivot() {
        let flat = Plane::new([10.0, 20.0, 0.0], [200.0, 100.0], [0.0, 0.0], 0.0, [0.0, 0.0], 0.0);
        assert_eq!(flat.corners()[0], [-90.0, -30.0, 0.0]);
        let door = Plane::new([0.0; 3], [200.0, 100.0], [-100.0, 0.0], 0.0, [0.0, 90.0], 0.0);
        let c = door.corners();
        assert!((c[0][0] + 100.0).abs() < 1e-9 && c[0][2].abs() < 1e-9, "{c:?}");
        assert!((c[1][0] + 100.0).abs() < 1e-9 && (c[1][2] + 200.0).abs() < 1e-9, "{c:?}");
        let lean = Plane::new([0.0; 3], [200.0, 100.0], [0.0, 0.0], 0.0, [45.0, 0.0], 0.0);
        assert!(lean.corners()[0][2] < 0.0 && lean.corners()[2][2] > 0.0);
    }

    #[test]
    fn flat_projects_save_no_3d_fields() {
        let json = project().to_json();
        for word in ["camera", "rotation_x", "three_d", "thickness", "\"z\""] {
            assert!(!json.contains(word), "{word} in {json}");
        }
        assert!(!has_3d(&project().tracks));
    }

    #[test]
    fn each_3d_field_makes_a_layer_3d() {
        for (path, v) in [("rotation_x", 10.0), ("rotation_y", 10.0), ("z", -50.0), ("thickness", 20.0)] {
            let mut p = project();
            let op = Op::Set { clip: "c1".into(), path: format!("transform.{path}"), value: serde_json::json!(v) };
            apply(&mut p, &op).unwrap();
            assert!(p.tracks[0].clips[0].is_3d(), "{path}");
        }
    }

    #[test]
    fn camera_edits_set_key_and_clear() {
        let mut p = project();
        let key = |path: &str, t: f64, v: f64| Op::CameraKeyframe {
            scene: None,
            path: path.into(),
            t,
            v,
            ease: Ease::Linear,
        };
        apply(&mut p, &key("orbit", 0.0, 0.0)).unwrap();
        apply(&mut p, &key("camera.orbit", 2.0, 90.0)).unwrap();
        assert_eq!(p.camera.as_ref().unwrap().orbit.at(1.0), 45.0);
        assert!(apply(&mut p, &key("spin", 0.0, 1.0)).unwrap_err().to_string().contains("orbit"));
        assert!(apply(&mut p, &key("lens", 0.0, 300.0)).is_err());
        assert_eq!(Project::from_json(&p.to_json()).unwrap(), p);
        apply(&mut p, &Op::SetCamera { scene: None, camera: None }).unwrap();
        assert!(p.camera.is_none());
    }

    #[test]
    fn cutting_time_out_moves_camera_keys() {
        let mut p = project();
        let mut cam = Camera::default();
        cam.x.set_key(0.0, 0.0, Ease::Linear);
        cam.x.set_key(3.0, 90.0, Ease::Linear);
        p.camera = Some(cam);
        crate::delete_range(&mut p, 1.0, 2.0, None, true).unwrap();
        assert_eq!(p.camera.unwrap().x.key_times(), vec![0.0, 2.0]);
    }
}
