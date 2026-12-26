//! The keys the application understands, in its own words.
//!
//! The application used to import `ratatui::crossterm::event` directly: the core
//! logic knew the UI framework, and swapping the terminal backend would have
//! touched the rules as well as the drawing. It also meant the rules saw things
//! they have no opinion about — key release events, media keys, focus changes.
//!
//! Now `ui` translates a terminal event into a [`Key`] and nothing else crosses
//! the border. Only what the application actually handles exists here; a key
//! that is not in [`Code`] is dropped by the adapter and never reaches the rules.

/// Which key was pressed, reduced to what the rules act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    /// A character. Case is kept: `S` is setup, `s` deletes a branch.
    Char(char),
    Enter,
    Tab,
    BackTab,
    Esc,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Backspace,
    Delete,
    /// The terminal reported "nothing", which some of them send for `Ctrl+Space`.
    Null,
}

/// Which modifiers were held.
///
/// A set of four bits, not a foreign type: `contains` is all the rules need, and
/// the adapter sets the bits the terminal reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers(u8);

impl Modifiers {
    pub const NONE: Self = Self(0);
    pub const SHIFT: Self = Self(1);
    pub const CONTROL: Self = Self(2);
    pub const ALT: Self = Self(4);

    /// True when every bit of `other` is set.
    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// The set with `other` added.
    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// One key press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub code: Code,
    pub modifiers: Modifiers,
}

impl Key {
    pub fn new(code: Code, modifiers: Modifiers) -> Self {
        Self { code, modifiers }
    }
}

#[cfg(test)]
mod tests {
    use super::{Code, Key, Modifiers};

    #[test]
    fn modifiers_are_a_set_not_a_single_value() {
        let both = Modifiers::CONTROL.union(Modifiers::ALT);
        assert!(both.contains(Modifiers::CONTROL));
        assert!(both.contains(Modifiers::ALT));
        assert!(!both.contains(Modifiers::SHIFT));
        // `contains(NONE)` is true for every set — nothing to hold is always
        // held. Callers ask for CONTROL, never for NONE.
        assert!(both.contains(Modifiers::NONE));
    }

    #[test]
    fn a_key_is_its_code_and_its_modifiers() {
        assert_eq!(
            Key::new(Code::Char('s'), Modifiers::NONE).modifiers,
            Modifiers::NONE
        );
        let ctrl_d = Key::new(Code::Char('d'), Modifiers::CONTROL);
        assert_ne!(ctrl_d, Key::new(Code::Char('d'), Modifiers::NONE));
        assert_eq!(ctrl_d.code, Code::Char('d'));
    }
}
