//! What is kept, and what each result depends on. Everything a result reads goes into its key;
//! names, line numbers and places that only move a finished thing stay out, so a chair that is
//! shifted or renamed is still the same chair. A result with a warning is not kept: the warning
//! has to come again.

use super::{Key, Pack, Reader};
use crate::bake::Lightmap;
use crate::creature::CreatureSpec;
use crate::diag::Diag;
use crate::env::EnvSpec;
use crate::human::{HumanSpec, Piece, Skin};
use crate::material::Material;
use crate::math::V3;
use crate::math::Xf;
use crate::mesh::{Mesh, Raw};
use crate::pipeline::{MeshOpts, Model, Node, Prim3, mesh_part_groups_with};
use crate::scene::{Body, MatBase, Part, Prim};
use crate::tex::{Tex, TexPng};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

/// Bodies of a part as shells: body index, mesh, from the grid mesher.
pub type Groups = Vec<(usize, Raw, bool)>;

fn vecs(k: &mut Key, v: &[V3]) {
    k.words(v.len(), v.iter().flat_map(|p| p.arr().map(f32::to_le_bytes)));
}

fn mesh(k: &mut Key, m: &Mesh) {
    let Mesh { pos, nrm, uv, idx } = m;
    vecs(k, pos);
    vecs(k, nrm);
    k.words(uv.len(), uv.iter().flat_map(|t| t.map(f32::to_le_bytes)));
    k.words(idx.len(), idx.iter().map(|i| i.to_le_bytes()));
}

/// The content of a file (a very large one by its length and time).
fn file(k: &mut Key, p: &Path) {
    match std::fs::metadata(p) {
        Ok(m) if m.len() > 256 << 20 => k.dbg(&(p, super::stamp(&m))),
        Ok(_) => k.dbg(&std::fs::read(p).ok().map(|b| {
            let mut h = Key::new("file", "");
            h.bytes(&b);
            h.hex()
        })),
        Err(_) => k.dbg("missing"),
    }
}

// ---------------------------------------------------------------- parts

/// [`mesh_part_groups_with`], from the store when this part was meshed before.
pub fn part(p: &Part, unit: f32, mo: MeshOpts) -> (Groups, Vec<Diag>) {
    // round and square shells are made faster than a file is opened
    let quick = |b: &Body| {
        b.subd == 0 && !matches!(b.prim, Prim::Ext { .. } | Prim::Lathe { .. } | Prim::Sweep { .. } | Prim::Mesh(_))
    };
    if !p.is_sdf() && p.bodies.iter().all(quick) {
        return mesh_part_groups_with(p, unit, mo);
    }
    let id = super::id("part", |k| part_key(k, p, unit, mo));
    if let Some(g) = id.as_deref().and_then(super::load) {
        return (g, Vec::new());
    }
    let t0 = Instant::now();
    let (g, warns) = mesh_part_groups_with(p, unit, mo);
    if let Some(id) = id.filter(|_| warns.is_empty()) {
        super::save(&id, t0, |o| g.put(o));
    }
    (g, warns)
}

/// Every part of a scene. The parts of a used model are meshed once and then only moved, so ten
/// chairs cost one chair; a warning comes with the first of them.
pub fn parts(all: &[Part], unit: f32, mo: MeshOpts, share: &[Option<(usize, Xf)>]) -> Vec<(Groups, Vec<Diag>)> {
    use rayon::prelude::*;
    let mut seen: HashMap<*const Part, usize> = HashMap::new();
    let mut jobs: Vec<(&Part, f32)> = Vec::new();
    let from: Vec<usize> = all
        .iter()
        .zip(share)
        .map(|(p, skip)| {
            // a copy that shares the meshes of an earlier part needs none of its own
            if skip.is_some() {
                return 0;
            }
            let next = jobs.len();
            let (i, job) = match &p.of {
                Some(o) => (*seen.entry(Arc::as_ptr(&o.part)).or_insert(next), (&*o.part, o.unit)),
                None => (next, (p, unit)),
            };
            if i == next {
                jobs.push(job);
            }
            i
        })
        .collect();
    let mut made: Vec<(Groups, Vec<Diag>)> = jobs.par_iter().map(|(p, u)| part(p, *u, mo)).collect();
    let moved = |((p, i), skip): ((&Part, usize), &Option<(usize, Xf)>)| {
        if skip.is_some() {
            return (Vec::new(), Vec::new());
        }
        let Some(o) = &p.of else { return std::mem::take(&mut made[i]) };
        let (mut g, warns) = (made[i].0.clone(), std::mem::take(&mut made[i].1));
        g.iter_mut().for_each(|(_, raw, _)| raw.transform(&o.at));
        (g, warns)
    };
    all.iter().zip(from).zip(share).map(moved).collect()
}

fn part_key(k: &mut Key, p: &Part, unit: f32, mo: MeshOpts) {
    let Part { name: _, parent: _, pivot: _, mat, blend, detail, bodies, of: _, line: _, file: _ } = p;
    let MeshOpts { detail: fine, micro_bevel, flat } = mo;
    k.dbg(&(unit, fine, micro_bevel, flat, blend, detail, bodies.len()));
    // of the materials only this counts: which bodies share one, and gradients (they keep bodies apart)
    let mats: Vec<_> =
        bodies.iter().map(|b| b.mat.as_ref().unwrap_or(mat)).map(|m| (m.key(), !m.fade.is_empty())).collect();
    for (b, own) in bodies.iter().zip(&mats) {
        let Body { op, prim, copies, round, bevel, seg, taper, subd, mat, gear: _, line: _, file: _ } = b;
        let first = mats.iter().position(|m| m == own);
        k.dbg(&(op, round, bevel, seg, taper, subd, mat.is_some(), first, own.1));
        match prim {
            Prim::Mesh(m) => {
                let Raw { pos, tri } = &*m.0;
                k.bytes(b"mesh");
                vecs(k, pos);
                k.words(tri.len(), tri.iter().flatten().map(|i| i.to_le_bytes()));
            }
            p => k.dbg(p),
        }
        let nums = copies.iter().flat_map(|x| x.m.into_iter().flatten().chain(x.t.arr()));
        k.words(copies.len(), nums.map(f32::to_le_bytes));
    }
}

// ---------------------------------------------------------------- textures

/// The texture of a material: from the store, or from `make` (with its warning).
pub fn tex(m: &Material, make: impl FnOnce() -> (Option<Tex>, Option<String>)) -> (Option<Tex>, Option<String>) {
    let id = super::id("tex", |k| {
        k.dbg(&(&m.spec, m.preset.map(|p| p.name), m.metal, m.rough));
        if let MatBase::Custom { albedo, normal } = &m.spec.base {
            file(k, Path::new(albedo));
            normal.iter().for_each(|n| file(k, Path::new(n)));
        }
    });
    let Some(id) = id else { return make() };
    if let Some(t) = super::load::<Tex>(&id) {
        t.name(id);
        return (Some(t), None);
    }
    let t0 = Instant::now();
    let (t, warn) = make();
    if let (Some(t), None) = (&t, &warn) {
        if t.png_is_exact() {
            super::save(&id, t0, |o| t.put(o));
        }
        t.name(id);
    }
    (t, warn)
}

impl Pack for Tex {
    fn put(&self, o: &mut Vec<u8>) {
        let TexPng { base, orm, nrm, emit } = self.png();
        self.size.put(o);
        self.alpha.put(o);
        base.put(o);
        orm.put(o);
        nrm.put(o);
        emit.put(o);
    }
    fn get(r: &mut Reader<'_>) -> Option<Self> {
        let (size, alpha) = Pack::get(r)?;
        let png = TexPng { base: Pack::get(r)?, orm: Pack::get(r)?, nrm: Pack::get(r)?, emit: Pack::get(r)? };
        Tex::from_png(size, alpha, png)
    }
}

// ---------------------------------------------------------------- people and creatures

/// A finished person or animal around its own origin.
pub struct Figure {
    pub pieces: Vec<Piece>,
    /// texture of the `face` (people) or `body` (creatures) piece
    pub tex: Option<Tex>,
    /// baked textures of other pieces, by their `what`
    pub texs: Vec<(String, Tex)>,
    pub skin: Skin,
}

impl Pack for Figure {
    fn put(&self, o: &mut Vec<u8>) {
        let Figure { pieces, tex, texs, skin } = self;
        pieces.put(o);
        tex.put(o);
        texs.put(o);
        skin.put(o);
    }
    fn get(r: &mut Reader<'_>) -> Option<Self> {
        Some(Figure { pieces: Pack::get(r)?, tex: Pack::get(r)?, texs: Pack::get(r)?, skin: Pack::get(r)? })
    }
}

fn figure(
    id: Option<String>,
    warns: &mut Vec<String>,
    make: impl FnOnce(&mut Vec<String>) -> Result<Figure, String>,
) -> Result<Figure, String> {
    let Some(id) = id else { return make(warns) };
    let name = |f: &Figure| {
        f.tex.iter().for_each(|t| t.name(id.clone()));
        f.texs.iter().for_each(|(what, t)| t.name(format!("{id}_{what}")));
    };
    if let Some(f) = super::load::<Figure>(&id) {
        name(&f);
        return Ok(f);
    }
    let t0 = Instant::now();
    let before = warns.len();
    let f = make(warns)?;
    if warns.len() == before {
        name(&f);
        if f.tex.iter().chain(f.texs.iter().map(|x| &x.1)).all(Tex::png_is_exact) {
            super::save(&id, t0, |o| f.put(o));
        }
    }
    Ok(f)
}

/// [`crate::human::build_at`], from the store when this person was built before.
pub fn human(s: &HumanSpec, dir: &Path, budget: Option<usize>, warns: &mut Vec<String>) -> Result<Figure, String> {
    let id = super::id("human", |k| {
        k.dbg(&(HumanSpec { name: String::new(), line: 0, at: V3::ZERO, ..s.clone() }, budget));
        k.dbg(&crate::human::asset_stamp());
        s.face.iter().for_each(|(p, _)| file(k, &dir.join(p)));
    });
    figure(id, warns, |w| {
        let p = crate::human::build_at(s, dir, budget, w)?;
        let rough = p.pieces.iter().find(|x| x.what == "face").map_or(0.5, |x| x.rough);
        let tex = p.face_tex.map(|(n, rgba)| Tex::flat(n, rgba, rough, 0.0));
        let texs = p.texs.into_iter().map(|(w, t)| (w.to_string(), t)).collect();
        Ok(Figure { pieces: p.pieces, tex, texs, skin: p.skin })
    })
}

/// [`crate::creature::build`], from the store when this animal was built before.
pub fn creature(s: &CreatureSpec, budget: Option<usize>, warns: &mut Vec<String>) -> Result<Figure, String> {
    let id = super::id("creature", |k| {
        k.dbg(&(CreatureSpec { name: String::new(), line: 0, at: V3::ZERO, ..s.clone() }, budget));
    });
    figure(id, warns, |w| {
        let c = crate::creature::build(s, budget, w)?;
        let rough = c.pieces.iter().find(|x| x.what == "body").map_or(0.5, |x| x.rough);
        let tex = c.tex.map(|(n, rgba)| Tex::flat(n, rgba, rough, 0.0).with_normals(c.nrm));
        Ok(Figure { pieces: c.pieces, tex, texs: Vec::new(), skin: c.skin })
    })
}

// ---------------------------------------------------------------- preview and light map

/// The preview as PNG bytes; `make` renders it and says whether it went without a warning.
pub fn preview(
    model: &Model,
    texs: &[Option<Tex>],
    size: usize,
    env: Option<&EnvSpec>,
    dir: &Path,
    make: impl FnOnce() -> (Vec<u8>, bool),
) -> Vec<u8> {
    let id = super::id("preview", |k| {
        let Model { name: _, nodes, mats, bounds, shift: _, lightmap: _, cad: _, motion: _, nature: _ } = model;
        k.dbg(&(size, bounds, nodes.len(), mats.len()));
        for n in nodes {
            let Node { name: _, parent: _, pos, prims, closed: _, sdf: _, skin, inst: _ } = n;
            k.dbg(&(pos, skin.is_some(), prims.len()));
            for Prim3 { mat, mesh: m } in prims {
                k.dbg(mat);
                mesh(k, m);
            }
        }
        for (i, m) in mats.iter().enumerate() {
            let Material {
                key,
                spec: _,
                preset,
                base,
                metal,
                rough,
                emissive,
                tile,
                textured,
                double_sided,
                image: _,
                occlusion: _,
            } = m;
            k.dbg(&(key, preset.map(|p| p.name), base, metal, rough, emissive, tile, textured, double_sided));
            k.dbg(&texs.get(i).and_then(|t| t.as_ref()).map(|t| t.id()));
        }
        if let Some(e) = env {
            k.dbg(&EnvSpec { line: 0, ..e.clone() });
            if e.file {
                file(k, &dir.join(&e.what));
            }
        }
    });
    if let Some(png) = id.as_deref().and_then(super::load::<Vec<u8>>) {
        return png;
    }
    let t0 = Instant::now();
    let (png, good) = make();
    if let Some(id) = id.filter(|_| good) {
        super::save(&id, t0, |o| png.put(o));
    }
    png
}

type Uv2 = Vec<Vec<Vec<[f32; 2]>>>;

/// [`crate::bake::bake`], from the store when these meshes were traced before.
pub fn lightmap(model: &mut Model, res: usize) -> Result<(), String> {
    // every copy gets its own light
    model.unshare();
    let id = super::id("light", |k| {
        k.dbg(&(res, model.bounds, model.nodes.len()));
        for n in &model.nodes {
            k.dbg(&(&n.name, n.pos, n.prims.len(), n.skin.is_some()));
            n.prims.iter().for_each(|p| mesh(k, &p.mesh));
            if n.skin.is_some() {
                n.prims.iter().for_each(|p| k.dbg(&model.mats[p.mat].key));
            }
        }
    });
    if let Some((meshes, uv2, (res, ao))) =
        id.as_deref().and_then(super::load::<(Vec<Vec<Mesh>>, Uv2, (usize, Vec<u8>))>)
        && fits(model, &meshes, &uv2)
        && res.checked_mul(res) == Some(ao.len())
    {
        for (n, ms) in model.nodes.iter_mut().zip(meshes) {
            for (p, m) in n.prims.iter_mut().zip(ms) {
                p.mesh = m;
            }
        }
        model.lightmap = Some(std::sync::Arc::new(Lightmap { res, ao, uv2 }));
        return Ok(());
    }
    let t0 = Instant::now();
    crate::bake::bake(model, res)?;
    if let (Some(id), Some(l)) = (id, &model.lightmap) {
        super::save(&id, t0, |o| {
            model.nodes.len().put(o);
            for n in &model.nodes {
                n.prims.len().put(o);
                n.prims.iter().for_each(|p| p.mesh.put(o));
            }
            l.uv2.put(o);
            l.res.put(o);
            l.ao.put(o);
        });
    }
    Ok(())
}

/// One mesh and one UV list per primitive, one UV per vertex.
fn fits(model: &Model, meshes: &[Vec<Mesh>], uv2: &Uv2) -> bool {
    model.nodes.len() == meshes.len()
        && meshes.len() == uv2.len()
        && model.nodes.iter().zip(meshes).zip(uv2).all(|((n, ms), us)| {
            n.prims.len() == ms.len() && ms.len() == us.len() && ms.iter().zip(us).all(|(m, u)| m.pos.len() == u.len())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(src: &str, unit: f32) -> String {
        let r = crate::lang::parse("t.forge", src, &|_| Err(std::io::Error::other("no")), false);
        assert!(r.diags.iter().all(|d| !d.is_error()), "{src}");
        let mut k = Key::new("part", "");
        part_key(&mut k, &r.scene.parts[0], unit, MeshOpts::default());
        k.hex()
    }

    #[test]
    fn a_part_key_holds_what_shapes_it_and_nothing_else() {
        let a = key("part a mat=red\n  box 1 1 1\n  - cyl 0.2 2\n", 1.0);
        assert_eq!(a, key("\npart other mat=oak\n  box 1 1 1\n  - cyl 0.2 2\n", 1.0), "name, line and colour");
        for (other, unit) in [
            ("part a mat=red\n  box 1 1 1\n  - cyl 0.2 2\n", 2.0),
            ("part a mat=red\n  box 1 1 1.001\n  - cyl 0.2 2\n", 1.0),
            ("part a mat=red\n  box 1 1 1\n  - cyl 0.2 2 at 0.1 0 0\n", 1.0),
            ("part a mat=red\n  box 1 1 1\n  - cyl 0.2 2 seg=8\n", 1.0),
            ("part a mat=red\n  box 1 1 1 mat=oak\n  - cyl 0.2 2\n", 1.0),
            ("part a mat=red\n  - cyl 0.2 2\n  box 1 1 1\n", 1.0),
            ("part a mat=red tint=#aa0000>#0000aa\n  box 1 1 1\n  - cyl 0.2 2\n", 1.0),
        ] {
            assert_ne!(a, key(other, unit), "{other}");
        }
    }

    #[test]
    fn textures_come_back_as_they_were() {
        let px: Vec<u8> = (0..16 * 16u32).flat_map(|i| [i as u8, (i / 3) as u8, 7, 255]).collect();
        let t = Tex::flat(16, px.clone(), 0.4, 0.1);
        assert!(t.png_is_exact());
        let mut o = Vec::new();
        t.put(&mut o);
        let b = Tex::get(&mut Reader::new(&o)).unwrap();
        assert_eq!((b.size, b.alpha, b.glows()), (16, false, false));
        assert_eq!(b.px().base, px);
        assert_eq!((&b.px().orm, &b.px().nrm), (&t.px().orm, &t.px().nrm));
        assert_eq!(b.png().base, t.png().base);
        assert_eq!(b.id(), t.id());
        // half see-through pixels without the alpha flag would be lost in the file
        let mut thin = px;
        thin[3] = 252;
        assert!(!Tex::flat(16, thin, 0.4, 0.1).png_is_exact());
    }
}
