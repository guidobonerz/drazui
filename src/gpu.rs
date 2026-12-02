//! Hardware-accelerated renderer.
//!
//! [`Mesh`] turns a frame into textured triangles plus a glyph [`Atlas`]; that
//! part is API-independent and can feed any GPU API. [`Renderer`] draws it
//! with OpenGL through [miniquad](https://docs.rs/miniquad): one vertex
//! buffer, one texture and one draw call per clip rectangle.

use miniquad::*;

#[cfg(feature = "ttf")]
pub use crate::font::Font;
pub use crate::mesh::{Atlas, Batch, Mesh, Vertex, ATLAS_SIZE};
use crate::Ui;

const VERTEX: &str = "#version 100
attribute vec2 in_pos;
attribute vec2 in_uv;
attribute vec4 in_color;
uniform vec2 screen;
varying mediump vec2 uv;
varying lowp vec4 color;
void main() {
    vec2 p = in_pos / screen * 2.0 - 1.0;
    gl_Position = vec4(p.x, -p.y, 0.0, 1.0);
    uv = in_uv;
    color = in_color;
}";

const FRAGMENT: &str = "#version 100
varying mediump vec2 uv;
varying lowp vec4 color;
uniform sampler2D tex;
void main() {
    gl_FragColor = color * texture2D(tex, uv);
}";

/// Draws frames with OpenGL through miniquad.
///
/// ```ignore
/// // setup
/// let mut ctx = miniquad::window::new_rendering_backend();
/// let mut renderer = drazui::gpu::Renderer::new(&mut *ctx);
/// // every frame, after ui.end()
/// let (w, h) = miniquad::window::screen_size();
/// ctx.begin_default_pass(Default::default());
/// renderer.render(&mut *ctx, &ui, w, h);
/// ctx.end_render_pass();
/// ctx.commit_frame();
/// ```
pub struct Renderer {
    pub mesh: Mesh,
    pipeline: Pipeline,
    bindings: Bindings,
    vertex_cap: usize,
    index_cap: usize,
}

impl Renderer {
    pub fn new(ctx: &mut dyn RenderingBackend) -> Renderer {
        let mesh = Mesh::new();
        let texture = ctx.new_texture_from_rgba8(ATLAS_SIZE as u16, ATLAS_SIZE as u16, &mesh.atlas.pixels);
        ctx.texture_set_filter(texture, FilterMode::Nearest, MipmapFilterMode::None);
        let (vertex_cap, index_cap) = (4096, 6144);
        let bindings = Bindings {
            vertex_buffers: vec![ctx.new_buffer(BufferType::VertexBuffer, BufferUsage::Stream, BufferSource::empty::<Vertex>(vertex_cap))],
            index_buffer: ctx.new_buffer(BufferType::IndexBuffer, BufferUsage::Stream, BufferSource::empty::<u32>(index_cap)),
            images: vec![texture],
        };
        let meta = ShaderMeta {
            images: vec!["tex".to_string()],
            uniforms: UniformBlockLayout { uniforms: vec![UniformDesc::new("screen", UniformType::Float2)] },
        };
        let shader = ctx.new_shader(ShaderSource::Glsl { vertex: VERTEX, fragment: FRAGMENT }, meta).expect("drazui shader");
        let pipeline = ctx.new_pipeline(
            &[BufferLayout::default()],
            &[
                VertexAttribute::new("in_pos", VertexFormat::Float2),
                VertexAttribute::new("in_uv", VertexFormat::Float2),
                VertexAttribute::new("in_color", VertexFormat::Float4),
            ],
            shader,
            PipelineParams {
                color_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::Value(BlendValue::SourceAlpha),
                    BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
                )),
                ..Default::default()
            },
        );
        Renderer { mesh, pipeline, bindings, vertex_cap, index_cap }
    }

    /// Draws the last finished frame of `ui`. Call inside a render pass whose
    /// target is `width` x `height` pixels (the same size given to `ui.begin`).
    pub fn render(&mut self, ctx: &mut dyn RenderingBackend, ui: &Ui, width: f32, height: f32) {
        self.mesh.build(ui, width, height);
        let mesh = &mut self.mesh;
        if mesh.atlas.dirty {
            ctx.texture_update(self.bindings.images[0], &mesh.atlas.pixels);
            mesh.atlas.dirty = false;
        }
        // grow the buffers when the frame does not fit
        if mesh.vertices.len() > self.vertex_cap {
            self.vertex_cap = mesh.vertices.len().next_power_of_two();
            ctx.delete_buffer(self.bindings.vertex_buffers[0]);
            self.bindings.vertex_buffers[0] =
                ctx.new_buffer(BufferType::VertexBuffer, BufferUsage::Stream, BufferSource::empty::<Vertex>(self.vertex_cap));
        }
        if mesh.indices.len() > self.index_cap {
            self.index_cap = mesh.indices.len().next_power_of_two();
            ctx.delete_buffer(self.bindings.index_buffer);
            self.bindings.index_buffer =
                ctx.new_buffer(BufferType::IndexBuffer, BufferUsage::Stream, BufferSource::empty::<u32>(self.index_cap));
        }
        if mesh.batches.is_empty() {
            return;
        }
        ctx.buffer_update(self.bindings.vertex_buffers[0], BufferSource::slice(&mesh.vertices));
        ctx.buffer_update(self.bindings.index_buffer, BufferSource::slice(&mesh.indices));
        ctx.apply_pipeline(&self.pipeline);
        ctx.apply_bindings(&self.bindings);
        ctx.apply_uniforms(UniformsSource::table(&[width, height]));
        for b in &mesh.batches {
            // GL scissor rectangles have their origin at the bottom-left
            let c = b.clip;
            ctx.apply_scissor_rect(c.x as i32, (height - c.bottom()) as i32, c.w as i32, c.h as i32);
            ctx.draw(b.start as i32, b.count as i32, 1);
        }
        ctx.apply_scissor_rect(0, 0, width as i32, height as i32);
    }
}
