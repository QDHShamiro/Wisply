//! The compositor: turns a project and a time into a frame on the GPU.

use std::collections::BTreeSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use anyhow::Result;
use motion_core::{Blend, Camera, Clip, ClipKind, Fit, Plane, Project, Track, TrackKind, View, parse_color};
use motion_media::HtmlRenderer;
use motion_media::html::{BrowserLost, PainterLost, Ways};
use motion_plugins::{PluginKind, Registry};

use crate::beat::BeatGrid;
use crate::gpu::{Arena, Download, Gpu, R8, RGBA, TexPool};
use crate::lru::Lru;
use crate::media::MediaCache;
use crate::pipes::{ACC, Pipes, Res, bind_group, clear, pass, pass_in};
use crate::shape;
use crate::shutter::{self, Place, fade};
use crate::space;
use crate::text::{Fonts, glyph_looks, hash_looks, rasterize};

/// Text images kept on the GPU, by count and bytes. The ones shown longest
/// ago go first, so still titles stay while moving letters (a wave cycles
/// through 96 looks) come and go.
const TEXT_CACHE: (usize, u64) = (256, 256 << 20);

/// Minecraft scenes kept ready.
const STAGES: usize = 3;

#[derive(Debug, Clone)]
pub struct RenderOptions {
    /// Canvas scale: 1 = full size, 0.5 = half size preview.
    pub scale: f64,
    /// Use the small copies when they exist (preview only).
    pub proxies: bool,
    /// Start decoders for clips that begin within this many seconds.
    pub lookahead: f64,
}

impl Default for RenderOptions {
    fn default() -> Self {
        RenderOptions { scale: 1.0, proxies: false, lookahead: 1.0 }
    }
}

/// Where a clip showed in the last picture, for clicks on it.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub id: String,
    /// Its corners in picture pixels: top left, top right, bottom right,
    /// bottom left.
    pub quad: [[f64; 2]; 4],
}

/// The point `p` (0..1 across and down) of a picture shown in `quad`.
fn inside(quad: &[[f64; 2]; 4], p: [f64; 2]) -> [f64; 2] {
    let mix = |a: f64, b: f64, k: f64| a + (b - a) * k;
    [0, 1].map(|i| {
        let top = mix(quad[0][i], quad[1][i], p[0]);
        mix(top, mix(quad[3][i], quad[2][i], p[0]), p[1])
    })
}

struct Layer {
    tex: wgpu::Texture,
    /// Size on the canvas before the clip's own scale, in canvas pixels.
    size: (f64, f64),
}

/// A video that is drawn from its first frame to its last.
#[derive(Clone, Copy)]
struct Video {
    from: f64,
    fps: f64,
}

impl Video {
    /// Time of the first frame that shows `c`; a transition shows it before
    /// it starts.
    fn first_frame(&self, c: &Clip) -> f64 {
        let early = c.transition.as_ref().map_or(0.0, |t| t.duration / 2.0);
        let frames = (c.start - early.max(0.0) - self.from) * self.fps;
        self.from + (frames - 1e-6).ceil().max(0.0) / self.fps
    }
}

pub struct Renderer {
    pub gpu: Gpu,
    pipes: Pipes,
    pool: TexPool,
    arena: Arena,
    media: MediaCache,
    fonts: Fonts,
    texts: Lru<(wgpu::Texture, f64)>,
    /// Buffers of finished downloads, to use again.
    pub(crate) downloads: Vec<wgpu::Buffer>,
    /// Minecraft scenes ready to draw: clip, what they are made of.
    stages: Vec<(String, u64, motion_blocks::View)>,
    infos: std::collections::HashMap<PathBuf, motion_media::MediaInfo>,
    pub registry: Registry,
    pub base: PathBuf,
    pub opts: RenderOptions,
    /// Problems found while rendering (missing plugin, unreadable file...).
    pub warnings: BTreeSet<String>,
    /// The clips in the last picture, in drawing order; a scene comes before
    /// the clips inside it.
    pub hits: Vec<Hit>,
    canvas: (u32, u32),
    /// Project size and frame rate (HTML pages are laid out at this size).
    layout: (u32, u32, f64),
    /// Motion blur of the project being drawn: on, shutter seconds, max samples.
    blur: (bool, f64, u32),
    /// Beat markers of the project being drawn, for `fw.beat` and `fw.bar`.
    beats: BeatGrid,
    /// The camera of the video or scene being drawn and the time it is at.
    camera: (Camera, f64),
    /// The video these frames are for, when they are for one.
    video: Option<Video>,
}

fn even(v: f64) -> u32 {
    ((v.round() as u32).max(2) + 1) & !1
}

/// Size of the frames of `p` at `scale`.
pub fn canvas_size(p: &Project, scale: f64) -> (u32, u32) {
    (even(p.settings.width as f64 * scale), even(p.settings.height as f64 * scale))
}

fn seed(id: &str) -> f32 {
    let mut h = DefaultHasher::new();
    id.hash(&mut h);
    (h.finish() % 10_000) as f32 / 100.0
}

/// The `fw` uniform every plugin gets at timeline time `t`: size, clip
/// time, progress, length, seed and the beat and bar phase.
fn fw_uniform(sz: wgpu::Extent3d, c: &Clip, t: f64, beats: &BeatGrid) -> [f32; 8] {
    let local = t - c.start;
    let prog = if c.duration > 0.0 { (local / c.duration) as f32 } else { 0.0 };
    [sz.width as f32, sz.height as f32, local as f32, prog, c.duration as f32, seed(&c.id), beats.beat(t), beats.bar(t)]
}

/// Uniform of the composite and blend shaders: target size, layer size,
/// centre, rotation, opacity and crop.
fn comp_uniform(
    ts: wgpu::Extent3d,
    size: [f64; 2],
    center: [f64; 2],
    rot: f64,
    opacity: f64,
    crop: [f64; 4],
) -> [f32; 12] {
    [
        ts.width as f32,
        ts.height as f32,
        size[0] as f32,
        size[1] as f32,
        center[0] as f32,
        center[1] as f32,
        rot as f32,
        opacity.clamp(0.0, 1.0) as f32,
        crop[0] as f32,
        crop[1] as f32,
        crop[2] as f32,
        crop[3] as f32,
    ]
}

fn premul(c: [f32; 4]) -> [f64; 4] {
    let a = c[3] as f64;
    [c[0] as f64 * a, c[1] as f64 * a, c[2] as f64 * a, a]
}

/// Size of a picture on the canvas before its own scale.
pub fn fit_size(fit: Fit, (nw, nh): (f64, f64), (cw, ch): (f64, f64), s: f64) -> (f64, f64) {
    match fit {
        Fit::Contain => {
            let k = (cw / nw).min(ch / nh);
            (nw * k, nh * k)
        }
        Fit::Cover => {
            let k = (cw / nw).max(ch / nh);
            (nw * k, nh * k)
        }
        Fit::Stretch => (cw, ch),
        Fit::None => (nw * s, nh * s),
    }
}

impl Renderer {
    /// `base` is the project folder (for relative paths and `plugins/`).
    pub fn new(base: &Path, opts: RenderOptions) -> Result<Renderer> {
        Renderer::with_pages(base, opts, HtmlRenderer::default())
    }

    /// Like [`Renderer::new`], with a page renderer that may be warm already.
    pub fn with_pages(base: &Path, opts: RenderOptions, pages: HtmlRenderer) -> Result<Renderer> {
        let gpu = Gpu::new()?;
        let pipes = Pipes::new(&gpu);
        Ok(Renderer {
            gpu,
            pipes,
            pool: TexPool::default(),
            arena: Arena::default(),
            media: MediaCache::new(pages),
            fonts: Fonts::default(),
            texts: Lru::new(TEXT_CACHE.0, TEXT_CACHE.1),
            downloads: Vec::new(),
            stages: Vec::new(),
            infos: Default::default(),
            registry: Registry::load(&[base.join("plugins")]),
            base: base.to_path_buf(),
            opts,
            warnings: BTreeSet::new(),
            hits: Vec::new(),
            canvas: (2, 2),
            layout: (2, 2, 30.0),
            blur: (false, 0.0, 0),
            beats: BeatGrid::default(),
            camera: (Camera::default(), 0.0),
            video: None,
        })
    }

    /// Begins a video in the project folder `base`: from here on, frames are
    /// drawn in order from timeline time `from`. `ways` holds how its pages
    /// have to be drawn, as far as that is settled. The GPU and the browser
    /// stay ready from the video before.
    pub fn begin(&mut self, base: &Path, opts: RenderOptions, from: f64, fps: f64, ways: Ways) {
        self.media.begin(ways);
        self.infos.clear();
        self.fonts = Fonts::default();
        self.texts = Lru::new(TEXT_CACHE.0, TEXT_CACHE.1);
        self.registry = Registry::load(&[base.join("plugins")]);
        self.base = base.to_path_buf();
        self.opts = opts;
        self.warnings.clear();
        self.video = Some(Video { from, fps });
    }

    /// The renderer of the HTML pages.
    pub fn pages(&mut self) -> &mut HtmlRenderer {
        self.media.pages()
    }

    /// Reads all media files again from here on.
    pub fn forget_media(&mut self) {
        self.media.forget();
    }

    /// Re-reads all plugin folders (hot reload).
    pub fn reload_plugins(&mut self) {
        self.registry = Registry::load(&[self.base.join("plugins")]);
    }

    pub fn canvas_size(&self, p: &Project) -> (u32, u32) {
        canvas_size(p, self.opts.scale)
    }

    pub fn decoders(&self) -> usize {
        self.media.decoders()
    }

    /// Renders the frame at `t` and returns the canvas texture (RGBA).
    pub fn render(&mut self, p: &Project, t: f64) -> Result<wgpu::Texture> {
        let mut enc = self.gpu.device.create_command_encoder(&Default::default());
        let canvas = self.render_into(&mut enc, p, t)?;
        self.submit(enc);
        Ok(canvas)
    }

    fn submit(&mut self, enc: wgpu::CommandEncoder) {
        self.arena.flush(&self.gpu);
        self.gpu.queue.submit([enc.finish()]);
        self.pool.end_frame();
        self.media.end_frame();
    }

    fn render_into(&mut self, enc: &mut wgpu::CommandEncoder, p: &Project, t: f64) -> Result<wgpu::Texture> {
        self.media.begin_frame();
        self.hits.clear();
        self.canvas = self.canvas_size(p);
        self.layout = (p.settings.width.max(2), p.settings.height.max(2), p.settings.fps);
        let mb = &p.settings.motion_blur;
        let open = motion_core::MotionBlur { on: true, ..mb.clone() };
        self.blur = (mb.on, open.shutter(p.settings.fps), mb.samples);
        self.beats = BeatGrid::new(&p.markers);
        let (w, h) = self.canvas;
        if w > self.gpu.max_texture || h * 3 / 2 > self.gpu.max_texture {
            anyhow::bail!("canvas {w}x{h} is larger than this GPU allows ({})", self.gpu.max_texture);
        }
        let canvas = self.pool.take(&self.gpu, w, h, RGBA);
        let bg = parse_color(&p.settings.background).unwrap_or([0.0, 0.0, 0.0, 1.0]);
        clear(enc, &canvas, premul(bg));
        self.camera = (p.camera.clone().unwrap_or_default(), t);
        self.draw_tracks(enc, &p.tracks, t, t, &canvas)?;
        Ok(canvas)
    }

    fn draw_tracks(
        &mut self,
        enc: &mut wgpu::CommandEncoder,
        tracks: &[Track],
        t: f64,
        on: f64,
        canvas: &wgpu::Texture,
    ) -> Result<()> {
        for track in self.by_depth(tracks, t, on) {
            self.draw_track(enc, track, t, on, canvas)?;
            if self.opts.lookahead > 0.0 {
                self.prefetch(track, t);
            }
        }
        Ok(())
    }

    /// The picture tracks in drawing order: neighbours that stand in space
    /// are sorted by depth, a flat layer between them keeps its place.
    fn by_depth<'a>(&self, tracks: &'a [Track], t: f64, on: f64) -> Vec<&'a Track> {
        let shown = tracks.iter().filter(|k| k.kind == TrackKind::Video && !k.hidden);
        if !motion_core::space::has_3d(tracks) {
            return shown.collect();
        }
        let view = self.view(0.0);
        let (mut out, mut planes, mut waiting) = (Vec::new(), Vec::new(), Vec::new());
        for track in shown {
            let cutting = track
                .clips
                .iter()
                .any(|c| c.transition.as_ref().is_some_and(|x| (t - c.start).abs() <= x.duration / 2.0));
            let now = track.clips.iter().find(|c| c.contains(on));
            match now {
                Some(c) if c.is_3d() && !cutting => {
                    let local = t - c.start;
                    let place = shutter::place(c, local, (2.0, 2.0), self.canvas, self.opts.scale);
                    planes.push(space::plane(c, &place, local, self.canvas, self.opts.scale));
                    waiting.push(track);
                }
                None if !cutting => out.push(track),
                _ => {
                    out.extend(space::order(&planes, &view).into_iter().map(|i| waiting[i]));
                    planes.clear();
                    waiting.clear();
                    out.push(track);
                }
            }
        }
        out.extend(space::order(&planes, &view).into_iter().map(|i| waiting[i]));
        out
    }

    /// The camera `dt` seconds from the time being drawn.
    fn view(&self, dt: f64) -> View {
        let (cam, t) = &self.camera;
        cam.view(t + dt, f64::from(self.canvas.1), self.opts.scale)
    }

    /// How much larger than its own size a layer can show, so it is drawn
    /// sharp enough: its scale and how close the camera comes.
    fn grow(&self, c: &Clip) -> f64 {
        let mut k = c.transform.scale.max_value();
        if c.is_3d() {
            let cam = &self.camera.0;
            let focal = f64::from(self.canvas.1)
                / 2.0
                / (cam.lens.at(self.camera.1).clamp(1.0, 150.0) / 2.0).to_radians().tan();
            let far = focal / cam.zoom.max_value().max(0.01) - c.transform.z.max_value() * self.opts.scale;
            k *= (focal / far.max(1.0)).clamp(1.0, 4.0);
        }
        k.clamp(1.0, 4.0)
    }

    fn prefetch(&mut self, track: &Track, t: f64) {
        let ahead = self.opts.lookahead;
        for c in &track.clips {
            if c.start > t && c.start <= t + ahead && c.kind() == ClipKind::Media {
                let Some((path, info, size)) = self.media_plan(c) else {
                    continue;
                };
                if !info.still {
                    let src = c.source_time(c.start);
                    self.media.prefetch(&self.gpu, &c.id, &path, size.0, size.1, info.fps, info.duration, src);
                }
            }
        }
    }

    /// Draws the clips of `track` that show at `on` as they look at `t`. The
    /// two differ only while a scene is held past its end by a transition.
    fn draw_track(
        &mut self,
        enc: &mut wgpu::CommandEncoder,
        track: &Track,
        t: f64,
        on: f64,
        canvas: &wgpu::Texture,
    ) -> Result<()> {
        for b in &track.clips {
            let Some(tr) = &b.transition else { continue };
            let d = tr.duration;
            let w0 = b.start - d / 2.0;
            if d <= 0.0 || t < w0 || t >= w0 + d {
                continue;
            }
            let Some(plugin) =
                self.registry.get(&tr.plugin).filter(|p| p.manifest.kind == PluginKind::Transition).cloned()
            else {
                self.warnings.insert(format!("clip {}: unknown transition '{}'", b.id, tr.plugin));
                continue;
            };
            let a = track
                .clips
                .iter()
                .filter(|c| !std::ptr::eq(*c, b) && c.end() <= b.start + 0.05 && c.end() >= b.start - 0.05)
                .max_by(|x, y| x.end().total_cmp(&y.end()));
            let (w, h) = self.canvas;
            let ta = self.pool.take(&self.gpu, w, h, RGBA);
            let tb = self.pool.take(&self.gpu, w, h, RGBA);
            clear(enc, &ta, [0.0; 4]);
            clear(enc, &tb, [0.0; 4]);
            if let Some(a) = a {
                self.draw_clip(enc, a, t, &ta)?;
            }
            self.draw_clip(enc, b, t, &tb)?;
            let out = self.pool.take(&self.gpu, w, h, RGBA);
            let prog = ((t - w0) / d) as f32;
            let fw = [
                w as f32,
                h as f32,
                (t - w0) as f32,
                prog,
                d as f32,
                seed(&b.id),
                self.beats.beat(t),
                self.beats.bar(t),
            ];
            let params = plugin.param_values(&|id| tr.params.get(id).copied());
            self.run_plugin(enc, &plugin, &ta, &tb, &out, fw, params)?;
            self.composite(
                enc,
                &out,
                canvas,
                [w as f64, h as f64],
                [w as f64 / 2.0, h as f64 / 2.0],
                0.0,
                1.0,
                [0.0; 4],
                Some(Blend::Normal),
            );
            return Ok(());
        }
        for c in &track.clips {
            if c.contains(on) {
                self.draw_clip(enc, c, t, canvas)?;
            }
        }
        Ok(())
    }

    fn draw_clip(&mut self, enc: &mut wgpu::CommandEncoder, c: &Clip, t: f64, target: &wgpu::Texture) -> Result<()> {
        let local = t - c.start;
        let pose = c.animate.pose(local, c.duration);
        let opacity = c.transform.opacity.at(local) * fade(c, local) * pose.opacity;
        if opacity <= 0.0 {
            return Ok(());
        }
        let (w, h) = self.canvas;
        let first = self.hits.len();
        // An adjustment layer works on a copy of everything below it, so
        // its transform and shake move that picture like a camera.
        let (layer, blend) = if c.kind() == ClipKind::Adjust {
            let snap = self.pool.take(&self.gpu, w, h, RGBA);
            enc.copy_texture_to_texture(target.as_image_copy(), snap.as_image_copy(), target.size());
            let size = (w as f64, h as f64);
            (Layer { tex: snap, size }, Blend::Normal)
        } else {
            let Some(layer) = self.clip_layer(enc, c, t)? else {
                return Ok(());
            };
            (layer, c.blend)
        };
        let mut layer = self.effects(enc, c, t, layer)?;
        let s = self.opts.scale;
        if pose.blur > 0.5 {
            layer = self.motion_blur(enc, c, t, layer, pose.blur * s)?;
        }
        let (size, canvas) = (layer.size, self.canvas);
        let at = move |x: f64| shutter::place(c, x, size, canvas, s);
        self.hit(c, first, &at(local), local);
        if c.is_3d() {
            return self.draw_in_space(enc, c, t, layer, blend, target);
        }
        let times = self.shutter_times(c, local, at, Place::travel);
        if times.len() < 2 {
            let p = at(local);
            self.composite(enc, &layer.tex, target, p.size, p.center, p.rot, p.opacity, p.crop, Some(blend));
            return Ok(());
        }
        // Motion blur: add the layer at every sample time into a float
        // canvas, then lay the average down with the clip's blend mode.
        let acc = self.pool.take(&self.gpu, w, h, ACC);
        clear(enc, &acc, [0.0; 4]);
        let weight = 1.0 / times.len() as f64;
        for x in times {
            let p = at(x);
            self.accumulate(enc, &layer.tex, &acc, &p, p.opacity * weight);
        }
        let full = [w as f64, h as f64];
        self.composite(enc, &acc, target, full, [full[0] / 2.0, full[1] / 2.0], 0.0, 1.0, [0.0; 4], Some(blend));
        Ok(())
    }

    /// Notes where `c` shows; what was noted since `first` is inside it.
    fn hit(&mut self, c: &Clip, first: usize, p: &Place, local: f64) {
        if c.kind() == ClipKind::Adjust {
            return;
        }
        let whole = if c.is_3d() {
            let plane = space::plane(c, p, local, self.canvas, self.opts.scale);
            space::corners(&plane, &self.view(0.0), self.canvas).map(|q| [q[0], q[1], q[2], q[3]])
        } else {
            Some(p.corners())
        };
        let Some(whole) = whole else {
            self.hits.truncate(first);
            return;
        };
        let (w, h) = (f64::from(self.canvas.0), f64::from(self.canvas.1));
        for hit in &mut self.hits[first..] {
            hit.quad = hit.quad.map(|[x, y]| inside(&whole, [x / w, y / h]));
        }
        let [l, t, r, b] = p.crop;
        let (r, b) = (1.0 - r, 1.0 - b);
        let quad = [[l, t], [r, t], [r, b], [l, b]].map(|q| inside(&whole, q));
        self.hits.insert(first, Hit { id: c.id.clone(), quad });
    }

    /// Local times to draw `c` at for motion blur: just `local` when blur
    /// is off or the clip barely moves during the shutter.
    fn shutter_times<P>(
        &self,
        c: &Clip,
        local: f64,
        at: impl Fn(f64) -> P,
        travel: impl Fn(&P, &P) -> f64,
    ) -> Vec<f64> {
        let (on, shutter, max) = self.blur;
        if !c.motion_blur.unwrap_or(on) || shutter <= 0.0 {
            return vec![local];
        }
        let edge = |d: f64| at((local + d).clamp(0.0, c.duration.max(0.0)));
        let (a, m, b) = (edge(-shutter / 2.0), at(local), edge(shutter / 2.0));
        let travel = travel(&a, &b).max(2.0 * travel(&a, &m).max(travel(&m, &b)));
        match shutter::samples(travel, max) {
            n if n < 2 => vec![local],
            n => shutter::times(local, shutter, n, c.duration),
        }
    }

    /// Draws a layer that stands in space, as the camera sees it.
    fn draw_in_space(
        &mut self,
        enc: &mut wgpu::CommandEncoder,
        c: &Clip,
        t: f64,
        layer: Layer,
        blend: Blend,
        target: &wgpu::Texture,
    ) -> Result<()> {
        let (canvas, s, local) = (self.canvas, self.opts.scale, t - c.start);
        let full = (f64::from(canvas.0), f64::from(canvas.1));
        let stand = |r: &Renderer, x: f64| {
            let p = shutter::place(c, x, layer.size, canvas, s);
            (space::plane(c, &p, x, canvas, s), r.view(x - local), p)
        };
        let corners = |x: f64| {
            let (plane, view, _) = stand(self, x);
            space::corners(&plane, &view, canvas)
        };
        let times = self.shutter_times(c, local, corners, space::travel);
        let (plane, view, _) = stand(self, local);
        let depth = view.shows(plane.mid).map_or(1.0, |(_, d)| d);
        let blur = (view.blur * (depth - view.sharp).abs() / depth).min(80.0);
        if times.len() < 2 && blur <= 0.5 && blend == Blend::Normal {
            let at = stand(self, local);
            self.space_pass(enc, c, &layer.tex, target, at, 1.0);
            return Ok(());
        }
        let format = if times.len() < 2 { RGBA } else { ACC };
        let tex = self.pool.take(&self.gpu, canvas.0, canvas.1, format);
        clear(enc, &tex, [0.0; 4]);
        let weight = 1.0 / times.len() as f64;
        for x in times {
            let at = stand(self, x);
            self.space_pass(enc, c, &layer.tex, &tex, at, weight);
        }
        let mut done = Layer { tex, size: full };
        if blur > 0.5 {
            done = self.motion_blur(enc, c, t, done, blur)?;
        }
        let mid = [full.0 / 2.0, full.1 / 2.0];
        self.composite(enc, &done.tex, target, [full.0, full.1], mid, 0.0, 1.0, [0.0; 4], Some(blend));
        Ok(())
    }

    fn space_pass(
        &mut self,
        enc: &mut wgpu::CommandEncoder,
        c: &Clip,
        src: &wgpu::Texture,
        target: &wgpu::Texture,
        (plane, view, p): (Plane, View, Place),
        weight: f64,
    ) {
        let corners = space::corners(&plane, &view, self.canvas);
        let area = match &corners {
            Some(c) => match space::area(c, self.canvas) {
                None => return,
                some => some,
            },
            None => None,
        };
        let slices = space::slices(&corners, plane.thick);
        let side = c.transform.side.as_deref().and_then(parse_color);
        let u = space::uniform(&plane, &view, self.canvas, (p.opacity * weight, p.crop, slices), side);
        let (ub, uo) = self.arena.push(&self.gpu, bytemuck::cast_slice(&u));
        let bg = bind_group(
            &self.gpu,
            &self.pipes.comp_layout,
            &[Res::Uni(&ub, uo, space::UNIFORM_BYTES), Res::Tex(src), Res::Samp(&self.pipes.sampler)],
        );
        let pipe = &self.pipes.space[usize::from(target.format() == ACC)];
        pass_in(enc, target, pipe, &bg, None, area);
    }

    /// Adds `src` placed at `p` into the float canvas `acc`.
    fn accumulate(
        &mut self,
        enc: &mut wgpu::CommandEncoder,
        src: &wgpu::Texture,
        acc: &wgpu::Texture,
        p: &Place,
        opacity: f64,
    ) {
        let u = comp_uniform(acc.size(), p.size, p.center, p.rot, opacity, p.crop);
        let (ub, uo) = self.arena.push(&self.gpu, bytemuck::cast_slice(&u));
        let bg = bind_group(
            &self.gpu,
            &self.pipes.comp_layout,
            &[Res::Uni(&ub, uo, 48), Res::Tex(src), Res::Samp(&self.pipes.sampler)],
        );
        if let Some(area) = space::area(&p.corners(), self.canvas) {
            pass_in(enc, acc, &self.pipes.accum, &bg, None, Some(area));
        }
    }

    /// Media file to decode, its info and the decode size.
    /// Size of a source before fitting; HTML pages have the project size.
    fn native(&self, path: &Path, info: &motion_media::MediaInfo) -> (f64, f64) {
        if motion_media::is_html_path(path) {
            (self.layout.0 as f64, self.layout.1 as f64)
        } else {
            (info.width.max(2) as f64, info.height.max(2) as f64)
        }
    }

    /// What is known about a file. An export asks the disk only once.
    fn info(&mut self, path: &Path) -> Result<motion_media::MediaInfo> {
        if let Some(info) = self.infos.get(path) {
            return Ok(info.clone());
        }
        let info = motion_media::probe(path)?;
        if self.video.is_some() {
            self.infos.insert(path.to_path_buf(), info.clone());
        }
        Ok(info)
    }

    fn media_plan(&mut self, c: &Clip) -> Option<(PathBuf, motion_media::MediaInfo, (u32, u32))> {
        let src = c.src.as_deref()?;
        let path = motion_media::resolve(&self.base, src);
        let info = match self.info(&path) {
            Ok(i) if i.has_video => i,
            Ok(_) => return None,
            Err(e) => {
                self.warnings.insert(format!("clip {}: {e:#}", c.id));
                return None;
            }
        };
        let (w, h) = self.canvas;
        let native = self.native(&path, &info);
        let base = fit_size(c.transform.fit, native, (w as f64, h as f64), self.opts.scale);
        let size = if motion_media::svg::is_svg_path(&path) {
            // Vectors are drawn at the size they show, even when small.
            motion_media::svg::draw_size(base, &c.transform.scale)
        } else {
            let grow = self.grow(c);
            let k = ((base.0 * grow) / native.0).min(1.0);
            (even(native.0 * k), even(native.1 * k))
        };
        let mut decode = path.clone();
        if self.opts.proxies && !info.still {
            let proxy = motion_media::proxy::proxy_path(&self.base, &path);
            if proxy.exists() {
                decode = proxy;
            }
        }
        Some((decode, info, size))
    }

    fn clip_layer(&mut self, enc: &mut wgpu::CommandEncoder, c: &Clip, t: f64) -> Result<Option<Layer>> {
        let (w, h) = self.canvas;
        let s = self.opts.scale;
        match c.kind() {
            ClipKind::Color => {
                let col = c.color.as_deref().and_then(parse_color).unwrap_or([0.0, 0.0, 0.0, 1.0]);
                let tex = self.pool.take(&self.gpu, w, h, RGBA);
                clear(enc, &tex, premul(col));
                Ok(Some(Layer { tex, size: (w as f64, h as f64) }))
            }
            ClipKind::Text => {
                let Some(style) = &c.text else {
                    return Ok(None);
                };
                let style = &*style.at(t - c.start);
                let grow = self.grow(c);
                let extra = if c.effects.is_empty() && !c.animate.blurs() { 0.0 } else { style.size * s * grow * 0.6 };
                let max_w = if style.max_width > 0.0 { style.max_width * s } else { w as f64 * 0.88 } * grow;
                let mut hsh = DefaultHasher::new();
                serde_json::to_string(style).unwrap_or_default().hash(&mut hsh);
                (s.to_bits(), grow.to_bits(), max_w.to_bits(), extra.to_bits()).hash(&mut hsh);
                let looks = glyph_looks(style, t - c.start, c.duration);
                hash_looks(&looks, (style.size * s * grow) as f32, &mut hsh);
                let key = hsh.finish();
                let (tex, grow) = match self.texts.get(key) {
                    Some(hit) => hit,
                    None => {
                        let (font, found) = self.fonts.get(&style.font, &self.base);
                        if !found {
                            self.warnings
                                .insert(format!("clip {}: font '{}' not found, using Anton", c.id, style.font));
                        }
                        let img = rasterize(style, &font, (s * grow) as f32, max_w as f32, extra as f32, &looks);
                        let tex = self.gpu.texture(img.width, img.height, RGBA);
                        self.gpu.upload(&tex, &img.rgba, img.width * 4);
                        let bytes = img.rgba.len() as u64;
                        self.texts.insert(key, (tex.clone(), grow), bytes);
                        (tex, grow)
                    }
                };
                let sz = tex.size();
                Ok(Some(Layer { tex, size: (sz.width as f64 / grow, sz.height as f64 / grow) }))
            }
            ClipKind::Media => {
                let Some((path, info, size)) = self.media_plan(c) else {
                    return Ok(None);
                };
                let native = self.native(&path, &info);
                let base = fit_size(c.transform.fit, native, (w as f64, h as f64), s);
                let tex = if motion_media::is_html_path(&path) {
                    // Drawn at the size it shows, sharper when it zooms in.
                    let (lw, lh, fps) = self.layout;
                    let grow = self.grow(c);
                    let zoom = (base.0 / lw as f64 * grow).min(4096.0 / lw.max(lh) as f64);
                    self.media.html(
                        &self.gpu,
                        &self.base,
                        &path,
                        (lw, lh),
                        zoom,
                        fps,
                        c.source_time(t),
                        self.video.map(|v| c.source_time(v.first_frame(c))),
                    )
                } else if info.still {
                    self.media.image(&self.gpu, &path, size.0, size.1)
                } else {
                    let src_t = c.source_time(t);
                    self.media.video(
                        &self.gpu,
                        &self.pipes,
                        &mut self.pool,
                        enc,
                        &c.id,
                        &path,
                        size,
                        info.fps,
                        info.duration,
                        src_t,
                    )
                };
                match tex {
                    Ok(tex) => Ok(Some(Layer { tex, size: base })),
                    // Fail the render rather than leave the layer out.
                    Err(e) if e.is::<BrowserLost>() || e.is::<PainterLost>() => {
                        Err(e.context(format!("clip {}", c.id)))
                    }
                    Err(e) => {
                        self.warnings.insert(format!("clip {}: {e:#}", c.id));
                        Ok(None)
                    }
                }
            }
            ClipKind::Shape => Ok(self.shape_layer(enc, c, t)),
            ClipKind::Scene => self.scene_layer(enc, c, t).map(Some),
            ClipKind::Blocks => self.stage_layer(c, t),
            ClipKind::Adjust => Ok(None),
        }
    }

    fn stage_layer(&mut self, c: &Clip, t: f64) -> Result<Option<Layer>> {
        let (w, h) = self.canvas;
        let text = c.blocks.as_deref().unwrap_or_default();
        let mut hsh = DefaultHasher::new();
        (text, c.duration.to_bits(), &self.base).hash(&mut hsh);
        let key = hsh.finish();
        if !self.stages.iter().any(|s| s.0 == c.id && s.1 == key) {
            self.stages.retain(|s| s.0 != c.id);
            let stage = match motion_blocks::Stage::new(text, c.duration as f32, &self.base) {
                Ok(s) => s,
                Err(e) => {
                    self.warnings.insert(format!("clip {}: {e:#}", c.id));
                    return Ok(None);
                }
            };
            if self.stages.len() >= STAGES {
                self.stages.remove(0);
            }
            let view = motion_blocks::View::new(&self.gpu.device, &self.gpu.queue, stage);
            self.stages.push((c.id.clone(), key, view));
        }
        let tex = self.pool.take(&self.gpu, w, h, RGBA);
        if let Some((_, _, view)) = self.stages.iter_mut().find(|s| s.0 == c.id) {
            view.draw(&self.gpu.device, &self.gpu.queue, c.source_time(t).max(0.0) as f32, &tex);
        }
        Ok(Some(Layer { tex, size: (w as f64, h as f64) }))
    }

    /// Draws the tracks of a scene into one picture of canvas size. Before
    /// its start it shows its first moment, past its end the clips that
    /// reach the end stay, so transitions always have a full picture.
    fn scene_layer(&mut self, enc: &mut wgpu::CommandEncoder, c: &Clip, t: f64) -> Result<Layer> {
        let (w, h) = self.canvas;
        let tex = self.pool.take(&self.gpu, w, h, RGBA);
        clear(enc, &tex, [0.0; 4]);
        let inner = c.source_time(t).max(0.0);
        let last = c.source_time(c.end()) - 1e-4;
        let outer = self.video;
        if let Some(v) = &mut self.video {
            v.from += c.in_point - c.start;
        }
        let above = std::mem::replace(&mut self.camera, (c.camera.clone().unwrap_or_default(), inner));
        let drawn = self.draw_tracks(enc, &c.scene, inner, inner.min(last), &tex);
        self.camera = above;
        self.video = outer;
        drawn?;
        Ok(Layer { tex, size: (w as f64, h as f64) })
    }

    /// Draws a shape clip with the SDF shader into a fresh texture, sharp
    /// at the size it shows (up to 4x for clips that scale up), with the
    /// shape centred so it sits at the clip's position.
    fn shape_layer(&mut self, enc: &mut wgpu::CommandEncoder, c: &Clip, t: f64) -> Option<Layer> {
        let style = c.shape.as_ref()?;
        for p in style.problems() {
            self.warnings.insert(format!("clip {}: {p}", c.id));
        }
        let s = self.opts.scale;
        let k = s * self.grow(c);
        // Room for effects and blurs to spread past the shape.
        let extra = if c.effects.is_empty() && !c.animate.blurs() {
            0.0
        } else {
            let (w, h) = style.max_size();
            (w.max(h).max(0.0) * k * 0.25).clamp(24.0, 128.0) / k
        };
        let max_tex = self.gpu.max_texture.min(8192);
        let local = t - c.start;
        let plan = shape::plan(style, local, k, extra, max_tex)?;
        let (tw, th) = plan.tex;
        let tex = self.pool.take(&self.gpu, tw, th, RGBA);
        // Edges one canvas pixel wide at the scale the layer shows now (as
        // `shutter::place` sizes it), often below the scale it was made for.
        let shown = c.transform.scale.at(local) * c.animate.pose(local, c.duration).scale;
        let aa = shape::edge_width(plan.k / (s * shown.abs()));
        let u = shape::uniform(&plan.frame, plan.tex, aa);
        let (ub, uo) = self.arena.push(&self.gpu, bytemuck::cast_slice(&u));
        let bg = bind_group(&self.gpu, &self.pipes.shape_layout, &[Res::Uni(&ub, uo, shape::UNIFORM_BYTES)]);
        pass(enc, &tex, &self.pipes.shape, &bg, Some([0.0; 4]));
        let px = s / plan.k;
        Some(Layer { tex, size: (tw as f64 * px, th as f64 * px) })
    }

    /// Runs the clip's effects on `layer` at timeline time `t`.
    fn effects(&mut self, enc: &mut wgpu::CommandEncoder, c: &Clip, t: f64, mut layer: Layer) -> Result<Layer> {
        let local = t - c.start;
        for e in c.effects.iter().filter(|e| !e.disabled) {
            let Some(plugin) = self.registry.get(&e.plugin).filter(|p| p.manifest.kind == PluginKind::Effect).cloned()
            else {
                self.warnings.insert(format!("clip {}: unknown effect '{}'", c.id, e.plugin));
                continue;
            };
            let sz = layer.tex.size();
            let out = self.pool.take(&self.gpu, sz.width, sz.height, RGBA);
            let fw = fw_uniform(sz, c, t, &self.beats);
            let params = plugin.param_values(&|id| e.params.get(id).map(|a| a.at(local)));
            if self.run_plugin(enc, &plugin, &layer.tex, &layer.tex, &out, fw, params)? {
                layer.tex = out;
            }
        }
        Ok(layer)
    }

    /// Blur from an in/out animation (blur, whip) at timeline time `t`,
    /// `radius` in canvas pixels.
    fn motion_blur(
        &mut self,
        enc: &mut wgpu::CommandEncoder,
        c: &Clip,
        t: f64,
        mut layer: Layer,
        radius: f64,
    ) -> Result<Layer> {
        let Some(plugin) = self.registry.get("blur").cloned() else {
            return Ok(layer);
        };
        let sz = layer.tex.size();
        let out = self.pool.take(&self.gpu, sz.width, sz.height, RGBA);
        let fw = fw_uniform(sz, c, t, &self.beats);
        let r = radius * sz.width as f64 / layer.size.0.max(1.0);
        let params = plugin.param_values(&|id| (id == "radius").then_some(r.min(80.0)));
        if self.run_plugin(enc, &plugin, &layer.tex, &layer.tex, &out, fw, params)? {
            layer.tex = out;
        }
        Ok(layer)
    }

    #[allow(clippy::too_many_arguments)]
    fn run_plugin(
        &mut self,
        enc: &mut wgpu::CommandEncoder,
        plugin: &motion_plugins::Plugin,
        a: &wgpu::Texture,
        b: &wgpu::Texture,
        out: &wgpu::Texture,
        fw: [f32; 8],
        params: [f32; 16],
    ) -> Result<bool> {
        let pipeline = match self.pipes.plugin(&self.gpu, plugin) {
            Ok(Some(p)) => p.clone(),
            Ok(None) => return Ok(false),
            Err(e) => {
                self.warnings.insert(format!("plugin {}: {e:#}", plugin.id()));
                return Ok(false);
            }
        };
        let (ub, uo) = self.arena.push(&self.gpu, bytemuck::cast_slice(&fw));
        let (pb, po) = self.arena.push(&self.gpu, bytemuck::cast_slice(&params));
        let bg = bind_group(
            &self.gpu,
            &self.pipes.plugin_layout,
            &[Res::Uni(&ub, uo, 32), Res::Uni(&pb, po, 64), Res::Tex(a), Res::Tex(b), Res::Samp(&self.pipes.sampler)],
        );
        pass(enc, out, &pipeline, &bg, Some([0.0; 4]));
        Ok(true)
    }

    #[allow(clippy::too_many_arguments)]
    fn composite(
        &mut self,
        enc: &mut wgpu::CommandEncoder,
        src: &wgpu::Texture,
        target: &wgpu::Texture,
        size: [f64; 2],
        center: [f64; 2],
        rot: f64,
        opacity: f64,
        crop: [f64; 4],
        blend: Option<Blend>,
    ) {
        let place = Place { size, center, rot, opacity, crop };
        let to = target.size();
        let Some(area) = space::area(&place.corners(), (to.width, to.height)) else { return };
        if let Some(mode) = blend.and_then(|b| b.shader_mode()) {
            self.composite_mixed(enc, src, target, &place, area, mode);
            return;
        }
        let u = comp_uniform(target.size(), size, center, rot, opacity, crop);
        let (ub, uo) = self.arena.push(&self.gpu, bytemuck::cast_slice(&u));
        let bg = bind_group(
            &self.gpu,
            &self.pipes.comp_layout,
            &[Res::Uni(&ub, uo, 48), Res::Tex(src), Res::Samp(&self.pipes.sampler)],
        );
        pass_in(enc, target, self.pipes.composite(blend), &bg, None, Some(area));
    }

    /// Composite with a blend mode the GPU blend state can't do: copy the
    /// canvas, then mix layer and copy in the blend shader.
    fn composite_mixed(
        &mut self,
        enc: &mut wgpu::CommandEncoder,
        src: &wgpu::Texture,
        target: &wgpu::Texture,
        p: &Place,
        area: [u32; 4],
        mode: u32,
    ) {
        let ts = target.size();
        let back = self.pool.take(&self.gpu, ts.width, ts.height, RGBA);
        enc.copy_texture_to_texture(target.as_image_copy(), back.as_image_copy(), ts);
        let f = comp_uniform(ts, p.size, p.center, p.rot, p.opacity, p.crop);
        let mut u = [0u32; 16];
        for (d, v) in u.iter_mut().zip(f) {
            *d = v.to_bits();
        }
        u[12] = mode;
        let (ub, uo) = self.arena.push(&self.gpu, bytemuck::cast_slice(&u));
        let bg = bind_group(
            &self.gpu,
            &self.pipes.blend_layout,
            &[Res::Uni(&ub, uo, 64), Res::Tex(src), Res::Samp(&self.pipes.sampler), Res::Tex(&back)],
        );
        pass_in(enc, target, &self.pipes.blend, &bg, None, Some(area));
    }

    /// The frame at `t` as RGBA bytes (width, height, pixels).
    pub fn frame_rgba(&mut self, p: &Project, t: f64) -> Result<(u32, u32, Vec<u8>)> {
        let canvas = self.render(p, t)?;
        let sz = canvas.size();
        Ok((sz.width, sz.height, self.gpu.read(&canvas, 4)?))
    }

    /// The frame at `t` as one I420 buffer, ready for the encoder.
    pub fn frame_i420(&mut self, p: &Project, t: f64) -> Result<Vec<u8>> {
        let frame = self.start_i420(p, t)?;
        let mut out = Vec::new();
        self.finish_i420(frame, &mut out)?;
        Ok(out)
    }

    /// Starts to draw the frame at `t` as I420. The next ones can be started
    /// before this one is fetched with [`Renderer::finish_i420`].
    pub fn start_i420(&mut self, p: &Project, t: f64) -> Result<Download> {
        let mut enc = self.gpu.device.create_command_encoder(&Default::default());
        let canvas = self.render_into(&mut enc, p, t)?;
        let (w, h) = self.canvas;
        let packed = self.pool.take(&self.gpu, w, h * 3 / 2, R8);
        let u: [u32; 4] = [w, h, 0, 0];
        let (ub, uo) = self.arena.push(&self.gpu, bytemuck::cast_slice(&u));
        let bg = bind_group(
            &self.gpu,
            &self.pipes.pack_layout,
            &[Res::Uni(&ub, uo, 16), Res::Tex(&canvas), Res::Samp(&self.pipes.sampler)],
        );
        pass(&mut enc, &packed, &self.pipes.pack, &bg, None);
        self.submit(enc);
        Ok(self.gpu.download(&packed, 1, self.downloads.pop()))
    }

    /// Waits for a started frame and puts it into `out`.
    pub fn finish_i420(&mut self, frame: Download, out: &mut Vec<u8>) -> Result<()> {
        self.downloads.push(self.gpu.finish(frame, out)?);
        Ok(())
    }

    /// Saves the frame at `t` as PNG.
    pub fn frame_png(&mut self, p: &Project, t: f64, out: &Path) -> Result<()> {
        let (w, h, data) = self.frame_rgba(p, t)?;
        crate::write_png(out, w, h, &data)
    }
}
