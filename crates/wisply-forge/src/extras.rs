//! Export extras of a build: `--lod N` detail levels, `--collider` meshes and `--variants N`.

use crate::collider;
use crate::diag::Diag;
use crate::lang;
use crate::math::V3;
use crate::mesh;
use crate::pipeline::{self, BuildOpts, BuildResult, Model, Node, Prim3};
use crate::scene::{MatBase, MatSpec};
use std::path::{Path, PathBuf};

/// A built model: the first `base` nodes are what you see (LOD0), after them come the coarser
/// LOD nodes and the `UCX_` colliders.
pub struct Built {
    pub model: Model,
    pub base: usize,
    pub notes: Vec<String>,
    /// fitted photos (`photo` lines)
    pub photo: crate::photo::Applied,
    /// `env` line: the light of the preview
    pub env: Option<crate::env::EnvSpec>,
}

impl Built {
    /// The visible model (LOD0, no colliders): preview and statistics.
    pub fn shown(&self) -> Model {
        if self.base == self.model.nodes.len() {
            return self.model.clone();
        }
        Model { nodes: self.model.nodes[..self.base].to_vec(), ..self.model.clone() }
    }
}

/// Parse with variant `seed` (0 = normal) and mesh, then add LODs and colliders from `opts`.
pub fn build_seeded(file: &str, text: &str, opts: &BuildOpts, seed: u32) -> (Option<Built>, Vec<Diag>) {
    let parsed = lang::parse_seeded(file, text, &pipeline::loader, false, seed);
    let mut diags = parsed.diags;
    if diags.iter().any(|d| d.is_error()) {
        return (None, diags);
    }
    let mut scene = parsed.scene;
    if seed > 0 && !uses_random(text) {
        crate::style::jitter(&mut scene, seed);
    }
    let swapped = (seed == 0 && scene.photos.is_empty()).then(|| crate::faults::swap_boxes(&mut scene, text)).flatten();
    let fitted = (seed == 0).then(|| crate::fit::fit(&mut scene, text)).flatten();
    // a film goes near to things: without a model file to write its round shapes are as fine as in a photo
    let film = opts.frames.is_some() && opts.outs.is_empty();
    let detail = if film || opts.quality == crate::pipeline::Quality::Photo { 2.0 } else { 1.0 };
    let mut done = if scene.photos.is_empty() { crate::faults::wrap(&mut scene) } else { Vec::new() };
    done.extend(scene.motion.said.iter().cloned());
    if scene.photos.is_empty() {
        done.extend(crate::aim::aim(&mut scene));
    }
    let parsed_diags = diags.len();
    let mut model = pipeline::mesh_scene_lod(&scene, &mut diags, detail);
    let mut notes: Vec<String> = swapped.into_iter().chain(fitted).collect();
    let mut still: Vec<bool> = Vec::new();
    if !scene.photos.is_empty() {
        // round parts take their profile from the photo outline
        let dir = Path::new(file).parent().map(Path::to_path_buf).unwrap_or_default();
        let mut refit = 0;
        let k = crate::photo::refit_lathes(&mut scene, &model, &dir, opts.quality.photo_res(), &mut still);
        if k > 0 {
            refit += k;
            model = pipeline::mesh_scene_lod(&scene, &mut Vec::new(), detail);
        }
        if refit > 0 {
            notes.push(format!("lathe refit {refit} points"));
        }
    }
    if scene.photos.is_empty() {
        for _ in 0..4 {
            let said = crate::faults::settle(&mut scene, &model);
            if said.is_empty() {
                break;
            }
            let new: Vec<String> = said.into_iter().filter(|s| !done.contains(s)).collect();
            done.extend(new);
            diags.truncate(parsed_diags);
            model = pipeline::mesh_scene_lod(&scene, &mut diags, detail);
        }
        if !done.is_empty() {
            notes.push(format!("repaired, nothing to do: {}", crate::faults::brief(&done)));
        }
    }
    crate::clash::check(&scene, &model, &mut diags);
    if seed == 0 && scene.photos.is_empty() {
        crate::faults::check(&scene, &model, text, &mut diags);
    }
    let step = |o: &PathBuf| matches!(pipeline::ext_of(o).as_str(), "step" | "stp");
    if opts.outs.iter().any(step) || opts.sheet.is_some() {
        model.cad = Some(std::sync::Arc::new(scene.clone()));
    }
    let base = model.nodes.len();
    let names: Vec<String> = model.nodes.iter().map(|n| n.name.clone()).collect();
    if opts.lod > 1 {
        let mut tris = vec![model.tri_count().to_string()];
        let level = |k: u32| pipeline::mesh_level(&scene, &mut Vec::new(), 0.5f32.powi(k as i32), Some(&model));
        let levels: Vec<Model> = (1..opts.lod.min(6)).map(level).collect();
        for n in model.nodes.iter_mut() {
            n.name = format!("{}_LOD0", n.name);
        }
        for (k, m) in (1..).zip(levels) {
            tris.push(m.tri_count().to_string());
            append(&mut model, m, |n| format!("{n}_LOD{k}"));
        }
        notes.push(format!("lod tris={}", tris.join("/")));
    }
    let mut photo = crate::photo::Applied::default();
    if !scene.photos.is_empty() {
        let dir = Path::new(file).parent().map(Path::to_path_buf).unwrap_or_default();
        let mut warns = Vec::new();
        photo =
            crate::photo::apply(&mut model, base, &scene.photos, &dir, opts.quality.photo_res(), &still, &mut warns);
        for w in warns {
            let (line, text) = w.split_once(": ").unwrap_or(("1", w.as_str()));
            diags.push(Diag::warn(&scene.file, line.parse().unwrap_or(1), text.to_string()));
        }
        for (k, f) in photo.fits.iter().enumerate() {
            notes.push(format!("fit photo{} iou={:.2} az={:.0} el={:.0}", k + 1, f.iou, f.cam.az, f.cam.el));
        }
    }
    if let Some(kind) = opts.collider {
        let spec = MatSpec { base: MatBase::Color([0.45, 0.8, 0.45]), rough: Some(0.9), ..Default::default() };
        let mi = mat_index(&mut model, &spec);
        let (mut tris, mut count) = (0, 0);
        for (i, name) in names.iter().enumerate() {
            let pts: Vec<V3> = model.prims(i).iter().flat_map(|p| p.mesh.pos.iter().copied()).collect();
            let raw = collider::shell(&pts, kind);
            if raw.tri.is_empty() {
                continue;
            }
            let mesh = mesh::finalize(&raw, 0.0, 1.0);
            tris += mesh.tri_count();
            count += 1;
            let pos = model.nodes[i].pos;
            let prims = vec![Prim3 { mat: mi, mesh }];
            model.nodes.push(Node {
                name: format!("UCX_{name}"),
                parent: Some(i),
                pos,
                prims,
                closed: true,
                sdf: false,
                skin: None,
                inst: None,
            });
        }
        notes.push(format!("collider {:?} parts={count} tris={tris}", kind).to_lowercase());
    }
    let env = scene.env.clone();
    (Some(Built { model, base, notes, photo, env }), diags)
}

/// Does the source use `rnd(..)` or `seed`? Without them variants differ by colour only.
fn uses_random(text: &str) -> bool {
    text.contains("rnd(") || text.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == "seed")
}

fn mat_index(model: &mut Model, spec: &MatSpec) -> usize {
    let key = spec.key();
    if let Some(i) = model.mats.iter().position(|m| m.key == key) {
        return i;
    }
    model.mats.push(crate::material::resolve(spec));
    model.mats.len() - 1
}

/// Append the nodes of `m` (materials shared by key, parents re-indexed). A rigged LOD node takes
/// the bones of the matching first-level node, so all levels move with one skeleton.
fn append(model: &mut Model, m: Model, rename: impl Fn(&str) -> String) {
    let off = model.nodes.len();
    let remap: Vec<usize> = m
        .mats
        .iter()
        .map(|x| match model.mats.iter().position(|y| y.key == x.key) {
            Some(i) => i,
            None => {
                model.mats.push(x.clone());
                model.mats.len() - 1
            }
        })
        .collect();
    for (k, mut n) in m.nodes.into_iter().enumerate() {
        if let (Some(sk), Some(first)) = (&n.skin, model.nodes.get(k).and_then(|f| f.skin.clone())) {
            let same = !std::sync::Arc::ptr_eq(sk, &first)
                && sk.bones.len() == first.bones.len()
                && sk.bones.iter().zip(&first.bones).all(|(a, b)| a.name == b.name && a.parent == b.parent);
            if same {
                let mut s = (**sk).clone();
                s.bones = first.bones.clone();
                n.skin = Some(std::sync::Arc::new(s));
            }
        }
        n.name = rename(&n.name);
        n.parent = n.parent.map(|p| p + off);
        n.inst = n.inst.map(|c| crate::instance::Inst { of: c.of + off, ..c });
        for p in n.prims.iter_mut() {
            p.mat = remap[p.mat];
        }
        model.nodes.push(n);
    }
}

/// `name.glb` -> `name_03.glb`.
fn numbered(p: &Path, k: u32) -> PathBuf {
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("model");
    let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");
    p.with_file_name(if ext.is_empty() { format!("{stem}_{k:02}") } else { format!("{stem}_{k:02}.{ext}") })
}

/// `--variants N`: N seeded builds, every output numbered, plus a contact sheet of 3/4 views.
pub fn build_variants(file: &str, text: &str, opts: &BuildOpts) -> BuildResult {
    let n = opts.variants.min(50);
    let mut r = BuildResult { file: file.to_string(), ..Default::default() };
    let mut tiles = Vec::new();
    let mut tris = Vec::new();
    for k in 1..=n {
        let (built, diags) = build_seeded(file, text, opts, k);
        if k == 1 {
            r.diags = pipeline::sorted(&diags);
        }
        let Some(b) = built else {
            return r;
        };
        let shown = b.shown();
        if k == 1 {
            r.name = shown.name.clone();
            r.tris = shown.tri_count();
            r.parts = shown.nodes.len();
            r.mats = shown.mats.len();
            r.size = shown.bounds.size().arr();
            r.notes = b.notes.clone();
            r.ok = true;
        }
        tris.push(shown.tri_count().to_string());
        let texs = pipeline::bake(&b.model, &mut r);
        let outs: Vec<PathBuf> = opts.outs.iter().map(|o| numbered(o, k)).collect();
        pipeline::write_outs(file, &b.model, &texs, &outs, &mut r);
        tiles.push(crate::render::hero(&shown, &texs, 256));
    }
    let random = if uses_random(text) { "rnd/seed" } else { "colours only, use rnd(seed) for shapes" };
    r.notes.push(format!("variants {n}: tris={} ({random})", tris.join("/")));
    let sheet_path = opts.png.clone().unwrap_or_else(|| {
        let first = opts.outs.first().cloned().unwrap_or_else(|| PathBuf::from(file));
        let stem = first.file_stem().and_then(|s| s.to_str()).unwrap_or("model").to_string();
        first.with_file_name(format!("{stem}_variants.png"))
    });
    let img = crate::render::sheet(&tiles, 5);
    pipeline::write_img(&sheet_path, &img, &mut r);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = "part table mat=oak\n  box 1 0.05 0.6 at 0 0.7 0\n  cyl 0.03 0.7 at 0.45 0.35 0.25 mirror xz\npart lamp parent=table mat=brass\n  sphere 0.08 at 0 0.8 0\n";

    #[test]
    fn lod_levels_get_coarser_and_share_materials() {
        let opts = BuildOpts { lod: 3, ..Default::default() };
        let (b, d) = build_seeded("t.forge", SRC, &opts, 0);
        assert!(d.is_empty(), "{d:?}");
        let b = b.unwrap();
        let names: Vec<&str> = b.model.nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["table_LOD0", "lamp_LOD0", "table_LOD1", "lamp_LOD1", "table_LOD2", "lamp_LOD2"]);
        assert_eq!(b.model.nodes[3].parent, Some(2), "lamp_LOD1 hangs under table_LOD1");
        assert_eq!(b.model.mats.len(), 2);
        let t = |i: usize| b.model.nodes[i].prims.iter().map(|p| p.mesh.tri_count()).sum::<usize>();
        let lvl = |k: usize| t(2 * k) + t(2 * k + 1);
        assert!(lvl(0) > lvl(1) && lvl(1) > lvl(2), "{} {} {}", lvl(0), lvl(1), lvl(2));
        assert!(t(1) > t(3) && t(3) >= t(5), "{} {} {}", t(1), t(3), t(5));
        assert!(b.model.nodes.iter().all(|n| n.closed));
        assert_eq!(b.shown().nodes.len(), 2);
    }

    #[test]
    fn colliders_are_closed_convex_and_small() {
        for kind in [collider::Collider::Hull, collider::Collider::Box] {
            let opts = BuildOpts { collider: Some(kind), ..Default::default() };
            let (b, _) = build_seeded("t.forge", SRC, &opts, 0);
            let b = b.unwrap();
            let ucx: Vec<&Node> = b.model.nodes.iter().filter(|n| n.name.starts_with("UCX_")).collect();
            assert_eq!(ucx.len(), 2);
            for u in &ucx {
                assert!(u.prims[0].mesh.is_closed() && u.prims[0].mesh.tri_count() <= 200, "{}", u.name);
                let ub = u.prims[0].mesh.bounds();
                let parent = &b.model.nodes[u.parent.unwrap()];
                let pb = parent.prims.iter().fold(crate::math::Aabb::EMPTY, |a, p| a.union(&p.mesh.bounds()));
                assert!((ub.min - pb.min).len() < 1e-3 && (ub.max - pb.max).len() < 1e-3, "{}", u.name);
            }
        }
    }

    #[test]
    fn variants_differ_and_write_a_sheet() {
        let dir = std::env::temp_dir().join(format!("forge_var_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = "part rock mat=stone\n  sphere 0.3*(1+rnd(seed)) scale 1 0.6+rnd(seed+1)*0.5 1\n";
        let opts = BuildOpts { outs: vec![dir.join("rock.glb")], variants: 4, ..Default::default() };
        let r = pipeline::build("rock.forge", src, &opts);
        assert!(r.ok, "{:?}", r.diags);
        for k in 1..=4 {
            assert!(dir.join(format!("rock_{k:02}.glb")).exists());
        }
        let sheet = dir.join("rock_variants.png");
        assert!(sheet.exists());
        let sizes: Vec<_> = (1..=4)
            .map(|k| build_seeded("t.forge", src, &BuildOpts::default(), k).0.unwrap().model.bounds.size())
            .collect();
        assert!(sizes.windows(2).any(|w| (w[0] - w[1]).len() > 0.01));
        // a normal build stays as it was (seed 0)
        let (a, _) = pipeline::build_model("t.forge", src);
        let (b, _) = build_seeded("t.forge", src, &BuildOpts::default(), 0);
        assert_eq!(a.unwrap().bounds.size(), b.unwrap().model.bounds.size());
        // without rnd the colours change
        let (c1, _) = build_seeded("t.forge", SRC, &BuildOpts::default(), 1);
        let (c2, _) = build_seeded("t.forge", SRC, &BuildOpts::default(), 2);
        assert_ne!(c1.unwrap().model.mats[0].spec.tint, c2.unwrap().model.mats[0].spec.tint);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
