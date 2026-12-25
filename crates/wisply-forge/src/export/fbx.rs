//! FBX binary 7.4 writer (Y-up, centimetres, one Model per part with its hierarchy,
//! materials with texture links) and a node-tree reader for the tests.

use super::TexFiles;
use crate::material::lin_to_srgb;
use crate::math::V3;
use crate::pipeline::Model;
use std::io::Write;

#[derive(Clone, Debug, PartialEq)]
pub enum Prop {
    I16(i16),
    Bool(bool),
    I32(i32),
    F32(f32),
    F64(f64),
    I64(i64),
    Str(Vec<u8>),
    Raw(Vec<u8>),
    AF32(Vec<f32>),
    AF64(Vec<f64>),
    AI32(Vec<i32>),
    AI64(Vec<i64>),
    ABool(Vec<bool>),
}

#[derive(Clone, Debug, Default)]
pub struct Node {
    pub name: String,
    pub props: Vec<Prop>,
    pub kids: Vec<Node>,
}

impl Node {
    fn new(name: &str) -> Node {
        Node { name: name.into(), props: Vec::new(), kids: Vec::new() }
    }
    fn p(mut self, p: Prop) -> Node {
        self.props.push(p);
        self
    }
    fn k(mut self, n: Node) -> Node {
        self.kids.push(n);
        self
    }
    pub fn child(&self, name: &str) -> Option<&Node> {
        self.kids.iter().find(|k| k.name == name)
    }
    pub fn children<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.kids.iter().filter(move |k| k.name == name)
    }
}

fn s(v: &str) -> Prop {
    Prop::Str(v.as_bytes().to_vec())
}

/// "name\0\x01Class" as FBX binary writes object names.
fn oname(name: &str, class: &str) -> Prop {
    let mut b = name.as_bytes().to_vec();
    b.extend_from_slice(b"\x00\x01");
    b.extend_from_slice(class.as_bytes());
    Prop::Str(b)
}

fn simple(name: &str, p: Prop) -> Node {
    Node::new(name).p(p)
}

/// A `P` entry of a Properties70 block.
fn pp(name: &str, ty: &str, label: &str, flags: &str, vals: Vec<Prop>) -> Node {
    let mut n = Node::new("P").p(s(name)).p(s(ty)).p(s(label)).p(s(flags));
    n.props.extend(vals);
    n
}

// ---------------------------------------------------------------- encoding

fn enc_array<T: Copy>(out: &mut Vec<u8>, code: u8, v: &[T], to: impl Fn(T) -> Vec<u8>) {
    out.push(code);
    let raw: Vec<u8> = v.iter().flat_map(|x| to(*x)).collect();
    out.extend_from_slice(&(v.len() as u32).to_le_bytes());
    if raw.len() > 128 {
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        let _ = z.write_all(&raw);
        let c = z.finish().unwrap_or_default();
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&(c.len() as u32).to_le_bytes());
        out.extend_from_slice(&c);
    } else {
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        out.extend_from_slice(&raw);
    }
}

fn enc_prop(out: &mut Vec<u8>, p: &Prop) {
    match p {
        Prop::I16(v) => {
            out.push(b'Y');
            out.extend_from_slice(&v.to_le_bytes());
        }
        Prop::Bool(v) => {
            out.push(b'C');
            out.push(if *v { 1 } else { 0 });
        }
        Prop::I32(v) => {
            out.push(b'I');
            out.extend_from_slice(&v.to_le_bytes());
        }
        Prop::F32(v) => {
            out.push(b'F');
            out.extend_from_slice(&v.to_le_bytes());
        }
        Prop::F64(v) => {
            out.push(b'D');
            out.extend_from_slice(&v.to_le_bytes());
        }
        Prop::I64(v) => {
            out.push(b'L');
            out.extend_from_slice(&v.to_le_bytes());
        }
        Prop::Str(v) | Prop::Raw(v) => {
            out.push(if matches!(p, Prop::Str(_)) { b'S' } else { b'R' });
            out.extend_from_slice(&(v.len() as u32).to_le_bytes());
            out.extend_from_slice(v);
        }
        Prop::AF32(v) => enc_array(out, b'f', v, |x| x.to_le_bytes().to_vec()),
        Prop::AF64(v) => enc_array(out, b'd', v, |x| x.to_le_bytes().to_vec()),
        Prop::AI32(v) => enc_array(out, b'i', v, |x| x.to_le_bytes().to_vec()),
        Prop::AI64(v) => enc_array(out, b'l', v, |x| x.to_le_bytes().to_vec()),
        Prop::ABool(v) => enc_array(out, b'b', v, |x| vec![x as u8]),
    }
}

fn enc_node(out: &mut Vec<u8>, n: &Node) {
    let start = out.len();
    out.extend_from_slice(&[0u8; 12]);
    out.push(n.name.len() as u8);
    out.extend_from_slice(n.name.as_bytes());
    let ps = out.len();
    for p in &n.props {
        enc_prop(out, p);
    }
    let plen = out.len() - ps;
    for k in &n.kids {
        enc_node(out, k);
    }
    // object blocks (`Name: id, "..", "" {}`) need the null record even when empty:
    // without it the FBX SDK drops an empty AnimationLayer and with it every take
    if !n.kids.is_empty() || n.props.is_empty() || n.name == "AnimationLayer" {
        out.extend_from_slice(&[0u8; 13]);
    }
    let end = out.len() as u32;
    out[start..start + 4].copy_from_slice(&end.to_le_bytes());
    out[start + 4..start + 8].copy_from_slice(&(n.props.len() as u32).to_le_bytes());
    out[start + 8..start + 12].copy_from_slice(&(plen as u32).to_le_bytes());
}

const FILE_ID: [u8; 16] =
    [0x28, 0xb3, 0x2a, 0xeb, 0xb6, 0x24, 0xcc, 0xc2, 0xbf, 0xc8, 0xb0, 0x2a, 0xa9, 0x2b, 0xfc, 0xf1];
const FOOT_ID: [u8; 16] =
    [0xfa, 0xbc, 0xab, 0x09, 0xd0, 0xc8, 0xd4, 0x66, 0xb1, 0x76, 0xfb, 0x83, 0x1c, 0xf7, 0x26, 0x7e];
const FOOT_MAGIC: [u8; 16] =
    [0xf8, 0x5a, 0x8c, 0x6a, 0xde, 0xf5, 0xd9, 0x7e, 0xec, 0xe9, 0x0c, 0xe3, 0x75, 0x8f, 0x29, 0x0b];

pub fn encode(roots: &[Node]) -> Vec<u8> {
    let mut out = Vec::with_capacity(1 << 16);
    out.extend_from_slice(b"Kaydara FBX Binary  \x00\x1a\x00");
    out.extend_from_slice(&7400u32.to_le_bytes());
    for r in roots {
        enc_node(&mut out, r);
    }
    out.extend_from_slice(&[0u8; 13]);
    out.extend_from_slice(&FOOT_ID);
    let pad = ((out.len() + 15) & !15) - out.len();
    out.extend(std::iter::repeat_n(0u8, if pad == 0 { 16 } else { pad }));
    out.extend_from_slice(&7400u32.to_le_bytes());
    out.extend_from_slice(&[0u8; 120]);
    out.extend_from_slice(&FOOT_MAGIC);
    out
}

// ---------------------------------------------------------------- document

const CM: f64 = 100.0;

/// Build the FBX document for a model. `files` = texture file names per material.
pub fn document(model: &Model, files: &[TexFiles]) -> Vec<Node> {
    let mut next_id: i64 = 1_000_000;
    let mut id = || {
        next_id += 1;
        next_id
    };
    let ts = Node::new("CreationTimeStamp")
        .k(simple("Version", Prop::I32(1000)))
        .k(simple("Year", Prop::I32(1970)))
        .k(simple("Month", Prop::I32(1)))
        .k(simple("Day", Prop::I32(1)))
        .k(simple("Hour", Prop::I32(10)))
        .k(simple("Minute", Prop::I32(0)))
        .k(simple("Second", Prop::I32(0)))
        .k(simple("Millisecond", Prop::I32(0)));
    let header = Node::new("FBXHeaderExtension")
        .k(simple("FBXHeaderVersion", Prop::I32(1003)))
        .k(simple("FBXVersion", Prop::I32(7400)))
        .k(simple("EncryptionType", Prop::I32(0)))
        .k(ts)
        .k(simple("Creator", s("Wisply Forge")));
    let gs = Node::new("GlobalSettings").k(simple("Version", Prop::I32(1000))).k(Node::new("Properties70")
        .k(pp("UpAxis", "int", "Integer", "", vec![Prop::I32(1)]))
        .k(pp("UpAxisSign", "int", "Integer", "", vec![Prop::I32(1)]))
        .k(pp("FrontAxis", "int", "Integer", "", vec![Prop::I32(2)]))
        .k(pp("FrontAxisSign", "int", "Integer", "", vec![Prop::I32(1)]))
        .k(pp("CoordAxis", "int", "Integer", "", vec![Prop::I32(0)]))
        .k(pp("CoordAxisSign", "int", "Integer", "", vec![Prop::I32(1)]))
        .k(pp("OriginalUpAxis", "int", "Integer", "", vec![Prop::I32(1)]))
        .k(pp("OriginalUpAxisSign", "int", "Integer", "", vec![Prop::I32(1)]))
        .k(pp("UnitScaleFactor", "double", "Number", "", vec![Prop::F64(1.0)]))
        .k(pp("OriginalUnitScaleFactor", "double", "Number", "", vec![Prop::F64(1.0)]))
        .k(pp("AmbientColor", "ColorRGB", "Color", "", vec![Prop::F64(0.0), Prop::F64(0.0), Prop::F64(0.0)]))
        .k(pp("DefaultCamera", "KString", "", "", vec![s("Producer Perspective")]))
        .k(pp("TimeMode", "enum", "", "", vec![Prop::I32(11)]))
        .k(pp("TimeSpanStart", "KTime", "Time", "", vec![Prop::I64(0)]))
        .k(pp("TimeSpanStop", "KTime", "Time", "", vec![Prop::I64(46_186_158_000)]))
        .k(pp("CustomFrameRate", "double", "Number", "", vec![Prop::F64(-1.0)])));
    let doc_id = id();
    let clips = crate::motion::clips(model);
    let docs = Node::new("Documents").k(simple("Count", Prop::I32(1))).k(Node::new("Document")
        .p(Prop::I64(doc_id))
        .p(s("Scene"))
        .p(s("Scene"))
        .k(Node::new("Properties70").k(pp("SourceObject", "object", "", "", vec![])).k(pp(
            "ActiveAnimStackName",
            "KString",
            "",
            "",
            vec![s(model
                .nodes
                .iter()
                .find_map(|n| n.skin.as_ref())
                .and_then(|sk| crate::anim::human_clips(sk).first().map(|c| c.name))
                .or(clips.first().map(|c| c.name.as_str()))
                .unwrap_or(""))],
        )))
        .k(simple("RootNode", Prop::I64(0))));
    let mut objects = Node::new("Objects");
    let mut conns = Node::new("Connections");
    let c_oo = |a: i64, b: i64| Node::new("C").p(s("OO")).p(Prop::I64(a)).p(Prop::I64(b));
    let c_op = |a: i64, b: i64, what: &str| Node::new("C").p(s("OP")).p(Prop::I64(a)).p(Prop::I64(b)).p(s(what));
    // materials and textures
    let mut mat_ids = Vec::new();
    let (mut n_tex, mut n_vid) = (0, 0);
    for (mi, m) in model.mats.iter().enumerate() {
        let mid = id();
        mat_ids.push(mid);
        let c = [lin_to_srgb(m.base[0]) as f64, lin_to_srgb(m.base[1]) as f64, lin_to_srgb(m.base[2]) as f64];
        let e = m.emissive;
        let shin = ((1.0 - m.rough.clamp(0.0, 1.0)) * 100.0) as f64;
        let mut p70 = Node::new("Properties70")
            .k(pp("ShadingModel", "KString", "", "", vec![s("Phong")]))
            .k(pp("DiffuseColor", "Color", "", "A", vec![Prop::F64(c[0]), Prop::F64(c[1]), Prop::F64(c[2])]))
            .k(pp("DiffuseFactor", "Number", "", "A", vec![Prop::F64(1.0)]))
            .k(pp(
                "EmissiveColor",
                "Color",
                "",
                "A",
                vec![Prop::F64(e[0].min(1.0) as f64), Prop::F64(e[1].min(1.0) as f64), Prop::F64(e[2].min(1.0) as f64)],
            ))
            .k(pp("EmissiveFactor", "Number", "", "A", vec![Prop::F64(e[0].max(e[1]).max(e[2]).max(1.0) as f64)]))
            .k(pp("SpecularColor", "Color", "", "A", vec![Prop::F64(0.2), Prop::F64(0.2), Prop::F64(0.2)]))
            .k(pp("Shininess", "Number", "", "A", vec![Prop::F64(shin)]))
            .k(pp("ReflectionFactor", "Number", "", "A", vec![Prop::F64(m.metal as f64)]));
        if m.base[3] < 0.999 {
            p70 = p70.k(pp("TransparencyFactor", "Number", "", "A", vec![Prop::F64(1.0 - m.base[3] as f64)])).k(pp(
                "Opacity",
                "Number",
                "",
                "A",
                vec![Prop::F64(m.base[3] as f64)],
            ));
        }
        objects.kids.push(
            Node::new("Material")
                .p(Prop::I64(mid))
                .p(oname(&m.key, "Material"))
                .p(s(""))
                .k(simple("Version", Prop::I32(102)))
                .k(simple("ShadingModel", s("phong")))
                .k(simple("MultiLayer", Prop::I32(0)))
                .k(p70),
        );
        let f = files.get(mi).cloned().unwrap_or_default();
        for (file, slot) in [(f.base, "DiffuseColor"), (f.nrm, "NormalMap"), (f.emit, "EmissiveColor")] {
            let Some(file) = file else { continue };
            let (tid, vid) = (id(), id());
            let tname = file.trim_end_matches(".png").to_string();
            objects.kids.push(
                Node::new("Video")
                    .p(Prop::I64(vid))
                    .p(oname(&tname, "Video"))
                    .p(s("Clip"))
                    .k(simple("Type", s("Clip")))
                    .k(Node::new("Properties70").k(pp("Path", "KString", "XRefUrl", "", vec![s(&file)])))
                    .k(simple("UseMipMap", Prop::I32(0)))
                    .k(simple("Filename", s(&file)))
                    .k(simple("RelativeFilename", s(&file))),
            );
            objects.kids.push(
                Node::new("Texture")
                    .p(Prop::I64(tid))
                    .p(oname(&tname, "Texture"))
                    .p(s(""))
                    .k(simple("Type", s("TextureVideoClip")))
                    .k(simple("Version", Prop::I32(202)))
                    .k(simple("TextureName", oname(&tname, "Texture")))
                    .k(Node::new("Properties70").k(pp("UseMaterial", "bool", "", "", vec![Prop::I32(1)])))
                    .k(simple("Media", oname(&tname, "Video")))
                    .k(simple("FileName", s(&file)))
                    .k(simple("RelativeFilename", s(&file)))
                    .k(Node::new("ModelUVTranslation").p(Prop::F64(0.0)).p(Prop::F64(0.0)))
                    .k(Node::new("ModelUVScaling").p(Prop::F64(1.0)).p(Prop::F64(1.0)))
                    .k(simple("Texture_Alpha_Source", s("None")))
                    .k(Node::new("Cropping").p(Prop::I32(0)).p(Prop::I32(0)).p(Prop::I32(0)).p(Prop::I32(0))),
            );
            conns.kids.push(c_oo(vid, tid));
            conns.kids.push(c_op(tid, mid, slot));
            n_tex += 1;
            n_vid += 1;
        }
    }
    // models and geometry
    let mut model_ids = Vec::new();
    let mut n_geo = 0;
    let (mut n_bones, mut n_attr, mut n_deform, mut n_pose) = (0usize, 0usize, 0usize, 0usize);
    let mut bone_hier: Vec<Node> = Vec::new();
    let fbx_track =
        |t: &crate::motion::Track| crate::anim::Track { bone: String::new(), rot: t.rot.clone(), pos: t.pos.clone() };
    let mut anim_tracks: Vec<(&str, Vec<f32>, i64, crate::anim::Track)> = Vec::new();
    let mut rigs: Vec<(&crate::human::Skin, crate::math::V3, Vec<i64>)> = Vec::new();
    // geometry and material slots of each node, for the copies that point at them
    let mut shapes: Vec<Option<(i64, Vec<usize>)>> = vec![None; model.nodes.len()];
    for (ni, n) in model.nodes.iter().enumerate() {
        let mid = id();
        model_ids.push(mid);
        let mut t = model.local_pos(ni);
        let moved = n.inst.and_then(|c| Some((c.of, crate::instance::trs(&c.xf)?)));
        if let Some((_, m)) = &moved {
            t += m.t;
        }
        let shared = moved.as_ref().and_then(|m| shapes[m.0].clone());
        objects.kids.push(
            Node::new("Model")
                .p(Prop::I64(mid))
                .p(oname(&n.name, "Model"))
                .p(s(if n.prims.is_empty() && shared.is_none() { "Null" } else { "Mesh" }))
                .k(simple("Version", Prop::I32(232)))
                .k(Node::new("Properties70")
                    .k(pp(
                        "Lcl Translation",
                        "Lcl Translation",
                        "",
                        "A",
                        vec![Prop::F64(t.x as f64 * CM), Prop::F64(t.y as f64 * CM), Prop::F64(t.z as f64 * CM)],
                    ))
                    .k(pp("DefaultAttributeIndex", "int", "Integer", "", vec![Prop::I32(0)]))
                    .k(pp("InheritType", "enum", "", "", vec![Prop::I32(1)])))
                .k(simple("Shading", Prop::Bool(true)))
                .k(simple("Culling", s("CullingOff"))),
        );
        if let (Some((_, m)), Some(props)) =
            (&moved, objects.kids.last_mut().and_then(|k| k.kids.iter_mut().find(|k| k.name == "Properties70")))
        {
            let turn = crate::anim::to_euler_xyz(m.q);
            for (name, v, rest) in [("Lcl Rotation", turn, 0.0), ("Lcl Scaling", m.s, 1.0)] {
                if v.arr() != [rest; 3] {
                    let vals = v.arr().iter().map(|x| Prop::F64(*x as f64)).collect();
                    props.kids.push(pp(name, name, "", "A", vals));
                }
            }
        }
        if let Some((gid, slots)) = shared {
            conns.kids.push(c_oo(gid, mid));
            conns.kids.extend(slots.iter().map(|&m| c_oo(mat_ids[m], mid)));
        }
        if n.prims.is_empty() {
            continue;
        }
        let gid = id();
        let (mut verts, mut pvi, mut nrm, mut uv, mut mats) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut slots: Vec<usize> = Vec::new();
        let lm_node = model.lightmap.as_ref().and_then(|lm| lm.uv2.get(ni));
        let mut uv2: Vec<f64> = Vec::new();
        for (pi, p) in n.prims.iter().enumerate() {
            let base = (verts.len() / 3) as i32;
            if let Some(u2) = lm_node.and_then(|l| l.get(pi)).filter(|u| u.len() == p.mesh.pos.len()) {
                // FBX UVs start at the bottom row
                uv2.extend(u2.iter().flat_map(|u| [u[0] as f64, 1.0 - u[1] as f64]));
            } else {
                uv2.extend(std::iter::repeat_n(0.0, p.mesh.pos.len() * 2));
            }
            let slot = match slots.iter().position(|&m| m == p.mat) {
                Some(k) => k,
                None => {
                    slots.push(p.mat);
                    slots.len() - 1
                }
            };
            for q in &p.mesh.pos {
                verts.extend_from_slice(&[q.x as f64 * CM, q.y as f64 * CM, q.z as f64 * CM]);
            }
            for u in &p.mesh.uv {
                uv.extend_from_slice(&[u[0] as f64, u[1] as f64]);
            }
            for c in p.mesh.idx.chunks_exact(3) {
                for (k, &i) in c.iter().enumerate() {
                    let v = base + i as i32;
                    pvi.push(if k == 2 { !v } else { v });
                    let nn = p.mesh.nrm[i as usize].norm();
                    nrm.extend_from_slice(&[nn.x as f64, nn.y as f64, nn.z as f64]);
                }
                mats.push(slot as i32);
            }
        }
        let uv_index: Vec<i32> = pvi.iter().map(|&v| if v < 0 { !v } else { v }).collect();
        let all_same = slots.len() == 1;
        let mut geo = Node::new("Geometry")
            .p(Prop::I64(gid))
            .p(oname(&n.name, "Geometry"))
            .p(s("Mesh"))
            .k(Node::new("Properties70"))
            .k(simple("GeometryVersion", Prop::I32(124)))
            .k(simple("Vertices", Prop::AF64(verts)))
            .k(simple("PolygonVertexIndex", Prop::AI32(pvi)))
            .k(Node::new("LayerElementNormal")
                .p(Prop::I32(0))
                .k(simple("Version", Prop::I32(101)))
                .k(simple("Name", s("")))
                .k(simple("MappingInformationType", s("ByPolygonVertex")))
                .k(simple("ReferenceInformationType", s("Direct")))
                .k(simple("Normals", Prop::AF64(nrm))))
            .k(Node::new("LayerElementUV")
                .p(Prop::I32(0))
                .k(simple("Version", Prop::I32(101)))
                .k(simple("Name", s("UVMap")))
                .k(simple("MappingInformationType", s("ByPolygonVertex")))
                .k(simple("ReferenceInformationType", s("IndexToDirect")))
                .k(simple("UV", Prop::AF64(uv)))
                .k(simple("UVIndex", Prop::AI32(uv_index.clone()))))
            .k(Node::new("LayerElementMaterial")
                .p(Prop::I32(0))
                .k(simple("Version", Prop::I32(101)))
                .k(simple("Name", s("")))
                .k(simple("MappingInformationType", s(if all_same { "AllSame" } else { "ByPolygon" })))
                .k(simple("ReferenceInformationType", s("IndexToDirect")))
                .k(simple("Materials", Prop::AI32(if all_same { vec![0] } else { mats }))))
            .k(Node::new("Layer")
                .p(Prop::I32(0))
                .k(simple("Version", Prop::I32(100)))
                .k(Node::new("LayerElement")
                    .k(simple("Type", s("LayerElementNormal")))
                    .k(simple("TypedIndex", Prop::I32(0))))
                .k(Node::new("LayerElement")
                    .k(simple("Type", s("LayerElementMaterial")))
                    .k(simple("TypedIndex", Prop::I32(0))))
                .k(Node::new("LayerElement")
                    .k(simple("Type", s("LayerElementUV")))
                    .k(simple("TypedIndex", Prop::I32(0)))));
        if lm_node.is_some() {
            // a second UV set: Unity reads it as the lightmap UV (uv2)
            let at = geo.kids.iter().position(|k| k.name == "Layer").unwrap_or(geo.kids.len());
            geo.kids.insert(
                at,
                Node::new("LayerElementUV")
                    .p(Prop::I32(1))
                    .k(simple("Version", Prop::I32(101)))
                    .k(simple("Name", s("UVMap2")))
                    .k(simple("MappingInformationType", s("ByPolygonVertex")))
                    .k(simple("ReferenceInformationType", s("IndexToDirect")))
                    .k(simple("UV", Prop::AF64(uv2)))
                    .k(simple("UVIndex", Prop::AI32(uv_index))),
            );
            geo.kids.push(Node::new("Layer").p(Prop::I32(1)).k(simple("Version", Prop::I32(100))).k(
                Node::new("LayerElement").k(simple("Type", s("LayerElementUV"))).k(simple("TypedIndex", Prop::I32(1))),
            ));
        }
        objects.kids.push(geo);
        n_geo += 1;
        conns.kids.push(c_oo(gid, mid));
        if let Some(sk) = &n.skin {
            // skeleton: LimbNode models under the mesh model, one cluster per weighted bone
            let mut bw: Vec<(Vec<i32>, Vec<f64>)> = vec![(Vec::new(), Vec::new()); sk.bones.len()];
            let mut base = 0i32;
            for p in &n.prims {
                for (vi, w) in sk.weights_for(&p.mesh.pos).iter().enumerate() {
                    for &(b, x) in w {
                        if x > 0.0 && (b as usize) < bw.len() {
                            bw[b as usize].0.push(base + vi as i32);
                            bw[b as usize].1.push(x as f64);
                        }
                    }
                }
                base += p.mesh.pos.len() as i32;
            }
            let wp = n.pos;
            let mat_t = |x: f64, y: f64, z: f64| -> Vec<f64> {
                vec![1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., x * CM, y * CM, z * CM, 1.]
            };
            let skin_id = id();
            objects.kids.push(
                Node::new("Deformer")
                    .p(Prop::I64(skin_id))
                    .p(oname(&n.name, "Deformer"))
                    .p(s("Skin"))
                    .k(simple("Version", Prop::I32(101)))
                    .k(simple("Link_DeformAcuracy", Prop::F64(50.0))),
            );
            conns.kids.push(c_oo(skin_id, gid));
            n_deform += 1;
            let pose_id = id();
            let mut pose = Node::new("Pose")
                .p(Prop::I64(pose_id))
                .p(oname(&format!("{}_bind", n.name), "Pose"))
                .p(s("BindPose"))
                .k(simple("Type", s("BindPose")))
                .k(simple("Version", Prop::I32(100)))
                .k(simple("NbPoseNodes", Prop::I32(sk.bones.len() as i32 + 1)))
                .k(Node::new("PoseNode")
                    .k(simple("Node", Prop::I64(mid)))
                    .k(simple("Matrix", Prop::AF64(mat_t(wp.x as f64, wp.y as f64, wp.z as f64)))));
            // LOD meshes of the same rig bind to the first skeleton (one set of bone names for Unity)
            let reuse =
                rigs.iter().find(|r| crate::human::same_rig(r.0, sk) && (r.1 - wp).len() < 1e-4).map(|r| r.2.clone());
            let fresh = reuse.is_none();
            let mut bone_ids = reuse.unwrap_or_default();
            for (bi, b) in sk.bones.iter().enumerate() {
                let g = wp + b.head;
                if fresh {
                    let (bid, aid) = (id(), id());
                    bone_ids.push(bid);
                    let t = match b.parent {
                        Some(p) => b.head - sk.bones[p].head,
                        None => b.head,
                    };
                    objects.kids.push(
                        Node::new("NodeAttribute")
                            .p(Prop::I64(aid))
                            .p(oname(&b.name, "NodeAttribute"))
                            .p(s("LimbNode"))
                            .k(Node::new("Properties70").k(pp("Size", "double", "Number", "", vec![Prop::F64(10.0)])))
                            .k(simple("TypeFlags", s("Skeleton"))),
                    );
                    objects.kids.push(
                        Node::new("Model")
                            .p(Prop::I64(bid))
                            .p(oname(&b.name, "Model"))
                            .p(s("LimbNode"))
                            .k(simple("Version", Prop::I32(232)))
                            .k(Node::new("Properties70")
                                .k(pp(
                                    "Lcl Translation",
                                    "Lcl Translation",
                                    "",
                                    "A",
                                    vec![
                                        Prop::F64(t.x as f64 * CM),
                                        Prop::F64(t.y as f64 * CM),
                                        Prop::F64(t.z as f64 * CM),
                                    ],
                                ))
                                .k(pp(
                                    "Lcl Rotation",
                                    "Lcl Rotation",
                                    "",
                                    "A",
                                    vec![Prop::F64(0.0), Prop::F64(0.0), Prop::F64(0.0)],
                                ))
                                .k(pp(
                                    "Lcl Scaling",
                                    "Lcl Scaling",
                                    "",
                                    "A",
                                    vec![Prop::F64(1.0), Prop::F64(1.0), Prop::F64(1.0)],
                                ))
                                .k(pp("InheritType", "enum", "", "", vec![Prop::I32(1)])))
                            .k(simple("Shading", Prop::Bool(true)))
                            .k(simple("Culling", s("CullingOff"))),
                    );
                    conns.kids.push(c_oo(aid, bid));
                    let parent = b.parent.map(|p| bone_ids[p]).unwrap_or(mid);
                    bone_hier.push(c_oo(bid, parent));
                    pose = pose.k(Node::new("PoseNode")
                        .k(simple("Node", Prop::I64(bid)))
                        .k(simple("Matrix", Prop::AF64(mat_t(g.x as f64, g.y as f64, g.z as f64)))));
                    n_bones += 1;
                    n_attr += 1;
                }
                let bid = bone_ids[bi];
                let (idx, w) = std::mem::take(&mut bw[bi]);
                if idx.is_empty() {
                    continue;
                }
                let cid = id();
                objects.kids.push(
                    Node::new("Deformer")
                        .p(Prop::I64(cid))
                        .p(oname(&b.name, "SubDeformer"))
                        .p(s("Cluster"))
                        .k(simple("Version", Prop::I32(100)))
                        .k(Node::new("UserData").p(s("")).p(s("")))
                        .k(simple("Indexes", Prop::AI32(idx)))
                        .k(simple("Weights", Prop::AF64(w)))
                        .k(simple("Transform", Prop::AF64(mat_t(-b.head.x as f64, -b.head.y as f64, -b.head.z as f64))))
                        .k(simple("TransformLink", Prop::AF64(mat_t(g.x as f64, g.y as f64, g.z as f64)))),
                );
                conns.kids.push(c_oo(cid, skin_id));
                conns.kids.push(c_oo(bid, cid));
                n_deform += 1;
            }
            if fresh {
                objects.kids.push(pose);
                n_pose += 1;
                for c in crate::creature::joints::clips(model, sk) {
                    for t in &c.tracks {
                        if let Some(bi) = sk.bones.iter().position(|b| b.name == t.bone) {
                            anim_tracks.push((c.name, c.times.clone(), bone_ids[bi], t.clone()));
                        }
                    }
                }
                rigs.push((sk, wp, bone_ids));
            }
        }
        // face shapes: one channel per shape with the offsets of the vertices it moves
        if let Some(sk) = n.skin.as_ref().filter(|sk| !sk.shape_names().is_empty()) {
            let all: Vec<V3> = n.prims.iter().flat_map(|p| p.mesh.pos.iter().copied()).collect();
            let blend = id();
            objects.kids.push(
                Node::new("Deformer")
                    .p(Prop::I64(blend))
                    .p(oname(&format!("{}_shapes", n.name), "Deformer"))
                    .p(s("BlendShape"))
                    .k(simple("Version", Prop::I32(100))),
            );
            conns.kids.push(c_oo(blend, gid));
            n_deform += 1;
            for (name, d) in sk.shape_names().iter().zip(sk.shapes_for(&all)) {
                let (channel, shape) = (id(), id());
                objects.kids.push(
                    Node::new("Deformer")
                        .p(Prop::I64(channel))
                        .p(oname(name, "SubDeformer"))
                        .p(s("BlendShapeChannel"))
                        .k(simple("Version", Prop::I32(100)))
                        .k(simple("DeformPercent", Prop::F64(0.0)))
                        .k(simple("FullWeights", Prop::AF64(vec![100.0]))),
                );
                let moved: Vec<usize> = (0..d.len()).filter(|&i| d[i] != V3::ZERO).collect();
                let offsets = moved.iter().flat_map(|&i| d[i].arr().map(|x| x as f64 * CM)).collect();
                objects.kids.push(
                    Node::new("Geometry")
                        .p(Prop::I64(shape))
                        .p(oname(name, "Geometry"))
                        .p(s("Shape"))
                        .k(simple("Version", Prop::I32(100)))
                        .k(simple("Indexes", Prop::AI32(moved.iter().map(|&i| i as i32).collect())))
                        .k(simple("Vertices", Prop::AF64(offsets)))
                        .k(simple("Normals", Prop::AF64(vec![0.0; moved.len() * 3]))),
                );
                conns.kids.push(c_oo(channel, blend));
                conns.kids.push(c_oo(shape, channel));
                n_deform += 1;
                n_geo += 1;
            }
        }
        conns.kids.extend(slots.iter().map(|&m| c_oo(mat_ids[m], mid)));
        shapes[ni] = Some((gid, slots));
    }
    // `joint` clips move the models themselves
    for c in &clips {
        for t in &c.tracks {
            anim_tracks.push((c.name.as_str(), c.times.clone(), model_ids[t.node], fbx_track(t)));
        }
    }
    // animation stacks: one per clip, Euler curves (XYZ order) per animated bone
    const KT: f64 = 46_186_158_000.0;
    let (mut n_stack, mut n_cnode, mut n_curve) = (0usize, 0usize, 0usize);
    let mut clip_names: Vec<&str> = Vec::new();
    for (name, ..) in &anim_tracks {
        if !clip_names.contains(name) {
            clip_names.push(name);
        }
    }
    let mut takes = Node::new("Takes").k(simple("Current", s(clip_names.first().copied().unwrap_or(""))));
    for name in clip_names {
        let (stack_id, layer_id) = (id(), id());
        let dur = anim_tracks.iter().filter(|a| a.0 == name).filter_map(|a| a.1.last().copied()).fold(0.0f32, f32::max);
        let stop = (dur as f64 * KT) as i64;
        let ktime = |n: &str, v: i64| pp(n, "KTime", "Time", "", vec![Prop::I64(v)]);
        objects.kids.push(
            Node::new("AnimationStack").p(Prop::I64(stack_id)).p(oname(name, "AnimStack")).p(s("")).k(Node::new(
                "Properties70",
            )
            .k(ktime("LocalStart", 0))
            .k(ktime("LocalStop", stop))
            .k(ktime("ReferenceStart", 0))
            .k(ktime("ReferenceStop", stop))),
        );
        objects
            .kids
            .push(Node::new("AnimationLayer").p(Prop::I64(layer_id)).p(oname("BaseLayer", "AnimLayer")).p(s("")));
        conns.kids.push(c_oo(layer_id, stack_id));
        n_stack += 1;
        for (_, times, bid, t) in anim_tracks.iter().filter(|a| a.0 == name) {
            let key_time: Vec<i64> = times.iter().map(|&x| (x as f64 * KT) as i64).collect();
            let mut chans: Vec<(&str, &str, Vec<[f32; 3]>)> = Vec::new();
            let mut prev = [0.0f32; 3];
            let eul: Vec<[f32; 3]> = t
                .rot
                .iter()
                .map(|q| {
                    if t.bone.is_empty() {
                        prev = crate::motion::euler_near(*q, prev);
                        return prev;
                    }
                    let e = crate::anim::to_euler_xyz(*q);
                    let mut v = [e.x, e.y, e.z];
                    for k in 0..3 {
                        v[k] -= 360.0 * ((v[k] - prev[k]) / 360.0).round();
                    }
                    prev = v;
                    v
                })
                .collect();
            if !eul.is_empty() {
                chans.push(("Lcl Rotation", "R", eul));
            }
            if let Some(pos) = &t.pos {
                let cm = CM as f32;
                chans.push(("Lcl Translation", "T", pos.iter().map(|p| [p.x * cm, p.y * cm, p.z * cm]).collect()));
            }
            for (prop, short, vals) in chans {
                let cn = id();
                let mut props = Node::new("Properties70");
                for (k, ax) in ["d|X", "d|Y", "d|Z"].iter().enumerate() {
                    props = props.k(pp(ax, "Number", "", "A", vec![Prop::F64(vals[0][k] as f64)]));
                }
                objects.kids.push(
                    Node::new("AnimationCurveNode").p(Prop::I64(cn)).p(oname(short, "AnimCurveNode")).p(s("")).k(props),
                );
                conns.kids.push(c_oo(cn, layer_id));
                conns.kids.push(c_op(cn, *bid, prop));
                n_cnode += 1;
                for (k, ax) in ["d|X", "d|Y", "d|Z"].iter().enumerate() {
                    let cv = id();
                    objects.kids.push(
                        Node::new("AnimationCurve")
                            .p(Prop::I64(cv))
                            .p(oname("", "AnimCurve"))
                            .p(s(""))
                            .k(simple("Default", Prop::F64(vals[0][k] as f64)))
                            .k(simple("KeyVer", Prop::I32(4009)))
                            .k(simple("KeyTime", Prop::AI64(key_time.clone())))
                            .k(simple("KeyValueFloat", Prop::AF32(vals.iter().map(|v| v[k]).collect())))
                            // linear keys, auto tangents (the flags Blender writes)
                            .k(simple("KeyAttrFlags", Prop::AI32(vec![1 << 2 | 1 << 8 | 1 << 13 | 1 << 14])))
                            .k(simple("KeyAttrDataFloat", Prop::AF32(vec![0.0, 0.0, 9.419_963e-30, 0.0])))
                            .k(simple("KeyAttrRefCount", Prop::AI32(vec![key_time.len() as i32]))),
                    );
                    conns.kids.push(c_op(cv, cn, ax));
                    n_curve += 1;
                }
            }
        }
        takes = takes.k(Node::new("Take")
            .p(s(name))
            .k(simple("FileName", s(&format!("{name}.tak"))))
            .k(Node::new("LocalTime").p(Prop::I64(0)).p(Prop::I64(stop)))
            .k(Node::new("ReferenceTime").p(Prop::I64(0)).p(Prop::I64(stop))));
    }
    // hierarchy (children after their parent in Connections is fine for importers)
    let mut hier = Vec::new();
    for (i, n) in model.nodes.iter().enumerate() {
        let parent = n.parent.map(|p| model_ids[p]).unwrap_or(0);
        hier.push(c_oo(model_ids[i], parent));
    }
    hier.extend(bone_hier);
    conns.kids.splice(0..0, hier);
    let defs =
        |name: &str, count: usize| Node::new("ObjectType").p(s(name)).k(simple("Count", Prop::I32(count as i32)));
    let total = 1
        + model.nodes.len()
        + n_bones
        + n_attr
        + n_deform
        + n_pose
        + n_geo
        + model.mats.len()
        + n_tex
        + n_vid
        + 2 * n_stack
        + n_cnode
        + n_curve;
    let definitions = Node::new("Definitions")
        .k(simple("Version", Prop::I32(100)))
        .k(simple("Count", Prop::I32(total as i32)))
        .k(defs("GlobalSettings", 1))
        .k(defs("Model", model.nodes.len() + n_bones))
        .k(defs("NodeAttribute", n_attr))
        .k(defs("Deformer", n_deform))
        .k(defs("Pose", n_pose))
        .k(defs("Geometry", n_geo))
        .k(defs("Material", model.mats.len()))
        .k(defs("Texture", n_tex))
        .k(defs("Video", n_vid))
        .k(defs("AnimationStack", n_stack))
        .k(defs("AnimationLayer", n_stack))
        .k(defs("AnimationCurveNode", n_cnode))
        .k(defs("AnimationCurve", n_curve));
    vec![
        header,
        simple("FileId", Prop::Raw(FILE_ID.to_vec())),
        simple("CreationTime", s("1970-01-01 10:00:00:000")),
        simple("Creator", s("Wisply Forge")),
        gs,
        docs,
        Node::new("References"),
        definitions,
        objects,
        conns,
        takes,
    ]
}

pub fn write(model: &Model, files: &[TexFiles]) -> Vec<u8> {
    encode(&document(model, files))
}

// ---------------------------------------------------------------- reader

struct Rd<'a> {
    b: &'a [u8],
}

impl Rd<'_> {
    fn u32(&self, o: usize) -> Result<u32, String> {
        self.b.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])).ok_or_else(|| "truncated".into())
    }
    fn arr<T>(&self, o: &mut usize, size: usize, f: impl Fn(&[u8]) -> T) -> Result<Vec<T>, String> {
        let n = self.u32(*o)? as usize;
        let enc = self.u32(*o + 4)?;
        let cl = self.u32(*o + 8)? as usize;
        let data = self.b.get(*o + 12..*o + 12 + cl).ok_or("truncated array")?;
        *o += 12 + cl;
        let raw = if enc == 1 {
            let mut d = flate2::read::ZlibDecoder::new(data);
            let mut v = Vec::new();
            std::io::Read::read_to_end(&mut d, &mut v).map_err(|e| e.to_string())?;
            v
        } else {
            data.to_vec()
        };
        if raw.len() != n * size {
            return Err("array size mismatch".into());
        }
        Ok(raw.chunks_exact(size).map(f).collect())
    }
    fn prop(&self, o: &mut usize) -> Result<Prop, String> {
        let t = *self.b.get(*o).ok_or("truncated")?;
        *o += 1;
        let g = |o: usize, n: usize| self.b.get(o..o + n).ok_or_else(|| "truncated".to_string());
        let p = match t {
            b'Y' => {
                let v = g(*o, 2)?;
                *o += 2;
                Prop::I16(i16::from_le_bytes([v[0], v[1]]))
            }
            b'C' => {
                let v = g(*o, 1)?[0];
                *o += 1;
                Prop::Bool(v != 0)
            }
            b'I' | b'F' => {
                let v = g(*o, 4)?;
                *o += 4;
                let a = [v[0], v[1], v[2], v[3]];
                if t == b'I' { Prop::I32(i32::from_le_bytes(a)) } else { Prop::F32(f32::from_le_bytes(a)) }
            }
            b'D' | b'L' => {
                let v = g(*o, 8)?;
                *o += 8;
                let a = [v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]];
                if t == b'D' { Prop::F64(f64::from_le_bytes(a)) } else { Prop::I64(i64::from_le_bytes(a)) }
            }
            b'S' | b'R' => {
                let n = self.u32(*o)? as usize;
                let v = g(*o + 4, n)?.to_vec();
                *o += 4 + n;
                if t == b'S' { Prop::Str(v) } else { Prop::Raw(v) }
            }
            b'f' => Prop::AF32(self.arr(o, 4, |c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))?),
            b'd' => {
                Prop::AF64(self.arr(o, 8, |c| f64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]))?)
            }
            b'i' => Prop::AI32(self.arr(o, 4, |c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]))?),
            b'l' => {
                Prop::AI64(self.arr(o, 8, |c| i64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]))?)
            }
            b'b' => Prop::ABool(self.arr(o, 1, |c| c[0] != 0)?),
            _ => return Err(format!("unknown property type {t}")),
        };
        Ok(p)
    }
    /// Read the node at `o`; None at a null record.
    fn node(&self, o: &mut usize) -> Result<Option<Node>, String> {
        let end = self.u32(*o)? as usize;
        let np = self.u32(*o + 4)? as usize;
        let nl = *self.b.get(*o + 12).ok_or("truncated")? as usize;
        if end == 0 {
            *o += 13;
            return Ok(None);
        }
        if end > self.b.len() || end <= *o {
            return Err("bad node end offset".into());
        }
        let name = String::from_utf8_lossy(self.b.get(*o + 13..*o + 13 + nl).ok_or("truncated")?).into_owned();
        let mut p = *o + 13 + nl;
        let mut n = Node::new(&name);
        for _ in 0..np {
            n.props.push(self.prop(&mut p)?);
        }
        while p < end {
            match self.node(&mut p)? {
                Some(k) => n.kids.push(k),
                None => break,
            }
        }
        if p != end {
            return Err(format!("node {name}: size mismatch"));
        }
        *o = end;
        Ok(Some(n))
    }
}

/// Parse a binary FBX into its top-level nodes.
pub fn read(b: &[u8]) -> Result<Vec<Node>, String> {
    if !b.starts_with(b"Kaydara FBX Binary  \x00") {
        return Err("not a binary FBX".into());
    }
    let r = Rd { b };
    let ver = r.u32(23)?;
    if ver != 7400 {
        return Err(format!("version {ver}"));
    }
    let mut o = 27;
    let mut out = Vec::new();
    while let Some(n) = r.node(&mut o)? {
        out.push(n);
    }
    if !b.ends_with(&FOOT_MAGIC) {
        return Err("bad footer".into());
    }
    Ok(out)
}

/// Statistics from an FBX node tree: (triangles, models, materials, unit scale, size in metres).
pub fn stats(roots: &[Node]) -> (usize, usize, usize, f64, [f64; 3]) {
    let obj = roots.iter().find(|n| n.name == "Objects");
    let unit = roots
        .iter()
        .find(|n| n.name == "GlobalSettings")
        .and_then(|g| g.child("Properties70"))
        .and_then(|p| p.children("P").find(|q| q.props.first() == Some(&s("UnitScaleFactor"))))
        .and_then(|q| match q.props.get(4) {
            Some(Prop::F64(v)) => Some(*v),
            _ => None,
        })
        .unwrap_or(1.0);
    let Some(obj) = obj else { return (0, 0, 0, unit, [0.0; 3]) };
    let id_of = |n: &Node| match n.props.first() {
        Some(Prop::I64(v)) => *v,
        _ => 0,
    };
    // connections child -> parent
    let mut parent: Vec<(i64, i64)> = Vec::new();
    if let Some(c) = roots.iter().find(|n| n.name == "Connections") {
        for k in c.children("C") {
            if let (Some(Prop::I64(a)), Some(Prop::I64(b))) = (k.props.get(1), k.props.get(2)) {
                parent.push((*a, *b));
            }
        }
    }
    let get = |m: &Node, name: &str, rest: f64| -> [f64; 3] {
        let mut v = [rest; 3];
        if let Some(p) =
            m.child("Properties70").and_then(|p| p.children("P").find(|q| q.props.first() == Some(&s(name))))
        {
            for (k, vk) in v.iter_mut().enumerate() {
                if let Some(Prop::F64(x)) = p.props.get(4 + k) {
                    *vk = *x;
                }
            }
        }
        v
    };
    let place = |mid: i64, mut at: [f64; 3]| -> [f64; 3] {
        let mut cur = mid;
        for _ in 0..64 {
            let Some(m) = obj.children("Model").find(|m| id_of(m) == cur) else { break };
            let (size, turn) = (get(m, "Lcl Scaling", 1.0), get(m, "Lcl Rotation", 0.0));
            for k in 0..3 {
                at[k] *= size[k];
            }
            // XYZ order: x first
            for (axis, deg) in turn.into_iter().enumerate() {
                let (sin, cos) = deg.to_radians().sin_cos();
                let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
                (at[a], at[b]) = (at[a] * cos - at[b] * sin, at[a] * sin + at[b] * cos);
            }
            let t = get(m, "Lcl Translation", 0.0);
            for k in 0..3 {
                at[k] += t[k];
            }
            match parent.iter().find(|(a, _)| *a == cur) {
                Some((_, b)) if *b != 0 => cur = *b,
                _ => break,
            }
        }
        at
    };
    let mut tris = 0;
    let mut mn = [f64::MAX; 3];
    let mut mx = [f64::MIN; 3];
    // shape geometries hold offsets, not points of the model
    for g in obj.children("Geometry").filter(|g| g.props.get(2) != Some(&s("Shape"))) {
        let gid = id_of(g);
        for &(_, model) in parent.iter().filter(|(a, _)| *a == gid) {
            if let Some(Prop::AI32(p)) = g.child("PolygonVertexIndex").and_then(|n| n.props.first()) {
                tris += p.iter().filter(|v| **v < 0).count();
            }
            if let Some(Prop::AF64(v)) = g.child("Vertices").and_then(|n| n.props.first()) {
                for c in v.chunks_exact(3) {
                    let at = place(model, [c[0], c[1], c[2]]);
                    for k in 0..3 {
                        mn[k] = mn[k].min(at[k]);
                        mx[k] = mx[k].max(at[k]);
                    }
                }
            }
        }
    }
    let f = unit / 100.0;
    let size = if tris > 0 { [(mx[0] - mn[0]) * f, (mx[1] - mn[1]) * f, (mx[2] - mn[2]) * f] } else { [0.0; 3] };
    (tris, obj.children("Model").count(), obj.children("Material").count(), unit, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_anim_layer_is_a_closed_block() {
        // the FBX SDK (Unity) drops every take when the layer has no null record
        let layer = Node::new("AnimationLayer").p(Prop::I64(7)).p(oname("BaseLayer", "AnimLayer")).p(s(""));
        let mut out = Vec::new();
        enc_node(&mut out, &layer);
        assert_eq!(&out[out.len() - 13..], &[0u8; 13]);
        let plain = Node::new("Count").p(Prop::I32(1));
        let mut out2 = Vec::new();
        enc_node(&mut out2, &plain);
        assert_eq!(out2.len(), 12 + 1 + 5 + 5);
    }
}
