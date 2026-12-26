//! What the user is typing: the message, where the cursor sits in each field.
//!
//! The rules here only need the form — text, cursors, the field in question —
//! and answer whether something changed. `App` owns the consequences
//! (revalidating, seeding the footer, moving the focus), because those need the
//! config and the repository.

use crate::domain::commit::Commit;

use super::Field;

/// The message being written, with one cursor per field counted in characters.
#[derive(Debug, Default, Clone)]
pub struct Form {
    /// The commit being written.
    pub commit: Commit,
    /// Cursor position per field, counted in characters, not bytes.
    cursors: [usize; Field::ALL.len()],
    /// True once the user chose a type; the branch must not override it.
    pub(crate) type_touched: bool,
    /// What the footer seeding last wrote, so a later suggestion may replace its
    /// own text but never what the user typed.
    pub(crate) footer_seed: Option<String>,
}

impl Form {
    /// A form that starts with the given type.
    pub fn with_kind(kind: String) -> Self {
        Self {
            commit: Commit {
                kind,
                ..Commit::default()
            },
            ..Self::default()
        }
    }

    pub fn commit(&self) -> &Commit {
        &self.commit
    }

    /// Value of a field, for rendering and for the editing rules here.
    pub fn value(&self, field: Field) -> &str {
        match field {
            Field::Type => &self.commit.kind,
            Field::Scope => &self.commit.scope,
            Field::Subject => &self.commit.subject,
            Field::Body => &self.commit.body,
            Field::Footer => &self.commit.footer,
            Field::Breaking => &self.commit.breaking,
        }
    }

    /// Cursor of a field.
    pub fn cursor(&self, field: Field) -> usize {
        self.cursors[field.index()]
    }

    fn value_mut(&mut self, field: Field) -> &mut String {
        match field {
            Field::Type => &mut self.commit.kind,
            Field::Scope => &mut self.commit.scope,
            Field::Subject => &mut self.commit.subject,
            Field::Body => &mut self.commit.body,
            Field::Footer => &mut self.commit.footer,
            Field::Breaking => &mut self.commit.breaking,
        }
    }

    /// Put the cursor at the end of a field, never past the end of its text.
    fn clamp_cursor(&mut self, field: Field) {
        let len = self.value(field).chars().count();
        let cursor = &mut self.cursors[field.index()];
        *cursor = (*cursor).min(len);
    }

    /// Write a picked value into a field and put the cursor behind it.
    pub(crate) fn set(&mut self, field: Field, text: String) {
        *self.value_mut(field) = text;
        let len = self.value(field).chars().count();
        self.cursors[field.index()] = len;
        if field == Field::Type {
            self.type_touched = true;
        }
    }

    /// Replace the whole message (reuse, repair) and put every cursor at the end.
    pub fn load(&mut self, commit: Commit) {
        self.commit = commit;
        let cursors = std::array::from_fn(|index| self.value(Field::ALL[index]).chars().count());
        self.cursors = cursors;
    }

    /// Move to another field, keeping that field's cursor inside its text.
    pub(crate) fn focus(&mut self, field: Field) {
        self.clamp_cursor(field);
    }

    /// The type is a choice from a list that belongs to the config: the caller
    /// hands it in, the form only moves through it.
    pub(crate) fn cycle_type(&mut self, types: &[String], forward: bool) -> bool {
        if types.is_empty() {
            return false;
        }
        let idx = match types.iter().position(|kind| *kind == self.commit.kind) {
            Some(idx) if forward => (idx + 1) % types.len(),
            Some(idx) => (idx + types.len() - 1) % types.len(),
            None => 0,
        };
        self.commit.kind.clone_from(&types[idx]);
        self.type_touched = true;
        true
    }

    pub(crate) fn move_cursor(&mut self, field: Field, delta: isize) {
        if field == Field::Type {
            return;
        }
        let len = self.value(field).chars().count();
        let cursor = self.cursors[field.index()];
        self.cursors[field.index()] = if delta < 0 {
            cursor.saturating_sub(delta.unsigned_abs())
        } else {
            (cursor + delta as usize).min(len)
        };
    }

    /// Start of the line the cursor is on.
    pub(crate) fn home(&mut self, field: Field) {
        if field == Field::Type {
            return;
        }
        let value = self.value(field).to_string();
        let cursor = self.cursors[field.index()].min(value.chars().count());
        let chars: Vec<char> = value.chars().collect();
        self.cursors[field.index()] = chars[..cursor]
            .iter()
            .rposition(|c| *c == '\n')
            .map(|idx| idx + 1)
            .unwrap_or(0);
    }

    /// End of the line the cursor is on.
    pub(crate) fn end(&mut self, field: Field) {
        if field == Field::Type {
            return;
        }
        let value = self.value(field).to_string();
        let cursor = self.cursors[field.index()].min(value.chars().count());
        let chars: Vec<char> = value.chars().collect();
        self.cursors[field.index()] = chars[cursor..]
            .iter()
            .position(|c| *c == '\n')
            .map(|offset| cursor + offset)
            .unwrap_or(chars.len());
    }

    /// `↑`/`↓` inside a multiline field stay on the line where possible.
    ///
    /// Answers `false` when the move would leave the text (a one-line field, the
    /// first line upwards, the last line downwards): moving to another stop is
    /// the caller's decision, because only it knows the stops on screen.
    pub(crate) fn line_move(&mut self, field: Field, delta: isize) -> bool {
        if !field.multiline() {
            return false;
        }
        let value = self.value(field).to_string();
        let cursor = self.cursors[field.index()];
        let chars: Vec<char> = value.chars().collect();
        let line_start = chars[..cursor.min(chars.len())]
            .iter()
            .rposition(|c| *c == '\n')
            .map(|idx| idx + 1)
            .unwrap_or(0);
        let column = cursor - line_start;
        let target = if delta < 0 {
            if line_start == 0 {
                return false;
            }
            let previous_end = line_start - 1;
            let previous_start = chars[..previous_end]
                .iter()
                .rposition(|c| *c == '\n')
                .map(|idx| idx + 1)
                .unwrap_or(0);
            (previous_start + column).min(previous_end)
        } else {
            let next = chars[cursor..]
                .iter()
                .position(|c| *c == '\n')
                .map(|offset| cursor + offset + 1);
            match next {
                Some(start) => {
                    let end = chars[start..]
                        .iter()
                        .position(|c| *c == '\n')
                        .map(|offset| start + offset)
                        .unwrap_or(chars.len());
                    (start + column).min(end)
                }
                None => return false,
            }
        };
        self.cursors[field.index()] = target;
        true
    }

    /// Insert one character at the cursor. `false` when the field takes no text.
    pub(crate) fn insert(&mut self, field: Field, c: char) -> bool {
        if field == Field::Type {
            return false;
        }
        let cursor = self.cursors[field.index()];
        let value = self.value_mut(field);
        let mut chars: Vec<char> = value.chars().collect();
        chars.insert(cursor.min(chars.len()), c);
        *value = chars.into_iter().collect();
        self.cursors[field.index()] = (cursor + 1).min(value.chars().count());
        true
    }

    /// Remove the character before the cursor. `false` when there is none.
    pub(crate) fn backspace(&mut self, field: Field) -> bool {
        if field == Field::Type {
            return false;
        }
        let cursor = self.cursors[field.index()];
        if cursor == 0 {
            return false;
        }
        let value = self.value_mut(field);
        let mut chars: Vec<char> = value.chars().collect();
        chars.remove((cursor - 1).min(chars.len().saturating_sub(1)));
        *value = chars.into_iter().collect();
        self.cursors[field.index()] = cursor - 1;
        true
    }

    /// Remove the character at the cursor. `false` when there is none.
    pub(crate) fn delete(&mut self, field: Field) -> bool {
        if field == Field::Type {
            return false;
        }
        let cursor = self.cursors[field.index()];
        let value = self.value_mut(field);
        let mut chars: Vec<char> = value.chars().collect();
        if cursor >= chars.len() {
            return false;
        }
        chars.remove(cursor);
        *value = chars.into_iter().collect();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::Form;
    use crate::application::Field;
    use crate::domain::commit::Commit;

    fn on(field: Field) -> Form {
        let mut form = Form::with_kind("feat".to_string());
        form.focus(field);
        form
    }

    #[test]
    fn the_type_is_a_choice_and_takes_no_text() {
        let mut form = on(Field::Type);
        assert!(
            !form.insert(Field::Type, 'x'),
            "the type field takes no text"
        );
        assert!(!form.backspace(Field::Type));
        assert_eq!(form.commit.kind, "feat");
    }

    #[test]
    fn typing_lands_at_the_cursor_and_backspace_takes_it_back() {
        let mut form = on(Field::Subject);
        form.insert(Field::Subject, 'a');
        form.insert(Field::Subject, 'b');
        form.move_cursor(Field::Subject, -2);
        assert!(form.insert(Field::Subject, 'x'));
        assert_eq!(form.value(Field::Subject), "xab");
        assert_eq!(form.cursor(Field::Subject), 1);
        assert!(form.backspace(Field::Subject));
        assert_eq!(form.value(Field::Subject), "ab");
        assert_eq!(form.cursor(Field::Subject), 0);
        assert!(
            !form.backspace(Field::Subject),
            "nothing left before the cursor"
        );
    }

    #[test]
    fn delete_takes_the_character_at_the_cursor_and_stops_at_the_end() {
        let mut form = on(Field::Subject);
        for c in "ab".chars() {
            form.insert(Field::Subject, c);
        }
        form.move_cursor(Field::Subject, -2);
        assert!(form.delete(Field::Subject));
        assert_eq!(form.value(Field::Subject), "b");
        form.move_cursor(Field::Subject, 5);
        assert!(!form.delete(Field::Subject), "cursor is at the end");
    }

    #[test]
    fn home_and_end_stay_on_the_current_line() {
        let mut form = on(Field::Body);
        for c in "one\nsecond\nthree".chars() {
            form.insert(Field::Body, c);
        }
        assert_eq!(form.value(Field::Body), "one\nsecond\nthree");
        assert_eq!(form.cursor(Field::Body), 16);
        form.line_move(Field::Body, -1);
        form.home(Field::Body);
        assert_eq!(form.cursor(Field::Body), 4, "start of the middle line");
        form.end(Field::Body);
        assert_eq!(form.cursor(Field::Body), 10, "end of the middle line");
        form.line_move(Field::Body, 1);
        form.home(Field::Body);
        assert_eq!(form.cursor(Field::Body), 11, "start of the last line");
        assert!(!form.line_move(Field::Body, 1), "there is no line below");
        assert!(form.line_move(Field::Body, -1), "back into the middle line");
        assert!(form.line_move(Field::Body, -1), "up to the first line");
        assert!(
            !form.line_move(Field::Body, -1),
            "nothing above the first line"
        );
    }

    #[test]
    fn line_move_answers_false_in_a_single_line_field() {
        let mut form = on(Field::Subject);
        assert!(!form.line_move(Field::Subject, 1));
        assert!(!form.line_move(Field::Subject, -1));
    }

    #[test]
    fn cycling_the_type_stops_and_answers_when_there_is_no_list() {
        let mut form = on(Field::Type);
        assert!(!form.cycle_type(&[], true));
        assert_eq!(form.commit.kind, "feat");
        let types = vec!["feat".to_string(), "fix".to_string()];
        assert!(form.cycle_type(&types, true));
        assert_eq!(form.commit.kind, "fix");
        assert!(form.type_touched);
        assert!(form.cycle_type(&types, false));
        assert_eq!(form.commit.kind, "feat");
    }

    #[test]
    fn cursor_counts_characters_not_bytes() {
        let mut form = on(Field::Subject);
        for c in ['ü', 'ß', '😀'] {
            form.insert(Field::Subject, c);
        }
        assert_eq!(form.cursor(Field::Subject), 3);
        assert!(form.backspace(Field::Subject));
        assert_eq!(form.value(Field::Subject), "üß");
        let mut form = on(Field::Subject);
        for c in ['a', '😀', 'b'] {
            form.insert(Field::Subject, c);
        }
        form.move_cursor(Field::Subject, -2);
        assert!(form.delete(Field::Subject));
        assert_eq!(form.value(Field::Subject), "ab");
    }

    #[test]
    fn set_puts_the_cursor_at_the_end() {
        let mut form = on(Field::Scope);
        form.set(Field::Scope, "api".to_string());
        assert_eq!(form.value(Field::Scope), "api");
        assert_eq!(form.cursor(Field::Scope), 3);
        form.set(Field::Type, "fix".to_string());
        assert_eq!(form.commit.kind, "fix");
        assert!(form.type_touched);
    }

    #[test]
    fn load_replaces_every_field() {
        let mut form = on(Field::Subject);
        let commit = Commit {
            kind: "fix".into(),
            scope: "api".into(),
            subject: "repair the route".into(),
            body: "the router fell over".into(),
            ..Commit::default()
        };
        form.load(commit);
        assert_eq!(form.value(Field::Type), "fix");
        assert_eq!(form.value(Field::Scope), "api");
        assert_eq!(form.value(Field::Subject), "repair the route");
        assert_eq!(form.cursor(Field::Subject), 16);
        assert_eq!(form.value(Field::Footer), "");
    }
}
