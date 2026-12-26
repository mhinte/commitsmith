//! The border between the terminal and the rules.
//!
//! `ui` is the only layer that knows `crossterm`; this module translates one
//! terminal event into the application's own [`Key`]. Everything the rules have
//! no opinion about is dropped here: key releases, repeats, media keys, focus
//! changes. That keeps the core free of a rendering dependency and stops events
//! the rules never asked for from wandering through the code.

use ratatui::crossterm::event::{
    KeyCode as Terminal, KeyEvent, KeyEventKind, KeyModifiers as Held,
};

use crate::application::input::{Code, Key, Modifiers};

/// Translate a terminal key event. `None` means "the rules do not handle this".
pub(crate) fn translate(event: KeyEvent) -> Option<Key> {
    // Terminals report press, repeat and release; only the press is a decision.
    if event.kind != KeyEventKind::Press {
        return None;
    }
    let code = match event.code {
        Terminal::Char(c) => Code::Char(c),
        Terminal::Enter => Code::Enter,
        Terminal::Tab => Code::Tab,
        Terminal::BackTab => Code::BackTab,
        Terminal::Esc => Code::Esc,
        Terminal::Up => Code::Up,
        Terminal::Down => Code::Down,
        Terminal::Left => Code::Left,
        Terminal::Right => Code::Right,
        Terminal::Home => Code::Home,
        Terminal::End => Code::End,
        Terminal::PageUp => Code::PageUp,
        Terminal::PageDown => Code::PageDown,
        Terminal::Backspace => Code::Backspace,
        Terminal::Delete => Code::Delete,
        Terminal::Null => Code::Null,
        // Function keys, media keys, focus events: nothing to decide.
        _ => return None,
    };
    let mut modifiers = Modifiers::NONE;
    for (held, own) in [
        (Held::SHIFT, Modifiers::SHIFT),
        (Held::CONTROL, Modifiers::CONTROL),
        (Held::ALT, Modifiers::ALT),
    ] {
        if event.modifiers.contains(held) {
            modifiers = modifiers.union(own);
        }
    }
    Some(Key::new(code, modifiers))
}

#[cfg(test)]
mod tests {
    use super::translate;
    use crate::application::input::{Code, Modifiers};
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

    #[test]
    fn a_plain_character_keeps_its_case() {
        let key = translate(KeyEvent::new(KeyCode::Char('S'), KeyModifiers::SHIFT)).unwrap();
        assert_eq!(key.code, Code::Char('S'));
        assert!(key.modifiers.contains(Modifiers::SHIFT));
    }

    #[test]
    fn control_and_alt_survive_the_border() {
        let key = translate(KeyEvent::new(
            KeyCode::Char('d'),
            KeyModifiers::CONTROL | KeyModifiers::ALT,
        ))
        .unwrap();
        assert!(key.modifiers.contains(Modifiers::CONTROL));
        assert!(key.modifiers.contains(Modifiers::ALT));
        assert!(!key.modifiers.contains(Modifiers::SHIFT));
    }

    #[test]
    fn a_release_is_not_a_decision() {
        let mut event = KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE);
        event.kind = KeyEventKind::Release;
        assert_eq!(translate(event), None, "only presses reach the rules");
    }

    #[test]
    fn a_repeat_is_not_a_decision_either() {
        let mut event = KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE);
        event.kind = KeyEventKind::Repeat;
        assert_eq!(translate(event), None, "holding a key does not repeat it");
    }

    #[test]
    fn keys_the_rules_never_see_are_dropped_here() {
        for code in [
            KeyCode::F(5),
            KeyCode::Media(ratatui::crossterm::event::MediaKeyCode::Play),
            KeyCode::Insert,
        ] {
            assert_eq!(
                translate(KeyEvent::new(code, KeyModifiers::NONE)),
                None,
                "{code:?} has no meaning in the rules"
            );
        }
    }

    #[test]
    fn every_code_the_rules_use_is_translated() {
        // The list mirrors `input::Code`; a new variant there without a line
        // here would be a key that silently does nothing.
        for (terminal, own) in [
            (KeyCode::Char('x'), Code::Char('x')),
            (KeyCode::Enter, Code::Enter),
            (KeyCode::Tab, Code::Tab),
            (KeyCode::BackTab, Code::BackTab),
            (KeyCode::Esc, Code::Esc),
            (KeyCode::Up, Code::Up),
            (KeyCode::Down, Code::Down),
            (KeyCode::Left, Code::Left),
            (KeyCode::Right, Code::Right),
            (KeyCode::Home, Code::Home),
            (KeyCode::End, Code::End),
            (KeyCode::PageUp, Code::PageUp),
            (KeyCode::PageDown, Code::PageDown),
            (KeyCode::Backspace, Code::Backspace),
            (KeyCode::Delete, Code::Delete),
            (KeyCode::Null, Code::Null),
        ] {
            assert_eq!(
                translate(KeyEvent::new(terminal, KeyModifiers::NONE)).map(|key| key.code),
                Some(own),
                "{terminal:?}"
            );
        }
    }
}
