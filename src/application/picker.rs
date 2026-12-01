//! The pickers: type, scope, profile and history.
//!
//! They share the overlay, the digit shortcuts and the filter, so they live in
//! one file instead of being spread over the application module.

use super::*;

/// A modal list layered over the form.
pub struct Picker {
    pub kind: PickerKind,
    /// Items as shown, e.g. `feat  ✨  a new feature`.
    pub items: Vec<String>,
    /// Raw values behind the items, e.g. `feat`.
    pub values: Vec<String>,
    pub selected: usize,
    pub filter: String,
    /// Text shown next to the list while an entry is highlighted.
    pub previews: Vec<String>,
    /// What accepting an entry does. A suggestion fills the field it was opened
    /// from; Ctrl+R replaces the whole form.
    pub full_reuse: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerKind {
    Type,
    Scope,
    Profile,
    /// Recent commits, reusable as a template.
    History,
    /// Every action that does not need its own key.
    Palette,
}

impl Picker {
    pub fn filtered(&self) -> Vec<usize> {
        let needle = self.filter.to_lowercase();
        self.items
            .iter()
            .enumerate()
            .filter(|(_, item)| needle.is_empty() || item.to_lowercase().contains(&needle))
            .map(|(idx, _)| idx)
            .collect()
    }

    pub fn current(&self) -> Option<&String> {
        let visible = self.filtered();
        visible
            .get(self.selected.min(visible.len().saturating_sub(1)))
            .and_then(|idx| self.values.get(*idx))
    }

    /// Preview text of the highlighted entry, if the picker has any.
    pub fn preview(&self) -> Option<&str> {
        let visible = self.filtered();
        let idx = *visible.get(self.selected.min(visible.len().saturating_sub(1)))?;
        self.previews.get(idx).map(std::string::String::as_str)
    }

    /// `1`..`9` jump straight to that entry, `0` to the last one. Only while the
    /// filter is empty, otherwise digits belong to the search term.
    pub(super) fn by_digit(&self, digit: char) -> Option<usize> {
        if !self.filter.is_empty() || !digit.is_ascii_digit() {
            return None;
        }
        let visible = self.filtered();
        let index = match digit.to_digit(10)? {
            0 => visible.len().checked_sub(1)?,
            n => (n as usize).checked_sub(1)?,
        };
        visible.get(index).copied()
    }

    pub(super) fn move_by(&mut self, delta: isize) {
        let len = self.filtered().len();
        if len == 0 {
            return;
        }
        let next = if delta < 0 {
            self.selected.saturating_sub(delta.unsigned_abs())
        } else {
            (self.selected + delta as usize).min(len - 1)
        };
        self.selected = next;
    }
}

impl App {
    pub(crate) fn open_type_picker(&mut self) {
        let mut items = Vec::new();
        let mut values = Vec::new();
        for kind in self.config.types() {
            let emoji = if self.config.emoji {
                kind.emoji.clone().unwrap_or_else(|| "  ".to_string())
            } else {
                "  ".to_string()
            };
            items.push(format!("{:<12} {} {}", kind.name, emoji, kind.description));
            values.push(kind.name.clone());
        }
        self.open_picker(PickerKind::Type, items, values);
    }

    pub(crate) fn open_scope_picker(&mut self) {
        // Offer what the user already typed in the scope field first.
        let typed = self.form.commit.scope.trim().to_string();
        let mut items = Vec::new();
        let mut values = Vec::new();
        for scope in self.scopes.matching(&typed) {
            let origin = if self.config.scopes.contains(&scope) {
                "config"
            } else {
                "history"
            };
            items.push(format!("{:<16} {}", scope, origin));
            values.push(scope);
        }
        if values.is_empty() {
            self.status = match typed.is_empty() {
                true => "no scopes yet: type one, it is remembered per project".to_string(),
                false => format!("no scope matches {typed}"),
            };
            return;
        }
        // Say what the list is filtered by, so a short list is not mistaken for
        // the whole set.
        let count = values.len();
        self.open_picker(PickerKind::Scope, items, values);
        if !typed.is_empty() {
            self.status = format!("scopes matching {typed} · {count}");
        }
    }

    /// Choose a profile by name, which also swaps the type list.
    pub(crate) fn open_profile_picker(&mut self) {
        let mut items = Vec::new();
        let mut values = Vec::new();
        for profile in self.config.profiles.values() {
            let description = profile.description.clone().unwrap_or_default();
            items.push(format!("{:<14} {}", profile.name, description));
            values.push(profile.name.clone());
        }
        self.open_picker(PickerKind::Profile, items, values);
    }

    /// Recent commits, with their message shown in the pane next to the list.
    pub(crate) fn open_history_picker(&mut self, full_reuse: bool) {
        if self.history.commits.is_empty() {
            self.status = "no commits yet: this repository has no history to reuse".into();
            return;
        }
        let items: Vec<String> = self
            .history
            .commits
            .iter()
            .map(|commit| commit.label(60))
            .collect();
        let values: Vec<String> = self
            .history
            .commits
            .iter()
            .map(|commit| commit.id.clone())
            .collect();
        let previews: Vec<String> = self
            .history
            .commits
            .iter()
            .map(crate::domain::history::PastCommit::preview)
            .collect();
        // Start on the newest conventional commit: a plain message has no
        // type or scope to reuse.
        let selected = self
            .history
            .commits
            .iter()
            .position(crate::domain::history::PastCommit::conventional)
            .unwrap_or(0);
        self.picker = Some(Picker {
            kind: PickerKind::History,
            full_reuse,
            items,
            values,
            selected,
            filter: String::new(),
            previews,
        });
        // The preview for the highlighted commit gets its file list now; the
        // rest is fetched when the selection moves there.
        self.refresh_history_preview();
    }

    /// Take a past commit into the form.
    ///
    /// `full` is Ctrl+R: every field comes from the commit, which is what "reuse
    /// this commit" means. Without it the picker was opened as a *suggestion for
    /// the subject field*, so only the subject changes — choosing a subject used
    /// to wipe the scope that was already typed.
    pub(crate) fn apply_template(&mut self, id: &str, full: bool) {
        let Some(past) = self.history.commits.iter().find(|commit| commit.id == id) else {
            self.status = format!("commit {id} is not in the cached history");
            return;
        };
        let template = past.template();
        let mut applied = Vec::new();

        if full {
            if let Some(kind) = template.kind {
                if self.rules.types.is_empty() || self.rules.types.contains(&kind) {
                    applied.push("type");
                    self.form.commit.kind = kind;
                    self.form.type_touched = true;
                }
            }
            applied.push("scope");
            self.form.commit.scope = template.scope.unwrap_or_default();
        }
        // Subject and body come from the commit, not from a rendered template:
        // the template carries the whole message, which used to land in the body
        // while the subject stayed empty.
        applied.push("subject");
        self.form.commit.subject = past.summary.clone();
        if full {
            applied.push("body");
            self.form.commit.body = past.body.clone();
            self.form.commit.breaking.clear();
        }

        self.note(format!("{} reused: {}", past.short_id, applied.join(", ")));
        self.focus(
            FIELDS
                .iter()
                .position(|f| *f == Field::Subject)
                .unwrap_or(0),
        );
        if full {
            // The footer belongs to the work in progress, not to the reused
            // commit: drop what was there (including its ticket reference) and
            // seed from the branch again.
            self.form.commit.footer.clear();
            self.form.footer_seed = None;
            self.seed_footer();
        }
        self.revalidate();
    }

    pub(crate) fn open_picker(
        &mut self,
        kind: PickerKind,
        items: Vec<String>,
        values: Vec<String>,
    ) {
        let current = match kind {
            PickerKind::Profile => self.config.profile.clone(),
            _ => self.form.commit.kind.clone(),
        };
        let selected = values
            .iter()
            .position(|value| *value == current)
            .unwrap_or(0);
        let previews = vec![String::new(); values.len()];
        self.picker = Some(Picker {
            kind,
            // `open_picker` is what a field's suggestion list uses; a full reuse
            // builds its own picker in `open_history_picker`.
            full_reuse: false,
            items,
            values,
            selected,
            filter: String::new(),
            previews,
        });
    }

    pub(crate) fn apply_picker_choice(&mut self, kind: PickerKind, choice: String, full: bool) {
        match kind {
            PickerKind::Type => {
                self.form.commit.kind = choice;
                self.form.type_touched = true;
                self.next_field();
            }
            PickerKind::Scope => self.form.commit.scope = choice,
            PickerKind::Profile => {
                self.config.profile = choice;
                self.rules = rules_from_config(&self.config);
                // The log's marks were judged against the old rules.
                self.history.rebuild_marks(&self.rules);
                if !self.config.type_names().contains(&self.form.commit.kind) {
                    self.form.commit.kind = self
                        .config
                        .type_names()
                        .first()
                        .cloned()
                        .unwrap_or_default();
                }
                self.revalidate();
            }
            PickerKind::History => self.apply_template(&choice, full),
            PickerKind::Palette => {
                self.run_palette_entry(&choice);
            }
        }
    }

    pub(crate) fn picker_key(&mut self, key: KeyEvent) -> bool {
        if self.picker.is_none() {
            return false;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let action = {
            let picker = self.picker.as_ref().expect("checked above");
            match key.code {
                KeyCode::Esc => Some(PickerAction::Cancel),
                KeyCode::Enter => Some(PickerAction::Confirm),
                KeyCode::Up => Some(PickerAction::Move(-1)),
                KeyCode::Down | KeyCode::Tab => Some(PickerAction::Move(1)),
                KeyCode::Backspace => Some(PickerAction::Backspace),
                KeyCode::Char('r') if ctrl => Some(PickerAction::History),
                KeyCode::Char(c) if !ctrl => match picker.by_digit(c) {
                    Some(value_idx) => Some(PickerAction::Pick(value_idx)),
                    None => Some(PickerAction::Filter(c)),
                },
                _ => None,
            }
        };

        match action {
            Some(PickerAction::Cancel) => self.picker = None,
            Some(PickerAction::History) => self.open_history_picker(true),
            Some(PickerAction::Confirm) => self.confirm_picker(),
            Some(PickerAction::Move(delta)) => {
                if let Some(picker) = self.picker.as_mut() {
                    picker.move_by(delta);
                }
                self.refresh_history_preview();
            }
            Some(PickerAction::Backspace) => {
                if let Some(picker) = self.picker.as_mut() {
                    picker.filter.pop();
                    picker.selected = 0;
                }
            }
            Some(PickerAction::Filter(c)) => {
                if let Some(picker) = self.picker.as_mut() {
                    picker.filter.push(c);
                    picker.selected = 0;
                }
            }
            Some(PickerAction::Pick(value_idx)) => {
                let picker = self.picker.take().expect("checked above");
                if let Some(value) = picker.values.get(value_idx).cloned() {
                    let full = picker.full_reuse;
                    self.apply_picker_choice(picker.kind, value, full);
                }
            }
            None => {}
        }
        true
    }
}
