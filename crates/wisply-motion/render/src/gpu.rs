//! GPU context, texture pool and a per-frame uniform arena.

use std::collections::HashMap;

use anyhow::{Context, Result};

pub const RGBA: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
pub const R8: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;

pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter: String,
    pub backend: String,
    pub driver: String,
    pub max_texture: u32,
}

impl Gpu {
    /// Headless GPU (no window). Prefers the fast discrete GPU.
    pub fn new() -> Result<Gpu> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .context("no usable GPU found (Vulkan, DX12 or Metal needed)")?;
        let info = adapter.get_info();
        let limits = adapter.limits();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("wisply-motion"),
            required_limits: limits.clone(),
            memory_hints: wgpu::MemoryHints::Performance,
            ..Default::default()
        }))
        .context("cannot open the GPU")?;
        Ok(Gpu {
            device,
            queue,
            adapter: info.name,
            backend: format!("{:?}", info.backend),
            driver: format!("{} {}", info.driver, info.driver_info),
            max_texture: limits.max_texture_dimension_2d,
        })
    }

    pub fn texture(&self, w: u32, h: u32, format: wgpu::TextureFormat) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }

    pub fn upload(&self, tex: &wgpu::Texture, data: &[u8], bytes_per_row: u32) {
        let size = tex.size();
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bytes_per_row), rows_per_image: None },
            size,
        );
    }

    /// Reads a texture back to the CPU (rows without padding).
    pub fn read(&self, tex: &wgpu::Texture, bytes_per_pixel: u32) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        self.finish(self.download(tex, bytes_per_pixel, None), &mut out)?;
        Ok(out)
    }

    /// Starts to read a texture back; [`Gpu::finish`] waits for the bytes.
    /// `buffer` comes from an earlier read, to use it again.
    pub fn download(&self, tex: &wgpu::Texture, bytes_per_pixel: u32, buffer: Option<wgpu::Buffer>) -> Download {
        let size = tex.size();
        let row = size.width * bytes_per_pixel;
        let padded = row.div_ceil(256) * 256;
        let bytes = padded as u64 * size.height as u64;
        let buffer = buffer.filter(|b| b.size() == bytes).unwrap_or_else(|| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("readback"),
                size: bytes,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(size.height),
                },
            },
            size,
        );
        let after = self.queue.submit([enc.finish()]);
        let (tx, mapped) = crossbeam_channel::bounded(1);
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        Download { buffer, row: row as usize, padded: padded as usize, after, mapped }
    }

    /// Waits for a download, puts its bytes into `out` (rows without
    /// padding) and gives the buffer back.
    pub fn finish(&self, d: Download, out: &mut Vec<u8>) -> Result<wgpu::Buffer> {
        fetch(&self.device, d, out)
    }
}

/// See [`Gpu::finish`]; for a thread that only has the device.
pub fn fetch(device: &wgpu::Device, d: Download, out: &mut Vec<u8>) -> Result<wgpu::Buffer> {
    device
        .poll(wgpu::PollType::Wait { submission_index: d.after, timeout: None })
        .map_err(|e| anyhow::anyhow!("GPU poll failed: {e}"))?;
    d.mapped.recv().context("GPU readback lost")?.map_err(|e| anyhow::anyhow!("GPU readback failed: {e}"))?;
    let view = d.buffer.slice(..).get_mapped_range().map_err(|e| anyhow::anyhow!("GPU map failed: {e:?}"))?;
    out.clear();
    for line in view.chunks_exact(d.padded) {
        out.extend_from_slice(&line[..d.row]);
    }
    drop(view);
    d.buffer.unmap();
    Ok(d.buffer)
}

/// Buffers that stay mapped for the pictures of videos. `write_texture` makes
/// new memory for every picture, which takes longer than the copy.
pub struct Uploads {
    free: Vec<wgpu::Buffer>,
    used: Vec<wgpu::Buffer>,
    back: crossbeam_channel::Receiver<wgpu::Buffer>,
    give: crossbeam_channel::Sender<wgpu::Buffer>,
}

impl Default for Uploads {
    fn default() -> Uploads {
        let (give, back) = crossbeam_channel::unbounded();
        Uploads { free: Vec::new(), used: Vec::new(), back, give }
    }
}

impl Uploads {
    /// Spare buffers that are kept.
    const SPARE: usize = 8;

    /// Copies planes of one byte a pixel into their textures, as a part of
    /// `enc`.
    pub fn planes(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        planes: &[(&wgpu::Texture, &[u8])],
    ) -> Result<()> {
        let padded = |t: &wgpu::Texture| t.width().div_ceil(256) * 256;
        let bytes: u64 = planes.iter().map(|(t, _)| u64::from(padded(t)) * u64::from(t.height())).sum();
        self.free.extend(self.back.try_iter());
        let buffer = match self.free.iter().position(|b| b.size() == bytes) {
            Some(i) => self.free.swap_remove(i),
            None => gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("upload"),
                size: bytes,
                usage: wgpu::BufferUsages::MAP_WRITE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: true,
            }),
        };
        while self.free.len() > Uploads::SPARE {
            self.free.remove(0);
        }
        {
            let mut view =
                buffer.slice(..).get_mapped_range_mut().map_err(|e| anyhow::anyhow!("GPU map failed: {e:?}"))?;
            let mut at = 0;
            for (t, data) in planes {
                let (w, row) = (t.width() as usize, padded(t) as usize);
                for line in data.chunks_exact(w) {
                    view.slice(at..at + w).copy_from_slice(line);
                    at += row;
                }
            }
        }
        buffer.unmap();
        let mut offset = 0;
        for (t, _) in planes {
            let row = padded(t);
            enc.copy_buffer_to_texture(
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: wgpu::TexelCopyBufferLayout { offset, bytes_per_row: Some(row), rows_per_image: None },
                },
                t.as_image_copy(),
                t.size(),
            );
            offset += u64::from(row) * u64::from(t.height());
        }
        self.used.push(buffer);
        Ok(())
    }

    /// Call after `queue.submit`: the buffers come back when the GPU is done.
    pub fn end_frame(&mut self) {
        for buffer in self.used.drain(..) {
            let (give, b) = (self.give.clone(), buffer.clone());
            buffer.slice(..).map_async(wgpu::MapMode::Write, move |r| {
                if r.is_ok() {
                    let _ = give.send(b);
                }
            });
        }
    }
}

/// A texture on its way to the CPU.
pub struct Download {
    buffer: wgpu::Buffer,
    /// Bytes of a row, without and with padding.
    row: usize,
    padded: usize,
    /// The work it waits for.
    after: Option<wgpu::SubmissionIndex>,
    mapped: crossbeam_channel::Receiver<Result<(), wgpu::BufferAsyncError>>,
}

type Key = (u32, u32, wgpu::TextureFormat);

/// Frames a texture size may go unused before its spare textures are freed.
pub const IDLE_FRAMES: u64 = 60;

/// Reuses textures between frames. Everything taken during a frame goes back
/// to the free list with [`TexPool::end_frame`]. A size keeps as many
/// textures as it ever needed at once, so a steady scene allocates nothing,
/// however many layers or sizes it has. Sizes nobody asked for in
/// [`IDLE_FRAMES`] frames are freed.
#[derive(Default)]
pub struct TexPool {
    /// Spare textures per size, with the last frame that used the size.
    free: HashMap<Key, (u64, Vec<wgpu::Texture>)>,
    used: Vec<(Key, wgpu::Texture)>,
    frame: u64,
}

impl TexPool {
    pub fn take(&mut self, gpu: &Gpu, w: u32, h: u32, format: wgpu::TextureFormat) -> wgpu::Texture {
        let key = (w.max(1), h.max(1), format);
        let tex = self
            .free
            .get_mut(&key)
            .and_then(|(_, spare)| spare.pop())
            .unwrap_or_else(|| gpu.texture(key.0, key.1, format));
        self.used.push((key, tex.clone()));
        tex
    }

    pub fn end_frame(&mut self) {
        self.frame += 1;
        for (k, t) in self.used.drain(..) {
            let (seen, spare) = self.free.entry(k).or_default();
            *seen = self.frame;
            spare.push(t);
        }
        let now = self.frame;
        self.free.retain(|_, (seen, _)| now - *seen < IDLE_FRAMES);
    }
}

pub const SLOT: u64 = 256;
const CHUNK: u64 = 64 * 1024;

/// Uniform data for one frame, packed into a few big buffers.
#[derive(Default)]
pub struct Arena {
    chunks: Vec<(wgpu::Buffer, Vec<u8>)>,
    current: usize,
}

impl Arena {
    /// Stores `data` (≤ 256 bytes) and returns where it lives.
    pub fn push(&mut self, gpu: &Gpu, data: &[u8]) -> (wgpu::Buffer, u64) {
        debug_assert!(data.len() as u64 <= SLOT);
        if self.current >= self.chunks.len() || self.chunks[self.current].1.len() as u64 + SLOT > CHUNK {
            if self.current < self.chunks.len() && !self.chunks[self.current].1.is_empty() {
                self.current += 1;
            }
            if self.current >= self.chunks.len() {
                let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("uniforms"),
                    size: CHUNK,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.chunks.push((buf, Vec::with_capacity(CHUNK as usize)));
            }
        }
        let (buf, bytes) = &mut self.chunks[self.current];
        let offset = bytes.len() as u64;
        bytes.extend_from_slice(data);
        bytes.resize((offset + SLOT) as usize, 0);
        (buf.clone(), offset)
    }

    /// Uploads this frame's uniforms. Call right before `queue.submit`.
    pub fn flush(&mut self, gpu: &Gpu) {
        for (buf, bytes) in &mut self.chunks {
            if !bytes.is_empty() {
                gpu.queue.write_buffer(buf, 0, bytes);
                bytes.clear();
            }
        }
        self.current = 0;
    }
}
