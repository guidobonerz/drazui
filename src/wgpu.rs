//! Hardware-accelerated renderer on [wgpu](https://wgpu.rs): Vulkan, Metal,
//! DX12 or GL, whichever the platform offers.
//!
//! [`Renderer`] draws the [`Mesh`] of a frame into a render pass the
//! application owns, so the UI can share a frame (and a pass) with the
//! application's own GPU content. At each [`viewport`](crate::Ui::viewport) it
//! hands the pass to a callback, which draws the viewport's content above the
//! viewport background and below everything drawn after it (menus, popups,
//! dialogs, toasts).
//!
//! ```ignore
//! // setup
//! let mut renderer = drazui::wgpu::Renderer::new(&device, surface_format, 1);
//! // every frame, after ui.end()
//! renderer.prepare(&device, &queue, &ui, width, height);
//! let mut pass = encoder.begin_render_pass(&desc);
//! renderer.render(&mut pass, |layer, pass| {
//!     // draw the content of `layer.id` into `layer.rect` (scissor already set)
//! });
//! ```
//!
//! The renderer takes straight-alpha colors in sRGB, as everything in drazui.
//! On a `*Srgb` target it converts them to linear itself. A non-sRGB target
//! (`Bgra8Unorm`, `Rgba8Unorm`) blends exactly like the software renderer.

/// The wgpu version drazui is built against, for applications that do not
/// depend on `wgpu` themselves (or want to be sure to match it).
pub use ::wgpu;
use ::wgpu as w;

#[cfg(feature = "ttf")]
pub use crate::font::Font;
pub use crate::mesh::{Atlas, Batch, Mesh, Vertex, ATLAS_SIZE};
use crate::{Ui, ViewportLayer};

const SHADER: &str = r#"
struct Screen {
    size: vec2<f32>,
    srgb: f32,
    pad: f32,
};
@group(0) @binding(0) var<uniform> screen: Screen;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs(@location(0) pos: vec2<f32>, @location(1) uv: vec2<f32>, @location(2) color: vec4<f32>) -> VsOut {
    var o: VsOut;
    let p = pos / screen.size * 2.0 - 1.0;
    o.pos = vec4<f32>(p.x, -p.y, 0.0, 1.0);
    o.uv = uv;
    o.color = color;
    return o;
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    var c = in.color * textureSample(tex, samp, in.uv);
    if screen.srgb > 0.5 {
        c = vec4<f32>(to_linear(c.rgb), c.a);
    }
    return c;
}
"#;

const VERTEX_SIZE: u64 = std::mem::size_of::<Vertex>() as u64;

/// Draws frames with wgpu. See the [module docs](self).
pub struct Renderer {
    pub mesh: Mesh,
    pipeline: w::RenderPipeline,
    bind_group: w::BindGroup,
    atlas: w::Texture,
    uniform: w::Buffer,
    vertices: w::Buffer,
    indices: w::Buffer,
    srgb: bool,
    /// Target size of the prepared frame, device pixels.
    size: (u32, u32),
    /// Fingerprint of the prepared frame, `None` before the first one.
    shown: Option<u64>,
    bytes: Vec<u8>,
}

impl Renderer {
    /// A renderer for render passes whose color target has `format` and
    /// `samples` samples per pixel (1 without multisampling).
    pub fn new(device: &w::Device, format: w::TextureFormat, samples: u32) -> Renderer {
        let shader =
            device.create_shader_module(w::ShaderModuleDescriptor { label: Some("drazui"), source: w::ShaderSource::Wgsl(SHADER.into()) });
        let atlas = device.create_texture(&w::TextureDescriptor {
            label: Some("drazui atlas"),
            size: w::Extent3d { width: ATLAS_SIZE as u32, height: ATLAS_SIZE as u32, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: w::TextureDimension::D2,
            format: w::TextureFormat::Rgba8Unorm,
            usage: w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let sampler = device.create_sampler(&w::SamplerDescriptor {
            label: Some("drazui"),
            mag_filter: w::FilterMode::Nearest,
            min_filter: w::FilterMode::Nearest,
            ..Default::default()
        });
        let uniform = device.create_buffer(&w::BufferDescriptor {
            label: Some("drazui screen"),
            size: 16,
            usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let entry = |binding, visibility, ty| w::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let layout = device.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
            label: Some("drazui"),
            entries: &[
                entry(
                    0,
                    w::ShaderStages::VERTEX_FRAGMENT,
                    w::BindingType::Buffer { ty: w::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                ),
                entry(
                    1,
                    w::ShaderStages::FRAGMENT,
                    w::BindingType::Texture {
                        sample_type: w::TextureSampleType::Float { filterable: true },
                        view_dimension: w::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(2, w::ShaderStages::FRAGMENT, w::BindingType::Sampler(w::SamplerBindingType::Filtering)),
            ],
        });
        let view = atlas.create_view(&w::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&w::BindGroupDescriptor {
            label: Some("drazui"),
            layout: &layout,
            entries: &[
                w::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                w::BindGroupEntry { binding: 1, resource: w::BindingResource::TextureView(&view) },
                w::BindGroupEntry { binding: 2, resource: w::BindingResource::Sampler(&sampler) },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&w::PipelineLayoutDescriptor {
            label: Some("drazui"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let attributes = w::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4];
        let pipeline = device.create_render_pipeline(&w::RenderPipelineDescriptor {
            label: Some("drazui"),
            layout: Some(&pipeline_layout),
            vertex: w::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(w::VertexBufferLayout {
                    array_stride: VERTEX_SIZE,
                    step_mode: w::VertexStepMode::Vertex,
                    attributes: &attributes,
                })],
            },
            primitive: w::PrimitiveState::default(),
            depth_stencil: None,
            multisample: w::MultisampleState { count: samples, ..Default::default() },
            fragment: Some(w::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(w::ColorTargetState {
                    format,
                    blend: Some(w::BlendState::ALPHA_BLENDING),
                    write_mask: w::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Renderer {
            mesh: Mesh::new(),
            pipeline,
            bind_group,
            atlas,
            uniform,
            vertices: buffer(device, "drazui vertices", w::BufferUsages::VERTEX, 4096 * VERTEX_SIZE),
            indices: buffer(device, "drazui indices", w::BufferUsages::INDEX, 6144 * 4),
            srgb: format.is_srgb(),
            size: (0, 0),
            shown: None,
            bytes: Vec::new(),
        }
    }

    /// Builds the mesh of the last finished frame of `ui` and uploads it.
    /// Call it before the render pass begins; `width` x `height` is the size
    /// of the pass target in device pixels (the same size given to `ui.begin`).
    pub fn prepare(&mut self, device: &w::Device, queue: &w::Queue, ui: &Ui, width: u32, height: u32) {
        self.shown = Some(crate::ui::fingerprint(ui));
        self.upload(device, queue, ui, width, height);
    }

    /// Like [`prepare`](Renderer::prepare), but does nothing and returns false
    /// when the frame would look exactly like the prepared one: same draw
    /// list, font and target size. Then the application can skip rendering and
    /// presenting altogether, unless its own viewport content changed (the
    /// prepared mesh stays valid for [`render`](Renderer::render)).
    pub fn prepare_if_changed(&mut self, device: &w::Device, queue: &w::Queue, ui: &Ui, width: u32, height: u32) -> bool {
        let print = crate::ui::fingerprint(ui);
        if self.shown == Some(print) && self.size == (width, height) {
            return false;
        }
        self.shown = Some(print);
        self.upload(device, queue, ui, width, height);
        true
    }

    fn upload(&mut self, device: &w::Device, queue: &w::Queue, ui: &Ui, width: u32, height: u32) {
        self.size = (width, height);
        self.mesh.build(ui, width as f32, height as f32);
        let mesh = &mut self.mesh;
        if mesh.atlas.dirty {
            let size = w::Extent3d { width: ATLAS_SIZE as u32, height: ATLAS_SIZE as u32, depth_or_array_layers: 1 };
            queue.write_texture(
                self.atlas.as_image_copy(),
                &mesh.atlas.pixels,
                w::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(ATLAS_SIZE as u32 * 4), rows_per_image: None },
                size,
            );
            mesh.atlas.dirty = false;
        }
        let screen = [width as f32, height as f32, if self.srgb { 1.0 } else { 0.0 }, 0.0];
        self.bytes.clear();
        self.bytes.extend(screen.iter().flat_map(|f| f.to_ne_bytes()));
        queue.write_buffer(&self.uniform, 0, &self.bytes);

        self.bytes.clear();
        for v in &mesh.vertices {
            self.bytes.extend(v.pos.iter().chain(&v.uv).chain(&v.color).flat_map(|f| f.to_ne_bytes()));
        }
        upload(device, queue, &mut self.vertices, "drazui vertices", w::BufferUsages::VERTEX, &self.bytes);
        self.bytes.clear();
        self.bytes.extend(mesh.indices.iter().flat_map(|i| i.to_ne_bytes()));
        upload(device, queue, &mut self.indices, "drazui indices", w::BufferUsages::INDEX, &self.bytes);
    }

    /// Draws the prepared frame into `pass`. At each viewport,
    /// `paint(layer, pass)` draws its content: the scissor rectangle is set to
    /// `layer.rect`, and the pipeline, bind groups, buffers, scissor and
    /// viewport the callback sets are reset afterwards. Empty viewports
    /// (fully clipped) are skipped.
    pub fn render(&self, pass: &mut w::RenderPass<'_>, mut paint: impl FnMut(&ViewportLayer, &mut w::RenderPass<'_>)) {
        let (tw, th) = self.size;
        let mesh = &self.mesh;
        let mut layers = mesh.layers.iter().peekable();
        let mut bound = false;
        for (i, b) in mesh.batches.iter().enumerate() {
            while let Some((_, layer)) = layers.next_if(|(at, _)| *at <= i) {
                bound &= !self.paint(pass, layer, &mut paint);
            }
            let Some([x, y, cw, ch]) = scissor(b.clip, tw, th) else { continue };
            if !bound {
                pass.set_viewport(0.0, 0.0, tw as f32, th as f32, 0.0, 1.0);
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &self.bind_group, &[]);
                pass.set_vertex_buffer(0, self.vertices.slice(..));
                pass.set_index_buffer(self.indices.slice(..), w::IndexFormat::Uint32);
                bound = true;
            }
            pass.set_scissor_rect(x, y, cw, ch);
            pass.draw_indexed(b.start as u32..(b.start + b.count) as u32, 0, 0..1);
        }
        for (_, layer) in layers {
            self.paint(pass, layer, &mut paint);
        }
        if tw > 0 && th > 0 {
            pass.set_scissor_rect(0, 0, tw, th);
        }
    }

    /// Runs the callback for one layer. Returns true if it ran (so the
    /// pass state must be set again).
    fn paint(
        &self,
        pass: &mut w::RenderPass<'_>,
        layer: &ViewportLayer,
        paint: &mut impl FnMut(&ViewportLayer, &mut w::RenderPass<'_>),
    ) -> bool {
        let Some([x, y, cw, ch]) = scissor(layer.rect, self.size.0, self.size.1) else { return false };
        pass.set_scissor_rect(x, y, cw, ch);
        paint(layer, pass);
        true
    }
}

/// `r` as a scissor rectangle inside a `tw` x `th` target, `None` if empty.
fn scissor(r: crate::Rect, tw: u32, th: u32) -> Option<[u32; 4]> {
    let x0 = (r.x.max(0.0) as u32).min(tw);
    let y0 = (r.y.max(0.0) as u32).min(th);
    let x1 = (r.right().max(0.0).ceil() as u32).min(tw);
    let y1 = (r.bottom().max(0.0).ceil() as u32).min(th);
    (x1 > x0 && y1 > y0).then_some([x0, y0, x1 - x0, y1 - y0])
}

fn buffer(device: &w::Device, label: &str, usage: w::BufferUsages, size: u64) -> w::Buffer {
    device.create_buffer(&w::BufferDescriptor {
        label: Some(label),
        size,
        usage: usage | w::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Writes `data` to `buf`, replacing it with a bigger one when it does not fit.
fn upload(device: &w::Device, queue: &w::Queue, buf: &mut w::Buffer, label: &str, usage: w::BufferUsages, data: &[u8]) {
    let len = data.len() as u64;
    if len > buf.size() {
        *buf = buffer(device, label, usage, len.next_power_of_two());
    }
    if len > 0 {
        queue.write_buffer(buf, 0, data);
    }
}
