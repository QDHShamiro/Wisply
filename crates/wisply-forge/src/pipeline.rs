//! Build pipeline: source -> scene -> meshed model -> exports, plus the one-line result.

use crate::diag::Diag;
use crate::lang::{self, fmt_num};
use crate::material::{self, Material};
use crate::math::{Aabb, V3, Xf, v3};
use crate::mesh::{self, Mesh, Raw};
use crate::scene::{Detail, Op, Origin, Part, Prim, Scene};
use crate::sdf;
use crate::store::items as store;
use std::path::{Path, PathBuf};

/// One material group of a node.
#[derive(Clone, Debug)]
pub struct Prim3 {
    pub mat: usize,
    pub mesh: Mesh,
}

/// A node (one `part`): meshes are relative to `pos` (the pivot in model space).
#[derive(Clone, Debug)]
pub struct Node {
    pub name: String,
    pub parent: Option<usize>,
    pub pos: V3,
    pub prims: Vec<Prim3>,
    pub closed: bool,
    pub sdf: bool,
    /// bones and weights (`human` lines)
    pub skin: Option<std::sync::Arc<crate::human::Skin>>,
    /// a copy of another node: it has no meshes of its own (read them with `Model::prims`)
    pub inst: Option<crate::instance::Inst>,
}

#[derive(Clone, Debug)]
pub struct Model {
    pub name: String,
    pub nodes: Vec<Node>,
    pub mats: Vec<Material>,
    pub bounds: Aabb,
    /// added to scene coordinates by the `origin` rule (scene point + shift = model point)
    pub shift: V3,
    /// `--bake`: lightmap UVs and baked ambient occlusion
    pub lightmap: Option<std::sync::Arc<crate::bake::Lightmap>>,
    /// the scene behind the mesh, kept for STEP outputs (exact surfaces)
    pub cad: Option<std::sync::Arc<Scene>>,
    /// joints and cameras (`joint`, `camera`)
    pub motion: Option<std::sync::Arc<crate::motion::Motion>>,
    /// what only the film renderer draws, and the scene's sky
    pub nature: Option<std::sync::Arc<crate::cine::Nature>>,
}

impl Model {
    pub fn tri_count(&self) -> usize {
        (0..self.nodes.len()).flat_map(|i| self.source_prims(i)).map(|p| p.mesh.tri_count()).sum()
    }
    /// Local translation of node i relative to its parent.
    pub fn local_pos(&self, i: usize) -> V3 {
        let n = &self.nodes[i];
        match n.parent {
            Some(p) => n.pos - self.nodes[p].pos,
            None => n.pos,
        }
    }
    /// All meshes in model space with their material.
    pub fn world_prims(&self) -> Vec<(usize, Mesh)> {
        let mut v = Vec::new();
        for (i, n) in self.nodes.iter().enumerate() {
            for p in self.prims(i).iter() {
                let mut m = p.mesh.clone();
                m.translate(n.pos);
                v.push((p.mat, m));
            }
        }
        v
    }
}

#[derive(Clone, Debug, Default)]
pub struct BuildOpts {
    pub outs: Vec<PathBuf>,
    pub png: Option<PathBuf>,
    /// `--lod N`: N detail levels as `part_LOD0..` nodes (0 or 1 = none)
    pub lod: u32,
    /// `--collider box|hull`: a `UCX_<part>` collision mesh per part
    pub collider: Option<crate::collider::Collider>,
    /// `--variants N`: N seeded builds (`name_01..`) and a contact sheet
    pub variants: u32,
    /// `--fit out.png`: photo | model from the photo camera | silhouette overlap, per `photo` line
    pub fit: Option<PathBuf>,
    /// `--quality game|photo`
    pub quality: Quality,
    /// `--bake [res]`: lightmap UV2 + ambient occlusion atlas of `res` texels (0 = off)
    pub bake: u32,
    /// `--strip out.png`: a few frames of every clip
    pub strip: Option<PathBuf>,
    /// `--sheet out.html`: a building guide to print
    pub sheet: Option<PathBuf>,
    /// `--frames dir`: every frame of the film
    pub frames: Option<crate::film::Frames>,
}

/// Quality level: `game` = few triangles, 1024 photo textures; `photo` = fine meshes, 2048 textures.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quality {
    #[default]
    Normal,
    Game,
    Photo,
}

impl Quality {
    pub fn parse(s: &str) -> Option<Quality> {
        match s {
            "game" => Some(Quality::Game),
            "photo" | "real" => Some(Quality::Photo),
            "normal" | "default" => Some(Quality::Normal),
            _ => None,
        }
    }
    /// pixels of a projected photo texture
    pub fn photo_res(self) -> usize {
        if self == Quality::Photo { 2048 } else { 1024 }
    }
}

#[derive(Clone, Debug, Default)]
pub struct BuildResult {
    pub ok: bool,
    /// the file as it was asked for
    pub file: String,
    pub name: String,
    pub tris: usize,
    pub parts: usize,
    pub mats: usize,
    pub size: [f32; 3],
    pub diags: Vec<String>,
    pub written: Vec<String>,
    pub checked_only: bool,
    /// extra result lines (`lod tris=..`, `variants ..`)
    pub notes: Vec<String>,
}

impl BuildResult {
    /// The answer in as few words as it takes: whoever asks knows the file, so only lines of other files name it.
    pub fn text(&self, ms: f64) -> String {
        let mut s = String::new();
        if self.ok {
            if self.checked_only {
                s += &format!("ok parts={} check {}ms\n", self.parts, fmt_ms(ms));
            } else {
                s += &format!(
                    "ok tris={} parts={} mats={} size={}x{}x{} {}ms\n",
                    self.tris,
                    self.parts,
                    self.mats,
                    fmt_num2(self.size[0]),
                    fmt_num2(self.size[1]),
                    fmt_num2(self.size[2]),
                    fmt_ms(ms)
                );
            }
            for n in &self.notes {
                s += n;
                s.push('\n');
            }
        }
        for d in &self.diags {
            let own = d.strip_prefix(&*self.file).and_then(|d| d.strip_prefix(':')).filter(|_| !self.file.is_empty());
            s += &own.unwrap_or(d).replacen(" | hint: ", " | ", 1);
            s.push('\n');
        }
        s
    }
    pub fn json(&self, ms: f64) -> String {
        let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let list = |v: &[String]| v.iter().map(|d| format!("\"{}\"", esc(d))).collect::<Vec<_>>().join(",");
        let notes = if self.notes.is_empty() { String::new() } else { format!(",\"notes\":[{}]", list(&self.notes)) };
        format!(
            "{{\"ok\":{},\"name\":\"{}\",\"tris\":{},\"parts\":{},\"mats\":{},\"size\":[{},{},{}],\"ms\":{},\"messages\":[{}],\"files\":[{}]{}}}",
            self.ok,
            esc(&self.name),
            self.tris,
            self.parts,
            self.mats,
            fmt_num(self.size[0]),
            fmt_num(self.size[1]),
            fmt_num(self.size[2]),
            fmt_ms(ms),
            list(&self.diags),
            list(&self.written),
            notes
        )
    }
}

fn fmt_ms(ms: f64) -> String {
    if ms < 10.0 { format!("{:.1}", ms) } else { format!("{:.0}", ms) }
}

fn fmt_num2(v: f32) -> String {
    let s = format!("{:.2}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() { "0".into() } else { s.to_string() }
}

pub(crate) fn loader(p: &Path) -> std::io::Result<String> {
    crate::disk_loader(p)
}

/// Parse + validate only.
pub fn check(file: &str, text: &str) -> BuildResult {
    let parsed = lang::parse(file, text, &loader, true);
    let mut r = BuildResult {
        file: file.to_string(),
        name: parsed.scene.name.clone(),
        parts: parsed.scene.parts.len(),
        checked_only: true,
        ..Default::default()
    };
    r.ok = !parsed.diags.iter().any(|d| d.is_error());
    r.diags = sorted(&parsed.diags);
    r
}

pub(crate) fn sorted(d: &[Diag]) -> Vec<String> {
    // errors first, then warnings, each in source order
    let mut v: Vec<&Diag> = d.iter().collect();
    v.sort_by_key(|d| !d.is_error());
    v.iter().map(|d| d.to_string()).collect()
}

/// Parse and mesh. Errors come back as diagnostics.
pub fn build_model(file: &str, text: &str) -> (Option<Model>, Vec<Diag>) {
    let parsed = lang::parse(file, text, &loader, false);
    let mut diags = parsed.diags;
    if diags.iter().any(|d| d.is_error()) {
        return (None, diags);
    }
    let model = mesh_scene(&parsed.scene, &mut diags);
    (Some(model), diags)
}

/// Full build with exports and the preview.
/// Largest model the engine accepts (m); bigger is a unit mistake (mm, cm) or a typo.
pub const MAX_SIZE: f32 = 1000.0;

pub fn build(file: &str, text: &str, opts: &BuildOpts) -> BuildResult {
    if opts.variants > 1 {
        return crate::extras::build_variants(file, text, opts);
    }
    let (built, diags) = crate::extras::build_seeded(file, text, opts, 0);
    let mut r = BuildResult { file: file.to_string(), diags: sorted(&diags), ..Default::default() };
    let Some(b) = built else {
        return r;
    };
    let shown = b.shown();
    let size = shown.bounds.size().max_elem();
    if !size.is_finite() || size > MAX_SIZE {
        r.diags.push(format!(
            "{file}:1:1: error: model is {} m big (max {MAX_SIZE} m) - values are metres | hint: 450 mm = 0.45, \
             45 cm = 0.45; a chair is about 0.45 x 0.9 x 0.45",
            fmt_num(size)
        ));
        return r;
    }
    if shown.tri_count() == 0 {
        r.diags.push(format!(
            "{file}:1:1: error: model has no triangles (size {} m) | hint: values are metres, \
             a 1 cm ball is sphere 0.005; check for shapes cut away by - lines",
            fmt_num(size)
        ));
        return r;
    }
    r.name = shown.name.clone();
    r.tris = shown.tri_count();
    r.parts = shown.nodes.len();
    r.mats = shown.mats.len();
    r.size = shown.bounds.size().arr();
    r.ok = true;
    r.notes = b.notes.clone();
    let needs_tex = opts.outs.iter().any(|o| {
        let e = ext_of(o);
        e == "glb" || e == "fbx" || e == "obj" || e == "html"
    }) || opts.png.is_some()
        || opts.sheet.is_some();
    let needs_tex = needs_tex || opts.fit.is_some() || opts.strip.is_some() || opts.frames.is_some();
    let mut texs = if needs_tex { bake(&b.model, &mut r) } else { Vec::new() };
    if needs_tex {
        for f in &b.photo.fits {
            texs[f.mat] = Some(crate::photo::texture(f));
        }
    }
    let mut baked = None;
    // STL, 3MF, STEP and OBJ have no place for a light map
    if opts.bake > 0 && opts.outs.iter().any(|o| matches!(ext_of(o).as_str(), "glb" | "fbx" | "html")) {
        let mut m = b.model.clone();
        match store::lightmap(&mut m, opts.bake as usize) {
            Ok(()) => {
                for o in opts.outs.iter().filter(|o| ext_of(o) == "fbx") {
                    let lm = m.lightmap.as_ref().map(|l| (l.res, &l.ao));
                    if let Some((n, ao)) = lm {
                        let p = o.with_file_name(format!("{}_ao.png", crate::export::stem(o)));
                        if crate::tex::write_png(&p, ao, n, n, 1).is_ok() {
                            r.written.push(p.to_string_lossy().replace('\\', "/"));
                        }
                    }
                }
                baked = Some(m);
            }
            Err(e) => r.diags.push(format!("{file}:1:1: warn: bake: {e} | hint: --bake 2048 or fewer parts")),
        }
    }
    write_outs(file, baked.as_ref().unwrap_or(&b.model), &texs, &opts.outs, &mut r);
    if let Some(p) = &opts.png {
        let size = if opts.quality == Quality::Photo { 1024 } else { 512 };
        let dir = Path::new(file).parent().map(Path::to_path_buf).unwrap_or_default();
        let mut warn = None;
        let posed = crate::cine::gait::standing(&shown);
        let png = store::preview(&posed, &texs, size, b.env.as_ref(), &dir, || {
            let env = b.env.as_ref().and_then(|s| {
                crate::env::Env::load(s, &dir)
                    .map_err(|e| {
                        warn = Some(format!(
                            "{file}:{}:1: warn: env: {e}, default light used | hint: env sunset or env \"sky.hdr\"",
                            s.line
                        ))
                    })
                    .ok()
            });
            let img = crate::render::preview_env(&posed, &texs, size, env.as_ref());
            (crate::tex::png_rgb(&img.rgb, img.w, img.h), warn.is_none())
        });
        r.diags.extend(warn);
        write_png(p, &png, &mut r);
    }
    if let Some(p) = &opts.strip {
        crate::film::strip(file, &shown, &texs, p, &mut r);
    }
    if let Some(p) = &opts.sheet {
        crate::guide::write(&shown, &texs, p, &mut r);
    }
    if let Some(f) = &opts.frames {
        crate::film::frames(file, &shown, &texs, f, &mut r);
    }
    if let Some(p) = &opts.fit {
        let tiles: Vec<crate::render::Img> =
            b.photo.fits.iter().map(|f| crate::photo::sheet(&shown, b.base, &texs, f, 384)).collect();
        if tiles.is_empty() {
            r.diags.push(format!("{file}:1:1: warn: --fit needs a photo line | hint: photo \"front.jpg\" az=0 el=10"));
        } else {
            let w = tiles[0].w;
            let rgb: Vec<u8> = tiles.iter().flat_map(|t| t.rgb.iter().copied()).collect();
            let img = crate::render::Img { w, h: rgb.len() / (w * 3), rgb };
            write_img(p, &img, &mut r);
        }
    }
    r
}

/// Bake the textures of a model (warnings go to `r`).
pub fn bake(model: &Model, r: &mut BuildResult) -> Vec<Option<crate::tex::Tex>> {
    let (t, warns) = crate::tex::bake_all(&model.mats);
    r.diags.extend(warns);
    t
}

/// Export to every path of `outs`.
pub fn write_outs(file: &str, model: &Model, texs: &[Option<crate::tex::Tex>], outs: &[PathBuf], r: &mut BuildResult) {
    for o in outs {
        let res = crate::export::write(model, texs, o);
        match res {
            Ok(warn) => {
                r.written.push(o.to_string_lossy().replace('\\', "/"));
                r.diags.extend(warn.map(|w| format!("{file}:1:1: warn: {w}")));
            }
            Err(e) => {
                r.ok = false;
                r.diags.push(crate::cannot_write(o, &e));
            }
        }
    }
}

/// Write a PNG.
pub fn write_img(p: &Path, img: &crate::render::Img, r: &mut BuildResult) {
    write_png(p, &crate::tex::png_rgb(&img.rgb, img.w, img.h), r);
}

fn write_png(p: &Path, png: &[u8], r: &mut BuildResult) {
    match crate::write_file(p, png) {
        Ok(()) => r.written.push(p.to_string_lossy().replace('\\', "/")),
        Err(e) => {
            r.ok = false;
            r.diags.push(crate::cannot_write(p, &e));
        }
    }
}

pub fn ext_of(p: &Path) -> String {
    p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

fn detail_f(d: Detail) -> f32 {
    match d {
        Detail::Low => 0.6,
        Detail::Mid => 1.0,
        Detail::High => 1.6,
    }
}

/// How finely a scene is meshed (from its `style` and the LOD level).
#[derive(Clone, Copy, Debug)]
pub struct MeshOpts {
    /// multiplier on segments, arc steps and the decimation tolerance (1 = normal)
    pub detail: f32,
    /// automatic micro-bevel on sharp boxes
    pub micro_bevel: bool,
    /// flat shading (lowpoly)
    pub flat: bool,
}

impl Default for MeshOpts {
    fn default() -> Self {
        MeshOpts { detail: 1.0, micro_bevel: true, flat: false }
    }
}

/// Mesh every part, share materials, apply the origin rule.
pub fn mesh_scene(scene: &Scene, diags: &mut Vec<Diag>) -> Model {
    mesh_scene_lod(scene, diags, 1.0)
}

/// [`mesh_scene`] with a detail multiplier (`--lod`: 1, 0.5, 0.25 ...).
pub fn mesh_scene_lod(scene: &Scene, diags: &mut Vec<Diag>, lod: f32) -> Model {
    mesh_level(scene, diags, lod, None)
}

/// [`mesh_scene_lod`] for a coarser level of `first`: people and animals are made from the finished
/// ones, with their textures and bones.
pub fn mesh_level(scene: &Scene, diags: &mut Vec<Diag>, lod: f32, first: Option<&Model>) -> Model {
    let st = scene.style;
    let light = crate::far::lighter(scene, lod);
    let scene = light.as_ref().unwrap_or(scene);
    let styled;
    let scene = if st == crate::style::Style::Plain {
        scene
    } else {
        let mut s = scene.clone();
        crate::style::apply(&mut s);
        // a style changes the shapes, so used models are meshed anew
        s.parts.iter_mut().for_each(|p| p.of = None);
        styled = s;
        &styled
    };
    let mo = MeshOpts { detail: st.detail() * lod, micro_bevel: st.micro_bevel() && lod >= 1.0, flat: st.flat() };
    let mut mats: Vec<Material> = Vec::new();
    let mat_index = |spec: &crate::scene::MatSpec, mats: &mut Vec<Material>| -> usize {
        let key = spec.key();
        // used models may bring different pictures with the same file name
        let own = matches!(spec.base, crate::scene::MatBase::Custom { .. });
        let same = |m: &Material| if own { m.spec.base == spec.base && m.spec.key() == key } else { m.key == key };
        if let Some(i) = mats.iter().position(same) {
            return i;
        }
        let mut m = material::resolve(spec);
        if mats.iter().any(|o| o.key == m.key) {
            m.key += &format!("_{}", mats.len());
        }
        mats.push(m);
        mats.len() - 1
    };
    let t0 = std::time::Instant::now();
    let prof = std::env::var_os("FORGE_PROF").is_some();
    // mesh parts in parallel (each part independent)
    let share = crate::instance::plan(scene);
    let raws: Vec<(Vec<(usize, Raw, bool)>, Vec<Diag>)> = store::parts(&scene.parts, scene_size(scene), mo, &share);
    let raws: Vec<Vec<(usize, Raw, bool)>> = raws
        .into_iter()
        .map(|(g, w)| {
            diags.extend(w);
            g
        })
        .collect();
    if prof {
        eprintln!("parts meshed {:?}", t0.elapsed());
    }
    let mut nodes: Vec<(Node, Vec<(usize, Raw, Option<Vec<f32>>)>)> = Vec::new();
    for (pi, part) in scene.parts.iter().enumerate() {
        if let Some((of, d)) = share[pi] {
            let s = &nodes[of].0;
            let at = d.apply(s.pos);
            let pos = part.pivot.unwrap_or(at);
            let inst = Some(crate::instance::Inst { of, xf: Xf { t: at - pos, ..d } });
            let n = Node { name: part.name.clone(), pos, prims: Vec::new(), inst, ..s.clone() };
            nodes.push((n, Vec::new()));
            continue;
        }
        let groups = &raws[pi];
        let mut by_mat: Vec<(usize, Raw)> = Vec::new();
        let mut along: Vec<(usize, Vec<f32>)> = Vec::new();
        let mut any_sdf = false;
        for (bi, raw, is_sdf) in groups {
            any_sdf |= *is_sdf;
            let spec = part.bodies.get(*bi).and_then(|b| b.mat.clone()).unwrap_or_else(|| part.mat.clone());
            let mi = mat_index(&spec, &mut mats);
            if !spec.fade.is_empty() {
                let t = crate::fade::along(part, *bi, raw);
                match along.iter_mut().find(|(m, _)| *m == mi) {
                    Some((_, a)) => a.extend(t),
                    None => along.push((mi, t)),
                }
            }
            match by_mat.iter_mut().find(|(m, _)| *m == mi) {
                Some((_, r)) => r.append(raw),
                None => by_mat.push((mi, raw.clone())),
            }
        }
        let mut b = Aabb::EMPTY;
        for (_, r) in &by_mat {
            b = b.union(&r.bounds());
        }
        let mut closed = by_mat.iter().all(|(_, r)| r.is_closed());
        if !closed && part.bodies.iter().any(|b| b.op == Op::Sub && b.mat.is_some()) {
            // cut faces of another colour: the colours close the shell together
            let mut all = Raw::default();
            by_mat.iter().for_each(|(_, r)| all.append(r));
            all.weld();
            closed = all.is_closed();
        }
        let pos = part.pivot.unwrap_or_else(|| if b.is_empty() { V3::ZERO } else { b.center() });
        let jobs: Vec<(usize, Raw, Option<Vec<f32>>)> = by_mat
            .into_iter()
            .map(|(mi, mut r)| {
                r.transform(&Xf::translate(-pos));
                let a = along.iter_mut().find(|(m, _)| *m == mi).map(|(_, a)| std::mem::take(a));
                (mi, r, a)
            })
            .collect();
        nodes.push((
            Node {
                name: part.name.clone(),
                parent: None,
                pos,
                prims: Vec::new(),
                closed,
                sdf: any_sdf,
                skin: None,
                inst: None,
            },
            jobs,
        ));
    }
    if prof {
        eprintln!("grouped {:?}", t0.elapsed());
    }
    // normals, uvs and tangents of every primitive in parallel
    let mut nodes: Vec<Node> = {
        use rayon::prelude::*;
        let mats = &mats;
        nodes
            .into_par_iter()
            .map(|(mut n, jobs)| {
                let crease = if mo.flat {
                    0.0
                } else if n.sdf {
                    50.0
                } else {
                    60.0
                };
                n.prims = jobs
                    .into_par_iter()
                    .map(|(mi, r, along)| {
                        let mut mesh = mesh::finalize(&r, crease, mats[mi].tile);
                        if let Some(a) = along {
                            crate::fade::set_uv(&mut mesh, &r, &a);
                        }
                        Prim3 { mat: mi, mesh }
                    })
                    .collect();
                n
            })
            .collect()
    };
    if prof {
        eprintln!("finalized {:?}", t0.elapsed());
    }
    // hierarchy
    for (i, part) in scene.parts.iter().enumerate() {
        if let Some(pn) = &part.parent {
            nodes[i].parent = scene.parts.iter().position(|q| &q.name == pn);
        }
    }
    // people
    let share = |full: usize| if lod >= 2.0 { None } else { Some((full as f32 * lod.min(1.0)) as usize) };
    let budget = share(crate::human::GAME_TRIS);
    for h in &scene.humans {
        if let Some(n) = first.and_then(|f| coarse_figure(f, &h.name, budget?, &mut mats)) {
            nodes.push(n);
            continue;
        }
        let mut warns = Vec::new();
        let dir = Path::new(&*scene.file).parent().map(Path::to_path_buf).unwrap_or_default();
        match store::human(h, &dir, budget, &mut warns) {
            Ok(p) => {
                let mut prims = Vec::new();
                for pc in p.pieces {
                    let base = match pc.pattern {
                        Some(n) => crate::scene::MatBase::Preset { name: n.to_string(), color: Some(pc.color) },
                        None => crate::scene::MatBase::Color(pc.color),
                    };
                    let spec = crate::scene::MatSpec { base, rough: Some(pc.rough), ..Default::default() };
                    // a baked texture of this piece, else the photo face
                    let baked = p.texs.iter().find(|t| t.0 == pc.what).map(|t| t.1.clone());
                    let face = baked.or_else(|| p.tex.clone().filter(|_| pc.what == "face"));
                    let key = match &face {
                        Some(_) => format!("{}_{}", pc.what, h.name),
                        None => format!("{}_{}", pc.what, spec.key()),
                    };
                    let mi = match mats.iter().position(|m| m.key == key) {
                        Some(i) => i,
                        None => {
                            let mut m = material::resolve(&spec);
                            m.key = key;
                            m.double_sided = pc.double_sided;
                            if face.is_some() {
                                m.base = [1.0, 1.0, 1.0, 1.0];
                                // the texture holds the roughness, the factor must not scale it again
                                m.rough = 1.0;
                                m.occlusion = false;
                                m.textured = true;
                                m.image = face;
                            }
                            mats.push(m);
                            mats.len() - 1
                        }
                    };
                    let mut mesh = pc.mesh;
                    if pc.pattern.is_some() {
                        // UVs come in metres; one texture repeat spans `tile` metres
                        let k = 1.0 / mats[mi].tile.max(1e-3);
                        for uv in &mut mesh.uv {
                            *uv = [uv[0] * k, uv[1] * k];
                        }
                    }
                    prims.push(Prim3 { mat: mi, mesh });
                }
                nodes.push(Node {
                    name: h.name.clone(),
                    parent: None,
                    pos: h.at,
                    prims,
                    closed: false,
                    sdf: false,
                    skin: Some(std::sync::Arc::new(p.skin)),
                    inst: None,
                });
            }
            Err(e) => warns.push(e),
        }
        for w in warns {
            diags.push(Diag::warn(&scene.file, h.line as u32, w));
        }
    }
    // creatures
    let budget = share(crate::creature::GAME_TRIS);
    for c in &scene.creatures {
        if let Some(n) = first.and_then(|f| coarse_figure(f, &c.name, budget?, &mut mats)) {
            nodes.push(n);
            continue;
        }
        let mut warns = Vec::new();
        match store::creature(c, budget, &mut warns) {
            Ok(cr) => {
                let mut prims = Vec::new();
                for pc in cr.pieces {
                    let spec = crate::scene::MatSpec {
                        base: crate::scene::MatBase::Color(pc.color),
                        rough: Some(pc.rough),
                        ..Default::default()
                    };
                    let tex = if pc.what == "body" { cr.tex.clone() } else { None };
                    let key = match &tex {
                        // every detail level has its own unwrap, so it needs its own texture
                        Some(_) if lod < 1.0 => format!("creature_{}_{}", c.name, budget.unwrap_or(0)),
                        Some(_) => format!("creature_{}", c.name),
                        None => format!("{}_{}", pc.what, spec.key()),
                    };
                    let mi = match mats.iter().position(|m| m.key == key) {
                        Some(i) => i,
                        None => {
                            let mut m = material::resolve(&spec);
                            m.key = key;
                            if tex.is_some() {
                                m.base = [1.0, 1.0, 1.0, 1.0];
                                m.textured = true;
                                m.image = tex;
                            }
                            mats.push(m);
                            mats.len() - 1
                        }
                    };
                    prims.push(Prim3 { mat: mi, mesh: pc.mesh });
                }
                nodes.push(Node {
                    name: c.name.clone(),
                    parent: None,
                    pos: c.at,
                    prims,
                    closed: false,
                    sdf: false,
                    skin: Some(std::sync::Arc::new(cr.skin)),
                    inst: None,
                });
            }
            Err(e) => warns.push(e),
        }
        for w in warns {
            diags.push(Diag::warn(&scene.file, c.line as u32, w));
        }
    }
    if !scene.decals.is_empty() {
        crate::decal::apply(scene, &mut nodes, &mut mats, diags);
    }
    // bounds and origin
    let mut bounds = Aabb::EMPTY;
    for i in 0..nodes.len() {
        bounds = bounds.union(&crate::instance::bounds(&nodes, i));
    }
    let shift = match scene.origin {
        Origin::Bottom => v3(0.0, -bounds.min.y, 0.0),
        Origin::Center => -bounds.center(),
        Origin::At(p) => -p,
        Origin::Keep => V3::ZERO,
    };
    // the levels of a figure stand in the same place, on the same bones
    let shift = match first {
        Some(f) if nodes.iter().any(|n| n.skin.is_some()) => f.shift,
        _ => shift,
    };
    for n in nodes.iter_mut() {
        n.pos += shift;
    }
    bounds.min += shift;
    bounds.max += shift;
    let size = bounds.size().max_elem();
    // a creature has its real length on purpose (a sauropod is 20+ m)
    let creature_len = scene.creatures.iter().map(crate::creature::real_length).fold(0.0f32, f32::max);
    if size > 20.0 && !scene.world && size > creature_len * 1.4 && size <= MAX_SIZE {
        diags.push(Diag::warn(
            &scene.file,
            1,
            format!("model is {} m big - values are metres (450 mm = 45 cm = 0.45)", fmt_num(size)),
        ));
    } else if size < 0.01 && size > 0.0 {
        diags.push(Diag::warn(
            &scene.file,
            1,
            format!("model is only {} m big - values are metres (0.45 = 45 cm)", fmt_num(size)),
        ));
    }
    let mut nature = crate::cine::of_scene(scene);
    let motion = Some(&scene.motion).filter(|m| !m.is_empty()).map(|m| {
        let mut m = m.clone();
        let shots = nature.as_mut().map_or(&mut [][..], |n| &mut std::sync::Arc::make_mut(n).shots);
        crate::moves::settle(&mut m, shots, crate::math::Aabb { min: bounds.min - shift, max: bounds.max - shift });
        std::sync::Arc::new(m)
    });
    Model { name: scene.name.clone(), nodes, mats, bounds, shift, lightmap: None, cad: None, motion, nature }
}

/// The person or animal `name` of a finished model with at most `budget` triangles.
fn coarse_figure(first: &Model, name: &str, budget: usize, mats: &mut Vec<Material>) -> Option<Node> {
    let n = first.nodes.iter().find(|n| n.name == name && n.skin.is_some())?;
    let skin = n.skin.clone()?;
    let is = |p: &Prim3, names: &[&str]| names.iter().any(|w| first.mats[p.mat].key.starts_with(w));
    // from as far as this level is for, nobody sees into the mouth
    let far = budget * 3 < n.prims.iter().map(|p| p.mesh.tri_count()).sum();
    let from: Vec<&Prim3> = n.prims.iter().filter(|p| !far || !is(p, &["teeth", "tongue"])).collect();
    let meshes: Vec<&mesh::Mesh> = from.iter().map(|p| &p.mesh).collect();
    // the look goes to the face first, hair and horns do with less
    let face: Vec<bool> = from.iter().map(|p| is(p, &["head", "face", "eye", "creature"])).collect();
    let head: Vec<bool> = skin.bones.iter().map(|b| b.name == "Head").collect();
    let care = |k: usize, w: &crate::coarse::Bones| {
        let on = w.iter().filter(|w| face[k] && head.get(w.0 as usize) == Some(&true)).map(|w| w.1).sum::<f32>();
        1.0 + 2.0 * on
    };
    let coarse = crate::coarse::coarser(&meshes, budget, |pts| skin.weights_for(pts), care);
    let prims = from.iter().zip(coarse).filter(|(_, m)| !m.idx.is_empty());
    let prims = prims
        .map(|(p, mesh)| {
            let of = &first.mats[p.mat];
            let mat = mats.iter().position(|m| m.key == of.key).unwrap_or_else(|| {
                mats.push(of.clone());
                mats.len() - 1
            });
            Prim3 { mat, mesh }
        })
        .collect();
    Some(Node { pos: n.pos - first.shift, prims, skin: Some(skin), ..n.clone() })
}

/// Longest side of the whole scene (from the primitive bounds of all add-bodies).
pub fn scene_size(scene: &Scene) -> f32 {
    let mut b = Aabb::EMPTY;
    for p in &scene.parts {
        for body in p.bodies.iter().filter(|b| b.op == Op::Add) {
            let lb = body.prim.local_bounds();
            for c in &body.copies {
                b = b.union(&lb.transform(c));
            }
        }
    }
    if b.is_empty() { 1.0 } else { b.size().max_elem().max(1e-3) }
}

/// Mesh one part. `unit` is the longest side of the whole model.
pub fn mesh_part_groups(part: &Part, unit: f32) -> (Vec<(usize, Raw, bool)>, Vec<Diag>) {
    mesh_part_groups_with(part, unit, MeshOpts::default())
}

/// [`mesh_part_groups`] with style/LOD options: bodies of a part as raw shells with their body
/// index (for the material). SDF output gets its triangles assigned to the nearest add-body.
pub fn mesh_part_groups_with(part: &Part, unit: f32, mo: MeshOpts) -> (Vec<(usize, Raw, bool)>, Vec<Diag>) {
    let mut warns = Vec::new();
    let det = detail_f(part.detail) * mo.detail;
    let mut out: Vec<(usize, Raw, bool)> = Vec::new();
    let mut sdf_bodies = vec![false; part.bodies.len()];
    if part.is_sdf() {
        if part.bodies.iter().any(|b| b.op == Op::Int) {
            sdf_bodies.iter_mut().for_each(|s| *s = true);
        } else {
            // selective: only add-bodies touching a cutter (or, with ~k, another body) go through the SDF mesher
            let k = part.blend.max(0.0);
            let lbs: Vec<Aabb> = part.bodies.iter().map(|b| b.prim.local_bounds()).collect();
            let copy_boxes: Vec<Vec<Aabb>> = part
                .bodies
                .iter()
                .zip(&lbs)
                .map(|(b, lb)| b.copies.iter().map(|c| lb.transform(c).grow(k * 0.5 + 1e-4)).collect())
                .collect();
            let wb = |i: usize| copy_boxes[i].iter().fold(Aabb::EMPTY, |acc, c| acc.union(c));
            let cutters: Vec<Aabb> = (0..part.bodies.len()).filter(|&i| part.bodies[i].op != Op::Add).map(wb).collect();
            for (i, b) in part.bodies.iter().enumerate() {
                if b.op != Op::Add {
                    sdf_bodies[i] = true;
                    continue;
                }
                let bb = wb(i);
                let mut hit = cutters.iter().any(|c| overlaps(c, &bb));
                if k > 0.0 && !hit {
                    let cb = &copy_boxes[i];
                    let self_touch = (0..cb.len()).any(|x| (x + 1..cb.len()).any(|y| overlaps(&cb[x], &cb[y])));
                    let other = (0..part.bodies.len()).any(|j| {
                        j != i
                            && part.bodies[j].op == Op::Add
                            && copy_boxes[j].iter().any(|o| cb.iter().any(|c| overlaps(c, o)))
                    });
                    hit = self_touch || other;
                }
                sdf_bodies[i] = hit;
            }
        }
    }
    let touched = sdf_bodies.clone();
    // cuts without a blend are exact; what has no exact mesh stays with the grid mesher
    if part.blend <= 0.0
        && sdf_bodies.iter().any(|s| *s)
        && let Some(cut) = crate::csg::cut(part, &sdf_bodies, det, unit)
    {
        out.extend(cut.into_iter().map(|(i, raw)| (i, raw, false)));
        sdf_bodies.fill(false);
    }
    for (i, b) in part.bodies.iter().enumerate() {
        if touched[i] || b.op != Op::Add {
            continue;
        }
        let mut bevel = b.bevel;
        // automatic micro-bevel on sharp boxes: edge highlights for free
        if b.round == 0.0
            && bevel == 0.0
            && mo.micro_bevel
            && let Prim::Box { w, h, d } = b.prim
        {
            bevel = (w.min(h).min(d) * 0.04).min(0.003);
            if bevel < 0.0005 {
                bevel = 0.0;
            }
        }
        match crate::exact::body(b, b.round, bevel, b.seg, det, unit) {
            Some(shell) => {
                let mut raw = Raw::default();
                for c in &b.copies {
                    let mut s = shell.clone();
                    s.transform(c);
                    raw.append(&s);
                }
                out.push((i, raw, false));
            }
            None => sdf_bodies[i] = true,
        }
    }
    if sdf_bodies.iter().any(|s| *s) {
        let mut sub = part.clone();
        sub.bodies = part.bodies.iter().enumerate().filter(|(i, _)| sdf_bodies[*i]).map(|(_, b)| b.clone()).collect();
        let idx: Vec<usize> = (0..part.bodies.len()).filter(|i| sdf_bodies[*i]).collect();
        if sub.bodies.iter().any(|b| b.op == Op::Add) {
            warns = sdf::thin_warnings(&sub);
            let (raw, field) = sdf::mesh_part_in(&sub, unit / mo.detail.max(0.05));
            // split triangles by nearest body when bodies carry their own materials
            let has_mats = sub.bodies.iter().any(|b| b.mat.is_some());
            if has_mats {
                let mut groups: Vec<(usize, Raw)> = Vec::new();
                for t in &raw.tri {
                    let c = (raw.pos[t[0] as usize] + raw.pos[t[1] as usize] + raw.pos[t[2] as usize]) / 3.0;
                    let bi = idx[field.nearest_body(c)];
                    let g = match groups.iter().position(|(b, _)| *b == bi) {
                        Some(g) => g,
                        None => {
                            groups.push((bi, Raw { pos: raw.pos.clone(), tri: Vec::new() }));
                            groups.len() - 1
                        }
                    };
                    groups[g].1.tri.push(*t);
                }
                for (bi, mut g) in groups {
                    compact(&mut g);
                    out.push((bi, g, true));
                }
            } else {
                out.push((usize::MAX, raw, true));
            }
        }
    }
    (out, warns)
}

fn overlaps(a: &Aabb, b: &Aabb) -> bool {
    a.min.x <= b.max.x
        && a.max.x >= b.min.x
        && a.min.y <= b.max.y
        && a.max.y >= b.min.y
        && a.min.z <= b.max.z
        && a.max.z >= b.min.z
}

/// Drop the points no triangle uses.
pub fn compact(r: &mut Raw) {
    let mut remap = vec![u32::MAX; r.pos.len()];
    let mut pos = Vec::new();
    for t in r.tri.iter_mut() {
        for v in t.iter_mut() {
            if remap[*v as usize] == u32::MAX {
                remap[*v as usize] = pos.len() as u32;
                pos.push(r.pos[*v as usize]);
            }
            *v = remap[*v as usize];
        }
    }
    r.pos = pos;
}

/// Short statistics of a GLB file.
pub fn info(p: &Path) -> Result<String, String> {
    let data = std::fs::read(p).map_err(|e| e.to_string())?;
    if matches!(ext_of(p).as_str(), "step" | "stp") {
        return crate::export::step_read::info(p, &data);
    }
    if matches!(ext_of(p).as_str(), "stl" | "3mf" | "obj") {
        return crate::import::info(p, data.len());
    }
    let g = crate::export::glb::read(&data)?;
    Ok(format!(
        "{} nodes={} tris={} mats={} textures={} size={}x{}x{} bytes={}",
        p.file_name().and_then(|s| s.to_str()).unwrap_or("glb"),
        g.nodes,
        g.tris,
        g.mats,
        g.images,
        fmt_num2(g.size[0]),
        fmt_num2(g.size[1]),
        fmt_num2(g.size[2]),
        data.len()
    ))
}
