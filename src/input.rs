use crate::geom::Vec2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    Backspace,
    Delete,
    Enter,
    Escape,
    /// Select the whole text of the focused field (Ctrl + A).
    SelectAll,
    /// Copy the selection to [`Ui::clipboard`](crate::Ui::clipboard) (Ctrl + C).
    Copy,
    /// Like `Copy`, and delete the selection (Ctrl + X).
    Cut,
    /// Insert [`Ui::clipboard`](crate::Ui::clipboard) (Ctrl + V).
    Paste,
    /// A letter, digit, punctuation or space key, for shortcuts. Letters are
    /// lowercase and the character is the unshifted one: Shift + R is
    /// `Char('r')` with [`Input::shift`] set. Space is `Char(' ')`.
    ///
    /// Sent in addition to [`Input::text`], so a shortcut handler should
    /// ignore it while [`Ui::wants_keyboard`](crate::Ui::wants_keyboard) is
    /// true. For Ctrl + A / C / X / V backends send `SelectAll`, `Copy`,
    /// `Cut` and `Paste` instead.
    Char(char),
    /// Function key F1..F24.
    F(u8),
}

/// Fill this in before every [`Ui::begin`](crate::Ui::begin).
/// `text`, `keys` and `scroll` are per-frame events and are cleared by `end`.
#[derive(Default)]
pub struct Input {
    /// Mouse position in device pixels.
    pub mouse: Vec2,
    /// Left mouse button state.
    pub down: bool,
    /// Right mouse button state (opens context menus).
    pub right: bool,
    /// Middle mouse button state (panning in canvas-like widgets).
    pub middle: bool,
    /// Shift key state: arrows, Home / End and clicks extend the selection.
    pub shift: bool,
    /// Control key state.
    pub ctrl: bool,
    /// Alt key state (Option on macOS).
    pub alt: bool,
    /// Windows / Super key state, Command on macOS.
    pub meta: bool,
    /// Seconds since the previous frame (drives toasts). 0 is treated as 1/60.
    pub dt: f32,
    /// Wheel movement in lines (positive y = scroll up).
    pub scroll: Vec2,
    /// Characters typed this frame.
    pub text: String,
    /// Keys pressed this frame (including repeats).
    pub keys: Vec<Key>,
}

impl Input {
    /// True if `key` was pressed this frame.
    pub fn pressed(&self, key: Key) -> bool {
        self.keys.contains(&key)
    }

    /// The platform's shortcut modifier: Command on macOS, Ctrl elsewhere.
    pub fn command(&self) -> bool {
        if cfg!(target_os = "macos") {
            self.meta
        } else {
            self.ctrl
        }
    }

    /// True if `key` was pressed this frame with exactly these modifiers
    /// (`command` as in [`Input::command`]). Alt and Shift must match too.
    pub fn shortcut(&self, command: bool, shift: bool, alt: bool, key: Key) -> bool {
        self.command() == command && self.shift == shift && self.alt == alt && self.pressed(key)
    }
}
