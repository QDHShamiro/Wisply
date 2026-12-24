//! STEP (ISO 10303-21, AP214): exact CAD solids in millimetres, Z-up. One product per part.
//!
//! Shapes Forge knows exactly keep their real surfaces: a cylinder is 3 faces, not 64 facets
//! ([`super::step_exact`]). Everything else (smooth blends, people, tapered bodies) becomes a
//! solid of flat faces with coplanar triangles merged ([`super::step_facet`]).

use super::step_exact as exact;
use super::step_facet as facet;
use super::stl::to_print;
use crate::material::Material;
use crate::mesh::Raw;
use crate::pipeline::{self, MeshOpts, Model};
use crate::scene::{Op, Part, Scene};
use std::collections::HashMap;
use std::fmt::Write;

/// A point or direction in print space (mm, Z-up).
pub type P = [f64; 3];

pub fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn mul(a: P, s: f64) -> P {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: P, b: P) -> P {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn norm(a: P) -> P {
    let l = dot(a, a).sqrt();
    if l > 1e-300 { mul(a, 1.0 / l) } else { [0.0, 0.0, 1.0] }
}

/// An edge curve; circles run counter-clockwise about `n`, starting at `x`.
#[derive(Clone, Debug)]
pub enum Curve {
    Line,
    Circle { c: P, n: P, x: P, r: f64 },
}

#[derive(Clone, Debug)]
pub struct Edge {
    pub a: usize,
    pub b: usize,
    pub curve: Curve,
}

/// A surface: origin `o`, axis `n`, reference direction `x`.
#[derive(Clone, Debug)]
pub enum Surf {
    Plane {
        o: P,
        n: P,
        x: P,
    },
    Cyl {
        o: P,
        n: P,
        x: P,
        r: f64,
    },
    /// radius `r` at `o`, growing along `n` with the half angle `a` (radians)
    Cone {
        o: P,
        n: P,
        x: P,
        r: f64,
        a: f64,
    },
    Sphere {
        o: P,
        n: P,
        x: P,
        r: f64,
    },
    Torus {
        o: P,
        n: P,
        x: P,
        big: f64,
        r: f64,
    },
}

#[derive(Clone, Debug)]
pub struct Face {
    pub surf: Surf,
    /// the outside is the natural normal side of the surface
    pub same: bool,
    /// edge loops (edge, forward), the outer one first, counter-clockwise seen from outside
    pub loops: Vec<Vec<(usize, bool)>>,
    pub mat: usize,
}

/// One body: the outer shell first, then cavities. `closed` = a real solid.
#[derive(Clone, Debug, Default)]
pub struct Solid {
    pub verts: Vec<P>,
    pub edges: Vec<Edge>,
    pub shells: Vec<Vec<Face>>,
    pub closed: bool,
    pub mat: usize,
}

/// A part with this many flat faces is no CAD part any more: say so.
const MANY_FACES: usize = 6000;

/// Parts of a model as solids: exact where the scene is known, flat faces otherwise.
pub fn solids(model: &Model) -> Vec<(String, Vec<Solid>)> {
    let mut out = Vec::new();
    let mut first = 0;
    if let Some(sc) = &model.cad {
        let mut sc = Scene::clone(sc);
        crate::style::apply(&mut sc);
        let st = sc.style;
        let mo = MeshOpts { detail: st.detail(), micro_bevel: false, flat: st.flat() };
        let unit = pipeline::scene_size(&sc);
        first = sc.parts.len();
        use rayon::prelude::*;
        out = sc
            .parts
            .par_iter()
            .enumerate()
            .map(|(i, p)| {
                // photos replace materials: then the part keeps the one its mesh got
                let own = if i < model.nodes.len() { model.source_prims(i).first().map_or(0, |p| p.mat) } else { 0 };
                (p.name.clone(), part_solids(p, model, own, unit, mo))
            })
            .collect();
    }
    for (i, n) in model.nodes.iter().enumerate().skip(first) {
        // coarser LOD copies and colliders are game data
        let lod = n.name.rsplit_once("_LOD").is_some_and(|(_, k)| k != "0" && k.parse::<u32>().is_ok());
        if lod || n.name.starts_with("UCX_") {
            continue;
        }
        let raws: Vec<(usize, Raw)> = model
            .prims(i)
            .iter()
            .map(|p| {
                let pos = p.mesh.pos.iter().map(|q| *q + n.pos).collect();
                (p.mat, Raw { pos, tri: p.mesh.idx.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect() })
            })
            .collect();
        out.push((n.name.trim_end_matches("_LOD0").to_string(), facet::solids(&raws, true)));
    }
    out.retain(|(_, s)| !s.is_empty());
    out
}

fn part_solids(part: &Part, model: &Model, own: usize, unit: f32, mo: MeshOpts) -> Vec<Solid> {
    let mat_of = |b: Option<usize>| {
        let spec = b.and_then(|i| part.bodies.get(i)).and_then(|b| b.mat.as_ref()).unwrap_or(&part.mat);
        let key = spec.key();
        model.mats.iter().position(|m| m.key == key).unwrap_or(own)
    };
    // smooth blends and `&` cuts join bodies: nothing is exact there
    let free = part.blend <= 0.0 && !mo.flat && part.bodies.iter().all(|b| b.op != Op::Int);
    let mut out = Vec::new();
    let mut rest = Vec::new();
    for (i, b) in part.bodies.iter().enumerate() {
        if b.op != Op::Add {
            continue;
        }
        match if free { exact::body(part, i, unit, model.shift, mat_of(Some(i))) } else { None } {
            Some(s) => out.extend(s),
            None => rest.push(i),
        }
    }
    if rest.is_empty() {
        return out;
    }
    let idx: Vec<usize> =
        (0..part.bodies.len()).filter(|i| part.bodies[*i].op != Op::Add || rest.contains(i)).collect();
    let mut p = part.clone();
    p.bodies = idx.iter().map(|&i| part.bodies[i].clone()).collect();
    let (groups, _) = pipeline::mesh_part_groups_with(&p, unit, mo);
    let mut soft = Vec::new();
    for (bi, mut raw, is_sdf) in groups {
        for q in raw.pos.iter_mut() {
            *q += model.shift;
        }
        let mat = mat_of(idx.get(bi).copied());
        if is_sdf {
            soft.push((mat, raw));
        } else {
            out.extend(facet::solids(&[(mat, raw)], false));
        }
    }
    if !soft.is_empty() {
        out.extend(facet::solids(&soft, true));
    }
    out
}

/// The file and a warning when a part is far too organic for CAD.
pub fn write(model: &Model) -> (Vec<u8>, Option<String>) {
    let parts = solids(model);
    let faces = |s: &[Solid]| s.iter().flat_map(|s| &s.shells).map(Vec::len).sum::<usize>();
    let worst = parts.iter().map(|(n, s)| (faces(s), n)).max_by_key(|x| x.0);
    let warn = worst.filter(|(n, _)| *n > MANY_FACES).map(|(n, name)| {
        format!("STEP part '{name}' is organic: {n} flat faces, slow in CAD | hint: glb, 3mf or stl for such parts")
    });
    (text(model, &parts).into_bytes(), warn)
}

/// Shortest text of a real (STEP wants the decimal point).
fn real(x: f64) -> String {
    let s = format!("{x:.7}");
    let s = s.trim_end_matches('0');
    if s == "-0." { "0.".into() } else { s.into() }
}

/// STEP string: quotes doubled, everything outside ASCII as \X2\ hex.
fn quote(s: &str) -> String {
    let mut o = String::from("'");
    for c in s.chars() {
        match c {
            '\'' => o += "''",
            '\\' => o += "\\\\",
            ' '..='~' => o.push(c),
            _ if (c as u32) < 32 => o.push(' '),
            _ if (c as u32) <= 0xffff => {
                let _ = write!(o, "\\X2\\{:04X}\\X0\\", c as u32);
            }
            _ => {
                let _ = write!(o, "\\X4\\{:08X}\\X0\\", c as u32);
            }
        }
    }
    o.push('\'');
    o
}

fn refs(v: &[usize]) -> String {
    let mut s = String::from("(");
    for (i, x) in v.iter().enumerate() {
        let _ = write!(s, "{}#{x}", if i > 0 { "," } else { "" });
    }
    s.push(')');
    s
}

/// Numbered entities; points and directions are shared.
struct Out {
    s: String,
    n: usize,
    seen: HashMap<String, usize>,
}

impl Out {
    fn put(&mut self, e: &str) -> usize {
        self.n += 1;
        let _ = writeln!(self.s, "#{}={e};", self.n);
        self.n
    }
    fn shared(&mut self, e: String) -> usize {
        if let Some(i) = self.seen.get(&e) {
            return *i;
        }
        let i = self.put(&e);
        self.seen.insert(e, i);
        i
    }
    fn point(&mut self, p: P) -> usize {
        self.shared(format!("CARTESIAN_POINT('',({},{},{}))", real(p[0]), real(p[1]), real(p[2])))
    }
    fn dir(&mut self, d: P) -> usize {
        // ten digits: a direction error is multiplied by the size of the part
        let r = |x: f64| {
            let s = format!("{x:.10}");
            let s = s.trim_end_matches('0');
            if s == "-0." { "0.".to_string() } else { s.to_string() }
        };
        self.shared(format!("DIRECTION('',({},{},{}))", r(d[0]), r(d[1]), r(d[2])))
    }
    fn axis(&mut self, o: P, n: P, x: P) -> usize {
        let (o, n, x) = (self.point(o), self.dir(n), self.dir(x));
        self.shared(format!("AXIS2_PLACEMENT_3D('',#{o},#{n},#{x})"))
    }
    fn surf(&mut self, s: &Surf) -> usize {
        let e = match s {
            Surf::Plane { o, n, x } => format!("PLANE('',#{})", self.axis(*o, *n, *x)),
            Surf::Cyl { o, n, x, r } => format!("CYLINDRICAL_SURFACE('',#{},{})", self.axis(*o, *n, *x), real(*r)),
            Surf::Cone { o, n, x, r, a } => {
                format!("CONICAL_SURFACE('',#{},{},{:.12})", self.axis(*o, *n, *x), real(*r), a)
            }
            Surf::Sphere { o, n, x, r } => format!("SPHERICAL_SURFACE('',#{},{})", self.axis(*o, *n, *x), real(*r)),
            Surf::Torus { o, n, x, big, r } => {
                format!("TOROIDAL_SURFACE('',#{},{},{})", self.axis(*o, *n, *x), real(*big), real(*r))
            }
        };
        self.put(&e)
    }
    /// Solid (or open surface) -> its entity and (face entity, material) of every face.
    fn solid(&mut self, s: &Solid, name: &str) -> (usize, Vec<(usize, usize)>) {
        let verts: Vec<usize> = s
            .verts
            .iter()
            .map(|p| {
                let c = self.point(*p);
                self.put(&format!("VERTEX_POINT('',#{c})"))
            })
            .collect();
        let edges: Vec<usize> = s
            .edges
            .iter()
            .map(|e| {
                let c = match &e.curve {
                    Curve::Line => {
                        let p = self.point(s.verts[e.a]);
                        let d = self.dir(norm(sub(s.verts[e.b], s.verts[e.a])));
                        let v = self.shared(format!("VECTOR('',#{d},1.)"));
                        self.put(&format!("LINE('',#{p},#{v})"))
                    }
                    Curve::Circle { c, n, x, r } => {
                        let a = self.axis(*c, *n, *x);
                        self.put(&format!("CIRCLE('',#{a},{})", real(*r)))
                    }
                };
                self.put(&format!("EDGE_CURVE('',#{},#{},#{c},.T.)", verts[e.a], verts[e.b]))
            })
            .collect();
        let tf = |b: bool| if b { ".T." } else { ".F." };
        let mut painted = Vec::new();
        let mut shells = Vec::new();
        for sh in &s.shells {
            let mut ids = Vec::new();
            for f in sh {
                let mut bounds = Vec::new();
                for (k, l) in f.loops.iter().enumerate() {
                    let oe: Vec<usize> = l
                        .iter()
                        .map(|(e, fwd)| self.put(&format!("ORIENTED_EDGE('',*,*,#{},{})", edges[*e], tf(*fwd))))
                        .collect();
                    let lp = self.put(&format!("EDGE_LOOP('',{})", refs(&oe)));
                    let kind = if k == 0 { "FACE_OUTER_BOUND" } else { "FACE_BOUND" };
                    bounds.push(self.put(&format!("{kind}('',#{lp},.T.)")));
                }
                let sf = self.surf(&f.surf);
                let id = self.put(&format!("ADVANCED_FACE('',{},#{sf},{})", refs(&bounds), tf(f.same)));
                painted.push((id, f.mat));
                ids.push(id);
            }
            let kind = if s.closed { "CLOSED_SHELL" } else { "OPEN_SHELL" };
            shells.push(self.put(&format!("{kind}('',{})", refs(&ids))));
        }
        let q = quote(name);
        let id = if !s.closed {
            self.put(&format!("SHELL_BASED_SURFACE_MODEL({q},{})", refs(&shells)))
        } else if shells.len() == 1 {
            self.put(&format!("MANIFOLD_SOLID_BREP({q},#{})", shells[0]))
        } else {
            let voids: Vec<usize> =
                shells[1..].iter().map(|v| self.put(&format!("ORIENTED_CLOSED_SHELL('',*,#{v},.T.)"))).collect();
            self.put(&format!("BREP_WITH_VOIDS({q},#{},{})", shells[0], refs(&voids)))
        };
        (id, painted)
    }
    /// Presentation style of a material.
    fn style(&mut self, m: &Material) -> usize {
        let c = super::threemf::srgb_of(m).map(|x| real((x.clamp(0.0, 1.0) as f64 * 1e4).round() / 1e4));
        let c = self.shared(format!("COLOUR_RGB({},{},{},{})", quote(&m.key), c[0], c[1], c[2]));
        let f = self.shared(format!("FILL_AREA_STYLE_COLOUR('',#{c})"));
        let f = self.shared(format!("FILL_AREA_STYLE('',(#{f}))"));
        let mut side = vec![self.shared(format!("SURFACE_STYLE_FILL_AREA(#{f})"))];
        if m.base[3] < 0.99 {
            let t = real(1.0 - m.base[3].clamp(0.0, 1.0) as f64);
            let t = self.shared(format!("SURFACE_STYLE_TRANSPARENT({t})"));
            side.push(self.shared(format!("SURFACE_STYLE_RENDERING_WITH_PROPERTIES(.NORMAL_SHADING.,#{c},(#{t}))")));
        }
        let s = self.shared(format!("SURFACE_SIDE_STYLE('',{})", refs(&side)));
        let u = self.shared(format!("SURFACE_STYLE_USAGE(.BOTH.,#{s})"));
        self.shared(format!("PRESENTATION_STYLE_ASSIGNMENT((#{u}))"))
    }
}

/// Entities every product points to.
struct Common {
    product_ctx: usize,
    def_ctx: usize,
    ctx: usize,
    axis: usize,
}

/// Product with its definition and shape representation -> (definition, representation).
fn product(o: &mut Out, c: &Common, name: &str, kind: &str, items: &[usize]) -> (usize, usize) {
    let q = quote(name);
    let p = o.put(&format!("PRODUCT({q},{q},'',(#{}))", c.product_ctx));
    o.put(&format!("PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,(#{p}))"));
    let f = o.put(&format!("PRODUCT_DEFINITION_FORMATION('','',#{p})"));
    let d = o.put(&format!("PRODUCT_DEFINITION('design','',#{f},#{})", c.def_ctx));
    let s = o.put(&format!("PRODUCT_DEFINITION_SHAPE('','',#{d})"));
    let r = o.put(&format!("{kind}({q},{},#{})", refs(items), c.ctx));
    o.put(&format!("SHAPE_DEFINITION_REPRESENTATION(#{s},#{r})"));
    (d, r)
}

fn text(model: &Model, parts: &[(String, Vec<Solid>)]) -> String {
    let mut o = Out { s: String::with_capacity(1 << 16), n: 0, seen: HashMap::new() };
    let title = quote(&model.name);
    let _ = write!(
        o.s,
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('Wisply Forge model'),'2;1');\n\
         FILE_NAME({title},'2026-01-01T00:00:00',(''),(''),'Wisply Forge','Wisply Forge','');\n\
         FILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 1 1 1 1 }}'));\nENDSEC;\nDATA;\n"
    );
    let app = o.put("APPLICATION_CONTEXT('core data for automotive mechanical design processes')");
    o.put(&format!("APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#{app})"));
    let product_ctx = o.put(&format!("PRODUCT_CONTEXT('',#{app},'mechanical')"));
    let def_ctx = o.put(&format!("PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')"));
    let mm = o.put("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))");
    let rad = o.put("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))");
    let sr = o.put("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())");
    let unc = o.put(&format!(
        "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-03),#{mm},'distance_accuracy_value','confusion accuracy')"
    ));
    let ctx = o.put(&format!(
        "(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{unc}))\
         GLOBAL_UNIT_ASSIGNED_CONTEXT((#{mm},#{rad},#{sr}))REPRESENTATION_CONTEXT('model','3D'))"
    ));
    let axis = o.axis([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let c = Common { product_ctx, def_ctx, ctx, axis };
    let mut made = Vec::new();
    let mut painted = Vec::new();
    for (name, solids) in parts {
        let mut items = vec![c.axis];
        for (k, s) in solids.iter().enumerate() {
            let label = if solids.len() == 1 { name.clone() } else { format!("{name}_{}", k + 1) };
            let (id, faces) = o.solid(s, &label);
            items.push(id);
            let st = o.style(&model.mats[s.mat]);
            painted.push(o.put(&format!("STYLED_ITEM('color',(#{st}),#{id})")));
            for (f, m) in faces.into_iter().filter(|(_, m)| *m != s.mat) {
                let st = o.style(&model.mats[m]);
                painted.push(o.put(&format!("STYLED_ITEM('color',(#{st}),#{f})")));
            }
        }
        let kind = match (solids.iter().all(|s| s.closed), solids.iter().any(|s| s.closed)) {
            (true, _) => "ADVANCED_BREP_SHAPE_REPRESENTATION",
            (_, false) => "MANIFOLD_SURFACE_SHAPE_REPRESENTATION",
            _ => "SHAPE_REPRESENTATION",
        };
        made.push((name, product(&mut o, &c, name, kind, &items)));
    }
    if made.len() > 1 {
        let (root_def, root_rep) = product(&mut o, &c, &model.name, "SHAPE_REPRESENTATION", &[c.axis]);
        for (k, (name, (def, rep))) in made.iter().enumerate() {
            let q = quote(name);
            let u = o.put(&format!("NEXT_ASSEMBLY_USAGE_OCCURRENCE('{}',{q},'',#{root_def},#{def},$)", k + 1));
            let s = o.put(&format!("PRODUCT_DEFINITION_SHAPE('Placement','',#{u})"));
            let t = o.put(&format!("ITEM_DEFINED_TRANSFORMATION('','',#{0},#{0})", c.axis));
            let r = o.put(&format!(
                "(REPRESENTATION_RELATIONSHIP('','',#{rep},#{root_rep})\
                 REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{t})SHAPE_REPRESENTATION_RELATIONSHIP())"
            ));
            o.put(&format!("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{r},#{s})"));
        }
    }
    if !painted.is_empty() {
        o.put(&format!("MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION('',{},#{ctx})", refs(&painted)));
    }
    o.s += "ENDSEC;\nEND-ISO-10303-21;\n";
    o.s
}

/// Metres (f32) -> millimetres without the binary dust of f32 (0.45 -> 450, not 449.99999).
pub fn mm(x: f32) -> f64 {
    let d: f64 = x.to_string().parse().unwrap_or(x as f64);
    (d * 1e8).round() / 1e5
}

/// Model point (m, Y-up) -> print space (mm, Z-up).
pub fn point_mm(p: crate::math::V3) -> P {
    let q = to_print(p) / 1000.0;
    [mm(q.x), mm(q.y), mm(q.z)]
}
