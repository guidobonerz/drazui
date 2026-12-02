//! Viewport: an area the application renders itself (a CAD canvas, a 3D
//! view, a plot), with the raw mouse and wheel input it needs.

use crate::geom::{vec2, Rect, Vec2};
use crate::ui::{Cmd, Id, Ui};

/// Mouse button, as used by [`ViewportResp`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Button {
    Left = 0,
    Right = 1,
    Middle = 2,
}

impl Button {
    pub const ALL: [Button; 3] = [Button::Left, Button::Right, Button::Middle];
}

/// What a [`viewport`](Ui::viewport) saw this frame. Positions and movement
/// are in logical units (device pixels divided by `theme.scale`), relative to
/// the top-left corner of the viewport.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewportResp {
    pub id: Id,
    /// Area of the viewport in logical units.
    pub rect: Rect,
    /// Area in device pixels, snapped and clipped like everything drazui
    /// draws: where the renderer draws the content.
    pub rect_px: Rect,
    /// `theme.scale`: device pixels per logical unit.
    pub scale: f32,
    /// The mouse is over the viewport (not hidden by a popup or dialog).
    pub hovered: bool,
    /// Mouse position relative to `rect`, while hovered or dragging.
    pub mouse: Option<Vec2>,
    /// Mouse movement since the previous frame.
    pub mouse_delta: Vec2,
    /// Per [`Button`]: went down over the viewport this frame.
    pub pressed: [bool; 3],
    /// Per [`Button`]: held after a press over the viewport. Stays true when
    /// the mouse leaves the viewport until the button is released.
    pub dragging: [bool; 3],
    /// Per [`Button`]: released this frame, ending a drag that started here.
    pub released: [bool; 3],
    /// The left press of this frame is the second one of a double-click.
    pub double_clicked: bool,
    /// Wheel movement in lines while hovered (positive y = up). The viewport
    /// takes it, so scroll areas around it do not scroll as well.
    pub scroll: Vec2,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

impl ViewportResp {
    pub fn pressed(&self, b: Button) -> bool {
        self.pressed[b as usize]
    }

    pub fn dragging(&self, b: Button) -> bool {
        self.dragging[b as usize]
    }

    pub fn released(&self, b: Button) -> bool {
        self.released[b as usize]
    }

    /// Movement while dragging with `b`, zero otherwise. Pan with
    /// `drag(Button::Middle)`.
    pub fn drag(&self, b: Button) -> Vec2 {
        if self.dragging[b as usize] {
            self.mouse_delta
        } else {
            Vec2::ZERO
        }
    }

    /// A left press and release without leaving the viewport in between, a
    /// plain click (a renderer decides itself how far the mouse may move).
    pub fn clicked(&self) -> bool {
        self.released[0] && self.mouse.is_some_and(|m| m.x >= 0.0 && m.y >= 0.0 && m.x < self.rect.w && m.y < self.rect.h)
    }
}

/// Where a viewport sits in the draw list, see [`Ui::viewport_layers`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewportLayer {
    pub id: Id,
    /// Area to draw into, in device pixels (already clipped).
    pub rect: Rect,
    /// Number of draw commands before the viewport: draw
    /// `ui.draws().take(at)`, then the content, then the rest.
    pub at: usize,
}

impl Ui {
    /// An area the application draws itself, filling the remaining space of
    /// the current layout (or the size set with [`size`](Ui::size)). drazui
    /// draws only the background; read the input from the returned
    /// [`ViewportResp`] and draw the content at the place reported by
    /// [`viewport_layers`](Ui::viewport_layers), so menus, popups and dialogs
    /// stay on top of it. Pair it with
    /// [`context_menu`](Ui::context_menu) for a right-click menu.
    ///
    /// Inside a popup or dialog it still reports input, but gets no layer.
    pub fn viewport(&mut self, id: &str) -> ViewportResp {
        let id = self.id(id);
        let r = self.alloc_fill(Vec2::ZERO);
        let bg = self.theme.bg;
        self.fill(r, bg);
        let clip = self.clip();

        // Left button: the usual press/hold tracking of `interact`.
        let left = self.interact(id, r);
        let hovered = self.hit(r) && self.disabled == 0;
        let mut resp = ViewportResp {
            id,
            rect: r,
            rect_px: self.dev(r.intersect(clip)),
            scale: self.theme.scale,
            hovered,
            mouse_delta: self.mouse_delta,
            double_clicked: left.double_clicked,
            shift: self.input.shift,
            ctrl: self.input.ctrl,
            alt: self.input.alt,
            meta: self.input.meta,
            ..ViewportResp::default()
        };
        resp.pressed[0] = left.pressed;
        resp.dragging[0] = left.held;
        resp.released[0] = self.released && self.active == id;

        // Right and middle buttons: captured on a press over the viewport.
        let presses = [self.rpressed, self.mpressed];
        let downs = [self.input.right, self.input.middle];
        for k in 0..2 {
            if hovered && presses[k] {
                self.captured[k] = id;
                resp.pressed[k + 1] = true;
            }
            if self.captured[k] == id {
                resp.dragging[k + 1] = downs[k];
                resp.released[k + 1] = !downs[k];
            }
        }

        if hovered || resp.dragging.iter().any(|&d| d) || resp.released.iter().any(|&d| d) {
            resp.mouse = Some(vec2(self.mouse.x - r.x, self.mouse.y - r.y));
        }
        if hovered && self.input.scroll != Vec2::ZERO {
            resp.scroll = self.input.scroll;
            self.input.scroll = Vec2::ZERO;
        }

        // The content goes here; then the clip is set again, so the commands
        // after the split start from a known state in any renderer. Popups
        // and dialogs draw into the overlay list, which has no layers.
        if !self.in_popup {
            self.viewports.push(ViewportLayer { id, rect: resp.rect_px, at: self.cmds.len() });
            self.cmds.push(Cmd::Clip(self.dev(clip)));
        }
        self.last = r;
        resp
    }

    /// The viewports of the last frame, in draw order.
    pub fn viewport_layers(&self) -> &[ViewportLayer] {
        &self.viewports
    }
}
