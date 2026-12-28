//! The composer state both interfaces share: the form being written, its
//! findings, the fixes the last repair made, and the rules that seed type and
//! footer from the branch.
//!
//! The TUI and the server each used to keep their own copy of these rules
//! (seeding, repair, the finishing check). They live here once; keys, focus,
//! drawing and HTTP stay in the surface that owns them.

use super::Field;
use super::form::Form;
use crate::domain::commit::{self, Commit};
use crate::domain::prefill;
use crate::domain::repair;
use crate::domain::validate::{self, Issue, Rules, Severity};
use crate::infrastructure::config::Config;

/// The message being written, for one branch, with the findings and repairs.
#[derive(Debug, Clone)]
pub struct Composer {
    config: Config,
    rules: Rules,
    branch: String,
    form: Form,
    issues: Vec<Issue>,
    fixes: Vec<String>,
    /// True while the draft is meant to replace HEAD (`git commit --amend`).
    amending: bool,
}

impl Composer {
    /// Starts on `branch`: the type the branch implies (else the first of the
    /// profile), the footer it suggests, and the first findings.
    pub fn new(config: Config, branch: &str) -> Self {
        let rules = config.rules();
        let kind = config
            .types()
            .first()
            .map(|kind| kind.name.clone())
            .unwrap_or_default();
        let mut composer = Self {
            config,
            rules,
            branch: branch.to_string(),
            form: Form::with_kind(kind),
            issues: Vec::new(),
            fixes: Vec::new(),
            amending: false,
        };
        composer.seed_type();
        composer.seed_footer();
        composer
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Replaces the configuration without touching the draft: the message
    /// keeps its text. A type the new profile no longer offers falls back to
    /// the first one, and the findings are checked against the new rules.
    /// The auto footer follows the new config only while the draft still
    /// carries what the old config suggested; a user-edited footer stays.
    pub fn update_config(&mut self, config: Config) {
        let old_suggestion = self.suggested_footer();
        let untouched = self.form.commit.footer.trim().is_empty()
            || old_suggestion.as_deref() == Some(self.form.commit.footer.as_str());
        self.config = config;
        self.rules = self.config.rules();
        let names = self.config.type_names();
        if !names.contains(&self.form.commit.kind) {
            if let Some(first) = names.first() {
                self.form.commit.kind.clone_from(first);
            }
        }
        self.fixes.clear();
        if untouched {
            // Force a fresh seed even when the old footer was empty (the old
            // suggestion may have been `None` while the new one is not).
            self.form.set(Field::Footer, String::new());
            self.form.footer_seed = None;
            self.seed_footer();
        }
        self.revalidate();
    }

    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    pub fn branch(&self) -> &str {
        &self.branch
    }

    pub fn form(&self) -> &Form {
        &self.form
    }

    /// The form for cursor keys and typing: call [`Self::edited`] after a
    /// change, so the findings follow what was typed.
    pub fn form_mut(&mut self) -> &mut Form {
        &mut self.form
    }

    pub fn issues(&self) -> &[Issue] {
        &self.issues
    }

    /// What the last repair corrected, in words.
    pub fn fixes(&self) -> &[String] {
        &self.fixes
    }

    pub fn clear_fixes(&mut self) {
        self.fixes.clear();
    }

    /// True while the next commit replaces HEAD instead of adding to it.
    pub fn amending(&self) -> bool {
        self.amending
    }

    pub fn set_amending(&mut self, amending: bool) {
        self.amending = amending;
    }

    /// True when no text a user would call a draft is in the form: subject,
    /// body, footer, scope and breaking change are all blank. The type is a
    /// choice that always has a value and does not count.
    pub fn draft_empty(&self) -> bool {
        let commit = &self.form.commit;
        // A footer that is still exactly the branch-seeded one was never typed
        // by the user; it must not turn an untouched page into "draft exists".
        let footer_seeded = !commit.footer.trim().is_empty()
            && self
                .form
                .footer_seed
                .as_deref()
                .is_some_and(|seed| seed.trim() == commit.footer.trim());
        [
            &commit.subject,
            &commit.body,
            &commit.scope,
            &commit.breaking,
        ]
        .iter()
        .all(|text| text.trim().is_empty())
            && (footer_seeded || commit.footer.trim().is_empty())
    }

    /// Leaves amend mode and empties the draft: first type, no footer, no
    /// fixes, branch kept. The next commit is a normal one again.
    pub fn cancel_amend(&mut self) {
        self.amending = false;
        self.fixes.clear();
        let kind = self
            .config
            .types()
            .first()
            .map(|kind| kind.name.clone())
            .unwrap_or_default();
        self.form = Form::with_kind(kind);
        self.revalidate();
    }

    /// Something in `field` changed by typing: revalidate, and bring the
    /// footer's suggestion back when the field was emptied.
    pub fn edited(&mut self, field: Field) {
        self.fixes.clear();
        if field == Field::Footer && self.form.commit.footer.trim().is_empty() {
            self.form.footer_seed = None;
            self.seed_footer();
            return;
        }
        self.revalidate();
    }

    /// A whole-field change as the server's `set_field` sends it. Choosing the
    /// type through the form counts as the user's own choice (`Form::set` marks
    /// it), so a later branch change does not override it.
    pub fn set_field(&mut self, field: Field, value: String) {
        self.form.set(field, value);
        self.edited(field);
    }

    /// The type picker: refuses a kind the profile does not offer, otherwise
    /// sets it (the form marks the type as chosen) and validates.
    pub fn pick_type(&mut self, kind: &str) -> bool {
        if !self.config.type_names().iter().any(|name| name == kind) {
            return false;
        }
        self.form.set(Field::Type, kind.to_string());
        self.fixes.clear();
        self.revalidate();
        true
    }

    /// The type field's left/right keys: the next kind of the profile. A
    /// manual change like a picker pick; unknown kinds are never produced.
    pub fn cycle_type(&mut self, forward: bool) -> bool {
        let types = self.config.type_names();
        if !self.form.cycle_type(&types, forward) {
            return false;
        }
        self.fixes.clear();
        self.revalidate();
        true
    }

    /// A picked (or typed) scope.
    pub fn pick_scope(&mut self, scope: String) {
        self.form.set(Field::Scope, scope);
        self.fixes.clear();
        self.revalidate();
    }

    /// Takes a past commit as a template: load it, empty and reseed the
    /// footer from the branch, keep the reused type (or fall back), validate.
    pub fn apply_reuse(&mut self, commit: Commit) {
        self.fixes.clear();
        self.form.load(commit);
        self.form.footer_seed = None;
        self.form.set(Field::Footer, String::new());
        self.seed_footer();
        self.form.type_touched = true;
        self.seed_type();
        self.revalidate();
    }

    /// Loads a full commit for amending: header, body, BREAKING CHANGE and the
    /// commit's own footers are kept exactly; nothing is reseeded from the
    /// branch, so an existing ticket reference or sign-off is not lost.
    pub fn apply_amend(&mut self, commit: Commit) {
        self.fixes.clear();
        self.form.load(commit);
        self.form.footer_seed = None;
        self.form.type_touched = true;
        self.revalidate();
        self.set_amending(true);
    }

    /// Runs the repair over the rendered message and loads the result back,
    /// replacing the report of the previous repair. A message that does not
    /// parse stays as the user wrote it (and the report stays empty).
    pub fn repair(&mut self) {
        self.fixes.clear();
        let rendered = self.form.commit.render();
        let repaired = repair::repair(&rendered);
        if repaired.fixes.is_empty() {
            return;
        }
        let parsed = commit::parse(&repaired.text);
        if parsed.header_ok {
            self.form.load(parsed.commit);
            self.fixes = repaired.fixes.into_iter().map(|fix| fix.what).collect();
        }
    }

    /// The finishing path: repair first, then refuse while an error is left
    /// (handing the first one back), otherwise the rendered message.
    pub fn finish(&mut self) -> Result<String, Issue> {
        self.repair();
        self.revalidate();
        if let Some(issue) = self
            .issues
            .iter()
            .find(|issue| issue.severity == Severity::Error)
        {
            return Err(issue.clone());
        }
        Ok(self.form.commit.render())
    }

    /// Notes a branch without reseeding: after a commit the draft stays as it
    /// was written, and the next refresh reseeds through [`Self::set_branch`].
    pub fn note_branch(&mut self, branch: &str) {
        self.branch = branch.to_string();
    }

    /// HEAD moved: reseed the type while it is untouched and the footer while
    /// it holds no typed text, then validate again.
    pub fn set_branch(&mut self, branch: &str) {
        self.branch = branch.to_string();
        self.seed_type();
        self.seed_footer();
        self.revalidate();
    }

    /// The type the branch implies, as long as the user has not chosen one.
    /// An empty or unknown type (after `reuse` of a plain commit, or a profile
    /// that does not know the branch's kind) falls back to the first item.
    fn seed_type(&mut self) {
        let names = self.config.type_names();
        let current = self.form.commit.kind.clone();
        if !names.contains(&current) {
            if let Some(first) = names.first() {
                self.form.commit.kind.clone_from(first);
            }
        }
        if self.form.type_touched {
            return;
        }
        let Some(kind) = prefill::context(&self.branch).kind else {
            return;
        };
        if !names.iter().any(|name| name == kind) {
            return;
        }
        self.form.commit.kind = kind.to_string();
    }

    /// Who the co-author line names: the configured text, else the handle.
    fn co_author_name(&self) -> Option<String> {
        self.config
            .co_author_name
            .clone()
            .or_else(|| self.config.prefix.clone())
            .filter(|name| !name.trim().is_empty())
    }

    /// The footer the branch implies: its ticket as the reference and, unless
    /// switched off, the co-author line.
    fn suggested_footer(&self) -> Option<String> {
        let co_author = self
            .config
            .co_author
            .then(|| self.co_author_name())
            .flatten();
        let lines =
            prefill::footer_lines(&self.branch, &self.config.reference, co_author.as_deref());
        (!lines.is_empty()).then(|| lines.join("\n"))
    }

    /// Seeds the footer while it is empty or still holds the earlier
    /// suggestion; typed text is never overwritten.
    fn seed_footer(&mut self) {
        let untouched = self.form.commit.footer.trim().is_empty()
            || self.form.footer_seed.as_deref() == Some(self.form.commit.footer.as_str());
        if !untouched {
            return;
        }
        match self.suggested_footer() {
            Some(footer) => {
                self.form.set(Field::Footer, footer.clone());
                self.form.footer_seed = Some(footer);
            }
            None => {
                if self.form.footer_seed.is_some() {
                    self.form.set(Field::Footer, String::new());
                    self.form.footer_seed = None;
                }
            }
        }
        self.revalidate();
    }

    /// Recomputes the findings after a raw edit through [`Self::form_mut`].
    pub fn revalidate(&mut self) {
        self.issues = validate::validate_with(&self.form.commit, &self.rules);
    }
}

#[cfg(test)]
mod tests {
    use super::Composer;
    use crate::application::Field;
    use crate::domain::commit::Commit;
    use crate::infrastructure::config::Config;

    fn conventional() -> Config {
        Config::conventional()
    }

    #[test]
    fn a_plain_branch_starts_with_the_first_type_and_no_footer() {
        let composer = Composer::new(conventional(), "main");
        assert_eq!(composer.form().commit.kind, "feat");
        assert_eq!(composer.form().commit.footer, "");
        let issues = composer.issues();
        assert!(
            issues
                .iter()
                .any(|issue| issue.severity == crate::domain::validate::Severity::Error),
            "an empty subject is an error on start: {issues:?}"
        );
    }

    #[test]
    fn a_branch_seeds_its_type_and_keeps_the_footer_until_text_is_typed() {
        let mut composer = Composer::new(conventional(), "fix/TICKET-7/add-things");
        assert_eq!(composer.form().commit.kind, "fix");
        assert_eq!(composer.form().commit.footer, "Refs TICKET-7");
        // Typed footer text survives a branch change; the suggestion does not.
        composer
            .form_mut()
            .set(Field::Footer, "Refs TICKET-99".to_string());
        composer.edited(Field::Footer);
        composer.set_branch("feature/TICKET-8/other");
        assert_eq!(composer.form().commit.footer, "Refs TICKET-99");
        // An emptied footer brings the new branch's suggestion back.
        composer.form_mut().set(Field::Footer, String::new());
        composer.edited(Field::Footer);
        assert_eq!(composer.form().commit.footer, "Refs TICKET-8");
    }

    #[test]
    fn a_chosen_type_survives_a_branch_change_but_a_typed_one_is_not_reseeded() {
        let mut sender = Composer::new(conventional(), "main");
        assert!(sender.pick_type("fix"));
        sender.set_branch("feat/TICKET-3/thing");
        assert_eq!(
            sender.form().commit.kind,
            "fix",
            "an explicit pick counts as the user's choice"
        );
        assert!(!sender.pick_type("wobble"), "unknown types are refused");
        assert_eq!(
            sender.form().commit.kind,
            "fix",
            "a refusal changes nothing"
        );

        let mut server = Composer::new(conventional(), "main");
        server.set_field(Field::Type, "docs".to_string());
        server.set_branch("fix/TICKET-3/thing");
        assert_eq!(server.form().commit.kind, "docs");
    }

    #[test]
    fn the_co_author_line_follows_the_config() {
        let mut config = conventional();
        config.co_author = true;
        config.co_author_name = Some("Marc Hinte".to_string());
        let composer = Composer::new(config, "main");
        assert_eq!(composer.form().commit.footer, "Co-authored-by: Marc Hinte");

        let mut quiet = conventional();
        quiet.co_author = false;
        let composer = Composer::new(quiet, "feat/TICKET-1/x");
        assert_eq!(composer.form().commit.footer, "Refs TICKET-1");
    }

    #[test]
    fn reuse_reseeds_the_footer_and_falls_back_from_a_plain_commit() {
        let mut composer = Composer::new(conventional(), "feat/TICKET-4/x");
        composer.apply_reuse(Commit {
            kind: "Fix".to_string(),
            scope: "api".to_string(),
            subject: "the thing".to_string(),
            body: "why".to_string(),
            ..Commit::default()
        });
        // Footer comes from the branch; an unknown kind falls back to the first.
        assert_eq!(composer.form().commit.footer, "Refs TICKET-4");
        assert_eq!(composer.form().commit.kind, "feat");
    }

    #[test]
    fn repair_reports_its_fixes_and_finish_refuses_while_an_error_is_left() {
        let mut composer = Composer::new(conventional(), "main");
        composer
            .form_mut()
            .set(Field::Subject, "Add a thing.".to_string());
        composer.edited(Field::Subject);
        let message = composer.finish().expect("repair makes it valid");
        assert_eq!(message, "feat: Add a thing");
        assert!(
            composer
                .fixes()
                .iter()
                .any(|fix| fix.contains("trailing period")),
            "{:?}",
            composer.fixes()
        );

        let mut broken = Composer::new(conventional(), "main");
        let issue = broken.finish().expect_err("empty subject is refused");
        assert_eq!(issue.field, "subject");
        assert!(
            broken
                .issues()
                .iter()
                .any(|issue| issue.severity == crate::domain::validate::Severity::Error)
        );
    }

    #[test]
    fn set_branch_revalidates_even_when_the_footer_is_typed() {
        let mut composer = Composer::new(conventional(), "main");
        composer
            .form_mut()
            .set(Field::Subject, "add a thing".to_string());
        composer.edited(Field::Subject);
        composer
            .form_mut()
            .set(Field::Footer, "Refs TICKET-9".to_string());
        composer.edited(Field::Footer);
        assert!(
            composer
                .issues()
                .iter()
                .all(|issue| issue.severity != crate::domain::validate::Severity::Error)
        );
        // A raw edit the next validation would catch; changing the branch must
        // re-check even though the typed footer keeps its text.
        composer.form_mut().commit.subject.clear();
        composer.set_branch("fix/TICKET-2/y");
        assert_eq!(composer.form().commit.footer, "Refs TICKET-9");
        assert!(
            composer
                .issues()
                .iter()
                .any(|issue| issue.field == "subject"
                    && issue.severity == crate::domain::validate::Severity::Error)
        );
    }

    #[test]
    fn set_field_with_an_empty_footer_brings_the_suggestion_back() {
        let mut composer = Composer::new(conventional(), "feat/TICKET-4/x");
        assert_eq!(composer.form().commit.footer, "Refs TICKET-4");
        composer.set_field(Field::Footer, "Refs TICKET-9".to_string());
        assert_eq!(composer.form().commit.footer, "Refs TICKET-9");
        composer.set_field(Field::Footer, String::new());
        assert_eq!(composer.form().commit.footer, "Refs TICKET-4");
        composer.set_field(Field::Footer, "   ".to_string());
        assert_eq!(
            composer.form().commit.footer,
            "Refs TICKET-4",
            "whitespace alone counts as empty, as in the TUI's edited()"
        );
    }

    #[test]
    fn pick_type_and_cycle_type_clear_the_repair_report() {
        let mut composer = Composer::new(conventional(), "main");
        composer
            .form_mut()
            .set(Field::Subject, "add a thing.".to_string());
        composer.edited(Field::Subject);
        composer.finish().expect("repaired");
        assert!(!composer.fixes().is_empty());
        assert!(composer.pick_type("fix"));
        assert!(composer.fixes().is_empty());
        assert_eq!(composer.form().commit.kind, "fix");

        composer
            .form_mut()
            .set(Field::Subject, "add a thing.".to_string());
        composer.edited(Field::Subject);
        composer.finish().expect("repaired");
        assert!(!composer.fixes().is_empty());
        assert!(composer.cycle_type(true));
        assert!(composer.fixes().is_empty());
        assert_eq!(
            composer.form().commit.kind,
            "docs",
            "the next kind of the profile after fix"
        );
    }

    #[test]
    fn note_branch_keeps_the_draft_until_the_next_set_branch() {
        let mut composer = Composer::new(conventional(), "main");
        composer
            .form_mut()
            .set(Field::Subject, "add a thing".to_string());
        composer.edited(Field::Subject);
        composer.note_branch("fix/TICKET-8/x");
        assert_eq!(composer.branch(), "fix/TICKET-8/x");
        assert_eq!(
            composer.form().commit.kind,
            "feat",
            "a commit must not reseed the draft"
        );
        assert_eq!(composer.form().commit.footer, "");
        composer.set_branch("fix/TICKET-8/x");
        assert_eq!(composer.form().commit.kind, "fix");
        assert_eq!(composer.form().commit.footer, "Refs TICKET-8");
    }

    #[test]
    fn update_config_keeps_the_draft_and_revalidates_against_new_rules() {
        let mut composer = Composer::new(conventional(), "main");
        composer.set_field(Field::Subject, "add a thing".to_string());
        let mut changed = conventional();
        changed.max_subject = 60;
        changed.reference = "Closes".to_string();
        composer.update_config(changed);
        assert_eq!(composer.form().commit.subject, "add a thing");
        assert_eq!(composer.form().commit.kind, "feat");
        assert_eq!(composer.rules().max_subject, 60);
        assert_eq!(composer.config().reference, "Closes");
    }

    #[test]
    fn update_config_refreshes_an_untouched_auto_footer() {
        let mut composer = Composer::new(conventional(), "feat/TICKET-4/x");
        assert_eq!(composer.form().commit.footer, "Refs TICKET-4");
        let mut changed = conventional();
        changed.reference = "Closes".to_string();
        composer.update_config(changed);
        assert_eq!(
            composer.form().commit.footer,
            "Closes TICKET-4",
            "the untouched auto footer follows the new reference keyword"
        );

        // An empty auto footer (no ticket, no co-author) becomes one when the
        // config now names a co-author.
        let mut plain = Composer::new(conventional(), "main");
        assert_eq!(plain.form().commit.footer, "");
        let mut with_co = conventional();
        with_co.co_author_name = Some("Marc Hinte".to_string());
        plain.update_config(with_co);
        assert_eq!(
            plain.form().commit.footer,
            "Co-authored-by: Marc Hinte",
            "a footer appears on an untouched draft"
        );
    }

    #[test]
    fn update_config_keeps_a_footer_the_user_edited() {
        let mut composer = Composer::new(conventional(), "feat/TICKET-4/x");
        composer.set_field(Field::Footer, "Refs TICKET-99".to_string());
        let mut changed = conventional();
        changed.reference = "Closes".to_string();
        changed.co_author = true;
        changed.co_author_name = Some("Marc Hinte".to_string());
        composer.update_config(changed);
        assert_eq!(composer.form().commit.footer, "Refs TICKET-99");
        assert_eq!(composer.form().commit.subject, "");
    }

    #[test]
    fn the_picker_scope_and_type_routes_clear_the_repair_report() {
        let mut composer = Composer::new(conventional(), "main");
        composer
            .form_mut()
            .set(Field::Subject, "add a thing.".to_string());
        composer.edited(Field::Subject);
        composer.finish().expect("repaired");
        assert!(!composer.fixes().is_empty());
        composer.pick_scope("api".to_string());
        assert!(composer.fixes().is_empty());
        assert_eq!(composer.form().commit.scope, "api");
    }

    #[test]
    fn draft_empty_ignores_the_type_and_whitespace() {
        let mut composer = Composer::new(conventional(), "main");
        assert!(composer.draft_empty());
        composer.set_field(Field::Subject, "   ".to_string());
        assert!(composer.draft_empty(), "whitespace is no draft");
        composer.set_field(Field::Subject, "add a thing".to_string());
        assert!(!composer.draft_empty());
        composer.set_field(Field::Subject, String::new());
        composer.set_field(Field::Footer, "Refs T-1".to_string());
        assert!(!composer.draft_empty(), "a footer counts");
    }

    #[test]
    fn amend_mode_starts_off_and_cancel_empties_the_form_and_keeps_the_branch() {
        let mut composer = Composer::new(conventional(), "feat/TICKET-4/x");
        assert!(!composer.amending());
        composer.apply_reuse(Commit {
            kind: "fix".to_string(),
            scope: "api".to_string(),
            subject: "old subject".to_string(),
            body: "old body".to_string(),
            ..Commit::default()
        });
        composer.set_amending(true);
        assert!(composer.amending());
        composer.cancel_amend();
        assert!(!composer.amending());
        assert_eq!(composer.branch(), "feat/TICKET-4/x");
        assert_eq!(composer.form().commit.kind, "feat", "first type again");
        assert_eq!(composer.form().commit.scope, "");
        assert_eq!(composer.form().commit.subject, "");
        assert_eq!(composer.form().commit.body, "");
        assert_eq!(
            composer.form().commit.footer,
            "",
            "no branch footer after cancel"
        );
        assert!(composer.draft_empty());
        assert!(
            composer
                .issues()
                .iter()
                .any(|issue| issue.severity == crate::domain::validate::Severity::Error),
            "an empty subject is reported again"
        );
    }
}
