//! Scopes and controls for touch-like and dashboard UIs: font size and
//! disabled scopes, colored buttons, a toggle switch and a slider.

use crate::geom::{vec2, Color, Rect};
use crate::theme::Theme;
use crate::ui::{Align, Cmd, Ui};

/// How far the colors of a disabled scope are blended towards the background.
const DISABLED_FADE: f32 = 0.6;

impl Ui {
    /// Runs `f` with `theme.font_size` set to `size`. Rows, buttons and every
    /// other widget inside grow with the font.
    pub fn font_size(&mut self, size: f32, f: impl FnOnce(&mut Ui)) {
        let old = self.theme.font_size;
        self.theme.font_size = size;
        f(self);
        self.theme.font_size = old;
    }

    /// Runs `f` with its widgets enabled or not. Disabled widgets are drawn
    /// faded towards the background and do not react to the mouse. Scopes
    /// nest: a widget is enabled only if all of its scopes are.
    pub fn enabled(&mut self, on: bool, f: impl FnOnce(&mut Ui)) {
        if on {
            return f(self);
        }
        let start = self.cmds.len();
        self.disabled += 1;
        f(self);
        self.disabled -= 1;
        let bg = self.theme.bg;
        for c in &mut self.cmds[start..] {
            match c {
                Cmd::Rect(_, color) | Cmd::Text { color, .. } => *color = color.mix(bg, DISABLED_FADE).alpha(color.a()),
                Cmd::Clip(_) => {}
            }
        }
    }

    /// True inside a disabled [`enabled`](Ui::enabled) scope.
    pub fn is_disabled(&self) -> bool {
        self.disabled > 0
    }

    /// Button filled with `color`; the text is light or dark, whichever is
    /// readable on it. Returns true when clicked.
    pub fn button_colored(&mut self, text: &str, color: Color) -> bool {
        let id = self.id(text);
        let t = self.theme;
        let r = self.alloc(vec2(self.text_width(text) + t.pad.x * 2.0, t.row_h()));
        let resp = self.interact(id, r);
        let bg = if resp.held {
            color.mix(Color::hex(0x000000), 0.25)
        } else if resp.hovered {
            color.mix(Color::hex(0xffffff), 0.15)
        } else {
            color
        };
        self.fill(r, bg);
        if resp.hovered {
            self.border(r, t.accent);
        }
        self.text_in(r.inset_xy(t.pad.x, 0.0), text, Theme::ink(color), Align::Center);
        resp.clicked
    }

    /// On/off switch with `text` in front of it, bound to `value`: a square
    /// in a track, grey on the left when off, `theme.select` (orange in the
    /// built-in themes) on the right when on. Returns true when it was toggled.
    pub fn toggle(&mut self, text: &str, value: &mut bool) -> bool {
        let id = self.id(text);
        let t = self.theme;
        let rh = t.row_h();
        let knob_w = rh * 1.9;
        let tw = self.text_width(text);
        let r = self.alloc(vec2(tw + if tw > 0.0 { t.pad.x * 2.0 } else { 0.0 } + knob_w, rh));
        let resp = self.interact(id, r);
        if resp.clicked {
            *value = !*value;
        }
        self.text_in(Rect::new(r.x, r.y, (r.w - knob_w - t.pad.x).max(0.0), r.h), text, t.text, Align::Left);
        let track = Rect::new(r.right() - knob_w, r.y + ((r.h - rh) / 2.0).floor() + 2.0, knob_w, rh - 4.0);
        let on_color = t.select;
        self.fill(track, t.field);
        self.border(track, if resp.hovered { on_color } else { t.border });
        let k = track.h - 4.0;
        let kx = if *value { track.right() - k - 2.0 } else { track.x + 2.0 };
        let knob = if *value { on_color } else { t.text_dim };
        let knob = if resp.held { knob.mix(t.field, 0.25) } else { knob };
        self.fill(Rect::new(kx, track.y + 2.0, k, k), knob);
        resp.clicked
    }

    /// Horizontal slider bound to `value` in `min..=max`, moved by clicking
    /// or dragging. `step` > 0 snaps the value to multiples of it (counted
    /// from `min`). Returns true while the value changes; use
    /// [`slider_released`](Ui::slider_released) to act once at the end of a drag.
    pub fn slider(&mut self, id: &str, value: &mut f32, min: f32, max: f32, step: f32) -> bool {
        let id = self.id(id);
        let t = self.theme;
        let rh = t.row_h();
        let r = self.alloc(vec2(120.0, rh));
        let resp = self.interact(id, r);
        let span = (max - min).max(f32::EPSILON);
        let knob = (rh * 0.6).round();
        let usable = (r.w - knob).max(1.0);
        let mut changed = false;
        if resp.held {
            let mut v = min + ((self.mouse.x - r.x - knob / 2.0) / usable).clamp(0.0, 1.0) * span;
            if step > 0.0 {
                v = min + ((v - min) / step).round() * step;
            }
            let v = v.clamp(min.min(max), max.max(min));
            if v != *value {
                *value = v;
                changed = true;
            }
        }
        // remembers that a drag was going on, for slider_released
        self.set_state(id, vec2(resp.held as u8 as f32, 0.0));
        let k = ((*value - min) / span).clamp(0.0, 1.0);
        let track = Rect::new(r.x + knob / 2.0, r.y + (rh / 2.0 - 2.0).floor(), usable, 4.0);
        self.fill(track, t.field);
        self.border(track, t.border);
        self.fill(Rect::new(track.x, track.y, (usable * k).round(), track.h), t.accent);
        let kr = Rect::new((r.x + usable * k).round(), r.y + ((rh - knob) / 2.0).floor(), knob, knob);
        self.fill(kr, if resp.held { t.active } else if resp.hovered { t.hover } else { t.widget });
        self.border(kr, if resp.hovered || resp.held { t.accent } else { t.border });
        changed
    }

    /// Like [`slider`](Ui::slider), but returns true only once, when the
    /// mouse button is released after the value was changed or clicked.
    pub fn slider_released(&mut self, id: &str, value: &mut f32, min: f32, max: f32, step: f32) -> bool {
        let sid = self.id(id);
        let was_held = self.state(sid, vec2(0.0, 0.0)).x > 0.0;
        self.slider(id, value, min, max, step);
        let held = self.state(sid, vec2(0.0, 0.0)).x > 0.0;
        was_held && !held
    }
}
