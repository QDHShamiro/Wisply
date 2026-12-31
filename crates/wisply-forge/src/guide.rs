//! `--sheet guide.html`: a building guide to print on A4. It has a picture, drawings with sizes,
//! the parts, a cut list with a cutting plan, a shopping list and the steps from the ground up.

mod draw;

use crate::export::html::{base64, escape};
use crate::material::{self, group_of};
use crate::math::{V3, Xf, v3};
use crate::pipeline::{self, BuildResult, Model};
use crate::render::Img;
use crate::scene::{Body, MatBase, MatSpec, Op, Part, Prim, Scene};
use crate::tex::{Tex, png_rgb};
use draw::{Eye, Show};
use std::fmt::Write as _;
use std::path::Path;

/// The form a part is bought or cut in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    /// length, width, thickness
    Board,
    /// a board so narrow that it is bought by length
    Bar,
    /// diameter, length
    Rod,
    /// diameter, length, wall
    Pipe,
    /// anything else: width, height, depth
    Other,
}

/// Equal pieces of one part.
#[derive(Clone, Debug)]
pub struct Piece {
    pub name: String,
    pub form: Form,
    /// metres, see [`Form`]
    pub size: [f32; 3],
    pub mat: MatSpec,
    pub count: usize,
    /// has holes or cut-outs
    pub cut: bool,
    /// can be cut from bought material
    pub raw: bool,
}

/// What is added at one time: some pieces and the node that shows them.
struct Step {
    nodes: Vec<usize>,
    /// index of the piece row and how many of it
    rows: Vec<(usize, usize)>,
}

const SHEET: [f32; 2] = [2.5, 1.25];
const KERF: f32 = 0.004;
const MAX_STEPS: usize = 24;

fn same(a: f32, b: f32) -> bool {
    (a - b).abs() < 5e-5
}

fn form(b: &Body, x: &Xf) -> (Form, [f32; 3]) {
    let s = b.prim.local_bounds().size();
    let d = [
        x.dir(v3(1.0, 0.0, 0.0)).len() * s.x,
        x.dir(v3(0.0, 1.0, 0.0)).len() * s.y,
        x.dir(v3(0.0, 0.0, 1.0)).len() * s.z,
    ];
    match &b.prim {
        Prim::Box { .. } if b.taper == 1.0 && b.subd == 0 => {
            let mut d = d;
            d.sort_by(|a, b| b.total_cmp(a));
            let bar = d[1] <= 0.1 && d[0] >= 4.0 * d[1] && d[1] < 6.0 * d[2];
            (if bar { Form::Bar } else { Form::Board }, d)
        }
        Prim::Cyl { .. } if b.taper == 1.0 && same(d[0], d[2]) => (Form::Rod, [d[0], d[1], 0.0]),
        Prim::Tube { r, t, .. } if b.taper == 1.0 && same(d[0], d[2]) => {
            (Form::Pipe, [d[0], d[1], t * d[0] / (2.0 * r)])
        }
        _ => {
            // as it stands in the model
            let mut size = b.prim.local_bounds().transform(x).size().arr();
            size.iter_mut().for_each(|v| *v = v.max(0.0));
            (Form::Other, size)
        }
    }
}

/// Can it be sawn from bought material? A thick block of steel is a part of its own.
fn is_raw(m: &MatSpec, f: Form, size: &[f32; 3]) -> bool {
    let group = match &m.base {
        MatBase::Preset { name, .. } => material::preset(name).map_or("", group_of),
        MatBase::Color(_) => "paint/lacquer",
        MatBase::Custom { .. } => "",
    };
    let thickest = match group {
        "wood" | "paint/lacquer" => 0.06,
        "metal" | "glass/liquid" | "paper/cardboard" => 0.02,
        "plastic/rubber" => 0.03,
        _ => return false,
    };
    f != Form::Other && (f != Form::Board || size[2] <= thickest + 1e-5)
}

fn add(rows: &mut Vec<Piece>, p: Piece) -> usize {
    let like = |q: &Piece| {
        q.name == p.name
            && q.form == p.form
            && q.cut == p.cut
            && q.mat == p.mat
            && (0..3).all(|k| same(q.size[k], p.size[k]))
    };
    match rows.iter().position(like) {
        Some(i) => {
            rows[i].count += p.count;
            i
        }
        None => {
            rows.push(p);
            rows.len() - 1
        }
    }
}

/// Every piece of a model, equal ones counted together, and the scene cut into one part per step.
fn take_apart(scene: &Scene) -> (Vec<Piece>, Vec<Step>, Scene) {
    let mut s = scene.clone();
    if s.style != crate::style::Style::Plain {
        crate::style::apply(&mut s);
        s.style = crate::style::Style::Plain;
    }
    s.photos.clear();
    s.motion = Default::default();
    let (mut rows, mut steps, mut parts) = (Vec::new(), Vec::new(), Vec::new());
    for part in std::mem::take(&mut s.parts) {
        let whole = part.is_sdf();
        let mut groups: Vec<(Part, Vec<(usize, usize)>)> = Vec::new();
        let mut list = Vec::new();
        for b in part.bodies.iter().filter(|b| b.op == Op::Add) {
            let mat = b.mat.clone().unwrap_or_else(|| part.mat.clone());
            let mut here: Vec<(usize, usize)> = Vec::new();
            for x in &b.copies {
                let (form, size) = form(b, x);
                let bounds = b.prim.local_bounds().transform(x);
                let cut = whole
                    && part.bodies.iter().filter(|c| c.op != Op::Add).any(|c| {
                        c.copies.iter().any(|y| {
                            let o = c.prim.local_bounds().transform(y);
                            (0..3).all(|k| {
                                o.min.arr()[k] < bounds.max.arr()[k] - 1e-5
                                    && o.max.arr()[k] > bounds.min.arr()[k] + 1e-5
                            })
                        })
                    });
                let raw = is_raw(&mat, form, &size) && part.blend == 0.0;
                let p = Piece { name: part.name.clone(), form, size, mat: mat.clone(), count: 1, cut, raw };
                let i = add(&mut rows, p);
                match here.iter_mut().find(|r| r.0 == i) {
                    Some(r) => r.1 += 1,
                    None => here.push((i, 1)),
                }
            }
            if whole {
                for (i, n) in here {
                    match list.iter_mut().find(|r: &&mut (usize, usize)| r.0 == i) {
                        Some(r) => r.1 += n,
                        None => list.push((i, n)),
                    }
                }
            } else {
                groups.push((Part { bodies: vec![b.clone()], ..part.clone() }, here));
            }
        }
        if whole {
            groups.push((part, list));
        }
        for (mut p, rows) in groups {
            p.name = format!("g{}", parts.len());
            p.parent = None;
            p.pivot = None;
            p.of = None;
            steps.push(Step { nodes: vec![parts.len()], rows });
            parts.push(p);
        }
    }
    s.parts = parts;
    (rows, steps, s)
}

/// The pieces of a model as the guide lists them.
pub fn pieces(scene: &Scene) -> Vec<Piece> {
    take_apart(scene).0
}

// ---------------------------------------------------------------- cutting plan

/// One piece on a sheet: x, y, length, width, row in the list.
pub type Spot = (f32, f32, f32, f32, usize);

/// Lay boards (`length, width, count, row`) onto standard sheets in strips that a panel saw can
/// cut. Boards that are bigger than a sheet come back as rows in the second list.
pub fn lay_out(boards: &[(f32, f32, usize, usize)]) -> (Vec<Vec<Spot>>, Vec<usize>) {
    let mut all: Vec<(f32, f32, usize)> = Vec::new();
    let mut big = Vec::new();
    for &(l, w, n, row) in boards {
        if l > SHEET[0] + 1e-5 || w > SHEET[1] + 1e-5 {
            big.push(row);
        } else {
            all.extend(std::iter::repeat_n((l, w, row), n));
        }
    }
    all.sort_by(|a, b| b.1.total_cmp(&a.1).then(b.0.total_cmp(&a.0)).then(a.2.cmp(&b.2)));
    // a strip: sheet, y, height, used length
    let mut strips: Vec<(usize, f32, f32, f32)> = Vec::new();
    let mut sheets: Vec<Vec<Spot>> = Vec::new();
    let mut used: Vec<f32> = Vec::new();
    for (l, w, row) in all {
        let fits = |s: &(usize, f32, f32, f32)| s.2 + 1e-5 >= w && s.3 + l <= SHEET[0] + 1e-5;
        let k = match strips.iter().position(fits) {
            Some(k) => k,
            None => {
                let sheet = used.iter().position(|u| u + w <= SHEET[1] + 1e-5).unwrap_or_else(|| {
                    used.push(0.0);
                    sheets.push(Vec::new());
                    used.len() - 1
                });
                strips.push((sheet, used[sheet], w, 0.0));
                used[sheet] += w + KERF;
                strips.len() - 1
            }
        };
        let s = &mut strips[k];
        sheets[s.0].push((s.3, s.1, l, w, row));
        s.3 += l + KERF;
    }
    (sheets, big)
}

// ---------------------------------------------------------------- words

/// English text that turns into German on a German computer.
fn t(en: &str, de: &str) -> String {
    format!("<span data-de=\"{}\">{}</span>", escape(de), escape(en))
}

fn mm(v: f32) -> String {
    let m = v * 1000.0;
    if (m - m.round()).abs() < 0.05 { format!("{}", m.round() as i64) } else { format!("{m:.1}") }
}

fn german(name: &str) -> &str {
    match name {
        "oak" => "Eiche",
        "oak_old" => "alte Eiche",
        "pine" => "Kiefer",
        "walnut" => "Nussbaum",
        "birch" => "Birke",
        "cherry" => "Kirsche",
        "mahogany" => "Mahagoni",
        "plywood" => "Sperrholz",
        "driftwood" => "Treibholz",
        "steel_brushed" => "Stahl, gebürstet",
        "steel_rusty" | "rust" => "Stahl, rostig",
        "titanium" => "Titan",
        "iron" => "Eisen",
        "gunmetal" => "Stahl, brüniert",
        "chrome" => "Chrom",
        "aluminum" => "Aluminium",
        "copper" => "Kupfer",
        "brass" => "Messing",
        "bronze" => "Bronze",
        "silver" => "Silber",
        "concrete" => "Beton",
        "brick" => "Ziegel",
        "marble" => "Marmor",
        "marble_black" => "Marmor, schwarz",
        "stone" => "Stein",
        "granite" => "Granit",
        "sandstone" => "Sandstein",
        "soil" => "Erde",
        "gravel" => "Kies",
        "sand" => "Sand",
        "snow" => "Schnee",
        "plaster" => "Putz",
        "plastic" => "Kunststoff",
        "rubber" => "Gummi",
        "fabric_wool" => "Wollstoff",
        "fabric_linen" => "Leinen",
        "velvet" => "Samt",
        "canvas" => "Segeltuch",
        "leather" => "Leder",
        "leather_black" => "Leder, schwarz",
        "ceramic" => "Keramik",
        "porcelain" => "Porzellan",
        "glass" => "Glas",
        "glass_frosted" => "Milchglas",
        "cardboard" => "Karton",
        "paper" => "Papier",
        "paint" | "paint_matte" => "lackiert",
        "lacquer_black" => "Lack, schwarz",
        "led" | "lamp" => "Leuchte",
        "neon" => "Neonröhre",
        "screen" => "Bildschirm",
        "screen_on" => "Bildschirm, an",
        "paint_chipped" => "lackiert, abgeplatzt",
        "enamel" => "Emaille",
        "gold" => "Gold",
        "asphalt" => "Asphalt",
        "terracotta" => "Terrakotta",
        "tiles_white" => "Fliesen, weiß",
        "tiles_blue" => "Fliesen, blau",
        "plastic_red" => "Kunststoff, rot",
        "plastic_blue" => "Kunststoff, blau",
        "plastic_green" => "Kunststoff, grün",
        "plastic_yellow" => "Kunststoff, gelb",
        "plastic_white" => "Kunststoff, weiß",
        "plastic_black" => "Kunststoff, schwarz",
        "plastic_grey" => "Kunststoff, grau",
        "plastic_orange" => "Kunststoff, orange",
        "plaid" => "Karostoff",
        "denim" => "Jeansstoff",
        "glass_green" => "Glas, grün",
        "water" => "Wasser",
        "juice" => "Saft",
        "ice" => "Eis",
        "skin" | "skin_dark" => "Haut",
        "hair" => "Haar",
        "leaf" => "Blätter",
        "moss" => "Moos",
        "grass" => "Gras",
        "turf" => "Wiese",
        "bark" => "Rinde",
        "bone" => "Knochen",
        "paper_old" => "Papier, vergilbt",
        "spruce" => "Fichte",
        _ => "",
    }
}

fn mat_name(m: &MatSpec) -> String {
    let hex = |c: &[f32; 3]| {
        let v = c.map(crate::scene::to8);
        format!("#{:02x}{:02x}{:02x}", v[0], v[1], v[2])
    };
    let dot = |c: &[f32; 3]| format!("<i style=\"background:{}\"></i>", hex(c));
    match &m.base {
        MatBase::Preset { name, color } => {
            let en = name.replace('_', " ");
            let de = german(name);
            let c = m.tint.as_ref().or(color.as_ref()).map(dot).unwrap_or_default();
            c + &t(&en, if de.is_empty() { &en } else { de })
        }
        MatBase::Color(c) => dot(c) + &t("painted", "lackiert"),
        MatBase::Custom { .. } => t("own picture", "eigenes Bild"),
    }
}

/// The same bought material: colour runs and wear do not matter in the shop.
fn stock(m: &MatSpec) -> String {
    match &m.base {
        MatBase::Preset { name, .. } => name.clone(),
        MatBase::Color(_) => "color".into(),
        MatBase::Custom { albedo, .. } => albedo.clone(),
    }
}

fn size_text(p: &Piece) -> String {
    let s = p.size;
    match p.form {
        Form::Rod => format!("Ø {} × {}", mm(s[0]), mm(s[1])),
        Form::Pipe => format!("Ø {} × {}, {} {}", mm(s[0]), mm(s[1]), t("wall", "Wand"), mm(s[2])),
        _ => format!("{} × {} × {}", mm(s[0]), mm(s[1]), mm(s[2])),
    }
}

fn form_name(p: &Piece) -> String {
    let n = match p.form {
        Form::Board => t("board", "Platte"),
        Form::Bar => t("bar", "Leiste"),
        Form::Rod => t("rod", "Rundstab"),
        Form::Pipe => t("tube", "Rohr"),
        Form::Other => t("shaped", "Formteil"),
    };
    if p.cut { format!("{n}, {}", t("with cut-outs", "mit Ausschnitten")) } else { n }
}

// ---------------------------------------------------------------- drawings

fn picture(img: &Img) -> String {
    format!("data:image/png;base64,{}", base64(&png_rgb(&img.rgb, img.w, img.h)))
}

/// Heights of level boards in the front view, for the chain of sizes next to it.
fn levels(scene: &Scene, shift: V3, b: &crate::math::Aabb) -> Vec<f32> {
    let (w, h) = (b.size().x, b.size().y);
    let mut v = vec![b.min.y, b.max.y];
    for part in &scene.parts {
        for body in part.bodies.iter().filter(|b| b.op == Op::Add) {
            for x in &body.copies {
                let o = body.prim.local_bounds().transform(x);
                let s = o.size();
                if s.x > 0.4 * w && s.y < 0.25 * s.x && s.y < 0.2 * h {
                    v.push(o.max.y + shift.y);
                }
            }
        }
    }
    v.sort_by(f32::total_cmp);
    v.dedup_by(|a, b| (*a - *b).abs() < 0.001);
    v.retain(|y| *y >= b.min.y - 1e-4 && *y <= b.max.y + 1e-4);
    v
}

struct Plan {
    svg: String,
    /// millimetres on paper per millimetre of the model
    k: f32,
}

impl Plan {
    fn image(&mut self, img: &Img, x: f32, y: f32, w: f32, h: f32) {
        let _ = write!(
            self.svg,
            "<image x=\"{x:.2}\" y=\"{y:.2}\" width=\"{w:.2}\" height=\"{h:.2}\" href=\"{}\"/>",
            picture(img)
        );
    }
    fn text(&mut self, x: f32, y: f32, turn: bool, s: &str) {
        let r = if turn { format!(" transform=\"rotate(-90 {x:.2} {y:.2})\"") } else { String::new() };
        let _ = write!(self.svg, "<text x=\"{x:.2}\" y=\"{y:.2}\"{r}>{s}</text>");
    }
    /// A size line from `a` to `b` (paper), `at` is the other coordinate; `from` is the model edge.
    fn size(&mut self, a: f32, b: f32, at: f32, from: f32, upright: bool, label: &str) {
        let seg = |x1: f32, y1: f32, x2: f32, y2: f32| {
            let (x1, y1, x2, y2) = if upright { (y1, x1, y2, x2) } else { (x1, y1, x2, y2) };
            format!("M{x1:.2} {y1:.2}L{x2:.2} {y2:.2}")
        };
        let past = if at > from { 1.2 } else { -1.2 };
        let gap = if at > from { 1.0 } else { -1.0 };
        let mut d = seg(a, at, b, at);
        for v in [a, b] {
            d += &seg(v, from + gap, v, at + past);
            // the slash of a building drawing
            d += &seg(v - 0.8, at + 0.8, v + 0.8, at - 0.8);
        }
        let _ = write!(self.svg, "<path d=\"{d}\"/>");
        let mid = (a + b) / 2.0;
        if upright {
            self.text(at - 1.0, mid, true, label);
        } else {
            self.text(mid, at - 1.0, false, label);
        }
    }
}

/// Front, left side and top at one scale, with sizes in millimetres.
fn drawings(tris: &[draw::Tri], n: usize, scene: &Scene, model: &Model) -> (String, String) {
    let b = model.bounds;
    let s = b.size() * 1000.0;
    let (gx, gy) = (30.0, 20.0);
    let left = 13.0;
    let room = (186.0 - left - gx - 2.0, 212.0 - gy - 16.0);
    let scales = [
        0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 20.0, 25.0, 50.0, 75.0, 100.0, 200.0, 500.0, 1000.0,
        5000.0, 50000.0,
    ];
    let ok = |q: &&f32| (s.x + s.z) / **q <= room.0 && (s.y + s.z) / **q <= room.1;
    let q = *scales.iter().find(ok).unwrap_or(&1e6);
    let k = 1.0 / q;
    let mut p = Plan { svg: String::new(), k };
    let show = vec![Show::Plain; n];
    // 300 dots per inch on paper
    let dpmm = 11.8f32;
    let ppm = dpmm * k * 1000.0;
    const RIM: usize = 6;
    let rim = RIM as f32 / dpmm;
    let (w, h, d) = (s.x * p.k, s.y * p.k, s.z * p.k);
    let (x0, y0) = (left, 6.0);
    let views = [
        (v3(0.0, 0.0, 1.0), x0, y0, w, h),
        (v3(-1.0, 0.0, 0.0), x0 + w + gx, y0, d, h),
        (v3(0.0, 1.0, 0.0), x0, y0 + h + gy, w, d),
    ];
    for (to, x, y, w, h) in views {
        let eye = Eye::from(to);
        let img = draw::draw(tris, &show, eye, eye.frame(tris), ppm, RIM);
        p.image(&img, x - rim, y - rim, w + 2.0 * rim, h + 2.0 * rim);
    }
    p.size(y0, y0 + h, x0 - 6.0, x0, true, &mm(s.y / 1000.0));
    p.size(x0, x0 + w, y0 + h + 7.0, y0 + h, false, &mm(s.x / 1000.0));
    let sx = x0 + w + gx;
    p.size(sx, sx + d, y0 + h + 7.0, y0 + h, false, &mm(s.z / 1000.0));
    let lv = levels(scene, model.shift, &b);
    if lv.len() > 2 {
        for c in lv.windows(2) {
            let (lo, hi) = ((c[0] - b.min.y) * 1000.0 * k, (c[1] - b.min.y) * 1000.0 * k);
            let label = if hi - lo > 6.0 { mm(c[1] - c[0]) } else { String::new() };
            p.size(y0 + h - hi, y0 + h - lo, x0 + w + 7.0, x0 + w, true, &label);
            if label.is_empty() {
                let _ = write!(
                    p.svg,
                    "<text class=\"s\" x=\"{:.2}\" y=\"{:.2}\">{}</text>",
                    x0 + w + 9.0,
                    y0 + h - (hi + lo) / 2.0 + 1.0,
                    mm(c[1] - c[0])
                );
            }
        }
    }
    let (tw, th) = (sx + d + 2.0, y0 + h + gy + d + 2.0);
    let name = |p: &mut Plan, x: f32, y: f32, en: &str, de: &str| {
        let _ = write!(p.svg, "<text class=\"n\" x=\"{x:.2}\" y=\"{y:.2}\" data-de=\"{de}\">{en}</text>");
    };
    name(&mut p, x0, y0 - 2.5, "Front", "Vorne");
    name(&mut p, sx, y0 - 2.5, "From the left", "Von links");
    name(&mut p, x0, y0 + h + gy - 2.5, "From above", "Von oben");
    let scale = if q >= 1.0 { format!("1 : {}", q.round() as i64) } else { format!("{} : 1", k.round() as i64) };
    (format!("<svg viewBox=\"0 0 {tw:.2} {th:.2}\" style=\"width:{tw:.2}mm\">{}</svg>", p.svg), scale)
}

// ---------------------------------------------------------------- page

const CSS: &str = include_str!("guide/guide.css");

/// Write the guide of `model` to `out`.
pub fn write(model: &Model, texs: &[Option<Tex>], out: &Path, r: &mut BuildResult) {
    let Some(scene) = model.cad.as_deref() else { return };
    match crate::write_file(out, page(scene, model, texs).as_ref()) {
        Ok(()) => r.written.push(out.to_string_lossy().replace('\\', "/")),
        Err(e) => {
            r.ok = false;
            r.diags.push(crate::cannot_write(out, &e));
        }
    }
}

fn page(scene: &Scene, model: &Model, texs: &[Option<Tex>]) -> String {
    let (mut rows, mut steps, split) = take_apart(scene);
    let small = pipeline::mesh_scene(&split, &mut Vec::new());
    // nodes that did not come from a part: people and animals stand there as they are
    for (i, n) in small.nodes.iter().enumerate() {
        match n.name.strip_prefix('g').and_then(|k| k.parse::<usize>().ok()).filter(|k| *k < split.parts.len()) {
            Some(k) => steps[k].nodes = vec![i],
            None => {
                let mut b = crate::math::Aabb::EMPTY;
                small.corners(i).for_each(|p| b.add(p));
                rows.push(Piece {
                    name: n.name.clone(),
                    form: Form::Other,
                    size: b.size().arr(),
                    mat: MatSpec::default(),
                    count: 1,
                    cut: false,
                    raw: false,
                });
                steps.push(Step { nodes: vec![i], rows: vec![(rows.len() - 1, 1)] });
            }
        }
    }
    let low = |s: &Step| {
        let at = |i: &usize| {
            let n = &small.nodes[*i];
            small.corners(*i).map(|p| p.y + n.pos.y).fold(f32::MAX, f32::min)
        };
        (s.nodes.iter().map(at).fold(f32::MAX, f32::min) * 200.0).round() as i64
    };
    // from the ground up; equal pieces at the same height are one step
    steps.sort_by_key(low);
    let mut joined: Vec<Step> = Vec::new();
    for s in steps {
        match joined.last_mut() {
            Some(l) if low(l) == low(&s) && l.rows.iter().map(|r| r.0).eq(s.rows.iter().map(|r| r.0)) => merge(l, s),
            _ => joined.push(s),
        }
    }
    let per = joined.len().div_ceil(MAX_STEPS).max(1);
    let mut steps: Vec<Step> = Vec::new();
    for (i, s) in joined.into_iter().enumerate() {
        match steps.last_mut() {
            Some(l) if i % per != 0 => merge(l, s),
            _ => steps.push(s),
        }
    }
    // the list is numbered in the order of building
    let mut order: Vec<usize> = Vec::new();
    for (i, _) in steps.iter().flat_map(|s| &s.rows) {
        if !order.contains(i) {
            order.push(*i);
        }
    }
    let nr = |i: usize| order.iter().position(|o| *o == i).map_or(0, |p| p + 1);

    let tris = draw::tris(&small);
    let count = small.nodes.len();
    let title = escape(&model.name.replace('_', " "));
    let s = model.bounds.size();
    let mut h = String::new();
    let hero = crate::render::hero(model, texs, 1100);
    let pieces: usize = rows.iter().map(|p| p.count).sum();
    let _ = write!(
        h,
        "<section class=\"front\"><h1>{title}</h1><img class=\"hero\" src=\"{}\" alt=\"\"><dl><div><dt>{}</dt><dd>{} mm</dd></div><div><dt>{}</dt><dd>{} mm</dd></div><div><dt>{}</dt><dd>{} mm</dd></div><div><dt>{}</dt><dd>{pieces}</dd></div><div><dt>{}</dt><dd>{}</dd></div></dl></section>",
        picture(&hero),
        t("Width", "Breite"),
        mm(s.x),
        t("Height", "Höhe"),
        mm(s.y),
        t("Depth", "Tiefe"),
        mm(s.z),
        t("Pieces", "Teile"),
        t("Steps", "Schritte"),
        steps.len()
    );
    let (svg, scale) = drawings(&tris, count, scene, model);
    let _ = write!(
        h,
        "<section><h2>{}</h2><p>{} {scale} {}</p>{svg}</section>",
        t("Drawings", "Zeichnungen"),
        t("Sizes in millimetres, scale", "Maße in Millimetern, Maßstab"),
        t("when printed at 100 %", "beim Druck mit 100 %")
    );
    let _ = write!(
        h,
        "<section class=\"parts\"><h2>{}</h2><table><thead><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr></thead><tbody>",
        t("Parts", "Teile"),
        t("No.", "Nr."),
        t("Count", "Anzahl"),
        t("Part", "Teil"),
        t("Form", "Form"),
        t("Size in mm", "Maß in mm"),
        t("Material", "Material")
    );
    for i in &order {
        let p = &rows[*i];
        let _ = write!(
            h,
            "<tr><td><b>{}</b></td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            nr(*i),
            p.count,
            escape(&p.name.replace('_', " ")),
            form_name(p),
            size_text(p),
            mat_name(&p.mat)
        );
    }
    h += "</tbody></table></section>";
    h += &material_pages(&rows, &order, &nr);
    h += &step_pages(&steps, &rows, &tris, count, &nr);
    format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:\"><title>{title}</title><style>{CSS}</style></head><body>{h}<script>if(/^de/i.test(navigator.language)){{document.documentElement.lang='de';document.querySelectorAll('[data-de]').forEach(e=>e.textContent=e.dataset.de)}}</script></body></html>\n"
    )
}

fn merge(l: &mut Step, s: Step) {
    l.nodes.extend(s.nodes);
    for (i, n) in s.rows {
        match l.rows.iter_mut().find(|r| r.0 == i) {
            Some(r) => r.1 += n,
            None => l.rows.push((i, n)),
        }
    }
}

/// Cut list with a cutting plan, and what to buy.
fn material_pages(rows: &[Piece], order: &[usize], nr: &dyn Fn(usize) -> usize) -> String {
    let mut groups: Vec<(String, Form, [f32; 2], Vec<usize>)> = Vec::new();
    for &i in order.iter().filter(|i| rows[**i].raw) {
        let p = &rows[i];
        // what makes two pieces the same thing in the shop
        let key = match p.form {
            Form::Board => [p.size[2], 0.0],
            Form::Bar => [p.size[1], p.size[2]],
            Form::Rod => [p.size[0], 0.0],
            _ => [p.size[0], p.size[2]],
        };
        let name = stock(&p.mat);
        match groups.iter_mut().find(|g| g.0 == name && g.1 == p.form && same(g.2[0], key[0]) && same(g.2[1], key[1])) {
            Some(g) => g.3.push(i),
            None => groups.push((name, p.form, key, vec![i])),
        }
    }
    let (mut buy, mut cuts) = (String::new(), String::new());
    for (_, form, key, list) in &groups {
        let mat = mat_name(&rows[list[0]].mat);
        let what = match form {
            Form::Board => format!("{} {} mm", t("board", "Platte"), mm(key[0])),
            Form::Bar => format!("{} {} × {} mm", t("bar", "Leiste"), mm(key[0]), mm(key[1])),
            Form::Rod => format!("{} Ø {} mm", t("rod", "Rundstab"), mm(key[0])),
            _ => format!("{} Ø {} mm, {} {} mm", t("tube", "Rohr"), mm(key[0]), t("wall", "Wand"), mm(key[1])),
        };
        let mut plan = String::new();
        let need;
        if *form == Form::Board {
            let boards: Vec<_> =
                list.iter().map(|i| (rows[*i].size[0], rows[*i].size[1], rows[*i].count, *i)).collect();
            let area: f32 = boards.iter().map(|b| b.0 * b.1 * b.2 as f32).sum();
            let (sheets, big) = lay_out(&boards);
            let mut parts = vec![format!("{} m²", decimals(area))];
            if !sheets.is_empty() {
                let word = if sheets.len() == 1 { t("sheet of", "Platte zu") } else { t("sheets of", "Platten zu") };
                parts.push(format!("{} {word} {} × {} mm", sheets.len(), mm(SHEET[0]), mm(SHEET[1])));
            }
            if !big.is_empty() {
                let n: usize = big.iter().map(|i| rows[*i].count).sum();
                parts.push(format!("{n} × {}", t("larger than a standard sheet", "größer als eine Standardplatte")));
            }
            need = parts.join(", ");
            for s in sheets.iter().take(6) {
                plan += "<svg class=\"cut\" viewBox=\"-6 -6 2512 1262\"><rect class=\"sheet\" width=\"2500\" height=\"1250\"/>";
                for (x, y, l, w, row) in s {
                    let (x, y, l, w) = (x * 1000.0, y * 1000.0, l * 1000.0, w * 1000.0);
                    let _ = write!(plan, "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{l:.1}\" height=\"{w:.1}\"/>");
                    if w > 60.0 && l > 90.0 {
                        let _ = write!(
                            plan,
                            "<text x=\"{:.1}\" y=\"{:.1}\">{}</text>",
                            x + l / 2.0,
                            y + w / 2.0 + 22.0,
                            nr(*row)
                        );
                    }
                }
                plan += "</svg>";
            }
        } else {
            let k = if *form == Form::Bar { 0 } else { 1 };
            let len: f32 = list.iter().map(|i| rows[*i].size[k] * rows[*i].count as f32).sum();
            need = format!("{} m", decimals(len));
        }
        let _ = write!(buy, "<li>{mat}, {what}: {need}</li>");
        let _ = write!(
            cuts,
            "<div class=\"stock\"><h3>{mat}, {what}</h3><table><thead><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr></thead><tbody>",
            t("No.", "Nr."),
            t("Count", "Anzahl"),
            if *form == Form::Board {
                t("Length × width in mm", "Länge × Breite in mm")
            } else {
                t("Length in mm", "Länge in mm")
            },
            t("For", "Für")
        );
        for i in list {
            let p = &rows[*i];
            let size = match form {
                Form::Board => format!("{} × {}", mm(p.size[0]), mm(p.size[1])),
                Form::Bar => mm(p.size[0]),
                _ => mm(p.size[1]),
            };
            let _ = write!(
                cuts,
                "<tr><td><b>{}</b></td><td>{}</td><td>{size}</td><td>{}</td></tr>",
                nr(*i),
                p.count,
                escape(&p.name.replace('_', " "))
            );
        }
        let _ = write!(cuts, "</tbody></table>{plan}</div>");
    }
    for i in order.iter().filter(|i| !rows[**i].raw) {
        let p = &rows[*i];
        let _ = write!(
            buy,
            "<li>{} × {} ({} mm, {})</li>",
            p.count,
            escape(&p.name.replace('_', " ")),
            size_text(p),
            mat_name(&p.mat)
        );
    }
    let mut h = String::new();
    if !cuts.is_empty() {
        let _ = write!(
            h,
            "<section><h2>{}</h2><p>{}</p>{cuts}</section>",
            t("Cut list", "Zuschnitt"),
            t(
                "The plans leave 4 mm per saw cut. The length runs along the grain. Finished sizes, no allowance for joints.",
                "Die Pläne rechnen 4 mm je Sägeschnitt. Die Länge läuft mit der Maserung. Fertigmaße ohne Zugabe für Verbindungen."
            )
        );
    }
    let _ = write!(
        h,
        "<section class=\"buy\"><h2>{}</h2><ul>{buy}</ul><p>{}</p></section>",
        t("Shopping list", "Einkaufsliste"),
        t(
            "Screws, glue and finish are not listed: they depend on how you join the parts.",
            "Schrauben, Leim und Oberfläche fehlen hier: Sie hängen davon ab, wie du die Teile verbindest."
        )
    );
    h
}

fn decimals(v: f32) -> String {
    if v < 0.1 { format!("{v:.3}") } else { format!("{v:.2}") }
}

fn step_pages(steps: &[Step], rows: &[Piece], tris: &[draw::Tri], count: usize, nr: &dyn Fn(usize) -> usize) -> String {
    let mut h = format!("<section class=\"steps\"><h2>{}</h2><ol>", t("Steps", "Schritte"));
    let eyes = [
        (v3(0.62, 0.5, 0.78), "", ""),
        (v3(-0.62, 0.5, 0.78), "Seen from the left", "Von links gesehen"),
        (v3(-0.62, 0.5, -0.78), "Seen from behind", "Von hinten gesehen"),
        (v3(0.62, -0.45, 0.78), "Seen from below", "Von unten gesehen"),
    ];
    let mut show = vec![Show::No; count];
    for (k, s) in steps.iter().enumerate() {
        show.iter_mut().filter(|v| **v == Show::New).for_each(|v| *v = Show::Old);
        s.nodes.iter().filter(|n| **n < count).for_each(|n| show[*n] = Show::New);
        // the usual side, unless the new part hides behind the others there
        let mut best = (0, 0.0f32);
        for (i, e) in eyes.iter().enumerate() {
            let eye = Eye::from(e.0);
            let v = draw::seen(tris, &show, eye, eye.frame(tris));
            if v > best.1 + 0.15 {
                best = (i, v);
            }
            if best.1 > 0.4 {
                break;
            }
        }
        let e = eyes[best.0];
        let eye = Eye::from(e.0);
        let f = eye.frame(tris);
        let ppm = (980.0 / (f[2] - f[0])).min(760.0 / (f[3] - f[1]));
        let img = draw::draw(tris, &show, eye, f, ppm, 6);
        let _ = write!(h, "<li><h3>{}</h3><img src=\"{}\" alt=\"\"><p>", k + 1, picture(&img));
        for (j, (i, n)) in s.rows.iter().enumerate() {
            let p = &rows[*i];
            if j == 6 && s.rows.len() > 7 {
                let _ = write!(h, "+ {} {}", s.rows.len() - j, t("more", "weitere"));
                break;
            }
            let _ = write!(h, "{n} × <b>{}</b> {}<br>", nr(*i), escape(&p.name.replace('_', " ")));
        }
        if !e.1.is_empty() {
            let _ = write!(h, "<em data-de=\"{}\">{}</em>", e.2, e.1);
        }
        h += "</p></li>";
    }
    h + "</ol></section>"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(text: &str) -> Scene {
        crate::lang::parse("t.forge", text, &pipeline::loader, false).scene
    }

    fn find(rows: &[Piece], size: [i32; 3]) -> &Piece {
        rows.iter()
            .find(|p| p.size.map(|v| (v * 1000.0).round() as i32) == size)
            .unwrap_or_else(|| panic!("no piece {size:?} in {rows:?}"))
    }

    #[test]
    fn shelf_pieces() {
        let rows = pieces(&scene(include_str!("../examples/shelf.forge")));
        assert_eq!(find(&rows, [1600, 300, 20]).count, 2);
        assert_eq!(find(&rows, [760, 300, 20]).count, 5);
        assert_eq!(find(&rows, [1600, 800, 10]).count, 1);
        let books = find(&rows, [240, 200, 30]);
        assert_eq!((books.count, books.raw), (6, false));
        let block = pieces(&scene("model m\npart a mat=gunmetal\n  box 0.3 0.22 0.3\n  box 0.3 0.01 0.3 at 1 0 0\n"));
        assert_eq!(block.iter().map(|p| p.raw).collect::<Vec<_>>(), [false, true]);
    }

    #[test]
    fn small_bookshelf() {
        // 1.22 m high, 0.71 m wide, four shelves between the sides
        let rows = pieces(&scene(
            "model bookshelf\npart sides mat=pine\n  box 0.018 1.22 0.28 at 0.346 0.61 0 mirror x\npart shelves mat=pine\n  box 0.674 0.018 0.28 at 0 0.069 0 rep 4 0 0.38 0\npart back mat=plywood\n  box 0.71 1.22 0.006 at 0 0.61 -0.143\n",
        ));
        assert_eq!(rows.len(), 3);
        assert_eq!(find(&rows, [1220, 280, 18]).count, 2);
        assert_eq!(find(&rows, [674, 280, 18]).count, 4);
        assert_eq!(find(&rows, [1220, 710, 6]).count, 1);
        assert!(rows.iter().all(|p| p.raw && p.form == Form::Board));
    }

    #[test]
    fn cutting_plan_never_overlaps() {
        let boards = [(1.6, 0.3, 4, 0), (0.76, 0.3, 11, 1), (0.4, 0.55, 7, 2), (3.0, 0.2, 1, 3)];
        let (sheets, big) = lay_out(&boards);
        assert_eq!(big, [3]);
        assert_eq!(sheets.iter().map(Vec::len).sum::<usize>(), 22);
        for s in &sheets {
            for (i, a) in s.iter().enumerate() {
                assert!(a.0 + a.2 <= SHEET[0] + 1e-4 && a.1 + a.3 <= SHEET[1] + 1e-4);
                for b in &s[i + 1..] {
                    let apart = |p: f32, l: f32, q: f32, m: f32| p + l + KERF <= q + 1e-4 || q + m + KERF <= p + 1e-4;
                    assert!(apart(a.0, a.2, b.0, b.2) || apart(a.1, a.3, b.1, b.3), "{a:?} {b:?}");
                }
            }
        }
    }

    #[test]
    fn forms() {
        let rows = pieces(&scene(
            "model m\npart a mat=oak\n  cyl 0.018 0.45 at 0 0.225 0\n  box 0.05 0.9 0.05 at 1 0.45 0\n  box 0.4 0.03 0.4 at 2 0.5 0\n  - box 0.1 0.1 0.1 at 2 0.5 0\n",
        ));
        let f: Vec<_> = rows.iter().map(|p| (p.form, p.cut)).collect();
        assert_eq!(f, [(Form::Rod, false), (Form::Bar, false), (Form::Board, true)]);
    }

    #[test]
    fn names_cannot_break_the_page() {
        let mut s = scene("model a\npart b\n  box 1 1 1\n");
        s.parts[0].name = "<script>x".into();
        s.name = "<i>".into();
        let m = pipeline::mesh_scene(&s, &mut Vec::new());
        let p = page(&s, &m, &[]);
        assert!(!p.contains("<script>x") && !p.contains("<i>") && p.contains("&lt;script&gt;x"));
        assert_eq!(p, page(&s, &m, &[]));
    }
}
