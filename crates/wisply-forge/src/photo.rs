//! Photo projection: `photo "file.jpg" az=20 el=10` lines put a real photo onto the model.
//! Steps (all deterministic): load the photo, cut the object out (background colour from the border,
//! Otsu threshold), fit an orthographic camera so the model silhouette covers the photo silhouette
//! (IoU search over angle, scale and shift), then give every triangle that this camera sees (front)
//! or sees through from behind (back, mirrored) the photo as texture with projected UVs. Faces the
//! photo cannot show keep their material, re-tinted to the mean photo colour of the same part.

use crate::material;
use crate::math::{V3, v3};
use crate::mesh::Mesh;
use crate::pipeline::{Model, Prim3};
use crate::scene::{MatBase, MatSpec};
use crate::tex::Tex;
use std::path::Path;

/// One `photo` line.
#[derive(Clone, Debug, PartialEq)]
pub struct PhotoSpec {
    pub path: String,
    /// camera angle around Y in degrees: 0 = in front (+Z), 90 = on the +X side
    pub az: f32,
    /// camera height angle in degrees (positive = looking down)
    pub el: f32,
    /// optional crop of the photo in fractions x0 y0 x1 y1
    pub crop: Option<[f32; 4]>,
    /// search the angle/scale/shift (default) or use the values as given
    pub fit: bool,
    /// project through to the back faces (mirrored) as well
    pub back: bool,
    /// re-tint faces the photo cannot see
    pub tint: bool,
    /// bend the model in the photo plane so its outline follows the photo outline (first photo only)
    pub warp: bool,
    /// `lathe` profiles follow the photo outline (`norefit` = off)
    pub refit: bool,
    pub line: u32,
}

impl Default for PhotoSpec {
    fn default() -> Self {
        PhotoSpec {
            path: String::new(),
            az: 0.0,
            el: 10.0,
            crop: None,
            fit: true,
            back: true,
            tint: true,
            warp: true,
            refit: true,
            line: 0,
        }
    }
}

/// Orthographic photo camera: `c` maps to the frame centre, the frame is 2*half metres wide.
#[derive(Clone, Copy, Debug)]
pub struct PCam {
    pub az: f32,
    pub el: f32,
    pub c: V3,
    pub half: f32,
}

impl PCam {
    pub fn basis(&self) -> (V3, V3, V3) {
        let (a, e) = (self.az.to_radians(), self.el.to_radians());
        let d = v3(a.sin() * e.cos(), e.sin(), a.cos() * e.cos());
        let fwd = d * -1.0;
        let right = fwd.cross(v3(0.0, 1.0, 0.0)).norm();
        let up = right.cross(fwd);
        (right, up, fwd)
    }
    /// world -> frame (u, v in 0..1, v down) and depth along the view direction
    pub fn uvz(&self, p: V3, b: &(V3, V3, V3)) -> (f32, f32, f32) {
        let d = p - self.c;
        (0.5 + d.dot(b.0) / (2.0 * self.half), 0.5 - d.dot(b.1) / (2.0 * self.half), d.dot(b.2))
    }
    /// direction from the model towards the camera
    pub fn to_eye(&self) -> V3 {
        self.basis().2 * -1.0
    }
}

/// A square cut-out of the photo around the object.
pub struct Frame {
    pub n: usize,
    /// sRGB RGB8, background filled with nearby object colours
    pub rgb: Vec<u8>,
    /// sRGB RGB8 as photographed (for the comparison sheet)
    pub orig: Vec<u8>,
    pub mask: Vec<bool>,
}

/// Result of one photo: the camera, the frame and its fit.
pub struct Fitted {
    pub cam: PCam,
    pub frame: Frame,
    pub iou: f32,
    pub mat: usize,
}

/// All photos of a model after `apply`.
#[derive(Default)]
pub struct Applied {
    pub fits: Vec<Fitted>,
}

// ---------------------------------------------------------------- loading and masking

fn load(path: &Path) -> Result<(usize, usize, Vec<u8>), String> {
    let img = image::open(path).map_err(|e| e.to_string())?.to_rgba8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w < 8 || h < 8 {
        return Err("image too small".into());
    }
    Ok((w, h, img.into_raw()))
}

/// Box-downsample RGBA so the long side is at most `max`.
fn shrink(w: usize, h: usize, px: &[u8], max: usize) -> (usize, usize, Vec<u8>) {
    let f = w.max(h).div_ceil(max).max(1);
    if f == 1 {
        return (w, h, px.to_vec());
    }
    let (nw, nh) = (w / f, h / f);
    let mut out = vec![0u8; nw * nh * 4];
    for y in 0..nh {
        for x in 0..nw {
            let mut s = [0u32; 4];
            for dy in 0..f {
                for dx in 0..f {
                    let i = ((y * f + dy) * w + x * f + dx) * 4;
                    for c in 0..4 {
                        s[c] += px[i + c] as u32;
                    }
                }
            }
            for c in 0..4 {
                out[(y * nw + x) * 4 + c] = (s[c] / (f * f) as u32) as u8;
            }
        }
    }
    (nw, nh, out)
}

/// Foreground mask: alpha if the photo has it, else the distance to the median border colour.
pub fn mask_of(w: usize, h: usize, px: &[u8]) -> Vec<bool> {
    let n = w * h;
    let transparent = (0..n).filter(|&i| px[i * 4 + 3] < 128).count();
    let mut m: Vec<bool> = if transparent > n / 100 {
        (0..n).map(|i| px[i * 4 + 3] >= 128).collect()
    } else {
        let bg = background(w, h, px);
        let dist: Vec<f32> = (0..n)
            .map(|i| {
                let p = &px[i * 4..i * 4 + 3];
                let d: f32 = (0..3).map(|c| (p[c] as f32 - bg[i][c]).powi(2)).sum();
                d.sqrt()
            })
            .collect();
        let t = otsu(&dist).clamp(18.0, 80.0);
        let mut m: Vec<bool> = dist.iter().map(|&d| d > t).collect();
        refine(px, &dist, t, &mut m);
        m
    };
    close(w, h, &mut m, (w.max(h) / 90).max(1));
    clean(w, h, &mut m);
    m
}

/// Background colour per pixel: a Coons patch over the (smoothed) image border, so gradients
/// and vignetting of studio backdrops are followed.
fn background(w: usize, h: usize, px: &[u8]) -> Vec<[f32; 3]> {
    let ring = (w.min(h) / 50).max(1);
    let med = |v: &mut Vec<[f32; 3]>| -> [f32; 3] {
        let mut o = [0f32; 3];
        for c in 0..3 {
            let mut x: Vec<f32> = v.iter().map(|p| p[c]).collect();
            x.sort_by(|a, b| a.total_cmp(b));
            o[c] = x[x.len() / 2];
        }
        o
    };
    let at = |x: usize, y: usize| -> [f32; 3] {
        let i = (y * w + x) * 4;
        [px[i] as f32, px[i + 1] as f32, px[i + 2] as f32]
    };
    let win = (w.max(h) / 30).max(1);
    let edge = |len: usize, f: &dyn Fn(usize, usize) -> [f32; 3]| -> Vec<[f32; 3]> {
        (0..len)
            .map(|k| {
                let mut v = Vec::new();
                for j in k.saturating_sub(win)..(k + win + 1).min(len) {
                    for r in 0..ring {
                        v.push(f(j, r));
                    }
                }
                med(&mut v)
            })
            .collect()
    };
    let top = edge(w, &|x, r| at(x, r));
    let bot = edge(w, &|x, r| at(x, h - 1 - r));
    let left = edge(h, &|y, r| at(r, y));
    let right = edge(h, &|y, r| at(w - 1 - r, y));
    let (tl, tr, bl, br) = (top[0], top[w - 1], bot[0], bot[w - 1]);
    let mut out = vec![[0f32; 3]; w * h];
    for y in 0..h {
        let v = y as f32 / (h - 1).max(1) as f32;
        for x in 0..w {
            let u = x as f32 / (w - 1).max(1) as f32;
            for c in 0..3 {
                out[y * w + x][c] = (1.0 - v) * top[x][c] + v * bot[x][c] + (1.0 - u) * left[y][c] + u * right[y][c]
                    - ((1.0 - u) * (1.0 - v) * tl[c] + u * (1.0 - v) * tr[c] + (1.0 - u) * v * bl[c] + u * v * br[c]);
            }
        }
    }
    out
}

/// Pixels near the threshold follow the colour statistics of sure object / sure background pixels.
fn refine(px: &[u8], dist: &[f32], t: f32, m: &mut [bool]) {
    let bin = |i: usize| {
        ((px[i * 4] as usize >> 4) << 8) | ((px[i * 4 + 1] as usize >> 4) << 4) | (px[i * 4 + 2] as usize >> 4)
    };
    let (mut fg, mut bg) = (vec![0f32; 4096], vec![0f32; 4096]);
    let (mut nf, mut nb) = (0f32, 0f32);
    for i in 0..dist.len() {
        if dist[i] > t * 1.6 {
            fg[bin(i)] += 1.0;
            nf += 1.0;
        } else if dist[i] < t * 0.5 {
            bg[bin(i)] += 1.0;
            nb += 1.0;
        }
    }
    if nf < 50.0 || nb < 50.0 {
        return;
    }
    for i in 0..dist.len() {
        if dist[i] > t * 0.35 && dist[i] < t * 1.6 {
            let (pf, pb) = (fg[bin(i)] / nf, bg[bin(i)] / nb);
            m[i] = pf > pb * 1.5;
        }
    }
}

/// Dilate `m` (true spreads) by a square of radius `r`.
fn close_dilate(w: usize, h: usize, m: &mut [bool], r: usize) {
    let src = m.to_vec();
    let mut a = src.clone();
    for y in 0..h {
        for x in 0..w {
            if src[y * w + x] {
                for xx in x.saturating_sub(r)..(x + r + 1).min(w) {
                    a[y * w + xx] = true;
                }
            }
        }
    }
    for x in 0..w {
        for y in 0..h {
            if a[y * w + x] {
                for yy in y.saturating_sub(r)..(y + r + 1).min(h) {
                    m[yy * w + x] = true;
                }
            }
        }
    }
}

/// Morphological closing (dilate then erode) with a square of radius `r`.
fn close(w: usize, h: usize, m: &mut [bool], r: usize) {
    let pass = |src: &[bool], val: bool| -> Vec<bool> {
        // separable: rows then columns; `val` spreads
        let mut a = src.to_vec();
        for y in 0..h {
            let mut last: isize = -(r as isize) - 1;
            let row: Vec<bool> = src[y * w..y * w + w].to_vec();
            let mut next = vec![isize::MAX; w];
            let mut nx = isize::MAX;
            for x in (0..w).rev() {
                if row[x] == val {
                    nx = x as isize;
                }
                next[x] = nx;
            }
            for x in 0..w {
                if row[x] == val {
                    last = x as isize;
                }
                if x as isize - last <= r as isize || next[x] - x as isize <= r as isize {
                    a[y * w + x] = val;
                }
            }
        }
        let mut b = a.clone();
        for x in 0..w {
            let mut last: isize = -(r as isize) - 1;
            let mut next = vec![isize::MAX; h];
            let mut nx = isize::MAX;
            for y in (0..h).rev() {
                if a[y * w + x] == val {
                    nx = y as isize;
                }
                next[y] = nx;
            }
            for y in 0..h {
                if a[y * w + x] == val {
                    last = y as isize;
                }
                if y as isize - last <= r as isize || next[y] - y as isize <= r as isize {
                    b[y * w + x] = val;
                }
            }
        }
        b
    };
    let d = pass(m, true);
    let e = pass(&d, false);
    m.copy_from_slice(&e);
}

fn otsu(d: &[f32]) -> f32 {
    let mut hist = [0f64; 256];
    for &v in d {
        hist[((v / 442.0 * 255.0) as usize).min(255)] += 1.0;
    }
    let total: f64 = hist.iter().sum();
    let sum: f64 = hist.iter().enumerate().map(|(i, h)| i as f64 * h).sum();
    let (mut wb, mut sb, mut best, mut thr) = (0.0, 0.0, -1.0, 0usize);
    for (i, h) in hist.iter().enumerate() {
        wb += h;
        if wb == 0.0 || wb == total {
            continue;
        }
        sb += i as f64 * h;
        let (mb, mf) = (sb / wb, (sum - sb) / (total - wb));
        let v = wb * (total - wb) * (mb - mf).powi(2);
        if v > best {
            best = v;
            thr = i;
        }
    }
    (thr as f32 + 0.5) / 255.0 * 442.0
}

/// 4-connected components: (label per pixel, sizes, touches border)
fn components(w: usize, h: usize, on: &[bool]) -> (Vec<u32>, Vec<usize>, Vec<bool>) {
    let mut lab = vec![u32::MAX; w * h];
    let (mut sizes, mut border) = (Vec::new(), Vec::new());
    let mut stack = Vec::new();
    for s in 0..w * h {
        if !on[s] || lab[s] != u32::MAX {
            continue;
        }
        let id = sizes.len() as u32;
        let (mut cnt, mut bd) = (0usize, false);
        lab[s] = id;
        stack.push(s);
        while let Some(i) = stack.pop() {
            cnt += 1;
            let (x, y) = (i % w, i / w);
            if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
                bd = true;
            }
            let mut push = |j: usize| {
                if on[j] && lab[j] == u32::MAX {
                    lab[j] = id;
                    stack.push(j);
                }
            };
            if x > 0 {
                push(i - 1);
            }
            if x + 1 < w {
                push(i + 1);
            }
            if y > 0 {
                push(i - w);
            }
            if y + 1 < h {
                push(i + w);
            }
        }
        sizes.push(cnt);
        border.push(bd);
    }
    (lab, sizes, border)
}

/// Drop specks (< 3 % of the biggest blob) and fill small enclosed holes (< 2 % of the object).
fn clean(w: usize, h: usize, m: &mut [bool]) {
    let (lab, sizes, _) = components(w, h, m);
    let big = sizes.iter().copied().max().unwrap_or(0);
    for i in 0..w * h {
        if m[i] && sizes[lab[i] as usize] * 33 < big {
            m[i] = false;
        }
    }
    let area = m.iter().filter(|&&b| b).count();
    let inv: Vec<bool> = m.iter().map(|b| !b).collect();
    let (lab, sizes, border) = components(w, h, &inv);
    for i in 0..w * h {
        if inv[i] && !border[lab[i] as usize] && sizes[lab[i] as usize] * 25 < area {
            m[i] = true;
        }
    }
}

fn bilinear(w: usize, h: usize, px: &[u8], x: f32, y: f32) -> [f32; 4] {
    let x = x.clamp(0.0, w as f32 - 1.001);
    let y = y.clamp(0.0, h as f32 - 1.001);
    let (x0, y0) = (x as usize, y as usize);
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let mut o = [0f32; 4];
    for (dx, dy, wt) in
        [(0, 0, (1.0 - fx) * (1.0 - fy)), (1, 0, fx * (1.0 - fy)), (0, 1, (1.0 - fx) * fy), (1, 1, fx * fy)]
    {
        let i = ((y0 + dy) * w + x0 + dx) * 4;
        for c in 0..4 {
            o[c] += px[i + c] as f32 * wt;
        }
    }
    o
}

/// Load a photo and cut a square frame of `n` pixels around the object.
pub fn frame(path: &Path, crop: Option<[f32; 4]>, n: usize) -> Result<Frame, String> {
    let (mut w, mut h, mut px) = load(path)?;
    if let Some(c) = crop {
        let x0 = (c[0].clamp(0.0, 1.0) * w as f32) as usize;
        let y0 = (c[1].clamp(0.0, 1.0) * h as f32) as usize;
        let x1 = ((c[2].clamp(0.0, 1.0) * w as f32) as usize).max(x0 + 8).min(w);
        let y1 = ((c[3].clamp(0.0, 1.0) * h as f32) as usize).max(y0 + 8).min(h);
        let mut out = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
        for y in y0..y1 {
            out.extend_from_slice(&px[(y * w + x0) * 4..(y * w + x1) * 4]);
        }
        (w, h, px) = (x1 - x0, y1 - y0, out);
    }
    let (w, h, px) = shrink(w, h, &px, 4096);
    let (sw, sh, small) = shrink(w, h, &px, 768);
    let m = mask_of(sw, sh, &small);
    let (mut x0, mut y0, mut x1, mut y1) = (sw, sh, 0, 0);
    for y in 0..sh {
        for x in 0..sw {
            if m[y * sw + x] {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    if x1 <= x0 || y1 <= y0 {
        return Err("no object found in the photo (plain background needed, or give crop=)".into());
    }
    let f = w as f32 / sw as f32;
    let side = (x1 - x0).max(y1 - y0) as f32 * 1.08 * f;
    let (cx, cy) = ((x0 + x1) as f32 * 0.5 * f, (y0 + y1) as f32 * 0.5 * f);
    let (ox, oy, step) = (cx - side / 2.0, cy - side / 2.0, side / n as f32);
    let mut orig = vec![0u8; n * n * 3];
    let mut mask = vec![false; n * n];
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = (ox + (x as f32 + 0.5) * step, oy + (y as f32 + 0.5) * step);
            let c = bilinear(w, h, &px, fx - 0.5, fy - 0.5);
            let i = y * n + x;
            for k in 0..3 {
                orig[i * 3 + k] = c[k].round() as u8;
            }
            let (mx, my) = ((fx / f) as isize, (fy / f) as isize);
            mask[i] =
                mx >= 0 && my >= 0 && (mx as usize) < sw && (my as usize) < sh && m[my as usize * sw + mx as usize];
            if fx < 0.0 || fy < 0.0 || fx >= w as f32 || fy >= h as f32 {
                orig[i * 3..i * 3 + 3].copy_from_slice(&[255, 255, 255]);
            }
        }
    }
    // colours come from slightly inside the outline (edge pixels mix in the background)
    let mut inner = mask.clone();
    let mut er = mask.clone();
    for v in er.iter_mut() {
        *v = !*v;
    }
    close_dilate(n, n, &mut er, (n / 400).max(1));
    for (a, b) in inner.iter_mut().zip(&er) {
        *a = *a && !b;
    }
    let rgb = push_pull(n, &orig, if inner.iter().any(|&b| b) { &inner } else { &mask });
    Ok(Frame { n, rgb, orig, mask })
}

/// Fit the radii of upright `lathe` profiles to the first photo: per profile point, the outline
/// width of the photo and of the model are measured on the image row of that height, and the
/// radius is scaled by their ratio (median over 5 neighbours, 0.75..1.33). Returns the number of
/// changed points (0 = nothing to do; then the model need not be meshed again); parts with a
/// fitted profile are marked in `done` (the outline warp leaves them alone).
pub fn refit_lathes(
    scene: &mut crate::scene::Scene,
    model: &Model,
    dir: &Path,
    res: usize,
    done: &mut Vec<bool>,
) -> usize {
    use crate::scene::{Item2, Op};
    let Some(spec) = scene.photos.first() else { return 0 };
    if !spec.refit {
        return 0;
    }
    let tris = world_tris(model, model.nodes.len());
    if tris.is_empty() {
        return 0;
    }
    let Ok(f) = frame(&dir.join(&spec.path), spec.crop, res.min(1024)) else { return 0 };
    let (cam, iou) = fit(&tris, &f, spec);
    if iou < 0.7 {
        return 0;
    }
    let n = f.n;
    let sil = silhouette(&tris, &cam, n);
    let b = cam.basis();
    // holes in the cut-out (white on a light backdrop) must not shrink the model: deep inside its
    // own outline the photo counts as object, so only the outer band is decided by the photo
    let mut out_m: Vec<bool> = sil.iter().map(|b| !b).collect();
    close_dilate(n, n, &mut out_m, (n / 30).max(1));
    let want_m: Vec<bool> = f.mask.iter().zip(&out_m).map(|(m, o)| *m || !o).collect();
    // outline half-width from the axis point (u, v) towards `dir` in mask `m`: the last object
    // pixel before a gap wider than n/40 (labels and highlights leave holes in a cut-out).
    // None = not inside or running into the frame border.
    let gap = (n / 40).max(2) as isize;
    let run = |m: &[bool], u: f32, v: f32, dir: isize| -> Option<f32> {
        let (x, y) = ((u * n as f32) as isize, (v * n as f32) as isize);
        if x < 0 || y < 0 || x >= n as isize || y >= n as isize || !m[y as usize * n + x as usize] {
            return None;
        }
        let (mut k, mut last) = (0isize, 0isize);
        loop {
            k += 1;
            let xx = x + dir * k;
            if xx < 0 || xx >= n as isize {
                return None;
            }
            if m[y as usize * n + xx as usize] {
                last = k;
            } else if k - last > gap {
                break;
            }
        }
        let edge = if dir > 0 { (x + last + 1) as f32 } else { (x - last) as f32 };
        Some((edge - u * n as f32).abs())
    };
    let mut changed = 0;
    done.resize(scene.parts.len(), false);
    for (pi, part) in scene.parts.iter_mut().enumerate() {
        for body in part.bodies.iter_mut() {
            if body.op != Op::Add || body.copies.len() != 1 {
                continue;
            }
            let xf = body.copies[0];
            let upright = (0..3).all(|i| (0..3).all(|j| (xf.m[i][j] - if i == j { 1.0 } else { 0.0 }).abs() < 1e-3));
            let crate::scene::Prim::Lathe { shape } = &mut body.prim else { continue };
            if !upright || shape.items.len() != 1 {
                continue;
            }
            let it = &mut shape.items[0];
            if it.op != Op::Add || it.at != [0.0, 0.0] || it.rot != 0.0 {
                continue;
            }
            let Item2::Poly(pts) = &mut it.item else { continue };
            if pts.len() < 3 {
                continue;
            }
            // more points on long outer edges, so the outline can be followed between the given ones
            let (y0, y1) = pts.iter().fold((f32::MAX, f32::MIN), |(a, c), p| (a.min(p[1]), c.max(p[1])));
            let step = ((y1 - y0) / 32.0).max(1e-4);
            let mut dense = Vec::with_capacity(pts.len() * 2);
            for i in 0..pts.len() {
                let (a, c) = (pts[i], pts[(i + 1) % pts.len()]);
                dense.push(a);
                if a[0] > 1e-4 && c[0] > 1e-4 {
                    let k = ((a[1] - c[1]).abs() / step).floor() as usize;
                    for j in 1..k {
                        let t = j as f32 / k as f32;
                        dense.push([a[0] + t * (c[0] - a[0]), a[1] + t * (c[1] - a[1])]);
                    }
                }
            }
            let old = std::mem::replace(pts, dense);
            let np = pts.len();
            // only points on the outer side of the profile shape the outline
            let max_x = |y: f32| -> f32 {
                let mut mx = f32::MIN;
                for i in 0..np {
                    let (a, c) = (pts[i], pts[(i + 1) % np]);
                    if (a[1] - y) * (c[1] - y) <= 0.0 && (a[1] - c[1]).abs() > 1e-9 {
                        let t = (y - a[1]) / (c[1] - a[1]);
                        mx = mx.max(a[0] + t * (c[0] - a[0]));
                    } else if (a[1] - y).abs() < 1e-9 {
                        mx = mx.max(a[0]);
                    }
                }
                mx
            };
            let axis = xf.t + model.shift;
            done[pi] = true;
            part.of = None;
            let mut ratio: Vec<Option<f32>> = vec![None; np];
            for (i, r) in ratio.iter_mut().enumerate() {
                let [rx, y] = pts[i];
                if rx < 1e-4 || rx < max_x(y) - 1e-5 {
                    continue;
                }
                let (u, v, _) = cam.uvz(axis + v3(0.0, y, 0.0), &b);
                let side = |m: &[bool]| -> Option<f32> { Some(run(m, u, v, 1)?.min(run(m, u, v, -1)?)) };
                if let (Some(want), Some(have)) = (side(&want_m), side(&sil))
                    && have > 1.0
                {
                    *r = Some((want / have).clamp(0.75, 1.33));
                }
            }
            let at = |i: isize| (i.rem_euclid(np as isize)) as usize;
            let med: Vec<Option<f32>> = (0..np as isize)
                .map(|i| {
                    ratio[i as usize]?;
                    let mut near: Vec<f32> = (-2..=2).filter_map(|d| ratio[at(i + d)]).collect();
                    near.sort_by(|a, c| a.total_cmp(c));
                    Some(near[near.len() / 2])
                })
                .collect();
            // 1-2-1 average over measured neighbours, four times, keeps the new outline smooth
            let mut med = med;
            for _ in 0..4 {
                med = (0..np as isize)
                    .map(|i| {
                        let q = med[i as usize]?;
                        let (a, c) = (med[at(i - 1)].unwrap_or(q), med[at(i + 1)].unwrap_or(q));
                        Some(0.25 * a + 0.5 * q + 0.25 * c)
                    })
                    .collect();
            }
            let mut moved = 0;
            for i in 0..np as isize {
                let Some(q) = med[i as usize] else { continue };
                if (q - 1.0).abs() > 0.01 {
                    pts[i as usize][0] *= q;
                    moved += 1;
                }
            }
            if moved == 0 {
                *pts = old;
            }
            changed += moved;
        }
    }
    changed
}

/// Add the pixels deep inside the fitted model outline `sil` to the mask and refill the colours.
fn trust_inside(f: &mut Frame, sil: &[bool]) {
    let n = f.n;
    let mut out: Vec<bool> = sil.iter().map(|b| !b).collect();
    close_dilate(n, n, &mut out, (n / 60).max(1));
    let deep: Vec<bool> = out.iter().map(|b| !b).collect();
    if !deep.iter().zip(&f.mask).any(|(d, m)| *d && !m) {
        return;
    }
    let mut inner: Vec<bool> = f.mask.iter().map(|b| !b).collect();
    close_dilate(n, n, &mut inner, (n / 400).max(1));
    let inner: Vec<bool> = inner.iter().zip(&deep).map(|(e, d)| !e || *d).collect();
    for (m, d) in f.mask.iter_mut().zip(&deep) {
        *m |= *d;
    }
    f.rgb = push_pull(n, &f.orig, &inner);
}

/// Fill the background with the colours of the nearest object pixels (push-pull pyramid).
fn push_pull(n: usize, rgb: &[u8], mask: &[bool]) -> Vec<u8> {
    let mut levels: Vec<(usize, Vec<[f32; 4]>)> = Vec::new();
    let mut cur: Vec<[f32; 4]> =
        (0..n * n)
            .map(|i| {
                if mask[i] { [rgb[i * 3] as f32, rgb[i * 3 + 1] as f32, rgb[i * 3 + 2] as f32, 1.0] } else { [0.0; 4] }
            })
            .collect();
    let mut s = n;
    while s > 1 {
        let ns = s.div_ceil(2);
        let mut nx = vec![[0f32; 4]; ns * ns];
        for y in 0..s {
            for x in 0..s {
                let c = cur[y * s + x];
                let d = &mut nx[(y / 2) * ns + x / 2];
                for k in 0..3 {
                    d[k] += c[k] * c[3];
                }
                d[3] += c[3];
            }
        }
        for d in nx.iter_mut() {
            if d[3] > 0.0 {
                for k in 0..3 {
                    d[k] /= d[3];
                }
                d[3] = d[3].min(1.0);
            }
        }
        levels.push((s, cur));
        cur = nx;
        s = ns;
    }
    for (s, mut lv) in levels.into_iter().rev() {
        let ps = s.div_ceil(2);
        for y in 0..s {
            for x in 0..s {
                let c = &mut lv[y * s + x];
                if c[3] < 1.0 {
                    let (fx, fy) = (((x as f32 - 0.5) / 2.0).max(0.0), ((y as f32 - 0.5) / 2.0).max(0.0));
                    let (x0, y0) = ((fx as usize).min(ps - 1), (fy as usize).min(ps - 1));
                    let (x1, y1) = ((x0 + 1).min(ps - 1), (y0 + 1).min(ps - 1));
                    let (ax, ay) = (fx - x0 as f32, fy - y0 as f32);
                    let mut p = [0f32; 4];
                    for (xx, yy, wt) in [
                        (x0, y0, (1.0 - ax) * (1.0 - ay)),
                        (x1, y0, ax * (1.0 - ay)),
                        (x0, y1, (1.0 - ax) * ay),
                        (x1, y1, ax * ay),
                    ] {
                        let q = cur[yy * ps + xx];
                        for k in 0..3 {
                            p[k] += q[k] * wt;
                        }
                    }
                    for k in 0..3 {
                        c[k] = c[k] * c[3] + p[k] * (1.0 - c[3]);
                    }
                    c[3] = 1.0;
                }
            }
        }
        cur = lv;
    }
    cur.iter().flat_map(|c| [c[0].round() as u8, c[1].round() as u8, c[2].round() as u8]).collect()
}

/// Downsample a mask to r×r (a cell is on when more than half of it is).
fn mask_small(f: &Frame, r: usize) -> Vec<bool> {
    let mut acc = vec![0u32; r * r];
    for y in 0..f.n {
        for x in 0..f.n {
            if f.mask[y * f.n + x] {
                acc[(y * r / f.n) * r + x * r / f.n] += 1;
            }
        }
    }
    let cell = ((f.n / r) * (f.n / r)).max(1) as u32;
    acc.iter().map(|&a| a * 2 > cell).collect()
}

// ---------------------------------------------------------------- silhouette fit

/// World triangles of the model (nodes `0..upto`).
fn world_tris(model: &Model, upto: usize) -> Vec<[V3; 3]> {
    let mut v = Vec::new();
    for n in &model.nodes[..upto] {
        for p in &n.prims {
            for c in p.mesh.idx.chunks_exact(3) {
                v.push([0, 1, 2].map(|k| p.mesh.pos[c[k] as usize] + n.pos));
            }
        }
    }
    v
}

/// Fill a triangle given in pixel coordinates (centre sampling).
fn fill(q: [(f32, f32); 3], r: usize, mut f: impl FnMut(usize, usize, [f32; 3])) {
    let minx = q.iter().map(|p| p.0).fold(f32::MAX, f32::min).floor().max(0.0) as i32;
    let maxx = q.iter().map(|p| p.0).fold(f32::MIN, f32::max).ceil().min(r as f32 - 1.0) as i32;
    let miny = q.iter().map(|p| p.1).fold(f32::MAX, f32::min).floor().max(0.0) as i32;
    let maxy = q.iter().map(|p| p.1).fold(f32::MIN, f32::max).ceil().min(r as f32 - 1.0) as i32;
    let area = (q[1].0 - q[0].0) * (q[2].1 - q[0].1) - (q[2].0 - q[0].0) * (q[1].1 - q[0].1);
    if area.abs() < 1e-9 {
        return;
    }
    for y in miny..=maxy {
        for x in minx..=maxx {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let w0 = ((q[1].0 - px) * (q[2].1 - py) - (q[2].0 - px) * (q[1].1 - py)) / area;
            let w1 = ((q[2].0 - px) * (q[0].1 - py) - (q[0].0 - px) * (q[2].1 - py)) / area;
            let w2 = 1.0 - w0 - w1;
            if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
                f(x as usize, y as usize, [w0, w1, w2]);
            }
        }
    }
}

fn silhouette(tris: &[[V3; 3]], cam: &PCam, r: usize) -> Vec<bool> {
    let b = cam.basis();
    let mut s = vec![false; r * r];
    for t in tris {
        let q = t.map(|p| {
            let (u, v, _) = cam.uvz(p, &b);
            (u * r as f32, v * r as f32)
        });
        fill(q, r, |x, y, _| s[y * r + x] = true);
    }
    s
}

fn iou(a: &[bool], b: &[bool]) -> f32 {
    let (mut i, mut u) = (0usize, 0usize);
    for (x, y) in a.iter().zip(b) {
        i += (*x && *y) as usize;
        u += (*x || *y) as usize;
    }
    if u == 0 { 0.0 } else { i as f32 / u as f32 }
}

/// Camera that maps the model's projected bounding box onto the mask's bounding box.
fn align(tris: &[[V3; 3]], az: f32, el: f32, mb: [f32; 4]) -> PCam {
    let probe = PCam { az, el, c: V3::ZERO, half: 1.0 };
    let b = probe.basis();
    let (mut x0, mut x1, mut y0, mut y1, mut zc, mut cnt) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN, 0.0f32, 0.0f32);
    for t in tris {
        for p in t {
            let (x, y) = (p.dot(b.0), p.dot(b.1));
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
            zc += p.dot(b.2);
            cnt += 1.0;
        }
    }
    let (mw, mh) = ((mb[2] - mb[0]).max(1e-3), (mb[3] - mb[1]).max(1e-3));
    let half = (((x1 - x0) / (2.0 * mw)) * ((y1 - y0) / (2.0 * mh))).sqrt().max(1e-4);
    let (um, vm) = ((mb[0] + mb[2]) * 0.5, (mb[1] + mb[3]) * 0.5);
    let cr = (x0 + x1) * 0.5 - (um - 0.5) * 2.0 * half;
    let cu = (y0 + y1) * 0.5 + (vm - 0.5) * 2.0 * half;
    PCam { az, el, c: b.0 * cr + b.1 * cu + b.2 * (zc / cnt.max(1.0)), half }
}

fn mask_bbox(m: &[bool], r: usize) -> [f32; 4] {
    let (mut x0, mut y0, mut x1, mut y1) = (r, r, 0, 0);
    for y in 0..r {
        for x in 0..r {
            if m[y * r + x] {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    let f = r as f32;
    if x1 <= x0 { [0.25, 0.25, 0.75, 0.75] } else { [x0 as f32 / f, y0 as f32 / f, x1 as f32 / f, y1 as f32 / f] }
}

/// Search angle, scale and shift for the best silhouette overlap.
pub fn fit(tris: &[[V3; 3]], f: &Frame, spec: &PhotoSpec) -> (PCam, f32) {
    let r = 128;
    let m = mask_small(f, r);
    let mb = mask_bbox(&m, r);
    let score = |c: &PCam| iou(&silhouette(tris, c, r), &m);
    let mut best = align(tris, spec.az, spec.el, mb);
    let mut bs = score(&best);
    if !spec.fit {
        return (best, bs);
    }
    // angles: coarse to fine, each candidate re-aligned to the mask box
    for step in [8.0f32, 4.0, 2.0, 1.0] {
        loop {
            let mut improved = false;
            for (da, de) in [(step, 0.0), (-step, 0.0), (0.0, step), (0.0, -step)] {
                let (az, el) = (best.az + da, (best.el + de).clamp(-60.0, 89.0));
                if (az - spec.az).abs() > 35.0 || (el - spec.el).abs() > 25.0 {
                    continue;
                }
                let c = align(tris, az, el, mb);
                let s = score(&c);
                if s > bs + 1e-4 {
                    (best, bs, improved) = (c, s, true);
                }
            }
            if !improved {
                break;
            }
        }
    }
    // scale and shift
    for step in [0.04f32, 0.02, 0.01, 0.005] {
        loop {
            let mut improved = false;
            let (_, up, _) = best.basis();
            let right = best.basis().0;
            for k in 0..6 {
                let mut c = best;
                match k {
                    0 => c.half *= 1.0 + step,
                    1 => c.half *= 1.0 - step,
                    2 => c.c += right * (step * 2.0 * c.half),
                    3 => c.c += right * (-step * 2.0 * c.half),
                    4 => c.c += up * (step * 2.0 * c.half),
                    _ => c.c += up * (-step * 2.0 * c.half),
                }
                let s = score(&c);
                if s > bs + 1e-4 {
                    (best, bs, improved) = (c, s, true);
                }
            }
            if !improved {
                break;
            }
        }
    }
    (best, bs)
}

// ---------------------------------------------------------------- projection

struct Depth {
    r: usize,
    near: Vec<f32>,
    far: Vec<f32>,
}

fn depth(tris: &[[V3; 3]], cam: &PCam, r: usize) -> Depth {
    let b = cam.basis();
    let mut near = vec![f32::MAX; r * r];
    let mut far = vec![f32::MIN; r * r];
    for t in tris {
        let q = t.map(|p| cam.uvz(p, &b));
        let qq = q.map(|(u, v, _)| (u * r as f32, v * r as f32));
        fill(qq, r, |x, y, w| {
            let z = q[0].2 * w[0] + q[1].2 * w[1] + q[2].2 * w[2];
            let i = y * r + x;
            near[i] = near[i].min(z);
            far[i] = far[i].max(z);
        });
    }
    Depth { r, near, far }
}

impl Depth {
    /// 0 = hidden, 1 = first surface from the front, 2 = first surface from the back
    fn vis(&self, u: f32, v: f32, z: f32, eps: f32, back: bool) -> bool {
        let r = self.r as i32;
        let (x, y) = ((u * r as f32) as i32, (v * r as f32) as i32);
        let mut lim = if back { f32::MAX } else { f32::MIN };
        let mut any = false;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (sx, sy) = (x + dx, y + dy);
                if sx < 0 || sy < 0 || sx >= r || sy >= r {
                    continue;
                }
                let i = (sy * r + sx) as usize;
                if back {
                    if self.far[i] > f32::MIN {
                        lim = lim.min(self.far[i]);
                        any = true;
                    }
                } else if self.near[i] < f32::MAX {
                    lim = lim.max(self.near[i]);
                    any = true;
                }
            }
        }
        !any || if back { z >= lim - eps } else { z <= lim + eps }
    }
}

fn inside(m: &[bool], n: usize, u: f32, v: f32) -> bool {
    let (x, y) = ((u * n as f32) as i32, (v * n as f32) as i32);
    let d = (n / 100).max(1) as i32;
    for dy in [-d, 0, d] {
        for dx in [-d, 0, d] {
            let (sx, sy) = (x + dx, y + dy);
            if sx >= 0 && sy >= 0 && (sx as usize) < n && (sy as usize) < n && m[sy as usize * n + sx as usize] {
                return true;
            }
        }
    }
    false
}

fn max_edge_div(res: usize) -> f32 {
    if res > 1024 { 60.0 } else { 30.0 }
}

/// Split triangles with an edge longer than `max` (1 -> 4 at the midpoints) so the photo can be
/// assigned per small face; the result is unwelded (welded again after projection).
fn split_long(p: &Prim3, max: f32) -> Prim3 {
    type Vx = (V3, V3, [f32; 2]);
    fn mid(a: &Vx, b: &Vx) -> Vx {
        let n = a.1 + b.1;
        let l = n.len();
        ((a.0 + b.0) * 0.5, if l > 0.0 { n / l } else { a.1 }, [(a.2[0] + b.2[0]) * 0.5, (a.2[1] + b.2[1]) * 0.5])
    }
    // split per EDGE (the decision and the midpoint depend only on the edge), so neighbours split
    // the same way and no T-junctions appear: closed meshes stay closed.
    let m = &p.mesh;
    let long = |a: V3, b: V3| (a - b).len() > max;
    if !m.idx.chunks_exact(3).any(|c| {
        let w = [m.pos[c[0] as usize], m.pos[c[1] as usize], m.pos[c[2] as usize]];
        long(w[0], w[1]) || long(w[1], w[2]) || long(w[2], w[0])
    }) {
        return p.clone();
    }
    let v = |i: u32| -> Vx {
        let i = i as usize;
        (m.pos[i], m.nrm[i], m.uv.get(i).copied().unwrap_or([0.0, 0.0]))
    };
    let mut tris: Vec<[Vx; 3]> = m.idx.chunks_exact(3).map(|c| [v(c[0]), v(c[1]), v(c[2])]).collect();
    for _ in 0..10 {
        let mut next = Vec::with_capacity(tris.len() * 2);
        let mut changed = false;
        for t in tris {
            let sp = [long(t[0].0, t[1].0), long(t[1].0, t[2].0), long(t[2].0, t[0].0)];
            match sp.iter().filter(|&&x| x).count() {
                0 => next.push(t),
                3 => {
                    let (a, b, c) = (mid(&t[0], &t[1]), mid(&t[1], &t[2]), mid(&t[2], &t[0]));
                    next.extend([[t[0], a, c], [a, t[1], b], [c, b, t[2]], [a, b, c]]);
                }
                1 => {
                    let k = sp.iter().position(|&x| x).unwrap_or(0);
                    let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                    let x = mid(&a, &b);
                    next.extend([[a, x, c], [x, b, c]]);
                }
                _ => {
                    // two split edges: rotate so edges (a,b) and (b,c) are split, (c,a) is not
                    let k = sp.iter().position(|&x| !x).map_or(0, |u| (u + 1) % 3);
                    let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                    let (x, y) = (mid(&a, &b), mid(&b, &c));
                    next.extend([[x, b, y], [a, x, y], [a, y, c]]);
                }
            }
            changed |= sp.iter().any(|&x| x);
        }
        tris = next;
        if !changed {
            break;
        }
    }
    let mut q = p.clone();
    q.mesh = Mesh::default();
    for t in tris {
        let base = q.mesh.pos.len() as u32;
        for x in t {
            q.mesh.pos.push(x.0);
            q.mesh.nrm.push(x.1);
            q.mesh.uv.push(x.2);
        }
        q.mesh.idx.extend([base, base + 1, base + 2]);
    }
    q
}

/// Load, fit and project every photo onto `model` (nodes `0..upto` are used for the fit;
/// every node gets projected). New materials are appended; their textures come from `textures`.
/// `still[i]` = node i keeps its shape (no outline warp).
pub fn apply(
    model: &mut Model,
    upto: usize,
    specs: &[PhotoSpec],
    dir: &Path,
    res: usize,
    still: &[bool],
    warns: &mut Vec<String>,
) -> Applied {
    let mut out = Applied::default();
    let tris = world_tris(model, upto);
    if tris.is_empty() {
        return out;
    }
    for s in specs {
        let p = dir.join(&s.path);
        let f = match frame(&p, s.crop, res) {
            Ok(f) => f,
            Err(e) => {
                warns.push(format!("{}: photo \"{}\": {e} - photo ignored", s.line, s.path));
                continue;
            }
        };
        let (cam, iou) = fit(&tris, &f, s);
        let mat = model.mats.len();
        let mut spec = MatSpec { base: MatBase::Color([1.0, 1.0, 1.0]), rough: Some(0.85), ..Default::default() };
        spec.tex = res as u32;
        let mut m = material::resolve(&spec);
        m.key = format!("photo{}", out.fits.len() + 1);
        m.textured = true;
        model.mats.push(m);
        out.fits.push(Fitted { cam, frame: f, iou, mat });
    }
    if out.fits.is_empty() {
        return out;
    }
    if specs.first().is_some_and(|s| s.warp) {
        let f0 = &out.fits[0];
        let iou = warp(model, upto, &f0.cam, &f0.frame, still);
        out.fits[0].iou = iou;
    }
    // white objects on light backdrops leave holes in the cut-out; well inside a good fit the
    // photo shows the object, so those pixels are trusted
    let fit_tris = world_tris(model, upto);
    for fd in out.fits.iter_mut() {
        if fd.iou >= 0.8 {
            let sil = silhouette(&fit_tris, &fd.cam, fd.frame.n);
            trust_inside(&mut fd.frame, &sil);
        }
    }
    let all = world_tris(model, model.nodes.len());
    let rad = model.bounds.size().len().max(1e-3);
    let views: Vec<(Depth, (V3, V3, V3))> =
        out.fits.iter().map(|f| (depth(&all, &f.cam, 384), f.cam.basis())).collect();
    let old_mats = model.mats.len();
    let mut tint_of: std::collections::HashMap<(usize, usize), usize> = Default::default();
    for ni in 0..model.nodes.len() {
        let npos = model.nodes[ni].pos;
        let prims = std::mem::take(&mut model.nodes[ni].prims);
        let mut photo_m: Vec<Mesh> = (0..out.fits.len()).map(|_| Mesh::default()).collect();
        let mut rest: Vec<(usize, Mesh, [f64; 4])> = Vec::new();
        for p0 in &prims {
            let p = &split_long(p0, rad / max_edge_div(res));
            let mut keep = Mesh::default();
            let mut sum = [0f64; 4];
            for c in p.mesh.idx.chunks_exact(3) {
                let ids = [c[0] as usize, c[1] as usize, c[2] as usize];
                let w = ids.map(|i| p.mesh.pos[i] + npos);
                let nrm = (w[1] - w[0]).cross(w[2] - w[0]);
                let area = nrm.len();
                let nrm = if area > 0.0 { nrm / area } else { nrm };
                let cen = (w[0] + w[1] + w[2]) / 3.0;
                let mut pick: Option<(usize, f32)> = None;
                for (k, fd) in out.fits.iter().enumerate() {
                    let (d, b) = &views[k];
                    let cosv = nrm.dot(b.2 * -1.0);
                    let back = cosv < 0.0;
                    if back && !specs_back(specs, k) {
                        continue;
                    }
                    if cosv.abs() < 0.02 {
                        continue;
                    }
                    let eps = 0.012 * rad;
                    let pts = [w[0], w[1], w[2], cen];
                    let vis = pts
                        .iter()
                        .filter(|q| {
                            let (u, v, z) = fd.cam.uvz(**q, b);
                            d.vis(u, v, z, eps, back) && inside(&fd.frame.mask, fd.frame.n, u, v)
                        })
                        .count();
                    if vis < 3 {
                        continue;
                    }
                    let sc = if back { cosv.abs() * 0.6 } else { cosv };
                    if pick.is_none_or(|(_, s)| sc > s) {
                        pick = Some((k, sc));
                    }
                }
                if let Some((k, _)) = pick {
                    let fd = &out.fits[k];
                    let b = &views[k].1;
                    let m = &mut photo_m[k];
                    let base = m.pos.len() as u32;
                    for &i in &ids {
                        let (u, v, _) = fd.cam.uvz(p.mesh.pos[i] + npos, b);
                        m.pos.push(p.mesh.pos[i]);
                        m.nrm.push(p.mesh.nrm[i]);
                        // forge UVs are v-up (GL); the photo frame is v-down
                        m.uv.push([u.clamp(0.0, 1.0), 1.0 - v.clamp(0.0, 1.0)]);
                    }
                    m.idx.extend([base, base + 1, base + 2]);
                    let (u, v, _) = fd.cam.uvz(cen, b);
                    let n = fd.frame.n;
                    let (x, y) = (((u * n as f32) as usize).min(n - 1), ((v * n as f32) as usize).min(n - 1));
                    let px = &fd.frame.rgb[(y * n + x) * 3..(y * n + x) * 3 + 3];
                    let a = area as f64;
                    for q in 0..3 {
                        sum[q] += px[q] as f64 * a;
                    }
                    sum[3] += a;
                } else {
                    let base = keep.pos.len() as u32;
                    for &i in &ids {
                        keep.pos.push(p.mesh.pos[i]);
                        keep.nrm.push(p.mesh.nrm[i]);
                        keep.uv.push(p.mesh.uv[i]);
                    }
                    keep.idx.extend([base, base + 1, base + 2]);
                }
            }
            rest.push((p.mat, keep, sum));
        }
        // smooth shading across the node: corners at one position share the normals of faces within 40°
        {
            let mut all: Vec<&mut Mesh> = rest.iter_mut().map(|r| &mut r.1).chain(photo_m.iter_mut()).collect();
            auto_smooth(&mut all, 40f32.to_radians().cos());
        }
        let mut new_prims = Vec::new();
        for (mi, mesh, sum) in rest {
            if mesh.idx.is_empty() {
                continue;
            }
            let mut mat = mi;
            if sum[3] > 0.0 && mi < old_mats && specs.iter().all(|s| s.tint) {
                let col = [0, 1, 2].map(|q| (sum[q] / sum[3] / 255.0) as f32);
                let key =
                    (mi, ((col[0] * 31.0) as usize) << 10 | ((col[1] * 31.0) as usize) << 5 | (col[2] * 31.0) as usize);
                mat = *tint_of.entry(key).or_insert_with(|| {
                    let mut sp = model.mats[mi].spec.clone();
                    sp.tint = Some(col);
                    if let MatBase::Preset { color, .. } = &mut sp.base {
                        *color = None;
                    }
                    let mut m = material::resolve(&sp);
                    m.key = format!("{}_ph", m.key);
                    model.mats.push(m);
                    model.mats.len() - 1
                });
            }
            new_prims.push(Prim3 { mat, mesh: weld_uv(mesh) });
        }
        for (k, m) in photo_m.into_iter().enumerate() {
            if !m.idx.is_empty() {
                new_prims.push(Prim3 { mat: out.fits[k].mat, mesh: weld_uv(m) });
            }
        }
        model.nodes[ni].prims = new_prims;
    }
    out
}

// ---------------------------------------------------------------- outline warp

/// Nearest seed for every pixel (jump flooding); `None` where there is no seed at all.
fn nearest_seed(r: usize, seed: &[bool]) -> Vec<Option<(u16, u16)>> {
    let mut near: Vec<Option<(u16, u16)>> =
        (0..r * r).map(|i| if seed[i] { Some(((i % r) as u16, (i / r) as u16)) } else { None }).collect();
    let d2 = |x: usize, y: usize, s: (u16, u16)| {
        let (dx, dy) = (x as i32 - s.0 as i32, y as i32 - s.1 as i32);
        dx * dx + dy * dy
    };
    let mut k = r.next_power_of_two() / 2;
    while k >= 1 {
        let prev = near.clone();
        for y in 0..r {
            for x in 0..r {
                let mut best = near[y * r + x];
                for dy in [-1i32, 0, 1] {
                    for dx in [-1i32, 0, 1] {
                        let (sx, sy) = (x as i32 + dx * k as i32, y as i32 + dy * k as i32);
                        if sx < 0 || sy < 0 || sx >= r as i32 || sy >= r as i32 {
                            continue;
                        }
                        if let Some(s) = prev[sy as usize * r + sx as usize]
                            && best.is_none_or(|b| d2(x, y, s) < d2(x, y, b))
                        {
                            best = Some(s);
                        }
                    }
                }
                near[y * r + x] = best;
            }
        }
        k /= 2;
    }
    near
}

fn edge_of(r: usize, m: &[bool]) -> Vec<bool> {
    (0..r * r)
        .map(|i| {
            let (x, y) = (i % r, i / r);
            m[i] && (x == 0 || y == 0 || x + 1 == r || y + 1 == r || !m[i - 1] || !m[i + 1] || !m[i - r] || !m[i + r])
        })
        .collect()
}

/// Smooth fill of sparse 2D vectors over the whole grid (weighted push-pull, then a box blur).
fn diffuse(r: usize, val: &[[f32; 2]], w: &[f32]) -> Vec<[f32; 2]> {
    let mut levels: Vec<(usize, Vec<[f32; 3]>)> =
        vec![(r, val.iter().zip(w).map(|(v, &w)| [v[0] * w, v[1] * w, w]).collect())];
    while levels.last().unwrap().0 > 1 {
        let (n, cur) = levels.last().unwrap();
        let m = n.div_ceil(2);
        let mut nx = vec![[0f32; 3]; m * m];
        for y in 0..*n {
            for x in 0..*n {
                let c = cur[y * n + x];
                let o = &mut nx[(y / 2) * m + x / 2];
                for k in 0..3 {
                    o[k] += c[k];
                }
            }
        }
        levels.push((m, nx));
    }
    let mut up: Vec<[f32; 2]> = vec![[0.0, 0.0]];
    for (n, cur) in levels.iter().rev() {
        let m = (up.len() as f32).sqrt() as usize;
        let mut out = vec![[0f32; 2]; n * n];
        for y in 0..*n {
            for x in 0..*n {
                let c = cur[y * n + x];
                let coarse = up[((y / 2).min(m - 1)) * m + (x / 2).min(m - 1)];
                let a = (c[2] / 1.0).min(1.0);
                let own = if c[2] > 0.0 { [c[0] / c[2], c[1] / c[2]] } else { coarse };
                out[y * n + x] = [own[0] * a + coarse[0] * (1.0 - a), own[1] * a + coarse[1] * (1.0 - a)];
            }
        }
        up = out;
    }
    // box blur, radius 5, three times (a smooth field keeps the surface free of folds)
    const BR: usize = 5;
    for _ in 0..3 {
        let src = up.clone();
        for y in 0..r {
            for x in 0..r {
                let mut s = [0f32; 2];
                let mut c = 0.0;
                for yy in y.saturating_sub(BR)..(y + BR + 1).min(r) {
                    for xx in x.saturating_sub(BR)..(x + BR + 1).min(r) {
                        s[0] += src[yy * r + xx][0];
                        s[1] += src[yy * r + xx][1];
                        c += 1.0;
                    }
                }
                up[y * r + x] = [s[0] / c, s[1] / c];
            }
        }
    }
    up
}

/// Bend the model (not skinned nodes) in the plane of the photo camera so its outline follows the
/// photo outline; depth stays as it is, so the 3D structure is kept. Returns the new IoU.
fn warp(model: &mut Model, upto: usize, cam: &PCam, f: &Frame, still: &[bool]) -> f32 {
    let r = 192;
    let m = mask_small(f, r);
    let me = edge_of(r, &m);
    let near_m = nearest_seed(r, &me);
    let b = cam.basis();
    let maxd = 0.06 * r as f32;
    let px = 2.0 * cam.half / r as f32;
    let mut last = -1.0;
    let mut saved: Vec<Vec<Vec<V3>>> = Vec::new();
    for it in 0..6 {
        let tris = world_tris(model, upto);
        let s = silhouette(&tris, cam, r);
        let now = iou(&s, &m);
        if now < last + 0.002 {
            // no real gain: go back to the previous shape and stop
            if now < last {
                for (n, ps) in model.nodes.iter_mut().zip(&saved) {
                    for (p, q) in n.prims.iter_mut().zip(ps) {
                        p.mesh.pos.clone_from(q);
                    }
                }
            } else {
                last = now;
            }
            break;
        }
        last = now;
        if it == 5 {
            break;
        }
        saved = model.nodes.iter().map(|n| n.prims.iter().map(|p| p.mesh.pos.clone()).collect()).collect();
        let se = edge_of(r, &s);
        let near_s = nearest_seed(r, &se);
        let mut val = vec![[0f32; 2]; r * r];
        let mut w = vec![0f32; r * r];
        // model edge -> nearest photo edge
        for i in 0..r * r {
            if !se[i] {
                continue;
            }
            let Some(q) = near_m[i] else { continue };
            let d = [q.0 as f32 - (i % r) as f32, q.1 as f32 - (i / r) as f32];
            if d[0].hypot(d[1]) <= maxd {
                val[i][0] += d[0];
                val[i][1] += d[1];
                w[i] += 1.0;
            }
        }
        // photo edge -> nearest model edge (pulls the model over parts it misses)
        for i in 0..r * r {
            if !me[i] || s[i] {
                continue;
            }
            let Some(p) = near_s[i] else { continue };
            let d = [(i % r) as f32 - p.0 as f32, (i / r) as f32 - p.1 as f32];
            if d[0].hypot(d[1]) <= maxd {
                let j = p.1 as usize * r + p.0 as usize;
                val[j][0] += d[0];
                val[j][1] += d[1];
                w[j] += 1.0;
            }
        }
        for i in 0..r * r {
            if w[i] > 0.0 {
                val[i] = [val[i][0] / w[i], val[i][1] / w[i]];
                w[i] = 1.0;
            }
        }
        let field = diffuse(r, &val, &w);
        let sample = |u: f32, v: f32| -> [f32; 2] {
            let (x, y) =
                ((u * r as f32 - 0.5).clamp(0.0, r as f32 - 1.001), (v * r as f32 - 0.5).clamp(0.0, r as f32 - 1.001));
            let (x0, y0) = (x as usize, y as usize);
            let (fx, fy) = (x - x0 as f32, y - y0 as f32);
            let g = |xx: usize, yy: usize| field[yy.min(r - 1) * r + xx.min(r - 1)];
            let (a, bb, c, d) = (g(x0, y0), g(x0 + 1, y0), g(x0, y0 + 1), g(x0 + 1, y0 + 1));
            [0, 1].map(|k| (a[k] * (1.0 - fx) + bb[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy)
        };
        let step = 0.8;
        for (ni, n) in model.nodes.iter_mut().enumerate() {
            if n.skin.is_some() || still.get(ni).copied().unwrap_or(false) {
                continue;
            }
            let np = n.pos;
            for p in n.prims.iter_mut() {
                for q in p.mesh.pos.iter_mut() {
                    let (u, v, _) = cam.uvz(*q + np, &b);
                    let d = sample(u, v);
                    *q += b.0 * (d[0] * px * step) - b.1 * (d[1] * px * step);
                }
            }
        }
    }
    // normals follow the new shape
    for n in model.nodes.iter_mut() {
        if n.skin.is_some() {
            continue;
        }
        for p in n.prims.iter_mut() {
            renormal(&mut p.mesh);
        }
    }
    last
}

/// Recompute normals after a shape change: face normals are summed over all vertices at the same
/// position whose old normals agreed (so hard edges stay hard and smooth seams stay smooth).
fn renormal(m: &mut Mesh) {
    let key = |p: V3| ((p.x * 1e5).round() as i64, (p.y * 1e5).round() as i64, (p.z * 1e5).round() as i64);
    let mut fsum = vec![V3::ZERO; m.pos.len()];
    for c in m.idx.chunks_exact(3) {
        let (a, b, d) = (m.pos[c[0] as usize], m.pos[c[1] as usize], m.pos[c[2] as usize]);
        let fnrm = (b - a).cross(d - a);
        for &i in c {
            fsum[i as usize] += fnrm;
        }
    }
    let mut groups: std::collections::HashMap<(i64, i64, i64), Vec<usize>> = Default::default();
    for (i, p) in m.pos.iter().enumerate() {
        groups.entry(key(*p)).or_default().push(i);
    }
    let old = m.nrm.clone();
    for g in groups.values() {
        for &i in g {
            let mut a = V3::ZERO;
            for &k in g {
                if old[k].dot(old[i]) > 0.7 {
                    a += fsum[k];
                }
            }
            let l = a.len();
            if l > 1e-12 {
                m.nrm[i] = a / l;
            }
        }
    }
}

/// Per-corner normals for triangle soups: each corner gets the area-weighted sum of the face
/// normals at its position that are within the crease angle of its own face.
fn auto_smooth(ms: &mut [&mut Mesh], cos_lim: f32) {
    let key = |p: V3| ((p.x * 1e5).round() as i64, (p.y * 1e5).round() as i64, (p.z * 1e5).round() as i64);
    let mut groups: std::collections::HashMap<(i64, i64, i64), Vec<(usize, usize)>> = Default::default();
    let mut fnrm: Vec<Vec<V3>> = Vec::new();
    for (mi, m) in ms.iter().enumerate() {
        let mut f = Vec::with_capacity(m.idx.len() / 3);
        for (t, c) in m.idx.chunks_exact(3).enumerate() {
            let (a, b, d) = (m.pos[c[0] as usize], m.pos[c[1] as usize], m.pos[c[2] as usize]);
            f.push((b - a).cross(d - a));
            for &i in c {
                groups.entry(key(m.pos[i as usize])).or_default().push((mi, t));
            }
        }
        fnrm.push(f);
    }
    for (mi, m) in ms.iter_mut().enumerate() {
        let mut nn = m.nrm.clone();
        for (t, c) in m.idx.chunks_exact(3).enumerate() {
            let own = fnrm[mi][t];
            let ol = own.len();
            if ol < 1e-20 {
                continue;
            }
            let o = own / ol;
            for &i in c {
                let mut a = V3::ZERO;
                for &(mj, tj) in &groups[&key(m.pos[i as usize])] {
                    let f = fnrm[mj][tj];
                    let l = f.len();
                    if l > 1e-20 && (f / l).dot(o) >= cos_lim {
                        a += f;
                    }
                }
                let l = a.len();
                if l > 1e-20 {
                    nn[i as usize] = a / l;
                }
            }
        }
        m.nrm = nn;
    }
}

fn specs_back(specs: &[PhotoSpec], k: usize) -> bool {
    specs.get(k).is_none_or(|s| s.back)
}

/// Merge vertices with equal position, normal and uv (keeps the mesh small).
fn weld_uv(m: Mesh) -> Mesh {
    let mut map: std::collections::HashMap<[u32; 8], u32> = Default::default();
    let mut o = Mesh::default();
    for &i in &m.idx {
        let i = i as usize;
        let (p, n, t) = (m.pos[i], m.nrm[i], m.uv[i]);
        let k = [p.x, p.y, p.z, n.x, n.y, n.z, t[0], t[1]].map(f32::to_bits);
        let id = *map.entry(k).or_insert_with(|| {
            o.pos.push(p);
            o.nrm.push(n);
            o.uv.push(t);
            o.pos.len() as u32 - 1
        });
        o.idx.push(id);
    }
    o
}

/// The texture of a fitted photo.
pub fn texture(f: &Fitted) -> Tex {
    let n = f.frame.n;
    let base: Vec<u8> = f.frame.rgb.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect();
    Tex::flat(n, base, 0.85, 0.0)
}

/// The comparison sheet of one photo: photo | model from the photo camera | silhouette overlap.
pub fn sheet(model: &Model, upto: usize, texs: &[Option<Tex>], f: &Fitted, size: usize) -> crate::render::Img {
    let r = crate::render::ortho(model, texs, f.cam.to_eye(), f.cam.c, f.cam.half, size);
    let tris = world_tris(model, upto);
    let sil = silhouette(&tris, &f.cam, size);
    let n = f.frame.n;
    let w = size * 3 + 8;
    let mut rgb = vec![255u8; w * size * 3];
    for y in 0..size {
        for x in 0..size {
            let (sx, sy) = (x * n / size, y * n / size);
            let src = &f.frame.orig[(sy * n + sx) * 3..(sy * n + sx) * 3 + 3];
            rgb[(y * w + x) * 3..(y * w + x) * 3 + 3].copy_from_slice(src);
            let ri = (y * size + x) * 3;
            let d = (y * w + size + 4 + x) * 3;
            rgb[d..d + 3].copy_from_slice(&r.rgb[ri..ri + 3]);
            let (a, b) = (f.frame.mask[sy * n + sx], sil[y * size + x]);
            let c = match (a, b) {
                (true, true) => [190, 190, 190],
                (true, false) => [220, 40, 40],
                (false, true) => [40, 90, 230],
                _ => [255, 255, 255],
            };
            let d = (y * w + 2 * size + 8 + x) * 3;
            rgb[d..d + 3].copy_from_slice(&c);
        }
    }
    crate::render::Img { w, h: size, rgb }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photo_line_fits_a_box_and_keeps_it_closed() {
        let dir = std::env::temp_dir().join(format!("forge_photo_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // a 0.4 x 0.6 box seen from the front: dark rectangle (2:3) on a light gradient, top half red
        let (w, h) = (300u32, 300u32);
        let img = image::RgbImage::from_fn(w, h, |x, y| {
            let inside = (90..=210).contains(&x) && (60..=240).contains(&y);
            if !inside {
                let g = 200 + (y * 50 / h) as u8;
                image::Rgb([g, g, g])
            } else if y < 150 {
                image::Rgb([180, 30, 30])
            } else {
                image::Rgb([30, 30, 120])
            }
        });
        img.save(dir.join("p.png")).unwrap();
        let src = "photo \"p.png\" az=0 el=0\npart b mat=oak\n  box 0.4 0.6 0.2 at 0 0.3 0\n";
        let file = dir.join("t.forge");
        let opts = crate::pipeline::BuildOpts::default();
        let (b, d) = crate::extras::build_seeded(file.to_str().unwrap(), src, &opts, 0);
        let b = b.unwrap_or_else(|| panic!("{d:?}"));
        let f = &b.photo.fits[0];
        assert!(f.iou > 0.9, "iou {}", f.iou);
        assert!(f.cam.az.abs() < 6.0 && f.cam.el.abs() < 6.0, "{:?}", (f.cam.az, f.cam.el));
        // the front faces got the photo, the top half samples red, the bottom half blue
        let tex = texture(f);
        let m = &b.model;
        let node = &m.nodes[0];
        let ph = node.prims.iter().find(|p| p.mat == f.mat).expect("photo mesh");
        for (i, uv) in ph.mesh.uv.iter().enumerate() {
            let y = ph.mesh.pos[i].y + node.pos.y;
            if ph.mesh.nrm[i].z > 0.9 && (y - 0.3).abs() > 0.08 && (y - 0.3).abs() < 0.25 {
                let (c, _, _) = tex.sample(uv[0], 1.0 - uv[1]);
                if y > 0.3 {
                    assert!(c[0] > 0.5 && c[2] < 0.3, "top {c:?}");
                } else {
                    assert!(c[2] > 0.3 && c[0] < 0.3, "bottom {c:?}");
                }
            }
        }
        // still watertight after the split into photo / rest
        let mut pos = vec![];
        let mut tris = vec![];
        for p in &node.prims {
            let o = pos.len() as u32;
            pos.extend(p.mesh.pos.iter().copied());
            tris.extend(p.mesh.idx.chunks_exact(3).map(|c| [c[0] + o, c[1] + o, c[2] + o]));
        }
        assert!(crate::mesh::closed_tris(&pos, tris.into_iter()), "not closed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mask_finds_a_dark_disc_on_white() {
        let (w, h) = (64, 48);
        let mut px = vec![255u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                if (x as f32 - 32.0).powi(2) + (y as f32 - 24.0).powi(2) < 100.0 {
                    px[(y * w + x) * 4..(y * w + x) * 4 + 3].copy_from_slice(&[40, 60, 120]);
                }
            }
        }
        let m = mask_of(w, h, &px);
        assert!(m[24 * w + 32] && !m[2 * w + 2]);
        let area = m.iter().filter(|&&b| b).count();
        assert!((280..360).contains(&area), "{area}");
    }

    #[test]
    fn push_pull_fills_background_with_object_colour() {
        let n = 16;
        let mut rgb = vec![255u8; n * n * 3];
        let mut mask = vec![false; n * n];
        for i in 0..n * 4 {
            mask[i] = true;
            rgb[i * 3..i * 3 + 3].copy_from_slice(&[200, 10, 10]);
        }
        let o = push_pull(n, &rgb, &mask);
        let last = (n * n - 1) * 3;
        assert!(o[last] > 150 && o[last + 1] < 60, "{:?}", &o[last..last + 3]);
    }

    #[test]
    fn camera_front_maps_x_right_y_up() {
        let c = PCam { az: 0.0, el: 0.0, c: V3::ZERO, half: 1.0 };
        let b = c.basis();
        let (u, v, _) = c.uvz(v3(0.5, 0.5, 0.0), &b);
        assert!((u - 0.75).abs() < 1e-5 && (v - 0.25).abs() < 1e-5);
        let side = PCam { az: 90.0, ..c };
        let (u, _, z) = side.uvz(v3(0.0, 0.0, -0.5), &side.basis());
        assert!(u > 0.5 && z.abs() < 1e-5, "{u} {z}");
    }
}
