# drazui

A lean, square, tiny immediate-mode UI for Rust.

- **No dependencies in the core.** A frame is a list of three primitives
  (`Rect`, `Text`, `Clip`), so a backend is a few lines.
- **Optional `soft` feature** (on by default): software rasterizer.
- **Optional `ttf` feature** (on by default): vector fonts, built-in Univers Condensed.
- **Optional `gpu` feature**: hardware-accelerated OpenGL renderer.
- **Two-way binding**: widgets take `&mut` values, show them and write changes back.
- **Resizable**: `theme.scale` zooms the whole UI; splits and table columns drag.

```
cargo run --example demo      # component gallery
cargo run --example tasks     # small task manager
```

## Usage

```rust
use drazui::*;

let mut ui = Ui::new();
let (mut name, mut on, mut unit) = (String::new(), false, 0usize);

// every frame
ui.input.mouse = vec2(mx, my);   // device pixels
ui.input.down = left_button;
ui.begin(width, height);

ui.dock(Side::Left, 120.0, |ui| {
    ui.label("Settings");
    ui.text_edit("name", &mut name);
    ui.checkbox("Enabled", &mut on);
    ui.select("unit", &mut unit, &["px", "mm"]);
    if ui.button("Apply") { /* ... */ }
});

ui.end();
for d in ui.draws() { /* Draw::Rect / Draw::Text / Draw::Clip */ }
```

With the `soft` feature, `soft::Canvas::render(&ui)` draws into a back buffer and
swaps it into `canvas.buf` (`0x00RRGGBB`) when the frame is complete. It returns
`false` and skips drawing when nothing changed since the last frame. `buf` is a buffer
you can hand to any window (see `examples/demo.rs` for minifb).

### Input and shortcuts

Besides `down` (left) and `right`, `Input` has `middle` (middle mouse button) and
the modifiers `shift`, `ctrl`, `alt` and `meta` (Windows / Super / Command).
Backends push `Key::Char(c)` for letter, digit, punctuation and space keys
(lowercase, unshifted) and `Key::F(n)` for function keys. `Key::Char` comes in
addition to `input.text`, so skip shortcuts while a field has focus:

```rust
if !ui.wants_keyboard() && ui.input.shortcut(true, false, false, Key::Char('s')) {
    save(); // Ctrl + S, or Command + S on macOS (`Input::command`)
}
if ui.input.pressed(Key::F(5)) { run(); }
```

All of these default to off, so a backend that does not set them keeps working.

## Widgets

`label` `button` `button_colored` `checkbox` `toggle` `slider` `radio` `select` `text_edit` `text_area` `number` `selectable`
`accordion` `tree_node` / `tree_leaf` `list` `table` `separator` `space`

`list` and `table` are virtualized: the row closure only runs for visible rows.

### Switches, sliders, colored buttons, scopes

```rust
ui.toggle("Flashing light", &mut flashing);           // switch: grey square left / orange right
if ui.slider_released("volume", &mut vol, 0.0, 30.0, 1.0) {
    send_volume(vol);                                // once, at the end of a drag
}
if ui.button_colored("Start", Color::hex(0x2e7d32)) { /* ... */ }

ui.font_size(32.0, |ui| ui.label("12:30"));          // bigger text and rows
ui.enabled(!running, |ui| {                          // faded, ignores the mouse
    if ui.button("Reset") { /* ... */ }
});
```

`slider` returns true on every change during a drag, `slider_released` only
once when the mouse button goes up. `enabled` scopes nest.

### Text area

```rust
ui.text_area("notes", &mut notes);    // multi-line String, lines separated by '\n'
```

A plain multi-line editor that fills the remaining space (size it with
`ui.w` / `ui.h`) and scrolls in both directions; lines are not wrapped. A
click places the caret; arrows, Home / End, Page Up / Page Down move it,
Enter starts a new line and Escape leaves the editor. Feed the keys through
`ui.input.keys` (`Key::Up`, `Key::Down`, `Key::PageUp`, `Key::PageDown` in
addition to the ones `text_edit` uses). There is no undo.

### Selection and clipboard

All text fields (`text_edit`, `text_area`, `number`, table cells while
editing) support selecting, cut, copy and paste:

- drag, Shift + click, Shift + arrows / Home / End / Page keys select;
  a double-click selects a word
- typing, Backspace, Delete and paste replace the selection

The core has no dependencies, so the backend supplies the modifier state, the
shortcuts and the system clipboard:

```rust
ui.input.shift = shift_is_down;
// Ctrl+A / C / X: push Key::SelectAll / Key::Copy / Key::Cut
// Ctrl+V:
ui.clipboard = system_clipboard_text();
ui.input.keys.push(Key::Paste);

// after ui.end()
if let Some(text) = ui.take_copied() { set_system_clipboard(text); }
```

Without that wiring `ui.clipboard` still works as a clipboard inside the
application. `examples/common/mod.rs` shows it for minifb (Windows clipboard
through the Win32 API) and miniquad.

### Number field

```rust
ui.number("count", &mut count, 1);    // [-][ 3 ][+], any integer type
ui.number("zoom", &mut zoom, 0.25);   // f32 / f64
```

The button on the left decrements by the step, the one on the right
increments; holding a button repeats. The number can also be typed (Enter or
a click elsewhere commits, Escape cancels, invalid input is discarded).
Integers saturate at their limits. There is no built-in range: clamp the
value after the call if you need one.

### Editable table cells

Cells show their value and switch to an in-place editor on double-click.
Enter or a click elsewhere commits, Escape cancels. Each cell binds two-way to
the `&mut` it gets and returns `true` when the value changed.

```rust
ui.table("items", &cols, items.len(), &mut selected, |ui, row, col| {
    let it = &mut items[row];
    match col {
        0 => ui.cell_text(&mut it.name),      // String
        1 => ui.cell_num(&mut it.count),      // any integer type
        2 => ui.cell_num(&mut it.price),      // f32 / f64, decimal comma accepted
        3 => ui.cell_bool(&mut it.active),    // toggles on double-click
        _ => ui.cell_color(&mut it.color),    // swatch + #RRGGBB / #RRGGBBAA
    };
});
```

Input that does not parse (letters in a number, a broken hex code) is
discarded and the old value stays. Double-clicks need `ui.input.dt`.

### Toolbar, menus, toasts, chips

```rust
ui.menubar(|ui| {
    ui.menu("File", |ui| {
        if ui.menu_item("Open...") { /* ... */ }
        ui.separator();
        ui.menu_check("Autosave", &mut autosave);   // bound, keeps the menu open
    });
});
ui.toolbar(|ui| {
    if ui.tool("Save") { ui.toast("Saved"); }       // flat button + toast
    ui.tool_toggle("Grid", &mut show_grid);          // bound toggle
});

ui.table(/* ... */);
ui.context_menu("row menu", |ui| {                   // right-click on the widget before
    if ui.menu_item("Remove") { /* ... */ }
});

ui.flow(|ui| {
    ui.chip_toggle("rust", &mut filter_rust);        // filter chip
    tags.retain(|t| !ui.chip_close(t));              // removable chips
    if ui.chip("+ add") { /* ... */ }
});
```

- `menubar` and `toolbar` dock to the top of the current layout, so call them
  before other content. `menu` also works outside a menubar as a drop-down button.
- `context_menu` needs `ui.input.right` (right mouse button); a right-click on a
  table or list row selects that row first. `open_popup` + `popup_menu` open a
  popup menu from code.
- `toast` / `toast_colored` show a message bottom-right for `ui.toast_secs`
  seconds; feed `ui.input.dt` (frame time) so they expire in real time.
- Menus are one level deep (no submenus).

### Tabs and status bar

```rust
ui.status_bar(|ui| {                                  // docks to the bottom
    ui.label("Ready");
    ui.status_field(&format!("X {x:.2}  Y {y:.2}"), 140.0); // fixed min width
    ui.status_field("mm", 40.0);
});

let r = ui.tabs("docs", &mut active, &titles, true);   // bound to the index
if let Some(i) = r.closed {                           // close cross clicked
    titles.remove(i);
    if active > i { active -= 1; }
}
```

- `tabs` lays its tabs out in a row of its own; put it in a top `dock` above
  the content, inside a `row` if other widgets (a "+" tool) follow it.
  It only reports a close, so the caller decides (ask to save first, etc.).
  An out-of-range `active` is clamped to the last tab.
- `status_bar` is the bottom counterpart of `toolbar`: call it before the
  content it sits under. `status_field` keeps a minimum width so the fields
  after it do not move while its text changes.

### Viewport

An area the application draws itself (a CAD canvas, a 3D view, a plot):

```rust
let v = ui.viewport("canvas");                  // fills the remaining space
let pan = v.drag(Button::Middle);               // movement while dragging
if v.scroll.y != 0.0 { /* zoom around v.mouse */ }
if v.pressed(Button::Left) { /* pick at v.mouse */ }
ui.context_menu("canvas menu", |ui| { /* ... */ });

// rendering, with the software canvas:
canvas.render_with(&ui, |layer, pixels, stride| {
    // draw into layer.rect (device pixels) of `pixels`
});
```

- Positions are in logical units relative to the viewport; `rect_px` is the
  area in device pixels for the renderer.
- A press over the viewport captures that button: `dragging` stays true and
  `mouse` keeps reporting while the mouse is outside, until `released`. Left,
  right and middle work the same way (`Button::ALL`).
- While hovered the viewport takes the wheel, so scroll areas around it stay
  put. Popups and dialogs above it hide it from the mouse.
- `ui.viewport_layers()` says where each viewport sits in the draw list: draw
  `ui.draws().take(layer.at)`, then the content, then the rest. Menus, popups,
  dialogs and toasts come later, so they stay on top. `soft::Canvas::render_with`
  does this for you; `gpu::Mesh` draws only the UI (the background shows).

### Dialogs

```rust
if ui.button("Quit") {
    ui.open_dialog("quit");                          // from anywhere in the same id scope
}
// declared once per frame, outside of other containers
match ui.confirm("quit", "Quit", "There are unsaved changes.\nQuit anyway?", &["Quit", "Cancel"]) {
    Some(0) => { /* quit */ }
    _ => {}                                          // None: no answer (yet)
}

ui.dialog("about", "About", |ui| {                   // any content
    ui.label("drazui");
    if ui.button("Close") { ui.close_dialog(); }
});
```

- A dialog is modal: it is centered above everything else, the UI behind it is
  shaded and does not react to the mouse. Only one dialog is open at a time.
- `confirm` returns the index of the chosen button once and closes the dialog.
  Enter chooses the first button, Escape the last one, so put the cancelling
  button last.
- `dialog` is sized to its content and closed by Escape or `close_dialog`;
  `dialog_open` tells whether a dialog is open.
- Menus and `select`s do not work inside a dialog.

## Layout

| Call | Effect |
| --- | --- |
| `col` / `row` / `flow` | vertical, horizontal, wrapping stack |
| `grid(&[Size::Px(40.0), Size::Fill], ..)` | columns; each widget takes the next cell |
| `dock(Side::Top, size, ..)` | cut a panel off one side |
| `split(id, vertical, initial, a, b)` | two panes with a draggable handle |
| `scroll(id, ..)` | scroll area |
| `pad` / `indent` / `frame` | margin, indentation, bordered panel |
| `ui.w(Size::Fill).button("x")` | size the next widget: `Auto`, `Px`, `Fill`, `Frac` |

Widgets are identified by their label; in loops with repeated labels wrap them
in `ui.push_id(i)` / `ui.pop_id()`.

## Theming

Every field of `ui.theme` is public and can change at any time.

```rust
ui.theme = Theme::dark();            // anthracite, black, green, orange (default)
ui.theme = Theme::light();
ui.theme = Theme::palette(bg, field, accent, select); // derive a theme from 4 colors
ui.theme.scale = 2.0;                // zoom everything
ui.theme.accent = Color::hex(0x00c8ff);
```

## Fonts

The default font is the built-in **Univers Condensed** (feature `ttf`, on by
default), at `theme.font_size` 11. `Ui::new()` uses it automatically and both
renderers take the font from the `Ui`, so there is nothing to set up.

```rust
// another .ttf, .ttc, .otf or .woff file (WOFF2 is not supported)
let font = drazui::soft::Font::open("C:/Windows/Fonts/segoeui.ttf")?; // or Font::load(bytes)
ui.set_font(Some(font));
ui.theme.font_size = 12.0;

// the monospace 8x8 bitmap font
let mut ui = Ui::with_bitmap_font();          // or: ui.set_font(None) + font_size 8
```

```
cargo run --example demo -- --font C:/Windows/Fonts/segoeui.ttf 12
cargo run --example demo -- --bitmap
```

Without the `ttf` feature (`default-features = false, features = ["soft"]`) the
font file is not compiled in and the bitmap font is the default.

## GPU rendering

Enable the `gpu` feature for a hardware-accelerated renderer (OpenGL through
[miniquad](https://docs.rs/miniquad)). The whole frame is one vertex buffer and
one glyph atlas texture, drawn with one draw call per clip rectangle.

```rust
// setup, inside miniquad::start
let mut ctx = miniquad::window::new_rendering_backend();
let mut renderer = drazui::gpu::Renderer::new(&mut *ctx);

// every frame, after ui.end()
let (w, h) = miniquad::window::screen_size();
ctx.begin_default_pass(Default::default());
renderer.render(&mut *ctx, &ui, w, h);
ctx.end_render_pass();
ctx.commit_frame();
```

```
cargo run --example demo --features gpu
cargo run --example demo --features gpu -- --soft     # software renderer for comparison
```

`examples/common/mod.rs` shows the complete miniquad event loop. For another GPU
API, `gpu::Mesh::build` gives you the vertices, indices, clip batches and atlas
pixels without touching OpenGL.

### wgpu

The `wgpu` feature renders with [wgpu](https://wgpu.rs) (Vulkan, Metal, DX12 or
GL). The renderer draws into a render pass you own, so the UI can share a frame
with your own GPU content, and calls back at each `viewport` so that content
ends up between the viewport background and the menus, popups and dialogs
drawn later:

```rust
use drazui::wgpu::{wgpu, Renderer};   // wgpu is re-exported

// setup
let mut renderer = Renderer::new(&device, surface_format, 1); // 1 = no MSAA

// every frame, after ui.end()
renderer.prepare(&device, &queue, &ui, width, height);       // before the pass
let mut pass = encoder.begin_render_pass(&desc);
renderer.render(&mut pass, |layer, pass| {
    // draw the content of viewport `layer.id`; the scissor is set to layer.rect
});
```

```
cargo run --example demo --features wgpu              # winit window
cargo run --example demo --features wgpu -- --gl      # miniquad, if both features are on
```

- Colors are sRGB like everywhere in drazui. On a `*Srgb` target the shader
  converts them to linear; a non-sRGB target (`Bgra8Unorm`) blends exactly like
  the software renderer, which `tests/wgpu.rs` checks pixel by pixel.
- The pipeline, bind group, buffers, scissor and viewport the callback sets
  are reset after it returns.
- `prepare_if_changed` returns false (and uploads nothing) when the frame looks
  exactly like the prepared one: same draw list, font and size. An app that
  renders on demand then skips the whole frame, e.g. on mouse moves that change
  nothing, unless its own viewport content changed.
- `gpu::Mesh` is shared by both GPU renderers; `Mesh::layers` says where the
  viewports fall between its batches.

## Other backends

Render `ui.draws()` yourself and set `ui.measure` to your font's text width
function (`(text, pixel_size) -> width`).

## Custom widgets

```rust
let id = ui.id("my widget");
let rect = ui.alloc(vec2(40.0, ui.row_h()));
let resp = ui.interact(id, rect);
ui.fill(rect, if resp.hovered { ui.theme.hover } else { ui.theme.widget });
```
