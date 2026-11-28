//! One table of bindings, and every surface that shows them reads it.
//!
//! Before this, five places advertised keys: the footer per tab, the help overlay,
//! the two wizards and the miniature view. They disagreed — `C-k` in one, `Ctrl+K`
//! in another — and three of the bindings collided with the terminals people
//! actually use:
//!
//! - `Ctrl+K` is "clear terminal" in VS Code,
//! - `Ctrl+S` is XOFF: it stops the output until `Ctrl+Q`,
//! - `Ctrl+Space` is autocompletion in IDEs and is swallowed by some Windows
//!   terminals,
//! - `Ctrl+Q` is XON, the counterpart that resumes the stopped output.
//!
//! Marc's decision (27.11.2026): no keymap profiles — one set that works
//! everywhere. The four keys above are gone. What replaced them:
//!
//! - `Ctrl+Enter` writes the message (it already existed and collides nowhere),
//! - `Ctrl+U` clears the field (readline's kill-line, passed by every terminal),
//! - `Ctrl+P` opens the palette, which reaches every action that lost its key.

use crate::application::tabs::Tab;

use crate::application::input::{Code as KeyCode, Key as KeyEvent, Modifiers as KeyModifiers};

/// What a key does. The palette runs the same actions, so an action exists once
/// even when it has lost its own key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    ClearField,
    Finish,
    NewCommit,
    Amend,
    Suggest,
    Reuse,
    TypePicker,
    ProfilePicker,
    ToggleCompact,
    Setup,
    Help,
    Palette,
    Quit,
}

impl Action {
    /// The word the palette shows and the help text uses.
    pub fn label(self) -> &'static str {
        match self {
            Self::ClearField => "clear the field",
            Self::Finish => "write the message",
            Self::NewCommit => "start a new, empty commit",
            Self::Amend => "amend the last commit",
            Self::Suggest => "suggestions for this field",
            Self::Reuse => "reuse a recent commit",
            Self::TypePicker => "pick the type",
            Self::ProfilePicker => "switch the type profile",
            Self::ToggleCompact => "fold or unfold the form",
            Self::Setup => "setup",
            Self::Help => "help",
            Self::Palette => "commands",
            Self::Quit => "quit",
        }
    }

    /// The value stored in a palette entry, so a picked entry can be turned back
    /// into an action without a second table.
    pub fn key(self) -> &'static str {
        match self {
            Self::ClearField => "clear",
            Self::Finish => "finish",
            Self::NewCommit => "new",
            Self::Amend => "amend",
            Self::Suggest => "suggest",
            Self::Reuse => "reuse",
            Self::TypePicker => "type",
            Self::ProfilePicker => "profile",
            Self::ToggleCompact => "fold",
            Self::Setup => "setup",
            Self::Help => "help",
            Self::Palette => "palette",
            Self::Quit => "quit",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        [
            Self::ClearField,
            Self::Finish,
            Self::NewCommit,
            Self::Amend,
            Self::Suggest,
            Self::Reuse,
            Self::TypePicker,
            Self::ProfilePicker,
            Self::ToggleCompact,
            Self::Setup,
            Self::Help,
            Self::Palette,
            Self::Quit,
        ]
        .into_iter()
        .find(|action| action.key() == key)
    }

    /// Whether this action applies to the tab that has the keyboard.
    ///
    /// A command that does not apply is not consumed, so the key falls through
    /// to the tab's own handler instead of doing nothing.
    pub fn available(self, tab: Tab) -> bool {
        match self {
            Self::ClearField
            | Self::Finish
            | Self::NewCommit
            | Self::Amend
            | Self::Suggest
            | Self::Reuse
            | Self::TypePicker
            | Self::ProfilePicker
            | Self::ToggleCompact => tab == Tab::Commit,
            Self::Setup | Self::Help | Self::Palette | Self::Quit => true,
        }
    }

    /// Everything the palette offers, in the order it reads best.
    pub const PALETTE: [Self; 11] = [
        Self::Suggest,
        Self::Reuse,
        Self::TypePicker,
        Self::ProfilePicker,
        Self::ClearField,
        Self::NewCommit,
        Self::Amend,
        Self::ToggleCompact,
        Self::Setup,
        Self::Help,
        Self::Quit,
    ];
}

/// One advertised key: how it is written, what it does, where, and whether the
/// footer may show it.
#[derive(Debug, Clone, Copy)]
pub struct Binding {
    /// The one spelling used everywhere. `Ctrl+Enter`, never `C-Enter`.
    pub keys: &'static str,
    pub tab: Tab,
    /// How the footer names it. Short: the footer has one row.
    pub label: &'static str,
    /// False for the ones that only live in the help overlay: a footer has room
    /// for a handful, the help for all of them.
    pub in_footer: bool,
    pub help: &'static str,
}

const fn key(
    keys: &'static str,
    label: &'static str,
    tab: Tab,
    in_footer: bool,
    help: &'static str,
) -> Binding {
    Binding {
        keys,
        tab,
        label,
        in_footer,
        help,
    }
}

/// A binding without an action: navigation that needs no handler of its own.
/// `key` and `note` read the same now; the name says what the row is for.
const fn note(
    keys: &'static str,
    label: &'static str,
    tab: Tab,
    in_footer: bool,
    help: &'static str,
) -> Binding {
    Binding {
        keys,
        tab,
        label,
        in_footer,
        help,
    }
}

use Tab::{Branches, Commit, History};

/// The whole set, in the order each surface shows it.
pub const BINDINGS: &[Binding] = &[
    // Composer
    note("Tab", "next", Commit, true, "next field"),
    note("↑ ↓", "move", Commit, false, "previous or next field"),
    note(
        "← →",
        "caret",
        Commit,
        false,
        "move the caret inside the field",
    ),
    note(
        "Space",
        "type",
        Commit,
        true,
        "open the type list while the type field is active, otherwise type a space",
    ),
    note(
        "Enter",
        "ok",
        Commit,
        false,
        "open the list for the active field",
    ),
    key(
        "Ctrl+U",
        "clear",
        Commit,
        true,
        "clear this field, the type stays",
    ),
    key("Ctrl+D", "message", Commit, true, "write the message"),
    note(
        "Ctrl+Enter",
        "message",
        Commit,
        false,
        "write the message too, where the terminal sends it",
    ),
    key(
        "Ctrl+P",
        "commands",
        Commit,
        true,
        "commands: everything without a key of its own",
    ),
    key("Ctrl+N", "new", Commit, false, "start a new, empty commit"),
    key("Ctrl+O", "fold", Commit, true, "fold or unfold the form"),
    note("S", "setup", Commit, false, "setup"),
    note("?", "help", Commit, true, "help"),
    note("1-3", "tabs", Commit, true, "tabs"),
    // Branches
    note("↑ ↓", "move", Branches, true, "move"),
    note("Enter", "checkout", Branches, true, "checkout"),
    note("d", "delete", Branches, true, "delete"),
    note("m", "merge", Branches, true, "merge"),
    note("Tab", "pane", Branches, true, "switch pane"),
    note("Space", "stage", Branches, true, "stage the file"),
    note("n", "new branch", Branches, true, "new branch"),
    note("f", "fetch", Branches, true, "fetch"),
    note("r", "unstage", Branches, false, "unstage the file"),
    note("x", "discard", Branches, false, "discard the change"),
    note("z", "stash", Branches, false, "stash"),
    key("Ctrl+P", "commands", Branches, true, "commands"),
    note("?", "help", Branches, true, "help"),
    note("1-3", "tabs", Branches, true, "tabs"),
    // History
    note("↑ ↓", "move", History, true, "move"),
    note("/", "filter", History, true, "filter"),
    note("e", "export notes", History, true, "export the notes"),
    note("b", "window", History, true, "switch the window"),
    note("c", "clear filter", History, true, "clear the filter"),
    note(
        "E",
        "edit message",
        History,
        true,
        "edit the message of a local commit",
    ),
    key("Ctrl+P", "commands", History, true, "commands"),
    note("?", "help", History, true, "help"),
    note("1-3", "tabs", History, true, "tabs"),
];

/// The footer row for a tab: the keys that fit, most important first.
pub fn footer(tab: Tab) -> Vec<(&'static str, &'static str)> {
    BINDINGS
        .iter()
        .filter(|binding| binding.tab == tab && binding.in_footer)
        .map(|binding| (binding.keys, binding.label))
        .collect()
}

/// The help overlay for a tab: everything, including the keys the footer drops.
pub fn help(tab: Tab) -> Vec<(&'static str, &'static str)> {
    BINDINGS
        .iter()
        .filter(|binding| binding.tab == tab)
        .map(|binding| (binding.keys, binding.help))
        .collect()
}

/// The entries that fit into `budget` cells.
///
/// A tab's first `essentials` keys and the two globals at the end (`?`, `1-3`)
/// come first — a help you cannot find and a tab you cannot leave are worse than
/// a missing hint — and the hints in between fill whatever is left. The result
/// keeps the table's order, because that is the order the eye reads.
///
/// One entry always stays, even when it does not fit: a row that shows nothing is
/// worse than a row that is cut.
///
/// This is the one rule for the footer and the miniature view. Before, each had
/// its own loop, and the small terminal lost `?` and `1-3` entirely.
pub fn fitting(
    entries: &[(&'static str, &'static str)],
    essentials: usize,
    budget: usize,
) -> Vec<(&'static str, &'static str)> {
    if entries.is_empty() {
        return Vec::new();
    }
    let last = entries.len() - 1;
    let essential_upto = essentials.min(entries.len());
    let mut priority: Vec<usize> = (0..essential_upto).collect();
    for global in [last.saturating_sub(1), last] {
        if entries.len() > essential_upto && !priority.contains(&global) {
            priority.push(global);
        }
    }
    let taken = priority.clone();
    priority.extend((essential_upto..last).filter(|index| !taken.contains(index)));

    let mut chosen: Vec<usize> = Vec::new();
    for index in priority {
        let mut candidate = chosen.clone();
        candidate.push(index);
        candidate.sort_unstable();
        let rows: Vec<(&'static str, &'static str)> =
            candidate.iter().map(|i| entries[*i]).collect();
        if chosen.is_empty() || measure(&rows) <= budget {
            chosen = candidate;
        }
    }
    chosen.iter().map(|index| entries[*index]).collect()
}

/// Cells a row of entries takes, with one space between them.
pub fn measure(entries: &[(&str, &str)]) -> usize {
    entries
        .iter()
        .enumerate()
        .map(|(index, (key, label))| {
            let own = key.chars().count() + label.chars().count() + 3;
            if index == 0 { own } else { own + 1 }
        })
        .sum()
}

/// Command keys, resolved once./// Command keys, resolved once.
///
/// These are the combinations that mean the same thing wherever the keyboard is
/// (quit, the palette) or the same thing on the composer (write, clear, fold).
/// `handle_key` asks this function instead of matching `KeyCode` again — the
/// table above says which key, this says what it means.
///
/// Letter keys without a modifier are **not** here: they mean different things
/// per pane, and inventing a global meaning for `d` would break the branch list.
pub fn from_event(key: KeyEvent) -> Option<Action> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    if !ctrl {
        return None;
    }
    match key.code {
        KeyCode::Char('c') => Some(Action::Quit),
        KeyCode::Char('p') => Some(Action::Palette),
        KeyCode::Char('u') => Some(Action::ClearField),
        // Ctrl+D is a plain control character, so every terminal sends it;
        // Ctrl+Enter is an extra for the terminals that report it.
        KeyCode::Char('d') | KeyCode::Enter => Some(Action::Finish),
        KeyCode::Char('n') => Some(Action::NewCommit),
        KeyCode::Char('t') => Some(Action::TypePicker),
        KeyCode::Char('a') => Some(Action::Amend),
        KeyCode::Char('o') => Some(Action::ToggleCompact),
        _ => None,
    }
}

/// The palette entries for a tab: label and the value that identifies the action.
///
/// Only what applies here: a palette that offers "write the message" on the
/// branch list is a menu of things that do nothing.
pub fn palette_entries(tab: Tab) -> Vec<(String, String)> {
    Action::PALETTE
        .iter()
        .filter(|action| action.available(tab))
        .map(|action| (action.label().to_string(), action.key().to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Action, BINDINGS, footer, help, palette_entries};
    use crate::application::tabs::Tab;

    #[test]
    fn no_binding_collides_with_a_terminal_or_an_ide() {
        // The four keys that used to freeze, swallow or hijack the screen.
        for forbidden in ["Ctrl+K", "Ctrl+S", "Ctrl+Space", "Ctrl+Q"] {
            assert!(
                !BINDINGS.iter().any(|binding| binding.keys == forbidden),
                "{forbidden} is claimed by terminals and IDEs"
            );
        }
    }

    #[test]
    fn one_spelling_everywhere() {
        for binding in BINDINGS {
            assert!(!binding.keys.starts_with("C-"), "{}", binding.keys);
            assert!(!binding.keys.contains("Up/Down"), "{}", binding.keys);
            assert!(!binding.keys.contains("Ctrl+K"), "{}", binding.keys);
        }
    }

    #[test]
    fn every_footer_entry_comes_from_the_table() {
        for tab in Tab::ALL {
            let entries = footer(tab);
            assert!(!entries.is_empty(), "{tab:?} has no footer");
            for (keys, _) in entries {
                assert!(
                    BINDINGS
                        .iter()
                        .any(|binding| binding.tab == tab && binding.keys == keys),
                    "{keys} on {tab:?} is not in the table"
                );
            }
        }
    }

    #[test]
    fn the_help_shows_at_least_what_the_footer_shows() {
        for tab in Tab::ALL {
            let help_keys: Vec<&str> = help(tab).into_iter().map(|(keys, _)| keys).collect();
            for (keys, _) in footer(tab) {
                assert!(
                    help_keys.contains(&keys),
                    "{keys} is advertised in the footer of {tab:?} but missing from its help"
                );
            }
        }
    }

    #[test]
    fn the_palette_reaches_the_actions_that_lost_their_key() {
        let entries = palette_entries(Tab::Commit);
        for action in [Action::Suggest, Action::Reuse] {
            assert!(
                entries.iter().any(|(_, key)| key == action.key()),
                "{} must stay reachable through the palette",
                action.label()
            );
        }
    }

    #[test]
    fn the_command_keys_are_resolved_from_one_place() {
        use super::{Action, from_event};
        use crate::application::input::{
            Code as KeyCode, Key as KeyEvent, Modifiers as KeyModifiers,
        };

        let ctrl = |code| KeyEvent::new(code, KeyModifiers::CONTROL);
        assert_eq!(from_event(ctrl(KeyCode::Char('c'))), Some(Action::Quit));
        assert_eq!(from_event(ctrl(KeyCode::Char('p'))), Some(Action::Palette));
        assert_eq!(
            from_event(ctrl(KeyCode::Char('u'))),
            Some(Action::ClearField)
        );
        assert_eq!(from_event(ctrl(KeyCode::Char('d'))), Some(Action::Finish));
        assert_eq!(
            from_event(ctrl(KeyCode::Char('n'))),
            Some(Action::NewCommit)
        );
        assert_eq!(
            from_event(ctrl(KeyCode::Char('t'))),
            Some(Action::TypePicker)
        );
        assert_eq!(from_event(ctrl(KeyCode::Char('a'))), Some(Action::Amend));
        assert_eq!(
            from_event(ctrl(KeyCode::Char('o'))),
            Some(Action::ToggleCompact)
        );
        // Without the modifier a letter belongs to whatever pane has the keyboard.
        assert_eq!(
            from_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE)),
            None
        );
        // The four keys the terminal claims resolve to nothing, ever.
        for code in [
            KeyCode::Char('k'),
            KeyCode::Char('s'),
            KeyCode::Char('q'),
            KeyCode::Char(' '),
        ] {
            assert_eq!(from_event(ctrl(code)), None, "{code:?}");
        }
    }

    #[test]
    fn a_composer_action_is_not_taken_on_another_tab() {
        use super::Action;
        use crate::application::tabs::Tab;
        for action in [
            Action::Finish,
            Action::ClearField,
            Action::NewCommit,
            Action::Amend,
            Action::ToggleCompact,
        ] {
            assert!(action.available(Tab::Commit), "{action:?}");
            assert!(!action.available(Tab::Branches), "{action:?}");
        }
        for action in [Action::Quit, Action::Palette, Action::Help] {
            assert!(action.available(Tab::Branches), "{action:?}");
        }
    }

    #[test]
    fn the_palette_only_offers_what_the_tab_can_do() {
        use super::palette_entries;
        let composer = palette_entries(Tab::Commit);
        // `Finish` and `Palette` keep their own keys and are not in the palette.
        assert!(composer.iter().any(|(_, key)| key == "clear"));
        assert!(composer.iter().any(|(_, key)| key == "amend"));

        let branches = palette_entries(Tab::Branches);
        assert!(
            !branches.iter().any(|(_, key)| key == "finish"),
            "the branch list cannot write a commit message: {branches:?}"
        );
        assert!(branches.iter().any(|(_, key)| key == "quit"));
        assert!(branches.iter().any(|(_, key)| key == "help"));
    }

    #[test]
    fn an_action_survives_the_round_trip_through_its_key() {
        for action in Action::PALETTE {
            assert_eq!(Action::from_key(action.key()), Some(action));
        }
        assert_eq!(Action::from_key("nonsense"), None);
    }
}
