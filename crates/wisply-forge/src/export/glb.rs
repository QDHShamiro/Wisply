//! glTF 2.0 binary (GLB): one node per part, PBR materials with embedded PNG textures.

use super::json::{self, J, esc};
use crate::material::{Kind, Material};
use crate::math::{V3, Xf, v3};
use crate::pipeline::Model;
use crate::tex::Tex;
use std::collections::HashMap;

struct Bin {
    data: Vec<u8>,
    views: Vec<String>,
    /// what is in `data`: hash of the bytes -> (offset, length, target, view)
    seen: HashMap<u64, Vec<(usize, usize, Option<u32>, usize)>>,
}

/// Hash of a block of bytes, eight at a time.
fn hash(bytes: &[u8]) -> u64 {
    let mix = |h: u64, w: u64| (h.rotate_left(5) ^ w).wrapping_mul(0x517c_c1b7_2722_0a95);
    let (words, rest) = bytes.as_chunks::<8>();
    let h = words.iter().fold(bytes.len() as u64, |h, w| mix(h, u64::from_le_bytes(*w)));
    rest.iter().fold(h, |h, b| mix(h, *b as u64))
}

impl Bin {
    /// Adds a block and gives its view. The same block a second time (a detail level that is no coarser, a
    /// repeated part) gives the first view again, so the file holds it once.
    fn push(&mut self, bytes: &[u8], target: Option<u32>) -> usize {
        let known = self.seen.entry(hash(bytes)).or_default();
        let same = |k: &&(usize, usize, Option<u32>, usize)| k.2 == target && &self.data[k.0..k.0 + k.1] == bytes;
        if let Some(k) = known.iter().find(same) {
            return k.3;
        }
        while !self.data.len().is_multiple_of(4) {
            self.data.push(0);
        }
        let off = self.data.len();
        self.data.extend_from_slice(bytes);
        known.push((off, bytes.len(), target, self.views.len()));
        let t = target.map(|t| format!(",\"target\":{t}")).unwrap_or_default();
        self.views.push(format!("{{\"buffer\":0,\"byteOffset\":{off},\"byteLength\":{}{t}}}", bytes.len()));
        self.views.len() - 1
    }
}

fn f32s(v: impl Iterator<Item = f32>) -> Vec<u8> {
    v.flat_map(|x| x.to_le_bytes()).collect()
}

fn fnum(x: f32) -> String {
    if x.is_finite() { format!("{x}") } else { "0".into() }
}

fn mat_json(
    m: &Material,
    tex: Option<&Tex>,
    ao: Option<usize>,
    tex_base: &mut Vec<(usize, Vec<u8>)>,
    img_views: &mut Vec<usize>,
    bin: &mut Bin,
) -> (String, Vec<&'static str>) {
    let mut ext_used = Vec::new();
    let mut pbr = vec![format!(
        "\"baseColorFactor\":[{},{},{},{}]",
        fnum(m.base[0]),
        fnum(m.base[1]),
        fnum(m.base[2]),
        fnum(m.base[3])
    )];
    pbr.push(format!("\"metallicFactor\":{}", fnum(m.metal.clamp(0.0, 1.0))));
    pbr.push(format!("\"roughnessFactor\":{}", fnum(m.rough.clamp(0.0, 1.0))));
    let mut extra = Vec::new();
    let mut exts: Vec<String> = Vec::new();
    let mut add_img = |bytes: &[u8], bin: &mut Bin, img_views: &mut Vec<usize>| -> usize {
        let v = bin.push(bytes, None);
        img_views.push(v);
        tex_base.push((img_views.len() - 1, Vec::new()));
        tex_base.len() - 1
    };
    if let Some(t) = tex {
        let png = t.png();
        let b = add_img(&png.base, bin, img_views);
        let o = add_img(&png.orm, bin, img_views);
        let n = add_img(&png.nrm, bin, img_views);
        pbr.push(format!("\"baseColorTexture\":{{\"index\":{b}}}"));
        pbr.push(format!("\"metallicRoughnessTexture\":{{\"index\":{o}}}"));
        extra.push(format!("\"normalTexture\":{{\"index\":{n}}}"));
        if ao.is_none() && m.occlusion {
            extra.push(format!("\"occlusionTexture\":{{\"index\":{o}}}"));
        }
        if let Some(e) = &png.emit {
            let ei = add_img(e, bin, img_views);
            extra.push(format!("\"emissiveTexture\":{{\"index\":{ei}}}"));
        }
    }
    if let Some(a) = ao {
        // baked object AO on the lightmap UVs replaces the tiling material AO
        extra.push(format!("\"occlusionTexture\":{{\"index\":{a},\"texCoord\":1}}"));
    }
    let e = m.emissive;
    let emax = e[0].max(e[1]).max(e[2]);
    if emax > 0.0 {
        let s = if emax > 1.0 { emax } else { 1.0 };
        extra.push(format!("\"emissiveFactor\":[{},{},{}]", fnum(e[0] / s), fnum(e[1] / s), fnum(e[2] / s)));
        if s > 1.0 {
            ext_used.push("KHR_materials_emissive_strength");
            exts.push(format!("\"KHR_materials_emissive_strength\":{{\"emissiveStrength\":{}}}", fnum(s)));
        }
    } else if tex.is_some_and(|t| t.glows()) {
        extra.push("\"emissiveFactor\":[1,1,1]".into());
    }
    let glass = m.preset.is_some_and(|p| p.kind == Kind::Glass);
    if m.cutout() {
        extra.push("\"alphaMode\":\"MASK\",\"alphaCutoff\":0.5".into());
    } else if m.base[3] < 0.999 || tex.is_some_and(|t| t.alpha) {
        extra.push("\"alphaMode\":\"BLEND\"".into());
    }
    if glass {
        ext_used.push("KHR_materials_transmission");
        ext_used.push("KHR_materials_ior");
        exts.push(
            "\"KHR_materials_transmission\":{\"transmissionFactor\":0.9},\"KHR_materials_ior\":{\"ior\":1.5}".into(),
        );
    }
    if let Some(r) = m.preset.and_then(|p| p.coat()) {
        ext_used.push("KHR_materials_clearcoat");
        let r = fnum(r);
        exts.push(format!("\"KHR_materials_clearcoat\":{{\"clearcoatFactor\":1,\"clearcoatRoughnessFactor\":{r}}}"));
    }
    if !exts.is_empty() {
        extra.push(format!("\"extensions\":{{{}}}", exts.join(",")));
    }
    if m.double_sided {
        extra.push("\"doubleSided\":true".into());
    }
    let mut s = format!("{{\"name\":\"{}\",\"pbrMetallicRoughness\":{{{}}}", esc(&m.key), pbr.join(","));
    for x in extra {
        s.push(',');
        s += &x;
    }
    s.push('}');
    (s, ext_used)
}

/// Serialize the model to GLB bytes.
pub fn write(model: &Model, texs: &[Option<Tex>]) -> Vec<u8> {
    let mut bin = Bin { data: Vec::new(), views: Vec::new(), seen: HashMap::new() };
    let mut accessors: Vec<String> = Vec::new();
    let mut meshes: Vec<String> = Vec::new();
    let mut nodes: Vec<String> = Vec::new();
    // materials and textures
    let mut textures: Vec<(usize, Vec<u8>)> = Vec::new();
    let mut img_views: Vec<usize> = Vec::new();
    let mut mats = Vec::new();
    let mut ext_used: Vec<&'static str> = Vec::new();
    let ao = model.lightmap.as_ref().map(|lm| {
        let v = bin.push(&crate::tex::png_grey(&lm.ao, lm.res, lm.res), None);
        img_views.push(v);
        textures.push((img_views.len() - 1, Vec::new()));
        textures.len() - 1
    });
    for (i, m) in model.mats.iter().enumerate() {
        let t = texs.get(i).and_then(|t| t.as_ref());
        let (s, e) = mat_json(m, t, ao, &mut textures, &mut img_views, &mut bin);
        mats.push(s);
        for x in e {
            if !ext_used.contains(&x) {
                ext_used.push(x);
            }
        }
    }
    let has_nrm_map: Vec<bool> = (0..model.mats.len()).map(|i| texs.get(i).is_some_and(|t| t.is_some())).collect();
    // meshes
    let mut mesh_of_node = vec![None; model.nodes.len()];
    for (ni, n) in model.nodes.iter().enumerate() {
        let mut prims = Vec::new();
        for (pi, p) in n.prims.iter().enumerate() {
            let m = &p.mesh;
            if m.idx.is_empty() {
                continue;
            }
            let mut mn = [f32::MAX; 3];
            let mut mx = [f32::MIN; 3];
            for q in &m.pos {
                for (k, v) in [q.x, q.y, q.z].into_iter().enumerate() {
                    mn[k] = mn[k].min(v);
                    mx[k] = mx[k].max(v);
                }
            }
            let pv = bin.push(&f32s(m.pos.iter().flat_map(|p| [p.x, p.y, p.z])), Some(34962));
            accessors.push(format!(
                "{{\"bufferView\":{pv},\"componentType\":5126,\"count\":{},\"type\":\"VEC3\",\"min\":[{},{},{}],\"max\":[{},{},{}]}}",
                m.pos.len(),
                fnum(mn[0]),
                fnum(mn[1]),
                fnum(mn[2]),
                fnum(mx[0]),
                fnum(mx[1]),
                fnum(mx[2])
            ));
            let a_pos = accessors.len() - 1;
            let nv = bin.push(
                &f32s(m.nrm.iter().flat_map(|n| {
                    let n = n.norm();
                    [n.x, n.y, n.z]
                })),
                Some(34962),
            );
            accessors.push(format!(
                "{{\"bufferView\":{nv},\"componentType\":5126,\"count\":{},\"type\":\"VEC3\"}}",
                m.nrm.len()
            ));
            let a_nrm = accessors.len() - 1;
            let uvv = bin.push(&f32s(m.uv.iter().flat_map(|u| [u[0], -u[1]])), Some(34962));
            accessors.push(format!(
                "{{\"bufferView\":{uvv},\"componentType\":5126,\"count\":{},\"type\":\"VEC2\"}}",
                m.uv.len()
            ));
            let a_uv = accessors.len() - 1;
            let mut attrs = format!("\"POSITION\":{a_pos},\"NORMAL\":{a_nrm},\"TEXCOORD_0\":{a_uv}");
            if let Some(uv2) =
                model.lightmap.as_ref().and_then(|lm| lm.uv2.get(ni)?.get(pi)).filter(|u| u.len() == m.pos.len())
            {
                let v2 = bin.push(&f32s(uv2.iter().flat_map(|u| *u)), Some(34962));
                accessors.push(format!(
                    "{{\"bufferView\":{v2},\"componentType\":5126,\"count\":{},\"type\":\"VEC2\"}}",
                    uv2.len()
                ));
                attrs += &format!(",\"TEXCOORD_1\":{}", accessors.len() - 1);
            }
            if let Some(sk) = &n.skin {
                let w = sk.weights_for(&m.pos);
                let jb: Vec<u8> = w.iter().flat_map(|q| q.iter().flat_map(|x| x.0.to_le_bytes())).collect();
                let jv = bin.push(&jb, Some(34962));
                accessors.push(format!(
                    "{{\"bufferView\":{jv},\"componentType\":5123,\"count\":{},\"type\":\"VEC4\"}}",
                    w.len()
                ));
                attrs += &format!(",\"JOINTS_0\":{}", accessors.len() - 1);
                let wv = bin.push(&f32s(w.iter().flat_map(|q| q.map(|x| x.1))), Some(34962));
                accessors.push(format!(
                    "{{\"bufferView\":{wv},\"componentType\":5126,\"count\":{},\"type\":\"VEC4\"}}",
                    w.len()
                ));
                attrs += &format!(",\"WEIGHTS_0\":{}", accessors.len() - 1);
            }
            if has_nrm_map.get(p.mat).copied().unwrap_or(false) {
                let t = super::tangents(m, true);
                let tv = bin.push(&f32s(t.iter().flat_map(|t| *t)), Some(34962));
                accessors.push(format!(
                    "{{\"bufferView\":{tv},\"componentType\":5126,\"count\":{},\"type\":\"VEC4\"}}",
                    t.len()
                ));
                attrs += &format!(",\"TANGENT\":{}", accessors.len() - 1);
            }
            let (ibytes, ctype) = if m.pos.len() <= 65535 {
                (m.idx.iter().flat_map(|i| (*i as u16).to_le_bytes()).collect::<Vec<u8>>(), 5123)
            } else {
                (m.idx.iter().flat_map(|i| i.to_le_bytes()).collect::<Vec<u8>>(), 5125)
            };
            let iv = bin.push(&ibytes, Some(34963));
            accessors.push(format!(
                "{{\"bufferView\":{iv},\"componentType\":{ctype},\"count\":{},\"type\":\"SCALAR\"}}",
                m.idx.len()
            ));
            let a_idx = accessors.len() - 1;
            // face shapes: one offset list per target; a part that stays still has no data
            let mut targets = String::new();
            if let Some(sk) = n.skin.as_ref().filter(|sk| !sk.shape_names().is_empty()) {
                let list: Vec<String> = sk
                    .shapes_for(&m.pos)
                    .iter()
                    .map(|d| {
                        let (mut mn, mut mx) = ([0f32; 3], [0f32; 3]);
                        for q in d {
                            for (k, v) in q.arr().into_iter().enumerate() {
                                mn[k] = mn[k].min(v);
                                mx[k] = mx[k].max(v);
                            }
                        }
                        let view = if mn == [0.0; 3] && mx == [0.0; 3] {
                            String::new()
                        } else {
                            let v = bin.push(&f32s(d.iter().flat_map(|q| q.arr())), Some(34962));
                            format!("\"bufferView\":{v},")
                        };
                        accessors.push(format!(
                            "{{{view}\"componentType\":5126,\"count\":{},\"type\":\"VEC3\",\"min\":[{},{},{}],\"max\":[{},{},{}]}}",
                            d.len(),
                            fnum(mn[0]),
                            fnum(mn[1]),
                            fnum(mn[2]),
                            fnum(mx[0]),
                            fnum(mx[1]),
                            fnum(mx[2])
                        ));
                        format!("{{\"POSITION\":{}}}", accessors.len() - 1)
                    })
                    .collect();
                targets = format!(",\"targets\":[{}]", list.join(","));
            }
            prims.push(format!("{{\"attributes\":{{{attrs}}},\"indices\":{a_idx},\"material\":{}{targets}}}", p.mat));
        }
        if !prims.is_empty() {
            let mut shapes = String::new();
            if let Some(names) = n.skin.as_ref().map(|sk| sk.shape_names()).filter(|s| !s.is_empty()) {
                let quoted: Vec<String> = names.iter().map(|s| format!("\"{s}\"")).collect();
                shapes = format!(
                    ",\"weights\":[{}],\"extras\":{{\"targetNames\":[{}]}}",
                    vec!["0"; names.len()].join(","),
                    quoted.join(",")
                );
            }
            meshes.push(format!("{{\"name\":\"{}\",\"primitives\":[{}]{shapes}}}", esc(&n.name), prims.join(",")));
            mesh_of_node[ni] = Some(meshes.len() - 1);
        }
    }
    // skeletons: joint nodes after the model nodes, children of their skinned node
    let mut skins: Vec<String> = Vec::new();
    let mut joint_nodes: Vec<String> = Vec::new();
    let mut skin_of_node = vec![None; model.nodes.len()];
    let mut anims: Vec<(String, Vec<String>, Vec<String>)> = Vec::new();
    let mut rigs: Vec<(&crate::human::Skin, crate::math::V3, usize)> = Vec::new();
    let mut joint_roots: Vec<Vec<String>> = vec![Vec::new(); model.nodes.len()];
    for (ni, n) in model.nodes.iter().enumerate() {
        let Some(sk) = &n.skin else { continue };
        if mesh_of_node[ni].is_none() {
            continue;
        }
        // LOD meshes of the same rig share the first skin (one skeleton for Unity)
        if let Some(r) = rigs.iter().find(|r| crate::human::same_rig(r.0, sk) && (r.1 - n.pos).len() < 1e-4) {
            skin_of_node[ni] = Some(r.2);
            continue;
        }
        let base = model.nodes.len() + joint_nodes.len();
        for (bi, b) in sk.bones.iter().enumerate() {
            let t = match b.parent {
                Some(p) => b.head - sk.bones[p].head,
                None => b.head,
            };
            let kids: Vec<String> = sk
                .bones
                .iter()
                .enumerate()
                .filter(|(_, c)| c.parent == Some(bi))
                .map(|(k, _)| (base + k).to_string())
                .collect();
            let mut s =
                format!("{{\"name\":\"{}\",\"translation\":[{},{},{}]", esc(&b.name), fnum(t.x), fnum(t.y), fnum(t.z));
            if !kids.is_empty() {
                s += &format!(",\"children\":[{}]", kids.join(","));
            }
            s.push('}');
            joint_nodes.push(s);
            if b.parent.is_none() {
                joint_roots[ni].push((base + bi).to_string());
            }
        }
        let ibm: Vec<f32> = sk
            .bones
            .iter()
            .flat_map(|b| [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., -b.head.x, -b.head.y, -b.head.z, 1.])
            .collect();
        let iv = bin.push(&f32s(ibm.into_iter()), None);
        accessors.push(format!(
            "{{\"bufferView\":{iv},\"componentType\":5126,\"count\":{},\"type\":\"MAT4\"}}",
            sk.bones.len()
        ));
        let joints: Vec<String> = (0..sk.bones.len()).map(|k| (base + k).to_string()).collect();
        skins.push(format!(
            "{{\"name\":\"{}\",\"inverseBindMatrices\":{},\"skeleton\":{},\"joints\":[{}]}}",
            esc(&n.name),
            accessors.len() - 1,
            joint_roots[ni].first().cloned().unwrap_or_else(|| base.to_string()),
            joints.join(",")
        ));
        skin_of_node[ni] = Some(skins.len() - 1);
        rigs.push((sk, n.pos, skins.len() - 1));
        // built-in clips (Idle/Walk/Run) on the joints, merged by clip name over all rigs
        for c in crate::creature::joints::clips(model, sk) {
            let tv = bin.push(&f32s(c.times.iter().copied()), None);
            accessors.push(format!(
                "{{\"bufferView\":{tv},\"componentType\":5126,\"count\":{},\"type\":\"SCALAR\",\"min\":[0],\"max\":[{}]}}",
                c.times.len(),
                fnum(c.duration())
            ));
            let ta = accessors.len() - 1;
            let k = match anims.iter().position(|(n, _, _)| *n == c.name) {
                Some(k) => k,
                None => {
                    anims.push((c.name.to_string(), Vec::new(), Vec::new()));
                    anims.len() - 1
                }
            };
            for t in &c.tracks {
                let Some(bi) = sk.bones.iter().position(|b| b.name == t.bone) else { continue };
                let mut out = vec![(bin.push(&f32s(t.rot.iter().flat_map(|q| *q)), None), "VEC4", "rotation")];
                if let Some(pos) = &t.pos {
                    out.push((bin.push(&f32s(pos.iter().flat_map(|p| [p.x, p.y, p.z])), None), "VEC3", "translation"));
                }
                for (view, ty, path) in out {
                    accessors.push(format!(
                        "{{\"bufferView\":{view},\"componentType\":5126,\"count\":{},\"type\":\"{ty}\"}}",
                        t.rot.len()
                    ));
                    let (_, samplers, channels) = &mut anims[k];
                    samplers.push(format!(
                        "{{\"input\":{ta},\"output\":{},\"interpolation\":\"LINEAR\"}}",
                        accessors.len() - 1
                    ));
                    channels.push(format!(
                        "{{\"sampler\":{},\"target\":{{\"node\":{},\"path\":\"{path}\"}}}}",
                        samplers.len() - 1,
                        base + bi
                    ));
                }
            }
        }
    }
    // `joint` clips move the nodes themselves
    for c in crate::motion::clips(model) {
        let tv = bin.push(&f32s(c.times.iter().copied()), None);
        let n = c.times.len();
        accessors.push(format!(
            "{{\"bufferView\":{tv},\"componentType\":5126,\"count\":{n},\"type\":\"SCALAR\",\"min\":[0],\"max\":[{}]}}",
            fnum(c.times.last().copied().unwrap_or(0.0))
        ));
        let ta = accessors.len() - 1;
        let (mut samplers, mut channels) = (Vec::new(), Vec::new());
        for t in &c.tracks {
            let rot = (!t.rot.is_empty()).then(|| (f32s(t.rot.iter().flat_map(|q| *q)), "VEC4", "rotation"));
            let pos = t.pos.as_ref().map(|p| (f32s(p.iter().flat_map(|p| p.arr())), "VEC3", "translation"));
            for (data, ty, path) in rot.into_iter().chain(pos) {
                let view = bin.push(&data, None);
                accessors
                    .push(format!("{{\"bufferView\":{view},\"componentType\":5126,\"count\":{n},\"type\":\"{ty}\"}}"));
                let to = accessors.len() - 1;
                samplers.push(format!("{{\"input\":{ta},\"output\":{to},\"interpolation\":\"LINEAR\"}}"));
                let (from, node) = (samplers.len() - 1, t.node);
                channels.push(format!("{{\"sampler\":{from},\"target\":{{\"node\":{node},\"path\":\"{path}\"}}}}"));
            }
        }
        anims.push((esc(&c.name), samplers, channels));
    }
    // nodes with hierarchy
    let mut children = vec![Vec::new(); model.nodes.len()];
    for (k, c) in model.nodes.iter().enumerate() {
        if let Some(p) = c.parent {
            children[p].push(k.to_string());
        }
    }
    let mut roots = Vec::new();
    for (i, n) in model.nodes.iter().enumerate() {
        let mut t = model.local_pos(i);
        // a copy points at the mesh of the first one and says how it was moved
        let moved = n.inst.and_then(|c| Some((c.of, crate::instance::trs(&c.xf)?)));
        if let Some((_, m)) = &moved {
            t += m.t;
        }
        let mut s = format!("{{\"name\":\"{}\"", esc(&n.name));
        if t.x != 0.0 || t.y != 0.0 || t.z != 0.0 {
            s += &format!(",\"translation\":[{},{},{}]", fnum(t.x), fnum(t.y), fnum(t.z));
        }
        if let Some((_, m)) = &moved {
            let [x, y, z, w] = m.q;
            if [x, y, z] != [0.0; 3] {
                s += &format!(",\"rotation\":[{},{},{},{}]", fnum(x), fnum(y), fnum(z), fnum(w));
            }
            if m.s.arr() != [1.0; 3] {
                s += &format!(",\"scale\":[{},{},{}]", fnum(m.s.x), fnum(m.s.y), fnum(m.s.z));
            }
        }
        if let Some(m) = mesh_of_node[moved.as_ref().map_or(i, |m| m.0)] {
            s += &format!(",\"mesh\":{m}");
        }
        if let Some(k) = skin_of_node[i] {
            s += &format!(",\"skin\":{k}");
        }
        let mut kids = std::mem::take(&mut children[i]);
        kids.extend(joint_roots[i].iter().cloned());
        if !kids.is_empty() {
            s += &format!(",\"children\":[{}]", kids.join(","));
        }
        s.push('}');
        nodes.push(s);
        if n.parent.is_none() {
            roots.push(i.to_string());
        }
    }
    nodes.extend(joint_nodes);
    let lamps = super::lights::punctual(model);
    if let Some((_, own)) = &lamps {
        roots.extend((nodes.len()..nodes.len() + own.len()).map(|i| i.to_string()));
        nodes.extend_from_slice(own);
        ext_used.push("KHR_lights_punctual");
    }
    while !bin.data.len().is_multiple_of(4) {
        bin.data.push(0);
    }
    let mut j = String::with_capacity(4096);
    j += "{\"asset\":{\"version\":\"2.0\",\"generator\":\"Wisply Forge\"}";
    if !ext_used.is_empty() {
        j += &format!(
            ",\"extensionsUsed\":[{}]",
            ext_used.iter().map(|e| format!("\"{e}\"")).collect::<Vec<_>>().join(",")
        );
    }
    if let Some((list, _)) = &lamps {
        j += &format!(",\"extensions\":{{{list}}}");
    }
    j += &format!(",\"scene\":0,\"scenes\":[{{\"name\":\"{}\",\"nodes\":[{}]}}]", esc(&model.name), roots.join(","));
    j += &format!(",\"nodes\":[{}]", nodes.join(","));
    if !meshes.is_empty() {
        j += &format!(",\"meshes\":[{}]", meshes.join(","));
    }
    if !skins.is_empty() {
        j += &format!(",\"skins\":[{}]", skins.join(","));
    }
    if !anims.is_empty() {
        let list: Vec<String> = anims
            .iter()
            .map(|(n, s, c)| {
                format!("{{\"name\":\"{n}\",\"samplers\":[{}],\"channels\":[{}]}}", s.join(","), c.join(","))
            })
            .collect();
        j += &format!(",\"animations\":[{}]", list.join(","));
    }
    if !mats.is_empty() {
        j += &format!(",\"materials\":[{}]", mats.join(","));
    }
    if !textures.is_empty() {
        j += &format!(
            ",\"textures\":[{}]",
            textures.iter().map(|(img, _)| format!("{{\"sampler\":0,\"source\":{img}}}")).collect::<Vec<_>>().join(",")
        );
        j += &format!(
            ",\"images\":[{}]",
            img_views
                .iter()
                .map(|v| format!("{{\"bufferView\":{v},\"mimeType\":\"image/png\"}}"))
                .collect::<Vec<_>>()
                .join(",")
        );
        j += ",\"samplers\":[{\"magFilter\":9729,\"minFilter\":9987,\"wrapS\":10497,\"wrapT\":10497}]";
    }
    if !accessors.is_empty() {
        j += &format!(",\"accessors\":[{}]", accessors.join(","));
    }
    if !bin.views.is_empty() {
        j += &format!(",\"bufferViews\":[{}]", bin.views.join(","));
        j += &format!(",\"buffers\":[{{\"byteLength\":{}}}]", bin.data.len());
    }
    j.push('}');
    let mut jb = j.into_bytes();
    while !jb.len().is_multiple_of(4) {
        jb.push(b' ');
    }
    let total = 12 + 8 + jb.len() + if bin.data.is_empty() { 0 } else { 8 + bin.data.len() };
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(jb.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&jb);
    if !bin.data.is_empty() {
        out.extend_from_slice(&(bin.data.len() as u32).to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(&bin.data);
    }
    out
}

/// What the reader found in a GLB.
#[derive(Debug, Default)]
pub struct GlbInfo {
    pub nodes: usize,
    pub tris: usize,
    pub mats: usize,
    pub images: usize,
    pub size: [f32; 3],
    pub min: [f32; 3],
    pub has_tangents: bool,
    pub json: Option<J>,
}

fn u32le(b: &[u8], o: usize) -> Result<u32, String> {
    b.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])).ok_or_else(|| "truncated".to_string())
}

/// Parse a GLB: header, JSON, BIN; checks that accessors fit their views; counts triangles and
/// computes the world bounds from the POSITION min/max and node transforms (turned boxes give a
/// box around the box).
pub fn read(b: &[u8]) -> Result<GlbInfo, String> {
    if b.get(0..4) != Some(b"glTF") || u32le(b, 4)? != 2 {
        return Err("not a glTF 2 binary".into());
    }
    if u32le(b, 8)? as usize != b.len() {
        return Err("length mismatch".into());
    }
    let jl = u32le(b, 12)? as usize;
    if b.get(16..20) != Some(b"JSON") {
        return Err("no JSON chunk".into());
    }
    let js = std::str::from_utf8(b.get(20..20 + jl).ok_or("truncated json")?).map_err(|e| e.to_string())?;
    let j = json::parse(js)?;
    let mut bin: &[u8] = &[];
    if 20 + jl < b.len() {
        let bl = u32le(b, 20 + jl)? as usize;
        if b.get(24 + jl..28 + jl) != Some(b"BIN\0") {
            return Err("no BIN chunk".into());
        }
        bin = b.get(28 + jl..28 + jl + bl).ok_or("truncated bin")?;
    }
    let views = j.get("bufferViews").map(|v| v.arr()).unwrap_or(&[]);
    let accs = j.get("accessors").map(|v| v.arr()).unwrap_or(&[]);
    for v in views {
        let end = (v.get("byteOffset").map(|x| x.num()).unwrap_or(0.0) as usize)
            .saturating_add(v.get("byteLength").map(|x| x.num()).unwrap_or(0.0) as usize);
        if end > bin.len() {
            return Err("bufferView out of range".into());
        }
    }
    let comp = |t: &str| match t {
        "SCALAR" => 1,
        "VEC2" => 2,
        "VEC3" => 3,
        "VEC4" => 4,
        _ => 16,
    };
    for a in accs {
        // without a view all values are 0
        let Some(v) = a.get("bufferView") else { continue };
        let v = views.get(v.num() as usize).ok_or("accessor without its bufferView")?;
        let size = match a.get("componentType").map(|x| x.num() as u32).unwrap_or(0) {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            _ => 4,
        };
        let need = (a.get("count").map(|x| x.num()).unwrap_or(0.0) as usize)
            .saturating_mul(comp(a.get("type").map(|x| x.str()).unwrap_or("")) * size);
        if need > v.get("byteLength").map(|x| x.num()).unwrap_or(0.0) as usize {
            return Err("accessor larger than its bufferView".into());
        }
    }
    let nodes = j.get("nodes").map(|v| v.arr()).unwrap_or(&[]);
    let meshes = j.get("meshes").map(|v| v.arr()).unwrap_or(&[]);
    // world translation per node (parents first)
    let mut parent = vec![None; nodes.len()];
    for (i, n) in nodes.iter().enumerate() {
        for c in n.get("children").map(|v| v.arr()).unwrap_or(&[]) {
            *parent.get_mut(c.num() as usize).ok_or("node with a missing child")? = Some(i);
        }
    }
    let local = |i: usize| -> Xf {
        let get = |key: &str| -> Vec<f32> {
            nodes[i].get(key).map(|v| v.arr()).unwrap_or(&[]).iter().map(|x| x.num() as f32).collect()
        };
        let t = get("translation");
        let t = if t.len() == 3 { v3(t[0], t[1], t[2]) } else { V3::ZERO };
        let q = get("rotation");
        let s = get("scale");
        let mut m = Xf::IDENTITY.m;
        if let [x, y, z, w] = q[..] {
            m = [
                [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
                [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
                [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
            ];
        }
        if let [x, y, z] = s[..] {
            for row in &mut m {
                *row = [row[0] * x, row[1] * y, row[2] * z];
            }
        }
        Xf { m, t }
    };
    let mut info = GlbInfo { nodes: nodes.len(), ..Default::default() };
    let mut mn = [f32::MAX; 3];
    let mut mx = [f32::MIN; 3];
    for (i, n) in nodes.iter().enumerate() {
        let mut w = local(i);
        let mut p = parent[i];
        let mut up = 0;
        while let Some(q) = p {
            up += 1;
            if up > 1000 {
                return Err("node tree too deep (loop?)".into());
            }
            w = local(q).then(&w);
            p = parent[q];
        }
        let Some(mi) = n.get("mesh") else { continue };
        let mesh = meshes.get(mi.num() as usize).ok_or("node with a missing mesh")?;
        for pr in mesh.get("primitives").map(|v| v.arr()).unwrap_or(&[]) {
            let attrs = pr.get("attributes");
            let pa = attrs.and_then(|a| a.get("POSITION")).and_then(|x| accs.get(x.num() as usize));
            let pa = pa.ok_or("mesh without positions")?;
            // without indices every three points are a triangle
            let ia = match pr.get("indices") {
                Some(x) => accs.get(x.num() as usize).ok_or("mesh without its indices")?,
                None => pa,
            };
            let tris = ia.get("count").map(|x| x.num()).unwrap_or(0.0) as usize / 3;
            info.tris = info.tris.saturating_add(tris);
            info.has_tangents |= attrs.and_then(|a| a.get("TANGENT")).is_some();
            let (amn, amx) =
                (pa.get("min").map(|v| v.arr()).unwrap_or(&[]), pa.get("max").map(|v| v.arr()).unwrap_or(&[]));
            if amn.len() == 3 && amx.len() == 3 {
                for corner in 0..8 {
                    let pick = |k: usize| if corner >> k & 1 == 0 { amn[k].num() as f32 } else { amx[k].num() as f32 };
                    let q = w.apply(v3(pick(0), pick(1), pick(2))).arr();
                    for k in 0..3 {
                        mn[k] = mn[k].min(q[k]);
                        mx[k] = mx[k].max(q[k]);
                    }
                }
            }
        }
    }
    if info.tris > 0 {
        info.size = [mx[0] - mn[0], mx[1] - mn[1], mx[2] - mn[2]];
        info.min = mn;
    }
    info.mats = j.len_of("materials");
    info.images = j.len_of("images");
    info.json = Some(j);
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_block_is_written_once() {
        let mut b = Bin { data: Vec::new(), views: Vec::new(), seen: HashMap::new() };
        let first = b.push(&[1, 2, 3, 4, 5, 6, 7, 8, 9], Some(34962));
        assert_eq!(b.push(&[1, 2, 3, 4, 5, 6, 7, 8, 8], Some(34962)), 1);
        assert_eq!(b.push(&[1, 2, 3, 4, 5, 6, 7, 8, 9], Some(34962)), first);
        assert_eq!(b.push(&[1, 2, 3, 4, 5, 6, 7, 8, 9], Some(34963)), 2, "indices never share with vertices");
        assert_eq!((b.views.len(), b.data.len()), (3, 33));
    }

    #[test]
    fn equal_detail_levels_cost_no_extra_bytes() {
        let size = |lod| {
            let opts = crate::pipeline::BuildOpts { lod, ..Default::default() };
            let src = "part a mat=paint_matte(#808080)\n  box 1 1 1 at 0 0.5 0\n";
            let (b, _) = crate::extras::build_seeded("t.forge", src, &opts, 0);
            let glb = write(&b.unwrap().model, &[]);
            let json = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
            glb.len() - json
        };
        // only the finest level has the tiny edge bevel, the coarser ones are the same box
        assert_eq!(size(2), size(3));
        assert!(size(1) < size(2));
    }
}
