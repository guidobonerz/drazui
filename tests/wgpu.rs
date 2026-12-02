//! Renders a frame offscreen with the wgpu renderer and compares it with the
//! software renderer. Skipped (with a note) when no GPU adapter is available.
#![cfg(feature = "wgpu")]

use drazui::soft::Canvas;
use drazui::wgpu::{wgpu as w, Renderer};
use drazui::*;

const W: u32 = 320;
const H: u32 = 200;
const RED: [u8; 4] = [255, 0, 0, 255];

/// Fills the scissor rectangle with red: stands in for an application's
/// viewport content.
const FILL: &str = r#"
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    return vec4<f32>(p, 0.0, 1.0);
}
@fragment fn fs() -> @location(0) vec4<f32> { return vec4<f32>(1.0, 0.0, 0.0, 1.0); }
"#;

fn gpu() -> Option<(w::Device, w::Queue)> {
    let instance = w::Instance::new(w::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = [false, true].into_iter().find_map(|fallback| {
        let opts = w::RequestAdapterOptions { force_fallback_adapter: fallback, ..Default::default() };
        pollster::block_on(instance.request_adapter(&opts)).ok()
    })?;
    eprintln!("adapter: {:?}", adapter.get_info().name);
    pollster::block_on(adapter.request_device(&w::DeviceDescriptor::default())).ok()
}

/// A menubar whose open menu drops over a viewport.
fn frame(ui: &mut Ui) {
    let build = |ui: &mut Ui| {
        ui.menubar(|ui| {
            ui.menu("File", |ui| {
                for item in ["Open", "Save", "Export", "Print", "Close", "Quit"] {
                    ui.menu_item(item);
                }
            });
        });
        ui.dock(Side::Top, 30.0, |ui| ui.label("Tools"));
        ui.viewport("canvas");
    };
    ui.input.mouse = vec2(5.0, 5.0);
    for down in [false, true, false, false] {
        ui.input.down = down;
        ui.begin(W as f32, H as f32);
        build(ui);
        ui.end();
    }
}

fn render_wgpu(device: &w::Device, queue: &w::Queue, ui: &Ui) -> Vec<u8> {
    let format = w::TextureFormat::Rgba8Unorm;
    let target = device.create_texture(&w::TextureDescriptor {
        label: None,
        size: w::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: w::TextureDimension::D2,
        format,
        usage: w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&Default::default());
    let shader = device.create_shader_module(w::ShaderModuleDescriptor { label: None, source: w::ShaderSource::Wgsl(FILL.into()) });
    let fill = device.create_render_pipeline(&w::RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: w::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(w::FragmentState {
            module: &shader,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(format.into())],
        }),
        multiview_mask: None,
        cache: None,
    });

    let mut renderer = Renderer::new(device, format, 1);
    renderer.prepare(device, queue, ui, W, H);
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut layers = Vec::new();
    {
        let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(w::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: w::Operations { load: w::LoadOp::Clear(w::Color::BLACK), store: w::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        renderer.render(&mut pass, |layer, pass| {
            layers.push(*layer);
            pass.set_pipeline(&fill);
            pass.draw(0..3, 0..1);
        });
    }
    assert_eq!(layers, ui.viewport_layers(), "paint runs once per viewport");

    let row = W * 4; // 1280, a multiple of 256
    let readback = device.create_buffer(&w::BufferDescriptor {
        label: None,
        size: (row * H) as u64,
        usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        w::TexelCopyBufferInfo {
            buffer: &readback,
            layout: w::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
        },
        w::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
    );
    queue.submit([encoder.finish()]);
    readback.slice(..).map_async(w::MapMode::Read, |r| r.expect("map"));
    device.poll(w::PollType::Wait { submission_index: None, timeout: None }).expect("poll");
    let pixels = readback.slice(..).get_mapped_range().expect("mapped").to_vec();
    pixels
}

fn render_soft(ui: &Ui) -> Vec<u8> {
    let mut canvas = Canvas::new(W as usize, H as usize);
    canvas.render_with(ui, |layer, px, stride| {
        let r = layer.rect;
        for y in r.y as usize..(r.y + r.h) as usize {
            px[y * stride + r.x as usize..y * stride + (r.x + r.w) as usize].fill(0xff0000);
        }
    });
    canvas.buf.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect()
}

#[test]
fn wgpu_matches_the_software_renderer() {
    let Some((device, queue)) = gpu() else {
        eprintln!("skipped: no wgpu adapter");
        return;
    };
    let mut ui = Ui::with_bitmap_font();
    frame(&mut ui);
    assert_eq!(ui.viewport_layers().len(), 1);
    let gpu = render_wgpu(&device, &queue, &ui);
    let soft = render_soft(&ui);

    let px = |img: &[u8], x: u32, y: u32| -> [u8; 4] {
        let i = ((y * W + x) * 4) as usize;
        img[i..i + 4].try_into().unwrap()
    };
    // the viewport content is visible, the open menu covers part of it
    let r = ui.viewport_layers()[0].rect;
    assert_eq!(px(&gpu, (r.right() - 5.0) as u32, (r.bottom() - 5.0) as u32), RED);
    let quit = ui
        .draws()
        .find_map(|d| match d {
            Draw::Text { pos, text: "Quit", .. } => Some(pos),
            _ => None,
        })
        .unwrap();
    assert!(r.contains(quit), "menu over the viewport");
    assert_ne!(px(&gpu, quit.x as u32 - 2, quit.y as u32), RED);

    let differ = gpu.chunks(4).zip(soft.chunks(4)).filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 2)).count();
    eprintln!("{differ} of {} pixels differ from the software renderer", W * H);
    assert!(differ * 1000 < (W * H) as usize, "{differ} of {} pixels differ from the software renderer", W * H);
}

#[test]
fn prepare_if_changed_skips_identical_frames() {
    let Some((device, queue)) = gpu() else {
        eprintln!("skipped: no wgpu adapter");
        return;
    };
    let mut ui = Ui::with_bitmap_font();
    let mut renderer = Renderer::new(&device, w::TextureFormat::Rgba8Unorm, 1);
    let frame = |ui: &mut Ui, mouse: Vec2| {
        ui.input.mouse = mouse;
        ui.begin(W as f32, H as f32);
        ui.button("Button");
        ui.label("Label");
        ui.end();
    };
    let away = vec2(300.0, 190.0);
    frame(&mut ui, away);
    assert!(renderer.prepare_if_changed(&device, &queue, &ui, W, H), "first frame");
    frame(&mut ui, away);
    assert!(!renderer.prepare_if_changed(&device, &queue, &ui, W, H), "nothing changed");
    frame(&mut ui, vec2(310.0, 180.0));
    assert!(!renderer.prepare_if_changed(&device, &queue, &ui, W, H), "mouse moved over empty space");
    frame(&mut ui, vec2(10.0, 8.0));
    assert!(renderer.prepare_if_changed(&device, &queue, &ui, W, H), "hover highlight");
    assert!(renderer.prepare_if_changed(&device, &queue, &ui, W, H + 10), "target resized");
    renderer.prepare(&device, &queue, &ui, W, H);
    assert!(!renderer.prepare_if_changed(&device, &queue, &ui, W, H), "prepare records the frame too");
}
