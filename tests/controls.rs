use drazui::*;

fn frame(ui: &mut Ui, f: impl FnOnce(&mut Ui)) {
    ui.begin(400.0, 300.0);
    f(ui);
    ui.end();
}

fn click(ui: &mut Ui, p: Vec2, mut f: impl FnMut(&mut Ui)) {
    ui.input.mouse = p;
    for down in [false, true, false] {
        ui.input.down = down;
        frame(ui, &mut f);
    }
}

#[test]
fn disabled_scope_blocks_clicks_and_fades() {
    let mut ui = Ui::with_bitmap_font();
    let mut n = 0;
    click(&mut ui, vec2(5.0, 5.0), |ui| ui.enabled(false, |ui| n += ui.button("ok") as i32));
    assert_eq!(n, 0);
    assert!(!ui.is_disabled());
    click(&mut ui, vec2(5.0, 5.0), |ui| ui.enabled(true, |ui| n += ui.button("ok") as i32));
    assert_eq!(n, 1);
}

#[test]
fn colored_button_and_toggle() {
    let mut ui = Ui::with_bitmap_font();
    let (mut n, mut on) = (0, false);
    click(&mut ui, vec2(5.0, 5.0), |ui| n += ui.button_colored("go", Color::hex(0x2e7d32)) as i32);
    assert_eq!(n, 1);
    click(&mut ui, vec2(5.0, 5.0), |ui| {
        ui.toggle("on", &mut on);
    });
    assert!(on);
}

#[test]
fn font_size_scope_grows_rows() {
    let mut ui = Ui::with_bitmap_font();
    let mut h = 0.0;
    frame(&mut ui, |ui| {
        ui.font_size(24.0, |ui| {
            ui.button("big");
            h = ui.last_rect().h;
        });
    });
    assert_eq!(h, 24.0 + 2.0 * ui.theme.pad.y);
    assert_eq!(ui.theme.font_size, 8.0);
}

#[test]
fn slider_drag_and_release() {
    let mut ui = Ui::with_bitmap_font();
    let mut v = 0.0f32;
    let released = std::cell::Cell::new(0);
    let build = |ui: &mut Ui, v: &mut f32| {
        ui.w(Size::Px(110.0));
        released.set(released.get() + ui.slider_released("vol", v, 0.0, 10.0, 1.0) as i32);
    };
    ui.input.mouse = vec2(105.0, 5.0);
    ui.input.down = false;
    frame(&mut ui, |ui| build(ui, &mut v));
    ui.input.down = true;
    frame(&mut ui, |ui| build(ui, &mut v));
    assert_eq!(v, 10.0);
    ui.input.mouse = vec2(0.0, 5.0);
    frame(&mut ui, |ui| build(ui, &mut v));
    assert_eq!(v, 0.0);
    assert_eq!(released.get(), 0);
    ui.input.down = false;
    frame(&mut ui, |ui| build(ui, &mut v));
    assert_eq!(released.get(), 1);
}

/// The square of the toggle: grey on the left when off, `select` on the right when on.
#[test]
fn toggle_knob_color_and_side() {
    let mut ui = Ui::with_bitmap_font();
    let knob = |ui: &mut Ui, on: bool| {
        let mut v = on;
        ui.begin(400.0, 300.0);
        ui.w(Size::Px(ui.row_h() * 1.9)).toggle("", &mut v);
        let r = ui.last_rect();
        ui.end();
        let (sel, dim) = (ui.theme.select, ui.theme.text_dim);
        let found = ui.draws().find_map(|d| match d {
            Draw::Rect { rect, color } if (color == sel || color == dim) && rect.w == rect.h => Some((rect, color)),
            _ => None,
        });
        let (rect, color) = found.expect("knob");
        (rect.x + rect.w / 2.0 > r.x + r.w / 2.0, color)
    };
    assert_eq!(knob(&mut ui, false), (false, ui.theme.text_dim));
    assert_eq!(knob(&mut ui, true), (true, ui.theme.select));
}
