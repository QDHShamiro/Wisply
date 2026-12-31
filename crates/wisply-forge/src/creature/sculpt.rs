//! What one species puts together: bones, the volumes of the body, small closed shells (eyes,
//! teeth, claws) and hints for the mesher and the painter. Species work in metres at their own
//! size, z forward from the hip, y up, +x on the animal's left.

use super::field::{self, Layers, Prim, Tag};
use crate::human::SkinBone;
use crate::math::{V3, v3};
use crate::mesh::Mesh;

/// What the animal's `creature` line changes about its build.
#[derive(Clone, Debug)]
pub struct Shape {
    pub neck: f32,
    pub tail: f32,
    pub leg: f32,
    pub bulk: f32,
    pub snout: f32,
    pub jaw: f32,
    pub horns: f32,
    pub crest: f32,
    pub wings: f32,
    pub mane: bool,
    /// two legs only, the wings are the arms
    pub wyvern: bool,
    pub breed: super::breeds::Breed,
}

/// Which colour a shell gets (the palette comes from the kit and the line).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    Eye,
    Pupil,
    Tooth,
    Claw,
    Horn,
    Mane,
    /// the bare rim of an eyelid on a furred face
    Rim,
    /// spikes, plates: the pattern colour
    Mark,
    /// wing membrane: darker skin
    Web,
    /// wing bones and the like: skin
    Skin,
}

pub struct Shell {
    pub what: &'static str,
    pub mesh: Mesh,
    pub paint: Paint,
    /// `None`: weighted like the skin around it
    pub bone: Option<usize>,
}

/// A skin fold ring around a joint.
#[derive(Clone, Copy, Debug)]
pub struct Fold {
    pub at: V3,
    pub axis: V3,
    pub r: f32,
}

/// A part that wants more triangles and texels.
#[derive(Clone, Copy, Debug)]
pub struct Focus {
    pub at: V3,
    pub r: f32,
    pub weight: f32,
}

#[derive(Default)]
pub struct Sculpt {
    pub l: Layers,
    pub bones: Vec<SkinBone>,
    pub shells: Vec<Shell>,
    pub folds: Vec<Fold>,
    pub focus: Vec<Focus>,
    /// stations along the back for spikes and manes: (axis point, half height, bone), tail last
    pub spine: Vec<(V3, f32, usize)>,
    /// the head's frame and bone, for horns and the mane
    pub head: Option<(Frame, usize)>,
    /// where the bare tail ends, for a tuft
    pub tail_end: Option<V3>,
    /// extra weight holders for parts that are not volumes (wings): (a, b, radius, bone)
    pub holders: Vec<(V3, V3, f32, usize)>,
}

/// One station of a trunk, neck or tail: centre, half width, half height.
#[derive(Clone, Copy)]
pub struct Ring {
    pub c: V3,
    pub w: f32,
    pub h: f32,
}

pub fn ring(y: f32, z: f32, w: f32, h: f32) -> Ring {
    Ring { c: v3(0.0, y, z), w, h }
}

impl Sculpt {
    pub fn bone(&mut self, name: &str, parent: Option<usize>, head: V3) -> usize {
        self.bones.push(SkinBone { name: name.to_string(), parent, head });
        self.bones.len() - 1
    }

    /// A round muscle or bone from `a` to `b`.
    pub fn limb(&mut self, a: V3, ra: f32, b: V3, rb: f32, k: f32, bone: usize, tag: Tag) {
        self.l.add.push(Prim::cone(a, b, ra, rb, 1.0, k, bone, tag));
    }

    /// A trunk section between two rings of their own width and height.
    pub fn span(&mut self, a: Ring, b: Ring, k: f32, bone: usize, tag: Tag) {
        let aspect = ((a.h / a.w.max(1e-4)) + (b.h / b.w.max(1e-4))) * 0.5;
        let (ra, rb) = ((a.w * a.h).sqrt(), (b.w * b.h).sqrt());
        self.l.add.push(Prim::cone(a.c, b.c, ra, rb, aspect, k, bone, tag));
    }

    /// An ellipsoid: radii (side, up, along `fwd`).
    pub fn oval(&mut self, c: V3, fwd: V3, r: V3, k: f32, bone: usize, tag: Tag) {
        self.l.add.push(Prim::oval(c, fwd, r, k, bone, tag));
    }

    /// A muscle belly lying along `a`..`b`: `thick` sideways, `deep` across.
    pub fn muscle(&mut self, a: V3, b: V3, thick: f32, deep: f32, k: f32, bone: usize, tag: Tag) {
        let d = b - a;
        self.oval((a + b) * 0.5, d, v3(thick, deep, d.len() * 0.55), k, bone, tag);
    }

    /// A furrow between two muscle bellies: the surface seen from `side` under each of the points
    /// `path` is sunk by `depth`.
    pub fn groove(&mut self, path: &[V3], side: V3, r: f32, depth: f32, bone: usize, tag: Tag) {
        let side = side.norm();
        let at: Vec<Option<V3>> = path.iter().map(|p| self.hit(*p, side, 40.0 * r)).collect();
        for w in at.windows(2) {
            if let [Some(a), Some(b)] = w {
                let lift = side * (r - depth);
                self.cut(Prim::cone(*a + lift, *b + lift, r, r, 1.0, 1.2 * depth, bone, tag));
            }
        }
    }

    pub fn cut(&mut self, p: Prim) {
        self.l.cut.push(p);
    }

    pub fn late(&mut self, p: Prim) {
        self.l.late.push(p);
    }

    pub fn shell(&mut self, what: &'static str, mesh: Mesh, paint: Paint, bone: Option<usize>) {
        if !mesh.idx.is_empty() {
            self.shells.push(Shell { what, mesh, paint, bone });
        }
    }

    /// Where the ray from `from` (inside the body) along `dir` leaves it.
    pub fn hit(&self, from: V3, dir: V3, max: f32) -> Option<V3> {
        field::march(|p| field::rough_dist(&self.l, p), from, dir, max)
    }

    pub fn fold(&mut self, at: V3, axis: V3, r: f32) {
        self.folds.push(Fold { at, axis: axis.norm(), r });
    }

    pub fn focus(&mut self, at: V3, r: f32, weight: f32) {
        self.focus.push(Focus { at, r, weight });
    }
}

/// The head's own coordinates: `u` from the back of the skull to the nose, `v` up, `w` to the
/// left, all as shares of the head length.
#[derive(Clone, Copy)]
pub struct Frame {
    pub o: V3,
    pub f: V3,
    pub u: V3,
    pub len: f32,
    /// stretches everything in front of the eyes (`snout=`)
    pub snout: f32,
    /// deepens the skull and jaw
    pub tall: f32,
    /// widens the skull, at the back and at the nose: a hunter's skull flares behind the eyes
    pub broad: [f32; 2],
}

impl Frame {
    /// A head at `o`, nose pointing forward and `down` degrees below the horizon.
    pub fn new(o: V3, down: f32, len: f32, snout: f32) -> Frame {
        let (s, c) = down.to_radians().sin_cos();
        Frame { o, f: v3(0.0, -s, c), u: v3(0.0, c, s), len, snout, tall: 1.0, broad: [1.0; 2] }
    }

    /// Width factor `u` of the way from the back of the skull to the nose.
    pub fn broad_at(&self, u: f32) -> f32 {
        self.broad[1] + (self.broad[0] - self.broad[1]) * ((0.85 - u) / 0.6).clamp(0.0, 1.0)
    }

    pub fn p(&self, u: f32, v: f32, w: f32) -> V3 {
        let (w, v) = (w * self.broad_at(u), v * self.tall);
        let u = if u > 0.35 { 0.35 + (u - 0.35) * self.snout } else { u };
        self.o + self.f * (u * self.len) + self.u * (v * self.len) + v3(w * self.len, 0.0, 0.0)
    }

    pub fn d(&self, x: f32) -> f32 {
        x * self.len
    }
}
