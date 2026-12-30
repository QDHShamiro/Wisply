//! Face from a photo: `face=photo.png@lx,ly,rx,ry,mx,my` puts the face of a photo onto the front of
//! the head. The three points (image-left eye, image-right eye, mouth, as fractions of the photo
//! width and height) come from the vision model; they pin the photo to the eyes and the mouth of the
//! mesh with one affine map, so no face detector runs here.
//!
//! Face plane: x in eye distances (to the image right, which is the person's left), y in
//! eye-to-mouth distances (down), origin between the eyes. The photo is colour-balanced so its median
//! face tone becomes the skin colour (old sepia or black-and-white photos then still fit), and it
//! fades to the plain skin colour at the border of an ellipse around the face, so the seam to the
//! rest of the skin cannot show.

use crate::math::V3;

/// Eye-to-mouth distance in eye distances, measured on the base head (0.074 m / 0.0595 m).
pub const MOUTH_BELOW: f32 = 1.24;
/// Face ellipse in the face plane: centre y, half width (eye distances), half height (eye-to-mouth).
const ELL: (f32, f32, f32) = (0.36, 1.15, 1.3);
/// Texture window in the face plane: x0, x1, y0, y1.
const WIN: (f32, f32, f32, f32) = (-1.2, 1.2, -1.0, 1.72);

/// The photo with its marked points (pixels).
pub struct FacePhoto {
    pub w: usize,
    pub h: usize,
    /// RGBA8
    pub px: Vec<u8>,
    /// image-left eye, image-right eye, mouth
    pub pts: [[f32; 2]; 3],
}

impl FacePhoto {
    /// Load `path` and turn the fractions `f` (lx ly rx ry mx my) into pixels.
    pub fn load(path: &std::path::Path, f: [f32; 6]) -> Result<FacePhoto, String> {
        let img = image::open(path).map_err(|e| e.to_string())?.to_rgba8();
        let (w, h) = (img.width() as usize, img.height() as usize);
        if w < 8 || h < 8 {
            return Err("image too small".into());
        }
        if f.iter().any(|x| !(0.0..=1.0).contains(x)) {
            return Err("face points are fractions 0..1 of the photo (lx,ly,rx,ry,mx,my)".into());
        }
        let p = |i: usize| [f[i] * w as f32, f[i + 1] * h as f32];
        let (mut l, mut r) = (p(0), p(2));
        if l[0] > r[0] {
            std::mem::swap(&mut l, &mut r);
        }
        let m = p(4);
        let ipd = ((r[0] - l[0]).powi(2) + (r[1] - l[1]).powi(2)).sqrt();
        let mid = [(l[0] + r[0]) * 0.5, (l[1] + r[1]) * 0.5];
        let em = ((m[0] - mid[0]).powi(2) + (m[1] - mid[1]).powi(2)).sqrt();
        if ipd < 2.0 || em < 0.5 * ipd || em > 2.5 * ipd || m[1] <= mid[1] {
            return Err(
                "the eye and mouth points do not form a face (mouth below the eyes, about 1.2 eye distances)".into()
            );
        }
        Ok(FacePhoto { w, h, px: img.into_raw(), pts: [l, r, m] })
    }

    /// Photo pixel of a face-plane point.
    pub(super) fn at(&self, x: f32, y: f32) -> [f32; 2] {
        let [l, r, m] = self.pts;
        let mid = [(l[0] + r[0]) * 0.5, (l[1] + r[1]) * 0.5];
        [l[0] + (x + 0.5) * (r[0] - l[0]) + y * (m[0] - mid[0]), l[1] + (x + 0.5) * (r[1] - l[1]) + y * (m[1] - mid[1])]
    }

    pub(super) fn sample(&self, p: [f32; 2]) -> [f32; 3] {
        let x = p[0].clamp(0.0, self.w as f32 - 1.001);
        let y = p[1].clamp(0.0, self.h as f32 - 1.001);
        let (x0, y0) = (x as usize, y as usize);
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let mut o = [0f32; 3];
        for (dx, dy, wt) in
            [(0, 0, (1.0 - fx) * (1.0 - fy)), (1, 0, fx * (1.0 - fy)), (0, 1, (1.0 - fx) * fy), (1, 1, fx * fy)]
        {
            let i = ((y0 + dy) * self.w + x0 + dx) * 4;
            for (c, oc) in o.iter_mut().enumerate() {
                *oc += self.px[i + c] as f32 / 255.0 * wt;
            }
        }
        o
    }
}

/// The face frame on the mesh.
#[derive(Clone, Copy)]
pub struct Frame {
    /// between the eyes
    pub c: V3,
    /// to the image right when the person faces the camera
    pub right: V3,
    pub up: V3,
    pub fwd: V3,
    pub ipd: f32,
}

impl Frame {
    /// Face-plane coordinates and the depth (forward of the eyes) of a mesh point.
    pub fn plane(&self, p: V3) -> (f32, f32, f32) {
        let d = p - self.c;
        (d.dot(self.right) / self.ipd, -d.dot(self.up) / (self.ipd * MOUTH_BELOW), d.dot(self.fwd))
    }

    /// The point lies on the face part of the head (inside the ellipse, in front of the ears).
    pub fn inside(&self, p: V3) -> bool {
        let (x, y, z) = self.plane(p);
        ell(x, y) < 1.0 && z > -0.03 && x > WIN.0 && x < WIN.1 && y > WIN.2 && y < WIN.3
    }

    /// Texture coordinate of a mesh point (u right, v up like every mesh uv here; the exporters flip
    /// v for glTF and FBX).
    pub fn uv(&self, p: V3) -> [f32; 2] {
        let (x, y, _) = self.plane(p);
        [(x - WIN.0) / (WIN.1 - WIN.0), 1.0 - (y - WIN.2) / (WIN.3 - WIN.2)]
    }
}

/// Bilinear read of a `texture` at face-plane coordinates.
pub(super) fn lookup(tex: &[u8], size: usize, x: f32, y: f32) -> [f32; 3] {
    let s = ((x - WIN.0) / (WIN.1 - WIN.0) * size as f32 - 0.5).clamp(0.0, size as f32 - 1.001);
    let t = ((y - WIN.2) / (WIN.3 - WIN.2) * size as f32 - 0.5).clamp(0.0, size as f32 - 1.001);
    let (i, j) = (s as usize, t as usize);
    let (fx, fy) = (s - i as f32, t - j as f32);
    let at = |i: usize, j: usize, k: usize| tex.get((j * size + i) * 4 + k).map_or(0.0, |&v| v as f32 / 255.0);
    [0, 1, 2].map(|k| {
        let top = at(i, j, k) + (at(i + 1, j, k) - at(i, j, k)) * fx;
        let low = at(i, j + 1, k) + (at(i + 1, j + 1, k) - at(i, j + 1, k)) * fx;
        top + (low - top) * fy
    })
}

pub(super) fn ell(x: f32, y: f32) -> f32 {
    ((x / ELL.1).powi(2) + ((y - ELL.0) / ELL.2).powi(2)).sqrt()
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The face texture (`size`², RGBA8 sRGB): the photo balanced to `skin` (sRGB 0..1), faded to
/// plain skin at the ellipse border.
pub fn texture(ph: &FacePhoto, skin: [f32; 3], size: usize) -> Vec<u8> {
    let plane_of = |i: usize, j: usize| {
        let s = (i as f32 + 0.5) / size as f32;
        let t = (j as f32 + 0.5) / size as f32;
        (WIN.0 + s * (WIN.1 - WIN.0), WIN.2 + t * (WIN.3 - WIN.2))
    };
    // median tone of the inner face (cheeks, nose, forehead); eyes and mouth are a small share
    let mut ch: [Vec<f32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for j in (0..size).step_by(2) {
        for i in (0..size).step_by(2) {
            let (x, y) = plane_of(i, j);
            if ell(x, y) < 0.65 {
                let c = ph.sample(ph.at(x, y));
                for k in 0..3 {
                    ch[k].push(c[k]);
                }
            }
        }
    }
    let gain: Vec<f32> = (0..3)
        .map(|k| {
            let v = &mut ch[k];
            v.sort_by(f32::total_cmp);
            let med = v.get(v.len() / 2).copied().unwrap_or(0.5).max(0.02);
            (skin[k] / med).clamp(0.25, 4.0)
        })
        .collect();
    let mut out = vec![0u8; size * size * 4];
    for j in 0..size {
        for i in 0..size {
            let (x, y) = plane_of(i, j);
            let w = 1.0 - smooth(0.72, 1.0, ell(x, y));
            let c = if w > 0.0 { ph.sample(ph.at(x, y)) } else { [0.0; 3] };
            let o = (j * size + i) * 4;
            for k in 0..3 {
                let v = skin[k] + ((c[k] * gain[k]).min(1.0) - skin[k]) * w;
                out[o + k] = (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            }
            out[o + 3] = 255;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v3;

    fn photo() -> FacePhoto {
        // a 100x100 grey photo with dark eyes at (40,40), (60,40) and a red mouth at (50,65)
        let (w, h) = (100usize, 100usize);
        let mut px = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let o = (y * w + x) * 4;
                let d = |cx: f32, cy: f32| ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
                let c = if d(40.0, 40.0) < 3.0 || d(60.0, 40.0) < 3.0 {
                    [20, 20, 20]
                } else if d(50.0, 65.0) < 3.0 {
                    [200, 40, 40]
                } else {
                    [128, 128, 128]
                };
                px[o..o + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        FacePhoto { w, h, px, pts: [[40.0, 40.0], [60.0, 40.0], [50.0, 65.0]] }
    }

    #[test]
    fn eyes_and_mouth_land_on_the_marked_points_and_the_border_is_skin() {
        let ph = photo();
        let skin = [0.8, 0.6, 0.5];
        let n = 128;
        let t = texture(&ph, skin, n);
        let fr = Frame {
            c: v3(0.0, 1.6, 0.1),
            right: v3(1.0, 0.0, 0.0),
            up: v3(0.0, 1.0, 0.0),
            fwd: v3(0.0, 0.0, 1.0),
            ipd: 0.06,
        };
        let px = |p: V3| {
            let uv = fr.uv(p);
            let (i, j) = ((uv[0] * n as f32) as usize, ((1.0 - uv[1]) * n as f32) as usize);
            let o = (j * n + i) * 4;
            [t[o], t[o + 1], t[o + 2]]
        };
        // the mesh eye 3 cm to the image right of the centre shows the dark photo eye
        let eye = px(fr.c + fr.right * 0.03);
        assert!(eye[0] < 60, "eye {eye:?}");
        // the mouth 1.24 eye distances below shows red
        let mouth = px(fr.c - fr.up * (0.06 * MOUTH_BELOW));
        assert!(mouth[0] > mouth[1] + 60, "mouth {mouth:?}");
        // a cheek is balanced to the skin colour
        let cheek = px(fr.c + fr.right * 0.03 - fr.up * 0.04);
        let want = [204, 153, 128];
        for k in 0..3 {
            assert!((cheek[k] as i32 - want[k]).abs() < 12, "cheek {cheek:?}");
        }
        // the texture corner is plain skin
        assert_eq!(&t[0..3], &want.map(|x| x as u8));
        assert!(fr.inside(fr.c) && !fr.inside(fr.c - fr.fwd * 0.1) && !fr.inside(fr.c + fr.right * 0.1));
    }

    #[test]
    fn a_mouth_above_the_eyes_is_refused() {
        let dir = std::env::temp_dir().join("forge_face_test.png");
        image::RgbaImage::from_pixel(50, 50, image::Rgba([1, 2, 3, 255])).save(&dir).unwrap();
        assert!(FacePhoto::load(&dir, [0.4, 0.5, 0.6, 0.5, 0.5, 0.3]).is_err());
        assert!(FacePhoto::load(&dir, [0.4, 0.4, 0.6, 0.4, 0.5, 0.65]).is_ok());
        let _ = std::fs::remove_file(dir);
    }
}
