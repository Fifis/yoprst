//! `wasm-bindgen` façade: exposes the engine and the session to the browser.
//!
//! This module contains no linguistic logic. It converts between Rust types and the simple values JavaScript
//! understands (strings, booleans, numbers, and small record objects). The interface script `web/app.js` creates
//! one [`WebEngine`] at start-up and one [`WebSession`] per press of the process button.

use crate::engine::RuleBook;
use crate::formats::{convert, convert_pieces};
use crate::markup::Format;
use crate::rules::{RuleKind, SETTINGS};
use crate::session::{Letter, Mark, Scope, Session};
use wasm_bindgen::prelude::*;

/// Description of one rule group (or of a setting), for building the option checkboxes.
#[wasm_bindgen(getter_with_clone)]
pub struct RuleInfo {
    pub id: String,
    pub title: String,
    pub description: String,
    /// "obligatory", "obligatory-ye", "ambiguous", or "setting"; used as a CSS class and for grouping.
    pub kind: String,
    pub enabled_by_default: bool,
}

/// A stretch of output text; `mark` is used directly as a CSS class name.
#[wasm_bindgen(getter_with_clone)]
pub struct SegmentView {
    pub text: String,
    pub mark: String,
}

/// How many letters one rule has changed in the output, for the summary under the buttons.
#[wasm_bindgen(getter_with_clone)]
pub struct RuleTally {
    pub id: String,
    pub title: String,
    pub count: usize,
}

/// Holds the compiled rule book for the lifetime of the page.
#[wasm_bindgen]
pub struct WebEngine {
    book: RuleBook,
}

#[wasm_bindgen]
impl WebEngine {
    /// Parses and compiles the embedded dictionaries. Malformed lines are skipped (see [`WebEngine::warnings`]);
    /// a JavaScript `Error` with a readable message is thrown only if the dictionaries cannot be compiled at all.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Result<WebEngine, JsError> {
        let book = RuleBook::compile_all().map_err(|message| JsError::new(&message))?;
        Ok(WebEngine { book })
    }

    pub fn rules(&self) -> Vec<RuleInfo> {
        let mut infos = Vec::new();
        for rule in self.book.rules() {
            let kind = match rule.kind {
                RuleKind::ObligatoryYo => "obligatory",
                RuleKind::ObligatoryYe => "obligatory-ye",
                RuleKind::Ambiguous => "ambiguous",
            };
            infos.push(RuleInfo {
                id: rule.id.to_string(),
                title: rule.title.to_string(),
                description: rule.description.to_string(),
                kind: kind.to_string(),
                enabled_by_default: rule.enabled_by_default,
            });
        }
        // The settings are switched like rule groups; the engine reads their IDs among the enabled ones.
        for setting in SETTINGS {
            infos.push(RuleInfo {
                id: setting.id.to_string(),
                title: setting.title.to_string(),
                description: setting.description.to_string(),
                kind: "setting".to_string(),
                enabled_by_default: setting.enabled_by_default,
            });
        }
        infos
    }

    /// Malformed dictionary lines that were skipped, one message each, for the journal.
    pub fn warnings(&self) -> Vec<String> {
        self.book.warnings().to_vec()
    }

    /// Number of usable dictionary entries.
    pub fn entry_count(&self) -> usize {
        self.book.entry_count()
    }

    /// Starts a new session on `text` with the given rules enabled; `format` is the page's input format ("plain",
    /// "markdown", "html", or "latex").
    pub fn process(
        &self, text: &str, enabled_rule_ids: Vec<String>, ask_about_ambiguous: bool, format: &str,
    ) -> WebSession {
        let format = Format::from_name(format);
        let session = Session::start(text, &self.book, &enabled_rule_ids, ask_about_ambiguous, format);
        WebSession { session, format }
    }
}

/// One processing run; each method corresponds to a button or to a piece of displayed status. The output is written
/// in the input format `format` and converted to the output format the page names when it asks for it, so that a
/// change of the output format keeps the decisions made so far.
#[wasm_bindgen]
pub struct WebSession {
    session: Session,
    format: Format,
}

#[wasm_bindgen]
impl WebSession {
    pub fn replace_with_ye(&mut self) {
        self.session.choose(Letter::Ye, Scope::ThisOnce);
    }

    pub fn replace_with_yo(&mut self) {
        self.session.choose(Letter::Yo, Scope::ThisOnce);
    }

    pub fn always_ye(&mut self) {
        self.session.choose(Letter::Ye, Scope::Everywhere);
    }

    pub fn always_yo(&mut self) {
        self.session.choose(Letter::Yo, Scope::Everywhere);
    }

    pub fn undo_last(&mut self) -> bool {
        self.session.undo()
    }

    pub fn abort(&mut self) {
        self.session.abort();
    }

    pub fn is_finished(&self) -> bool {
        self.session.is_finished()
    }

    pub fn can_undo(&self) -> bool {
        self.session.can_undo()
    }

    pub fn current_word(&self) -> Option<String> {
        self.session.current_word().map(|word| word.to_string())
    }

    /// The description of the current candidate's rule group, followed by the note of its dictionary entry, if any.
    pub fn current_rule_description(&self) -> Option<String> {
        let rule = self.session.current_rule()?;
        match self.session.current_note() {
            Some(note) => Some(format!("{} ({note})", rule.description)),
            None => Some(rule.description.to_string()),
        }
    }

    pub fn ambiguous_total(&self) -> usize {
        self.session.ambiguous_total()
    }

    pub fn ambiguous_resolved(&self) -> usize {
        self.session.ambiguous_resolved()
    }

    pub fn automatic_count(&self) -> usize {
        self.session.automatic_count()
    }

    /// Words broken by a hyphen and spaces that were recognised («перене- сённый»).
    pub fn broken_words(&self) -> usize {
        self.session.broken_words()
    }

    /// The whole result as plain text in `output_format`, for the copy button.
    pub fn output_text(&self, output_format: &str) -> String {
        convert(&self.session.output_text(), self.format, Format::from_name(output_format))
    }

    /// The rules that have changed letters in the output so far, in the order of the rule table.
    pub fn applied_by_rule(&self) -> Vec<RuleTally> {
        let mut tallies = Vec::new();
        for (rule, count) in self.session.applied_by_rule() {
            tallies.push(RuleTally { id: rule.id.to_string(), title: rule.title.to_string(), count });
        }
        tallies
    }

    /// The result as coloured segments in `output_format`, each converted on its own (see `convert_pieces`).
    pub fn segments(&self, output_format: &str) -> Vec<SegmentView> {
        let segments = self.session.segments();
        let texts: Vec<String> = segments.iter().map(|segment| segment.text.clone()).collect();
        let texts = convert_pieces(&texts, self.format, Format::from_name(output_format));
        let mut views = Vec::new();
        for (segment, text) in segments.into_iter().zip(texts) {
            let mark = match segment.mark {
                Mark::Plain => "plain",
                Mark::Automatic => "automatic",
                Mark::ChosenYo => "chosen-yo",
                Mark::ChosenYe => "chosen-ye",
                Mark::Pending => "pending",
                Mark::Current => "current",
                Mark::Skipped => "skipped",
            };
            views.push(SegmentView { text, mark: mark.to_string() });
        }
        views
    }
}
