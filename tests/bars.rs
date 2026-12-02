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

/// Top-left of the drawn text `s`.
fn text_pos(ui: &Ui, s: &str) -> Vec2 {
    ui.draws()
        .find_map(|d| match d {
            Draw::Text { pos, text, .. } if text == s => Some(pos),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{s:?} not drawn"))
}

struct Tabs {
    titles: Vec<&'static str>,
    active: usize,
    closable: bool,
    last: TabsResp,
}

impl Tabs {
    fn build(&mut self, ui: &mut Ui) {
        self.last = ui.tabs("docs", &mut self.active, &self.titles, self.closable);
    }
}

#[test]
fn tabs_switch_on_click() {
    let mut ui = Ui::with_bitmap_font();
    let mut st = Tabs { titles: vec!["Schematic", "PCB", "3D"], active: 0, closable: false, last: TabsResp::default() };
    frame(&mut ui, |ui| st.build(ui));
    let pcb = at(text_pos(&ui, "PCB"), 2.0, 2.0);

    click(&mut ui, pcb, |ui| st.build(ui));
    assert_eq!(st.last, TabsResp { changed: true, closed: None });
    assert_eq!(st.active, 1);

    // clicking the active tab again reports nothing
    click(&mut ui, pcb, |ui| st.build(ui));
    assert_eq!(st.last, TabsResp::default());
    assert_eq!(st.active, 1);
}

#[test]
fn tabs_close_cross() {
    let mut ui = Ui::with_bitmap_font();
    let mut st = Tabs { titles: vec!["a.sch", "b.sch", "c.sch"], active: 2, closable: true, last: TabsResp::default() };
    frame(&mut ui, |ui| st.build(ui));

    // the cross sits right of the title, inside the tab
    let b = text_pos(&ui, "b.sch");
    let cross = at(b, ui.text_width("b.sch") + 4.0 + 3.0, 4.0);
    click(&mut ui, cross, |ui| st.build(ui));
    assert_eq!(st.last.closed, Some(1));
    assert!(!st.last.changed);
    assert_eq!(st.active, 2, "closing does not activate");

    // the caller removes it; an out-of-range index is clamped
    st.titles.remove(1);
    frame(&mut ui, |ui| st.build(ui));
    assert_eq!(st.active, 1);

    // the title part of a closable tab still activates it
    let a = at(text_pos(&ui, "a.sch"), 2.0, 2.0);
    click(&mut ui, a, |ui| st.build(ui));
    assert_eq!(st.last, TabsResp { changed: true, closed: None });
    assert_eq!(st.active, 0);
}

#[test]
fn tabs_empty_is_harmless() {
    let mut ui = Ui::with_bitmap_font();
    let mut active = 5;
    frame(&mut ui, |ui| {
        ui.tabs("none", &mut active, &[], true);
    });
    assert_eq!(active, 5);
}

#[test]
fn status_bar_docks_to_the_bottom() {
    let mut ui = Ui::with_bitmap_font();
    frame(&mut ui, |ui| {
        ui.status_bar(|ui| {
            ui.label("Ready");
            ui.status_field("X 1.00", 80.0);
            ui.status_field("mm", 10.0);
        });
        ui.label("content");
    });
    let ready = text_pos(&ui, "Ready");
    let field = text_pos(&ui, "X 1.00");
    let unit = text_pos(&ui, "mm");
    assert!(ready.y > 300.0 - ui.row_h() * 2.0, "status bar sits at the bottom: {ready:?}");
    assert!(text_pos(&ui, "content").y < ready.y);
    assert_eq!(field.y, ready.y);
    // a field keeps its minimum width, so the next one does not move with the text
    assert!(unit.x - field.x >= 80.0);
}

fn at(p: Vec2, dx: f32, dy: f32) -> Vec2 {
    vec2(p.x + dx, p.y + dy)
}
