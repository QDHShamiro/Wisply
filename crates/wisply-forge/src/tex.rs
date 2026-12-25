//! Procedural PBR textures: one tileable set (baseColor, ORM, normal, emissive) per material,
//! baked in parallel, plus PNG encoding/decoding.

use crate::material::{Kind, Material, Preset};
use crate::math::{clamp01, hash3, lerp, smoothstep};
use crate::scene::MatBase;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};

/// A texture set, cheap to clone. It is made as pixels or read back as PNG files; the other form
/// is worked out when somebody asks for it.
#[derive(Clone, Debug)]
pub struct Tex {
    pub size: usize,
    pub alpha: bool,
    data: Arc<Data>,
}

#[derive(Debug)]
struct Data {
    glow: bool,
    /// stands for the content: the store's name of it, else a hash of the pixels
    id: OnceLock<String>,
    px: OnceLock<Px>,
    png: OnceLock<TexPng>,
}

/// The pixels of a texture set. All maps are `size`×`size`, row-major, top row first.
#[derive(Debug, Clone)]
pub struct Px {
    /// RGBA8 sRGB
    pub base: Vec<u8>,
    /// RGB8: R = ambient occlusion, G = roughness, B = metallic (glTF layout)
    pub orm: Vec<u8>,
    /// RGB8 tangent-space normal (OpenGL / glTF: +Y up)
    pub nrm: Vec<u8>,
    /// RGB8 sRGB emissive, if the material glows
    pub emit: Option<Vec<u8>>,
}

/// Encoded PNG files of a texture set.
#[derive(Debug, Clone)]
pub struct TexPng {
    pub base: Vec<u8>,
    pub orm: Vec<u8>,
    pub nrm: Vec<u8>,
    pub emit: Option<Vec<u8>>,
}

impl Tex {
    pub fn new(size: usize, alpha: bool, px: Px) -> Tex {
        let glow = px.emit.is_some();
        let data = Data { glow, id: OnceLock::new(), px: px.into(), png: OnceLock::new() };
        Tex { size, alpha, data: Arc::new(data) }
    }
    /// A set read back from PNG files; None if one of them is not `size`×`size`.
    pub fn from_png(size: usize, alpha: bool, png: TexPng) -> Option<Tex> {
        let side = u32::try_from(size).ok().filter(|s| (1..=8192).contains(s))?.to_be_bytes();
        // width and height stand at a fixed place in the first block
        let fits = |b: &[u8]| b.get(16..20) == Some(&side[..]) && b.get(20..24) == Some(&side[..]);
        if ![&png.base, &png.orm, &png.nrm].into_iter().chain(&png.emit).all(|b| fits(b)) {
            return None;
        }
        let data = Data { glow: png.emit.is_some(), id: OnceLock::new(), px: OnceLock::new(), png: png.into() };
        Some(Tex { size, alpha, data: Arc::new(data) })
    }
    /// The pixels.
    pub fn px(&self) -> &Px {
        self.data.px.get_or_init(|| {
            let n = self.size * self.size;
            // a file that cannot be read stays grey
            let read = |b: Option<&Vec<u8>>| {
                let got = b.and_then(|b| decode_png(std::io::Cursor::new(b)).ok());
                got.filter(|g| g.2.len() == n * 4).map_or_else(|| [128, 128, 128, 255].repeat(n), |g| g.2)
            };
            let rgb = |b: Option<&Vec<u8>>| read(b).chunks_exact(4).flat_map(|c| [c[0], c[1], c[2]]).collect();
            let png = self.data.png.get();
            Px {
                base: read(png.map(|p| &p.base)),
                orm: rgb(png.map(|p| &p.orm)),
                nrm: rgb(png.map(|p| &p.nrm)),
                emit: png.and_then(|p| p.emit.as_ref()).map(|e| rgb(Some(e))),
            }
        })
    }
    /// PNG bytes, encoded once and shared by every exporter.
    pub fn png(&self) -> &TexPng {
        self.data.png.get_or_init(|| {
            let (s, px) = (self.size as u32, self.px());
            TexPng {
                base: encode_png(&px.base, s, s, if self.alpha { 4 } else { 3 }, true),
                orm: encode_png(&px.orm, s, s, 3, false),
                nrm: encode_png(&px.nrm, s, s, 3, false),
                emit: px.emit.as_ref().map(|e| encode_png(e, s, s, 3, false)),
            }
        })
    }
    /// Do the PNG files hold every pixel (the alpha channel is only written for see-through sets)?
    pub fn png_is_exact(&self) -> bool {
        self.alpha || self.px().base.chunks_exact(4).all(|c| c[3] == 255)
    }
    /// Has it an emissive map?
    pub fn glows(&self) -> bool {
        self.data.glow
    }
    /// Give the content a name; the first one stays.
    pub fn name(&self, id: String) {
        let _ = self.data.id.set(id);
    }
    /// Equal ids mean equal content.
    pub fn id(&self) -> &str {
        self.data.id.get_or_init(|| {
            let mut k = crate::store::Key::new("pixels", "");
            let Px { base, orm, nrm, emit } = self.px();
            k.dbg(&(self.size, self.alpha));
            [base, orm, nrm].into_iter().chain(emit).for_each(|b| k.bytes(b));
            k.hex()
        })
    }
    /// The same set with another normal map (ignored if it has another size).
    pub fn with_normals(self, nrm: Option<Vec<u8>>) -> Tex {
        match nrm.filter(|n| n.len() == self.size * self.size * 3) {
            Some(nrm) => Tex::new(self.size, self.alpha, Px { nrm, ..self.px().clone() }),
            None => self,
        }
    }
    /// A texture from an RGBA8 image with constant roughness/metal and a flat normal map.
    pub fn flat(size: usize, base: Vec<u8>, rough: f32, metal: f32) -> Tex {
        let to8 = |c: f32| (clamp01(c) * 255.0 + 0.5) as u8;
        let orm = [255, to8(rough), to8(metal)].repeat(size * size);
        let nrm = [128u8, 128, 255].repeat(size * size);
        Tex::new(size, false, Px { base, orm, nrm, emit: None })
    }
    /// Nearest sample of base colour (sRGB 0..1) and roughness/metal at uv (wraps).
    pub fn sample(&self, u: f32, v: f32) -> ([f32; 3], f32, f32) {
        let n = self.size;
        let x = ((u - u.floor()) * n as f32) as usize % n;
        let y = ((v - v.floor()) * n as f32) as usize % n;
        let i = y * n + x;
        let b = &self.px().base[i * 4..i * 4 + 3];
        let o = &self.px().orm[i * 3..i * 3 + 3];
        ([b[0] as f32 / 255.0, b[1] as f32 / 255.0, b[2] as f32 / 255.0], o[1] as f32 / 255.0, o[2] as f32 / 255.0)
    }
}

/// Encode RGB/RGBA8 to PNG. `chan` = 3 or 4 (with 4 and `drop_alpha` false the alpha stays).
fn encode_png(data: &[u8], w: u32, h: u32, chan: usize, from_rgba: bool) -> Vec<u8> {
    let rgb: Vec<u8>;
    let src: &[u8] = if from_rgba && chan == 3 {
        rgb = data.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2]]).collect();
        &rgb
    } else {
        data
    };
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, w, h);
        e.set_color(match chan {
            4 => png::ColorType::Rgba,
            1 => png::ColorType::Grayscale,
            _ => png::ColorType::Rgb,
        });
        e.set_depth(png::BitDepth::Eight);
        e.set_compression(png::Compression::Fast);
        if let Ok(mut wr) = e.write_header() {
            let _ = wr.write_image_data(src);
        }
    }
    out
}

/// Encode a grey image (one byte per pixel) as PNG.
pub fn png_grey(data: &[u8], w: usize, h: usize) -> Vec<u8> {
    encode_png(data, w as u32, h as u32, 1, false)
}

/// Encode an RGB image as PNG.
pub fn png_rgb(data: &[u8], w: usize, h: usize) -> Vec<u8> {
    encode_png(data, w as u32, h as u32, 3, false)
}

/// Write a grey (chan 1), RGB (chan 3) or RGBA (chan 4) image as PNG.
pub fn write_png(p: &Path, data: &[u8], w: usize, h: usize, chan: usize) -> std::io::Result<()> {
    let bytes = encode_png(data, w as u32, h as u32, chan, false);
    crate::write_file(p, &bytes)
}

/// Decode a PNG file to RGBA8 (size, pixels).
pub fn read_png_rgba(p: &Path) -> Result<(usize, usize, Vec<u8>), String> {
    let f = std::fs::File::open(p).map_err(|e| e.to_string())?;
    decode_png(std::io::BufReader::new(f))
}

fn decode_png(src: impl std::io::BufRead + std::io::Seek) -> Result<(usize, usize, Vec<u8>), String> {
    let mut d = png::Decoder::new(src);
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = d.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; r.output_buffer_size().ok_or("png too big")?];
    let info = r.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let (w, h) = (info.width as usize, info.height as usize);
    let px = w * h;
    let out = match info.color_type {
        png::ColorType::Rgba => buf[..px * 4].to_vec(),
        png::ColorType::Rgb => buf[..px * 3].chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => {
            buf[..px * 2].chunks_exact(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect()
        }
        _ => buf[..px].iter().flat_map(|&g| [g, g, g, 255]).collect(),
    };
    Ok((w, h, out))
}

/// Resample RGBA8 to n×n (nearest) so custom textures fit the shared layout.
fn resample(w: usize, h: usize, px: &[u8], n: usize) -> Vec<u8> {
    let mut out = vec![0u8; n * n * 4];
    for y in 0..n {
        let sy = y * h / n;
        for x in 0..n {
            let sx = x * w / n;
            let s = (sy * w + sx) * 4;
            out[(y * n + x) * 4..(y * n + x) * 4 + 4].copy_from_slice(&px[s..s + 4]);
        }
    }
    out
}

// ---------------------------------------------------------------- noise

const LAT: usize = 256;

fn lattice() -> &'static [f32] {
    static T: OnceLock<Vec<f32>> = OnceLock::new();
    T.get_or_init(|| (0..LAT * LAT).map(|i| (hash3(i as u32, 0x51ed, 7) & 0xffff) as f32 / 65535.0).collect())
}

/// `x.floor()` for the small numbers in here, without the library call it is on a plain x86.
#[inline]
fn below(x: f32) -> f32 {
    let whole = x as i32 as f32;
    if x < whole { whole - 1.0 } else { whole }
}

/// Periodic value noise in 0..1. `px`, `py` (powers of two, ≤ 256) = periods in lattice cells.
#[inline]
fn vn(t: &[f32], x: f32, y: f32, px: usize, py: usize, seed: usize) -> f32 {
    let (fx, fy) = (below(x), below(y));
    let (tx, ty) = (x - fx, y - fy);
    let (mx, my) = (px - 1, py - 1);
    let (ix, iy) = (fx as i64 as usize & mx, fy as i64 as usize & my);
    let (jx, jy) = ((ix + 1) & mx, (iy + 1) & my);
    let ox = seed.wrapping_mul(37) & (LAT - 1);
    let oy = seed.wrapping_mul(91) & (LAT - 1);
    let at = |a: usize, b: usize| t[((b + oy) & (LAT - 1)) * LAT + ((a + ox) & (LAT - 1))];
    let sx = tx * tx * (3.0 - 2.0 * tx);
    let sy = ty * ty * (3.0 - 2.0 * ty);
    let a = lerp(at(ix, iy), at(jx, iy), sx);
    let b = lerp(at(ix, jy), at(jx, jy), sx);
    lerp(a, b, sy)
}

/// Sampler for one texture: u, v in 0..1 over one tile.
struct Nz {
    t: &'static [f32],
    seed: usize,
    grid: Option<RefCell<Grid>>,
    /// the nine cells [`Nz::grains`] looked at last: middle and own value of each
    around: RefCell<((i64, i64, i64, u32), [[f32; 3]; 9])>,
}

/// Noise for the texels of a picture, worked out a whole row at a time: the same numbers as
/// [`vn`], a fraction of the work.
struct Grid {
    n: usize,
    /// texel and row now asked for
    x: usize,
    y: usize,
    at: (u32, u32),
    rows: Vec<NoiseRow>,
    /// the recipe asks in the same order for every texel
    next: usize,
    /// how far the recipe asks beside the texel along u
    shift: f32,
    /// by number of cells, and for one shift
    cols: HashMap<(usize, bool), Columns>,
}

/// Lattice cell and eased place in it of every column.
#[derive(Default)]
struct Columns {
    shift: f32,
    cell: Vec<u32>,
    ease: Vec<f32>,
    /// where each run of columns in one cell ends
    ends: Vec<u32>,
}

struct NoiseRow {
    key: (usize, usize, usize, usize),
    y: usize,
    shift: f32,
    val: Vec<f32>,
}

impl Grid {
    fn new(n: usize) -> Grid {
        Grid { n, x: 0, y: usize::MAX, at: (0, 0), rows: Vec::new(), next: 0, shift: 0.0, cols: HashMap::new() }
    }

    fn get(&mut self, t: &[f32], seed: usize, v: f32, key: (usize, usize, usize, usize)) -> f32 {
        let i = match self.rows.get(self.next) {
            Some(r) if r.key == key => self.next,
            _ => self.rows.iter().position(|r| r.key == key).unwrap_or_else(|| {
                self.rows.push(NoiseRow { key, y: usize::MAX, shift: 0.0, val: vec![0.0; self.n] });
                self.rows.len() - 1
            }),
        };
        self.next = i + 1;
        if self.rows[i].y != self.y || self.rows[i].shift != self.shift {
            self.row(t, seed, v, i);
        }
        self.rows[i].val[self.x]
    }

    fn row(&mut self, t: &[f32], seed: usize, v: f32, i: usize) {
        let (n, shift, r) = (self.n, self.shift, &mut self.rows[i]);
        let (mut pu, mut pv, oct, s) = r.key;
        (r.y, r.shift) = (self.y, shift);
        r.val.fill(0.0);
        let (mut a, mut norm) = (1.0f32, 0.0f32);
        for o in 0..oct {
            if pu > LAT || pv > LAT {
                break;
            }
            let cols = self.cols.entry((pu, shift != 0.0)).or_default();
            if cols.cell.is_empty() || cols.shift != shift {
                let at = |x: usize| (x as f32 * (1.0 / n as f32) + shift) * pu as f32;
                cols.cell.clear();
                cols.cell.extend((0..n).map(|x| (below(at(x)) as i64 as usize & (pu - 1)) as u32));
                cols.ease.clear();
                cols.ease.extend((0..n).map(|x| {
                    let tx = at(x) - below(at(x));
                    tx * tx * (3.0 - 2.0 * tx)
                }));
                cols.ends.clear();
                cols.ends.extend((1..=n).filter(|x| *x == n || cols.cell[*x] != cols.cell[*x - 1]).map(|x| x as u32));
                cols.shift = shift;
            }
            let seed = seed + s * 13 + o * 7;
            let (ox, oy) = (seed.wrapping_mul(37) & (LAT - 1), seed.wrapping_mul(91) & (LAT - 1));
            let y = v * pv as f32;
            let ty = y - below(y);
            let sy = ty * ty * (3.0 - 2.0 * ty);
            let iy = below(y) as i64 as usize & (pv - 1);
            let line = |b: usize| &t[((b + oy) & (LAT - 1)) * LAT..][..LAT];
            let (up, low) = (line(iy), line((iy + 1) & (pv - 1)));
            // start and slope of both lattice lines in every cell
            let mut cell = [[0.0f32; 4]; LAT];
            for (c, cell) in cell.iter_mut().enumerate().take(pu) {
                let (l, r) = ((c + ox) & (LAT - 1), (((c + 1) & (pu - 1)) + ox) & (LAT - 1));
                *cell = [up[l], up[r] - up[l], low[l], low[r] - low[l]];
            }
            if cols.ends.len() * 6 > n {
                // cells of a few texels: looking each one up is less work than going cell by cell
                for ((val, sx), c) in r.val.iter_mut().zip(&cols.ease).zip(&cols.cell) {
                    let [a0, da, b0, db] = cell[*c as usize & (LAT - 1)];
                    let (up, low) = (a0 + da * sx, b0 + db * sx);
                    *val += a * (up + (low - up) * sy);
                }
            } else {
                // all texels of one cell share its numbers, so they are worked out side by side
                let mut from = 0;
                for &to in &cols.ends {
                    let to = to as usize;
                    let [a0, da, b0, db] = cell[cols.cell[from] as usize & (LAT - 1)];
                    for (val, sx) in r.val[from..to].iter_mut().zip(&cols.ease[from..to]) {
                        let (up, low) = (a0 + da * sx, b0 + db * sx);
                        *val += a * (up + (low - up) * sy);
                    }
                    from = to;
                }
            }
            norm += a;
            a *= 0.5;
            pu *= 2;
            pv *= 2;
        }
        r.val.iter_mut().for_each(|x| *x /= norm);
    }
}

impl Nz {
    fn new(seed: usize) -> Nz {
        Nz { t: lattice(), seed, grid: None, around: Default::default() }
    }
    /// For the texels of an `n`×`n` picture; say with [`Nz::at`] which one is next.
    fn on_grid(seed: usize, n: usize) -> Nz {
        Nz { grid: Some(Grid::new(n).into()), ..Nz::new(seed) }
    }
    fn at(&self, x: usize, y: usize, u: f32, v: f32) {
        if let Some(g) = &self.grid {
            let mut g = g.borrow_mut();
            (g.x, g.y, g.at, g.next, g.shift) = (x, y, (u.to_bits(), v.to_bits()), 0, 0.0);
        }
    }
    /// Ask `shift` further along u from now on; the same for a whole row. Returns the new u.
    fn beside(&self, u: f32, shift: f32) -> f32 {
        if let Some(g) = &self.grid {
            let mut g = g.borrow_mut();
            (g.at.0, g.shift) = ((u + shift).to_bits(), shift);
        }
        u + shift
    }
    /// fBm with `oct` octaves; base frequency `fu` × `fv` cells per tile (powers of two).
    fn fbm(&self, u: f32, v: f32, fu: usize, fv: usize, oct: usize, s: usize) -> f32 {
        debug_assert!(fu.is_power_of_two() && fv.is_power_of_two(), "{fu} x {fv} cells would show as a plaid");
        if let Some(g) = &self.grid {
            let mut g = g.borrow_mut();
            if g.at == (u.to_bits(), v.to_bits()) {
                return g.get(self.t, self.seed, v, (fu, fv, oct, s));
            }
        }
        let (mut a, mut sum, mut norm) = (1.0, 0.0, 0.0);
        let (mut pu, mut pv) = (fu, fv);
        for o in 0..oct {
            if pu > LAT || pv > LAT {
                break;
            }
            let n = vn(self.t, u * pu as f32, v * pv as f32, pu, pv, self.seed + s * 13 + o * 7);
            sum += a * n;
            norm += a;
            a *= 0.5;
            pu *= 2;
            pv *= 2;
        }
        sum / norm
    }
    fn n(&self, u: f32, v: f32, f: usize, oct: usize, s: usize) -> f32 {
        self.fbm(u, v, f, f, oct, s)
    }
    /// Rounded cells, `f` per tile and slightly uneven: distance to the nearest and to the second
    /// centre (in cells) and a random value of the cell.
    fn grains(&self, u: f32, v: f32, f: i64, s: u32) -> (f32, f32, f32) {
        let warp = 0.35 * f as f32 / 32.0;
        let x = u * f as f32 + (self.n(u, v, 32, 1, s as usize) - 0.5) * warp;
        let y = v * f as f32 + (self.n(u, v, 32, 1, s as usize + 1) - 0.5) * warp;
        let (cx, cy) = (below(x) as i64, below(y) as i64);
        let mut last = self.around.borrow_mut();
        if last.0 != (cx, cy, f, s) {
            let nine = (-1..=1).flat_map(|i| (-1..=1).map(move |j| (i, j)));
            for (own, (i, j)) in last.1.iter_mut().zip(nine) {
                let (a, b) = ((cx + i).rem_euclid(f), (cy + j).rem_euclid(f));
                let px = (cx + i) as f32 + 0.15 + 0.7 * self.cell(a, b, s);
                let py = (cy + j) as f32 + 0.15 + 0.7 * self.cell(a, b, s + 1);
                *own = [px, py, self.cell(a, b, s + 2)];
            }
            last.0 = (cx, cy, f, s);
        }
        let (mut near, mut second, mut id) = (9.0f32, 9.0f32, 0.0);
        for &[px, py, own] in &last.1 {
            let d = dist(px - x, py - y);
            if d < near {
                (second, near, id) = (near, d, own);
            } else {
                second = second.min(d);
            }
        }
        (near, second, id)
    }

    /// Per-cell random value in 0..1.
    fn cell(&self, a: i64, b: i64, s: u32) -> f32 {
        (hash3(a as u32, b as u32, s.wrapping_add(self.seed as u32)) & 0xffff) as f32 / 65535.0
    }
}

/// Length of a flat vector: `hypot` guards against sizes that never come up here.
#[inline]
fn dist(x: f32, y: f32) -> f32 {
    let (x, y) = (x as f64, y as f64);
    (x * x + y * y).sqrt() as f32
}

/// `x.powf(k)` for 0..=1, where many texels sit on one of the ends.
#[inline]
fn power(x: f32, k: f32) -> f32 {
    if x == 0.0 || x == 1.0 { x } else { x.powf(k) }
}

// ---------------------------------------------------------------- texel recipes

/// Floor boards along u: each with its own grain at the scale of its width, thin joints between
/// the rows and one end per row and tile, at a different place in every row.
fn board(t: &mut Texel, p: &Params, z: &Nz, u: f32, v: f32) {
    let tau = std::f32::consts::TAU;
    let row = below(v * p.boards);
    let across = v * p.boards - row;
    let id = row as i64;
    // a whole shift keeps the noise periodic, so the tile still has no seam
    let uu = z.beside(u, z.cell(id, 0, 21));
    let along = uu - below(uu);
    let bend = (z.fbm(uu, v, 2, 16, 2, 23) - 0.5) * 0.6;
    let hill = 0.5 - 0.5 * (tau * (across * 0.8 + bend + z.cell(id, 1, 22))).cos();
    let phase = 4.0 * hill + (z.fbm(uu, v, 2, 32, 2, 25) - 0.5) * 2.5;
    let f = phase - below(phase);
    let late = power(smoothstep(0.25, 0.93, f), 1.6) * (1.0 - smoothstep(0.93, 1.0, f));
    let fibre = z.fbm(uu, v, 4, 256, 1, 26) - 0.5;
    let pore = smoothstep(0.6, 0.85, z.fbm(uu, v, 16, 256, 1, 27)) * p.pores;
    let tone = z.fbm(uu, v, 2, 16, 2, 28) - 0.5;
    z.beside(u, 0.0);
    let tint = z.cell(id, 2, 24) - 0.5;
    let g = 0.22 + late * 0.35 + fibre * 0.35 + tone * 0.3 + tint * 0.45;
    // joints: about 2 mm between the rows, 4 mm at the ends
    let joint = smoothstep(0.004, 0.022, across.min(1.0 - across)) * smoothstep(0.0004, 0.0022, along.min(1.0 - along));
    t.col = mul3(mix3(p.c1, p.c2, g.clamp(0.0, 1.1)), (1.0 - 0.25 * pore) * (0.5 + 0.5 * joint));
    t.h = 0.15 + joint * (0.45 - late * 0.03 - pore * 0.12);
    t.rough = p.rough + late * 0.03 + (1.0 - joint) * 0.25;
}

#[derive(Clone, Copy)]
struct Texel {
    col: [f32; 3],
    rough: f32,
    metal: f32,
    h: f32,
    emit: f32,
    alpha: f32,
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}

fn mul3(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

struct Params {
    c1: [f32; 3],
    c2: [f32; 3],
    rough: f32,
    metal: f32,
    wear: f32,
    dirt: f32,
    age: f32,
    /// wood: growth rings on half a tile, open pores 0..1
    rings: f32,
    pores: f32,
    /// wood sawn across the rings: straight narrow lines, whole tile
    straight: bool,
    /// wood laid as floor boards: rows of boards on a tile, 0 = one piece
    boards: f32,
}

fn texel(k: Kind, p: &Params, z: &Nz, u: f32, v: f32) -> Texel {
    let (c1, c2) = (p.c1, p.c2);
    let mut t = Texel { col: c1, rough: p.rough, metal: p.metal, h: 0.5, emit: 0.0, alpha: 1.0 };
    let tau = std::f32::consts::TAU;
    match k {
        Kind::Wood if p.boards > 0.0 => board(&mut t, p, z, u, v),
        Kind::Wood => {
            // a board sawn flat from the trunk, grain along u: wide arched rings in the middle, narrow ones at
            // the sides, each ring fading into its dark late wood; over that fibres and short open pores
            let bend = 0.10 * (z.fbm(u, v, 1, 1, 2, 3) - 0.5);
            let hill = 0.5 - 0.5 * (tau * (v + bend)).cos();
            let phase = if p.straight {
                p.rings * v + (z.fbm(u, v, 1, 4, 2, 1) - 0.5) * 2.4 + (z.fbm(u, v, 4, 32, 2, 2) - 0.5) * 0.35
            } else {
                p.rings * hill + (z.fbm(u, v, 1, 4, 2, 1) - 0.5) * 5.0 + (z.fbm(u, v, 4, 32, 2, 2) - 0.5) * 0.45
            };
            let f = phase - below(phase);
            let ring = if p.straight { below(phase).rem_euclid(p.rings) } else { below(phase) };
            let (dark, tint) = (z.cell(ring as i64, 1, 9), z.cell(ring as i64, 2, 9));
            let late = power(smoothstep(0.25, 0.93, f), 1.6) * (1.0 - smoothstep(0.93, 1.0, f));
            let fibre = z.fbm(u, v, 4, 128, 2, 4) - 0.5;
            let hair = z.fbm(u, v, 16, 256, 1, 6) - 0.5;
            let mut pore = 0.0;
            if p.pores > 0.0 {
                let early = 1.0 - smoothstep(0.0, 0.45, f);
                pore = smoothstep(0.60, 0.85, z.fbm(u, v, 16, 256, 1, 7))
                    * smoothstep(0.45, 0.75, z.fbm(u, v, 32, 256, 1, 8));
                pore *= (0.3 + 0.7 * early) * p.pores;
            }
            let tone = z.fbm(u, v, 1, 4, 3, 5) - 0.5;
            let g = 0.16 + late * (0.34 + 0.4 * dark) + fibre * 0.42 + hair * 0.16 + tone * 0.5 + (tint - 0.5) * 0.12;
            t.col = mul3(mix3(c1, c2, g.clamp(0.0, 1.15)), 1.0 - 0.42 * pore);
            // varnish fills the pores: the glossier the board, the flatter it is
            let bare = 0.12 + 0.88 * smoothstep(0.28, 0.55, p.rough);
            t.h = 0.6 + (hair * 0.05 - pore * 0.35 - late * 0.04) * bare;
            t.rough = p.rough + (late * 0.04 + pore * 0.15) * bare;
        }
        Kind::Bark => {
            let r = z.fbm(u, v, 4, 32, 3, 1);
            let ridge = smoothstep(0.35, 0.7, r);
            let moss = smoothstep(0.62, 0.75, z.n(u, v, 4, 3, 5));
            t.col = mix3(mul3(c2, 0.8), c1, ridge);
            t.col = mix3(t.col, [0.32, 0.4, 0.18], moss * 0.6);
            t.h = ridge * 0.9 + z.n(u, v, 32, 2, 3) * 0.1;
        }
        Kind::Brushed => {
            // fine streaks along u, low contrast: brushing shows in roughness more than colour
            let s = z.fbm(u, v, 1, 256, 1, 1);
            let s2 = z.fbm(u, v, 2, 64, 2, 3);
            let lo = z.n(u, v, 4, 3, 2);
            t.col = mul3(c1, 0.97 + 0.05 * (s - 0.5) + 0.04 * (s2 - 0.5) + 0.06 * (lo - 0.5));
            t.rough = p.rough + (s - 0.5) * 0.06 + (lo - 0.5) * 0.08;
            t.h = 0.5 + (s - 0.5) * 0.05;
        }
        Kind::Metal => {
            let lo = z.n(u, v, 4, 4, 2);
            let hi = z.n(u, v, 128, 2, 3);
            t.col = mul3(c1, 0.94 + 0.08 * lo + 0.04 * hi);
            // cast iron is uneven, polished metal is smooth: dents would show in every reflection
            let cast = smoothstep(0.35, 0.7, p.rough);
            t.rough = p.rough + (lo - 0.5) * lerp(0.04, 0.15, cast);
            t.h = 0.5 + (hi - 0.5) * 0.2 * cast;
            // patina in the low spots (copper, bronze)
            let pat = smoothstep(0.62, 0.8, z.n(u, v, 8, 4, 4)) * p.wear * lerp(0.4, 1.0, cast);
            t.col = mix3(t.col, c2, pat);
            t.metal = 1.0 - pat;
            t.rough = lerp(t.rough, 0.85, pat);
        }
        Kind::Rusty => {
            let m = smoothstep(0.48, 0.6, z.n(u, v, 16, 4, 1) + (p.wear - 0.5) * 0.35);
            let rn = z.n(u, v, 32, 3, 2);
            let rust = mix3(c2, mul3(c2, 0.55), rn);
            let base = mul3(c1, 0.9 + 0.12 * z.fbm(u, v, 2, 128, 1, 3));
            t.col = mix3(base, rust, m);
            t.metal = p.metal * (1.0 - m);
            t.rough = lerp(0.45, 0.92, m);
            t.h = 0.45 + m * 0.35 + rn * 0.2 * m;
        }
        Kind::Chipped => {
            let n = z.n(u, v, 8, 5, 1);
            let chip = smoothstep(0.66, 0.69, n + p.wear * 0.25 - 0.12);
            let under = mul3(c2, 0.85 + 0.2 * z.fbm(u, v, 2, 128, 1, 2));
            t.col = mix3(mul3(c1, 0.95 + 0.08 * z.n(u, v, 16, 3, 3)), under, chip);
            t.metal = chip;
            t.rough = lerp(p.rough, 0.38, chip);
            t.h = 1.0 - chip * 0.5;
        }
        Kind::Paint | Kind::Plastic | Kind::Ceramic | Kind::Flat => {
            let peel = z.n(u, v, 64, 2, 1);
            let lo = z.n(u, v, 4, 3, 2);
            let amt = if k == Kind::Flat { 0.0 } else { 1.0 };
            // glaze and lacquer are smooth: a faint orange-peel only
            let bump = match k {
                Kind::Ceramic => 0.015,
                Kind::Paint => 0.03,
                // polished plastic mirrors the room: the smallest dent would show as a lump
                _ if p.rough < 0.25 => 0.0,
                _ => 0.05,
            };
            t.col = mul3(c1, 1.0 + amt * ((lo - 0.5) * 0.06 + (peel - 0.5) * 0.03));
            t.rough = p.rough + amt * (lo - 0.5) * 0.06;
            t.h = 0.5 + amt * (peel - 0.5) * bump;
        }
        Kind::Flakes => {
            let sp = z.cell((u * 512.0) as i64, (v * 512.0) as i64, 9);
            let flake = smoothstep(0.9, 0.98, sp);
            t.col = mix3(c1, mix3(c1, [1.0, 1.0, 1.0], 0.5), flake * 0.6);
            t.h = 0.5;
        }
        Kind::Rubber => {
            let n = z.n(u, v, 64, 3, 1);
            t.col = mul3(c1, 0.92 + 0.16 * n);
            t.rough = p.rough + (n - 0.5) * 0.08;
            t.h = 0.4 + n * 0.3;
        }
        Kind::Wool | Kind::Linen => {
            let f = if k == Kind::Wool { 64.0 } else { 128.0 };
            let wu = (0.5 + 0.5 * (tau * u * f).sin()).powf(0.7);
            let wv = (0.5 + 0.5 * (tau * v * f).sin()).powf(0.7);
            let checker = if ((u * f * 2.0) as i64 + (v * f * 2.0) as i64) % 2 == 0 { wu } else { wv };
            let fuzz = z.n(u, v, 64, 3, 1);
            let lo = z.n(u, v, 4, 3, 2);
            // threads read as a fine texture, not a grid: low contrast, mostly fuzz and slow tone
            t.col = mix3(mul3(c2, 0.95), c1, clamp01(0.55 + (checker - 0.5) * 0.3 + (fuzz - 0.5) * 0.5));
            t.col = mul3(t.col, 0.93 + 0.12 * lo);
            t.h = 0.5 + (checker - 0.5) * 0.35 + (fuzz - 0.5) * 0.3;
        }
        Kind::Pinstripe | Kind::Plaid => {
            // woven ground (fine twill and fuzz) under the pattern
            let twill = 0.5 + 0.5 * (tau * (u + v) * 96.0).sin();
            let fuzz = z.n(u, v, 64, 3, 1);
            let ground = mul3(c1, 0.94 + 0.08 * twill + 0.1 * (fuzz - 0.5));
            let band =
                |x: f32, c: f32, w: f32| 1.0 - smoothstep(w * 0.6, w, ((x - c + 0.5).rem_euclid(1.0) - 0.5).abs());
            if k == Kind::Pinstripe {
                // ten thin light stripes per repeat, running along v
                let s = band(u * 10.0, 0.5, 0.07);
                let light = mix3(c1, [0.85, 0.85, 0.85], 0.45);
                t.col = mix3(ground, light, s * 0.85);
                t.h = 0.5 + 0.1 * twill + 0.15 * s;
            } else {
                // two crossing sets of bands in the second colour, plus a thin light line
                let bu = band(u * 2.0, 0.25, 0.18);
                let bv = band(v * 2.0, 0.25, 0.18);
                let line = band(u * 2.0, 0.75, 0.02).max(band(v * 2.0, 0.75, 0.02));
                let dark = mix3(c1, c2, 0.55 * (bu + bv).min(1.6));
                t.col = mix3(mix3(ground, dark, 0.9), [0.9, 0.85, 0.7], line * 0.6);
                t.h = 0.5 + 0.1 * twill;
            }
        }
        Kind::Leather => {
            // grains of about two millimetres, each a small dome, parted by thin grooves; soft folds over them
            let (near, second, id) = z.grains(u, v, 64, 1);
            let groove = 1.0 - smoothstep(0.02, 0.30, second - near);
            let lo = z.n(u, v, 4, 3, 2);
            let fine = z.n(u, v, 128, 1, 3);
            t.col = mix3(c1, c2, groove * 0.55 + (lo - 0.5) * 0.3 + (id - 0.5) * 0.12);
            t.h = 0.62 - groove * 0.26 - near * 0.10 + (fine - 0.5) * 0.06 + (lo - 0.5) * 0.15;
            t.rough = p.rough + groove * 0.18 + (id - 0.5) * 0.05;
        }
        Kind::Skin | Kind::Dough | Kind::Cheese => {
            let blot = z.n(u, v, 4, 4, 1);
            let pores = z.n(u, v, 128, 2, 2);
            match k {
                Kind::Skin => {
                    t.col = mix3(c1, c2, smoothstep(0.4, 0.8, blot) * 0.5);
                    t.col = mul3(t.col, 0.985 + pores * 0.025);
                    t.h = 0.5 + (pores - 0.5) * 0.08;
                }
                Kind::Dough => {
                    let burn = smoothstep(0.5, 0.8, blot + (z.n(u, v, 16, 3, 3) - 0.5) * 0.4);
                    t.col = mix3(c1, c2, burn);
                    let bub = smoothstep(0.72, 0.8, z.n(u, v, 32, 2, 4));
                    t.col = mix3(t.col, mul3(c2, 0.6), bub * 0.6);
                    t.h = 0.5 + (pores - 0.5) * 0.4 - bub * 0.2;
                }
                _ => {
                    let oil = smoothstep(0.55, 0.75, blot);
                    let brown = smoothstep(0.62, 0.82, z.n(u, v, 16, 3, 5));
                    t.col = mix3(c1, c2, oil * 0.6);
                    t.col = mix3(t.col, [0.66, 0.4, 0.16], brown * 0.75);
                    t.rough = p.rough - oil * 0.15;
                    t.h = 0.5 + blot * 0.3;
                }
            }
        }
        Kind::Leaf | Kind::Moss => {
            let a = z.n(u, v, 16, 4, 1);
            let b = z.n(u, v, 128, 2, 2);
            t.col = mix3(c2, c1, smoothstep(0.3, 0.7, a));
            t.col = mul3(t.col, 0.85 + b * 0.3);
            if k == Kind::Leaf {
                let vein = 1.0 - smoothstep(0.0, 0.03, ((v * 8.0 + z.n(u, v, 4, 2, 3) * 0.5).fract() - 0.5).abs());
                t.col = mix3(t.col, mix3(c1, [0.85, 0.9, 0.5], 0.4), vein * 0.4);
            } else {
                t.col = mix3(t.col, [0.6, 0.6, 0.25], smoothstep(0.7, 0.85, b) * 0.3);
            }
            t.h = a * 0.5 + b * 0.5;
        }
        Kind::Turf => {
            // one repeat lies over a whole terrain, so nothing in it comes back: broad patches,
            // drier spots and a grain down to the single texel
            let big = z.n(u, v, 8, 4, 1);
            let dry = z.n(u, v, 8, 4, 2);
            let tuft = z.n(u, v, 128, 2, 3);
            let blade = z.cell((u * 1024.0) as i64, (v * 1024.0) as i64, 4);
            t.col = mix3(c2, c1, smoothstep(0.35, 0.65, big));
            t.col = mix3(t.col, mix3(c1, [0.66, 0.6, 0.36], 0.6), smoothstep(0.55, 0.72, dry));
            t.col = mul3(t.col, 0.74 + tuft * 0.3 + blade * 0.22);
            t.h = tuft * 0.5 + blade * 0.5;
        }
        Kind::Concrete | Kind::Stone | Kind::Granite => {
            // many small patches: one large blot comes back with every repeat on a wall
            let lo = z.n(u, v, 16, 4, 1);
            let hi = z.n(u, v, 64, 3, 2);
            match k {
                Kind::Granite => {
                    let s = z.cell((u * 256.0) as i64, (v * 256.0) as i64, 3);
                    let s2 = z.cell((u * 192.0) as i64, (v * 192.0) as i64, 4);
                    t.col = mul3(c1, 0.9 + 0.15 * hi);
                    t.col = mix3(t.col, c2, smoothstep(0.82, 0.9, s));
                    t.col = mix3(t.col, [0.9, 0.88, 0.85], smoothstep(0.88, 0.95, s2) * 0.7);
                    t.h = 0.5 + (hi - 0.5) * 0.2;
                }
                _ => {
                    t.col = mix3(c1, c2, smoothstep(0.35, 0.75, lo) * 0.7 + (hi - 0.5) * 0.2);
                    let pit = smoothstep(0.78, 0.84, z.n(u, v, 64, 2, 3));
                    t.col = mul3(t.col, 1.0 - pit * 0.35);
                    t.h = lo * 0.5 + hi * 0.4 - pit * 0.3;
                    t.rough = p.rough + (hi - 0.5) * 0.08;
                }
            }
        }
        Kind::Pebbles => {
            // the nearest and the second nearest stone; the pattern repeats after N stones
            const N: i64 = 24;
            let (x, y) = (u * N as f32, v * N as f32);
            let (cx, cy) = (below(x) as i64, below(y) as i64);
            let (mut d1, mut d2, mut shade) = (9.0f32, 9.0f32, 0.0);
            for (i, j) in (-1..=1).flat_map(|i| (-1..=1).map(move |j| (i, j))) {
                let (a, b) = ((cx + i).rem_euclid(N), (cy + j).rem_euclid(N));
                let px = (cx + i) as f32 + 0.15 + 0.7 * z.cell(a, b, 1);
                let py = (cy + j) as f32 + 0.15 + 0.7 * z.cell(a, b, 2);
                let d = dist(x - px, y - py);
                if d < d1 {
                    (d2, d1, shade) = (d1, d, z.cell(a, b, 3));
                } else if d < d2 {
                    d2 = d;
                }
            }
            let stone = smoothstep(0.02, 0.4, d2 - d1);
            t.col = mul3(mix3(c1, c2, shade), 0.3 + 0.75 * stone + 0.15 * (z.n(u, v, 128, 2, 4) - 0.5));
            t.h = stone * (0.75 + 0.25 * shade);
        }
        Kind::Marble => {
            let w = u * 3.0 + v * 1.0 + z.n(u, v, 4, 5, 1) * 3.0;
            let vein = (1.0 - (tau * w * 0.5).sin().abs()).powf(10.0);
            let fine = (1.0 - (tau * (w * 2.3 + z.n(u, v, 8, 4, 2))).sin().abs()).powf(24.0);
            t.col = mix3(c1, c2, clamp01(vein * 0.8 + fine * 0.35));
            t.h = 0.5;
        }
        Kind::Brick => {
            let (rows, cols) = (14.0, 4.0);
            let r = below(v * rows);
            let off = if (r as i64) % 2 == 0 { 0.0 } else { 0.5 };
            let cu = u * cols + off;
            let c = below(cu);
            let fu = cu - c;
            let fv = v * rows - r;
            let mortar_w = 0.06;
            let mu =
                smoothstep(0.0, mortar_w * 0.35, fu.min(1.0 - fu)) * smoothstep(0.0, mortar_w * 1.3, fv.min(1.0 - fv));
            let var = z.cell((c as i64).rem_euclid(cols as i64), r as i64, 11);
            let bc = mul3(c1, 0.8 + var * 0.35);
            let speck = z.n(u, v, 128, 2, 2);
            t.col = mix3(mul3(c2, 0.9 + speck * 0.15), mul3(bc, 0.9 + speck * 0.2), mu);
            t.h = mu * 0.8 + speck * 0.2;
            t.rough = lerp(0.95, p.rough, mu);
        }
        Kind::Tiles => {
            let n = 6.0;
            let (fu, fv) = ((u * n).fract(), (v * n).fract());
            let e = fu.min(1.0 - fu).min(fv.min(1.0 - fv));
            let g = smoothstep(0.015, 0.035, e);
            let var = z.cell((u * n) as i64, (v * n) as i64, 5);
            t.col = mix3(c2, mul3(c1, 0.95 + var * 0.08), g);
            t.rough = lerp(0.9, p.rough, g);
            t.h = g * (0.85 + smoothstep(0.035, 0.08, e) * 0.15);
        }
        Kind::Glass | Kind::Liquid => {
            let lo = z.n(u, v, 4, 3, 1);
            t.col = mul3(c1, 0.97 + lo * 0.05);
            t.h = 0.5 + (lo - 0.5) * if k == Kind::Liquid { 0.4 } else { 0.05 };
            t.alpha = if k == Kind::Glass { 1.0 } else { 0.85 };
        }
        Kind::Cardboard | Kind::Paper => {
            let fib = z.fbm(u, v, 8, 64, 3, 1);
            let lo = z.n(u, v, 4, 3, 2);
            t.col = mul3(mix3(c1, c2, smoothstep(0.3, 0.8, lo) * 0.5), 0.94 + fib * 0.1);
            if k == Kind::Cardboard {
                let corr = 0.5 + 0.5 * (tau * v * 64.0).sin();
                t.col = mul3(t.col, 0.97 + corr * 0.04);
                t.h = 0.4 + corr * 0.3 + fib * 0.2;
            } else {
                t.h = 0.5 + (fib - 0.5) * 0.2;
            }
        }
        Kind::Sauce => {
            let a = z.n(u, v, 8, 4, 1);
            t.col = mix3(c1, c2, smoothstep(0.3, 0.8, a));
            let herb = smoothstep(0.93, 0.97, z.cell((u * 96.0) as i64, (v * 96.0) as i64, 6));
            t.col = mix3(t.col, [0.2, 0.32, 0.1], herb);
            t.h = a;
        }
        Kind::Salami => {
            let fat = smoothstep(0.88, 0.93, z.cell((u * 48.0) as i64, (v * 48.0) as i64, 7));
            let lo = z.n(u, v, 16, 3, 1);
            t.col = mix3(mul3(c1, 0.85 + lo * 0.25), c2, fat);
            t.h = 0.5 + fat * 0.2 + lo * 0.1;
        }
        Kind::Neon | Kind::Glow => {
            let lo = z.n(u, v, 8, 2, 1);
            t.col = mix3(c1, c2, 0.15 + lo * 0.1);
            t.emit = 0.9 + lo * 0.1;
            t.h = 0.5;
        }
        Kind::Screen => {
            let g = 1.0 - v * 0.3;
            t.col = mix3(c1, c2, (1.0 - (u - 0.3).abs()) * g * 0.25);
            t.h = 0.5;
        }
        Kind::ScreenOn => {
            // a simple UI: header bar, lines of "text", a button
            let line = ((v * 16.0).fract() < 0.45) as i32 as f32;
            let row = (v * 16.0) as i64;
            let len = 0.35 + z.cell(row, 0, 3) * 0.5;
            let text = line * (u > 0.08 && u < len) as i32 as f32 * (row > 2 && row < 14) as i32 as f32;
            let head = (v < 0.12) as i32 as f32;
            let lum = clamp01(text * 0.85 + head);
            t.col = mix3(c2, c1, lum);
            t.emit = 0.15 + lum * 0.85;
            t.h = 0.5;
        }
    }
    t
}

/// Wear, dirt and age on top of any recipe (tileable, from the same noise).
fn post(t: &mut Texel, k: Kind, p: &Params, z: &Nz, u: f32, v: f32) {
    if matches!(k, Kind::Neon | Kind::Glow | Kind::ScreenOn | Kind::Screen) {
        return;
    }
    if p.wear > 0.0 && !matches!(k, Kind::Rusty | Kind::Chipped) {
        // thin scratches plus rubbed (lighter, smoother) patches
        let sc = z.fbm(u, v, 1, 128, 1, 21);
        let scratch = smoothstep(0.5 - 0.006, 0.5, sc) * (1.0 - smoothstep(0.5, 0.5 + 0.006, sc));
        let scratch = scratch * smoothstep(0.55, 0.7, z.n(u, v, 8, 2, 22));
        let rub = smoothstep(0.55, 0.85, z.n(u, v, 4, 4, 23)) * p.wear;
        let light = mix3(t.col, [1.0, 1.0, 1.0], if t.metal > 0.5 { 0.25 } else { 0.18 });
        t.col = mix3(t.col, light, clamp01(rub * 0.6 + scratch * p.wear * 1.5));
        t.rough = lerp(t.rough, t.rough * 0.8, rub);
        t.h -= scratch * p.wear * 0.4;
    }
    if p.dirt > 0.0 {
        let m = smoothstep(0.35, 0.8, z.n(u, v, 4, 5, 31)) * (1.2 - t.h).clamp(0.2, 1.0);
        let grime = mix3([0.22, 0.18, 0.13], [0.35, 0.3, 0.22], z.n(u, v, 32, 2, 32));
        let a = clamp01(m * p.dirt * 1.2);
        t.col = mix3(t.col, grime, a);
        t.rough = lerp(t.rough, 0.95, a);
        t.metal *= 1.0 - a;
    }
    if p.age > 0.0 {
        let lum = t.col[0] * 0.3 + t.col[1] * 0.55 + t.col[2] * 0.15;
        let faded = mix3([lum, lum, lum], [0.82, 0.74, 0.6], 0.25);
        t.col = mix3(t.col, faded, p.age * 0.45);
        t.rough = lerp(t.rough, 0.9, p.age * 0.35);
        if t.metal > 0.3 {
            let m = smoothstep(0.62, 0.7, z.n(u, v, 8, 5, 41) + p.age * 0.25 - 0.1);
            t.col = mix3(t.col, mix3([0.48, 0.24, 0.1], [0.3, 0.14, 0.06], z.n(u, v, 32, 2, 42)), m);
            t.metal *= 1.0 - m;
            t.rough = lerp(t.rough, 0.9, m);
            t.h += m * 0.2;
        }
    }
}

fn kind_bump(k: Kind) -> f32 {
    match k {
        Kind::Bark | Kind::Brick | Kind::Stone | Kind::Concrete | Kind::Pebbles => 6.0,
        Kind::Leather
        | Kind::Rusty
        | Kind::Tiles
        | Kind::Dough
        | Kind::Wool
        | Kind::Linen
        | Kind::Pinstripe
        | Kind::Plaid
        | Kind::Moss => 3.5,
        Kind::Wood => 1.4,
        // its grain is one texel wide: a strong relief reads as dark scales from far away
        Kind::Turf => 0.4,
        Kind::Glass
        | Kind::Screen
        | Kind::ScreenOn
        | Kind::Neon
        | Kind::Glow
        | Kind::Flat
        | Kind::Flakes
        | Kind::Brushed => 0.5,
        _ => 2.0,
    }
}

fn params(p: &Preset, m: &Material) -> Params {
    let spec = &m.spec;
    let (rings, pores) = match p.name {
        "oak" | "oak_old" | "driftwood" => (13.0, 1.0),
        "floorboards" => (4.0, 0.8),
        "walnut" | "mahogany" => (11.0, 0.7),
        "plywood" => (10.0, 0.15),
        "spruce" => (120.0, 0.0),
        _ => (11.0, 0.1),
    };
    let mut c1 = p.c1;
    let mut c2 = p.c2;
    let main = match &spec.base {
        MatBase::Preset { color: Some(c), .. } => Some(*c),
        _ => spec.tint,
    };
    if let Some(mc) = main {
        for i in 0..3 {
            let r = if p.c1[i] > 0.02 { p.c2[i] / p.c1[i] } else { 0.8 };
            c2[i] = clamp01(mc[i] * r);
            c1[i] = mc[i];
        }
        // chipped paint keeps its metal underneath
        if p.kind == Kind::Chipped {
            c2 = p.c2;
        }
    }
    Params {
        c1,
        c2,
        rough: spec.rough.unwrap_or(p.rough),
        metal: spec.metal.unwrap_or(p.metal),
        wear: spec.wear.unwrap_or(p.wear),
        dirt: spec.dirt.unwrap_or(0.0),
        age: spec.age.unwrap_or(0.0),
        rings,
        pores,
        straight: p.name == "spruce",
        boards: if p.name == "floorboards" { 14.0 } else { 0.0 },
    }
}

/// Bake one preset material.
fn bake_preset(p: &Preset, m: &Material, threads: usize) -> Tex {
    let n = (m.spec.tex.clamp(64, 2048) as usize).next_power_of_two();
    let par = params(p, m);
    let cols: Vec<Params> = (0..if m.spec.fade.is_empty() { 0 } else { n })
        .map(|x| {
            let c = crate::fade::colour(&m.spec.fade, (x as f32 + 0.5) / n as f32);
            let mut one = m.clone();
            one.spec.tint = Some(c);
            params(p, &one)
        })
        .collect();
    let seed = (crate::math::fnv64(p.name.as_bytes()) & 0xff) as usize;
    let mut base = vec![0u8; n * n * 4];
    let mut orm = vec![0u8; n * n * 3];
    let mut hgt = vec![0f32; n * n];
    let glow = matches!(p.kind, Kind::Neon | Kind::Glow | Kind::ScreenOn);
    let mut emit = if glow { vec![0u8; n * n * 3] } else { Vec::new() };
    let rows_per = n.div_ceil(threads.max(1));
    rayon::scope(|s| {
        let mut b_rest = base.as_mut_slice();
        let mut o_rest = orm.as_mut_slice();
        let mut h_rest = hgt.as_mut_slice();
        let mut e_rest = emit.as_mut_slice();
        let mut y0 = 0;
        while y0 < n {
            let rows = rows_per.min(n - y0);
            let (b, br) = b_rest.split_at_mut(rows * n * 4);
            let (o, or) = o_rest.split_at_mut(rows * n * 3);
            let (h, hr) = h_rest.split_at_mut(rows * n);
            let (e, er) =
                if glow { e_rest.split_at_mut(rows * n * 3) } else { (Default::default(), Default::default()) };
            b_rest = br;
            o_rest = or;
            h_rest = hr;
            e_rest = er;
            let (par, cols) = (&par, &cols);
            s.spawn(move |_| {
                let z = &Nz::on_grid(seed, n);
                let inv = 1.0 / n as f32;
                for ry in 0..rows {
                    let v = (y0 + ry) as f32 * inv;
                    for x in 0..n {
                        let u = x as f32 * inv;
                        z.at(x, y0 + ry, u, v);
                        // heat does not colour metal in straight bands: they wander a little, less at the ends
                        let wander = if cols.is_empty() || par.metal < 0.5 {
                            0.0
                        } else {
                            (z.fbm(u, v, 1, 2, 4, 51) - 0.5) * 0.34 * (u * (1.0 - u) * 6.0).min(1.0)
                        };
                        let at = ((u + wander).clamp(0.0, 1.0) * n as f32) as usize;
                        let par = cols.get(at.min(n - 1)).unwrap_or(par);
                        let mut t = texel(p.kind, par, z, u, v);
                        post(&mut t, p.kind, par, z, u, v);
                        let i = ry * n + x;
                        let to8 = |c: f32| (clamp01(c) * 255.0 + 0.5) as u8;
                        b[i * 4] = to8(t.col[0]);
                        b[i * 4 + 1] = to8(t.col[1]);
                        b[i * 4 + 2] = to8(t.col[2]);
                        b[i * 4 + 3] = to8(t.alpha);
                        let ao = 1.0 - (1.0 - clamp01(t.h)).powi(2) * 0.45;
                        o[i * 3] = to8(ao);
                        o[i * 3 + 1] = to8(t.rough.clamp(0.03, 1.0));
                        o[i * 3 + 2] = to8(t.metal);
                        h[i] = t.h;
                        if !e.is_empty() {
                            e[i * 3] = to8(t.col[0] * t.emit);
                            e[i * 3 + 1] = to8(t.col[1] * t.emit);
                            e[i * 3 + 2] = to8(t.col[2] * t.emit);
                        }
                    }
                }
            });
            y0 += rows;
        }
    });
    let nrm = normal_from_height(&hgt, n, kind_bump(p.kind));
    let alpha = p.kind == Kind::Glass || p.kind == Kind::Liquid;
    Tex::new(n, alpha, Px { base, orm, nrm, emit: glow.then_some(emit) })
}

/// Tangent-space normal map from a tileable height field (central differences, wraps).
fn normal_from_height(h: &[f32], n: usize, strength: f32) -> Vec<u8> {
    let mut out = vec![0u8; n * n * 3];
    let s = strength * n as f32 / 512.0;
    for y in 0..n {
        let row = |y: usize| &h[y * n..][..n];
        let (up, here, low) = (row((y + n - 1) % n), row(y), row((y + 1) % n));
        for x in 0..n {
            let (xm, xp) = (if x == 0 { n - 1 } else { x - 1 }, if x + 1 == n { 0 } else { x + 1 });
            let dx = (here[xp] - here[xm]) * s;
            // image rows go down while glTF v (= +Y of the normal map) goes up in texture space
            let dy = (up[x] - low[x]) * s;
            let (nx, ny, nz) = (-dx, -dy, 1.0);
            let l = (nx * nx + ny * ny + nz * nz).sqrt();
            let i = (y * n + x) * 3;
            out[i] = ((nx / l * 0.5 + 0.5) * 255.0 + 0.5) as u8;
            out[i + 1] = ((ny / l * 0.5 + 0.5) * 255.0 + 0.5) as u8;
            out[i + 2] = ((nz / l * 0.5 + 0.5) * 255.0 + 0.5) as u8;
        }
    }
    out
}

/// A texture loaded from the user's PNG files.
fn bake_custom(m: &Material, albedo: &str, normal: Option<&str>) -> (Tex, Option<String>) {
    let mut warn = None;
    let (w, h, px) = match read_png_rgba(Path::new(albedo)) {
        Ok(x) => x,
        Err(e) => {
            warn = Some(format!("cannot read texture \"{albedo}\": {e} - using grey"));
            (1, 1, vec![160, 160, 160, 255])
        }
    };
    let n = w.max(h).next_power_of_two().clamp(1, 2048);
    let base = resample(w, h, &px, n);
    let alpha = base.chunks_exact(4).any(|c| c[3] < 250);
    let nrm = match normal.map(|nm| read_png_rgba(Path::new(nm))) {
        Some(Ok((nw, nh, npx))) => resample(nw, nh, &npx, n).chunks_exact(4).flat_map(|c| [c[0], c[1], c[2]]).collect(),
        Some(Err(e)) => {
            warn = Some(format!("cannot read normal map: {e} - using flat"));
            [128u8, 128, 255].repeat(n * n)
        }
        None => [128u8, 128, 255].repeat(n * n),
    };
    let to8 = |c: f32| (clamp01(c) * 255.0 + 0.5) as u8;
    let orm = [255, to8(m.rough), to8(m.metal)].repeat(n * n);
    (Tex::new(n, alpha, Px { base, orm, nrm, emit: None }), warn)
}

/// Bake all textured materials (None for plain colours). Paths of own PNG files are complete here.
/// Returns the textures plus warnings.
pub fn bake_all(mats: &[Material]) -> (Vec<Option<Tex>>, Vec<String>) {
    let todo = mats.iter().filter(|m| m.textured).count().max(1);
    let per = (crate::load::threads() / todo).max(2);
    let mut warns = Vec::new();
    use rayon::prelude::*;
    let out: Vec<(Option<Tex>, Option<String>)> = mats
        .par_iter()
        .map(|m| {
            if !m.textured {
                return (None, None);
            }
            if m.image.is_some() {
                return (m.image.clone(), None);
            }
            crate::store::items::tex(m, || match (&m.spec.base, m.preset) {
                (MatBase::Custom { albedo, normal }, _) => {
                    let (t, w) = bake_custom(m, albedo, normal.as_deref());
                    (Some(t), w)
                }
                (_, Some(p)) => (Some(bake_preset(p, m, per)), None),
                _ => (None, None),
            })
        })
        .collect();
    let mut texs = Vec::with_capacity(out.len());
    for (t, w) in out {
        texs.push(t);
        if let Some(w) = w {
            warns.push(w);
        }
    }
    (texs, warns)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::{PRESETS, resolve};
    use crate::scene::MatSpec;

    #[test]
    fn every_preset_bakes_and_varies() {
        for p in PRESETS {
            let spec =
                MatSpec { base: MatBase::Preset { name: p.name.into(), color: None }, tex: 64, ..Default::default() };
            let m = resolve(&spec);
            let t = bake_preset(p, &m, 2);
            assert_eq!(t.px().base.len(), 64 * 64 * 4);
            let png = t.png();
            assert!(png.base.starts_with(&[0x89, b'P', b'N', b'G']), "{}", p.name);
            if p.kind == Kind::Neon || p.kind == Kind::Glow {
                assert!(t.glows());
            }
        }
    }

    #[test]
    fn a_row_of_noise_is_the_same_noise() {
        for n in [64, 512] {
            let (one, grid) = (Nz::new(5), Nz::on_grid(5, n));
            for (y, x) in [0, 1, n / 3, n - 1].into_iter().flat_map(|y| (0..n).map(move |x| (y, x))) {
                let (u, v) = (x as f32 * (1.0 / n as f32), y as f32 * (1.0 / n as f32));
                grid.at(x, y, u, v);
                for (fu, fv, oct, s) in [(1, 1, 2, 3), (4, 128, 2, 4), (32, 256, 1, 8), (128, 128, 2, 3)] {
                    let (a, b) = (one.fbm(u, v, fu, fv, oct, s), grid.fbm(u, v, fu, fv, oct, s));
                    assert_eq!(a.to_bits(), b.to_bits(), "{n} {x} {y} {fu} {fv}");
                }
            }
        }
    }

    #[test]
    fn noise_tiles() {
        let z = Nz::new(3);
        for i in 0..20 {
            let v = i as f32 / 20.0;
            assert!((z.n(0.0, v, 8, 4, 1) - z.n(1.0, v, 8, 4, 1)).abs() < 1e-4);
            assert!((z.fbm(v, 0.0, 2, 64, 3, 1) - z.fbm(v, 1.0, 2, 64, 3, 1)).abs() < 1e-4);
        }
    }
}
