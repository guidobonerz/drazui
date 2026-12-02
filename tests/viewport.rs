use drazui::*;

const W: f32 = 400.0;
const H: f32 = 300.0;

/// A menubar, a 40 px top dock and the viewport below them.
#[derive(Default)]
struct App {
    resp: ViewportResp,
    scroll_left: Vec2,
}

impl App {
    fn build(&mut self, ui: &mut Ui) {
        ui.menubar(|ui| {
            ui.menu("File", |ui| {
                // long enough to drop down over the viewport
                for item in ["Open", "Save", "Export", "Print", "Close"] {
                    ui.menu_item(item);
                }
                ui.menu_item("Quit");
            });
        });
        ui.dock(Side::Top, 40.0, |ui| ui.label("tools"));
        self.resp = ui.viewport("canvas");
        self.scroll_left = ui.input.scroll;
    }
}

fn frame(ui: &mut Ui, app: &mut App) {
    ui.begin(W, H);
    app.build(ui);
    ui.end();
}

/// Sets the mouse and the three buttons, then runs one frame.
fn mouse(ui: &mut Ui, app: &mut App, x: f32, y: f32, [l, r, m]: [bool; 3]) {
    ui.input.mouse = vec2(x, y);
    (ui.input.down, ui.input.right, ui.input.middle) = (l, r, m);
    frame(ui, app);
}

const NONE: [bool; 3] = [false; 3];

#[test]
fn fills_the_remaining_area() {
    let (mut ui, mut app) = (Ui::with_bitmap_font(), App::default());
    frame(&mut ui, &mut app);
    let r = app.resp.rect;
    assert!(r.y >= 40.0 && r.y < 70.0, "below menubar and dock: {r:?}");
    assert_eq!(r.bottom(), H);
    assert!(r.w > W - 20.0);
    assert_eq!(app.resp.scale, 1.0);
    assert_eq!(app.resp.rect_px, r);
}

#[test]
fn hover_and_local_mouse() {
    let (mut ui, mut app) = (Ui::with_bitmap_font(), App::default());
    frame(&mut ui, &mut app);
    let r = app.resp.rect;
    mouse(&mut ui, &mut app, r.x + 10.0, r.y + 20.0, NONE);
    assert!(app.resp.hovered);
    assert_eq!(app.resp.mouse, Some(vec2(10.0, 20.0)));
    mouse(&mut ui, &mut app, 5.0, 5.0, NONE);
    assert!(!app.resp.hovered);
    assert_eq!(app.resp.mouse, None);
}

#[test]
fn scale_gives_logical_mouse_and_device_rect() {
    let (mut ui, mut app) = (Ui::with_bitmap_font(), App::default());
    ui.theme.scale = 2.0;
    frame(&mut ui, &mut app);
    let r = app.resp.rect;
    assert_eq!(app.resp.rect_px, Rect::new(r.x * 2.0, r.y * 2.0, r.w * 2.0, r.h * 2.0));
    mouse(&mut ui, &mut app, (r.x + 10.0) * 2.0, (r.y + 4.0) * 2.0, NONE);
    assert_eq!(app.resp.mouse, Some(vec2(10.0, 4.0)));
}

#[test]
fn every_button_drags_with_capture() {
    for b in Button::ALL {
        let (mut ui, mut app) = (Ui::with_bitmap_font(), App::default());
        frame(&mut ui, &mut app);
        let r = app.resp.rect;
        let mut down = NONE;
        down[b as usize] = true;
        let (x, y) = (r.x + 50.0, r.y + 50.0);
        mouse(&mut ui, &mut app, x, y, NONE);

        mouse(&mut ui, &mut app, x, y, down);
        assert!(app.resp.pressed(b) && app.resp.dragging(b), "{b:?} press");

        mouse(&mut ui, &mut app, x + 7.0, y - 3.0, down);
        assert!(!app.resp.pressed(b));
        assert_eq!(app.resp.drag(b), vec2(7.0, -3.0), "{b:?} drag");

        // leaving the viewport keeps the capture, with the local position
        mouse(&mut ui, &mut app, x, 2.0, down);
        assert!(!app.resp.hovered && app.resp.dragging(b), "{b:?} captured");
        assert_eq!(app.resp.mouse.unwrap().y, 2.0 - r.y);

        mouse(&mut ui, &mut app, x, 2.0, NONE);
        assert!(app.resp.released(b) && !app.resp.dragging(b), "{b:?} release");
        mouse(&mut ui, &mut app, x, y, NONE);
        assert!(!app.resp.released(b), "{b:?} released once");
        for other in Button::ALL.into_iter().filter(|&o| o != b) {
            assert!(!app.resp.dragging(other));
        }
    }
}

#[test]
fn press_outside_does_not_drag() {
    let (mut ui, mut app) = (Ui::with_bitmap_font(), App::default());
    frame(&mut ui, &mut app);
    let r = app.resp.rect;
    for down in [[true, false, false], [false, false, true]] {
        mouse(&mut ui, &mut app, 300.0, 30.0, NONE);
        mouse(&mut ui, &mut app, 300.0, 30.0, down);
        mouse(&mut ui, &mut app, r.x + 30.0, r.y + 30.0, down);
        assert!(app.resp.hovered || down[0], "middle does not block hover");
        assert!(!app.resp.dragging.iter().any(|&d| d));
        mouse(&mut ui, &mut app, r.x + 30.0, r.y + 30.0, NONE);
        assert!(!app.resp.released.iter().any(|&d| d));
    }
}

#[test]
fn click_and_modifiers() {
    let (mut ui, mut app) = (Ui::with_bitmap_font(), App::default());
    frame(&mut ui, &mut app);
    let r = app.resp.rect;
    ui.input.ctrl = true;
    mouse(&mut ui, &mut app, r.x + 5.0, r.y + 5.0, NONE);
    mouse(&mut ui, &mut app, r.x + 5.0, r.y + 5.0, [true, false, false]);
    mouse(&mut ui, &mut app, r.x + 5.0, r.y + 5.0, NONE);
    assert!(app.resp.clicked() && app.resp.ctrl && !app.resp.shift);
}

#[test]
fn wheel_is_taken_while_hovered() {
    let (mut ui, mut app) = (Ui::with_bitmap_font(), App::default());
    frame(&mut ui, &mut app);
    let r = app.resp.rect;
    ui.input.scroll = vec2(0.0, 2.0);
    mouse(&mut ui, &mut app, r.x + 5.0, r.y + 5.0, NONE);
    assert_eq!(app.resp.scroll, vec2(0.0, 2.0));
    assert_eq!(app.scroll_left, Vec2::ZERO, "consumed");

    ui.input.scroll = vec2(0.0, 2.0);
    mouse(&mut ui, &mut app, 300.0, 30.0, NONE);
    assert_eq!(app.resp.scroll, Vec2::ZERO);
    assert_eq!(app.scroll_left, vec2(0.0, 2.0), "left alone outside");
}

/// Opens the File menu; it drops down over the viewport.
fn open_menu(ui: &mut Ui, app: &mut App) {
    mouse(ui, app, 5.0, 5.0, NONE);
    mouse(ui, app, 5.0, 5.0, [true, false, false]);
    mouse(ui, app, 5.0, 5.0, NONE);
    frame(ui, app);
}

#[test]
fn open_menu_hides_the_viewport_below_it() {
    let (mut ui, mut app) = (Ui::with_bitmap_font(), App::default());
    open_menu(&mut ui, &mut app);
    let quit = ui
        .draws()
        .find_map(|d| match d {
            Draw::Text { pos, text: "Quit", .. } => Some(pos),
            _ => None,
        })
        .expect("menu open");
    assert!(app.resp.rect.contains(quit), "menu overlaps the viewport");
    mouse(&mut ui, &mut app, quit.x + 2.0, quit.y + 2.0, NONE);
    assert!(!app.resp.hovered);
    mouse(&mut ui, &mut app, quit.x + 2.0, quit.y + 2.0, [false, false, true]);
    assert!(!app.resp.pressed(Button::Middle));
}

#[test]
fn layer_sits_between_background_and_popups() {
    let (mut ui, mut app) = (Ui::with_bitmap_font(), App::default());
    open_menu(&mut ui, &mut app);
    let layers = ui.viewport_layers().to_vec();
    assert_eq!(layers.len(), 1);
    let layer = layers[0];
    assert_eq!((layer.id, layer.rect), (app.resp.id, app.resp.rect_px));
    let draws: Vec<_> = ui.draws().collect();
    assert!(matches!(draws[layer.at - 1], Draw::Rect { rect, .. } if rect == app.resp.rect_px), "background right before");
    assert!(matches!(draws[layer.at], Draw::Clip(_)), "clip restored right after");
    let quit = draws.iter().position(|d| matches!(d, Draw::Text { text: "Quit", .. })).unwrap();
    assert!(quit > layer.at, "the menu is drawn after (above) the content");
}

#[cfg(feature = "soft")]
#[test]
fn render_with_paints_below_the_menu() {
    use drazui::soft::Canvas;
    let (mut ui, mut app) = (Ui::with_bitmap_font(), App::default());
    open_menu(&mut ui, &mut app);
    let mut canvas = Canvas::new(W as usize, H as usize);
    const RED: u32 = 0xff0000;
    let mut calls = 0;
    canvas.render_with(&ui, |layer, px, stride| {
        calls += 1;
        let r = layer.rect;
        for y in r.y as usize..(r.y + r.h) as usize {
            px[y * stride + r.x as usize..y * stride + (r.x + r.w) as usize].fill(RED);
        }
    });
    assert_eq!(calls, 1);
    let at = |c: &Canvas, x: f32, y: f32| c.buf[y as usize * W as usize + x as usize];
    let r = app.resp.rect;
    assert_eq!(at(&canvas, r.right() - 5.0, r.bottom() - 5.0), RED, "content visible");
    let quit = ui
        .draws()
        .find_map(|d| match d {
            Draw::Text { pos, text: "Quit", .. } => Some(pos),
            _ => None,
        })
        .unwrap();
    assert_ne!(at(&canvas, quit.x - 2.0, quit.y), RED, "menu covers the content");
    assert_ne!(at(&canvas, 5.0, 5.0), RED, "menubar untouched");

    // a plain render afterwards redraws (no stale content from the hook)
    assert!(canvas.render(&ui));
    assert_ne!(at(&canvas, r.right() - 5.0, r.bottom() - 5.0), RED);
}
