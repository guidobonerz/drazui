//! Document tabs and the status bar.

use crate::geom::{vec2, Rect};
use crate::layout::Side;
use crate::ui::{Align, Ui};

/// What a [`tabs`](Ui::tabs) strip reported this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TabsResp {
    /// A click on a tab made it the active one.
    pub changed: bool,
    /// Index of the tab whose close cross was clicked. The caller removes it
    /// from its list (and adjusts `active`); `tabs` itself changes nothing.
    pub closed: Option<usize>,
}

impl Ui {
    // ---- tabs --------------------------------------------------------------

    /// Strip of tabs bound to the index `active` into `titles`. Clicking a tab
    /// activates it. With `closable`, each tab carries a close cross whose
    /// click is reported in [`TabsResp::closed`]. An out-of-range `active`
    /// is clamped to the last tab.
    pub fn tabs(&mut self, id: &str, active: &mut usize, titles: &[&str], closable: bool) -> TabsResp {
        let t = self.theme;
        let rh = t.row_h();
        let s = t.font_size - 2.0; // size of the close cross
        let xw = if closable { s + t.pad.x } else { 0.0 };
        if !titles.is_empty() && *active >= titles.len() {
            *active = titles.len() - 1;
        }
        let mut out = TabsResp::default();
        self.push_id(id);
        self.row(|ui| {
            ui.top().gap = 0.0;
            for (i, title) in titles.iter().enumerate() {
                ui.push_id(i);
                let tid = ui.id("tab");
                ui.pop_id();
                let r = ui.alloc(vec2(ui.text_width(title) + t.pad.x * 2.0 + xw, rh));
                let resp = ui.interact(tid, r);
                let on = i == *active;
                if on {
                    ui.fill(r, t.bg);
                    ui.fill(Rect::new(r.x, r.y, r.w, 2.0), t.accent);
                } else if resp.held {
                    ui.fill(r, t.active);
                } else if resp.hovered {
                    ui.fill(r, t.hover);
                }
                ui.fill(Rect::new(r.right() - 1.0, r.y, 1.0, r.h), t.border);
                let ink = if on { t.text } else { t.text_dim };
                ui.text_in(Rect::new(r.x + t.pad.x, r.y, r.w - t.pad.x * 2.0 - xw, rh), title, ink, Align::Left);
                let mut over = false;
                if closable {
                    let (x, y) = (r.right() - t.pad.x - s, r.y + ((rh - s) / 2.0).floor());
                    over = resp.hovered && ui.mouse.x >= x - t.pad.x / 2.0;
                    if on || resp.hovered {
                        let c = if over { t.select } else { ink };
                        ui.line(vec2(x, y), vec2(x + s - 1.0, y + s - 1.0), c);
                        ui.line(vec2(x, y + s - 1.0), vec2(x + s - 1.0, y), c);
                    }
                }
                if resp.clicked {
                    if over {
                        out.closed = Some(i);
                    } else if !on {
                        *active = i;
                        out.changed = true;
                    }
                }
            }
        });
        self.pop_id();
        out
    }

    // ---- status bar --------------------------------------------------------

    /// Horizontal bar docked to the bottom of the current layout, the
    /// counterpart of [`toolbar`](Ui::toolbar). Call it before the content it
    /// sits under. Fill it with labels and [`status_field`](Ui::status_field)s.
    pub fn status_bar(&mut self, f: impl FnOnce(&mut Ui)) {
        let t = self.theme;
        self.dock(Side::Bottom, t.row_h() + t.margin * 2.0, |ui| ui.row(f));
    }

    /// Status-bar segment at least `width` wide, with a divider on its left.
    /// The fixed width keeps later segments still while the text changes
    /// (a cursor position, a counter).
    pub fn status_field(&mut self, text: &str, width: f32) {
        let t = self.theme;
        let rh = t.row_h();
        let r = self.alloc(vec2(width.max(self.text_width(text) + t.pad.x * 2.0 + 1.0), rh));
        self.fill(Rect::new(r.x, r.y, 1.0, rh), t.border);
        self.text_in(Rect::new(r.x + 1.0 + t.pad.x, r.y, r.w - 1.0 - t.pad.x * 2.0, rh), text, t.text_dim, Align::Left);
    }
}
