//! Window loop shared by the examples.
//!
//! Default: minifb window + software renderer.
//! With `--features gpu`: miniquad window + OpenGL renderer.
//! With `--features wgpu`: winit window + wgpu renderer (preferred over `gpu`).
//!
//! Command line options handled here:
//!   --font <file> [size]          use another .ttf/.otf/.woff font
//!   --bitmap                      use the 8x8 bitmap font
//!   --soft                        software renderer even if a GPU feature is on
//!   --gl                          miniquad (OpenGL) even if the wgpu feature is on
//!   --shot <out.png> [steps]...   render one 960x600 image without a visible
//!                                 UI loop; steps are `x y` (click at device
//!                                 pixel), `rx y` (right click) or `t:text`

use drazui::soft::Canvas;
use drazui::*;
use std::sync::mpsc;

const SIZE: (usize, usize) = (960, 600);

/// Opens a window and calls `build` once per frame between `begin` and `end`.
pub fn run(title: &str, mut ui: Ui, build: impl FnMut(&mut Ui) + 'static) {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(i) = args.iter().position(|a| a == "--font") {
        let path = args.get(i + 1).expect("--font <file> [size]").clone();
        let size = args.get(i + 2).and_then(|s| s.parse().ok());
        args.drain(i..(i + 2 + size.is_some() as usize).min(args.len()));
        load_font(&mut ui, &path);
        ui.theme.font_size = size.unwrap_or(11.0);
    }
    if let Some(i) = args.iter().position(|a| a == "--bitmap") {
        args.remove(i);
        #[cfg(feature = "ttf")]
        ui.set_font(None);
        ui.theme.font_size = 8.0;
    }
    let soft = args.iter().position(|a| a == "--soft").map(|i| args.remove(i)).is_some();
    let gl = args.iter().position(|a| a == "--gl").map(|i| args.remove(i)).is_some();
    let shot = (args.first().map(String::as_str) == Some("--shot")).then(|| args[1..].to_vec());

    #[cfg(feature = "wgpu")]
    if !soft && !gl {
        return wgpu::run(title, ui, build, shot);
    }
    #[cfg(feature = "gpu")]
    if !soft {
        return gpu::run(title, ui, build, shot);
    }
    let _ = gl;
    let _ = soft;
    run_soft(title, ui, build, shot);
}

#[cfg(feature = "ttf")]
fn load_font(ui: &mut Ui, path: &str) {
    let font = drazui::soft::Font::open(path).unwrap_or_else(|e| panic!("{e}"));
    ui.set_font(Some(font));
}

#[cfg(not(feature = "ttf"))]
fn load_font(_: &mut Ui, _: &str) {
    panic!("--font needs the ttf feature");
}

/// Runs the scripted `--shot` steps, calling `frame` for every UI frame.
fn script(ui: &mut Ui, steps: &[String], frame: &mut dyn FnMut(&mut Ui)) {
    frame(ui);
    let mut steps = steps.iter();
    while let Some(step) = steps.next() {
        if let Some(text) = step.strip_prefix("t:") {
            ui.input.text.push_str(text);
            frame(ui);
        } else {
            let right = step.starts_with('r');
            let y = steps.next().expect("click needs x and y");
            ui.input.mouse = vec2(step.trim_start_matches('r').parse().expect("x"), y.parse().expect("y"));
            for down in [false, true, false] {
                ui.input.down = down && !right;
                ui.input.right = down && right;
                frame(ui);
            }
        }
    }
    frame(ui);
    frame(ui);
}

// ---- software renderer + minifb ---------------------------------------------

/// Display scaling factor (1.5 at 150 %). minifb does not declare the process
/// DPI-aware; Windows would then render the window at 96 dpi and stretch it,
/// which blurs everything. Declaring awareness here turns that off.
#[cfg(windows)]
fn dpi_scale() -> f32 {
    #[link(name = "user32")]
    extern "system" {
        fn SetProcessDPIAware() -> i32;
        fn GetDpiForSystem() -> u32;
    }
    // SAFETY: plain Win32 calls without arguments.
    unsafe {
        SetProcessDPIAware();
        GetDpiForSystem() as f32 / 96.0
    }
}

#[cfg(not(windows))]
fn dpi_scale() -> f32 {
    1.0
}

/// System clipboard for the minifb window, which has no clipboard API.
#[cfg(windows)]
mod clip {
    use std::ffi::c_void;
    use std::ptr::null_mut;

    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(owner: *mut c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn GetClipboardData(format: u32) -> *mut c_void;
        fn SetClipboardData(format: u32, mem: *mut c_void) -> *mut c_void;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
        fn GlobalLock(mem: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(mem: *mut c_void) -> i32;
        fn GlobalFree(mem: *mut c_void) -> *mut c_void;
    }
    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 2;

    pub fn get() -> Option<String> {
        // SAFETY: the handle is only read while locked and the clipboard is
        // open; CF_UNICODETEXT data is a NUL-terminated UTF-16 string.
        unsafe {
            if OpenClipboard(null_mut()) == 0 {
                return None;
            }
            let mut text = None;
            let mem = GetClipboardData(CF_UNICODETEXT);
            if !mem.is_null() {
                let p = GlobalLock(mem) as *const u16;
                if !p.is_null() {
                    let len = (0..).take_while(|&i| *p.add(i) != 0).count();
                    text = Some(String::from_utf16_lossy(std::slice::from_raw_parts(p, len)));
                    GlobalUnlock(mem);
                }
            }
            CloseClipboard();
            text
        }
    }

    pub fn set(text: &str) {
        let wide: Vec<u16> = text.replace('\n', "\r\n").encode_utf16().chain([0]).collect();
        // SAFETY: the block is large enough for `wide`; the clipboard owns it
        // once SetClipboardData succeeds, otherwise it is freed here.
        unsafe {
            if OpenClipboard(null_mut()) == 0 {
                return;
            }
            EmptyClipboard();
            let mem = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2);
            if !mem.is_null() {
                let p = GlobalLock(mem) as *mut u16;
                if p.is_null() {
                    GlobalFree(mem);
                } else {
                    std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
                    GlobalUnlock(mem);
                    if SetClipboardData(CF_UNICODETEXT, mem).is_null() {
                        GlobalFree(mem);
                    }
                }
            }
            CloseClipboard();
        }
    }
}

/// Elsewhere copy and paste stay inside the application.
#[cfg(not(windows))]
mod clip {
    pub fn get() -> Option<String> {
        None
    }
    pub fn set(_: &str) {}
}

struct Chars(mpsc::Sender<u32>);

impl minifb::InputCallback for Chars {
    fn add_char(&mut self, c: u32) {
        let _ = self.0.send(c);
    }
}

fn run_soft(title: &str, mut ui: Ui, mut build: impl FnMut(&mut Ui), shot: Option<Vec<String>>) {
    let (mut w, mut h) = SIZE;
    let mut canvas = Canvas::new(w, h);
    let mut frame = |ui: &mut Ui, canvas: &mut Canvas| {
        ui.begin(canvas.w as f32, canvas.h as f32);
        build(ui);
        ui.end();
        canvas.render(ui);
    };
    if let Some(args) = shot {
        script(&mut ui, &args[1..], &mut |ui| frame(ui, &mut canvas));
        return std::fs::write(&args[0], png(canvas.w, canvas.h, &canvas.buf)).expect("write png");
    }

    // Pixels must reach the screen 1:1, so the window grows with the display
    // scaling instead of being stretched by the system.
    let k = dpi_scale();
    (w, h) = ((w as f32 * k) as usize, (h as f32 * k) as usize);
    canvas.resize(w, h);
    let opts = minifb::WindowOptions { resize: true, ..Default::default() };
    let mut window = minifb::Window::new(title, w, h, opts).expect("window");
    window.set_target_fps(60);
    let (tx, rx) = mpsc::channel();
    window.set_input_callback(Box::new(Chars(tx)));

    let mut last_frame = std::time::Instant::now();
    while window.is_open() {
        (w, h) = window.get_size();
        if w == 0 || h == 0 {
            window.update();
            continue;
        }
        canvas.resize(w, h);
        if let Some((x, y)) = window.get_mouse_pos(minifb::MouseMode::Pass) {
            ui.input.mouse = vec2(x, y);
        }
        ui.input.down = window.get_mouse_down(minifb::MouseButton::Left);
        ui.input.right = window.get_mouse_down(minifb::MouseButton::Right);
        ui.input.middle = window.get_mouse_down(minifb::MouseButton::Middle);
        ui.input.dt = last_frame.elapsed().as_secs_f32();
        last_frame = std::time::Instant::now();
        if let Some((x, y)) = window.get_scroll_wheel() {
            // wheel units differ per platform, so only the direction is used
            let dir = |v: f32| if v == 0.0 { 0.0 } else { v.signum() };
            ui.input.scroll = vec2(dir(x), dir(y));
        }
        use minifb::Key as K;
        let ctrl = window.is_key_down(K::LeftCtrl) || window.is_key_down(K::RightCtrl);
        ui.input.ctrl = ctrl;
        ui.input.shift = window.is_key_down(K::LeftShift) || window.is_key_down(K::RightShift);
        ui.input.alt = window.is_key_down(K::LeftAlt) || window.is_key_down(K::RightAlt);
        ui.input.meta = window.is_key_down(K::LeftSuper) || window.is_key_down(K::RightSuper);
        for k in window.get_keys_pressed(minifb::KeyRepeat::Yes) {
            let editing = ctrl && matches!(k, K::A | K::C | K::X | K::V);
            if let Some(key) = minifb_extra_key(k).filter(|_| !editing) {
                ui.input.keys.push(key);
                continue;
            }
            ui.input.keys.push(match k {
                K::A if ctrl => Key::SelectAll,
                K::C if ctrl => Key::Copy,
                K::X if ctrl => Key::Cut,
                K::V if ctrl => {
                    if let Some(text) = clip::get() {
                        ui.clipboard = text;
                    }
                    Key::Paste
                }
                K::Left => Key::Left,
                K::Right => Key::Right,
                K::Up => Key::Up,
                K::Down => Key::Down,
                K::PageUp => Key::PageUp,
                K::PageDown => Key::PageDown,
                K::Home => Key::Home,
                K::End => Key::End,
                K::Backspace => Key::Backspace,
                K::Delete => Key::Delete,
                K::Enter => Key::Enter,
                K::Escape => Key::Escape,
                _ => continue,
            });
        }
        ui.input.text.extend(rx.try_iter().filter_map(char::from_u32));

        frame(&mut ui, &mut canvas);
        if let Some(text) = ui.take_copied() {
            clip::set(text);
        }
        window.update_with_buffer(&canvas.buf, w, h).expect("present");
    }
}

/// `Key::Char` and `Key::F` for a minifb key; `None` for the keys handled in
/// the main match.
fn minifb_extra_key(k: minifb::Key) -> Option<Key> {
    use minifb::Key as K;
    let letters = [
        K::A, K::B, K::C, K::D, K::E, K::F, K::G, K::H, K::I, K::J, K::K, K::L, K::M,
        K::N, K::O, K::P, K::Q, K::R, K::S, K::T, K::U, K::V, K::W, K::X, K::Y, K::Z,
    ];
    let digits = [K::Key0, K::Key1, K::Key2, K::Key3, K::Key4, K::Key5, K::Key6, K::Key7, K::Key8, K::Key9];
    let fkeys = [K::F1, K::F2, K::F3, K::F4, K::F5, K::F6, K::F7, K::F8, K::F9, K::F10, K::F11, K::F12, K::F13, K::F14, K::F15];
    if let Some(i) = letters.iter().position(|&l| l == k) {
        return Some(Key::Char((b'a' + i as u8) as char));
    }
    if let Some(i) = digits.iter().position(|&d| d == k) {
        return Some(Key::Char((b'0' + i as u8) as char));
    }
    if let Some(i) = fkeys.iter().position(|&f| f == k) {
        return Some(Key::F(i as u8 + 1));
    }
    Some(Key::Char(match k {
        K::Space => ' ',
        K::Minus => '-',
        K::Equal => '=',
        K::Comma => ',',
        K::Period => '.',
        K::Slash => '/',
        K::Semicolon => ';',
        K::Apostrophe => '\'',
        K::LeftBracket => '[',
        K::RightBracket => ']',
        K::Backslash => '\\',
        K::Backquote => '`',
        _ => return None,
    }))
}

// ---- OpenGL renderer + miniquad ----------------------------------------------

#[cfg(feature = "gpu")]
mod gpu {
    use super::{png, script, SIZE};
    use drazui::gpu::Renderer;
    use drazui::{vec2, Key, Ui};
    use miniquad::*;

    struct Stage<B> {
        ctx: Box<dyn RenderingBackend>,
        renderer: Renderer,
        ui: Ui,
        build: B,
        shot: Option<Vec<String>>,
        last_frame: f64,
    }

    pub fn run(title: &str, ui: Ui, build: impl FnMut(&mut Ui) + 'static, shot: Option<Vec<String>>) {
        let conf = conf::Conf {
            window_title: title.to_owned(),
            window_width: SIZE.0 as i32,
            window_height: SIZE.1 as i32,
            high_dpi: true,
            ..Default::default()
        };
        miniquad::start(conf, move || {
            let mut ctx = window::new_rendering_backend();
            let renderer = Renderer::new(&mut *ctx);
            Box::new(Stage { ctx, renderer, ui, build, shot, last_frame: date::now() })
        });
    }

    /// `Key::Char` and `Key::F` for a miniquad key code.
    fn extra_key(k: KeyCode) -> Option<Key> {
        use KeyCode as K;
        let letters = [
            K::A, K::B, K::C, K::D, K::E, K::F, K::G, K::H, K::I, K::J, K::K, K::L, K::M,
            K::N, K::O, K::P, K::Q, K::R, K::S, K::T, K::U, K::V, K::W, K::X, K::Y, K::Z,
        ];
        let digits = [K::Key0, K::Key1, K::Key2, K::Key3, K::Key4, K::Key5, K::Key6, K::Key7, K::Key8, K::Key9];
        let fkeys = [
            K::F1, K::F2, K::F3, K::F4, K::F5, K::F6, K::F7, K::F8, K::F9, K::F10, K::F11, K::F12,
            K::F13, K::F14, K::F15, K::F16, K::F17, K::F18, K::F19, K::F20, K::F21, K::F22, K::F23, K::F24,
        ];
        if let Some(i) = letters.iter().position(|&l| l == k) {
            return Some(Key::Char((b'a' + i as u8) as char));
        }
        if let Some(i) = digits.iter().position(|&d| d == k) {
            return Some(Key::Char((b'0' + i as u8) as char));
        }
        if let Some(i) = fkeys.iter().position(|&f| f == k) {
            return Some(Key::F(i as u8 + 1));
        }
        Some(Key::Char(match k {
            K::Space => ' ',
            K::Minus => '-',
            K::Equal => '=',
            K::Comma => ',',
            K::Period => '.',
            K::Slash => '/',
            K::Semicolon => ';',
            K::Apostrophe => '\'',
            K::LeftBracket => '[',
            K::RightBracket => ']',
            K::Backslash => '\\',
            K::GraveAccent => '`',
            _ => return None,
        }))
    }

    impl<B: FnMut(&mut Ui)> Stage<B> {
        fn set_mods(&mut self, mods: KeyMods) {
            let input = &mut self.ui.input;
            (input.shift, input.ctrl, input.alt, input.meta) = (mods.shift, mods.ctrl, mods.alt, mods.logo);
        }

        /// Renders into an offscreen texture, reads it back and saves it.
        fn screenshot(&mut self, args: &[String]) {
            let (w, h) = SIZE;
            let Stage { ctx, renderer, ui, build, .. } = self;
            script(ui, &args[1..], &mut |ui| {
                ui.begin(w as f32, h as f32);
                build(ui);
                ui.end();
            });
            let params = TextureParams { width: w as u32, height: h as u32, format: TextureFormat::RGBA8, ..Default::default() };
            let target = ctx.new_render_texture(params);
            let pass = ctx.new_render_pass(target, None);
            ctx.begin_pass(Some(pass), PassAction::clear_color(0.0, 0.0, 0.0, 1.0));
            renderer.render(&mut **ctx, ui, w as f32, h as f32);
            ctx.end_render_pass();
            let mut bytes = vec![0u8; w * h * 4];
            ctx.texture_read_pixels(target, &mut bytes);
            // GL rows are bottom-up
            let pixels: Vec<u32> = bytes
                .chunks(w * 4)
                .rev()
                .flat_map(|row| row.chunks(4).map(|p| (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32))
                .collect();
            std::fs::write(&args[0], png(w, h, &pixels)).expect("write png");
        }
    }

    impl<B: FnMut(&mut Ui)> EventHandler for Stage<B> {
        fn update(&mut self) {}

        fn draw(&mut self) {
            if let Some(args) = self.shot.take() {
                self.screenshot(&args);
                return window::order_quit();
            }
            let (w, h) = window::screen_size();
            let now = date::now();
            self.ui.input.dt = (now - self.last_frame) as f32;
            self.last_frame = now;

            self.ui.begin(w, h);
            (self.build)(&mut self.ui);
            self.ui.end();
            if let Some(text) = self.ui.take_copied() {
                window::clipboard_set(text);
            }

            self.ctx.begin_default_pass(PassAction::clear_color(0.0, 0.0, 0.0, 1.0));
            self.renderer.render(&mut *self.ctx, &self.ui, w, h);
            self.ctx.end_render_pass();
            self.ctx.commit_frame();
        }

        fn mouse_motion_event(&mut self, x: f32, y: f32) {
            self.ui.input.mouse = vec2(x, y);
        }

        fn mouse_button_down_event(&mut self, button: MouseButton, x: f32, y: f32) {
            self.ui.input.mouse = vec2(x, y);
            match button {
                MouseButton::Left => self.ui.input.down = true,
                MouseButton::Right => self.ui.input.right = true,
                MouseButton::Middle => self.ui.input.middle = true,
                _ => {}
            }
        }

        fn mouse_button_up_event(&mut self, button: MouseButton, _x: f32, _y: f32) {
            match button {
                MouseButton::Left => self.ui.input.down = false,
                MouseButton::Right => self.ui.input.right = false,
                MouseButton::Middle => self.ui.input.middle = false,
                _ => {}
            }
        }

        fn mouse_wheel_event(&mut self, x: f32, y: f32) {
            // wheel units differ per platform, so only the direction is used
            let dir = |v: f32| if v == 0.0 { 0.0 } else { v.signum() };
            self.ui.input.scroll = vec2(dir(x), dir(y));
        }

        fn char_event(&mut self, ch: char, mods: KeyMods, _repeat: bool) {
            if !ch.is_control() && !mods.ctrl {
                self.ui.input.text.push(ch);
            }
        }

        fn key_up_event(&mut self, _key: KeyCode, mods: KeyMods) {
            self.set_mods(mods);
        }

        fn key_down_event(&mut self, key: KeyCode, mods: KeyMods, _repeat: bool) {
            self.set_mods(mods);
            let editing = mods.ctrl && matches!(key, KeyCode::A | KeyCode::C | KeyCode::X | KeyCode::V);
            if let Some(k) = extra_key(key).filter(|_| !editing) {
                return self.ui.input.keys.push(k);
            }
            self.ui.input.keys.push(match key {
                KeyCode::A if mods.ctrl => Key::SelectAll,
                KeyCode::C if mods.ctrl => Key::Copy,
                KeyCode::X if mods.ctrl => Key::Cut,
                KeyCode::V if mods.ctrl => {
                    if let Some(text) = window::clipboard_get() {
                        self.ui.clipboard = text;
                    }
                    Key::Paste
                }
                KeyCode::Left => Key::Left,
                KeyCode::Right => Key::Right,
                KeyCode::Up => Key::Up,
                KeyCode::Down => Key::Down,
                KeyCode::PageUp => Key::PageUp,
                KeyCode::PageDown => Key::PageDown,
                KeyCode::Home => Key::Home,
                KeyCode::End => Key::End,
                KeyCode::Backspace => Key::Backspace,
                KeyCode::Delete => Key::Delete,
                KeyCode::Enter | KeyCode::KpEnter => Key::Enter,
                KeyCode::Escape => Key::Escape,
                _ => return,
            });
        }
    }
}

use drazui::soft::png;

// ---- wgpu renderer + winit ----------------------------------------------------

#[cfg(feature = "wgpu")]
mod wgpu {
    use super::{clip, png, script, SIZE};
    use drazui::wgpu::{wgpu as w, Renderer};
    use drazui::{vec2, Key, Ui};
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    use winit::application::ApplicationHandler;
    use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
    use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
    use winit::keyboard::{Key as WKey, KeyCode, NamedKey, PhysicalKey};
    use winit::window::{Window, WindowId};

    struct Gfx {
        window: Arc<Window>,
        surface: w::Surface<'static>,
        config: w::SurfaceConfiguration,
        device: w::Device,
        queue: w::Queue,
        renderer: Renderer,
    }

    struct App<B> {
        title: String,
        ui: Ui,
        build: B,
        gfx: Option<Gfx>,
        last_frame: Instant,
    }

    pub fn run(title: &str, ui: Ui, build: impl FnMut(&mut Ui) + 'static, shot: Option<Vec<String>>) {
        if let Some(args) = shot {
            return screenshot(ui, build, &args);
        }
        let event_loop = EventLoop::new().expect("event loop");
        let mut app = App { title: title.into(), ui, build, gfx: None, last_frame: Instant::now() };
        event_loop.run_app(&mut app).expect("run");
    }

    fn adapter(instance: &w::Instance, surface: Option<&w::Surface>) -> w::Adapter {
        let opts = w::RequestAdapterOptions { compatible_surface: surface, ..Default::default() };
        pollster::block_on(instance.request_adapter(&opts)).expect("no GPU adapter")
    }

    fn device(adapter: &w::Adapter) -> (w::Device, w::Queue) {
        pollster::block_on(adapter.request_device(&w::DeviceDescriptor::default())).expect("device")
    }

    /// Renders the scripted frames offscreen, without a window.
    fn screenshot(mut ui: Ui, mut build: impl FnMut(&mut Ui), args: &[String]) {
        let (wd, ht) = (SIZE.0 as u32, SIZE.1 as u32);
        script(&mut ui, &args[1..], &mut |ui| {
            ui.begin(wd as f32, ht as f32);
            build(ui);
            ui.end();
        });
        let instance = w::Instance::new(w::InstanceDescriptor::new_without_display_handle_from_env());
        let (device, queue) = device(&adapter(&instance, None));
        let format = w::TextureFormat::Rgba8Unorm;
        let size = w::Extent3d { width: wd, height: ht, depth_or_array_layers: 1 };
        let target = device.create_texture(&w::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: w::TextureDimension::D2,
            format,
            usage: w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let mut renderer = Renderer::new(&device, format, 1);
        renderer.prepare(&device, &queue, &ui, wd, ht);
        let mut encoder = device.create_command_encoder(&Default::default());
        let view = target.create_view(&Default::default());
        render_pass(&mut encoder, &view, &renderer);
        let row = (wd * 4).next_multiple_of(256);
        let readback = device.create_buffer(&w::BufferDescriptor {
            label: None,
            size: (row * ht) as u64,
            usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let layout = w::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None };
        encoder.copy_texture_to_buffer(target.as_image_copy(), w::TexelCopyBufferInfo { buffer: &readback, layout }, size);
        queue.submit([encoder.finish()]);
        readback.slice(..).map_async(w::MapMode::Read, |r| r.expect("map"));
        device.poll(w::PollType::Wait { submission_index: None, timeout: None }).expect("poll");
        let bytes = readback.slice(..).get_mapped_range().expect("mapped").to_vec();
        let pixels: Vec<u32> = bytes
            .chunks(row as usize)
            .flat_map(|r| r[..wd as usize * 4].chunks(4).map(|p| (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32))
            .collect();
        std::fs::write(&args[0], png(wd as usize, ht as usize, &pixels)).expect("write png");
    }

    /// One pass that clears `view` and draws the UI (no viewport content).
    fn render_pass(encoder: &mut w::CommandEncoder, view: &w::TextureView, renderer: &Renderer) {
        let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
            label: Some("ui"),
            color_attachments: &[Some(w::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: w::Operations { load: w::LoadOp::Clear(w::Color::BLACK), store: w::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        renderer.render(&mut pass, |_, _| {});
    }

    /// `Key::Char` (unshifted, lowercase) and `Key::F` for a physical key.
    fn char_key(code: KeyCode) -> Option<Key> {
        use KeyCode as K;
        let letters = [
            K::KeyA, K::KeyB, K::KeyC, K::KeyD, K::KeyE, K::KeyF, K::KeyG, K::KeyH, K::KeyI, K::KeyJ, K::KeyK, K::KeyL, K::KeyM,
            K::KeyN, K::KeyO, K::KeyP, K::KeyQ, K::KeyR, K::KeyS, K::KeyT, K::KeyU, K::KeyV, K::KeyW, K::KeyX, K::KeyY, K::KeyZ,
        ];
        let digits = [K::Digit0, K::Digit1, K::Digit2, K::Digit3, K::Digit4, K::Digit5, K::Digit6, K::Digit7, K::Digit8, K::Digit9];
        let fkeys = [
            K::F1, K::F2, K::F3, K::F4, K::F5, K::F6, K::F7, K::F8, K::F9, K::F10, K::F11, K::F12,
            K::F13, K::F14, K::F15, K::F16, K::F17, K::F18, K::F19, K::F20, K::F21, K::F22, K::F23, K::F24,
        ];
        if let Some(i) = letters.iter().position(|&l| l == code) {
            return Some(Key::Char((b'a' + i as u8) as char));
        }
        if let Some(i) = digits.iter().position(|&d| d == code) {
            return Some(Key::Char((b'0' + i as u8) as char));
        }
        if let Some(i) = fkeys.iter().position(|&f| f == code) {
            return Some(Key::F(i as u8 + 1));
        }
        Some(Key::Char(match code {
            K::Space => ' ',
            K::Minus => '-',
            K::Equal => '=',
            K::Comma => ',',
            K::Period => '.',
            K::Slash => '/',
            K::Semicolon => ';',
            K::Quote => '\'',
            K::BracketLeft => '[',
            K::BracketRight => ']',
            K::Backslash => '\\',
            K::Backquote => '`',
            _ => return None,
        }))
    }

    fn named_key(k: &WKey) -> Option<Key> {
        let WKey::Named(n) = k else { return None };
        Some(match n {
            NamedKey::ArrowLeft => Key::Left,
            NamedKey::ArrowRight => Key::Right,
            NamedKey::ArrowUp => Key::Up,
            NamedKey::ArrowDown => Key::Down,
            NamedKey::PageUp => Key::PageUp,
            NamedKey::PageDown => Key::PageDown,
            NamedKey::Home => Key::Home,
            NamedKey::End => Key::End,
            NamedKey::Backspace => Key::Backspace,
            NamedKey::Delete => Key::Delete,
            NamedKey::Enter => Key::Enter,
            NamedKey::Escape => Key::Escape,
            _ => return None,
        })
    }

    impl<B: FnMut(&mut Ui)> App<B> {
        fn redraw(&mut self) {
            let Some(g) = &mut self.gfx else { return };
            let now = Instant::now();
            self.ui.input.dt = (now - self.last_frame).as_secs_f32();
            self.last_frame = now;
            let (wd, ht) = (g.config.width, g.config.height);
            self.ui.begin(wd as f32, ht as f32);
            (self.build)(&mut self.ui);
            self.ui.end();
            if let Some(text) = self.ui.take_copied() {
                clip::set(text);
            }
            let frame = match g.surface.get_current_texture() {
                w::CurrentSurfaceTexture::Success(f) | w::CurrentSurfaceTexture::Suboptimal(f) => f,
                _ => {
                    g.surface.configure(&g.device, &g.config);
                    return g.window.request_redraw();
                }
            };
            g.renderer.prepare(&g.device, &g.queue, &self.ui, wd, ht);
            let mut encoder = g.device.create_command_encoder(&Default::default());
            let view = frame.texture.create_view(&Default::default());
            render_pass(&mut encoder, &view, &g.renderer);
            g.queue.submit([encoder.finish()]);
            g.window.pre_present_notify();
            g.queue.present(frame);
        }
    }

    impl<B: FnMut(&mut Ui)> ApplicationHandler for App<B> {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.gfx.is_some() {
                return;
            }
            let attrs = Window::default_attributes()
                .with_title(&self.title)
                .with_inner_size(winit::dpi::LogicalSize::new(SIZE.0 as f64, SIZE.1 as f64));
            let window = Arc::new(event_loop.create_window(attrs).expect("window"));
            let display = Box::new(event_loop.owned_display_handle());
            let instance = w::Instance::new(w::InstanceDescriptor::new_with_display_handle_from_env(display));
            let surface = instance.create_surface(window.clone()).expect("surface");
            let adapter = adapter(&instance, Some(&surface));
            let (device, queue) = device(&adapter);
            let caps = surface.get_capabilities(&adapter);
            let format = caps.formats.iter().copied().find(|f| !f.is_srgb()).unwrap_or(caps.formats[0]);
            let size = window.inner_size();
            let config = w::SurfaceConfiguration {
                usage: w::TextureUsages::RENDER_ATTACHMENT,
                format,
                width: size.width.max(1),
                height: size.height.max(1),
                present_mode: w::PresentMode::AutoVsync,
                desired_maximum_frame_latency: 2,
                alpha_mode: caps.alpha_modes[0],
                view_formats: vec![],
                color_space: w::SurfaceColorSpace::Auto,
            };
            surface.configure(&device, &config);
            let renderer = Renderer::new(&device, format, 1);
            eprintln!("wgpu: {} ({:?}), {format:?}", adapter.get_info().name, adapter.get_info().backend);
            self.gfx = Some(Gfx { window, surface, config, device, queue, renderer });
            // redraw at least every 100 ms, so toasts expire without input
            event_loop.set_control_flow(ControlFlow::wait_duration(Duration::from_millis(100)));
        }

        fn about_to_wait(&mut self, _: &ActiveEventLoop) {
            if let Some(g) = &self.gfx {
                g.window.request_redraw();
            }
        }

        fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
            let input = &mut self.ui.input;
            match event {
                WindowEvent::CloseRequested => event_loop.exit(),
                WindowEvent::Resized(size) => {
                    if let Some(g) = &mut self.gfx {
                        (g.config.width, g.config.height) = (size.width.max(1), size.height.max(1));
                        g.surface.configure(&g.device, &g.config);
                    }
                }
                WindowEvent::RedrawRequested => self.redraw(),
                WindowEvent::CursorMoved { position, .. } => input.mouse = vec2(position.x as f32, position.y as f32),
                WindowEvent::MouseInput { state, button, .. } => {
                    let down = state == ElementState::Pressed;
                    match button {
                        MouseButton::Left => input.down = down,
                        MouseButton::Right => input.right = down,
                        MouseButton::Middle => input.middle = down,
                        _ => {}
                    }
                }
                WindowEvent::MouseWheel { delta, .. } => {
                    let (x, y) = match delta {
                        MouseScrollDelta::LineDelta(x, y) => (x, y),
                        MouseScrollDelta::PixelDelta(p) => (p.x as f32 / 20.0, p.y as f32 / 20.0),
                    };
                    input.scroll = vec2(input.scroll.x + x, input.scroll.y + y);
                }
                WindowEvent::ModifiersChanged(m) => {
                    let s = m.state();
                    (input.shift, input.ctrl, input.alt, input.meta) = (s.shift_key(), s.control_key(), s.alt_key(), s.super_key());
                }
                WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                    let command = input.command();
                    let code = match event.physical_key {
                        PhysicalKey::Code(c) => Some(c),
                        PhysicalKey::Unidentified(_) => None,
                    };
                    let edit = match code {
                        Some(KeyCode::KeyA) if command => Some(Key::SelectAll),
                        Some(KeyCode::KeyC) if command => Some(Key::Copy),
                        Some(KeyCode::KeyX) if command => Some(Key::Cut),
                        Some(KeyCode::KeyV) if command => Some(Key::Paste),
                        _ => None,
                    };
                    if edit == Some(Key::Paste) {
                        if let Some(text) = clip::get() {
                            self.ui.clipboard = text;
                        }
                    }
                    let input = &mut self.ui.input;
                    if let Some(key) = edit.or_else(|| named_key(&event.logical_key)).or_else(|| code.and_then(char_key)) {
                        input.keys.push(key);
                    }
                    if let (Some(text), None) = (&event.text, edit) {
                        input.text.extend(text.chars().filter(|c| !c.is_control()));
                    }
                }
                _ => return,
            }
            if let Some(g) = &self.gfx {
                g.window.request_redraw();
            }
        }
    }
}
