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
//! - `Ctrl+C` writes the message, `Ctrl+D` clears the active field,
//! - `Ctrl+R` offers suggestions, and `Ctrl+P` opens the command palette.

use crate::application::tabs::Tab;

use crate::application::Panel;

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
            | Self::ProfilePicker => tab == Tab::Commit,
            Self::Setup | Self::Help | Self::Palette | Self::Quit => true,
        }
    }

    /// Everything the palette offers, in the order it reads best.
    pub const PALETTE: [Self; 10] = [
        Self::Suggest,
        Self::Reuse,
        Self::TypePicker,
        Self::ProfilePicker,
        Self::ClearField,
        Self::NewCommit,
        Self::Amend,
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
    /// Which pane of the tab the row belongs to; `None` for the whole tab.
    ///
    /// The footer of tab 2 shows three different rows depending on where the
    /// cursor is. This field is what used to be a second, hand-kept table in
    /// `tabs.rs` — same knowledge, two homes, and they disagreed.
    pub panel: Option<Panel>,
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
        panel: None,
        label,
        in_footer,
        help,
    }
}

/// The same row, but only while that pane has the cursor.
const fn pane(binding: Binding, panel: Panel) -> Binding {
    Binding {
        panel: Some(panel),
        ..binding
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
        panel: None,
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
        "Enter",
        "ok",
        Commit,
        false,
        "open the list for the active field",
    ),
    // Marc, 29.11.2026: create, delete, suggest — and Esc quits.
    key(
        "Ctrl+C",
        "create",
        Commit,
        true,
        "write the message and exit",
    ),
    note(
        "Ctrl+Enter",
        "create",
        Commit,
        false,
        "write the message too, where the terminal sends it",
    ),
    key(
        "Ctrl+D",
        "delete",
        Commit,
        true,
        "clear this field, the type stays",
    ),
    // Help only: the footer has room for the two keys a commit needs, and a
    // fourth command would push the tab hint off an 80 column terminal.
    key(
        "Ctrl+R",
        "suggest",
        Commit,
        false,
        "suggestions for this field",
    ),
    // Help only: the palette is a power key, and its label costs 18 cells the
    // footer does not have on an 80 column terminal.
    key(
        "Ctrl+P",
        "commands",
        Commit,
        false,
        "commands: everything without a key of its own",
    ),
    key("Ctrl+N", "new", Commit, false, "start a new, empty commit"),
    note("S", "setup", Commit, false, "setup"),
    note(
        "Esc",
        "quit",
        Commit,
        // Help only: a footer that names the quit key has no room for the
        // keys a commit needs.
        false,
        "quit · Esc closes a dialog first",
    ),
    note("?", "help", Commit, true, "help"),
    // No label: "tabs" cost four cells the footer does not have at 80 columns,
    // and the key says what it does.
    note("Alt+1-3", "", Commit, true, "switch tab, also while typing"),
    // Branches — the pane that has the cursor decides which rows show.
    pane(
        note("Enter", "checkout", Branches, true, "checkout"),
        Panel::Branches,
    ),
    pane(
        note("Ctrl+D", "delete", Branches, true, "delete"),
        Panel::Branches,
    ),
    // `Ctrl+M` would be the obvious key for merge, but it is Enter: a terminal
    // sends CR for both, so the two cannot be told apart. `M` it is.
    pane(note("M", "merge", Branches, true, "merge"), Panel::Branches),
    pane(
        note("n", "new branch", Branches, true, "new branch"),
        Panel::Branches,
    ),
    pane(note("f", "fetch", Branches, true, "fetch"), Panel::Branches),
    pane(
        note("Space", "stage", Branches, true, "stage the file"),
        Panel::Files,
    ),
    pane(
        note("v", "diff", Branches, true, "show the diff"),
        Panel::Files,
    ),
    pane(
        note("r", "unstage", Branches, false, "unstage the file"),
        Panel::Files,
    ),
    pane(
        note("x", "discard", Branches, false, "discard the change"),
        Panel::Files,
    ),
    pane(note("z", "stash", Branches, false, "stash"), Panel::Files),
    pane(note("↓ ↑", "scroll", Branches, true, "scroll"), Panel::Diff),
    pane(
        note("PgUp PgDn", "page", Branches, true, "page"),
        Panel::Diff,
    ),
    pane(
        note("Esc", "close", Branches, true, "close the diff"),
        Panel::Diff,
    ),
    pane(
        note("Tab", "pane", Branches, true, "switch pane"),
        Panel::Branches,
    ),
    pane(
        note("Tab", "pane", Branches, true, "switch pane"),
        Panel::Files,
    ),
    pane(
        note("Tab", "pane", Branches, true, "switch pane"),
        Panel::Diff,
    ),
    key("Ctrl+P", "commands", Branches, true, "commands"),
    note(
        "Esc",
        "quit",
        Branches,
        false,
        "quit · Esc closes a dialog first",
    ),
    note("?", "help", Branches, true, "help"),
    note("Alt+1-3", "", Branches, true, "switch tab"),
    // History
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
    note(
        "Tab",
        "pane",
        History,
        true,
        "switch between the commit list and the release text",
    ),
    key("Ctrl+P", "commands", History, true, "commands"),
    note(
        "Esc",
        "quit",
        History,
        // Help only: a footer that names the quit key has no room for the
        // keys a commit needs.
        false,
        "quit · Esc closes a dialog first",
    ),
    note("?", "help", History, true, "help"),
    note("Alt+1-3", "", History, true, "switch tab"),
];

/// The footer row: the keys of this tab, narrowed to the pane that has the
/// cursor. One table, one answer — `tabs.rs` used to keep a second list here.
pub fn rows(tab: Tab, panel: Panel) -> Vec<(&'static str, &'static str)> {
    BINDINGS
        .iter()
        .filter(|binding| binding.tab == tab && binding.in_footer)
        .filter(|binding| binding.panel.is_none() || binding.panel == Some(panel))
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

/// Bindings shared by every tab, taken from the same table as the tab help.
pub fn global_help() -> Vec<(&'static str, &'static str)> {
    BINDINGS
        .iter()
        .filter(|binding| binding.tab == Tab::Commit)
        .filter(|binding| matches!(binding.keys, "Alt+1-3" | "Esc"))
        .map(|binding| (binding.keys, binding.help))
        .collect()
}

/// The entries that fit into `budget` cells.
///
/// A tab's first `essentials` keys and the two globals at the end (`?`, `Alt+1-3`)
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

/// Command keys, resolved once.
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
        // Marc, 29.11.2026: `Ctrl+C` creates the commit, `Esc` quits. Before
        // this, `Ctrl+C` quit — the one key every other program uses for
        // "interrupt" was the one we asked people to press on purpose.
        KeyCode::Char('c') => Some(Action::Finish),
        // `Ctrl+D` deletes the field; `Ctrl+U` (readline's kill-line) is gone
        // with it — two keys for one job was the redundancy Marc complained
        // about.
        KeyCode::Char('d') => Some(Action::ClearField),
        KeyCode::Char('r') => Some(Action::Suggest),
        KeyCode::Char('p') => Some(Action::Palette),
        KeyCode::Char('n') => Some(Action::NewCommit),
        KeyCode::Char('t') => Some(Action::TypePicker),
        KeyCode::Char('a') => Some(Action::Amend),
        // For the terminals that report it: `Ctrl+Enter` is the same request.
        KeyCode::Enter => Some(Action::Finish),
        _ => None,
    }
}

/// A key press that a palette entry stands for.
///
/// The palette offers the letters of tabs 2 and 3, where a letter *is* the
/// action. Rather than a second copy of every handler, the entry carries the key
/// and the palette presses it: one implementation, reached two ways.
pub fn press_for(value: &str) -> Option<KeyEvent> {
    let (value, modifiers) = match value.strip_prefix("Ctrl+") {
        Some(rest) => (rest, KeyModifiers::CONTROL),
        None => (value, KeyModifiers::NONE),
    };
    let code = match value {
        "Space" => KeyCode::Char(' '),
        "Tab" => KeyCode::Tab,
        "Enter" => KeyCode::Enter,
        "Backspace" => KeyCode::Backspace,
        other => {
            let mut chars = other.chars();
            let c = chars.next()?;
            if chars.next().is_some() {
                return None;
            }
            // The table spells `Ctrl+C` for the reader; a terminal sends
            // `Char('c')` with the control modifier, never `Char('C')`. Without
            // this, the palette presses a key no handler matches (E15-0).
            let c = if modifiers.contains(KeyModifiers::CONTROL) && c.is_ascii_uppercase() {
                c.to_ascii_lowercase()
            } else {
                c
            };
            KeyCode::Char(c)
        }
    };
    Some(KeyEvent::new(code, modifiers))
}

/// Command keys that only exist as a letter, for the palette of a tab.
///
/// Anything with a modifier, a navigation key or a multi-key note stays out: the
/// palette must not become a list of "↑ ↓".
pub fn letter_commands(tab: Tab) -> Vec<(String, String)> {
    BINDINGS
        .iter()
        .filter(|binding| binding.tab == tab)
        // What `press_for` can turn back into a key. `?` and `Ctrl+P` stay out:
        // help and the palette are already in the palette as actions.
        .filter(|binding| press_for(binding.keys).is_some())
        .filter(|binding| !matches!(binding.keys, "?" | "Ctrl+P"))
        .map(|binding| (binding.help.to_string(), binding.keys.to_string()))
        .collect()
}

/// The palette entries for a tab: label and the value that identifies the action.
///
/// Only what applies here: a palette that offers "write the message" on the
/// branch list is a menu of things that do nothing.
pub fn palette_entries(tab: Tab) -> Vec<(String, String)> {
    let mut entries: Vec<(String, String)> = Action::PALETTE
        .iter()
        .filter(|action| action.available(tab))
        .map(|action| (action.label().to_string(), action.key().to_string()))
        .collect();
    if tab != Tab::Commit {
        entries.extend(letter_commands(tab));
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::{Action, BINDINGS, help, palette_entries, rows};
    use crate::application::Panel;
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
            let entries = rows(tab, Panel::Branches);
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
            for (keys, _) in rows(tab, Panel::Branches) {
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
        // Marc, 29.11.2026: Ctrl+C creates, Esc quits — Ctrl+C is not quit.
        assert_eq!(from_event(ctrl(KeyCode::Char('c'))), Some(Action::Finish));
        assert_eq!(from_event(ctrl(KeyCode::Char('p'))), Some(Action::Palette));
        assert_eq!(
            from_event(ctrl(KeyCode::Char('d'))),
            Some(Action::ClearField)
        );
        assert_eq!(from_event(ctrl(KeyCode::Char('r'))), Some(Action::Suggest));
        // Ctrl+U is gone: one key for one job.
        assert_eq!(from_event(ctrl(KeyCode::Char('u'))), None);
        assert_eq!(
            from_event(ctrl(KeyCode::Char('n'))),
            Some(Action::NewCommit)
        );
        assert_eq!(
            from_event(ctrl(KeyCode::Char('t'))),
            Some(Action::TypePicker)
        );
        assert_eq!(from_event(ctrl(KeyCode::Char('a'))), Some(Action::Amend));
        // Ctrl+O folded the form until E13-3; Marc wants every field on screen.
        assert_eq!(from_event(ctrl(KeyCode::Char('o'))), None);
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

    /// The point of the merge (E13-11): the row of tab 2 is one table, filtered
    /// by the pane that has the cursor. Before, `tabs.rs` kept its own list, and
    /// after a key changed it still advertised the old one.
    #[test]
    fn the_row_follows_the_pane() {
        let labels = |panel| -> Vec<&'static str> {
            rows(Tab::Branches, panel)
                .into_iter()
                .map(|(keys, label)| {
                    assert!(!keys.is_empty());
                    label
                })
                .collect()
        };

        let branches = labels(Panel::Branches);
        assert!(branches.contains(&"checkout"), "{branches:?}");
        assert!(branches.contains(&"merge"), "{branches:?}");
        assert!(
            !branches.contains(&"stage"),
            "files belong to the other pane"
        );

        let files = labels(Panel::Files);
        assert!(files.contains(&"stage"), "{files:?}");
        assert!(files.contains(&"diff"), "{files:?}");
        assert!(!files.contains(&"checkout"), "{files:?}");

        let diff = labels(Panel::Diff);
        assert!(diff.contains(&"page"), "{diff:?}");
        assert!(!diff.contains(&"merge"), "{diff:?}");

        // The two globals are on every pane.
        for panel in [Panel::Branches, Panel::Files, Panel::Diff] {
            let keys: Vec<&str> = rows(Tab::Branches, panel)
                .into_iter()
                .map(|(keys, _)| keys)
                .collect();
            assert!(keys.contains(&"?"), "{panel:?}");
            assert!(keys.contains(&"Alt+1-3"), "{panel:?}");
        }
    }

    /// E15-0: every advertised key must reach a handler in the context it is
    /// advertised for. A key the table shows but no handler claims is a promise
    /// the program cannot keep — `d delete` in the footer next to `Ctrl+D delete`
    /// in the help was exactly that kind of drift.
    ///
    /// `Binding` carries no action, so the test presses its own key: the display
    /// string goes through `press_for`, the press through `from_event`. Command
    /// rows only: letters, `Enter`, `Esc` and `↑ ↓` belong to the pane handlers,
    /// and a note may legitimately have no action behind it.
    ///
    /// Pane-scoped rows (`panel: Some`) may be claimed by that pane's handler
    /// instead — `Ctrl+D` clears the field on the composer and deletes a branch
    /// on the branch list, both advertised with the same spelling.
    #[test]
    fn every_advertised_command_key_reaches_a_handler() {
        use super::{from_event, press_for};

        for binding in BINDINGS {
            if !binding.keys.starts_with("Ctrl+") {
                continue;
            }
            let press = press_for(binding.keys)
                .unwrap_or_else(|| panic!("{} is advertised but not a key press", binding.keys));
            let action = from_event(press).unwrap_or_else(|| {
                panic!(
                    "{} is advertised on {:?} but no command handler claims it",
                    binding.keys, binding.tab
                )
            });
            assert!(
                action.available(binding.tab) || binding.panel.is_some(),
                "{} on {:?} resolves to {:?}, which that tab does not offer",
                binding.keys,
                binding.tab,
                action
            );
        }
    }

    /// The palette presses the key it offers (E13-2), so every entry has to be
    /// either an action value or a pressable key. A third kind would do nothing
    /// when picked — a menu row that lies.
    #[test]
    fn every_palette_entry_is_dispatchable() {
        use super::press_for;

        for tab in Tab::ALL {
            for (label, value) in palette_entries(tab) {
                assert!(
                    Action::from_key(&value).is_some() || press_for(&value).is_some(),
                    "palette entry {label:?} on {tab:?} carries {value:?}, \
                     which neither names an action nor presses a key"
                );
            }
        }
    }

    #[test]
    fn the_release_pane_is_reached_with_tab_not_v() {
        let keys: Vec<&str> = rows(Tab::History, Panel::Branches)
            .into_iter()
            .map(|(keys, _)| keys)
            .collect();
        assert!(keys.contains(&"Tab"), "{keys:?}");
        assert!(!keys.contains(&"v"), "{keys:?}");
    }
}
