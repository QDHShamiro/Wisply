//! Draws a stage on the GPU.

use wgpu::util::DeviceExt;

use crate::gi::{Air, Bounce};
use crate::jar::Jar;
use crate::math::*;
use crate::model;
use crate::skin;
use crate::stage::{Stage, Style, is_skin};
use crate::world::Vertex;

const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SAMPLES: u32 = 4;
const DARK: u32 = 4096;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniform {
    view: M4,
    back: M4,
    sun_view: M4,
    eye: [f32; 4],
    sun: [f32; 4],
    sky: [f32; 4],
    fog: [f32; 4],
    misc: [f32; 4],
    more: [f32; 4],
    goal: [f32; 4],
    key: [f32; 4],
    beam: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct After {
    size: [f32; 2],
    film: f32,
    focus: f32,
    fov: f32,
    time: f32,
    haze: f32,
    bars: f32,
    eye: [f32; 4],
    sun: [f32; 4],
    light: [f32; 4],
    mist: [f32; 4],
    back: M4,
    sun_view: M4,
}

struct Pipes {
    sky: wgpu::RenderPipeline,
    solid: wgpu::RenderPipeline,
    clear: wgpu::RenderPipeline,
    dark: wgpu::RenderPipeline,
    /// What is close to a point, the same without noise, both on the picture,
    /// haze, what glows, the glow wide and tall, all together.
    post: [wgpu::RenderPipeline; 8],
}

struct Frames {
    size: (u32, u32),
    many: wgpu::TextureView,
    depth: wgpu::TextureView,
    one: wgpu::TextureView,
    lit: wgpu::TextureView,
    near: [wgpu::TextureView; 2],
    air: wgpu::TextureView,
    glow: [wgpu::TextureView; 2],
}

struct Buffer {
    buf: wgpu::Buffer,
    count: u32,
}

/// A stage with its pictures and its world on the GPU.
pub struct View {
    pub stage: Stage,
    pipes: Pipes,
    bind: wgpu::BindGroup,
    dark_bind: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    post_uniform: wgpu::Buffer,
    soft: wgpu::Sampler,
    less: wgpu::Sampler,
    dark: wgpu::TextureView,
    nothing: wgpu::TextureView,
    world: Buffer,
    water: Buffer,
    clouds: Buffer,
    moving: [Option<wgpu::Buffer>; 2],
    frames: Option<Frames>,
    sun: u32,
    bounce: Option<Bounce>,
}

fn mips(px: &[u8], side: u32) -> Vec<Vec<u8>> {
    let mut all = vec![px.to_vec()];
    let mut n = side as usize;
    while n > 1 {
        let Some(old) = all.last() else { break };
        let half = n / 2;
        let mut new = vec![0u8; half * half * 4];
        for y in 0..half {
            for x in 0..half {
                let at = |dx: usize, dy: usize| ((y * 2 + dy) * n + x * 2 + dx) * 4;
                let four = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
                let full: u32 = four.iter().map(|i| old[i + 3] as u32).sum();
                let to = (y * half + x) * 4;
                for c in 0..3 {
                    let sum: u32 = four.iter().map(|i| old[i + c] as u32 * old[i + 3] as u32).sum();
                    new[to + c] = sum.checked_div(full).unwrap_or(0) as u8;
                }
                new[to + 3] = if full >= 340 { 255.min(full / 3) as u8 } else { (full / 4) as u8 };
            }
        }
        all.push(new);
        n = half;
    }
    all
}

fn array(device: &wgpu::Device, queue: &wgpu::Queue, layers: &[Vec<u8>], side: u32, mip: bool) -> wgpu::TextureView {
    let levels = if mip { side.ilog2() + 1 } else { 1 };
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("blocks"),
        size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: layers.len().max(1) as u32 },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    for (i, px) in layers.iter().enumerate() {
        let all = if mip { mips(px, side) } else { vec![px.clone()] };
        for (level, px) in all.iter().enumerate() {
            let n = side >> level;
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d { x: 0, y: 0, z: i as u32 },
                    aspect: wgpu::TextureAspect::All,
                },
                px,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(n * 4), rows_per_image: None },
                wgpu::Extent3d { width: n, height: n, depth_or_array_layers: 1 },
            );
        }
    }
    tex.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

fn target(device: &wgpu::Device, (w, h): (u32, u32), samples: u32, format: wgpu::TextureFormat) -> wgpu::TextureView {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | if samples == 1 || format == DEPTH {
                wgpu::TextureUsages::TEXTURE_BINDING
            } else {
                wgpu::TextureUsages::empty()
            },
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    tex.create_view(&Default::default())
}

struct Plan<'a> {
    vs: &'a str,
    fs: &'a str,
    verts: bool,
    color: Option<wgpu::TextureFormat>,
    blend: bool,
    depth: Option<bool>,
    samples: u32,
}

fn pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    p: &Plan,
    layout: &wgpu::BindGroupLayout,
) -> wgpu::RenderPipeline {
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    let attrs = wgpu::vertex_attr_array![
        0 => Float32x3, 1 => Float32x2, 2 => Uint32, 3 => Unorm8x4, 4 => Unorm8x4, 5 => Unorm8x4
    ];
    let verts = [Some(wgpu::VertexBufferLayout {
        array_stride: size_of::<Vertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &attrs,
    })];
    let over = wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::SrcAlpha,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
    };
    let targets = [p.color.map(|format| wgpu::ColorTargetState {
        format,
        blend: p.blend.then_some(over),
        write_mask: wgpu::ColorWrites::ALL,
    })];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(p.fs),
        layout: Some(&pl),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(p.vs),
            compilation_options: Default::default(),
            buffers: if p.verts { &verts } else { &[] },
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: p.depth.map(|write| wgpu::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(write),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState { count: p.samples, ..Default::default() },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(p.fs),
            compilation_options: Default::default(),
            targets: if p.color.is_some() { &targets } else { &[] },
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn group(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, all: &[wgpu::BindingResource]) -> wgpu::BindGroup {
    let entries: Vec<_> =
        all.iter().enumerate().map(|(i, r)| wgpu::BindGroupEntry { binding: i as u32, resource: r.clone() }).collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries: &entries })
}

fn slot(binding: u32, ty: wgpu::BindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty, count: None }
}

fn picture(dim: wgpu::TextureViewDimension, sample_type: wgpu::TextureSampleType) -> wgpu::BindingType {
    wgpu::BindingType::Texture { sample_type, view_dimension: dim, multisampled: false }
}

const UNIFORM: wgpu::BindingType = wgpu::BindingType::Buffer {
    ty: wgpu::BufferBindingType::Uniform,
    has_dynamic_offset: false,
    min_binding_size: None,
};

impl View {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, mut stage: Stage) -> View {
        let jar = Jar::find().ok();
        let sun = stage.tex.seen("environment/celestial/sun");
        let blocks = array(device, queue, &stage.tex.layers, model::SIDE, true);
        let (pages, side) = skin::pages(&stage.skins);
        let skins = array(device, queue, &pages, side, false);
        let linear = wgpu::FilterMode::Linear;
        let pick = device.create_sampler(&wgpu::SamplerDescriptor {
            min_filter: linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            lod_max_clamp: 3.0,
            ..Default::default()
        });
        let soft = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: linear,
            min_filter: linear,
            ..Default::default()
        });
        let less = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: linear,
            min_filter: linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let float = wgpu::TextureSampleType::Float { filterable: true };
        let flat = wgpu::TextureViewDimension::D2;
        let many = wgpu::TextureViewDimension::D2Array;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                slot(0, UNIFORM),
                slot(1, picture(many, float)),
                slot(2, picture(many, float)),
                slot(3, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                slot(4, picture(flat, wgpu::TextureSampleType::Depth)),
                slot(5, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)),
            ],
        });
        let post_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                slot(0, UNIFORM),
                slot(1, picture(flat, float)),
                slot(2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                slot(3, picture(flat, wgpu::TextureSampleType::Depth)),
                slot(4, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)),
                slot(5, picture(flat, float)),
                slot(6, picture(flat, float)),
                slot(
                    7,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: flat,
                        multisampled: true,
                    },
                ),
                slot(8, picture(flat, float)),
            ],
        });
        let shader = |text: &str| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(text.into()),
            })
        };
        let scene = shader(include_str!("scene.wgsl"));
        let post = shader(include_str!("post.wgsl"));
        let solid = Plan {
            vs: "vs",
            fs: "fs",
            verts: true,
            color: Some(COLOR),
            blend: false,
            depth: Some(true),
            samples: SAMPLES,
        };
        let pipes = Pipes {
            sky: pipeline(
                device,
                &scene,
                &Plan { vs: "vs_full", fs: "fs_sky", verts: false, depth: Some(false), ..solid },
                &layout,
            ),
            clear: pipeline(
                device,
                &scene,
                &Plan { fs: "fs_clear", blend: true, depth: Some(false), ..solid },
                &layout,
            ),
            dark: pipeline(
                device,
                &scene,
                &Plan { vs: "vs_dark", fs: "fs_dark", color: None, samples: 1, ..solid },
                &layout,
            ),
            solid: pipeline(device, &scene, &solid, &layout),
            post: ["fs_near", "fs_calm", "fs_join", "fs_air", "fs_bright", "fs_wide", "fs_tall", "fs"].map(|fs| {
                let color = if fs == "fs" { wgpu::TextureFormat::Rgba8Unorm } else { COLOR };
                let plan =
                    Plan { vs: "vs", fs, verts: false, color: Some(color), blend: false, depth: None, samples: 1 };
                pipeline(device, &post, &plan, &post_layout)
            }),
        };
        let buffer = |size: u64| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let uniform = buffer(size_of::<Uniform>() as u64);
        let post_uniform = buffer(size_of::<After>() as u64);
        let side = if stage.style == Style::Film { DARK } else { 1 };
        let dark = target(device, (side, side), 1, DEPTH);
        let empty = target(device, (1, 1), 1, DEPTH);
        let nothing = target(device, (1, 1), 1, COLOR);
        let bind = |dark: &wgpu::TextureView| {
            group(
                device,
                &layout,
                &[
                    uniform.as_entire_binding(),
                    wgpu::BindingResource::TextureView(&blocks),
                    wgpu::BindingResource::TextureView(&skins),
                    wgpu::BindingResource::Sampler(&pick),
                    wgpu::BindingResource::TextureView(dark),
                    wgpu::BindingResource::Sampler(&less),
                ],
            )
        };
        let (main_bind, dark_bind) = (bind(&dark), bind(&empty));
        let moves = |mut v: Vec<Vertex>| {
            for p in &mut v {
                if let Some(n) = stage.tex.moving.get(&p.tex).filter(|_| !is_skin(p.tex)) {
                    p.tex |= n << 16;
                }
            }
            v
        };
        let (mut world, mut water) = stage.world.mesh();
        let bounce = (stage.style == Style::Film).then(|| {
            let bounce = Bounce::new(&stage.world, &stage.tex.layers, air(&stage));
            bounce.world(&mut world);
            bounce.world(&mut water);
            bounce
        });
        let (world, water) = (fixed(device, &moves(world)), fixed(device, &moves(water)));
        let clouds = fixed(device, &clouds(jar.as_ref(), &stage));
        stage.tex.layers = Vec::new();
        View {
            stage,
            pipes,
            bind: main_bind,
            dark_bind,
            uniform,
            post_uniform,
            soft,
            less,
            dark,
            nothing,
            world,
            water,
            clouds,
            moving: [None, None],
            frames: None,
            sun,
            bounce,
        }
    }

    fn uniform(&self, t: f32, size: (u32, u32)) -> (Uniform, crate::shot::Eye, Option<usize>) {
        let s = &self.stage;
        let aspect = size.0 as f32 / size.1 as f32;
        let (e, hide) = s.eye(t, aspect);
        let far = 700.0;
        let eye_view = look(e.at, e.to, e.roll);
        let view = m4_mul(&perspective(e.fov, aspect, 0.06, far), &eye_view);
        let film = s.style == Style::Film;
        let Day { sun, sky, fog, beam, bright, day, open } = day(s);
        let size = 26.0;
        let step = 2.0 * size / DARK as f32;
        let d = sub(e.to, e.at);
        let mid = add(e.at, mul(norm(d), len(d).clamp(4.0, 14.0))).map(|v| (v / step).round() * step);
        let sun_view = m4_mul(&ortho(size, 1.0, 140.0), &look(add(mid, mul(sun, 70.0)), mid, 0.0));
        let u = Uniform {
            view,
            back: inverse(&view),
            sun_view,
            eye: [e.at[0], e.at[1], e.at[2], 1.0],
            sun: [
                sun[0],
                sun[1],
                sun[2],
                if open {
                    bright
                } else if s.world.kind == "end" {
                    0.75
                } else {
                    0.5
                },
            ],
            sky: [sky[0], sky[1], sky[2], 1.0],
            fog: [fog[0], fog[1], fog[2], if s.world.kind == "cave" { 34.0 } else { s.world.radius() as f32 }],
            misc: [t, f32::from(film), self.sun as f32, f32::from(self.bounce.is_some())],
            key: {
                let c = s.key.unwrap_or(if s.world.kind == "cave" { [0.62, 0.68, 1.0] } else { [0.32, 0.31, 0.3] });
                [c[0], c[1], c[2], f32::from(s.key.is_some() || !open)]
            },
            beam: [beam[0], beam[1], beam[2], 0.0],
            goal: [e.to[0], e.to[1], e.to[2], 0.0],
            more: [f32::from(open && s.rain.is_none()), f32::from(day), t * 0.6, bright],
        };
        (u, e, hide)
    }

    /// Draws the moment `t` into `out`, an Rgba8Unorm picture.
    pub fn draw(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, t: f32, out: &wgpu::Texture) {
        let t = self.stage.story(t);
        let size = (out.width(), out.height());
        let (u, e, hide) = self.uniform(t, size);
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&u));
        let film = self.stage.style == Style::Film;
        let (haze, tint) = self.stage.haze;
        let open = u.more[3] * f32::from(!matches!(self.stage.world.kind.as_str(), "nether" | "cave"));
        let linear = |c: V3| c.map(|v| v.powf(2.2));
        let light = [u.beam[0], u.beam[1], u.beam[2]];
        let light = tint.map_or(light, |c| mul(linear(c), len(light)));
        let mist = tint.map_or([u.fog[0], u.fog[1], u.fog[2]].map(|v| v.powf(2.2) * 0.5), |c| mul(linear(c), 0.16));
        let after = After {
            size: [size.0 as f32, size.1 as f32],
            film: f32::from(film),
            focus: e.focus,
            fov: e.fov,
            time: t,
            haze,
            bars: self.stage.bars,
            eye: u.eye,
            sun: u.sun,
            light: [light[0] * open, light[1] * open, light[2] * open, self.stage.exposure],
            mist: [mist[0], mist[1], mist[2], 0.0],
            back: u.back,
            sun_view: u.sun_view,
        };
        queue.write_buffer(&self.post_uniform, 0, bytemuck::bytes_of(&after));
        let (mut solid, clear) = self.stage.moving(t, &e, hide);
        for p in &mut solid {
            if let Some(n) = self.stage.tex.moving.get(&p.tex).filter(|_| !is_skin(p.tex)) {
                p.tex |= n << 16;
            }
        }
        if let Some(b) = &self.bounce {
            b.moving(&mut solid);
        }
        for (i, v) in [&solid, &clear].into_iter().enumerate() {
            let bytes: &[u8] = bytemuck::cast_slice(v);
            if self.moving[i].as_ref().is_none_or(|b| b.size() < bytes.len() as u64) {
                self.moving[i] = Some(device.create_buffer(&wgpu::BufferDescriptor {
                    label: None,
                    size: (bytes.len() as u64 * 3 / 2).max(4096).next_multiple_of(4),
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
            }
            if let Some(b) = self.moving[i].as_ref().filter(|_| !bytes.is_empty()) {
                queue.write_buffer(b, 0, bytes);
            }
        }
        if self.frames.as_ref().is_none_or(|f| f.size != size) {
            self.frames = Some(Frames {
                size,
                many: target(device, size, SAMPLES, COLOR),
                depth: target(device, size, SAMPLES, DEPTH),
                one: target(device, size, 1, COLOR),
                lit: target(device, size, 1, COLOR),
                near: [0, 1].map(|_| target(device, (size.0 / 2, size.1 / 2), 1, COLOR)),
                air: target(device, (size.0 / 2, size.1 / 2), 1, COLOR),
                glow: [0, 1].map(|_| target(device, (size.0 / 4, size.1 / 4), 1, COLOR)),
            });
        }
        let Some(f) = &self.frames else { return };
        let mut enc = device.create_command_encoder(&Default::default());
        let depth = |view| {
            Some(wgpu::RenderPassDepthStencilAttachment {
                view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            })
        };
        let put = |p: &mut wgpu::RenderPass, b: &Buffer| {
            if b.count > 0 {
                p.set_vertex_buffer(0, b.buf.slice(..));
                p.draw(0..b.count, 0..1);
            }
        };
        let put_moving = |p: &mut wgpu::RenderPass, i: usize, n: usize| {
            if let Some(b) = self.moving[i].as_ref().filter(|_| n > 0) {
                p.set_vertex_buffer(0, b.slice(..));
                p.draw(0..n as u32, 0..1);
            }
        };
        if film {
            let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                depth_stencil_attachment: depth(&self.dark),
                ..Default::default()
            });
            p.set_pipeline(&self.pipes.dark);
            p.set_bind_group(0, &self.dark_bind, &[]);
            put(&mut p, &self.world);
            put_moving(&mut p, 0, solid.len());
        }
        {
            let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &f.many,
                    resolve_target: Some(&f.one),
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: depth(&f.depth),
                ..Default::default()
            });
            p.set_bind_group(0, &self.bind, &[]);
            p.set_pipeline(&self.pipes.solid);
            put_moving(&mut p, 0, solid.len());
            put(&mut p, &self.world);
            p.set_pipeline(&self.pipes.sky);
            p.draw(0..3, 0..1);
            p.set_pipeline(&self.pipes.clear);
            put(&mut p, &self.clouds);
            put(&mut p, &self.water);
            put_moving(&mut p, 1, clear.len());
        }
        let view = out.create_view(&Default::default());
        let none = &self.nothing;
        let last = if film { &f.lit } else { &f.one };
        let steps = [
            (&f.near[0], &f.one, none, none, none),
            (&f.near[1], &f.one, none, none, &f.near[0]),
            (&f.lit, &f.one, none, none, &f.near[1]),
            (&f.air, &f.lit, none, none, none),
            (&f.glow[0], &f.lit, &f.air, none, none),
            (&f.glow[1], &f.lit, none, &f.glow[0], none),
            (&f.glow[0], &f.lit, none, &f.glow[1], none),
            (&view, last, &f.air, &f.glow[0], none),
        ];
        for (i, (to, pic, air, glow, near)) in steps.into_iter().enumerate() {
            if !film && i < 7 {
                continue;
            }
            let bind = group(
                device,
                &self.pipes.post[i].get_bind_group_layout(0),
                &[
                    self.post_uniform.as_entire_binding(),
                    wgpu::BindingResource::TextureView(pic),
                    wgpu::BindingResource::Sampler(&self.soft),
                    wgpu::BindingResource::TextureView(&self.dark),
                    wgpu::BindingResource::Sampler(&self.less),
                    wgpu::BindingResource::TextureView(air),
                    wgpu::BindingResource::TextureView(glow),
                    wgpu::BindingResource::TextureView(&f.depth),
                    wgpu::BindingResource::TextureView(near),
                ],
            );
            let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: to,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            p.set_pipeline(&self.pipes.post[i]);
            p.set_bind_group(0, &bind, &[]);
            p.draw(0..3, 0..1);
        }
        queue.submit([enc.finish()]);
    }
}

/// Where the sun stands and the colours it gives.
struct Day {
    sun: V3,
    sky: V3,
    fog: V3,
    beam: V3,
    bright: f32,
    day: bool,
    open: bool,
}

fn day(s: &Stage) -> Day {
    let angle = (s.hour - 6.0) / 12.0 * std::f32::consts::PI;
    let day = angle.sin() > -0.04;
    let film = s.style == Style::Film;
    let mut sun = norm([angle.cos(), angle.sin(), 0.22]);
    if !day {
        sun = mul(sun, -1.0);
    }
    if film {
        sun = norm([sun[0] * 0.8 + 0.25, sun[1].clamp(0.3, 0.62), 0.55]);
    }
    if let Some([yaw, high]) = s.sun {
        let (up, flat) = high.to_radians().sin_cos();
        sun = add(mul(crate::stage::around(yaw), flat), [0.0, up, 0.0]);
    }
    let high = smooth((angle.sin() + 0.18) / 0.5);
    let high = if film && day { high.max(0.72) } else { high };
    let bright = lerp(0.24, 1.0, high);
    let (mut sky, mut fog) = ([0.47, 0.655, 1.0], [0.753, 0.847, 1.0]);
    let open = !matches!(s.world.kind.as_str(), "nether" | "end" | "cave");
    match s.world.kind.as_str() {
        "nether" => (sky, fog) = ([0.2, 0.03, 0.03], [0.2, 0.03, 0.03]),
        "cave" => (sky, fog) = ([0.03, 0.035, 0.07], [0.045, 0.05, 0.1]),
        "end" => (sky, fog) = ([0.05, 0.04, 0.065], [0.09, 0.075, 0.11]),
        _ => {
            let k = lerp(0.045, 1.0, high);
            sky = mul(sky, k);
            fog = mul(fog, lerp(0.06, 1.0, high));
            let low = (1.0 - (angle.sin().abs() * 2.6)).clamp(0.0, 1.0);
            fog = mix(fog, [0.86, 0.6, 0.46], low * 0.55);
        }
    }
    if s.rain == Some("rain") {
        (sky, fog) = (mix(sky, [0.36, 0.4, 0.48], 0.8), mix(fog, [0.46, 0.5, 0.56], 0.8));
    }
    let warm = smooth((sun[1] - 0.1) / 0.5);
    let light = if day { mix([2.7, 1.62, 0.9], [2.5, 2.15, 1.7], warm) } else { [0.19, 0.28, 0.55] };
    let light = if s.world.kind == "end" { [0.5, 0.36, 0.85] } else { light };
    let beam = s.haze.1.map_or(light, |c| mix(light, mul(c.map(|v| v.powf(2.2)), len(light)), 0.5));
    Day { sun, sky, fog, beam, bright, day, open }
}

/// The same as light without gamma, for what bounces.
fn air(s: &Stage) -> Air {
    let Day { sun, sky, fog, beam, day, open, .. } = day(s);
    let soft = |c: V3, k: f32, much: f32| {
        let c = c.map(|v| v.powf(2.2));
        mul(mix(c, [dot(c, [0.3, 0.59, 0.11]); 3], k), much)
    };
    let night = if day { [0.0; 3] } else { [0.02, 0.032, 0.07] };
    let (top, side) = match s.world.kind.as_str() {
        "cave" => ([0.05, 0.055, 0.08], [0.05, 0.055, 0.08]),
        "nether" => ([0.14, 0.05, 0.03], [0.22, 0.07, 0.03]),
        "end" => ([0.13, 0.09, 0.2], [0.16, 0.12, 0.24]),
        _ => (add(soft(sky, 0.45, 2.2), night), add(soft(fog, 0.4, 1.7), night)),
    };
    Air { sun, beam: if open || s.world.kind == "end" { beam } else { [0.0; 3] }, top, side }
}

fn fixed(device: &wgpu::Device, v: &[Vertex]) -> Buffer {
    let none = [0u8; 32];
    let bytes = if v.is_empty() { &none[..] } else { bytemuck::cast_slice(v) };
    let buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytes,
        usage: wgpu::BufferUsages::VERTEX,
    });
    Buffer { buf, count: v.len() as u32 }
}

/// The flat boxes that drift over the land.
fn clouds(jar: Option<&Jar>, s: &Stage) -> Vec<Vertex> {
    let mut out = Vec::new();
    if matches!(s.world.kind.as_str(), "nether" | "end" | "void" | "cave") {
        return out;
    }
    let Some(img) = jar.and_then(|j| j.image("textures/environment/clouds.png").ok()) else { return out };
    let there = |x: i32, z: i32| img.at(x.rem_euclid(img.w as i32) as u32, z.rem_euclid(img.h as i32) as u32)[3] > 128;
    let mut quad = |at: [V3; 4], c: u8| {
        let v =
            at.map(|at| Vertex { at, uv: [0.5; 2], tex: 0, color: [c, c, c, 255], light: [255, 0, 10, 0], gi: [0; 4] });
        out.extend([v[0], v[1], v[2], v[0], v[2], v[3]]);
    };
    let (y0, y1) = (96.0, 100.0);
    for z in -34..34 {
        for x in -34..34 {
            if !there(x, z) {
                continue;
            }
            let (a, b) = (x as f32 * 12.0, z as f32 * 12.0);
            let (c, d) = (a + 12.0, b + 12.0);
            quad([[a, y0, d], [a, y0, b], [c, y0, b], [c, y0, d]], 236);
            if !there(x - 1, z) {
                quad([[a, y1, b], [a, y0, b], [a, y0, d], [a, y1, d]], 244);
            }
            if !there(x + 1, z) {
                quad([[c, y1, d], [c, y0, d], [c, y0, b], [c, y1, b]], 244);
            }
            if !there(x, z - 1) {
                quad([[c, y1, b], [c, y0, b], [a, y0, b], [a, y1, b]], 250);
            }
            if !there(x, z + 1) {
                quad([[a, y1, d], [a, y0, d], [c, y0, d], [c, y1, d]], 250);
            }
        }
    }
    out
}

fn inverse(m: &M4) -> M4 {
    let mut a = [[0.0f64; 8]; 4];
    for r in 0..4 {
        for c in 0..4 {
            a[r][c] = m[c][r] as f64;
        }
        a[r][4 + r] = 1.0;
    }
    for i in 0..4 {
        let best = (i..4).max_by(|x, y| a[*x][i].abs().total_cmp(&a[*y][i].abs())).unwrap_or(i);
        a.swap(i, best);
        let k = a[i][i];
        if k.abs() < 1e-12 {
            return *m;
        }
        a[i].iter_mut().for_each(|v| *v /= k);
        let row = a[i];
        for (j, other) in a.iter_mut().enumerate() {
            let k = other[i];
            if j != i {
                other.iter_mut().zip(row).for_each(|(v, w)| *v -= k * w);
            }
        }
    }
    let mut o = [[0.0; 4]; 4];
    for (c, col) in o.iter_mut().enumerate() {
        for (r, v) in col.iter_mut().enumerate() {
            *v = a[r][4 + c] as f32;
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inverse_undoes() {
        let m = m4_mul(&perspective(60.0, 1.5, 0.1, 100.0), &look([1.0, 2.0, 3.0], [0.0; 3], 5.0));
        let i = m4_mul(&m, &inverse(&m));
        for (c, col) in i.iter().enumerate() {
            for (r, v) in col.iter().enumerate() {
                assert!((v - f32::from(c == r)).abs() < 1e-3);
            }
        }
    }

    #[test]
    fn draws_both_looks() {
        let find = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let Ok(adapter) = pollster::block_on(find.request_adapter(&Default::default())) else { return };
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        for look in ["vanilla", "film"] {
            let text = format!("plains look={look} size=32\nactor steve");
            let Ok(stage) = Stage::new(&text, 2.0, std::path::Path::new(".")) else { return };
            let mut v = View::new(&device, &queue, stage);
            let (w, h) = (64, 36);
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            v.draw(&device, &queue, 1.0, &tex);
            let buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 256 * h as u64,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let mut enc = device.create_command_encoder(&Default::default());
            enc.copy_texture_to_buffer(
                tex.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &buf,
                    layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(256), rows_per_image: None },
                },
                tex.size(),
            );
            queue.submit([enc.finish()]);
            buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            let px = buf.slice(..).get_mapped_range().unwrap().to_vec();
            let top = &px[..4];
            let low = &px[(256 * (h - 2)) as usize..][..4];
            assert!(top[2] > top[0] && low[1] > low[2], "{look}: sky {top:?} grass {low:?}");
        }
    }

    #[test]
    fn mips_keep_the_colour_of_leaves() {
        let px: Vec<u8> = (0..256).flat_map(|i| if i % 2 == 0 { [0, 200, 0, 255] } else { [0, 0, 0, 0] }).collect();
        let all = mips(&px, 16);
        assert_eq!((all.len(), all[1][1]), (5, 200));
    }
}
