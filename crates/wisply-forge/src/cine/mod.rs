//! Films: water, sky, plants, fur, particles, several shots and the film renderer behind them.
//! A scene that uses none of it is built and filmed exactly as before.

pub mod fur;
pub mod gait;
pub mod geo;
pub mod indoor;
pub mod motion;
pub mod particles;
pub mod post;
pub mod raster;
pub mod render;
pub mod run;
pub mod sky;
pub mod studio;
pub mod water;

use crate::env::EnvSpec;
use crate::math::V3;
use std::path::PathBuf;

/// Changes when the film renderer draws differently, so old frames are made again.
pub const VERSION: u32 = 4;

/// Everything the film statements of a scene say, in authored coordinates (metres).
#[derive(Clone, Debug, Default)]
pub struct Nature {
    pub water: Vec<Water>,
    pub falls: Vec<Fall>,
    pub fog: Option<Fog>,
    pub clouds: Option<Clouds>,
    /// strength of the light rays, 0 = none
    pub rays: f32,
    pub emit: Vec<Emitter>,
    pub shots: Vec<Shot>,
    pub lens: Vec<Lens>,
    pub travel: Vec<Travel>,
    pub rides: Vec<Ride>,
    pub furs: Vec<Fur>,
    /// parts that bend in the wind: name and metres at the top
    pub sway: Vec<(String, f32)>,
    /// plants so far, and the ones meshed once for all their places (only while reading)
    pub plants: usize,
    pub protos: Vec<(String, std::sync::Arc<crate::scene::Part>)>,
    /// buildings or streets: the still pictures show a sky behind them (not a film statement)
    pub sky: bool,
    /// buildings with rooms: their lamps and windows light them (not a film statement)
    pub houses: Vec<indoor::House>,
    /// the `env` line and the folder of the scene
    pub env: Option<EnvSpec>,
    pub dir: PathBuf,
}

/// What a scene brings to the model besides meshes: the film statements and its sky.
pub fn of_scene(scene: &crate::scene::Scene) -> Option<std::sync::Arc<Nature>> {
    if scene.nature.is_empty() && scene.env.is_none() && !scene.world {
        return None;
    }
    let mut n = scene.nature.clone();
    n.sky = scene.world;
    n.protos.clear();
    n.env = scene.env.clone();
    n.dir = std::path::Path::new(&*scene.file).parent().map(std::path::Path::to_path_buf).unwrap_or_default();
    Some(std::sync::Arc::new(n))
}

impl Nature {
    /// Film frames of this model are made by the film renderer: it has film statements, or a
    /// sky or studio of its own that the plain pictures do not light it with.
    pub fn filmed(&self) -> bool {
        self.env.is_some() || !self.is_empty()
    }
    pub fn is_empty(&self) -> bool {
        let n = self;
        n.water.is_empty()
            && n.falls.is_empty()
            && n.fog.is_none()
            && n.clouds.is_none()
            && n.rays == 0.0
            && n.emit.is_empty()
            && n.shots.is_empty()
            && n.lens.is_empty()
            && n.travel.is_empty()
            && n.rides.is_empty()
            && n.furs.is_empty()
            && n.sway.is_empty()
    }
    /// What shows only in films (for the warning of an export).
    pub fn film_only(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        let mut add = |on: bool, what| {
            if on {
                v.push(what)
            }
        };
        add(!self.water.is_empty() || !self.falls.is_empty(), "moving water");
        add(self.fog.is_some(), "fog");
        add(self.clouds.is_some(), "clouds");
        add(self.rays > 0.0, "rays");
        add(!self.emit.is_empty(), "particles");
        add(!self.sway.is_empty(), "wind");
        add(!self.furs.is_empty(), "fur and feathers");
        add(!self.travel.is_empty(), "travel");
        add(!self.shots.is_empty(), "shots");
        v
    }
}

/// A pool or a river surface.
#[derive(Clone, Debug)]
pub struct Water {
    pub node: String,
    pub center: V3,
    /// pool: size in x and z
    pub size: [f32; 2],
    /// river: the way it flows (empty for a pool)
    pub path: Vec<V3>,
    pub width: f32,
    /// height of the waves and their length, metres
    pub wave: f32,
    pub len: f32,
    /// direction the waves run, degrees from +Z
    pub wind: f32,
    pub color: [f32; 3],
    pub deep: [f32; 3],
    /// width of the foam at edges in metres of depth
    pub foam: f32,
    /// seconds of one loop (0 = the film's)
    pub secs: f32,
    /// river: metres per second
    pub flow: f32,
    pub seed: u32,
}

/// A falling sheet: from a lip `h` above `foot`, turned by `rot` around the up axis.
#[derive(Clone, Debug)]
pub struct Fall {
    pub node: String,
    pub foot: V3,
    pub w: f32,
    pub h: f32,
    pub rot: f32,
    /// how far in front of the lip it lands
    pub throw: f32,
    pub spray: f32,
    pub seed: u32,
}

impl Fall {
    /// Point of the sheet: `s` across (-0.5..0.5), `d` from the lip (0) to the foot (1).
    pub fn point(&self, s: f32, d: f32) -> V3 {
        let (sn, cs) = self.rot.to_radians().sin_cos();
        // slightly narrower at the lip, thrown forward like a parabola
        let x = s * self.w * (0.92 + 0.16 * d);
        let z = -self.throw * (1.0 - d.sqrt().min(1.0));
        let y = self.h * (1.0 - d * d);
        self.foot + crate::math::v3(x * cs + z * sn, y, -x * sn + z * cs)
    }
    /// The way the sheet faces.
    pub fn front(&self) -> V3 {
        let (sn, cs) = self.rot.to_radians().sin_cos();
        crate::math::v3(sn, 0.0, cs)
    }
}

#[derive(Clone, Debug)]
pub struct Fog {
    /// share of light lost per metre at the base height
    pub density: f32,
    /// metres over which the fog thins to a third
    pub height: f32,
    pub base: f32,
    pub color: Option<[f32; 3]>,
}

#[derive(Clone, Debug)]
pub struct Clouds {
    /// 0..1 share of the sky
    pub cover: f32,
    /// height of the underside and thickness, metres
    pub at: f32,
    pub thick: f32,
    /// size of one cloud, metres
    pub size: f32,
    pub seed: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmitKind {
    Smoke,
    Fire,
    Sparks,
    Dust,
    Snow,
    Rain,
    Leaves,
    /// the white mist at the foot of a waterfall
    Spray,
}

#[derive(Clone, Debug)]
pub struct Emitter {
    pub kind: EmitKind,
    pub at: V3,
    /// radius of the source (snow, rain, dust: of the box)
    pub r: f32,
    /// how many are in the air at once
    pub n: usize,
    /// how high they rise or from how high they fall
    pub h: f32,
    pub size: f32,
    pub seed: u32,
}

#[derive(Clone, Debug)]
pub struct Shot {
    pub name: String,
    pub secs: f32,
    /// seconds to come out of black at the start and to go to black at the end
    pub fade: f32,
    pub out: f32,
    /// first `camera` line of this shot, once as a place and once as a move
    pub cam_from: usize,
    pub move_from: usize,
    /// no `secs=` on the line: it lasts as long as its camera moves
    pub open: bool,
}

#[derive(Clone, Debug)]
pub struct Lens {
    /// shot it belongs to (0 without shots)
    pub shot: usize,
    /// sharp place, or `dist` metres in front of the camera
    pub at: Option<V3>,
    pub dist: f32,
    pub blur: f32,
}

/// Moves a figure or part along a way.
#[derive(Clone, Debug)]
pub struct Travel {
    pub name: String,
    pub path: Vec<V3>,
    pub secs: Option<f32>,
    pub looped: bool,
    /// wing beats per second, 0 = still wings
    pub flap: f32,
}

#[derive(Clone, Debug)]
pub struct Ride {
    pub rider: String,
    pub mount: String,
    pub line: u32,
}

#[derive(Clone, Debug)]
pub struct Fur {
    pub target: String,
    /// strand length in metres
    pub len: f32,
    /// number of strands, `None`: from the area and the length
    pub n: Option<u32>,
    /// 0 stands up, 1 lies flat
    pub droop: f32,
    pub feathers: bool,
    pub seed: u32,
    pub line: u32,
}
