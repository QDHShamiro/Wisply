//! The evaluated model: parts with bodies, ready for meshing.

use crate::math::{Aabb, V3, Xf, v3};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Add,
    Sub,
    Int,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item2 {
    Poly(Vec<[f32; 2]>),
    Rect { w: f32, h: f32 },
    Circle { r: f32 },
    Rounded { w: f32, h: f32, r: f32 },
    Ngon { n: u32, r: f32 },
    Star { n: u32, r1: f32, r2: f32 },
}

/// One 2D item with placement (offset + rotation in degrees).
#[derive(Clone, Debug, PartialEq)]
pub struct Shape2Item {
    pub op: Op,
    pub item: Item2,
    pub at: [f32; 2],
    pub rot: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shape2 {
    pub items: Vec<Shape2Item>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Prim {
    Box {
        w: f32,
        h: f32,
        d: f32,
    },
    Sphere {
        r: f32,
    },
    Cyl {
        r: f32,
        h: f32,
    },
    Cone {
        r1: f32,
        r2: f32,
        h: f32,
    },
    Capsule {
        r: f32,
        h: f32,
    },
    Torus {
        big: f32,
        r: f32,
    },
    Wedge {
        w: f32,
        h: f32,
        d: f32,
    },
    Ext {
        shape: Shape2,
        h: f32,
    },
    Lathe {
        shape: Shape2,
    },
    Tube {
        r: f32,
        t: f32,
        h: f32,
    },
    Plane {
        w: f32,
        d: f32,
    },
    /// profile moved along a path (`sweep`, `cable`); the path is already smoothed
    Sweep {
        shape: Shape2,
        path: Vec<V3>,
        closed: bool,
    },
    /// a triangle mesh read from a file (`mesh "x.glb"`)
    Mesh(MeshData),
}

/// A read mesh; compared by identity (two `mesh` lines of the same file share nothing).
/// The second mesh is the same thing with less detail, for far away (see [`crate::far`]). Buildings
/// always have one, which may be the first mesh again.
#[derive(Clone, Debug)]
pub struct MeshData(pub Arc<crate::mesh::Raw>, pub Option<Arc<crate::mesh::Raw>>);

impl PartialEq for MeshData {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.0, &o.0)
    }
}

pub const PRIM_NAMES: &[&str] = &[
    "box", "sphere", "cyl", "cone", "capsule", "torus", "wedge", "ext", "lathe", "tube", "plane", "sweep", "cable",
    "text", "mesh", "gear", "rack",
];

pub fn prim_usage(name: &str) -> &'static str {
    match name {
        "box" => "box w h d, e.g. box 1 0.5 0.4",
        "sphere" => "sphere r, e.g. sphere 0.2",
        "cyl" => "cyl r h, e.g. cyl 0.05 0.4",
        "cone" => "cone r1 r2 h, e.g. cone 0.2 0 0.5",
        "capsule" => "capsule r h, e.g. capsule 0.05 0.3",
        "torus" => "torus R r, e.g. torus 0.2 0.03",
        "wedge" => "wedge w h d, e.g. wedge 0.4 0.2 0.3",
        "ext" => "ext \"2D profile\" depth, e.g. ext \"poly 0,0 0.3,0 0,0.4\" 0.05",
        "lathe" => "lathe \"profile r,y ...\", e.g. lathe \"poly 0,0 0.1,0 0.12,0.2 0,0.2\"",
        "tube" => "tube r wall h, e.g. tube 0.05 0.005 0.3",
        "plane" => "plane w d, e.g. plane 2 2",
        "sweep" => {
            "sweep \"PROFILE\" path \"x,y,z x,y,z ...\" [smooth] [closed], e.g. sweep \"circle 0.01\" path \"0,0,0 0,1,0 1,1,0\" smooth"
        }
        "cable" => "cable \"x,y,z x,y,z\" r=0.006 sag=0.15, e.g. cable \"0,2.5,0 3,2.5,0\" sag=0.2",
        "text" => "text \"WORDS\" h=cap-height depth=d [font=\"x.ttf\"], e.g. text \"PIZZA\" h=0.2 depth=0.02",
        "mesh" => "mesh \"file.glb|obj|stl|3mf\" [pick=name] [fit=size] [unit=cm], e.g. mesh \"crate.glb\" fit=0.5",
        "gear" => {
            "gear teeth module width [bore=diameter] [ring=rim] [helix=deg], e.g. gear 20 0.002 0.01 bore=0.005 (axis z)"
        }
        "rack" => "rack teeth module width [base=h], e.g. rack 12 0.002 0.01 (along x, teeth up)",
        _ => "",
    }
}

impl Prim {
    /// Local-space bounding box (before the body transform).
    pub fn local_bounds(&self) -> Aabb {
        let b = |x: f32, y: f32, z: f32| Aabb { min: v3(-x, -y, -z), max: v3(x, y, z) };
        match self {
            Prim::Box { w, h, d } | Prim::Wedge { w, h, d } => b(w / 2.0, h / 2.0, d / 2.0),
            Prim::Sphere { r } => b(*r, *r, *r),
            Prim::Cyl { r, h } | Prim::Tube { r, h, .. } => b(*r, h / 2.0, *r),
            Prim::Cone { r1, r2, h } => {
                let r = r1.max(*r2);
                b(r, h / 2.0, r)
            }
            Prim::Capsule { r, h } => b(*r, (h / 2.0).max(*r), *r),
            Prim::Torus { big, r } => b(big + r, big + r, *r),
            Prim::Plane { w, d } => b(w / 2.0, 0.0005, d / 2.0),
            Prim::Ext { shape, h } => {
                let (mn, mx) = shape.bounds();
                Aabb { min: v3(mn[0], mn[1], -h / 2.0), max: v3(mx[0], mx[1], h / 2.0) }
            }
            Prim::Lathe { shape } => {
                let (mn, mx) = shape.bounds();
                let r = mx[0].abs().max(mn[0].abs());
                Aabb { min: v3(-r, mn[1], -r), max: v3(r, mx[1], r) }
            }
            Prim::Sweep { shape, path, .. } => {
                let r = sweep_radius(shape);
                let mut a = Aabb::EMPTY;
                for p in path {
                    a = a.union(&Aabb { min: *p - V3::splat(r), max: *p + V3::splat(r) });
                }
                a
            }
            Prim::Mesh(m) => m.0.bounds(),
        }
    }
    /// Smallest feature size, used to choose SDF resolution.
    pub fn min_feature(&self) -> f32 {
        match self {
            Prim::Box { w, h, d } | Prim::Wedge { w, h, d } => w.min(*h).min(*d),
            Prim::Sphere { r } => 2.0 * r,
            Prim::Cyl { r, h } => (2.0 * r).min(*h),
            Prim::Cone { r1, r2, h } => (2.0 * r1.max(*r2)).min(*h),
            Prim::Capsule { r, .. } => 2.0 * r,
            Prim::Torus { r, .. } => 2.0 * r,
            Prim::Tube { t, h, .. } => t.min(*h),
            Prim::Plane { .. } => 0.001,
            Prim::Ext { shape, h } => {
                let (mn, mx) = shape.bounds();
                (mx[0] - mn[0]).min(mx[1] - mn[1]).min(*h)
            }
            Prim::Lathe { shape } => {
                let (mn, mx) = shape.bounds();
                (mx[0] - mn[0]).min(mx[1] - mn[1])
            }
            Prim::Sweep { shape, .. } => {
                let (mn, mx) = shape.bounds();
                (mx[0] - mn[0]).min(mx[1] - mn[1])
            }
            Prim::Mesh(m) => m.0.bounds().size().min_elem().max(0.002),
        }
    }
}

/// Largest distance of a sweep profile from its centre line.
pub fn sweep_radius(shape: &Shape2) -> f32 {
    let (mn, mx) = shape.bounds();
    mn[0].abs().max(mx[0].abs()).hypot(mn[1].abs().max(mx[1].abs()))
}

impl Shape2 {
    pub fn bounds(&self) -> ([f32; 2], [f32; 2]) {
        let mut mn = [f32::MAX; 2];
        let mut mx = [f32::MIN; 2];
        for it in &self.items {
            if it.op != Op::Add {
                continue;
            }
            for p in it.polygon(48) {
                for k in 0..2 {
                    mn[k] = mn[k].min(p[k]);
                    mx[k] = mx[k].max(p[k]);
                }
            }
        }
        if mn[0] > mx[0] {
            return ([0.0; 2], [0.0; 2]);
        }
        (mn, mx)
    }
}

impl Shape2Item {
    /// Outline as a polygon (counter-clockwise), placed.
    pub fn polygon(&self, circle_seg: usize) -> Vec<[f32; 2]> {
        let mut pts: Vec<[f32; 2]> = match &self.item {
            Item2::Poly(p) => p.clone(),
            Item2::Rect { w, h } => {
                let (x, y) = (w / 2.0, h / 2.0);
                vec![[-x, -y], [x, -y], [x, y], [-x, y]]
            }
            Item2::Circle { r } => ngon(circle_seg.max(8), *r, 0.0),
            Item2::Ngon { n, r } => ngon(*n as usize, *r, 90.0),
            Item2::Star { n, r1, r2 } => {
                let n = *n as usize;
                (0..2 * n)
                    .map(|i| {
                        let a = (90.0 + i as f32 * 180.0 / n as f32).to_radians();
                        let r = if i % 2 == 0 { *r1 } else { *r2 };
                        [r * a.cos(), r * a.sin()]
                    })
                    .collect()
            }
            Item2::Rounded { w, h, r } => {
                let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
                let (x, y) = (w / 2.0 - r, h / 2.0 - r);
                let seg = (circle_seg / 4).max(2);
                let mut v = Vec::new();
                for (cx, cy, a0) in [(x, -y, -90.0f32), (x, y, 0.0), (-x, y, 90.0), (-x, -y, 180.0)] {
                    for i in 0..=seg {
                        let a = (a0 + 90.0 * i as f32 / seg as f32).to_radians();
                        v.push([cx + r * a.cos(), cy + r * a.sin()]);
                    }
                }
                v
            }
        };
        if signed_area(&pts) < 0.0 {
            pts.reverse();
        }
        let (s, c) = self.rot.to_radians().sin_cos();
        for p in pts.iter_mut() {
            let (x, y) = (p[0], p[1]);
            *p = [x * c - y * s + self.at[0], x * s + y * c + self.at[1]];
        }
        pts
    }
}

pub fn ngon(n: usize, r: f32, start_deg: f32) -> Vec<[f32; 2]> {
    (0..n)
        .map(|i| {
            let a = (start_deg + 360.0 * i as f32 / n as f32).to_radians();
            [r * a.cos(), r * a.sin()]
        })
        .collect()
}

pub fn signed_area(p: &[[f32; 2]]) -> f32 {
    let mut a = 0.0;
    for i in 0..p.len() {
        let j = (i + 1) % p.len();
        a += p[i][0] * p[j][1] - p[j][0] * p[i][1];
    }
    a * 0.5
}

/// Material reference as written in the source.
#[derive(Clone, Debug, PartialEq)]
pub enum MatBase {
    Preset { name: String, color: Option<[f32; 3]> },
    Color([f32; 3]),
    Custom { albedo: String, normal: Option<String> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct MatSpec {
    pub base: MatBase,
    pub tint: Option<[f32; 3]>,
    /// `tint=#a>#b>#c`: from one end of the body to the other; `tint` is then the middle colour
    pub fade: Vec<[f32; 3]>,
    pub scale: f32,
    pub wear: Option<f32>,
    pub dirt: Option<f32>,
    pub age: Option<f32>,
    pub rough: Option<f32>,
    pub metal: Option<f32>,
    pub emit: Option<f32>,
    pub tex: u32,
}

impl Default for MatSpec {
    fn default() -> Self {
        MatSpec {
            base: MatBase::Preset { name: "plastic".into(), color: Some([0.62, 0.62, 0.6]) },
            tint: None,
            fade: Vec::new(),
            scale: 1.0,
            wear: None,
            dirt: None,
            age: None,
            rough: None,
            metal: None,
            emit: None,
            tex: 512,
        }
    }
}

impl MatSpec {
    /// Stable key: equal keys share one material.
    pub fn key(&self) -> String {
        let c = |c: &[f32; 3]| format!("{:02x}{:02x}{:02x}", to8(c[0]), to8(c[1]), to8(c[2]));
        let mut k = match &self.base {
            MatBase::Preset { name, color } => match color {
                Some(col) => format!("{name}_{}", c(col)),
                None => name.clone(),
            },
            MatBase::Color(col) => format!("color_{}", c(col)),
            MatBase::Custom { albedo, .. } => {
                let stem = std::path::Path::new(albedo).file_stem().and_then(|s| s.to_str()).unwrap_or("custom");
                stem.chars().map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' }).collect()
            }
        };
        if let Some(t) = &self.tint {
            k += &format!("_t{}", c(t));
        }
        if !self.fade.is_empty() {
            k += &format!("_f{}", self.fade.iter().map(&c).collect::<Vec<_>>().join("_"));
        }
        let f = |v: f32| format!("{}", (v * 100.0).round() as i32);
        if self.scale != 1.0 {
            k += &format!("_s{}", f(self.scale));
        }
        if let Some(w) = self.wear {
            k += &format!("_w{}", f(w));
        }
        if let Some(d) = self.dirt {
            k += &format!("_d{}", f(d));
        }
        if let Some(a) = self.age {
            k += &format!("_a{}", f(a));
        }
        if let Some(r) = self.rough {
            k += &format!("_r{}", f(r));
        }
        if let Some(m) = self.metal {
            k += &format!("_m{}", f(m));
        }
        if let Some(e) = self.emit {
            k += &format!("_e{}", f(e));
        }
        if self.tex != 512 {
            k += &format!("_x{}", self.tex);
        }
        if let MatBase::Custom { normal: Some(n), albedo } = &self.base {
            k += &format!("_{:08x}", crate::math::fnv64(format!("{albedo}|{n}").as_bytes()) as u32);
        }
        k
    }
}

pub fn to8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

#[derive(Clone, Debug)]
pub struct Body {
    pub op: Op,
    pub prim: Prim,
    pub copies: Vec<Xf>,
    pub round: f32,
    pub bevel: f32,
    pub seg: Option<u32>,
    /// width at the top of the body (local +Y) relative to the bottom; 1 = none
    pub taper: f32,
    /// Catmull-Clark subdivision levels (0 = none)
    pub subd: u32,
    pub mat: Option<MatSpec>,
    /// made by a `gear` or `rack` line
    pub gear: Option<crate::gear::Gear>,
    pub line: u32,
    pub file: Arc<str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    Low,
    Mid,
    High,
}

#[derive(Clone, Debug)]
pub struct Part {
    pub name: String,
    pub parent: Option<String>,
    pub pivot: Option<V3>,
    pub mat: MatSpec,
    pub blend: f32,
    pub detail: Detail,
    pub bodies: Vec<Body>,
    /// a part of a used model: meshed once on its own, then only moved here
    pub of: Option<Placed>,
    pub line: u32,
    pub file: Arc<str>,
}

/// Where the mesh of a part comes from: `part` as it is meshed in a model with the longest side
/// `unit`, moved by `at`. The bodies of the placed part say the same shape in the new place.
#[derive(Clone, Debug)]
pub struct Placed {
    pub part: Arc<Part>,
    pub unit: f32,
    pub at: Xf,
}

impl Body {
    /// Largest scale of any copy.
    pub fn scale_max(&self) -> f32 {
        self.copies.iter().map(|c| c.scale_range().1).fold(1e-6, f32::max)
    }
}

impl Part {
    /// Needs the SDF path (subtract, intersect or smooth blend)?
    pub fn is_sdf(&self) -> bool {
        self.blend > 0.0 || self.bodies.iter().any(|b| b.op != Op::Add)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Origin {
    Bottom,
    Keep,
    Center,
    At(V3),
}

#[derive(Clone, Debug)]
pub struct Scene {
    pub name: String,
    pub parts: Vec<Part>,
    pub origin: Origin,
    pub file: Arc<str>,
    /// `style ...` line (model-wide defaults)
    pub style: crate::style::Style,
    /// variant number of `--variants` (0 = a normal build)
    pub seed: u32,
    /// `photo "file.jpg" az= el=` lines: photos projected onto the model
    pub photos: Vec<crate::photo::PhotoSpec>,
    /// `human` lines: parametric people
    pub humans: Vec<crate::human::HumanSpec>,
    pub creatures: Vec<crate::creature::CreatureSpec>,
    /// `env` line: the light of the preview
    pub env: Option<crate::env::EnvSpec>,
    /// `joint` and `camera` lines
    pub motion: crate::motion::Motion,
    /// `decal` lines: pictures laid onto parts after meshing
    pub decals: Vec<crate::decal::Decal>,
    /// a building, road or terrain: tens of metres are meant, not a unit mistake
    pub world: bool,
    /// water, sky, plants, particles, shots: see [`crate::cine`]
    pub nature: crate::cine::Nature,
}
