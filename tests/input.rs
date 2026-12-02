use drazui::*;

fn frame(ui: &mut Ui, f: impl FnOnce(&mut Ui)) {
    ui.begin(400.0, 300.0);
    f(ui);
    ui.end();
}

#[test]
fn modifiers_and_new_keys_default_off() {
    let input = Input::default();
    assert!(!input.middle && !input.ctrl && !input.alt && !input.meta);
    assert!(!input.pressed(Key::Char('r')));
}

#[test]
fn pressed_and_shortcut() {
    let mut input = Input::default();
    input.keys.extend([Key::Char('s'), Key::F(5)]);
    assert!(input.pressed(Key::F(5)));
    assert!(!input.pressed(Key::F(6)));
    assert!(input.shortcut(false, false, false, Key::Char('s')));
    assert!(!input.shortcut(true, false, false, Key::Char('s')));

    if cfg!(target_os = "macos") {
        input.meta = true;
    } else {
        input.ctrl = true;
    }
    assert!(input.command());
    assert!(input.shortcut(true, false, false, Key::Char('s')));
    assert!(!input.shortcut(true, true, false, Key::Char('s')));
    input.shift = true;
    assert!(input.shortcut(true, true, false, Key::Char('s')));
}

#[test]
fn char_keys_do_not_edit_text_fields() {
    // A backend sends both the typed text and Key::Char; only the text is inserted.
    let mut ui = Ui::with_bitmap_font();
    let mut s = String::new();
    let build = |ui: &mut Ui, s: &mut String| {
        ui.text_edit("name", s);
    };
    frame(&mut ui, |ui| build(ui, &mut s));
    let r = ui.last_rect();
    ui.input.mouse = vec2(r.x + r.w / 2.0, r.y + r.h / 2.0);
    for down in [true, false] {
        ui.input.down = down;
        frame(&mut ui, |ui| build(ui, &mut s));
    }
    assert!(ui.wants_keyboard());
    ui.input.text.push('r');
    ui.input.keys.push(Key::Char('r'));
    frame(&mut ui, |ui| build(ui, &mut s));
    assert_eq!(s, "r");
}

#[test]
fn input_events_are_cleared_by_end() {
    let mut ui = Ui::with_bitmap_font();
    ui.input.keys.extend([Key::Char('x'), Key::F(1)]);
    frame(&mut ui, |_| {});
    assert!(ui.input.keys.is_empty());
}
