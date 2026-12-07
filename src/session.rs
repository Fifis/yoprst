//! Interactive resolution of candidates and assembly of the output text.
//!
//! A [`Session`] is created when the user presses the process button. Obligatory candidates are applied at once;
//! ambiguous ones become *pending* and are presented one at a time, in textual order. The six interface buttons
//! correspond to [`Session::choose`] (four combinations of letter and scope), [`Session::undo`], and
//! [`Session::abort`].
//!
//! The original text is never modified. The output is rebuilt from the original text and the list of decisions,
//! either as plain text ([`Session::output_text`]) or as annotated segments for highlighting ([`Session::segments`]).

use crate::engine::{yo_for, Candidate, RuleBook};
use crate::markup::{protected_spans, Format};
use crate::rules::{Rule, RuleKind, RULES};

/// The state of one candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Obligatory ё, applied without asking.
    Automatic,
    /// Ambiguous, waiting for the user.
    Pending,
    /// Ambiguous, the user chose ё.
    ChosenYo,
    /// Ambiguous, the user chose е.
    ChosenYe,
    /// Ambiguous, left as е without a decision (processing aborted, or asking disabled).
    Skipped,
}

/// The letter selected by the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Letter {
    Ye,
    Yo,
}

/// Whether a choice applies to the current candidate only or to every pending candidate of the same word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    ThisOnce,
    Everywhere,
}

/// How a stretch of output text should be displayed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Plain,
    Automatic,
    ChosenYo,
    ChosenYe,
    Pending,
    /// The pending candidate about which the user is being asked right now.
    Current,
    Skipped,
}

/// A stretch of output text with its display mark.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub text: String,
    pub mark: Mark,
}

pub struct Session {
    text: String,
    candidates: Vec<Candidate>,
    decisions: Vec<Decision>,
    /// One entry per user action: the candidates it changed and their previous decisions, for undo.
    history: Vec<Vec<(usize, Decision)>>,
}

impl Session {
    /// Finds the candidates in `text` and applies the obligatory ones.
    /// If `ask_about_ambiguous` is false, ambiguous candidates are left as е and only highlighted. The `format`
    /// decides which markup is left untouched ([`crate::markup::protected_spans`]).
    pub fn start(
        text: &str, book: &RuleBook, enabled_rule_ids: &[String], ask_about_ambiguous: bool, format: Format,
    ) -> Session {
        let protected = protected_spans(text, format);
        let candidates = book.find_candidates(text, enabled_rule_ids, &protected);
        let mut decisions = Vec::with_capacity(candidates.len());
        for candidate in &candidates {
            let decision = match candidate.kind {
                RuleKind::ObligatoryYo => Decision::Automatic,
                RuleKind::Ambiguous if ask_about_ambiguous => Decision::Pending,
                RuleKind::Ambiguous => Decision::Skipped,
            };
            decisions.push(decision);
        }
        Session { text: text.to_string(), candidates, decisions, history: Vec::new() }
    }

    // ----- Queries used by the interface -----

    /// Index of the first pending candidate, i.e. the one the user is being asked about.
    fn current_index(&self) -> Option<usize> {
        self.decisions.iter().position(|&decision| decision == Decision::Pending)
    }

    /// The word currently awaiting a decision, as it appears in the original text.
    pub fn current_word(&self) -> Option<&str> {
        let index = self.current_index()?;
        let candidate = &self.candidates[index];
        Some(&self.text[candidate.match_start..candidate.match_end])
    }

    /// The rule that produced the current candidate.
    pub fn current_rule(&self) -> Option<&'static Rule> {
        let index = self.current_index()?;
        Some(&RULES[self.candidates[index].rule_index])
    }

    pub fn is_finished(&self) -> bool {
        self.current_index().is_none()
    }

    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    /// Number of ambiguous candidates found.
    pub fn ambiguous_total(&self) -> usize {
        self.candidates.iter().filter(|candidate| candidate.kind == RuleKind::Ambiguous).count()
    }

    /// Number of ambiguous candidates no longer pending.
    pub fn ambiguous_resolved(&self) -> usize {
        self.ambiguous_total() - self.decisions.iter().filter(|&&d| d == Decision::Pending).count()
    }

    /// Number of obligatory replacements applied.
    pub fn automatic_count(&self) -> usize {
        self.decisions.iter().filter(|&&d| d == Decision::Automatic).count()
    }

    /// How many ё each rule has put into the output so far (obligatory replacements and ambiguous words resolved as
    /// ё), in the order of the rule table; rules that put none are omitted. This only reads the decisions: the
    /// summary of the interface reports it, and it changes nothing in the output.
    pub fn applied_by_rule(&self) -> Vec<(&'static Rule, usize)> {
        let mut counts = vec![0usize; RULES.len()];
        for (candidate, decision) in self.candidates.iter().zip(&self.decisions) {
            if matches!(decision, Decision::Automatic | Decision::ChosenYo) {
                counts[candidate.rule_index] += 1;
            }
        }
        let mut applied = Vec::new();
        for (rule, count) in RULES.iter().zip(counts) {
            if count > 0 {
                applied.push((rule, count));
            }
        }
        applied
    }

    // ----- User actions -----

    /// Applies the user's choice to the current candidate and, with [`Scope::Everywhere`], to every other pending
    /// candidate of the same rule whose matched word is identical up to letter case. Does nothing if finished.
    pub fn choose(&mut self, letter: Letter, scope: Scope) {
        let Some(current) = self.current_index() else { return };
        let new_decision = match letter {
            Letter::Ye => Decision::ChosenYe,
            Letter::Yo => Decision::ChosenYo,
        };

        let mut affected = vec![current];
        if scope == Scope::Everywhere {
            let current_key = self.grouping_key(current);
            for index in current + 1..self.candidates.len() {
                if self.decisions[index] == Decision::Pending && self.grouping_key(index) == current_key {
                    affected.push(index);
                }
            }
        }
        self.apply(&affected, new_decision);
    }

    /// Stops asking: every pending candidate is left as е. The abort itself can be undone.
    pub fn abort(&mut self) {
        let pending: Vec<usize> =
            (0..self.decisions.len()).filter(|&index| self.decisions[index] == Decision::Pending).collect();
        if !pending.is_empty() {
            self.apply(&pending, Decision::Skipped);
        }
    }

    /// Reverts the most recent action. Returns false if there is nothing to undo.
    pub fn undo(&mut self) -> bool {
        let Some(changes) = self.history.pop() else { return false };
        for (index, previous) in changes {
            self.decisions[index] = previous;
        }
        true
    }

    /// Sets `decision` on the listed candidates and records the previous state as one undoable action.
    fn apply(&mut self, indices: &[usize], decision: Decision) {
        let mut changes = Vec::with_capacity(indices.len());
        for &index in indices {
            changes.push((index, self.decisions[index]));
            self.decisions[index] = decision;
        }
        self.history.push(changes);
    }

    /// Candidates with equal keys are «the same word» for the «Всегда …» buttons.
    fn grouping_key(&self, index: usize) -> (usize, String) {
        let candidate = &self.candidates[index];
        (candidate.rule_index, self.text[candidate.match_start..candidate.match_end].to_lowercase())
    }

    // ----- Output -----

    /// The processed text as plain text, suitable for copying.
    pub fn output_text(&self) -> String {
        let mut output = String::with_capacity(self.text.len());
        for segment in self.segments() {
            output.push_str(&segment.text);
        }
        output
    }

    /// The processed text divided into plain stretches and annotated candidate words.
    pub fn segments(&self) -> Vec<Segment> {
        let current = self.current_index();
        let mut segments = Vec::new();
        let mut position = 0;

        for (index, candidate) in self.candidates.iter().enumerate() {
            // Candidates are sorted and never overlap (guaranteed by the engine), so position <= match_start.
            if position < candidate.match_start {
                let plain = self.text[position..candidate.match_start].to_string();
                segments.push(Segment { text: plain, mark: Mark::Plain });
            }
            let mark = match self.decisions[index] {
                Decision::Automatic => Mark::Automatic,
                Decision::ChosenYo => Mark::ChosenYo,
                Decision::ChosenYe => Mark::ChosenYe,
                Decision::Skipped => Mark::Skipped,
                Decision::Pending if current == Some(index) => Mark::Current,
                Decision::Pending => Mark::Pending,
            };
            segments.push(Segment { text: self.render_candidate(index), mark });
            position = candidate.match_end;
        }

        if position < self.text.len() {
            segments.push(Segment { text: self.text[position..].to_string(), mark: Mark::Plain });
        }
        segments
    }

    /// The matched word with its target letter turned into ё if the decision calls for it.
    fn render_candidate(&self, index: usize) -> String {
        let candidate = &self.candidates[index];
        let before = &self.text[candidate.match_start..candidate.target_start];
        let target = &self.text[candidate.target_start..candidate.target_end];
        let after = &self.text[candidate.target_end..candidate.match_end];

        let wants_yo = matches!(self.decisions[index], Decision::Automatic | Decision::ChosenYo);
        let letter = if wants_yo { yo_for(target).unwrap_or(target) } else { target };
        format!("{before}{letter}{after}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "Все самолеты взлетели. Все было тихо. ВСЕ!";

    fn start(text: &str, ask: bool) -> Session {
        let book = RuleBook::compile_all().unwrap();
        let ids: Vec<String> = RULES.iter().map(|rule| rule.id.to_string()).collect();
        Session::start(text, &book, &ids, ask, Format::Plain)
    }

    #[test]
    fn markdown_code_and_addresses_keep_their_letters() {
        let book = RuleBook::compile_all().unwrap();
        let ids: Vec<String> = RULES.iter().map(|rule| rule.id.to_string()).collect();
        let text = "Все `все` [самолеты](https://все.рф/самолеты)\n\n    все самолеты\n";
        let mut session = Session::start(text, &book, &ids, true, Format::Markdown);
        assert_eq!(session.ambiguous_total(), 1);
        // «Always ё» reaches every candidate of the word, but a protected word is no candidate.
        session.choose(Letter::Yo, Scope::Everywhere);
        assert_eq!(session.output_text(), "Всё `все` [самолёты](https://все.рф/самолеты)\n\n    все самолеты\n");
        // The same text as plain text: every occurrence is a candidate.
        let plain = Session::start(text, &book, &ids, false, Format::Plain);
        assert_eq!(plain.output_text(), "Все `все` [самолёты](https://все.рф/самолёты)\n\n    все самолёты\n");
    }

    #[test]
    fn obligatory_rules_apply_immediately() {
        let session = start(SAMPLE, true);
        assert_eq!(session.output_text(), "Все самолёты взлетели. Все было тихо. ВСЕ!");
        assert_eq!(session.automatic_count(), 1);
        assert_eq!(session.ambiguous_total(), 3);
        assert_eq!(session.current_word(), Some("Все"));
    }

    #[test]
    fn button_sequences() {
        // (sequence of actions, expected output, expected «finished» state)
        type Action = fn(&mut Session);
        let ye: Action = |s| s.choose(Letter::Ye, Scope::ThisOnce);
        let yo: Action = |s| s.choose(Letter::Yo, Scope::ThisOnce);
        let always_yo: Action = |s| s.choose(Letter::Yo, Scope::Everywhere);
        let undo: Action = |s| {
            s.undo();
        };
        let abort: Action = |s| s.abort();

        let cases: &[(&[Action], &str, bool)] = &[
            (&[ye, yo, yo], "Все самолёты взлетели. Всё было тихо. ВСЁ!", true),
            (&[ye, ye, ye], "Все самолёты взлетели. Все было тихо. ВСЕ!", true),
            // «Всегда Ё» on the first «Все» covers «Все» and «ВСЕ» (case-insensitive grouping).
            (&[always_yo], "Всё самолёты взлетели. Всё было тихо. ВСЁ!", true),
            (&[ye, always_yo], "Все самолёты взлетели. Всё было тихо. ВСЁ!", true),
            (&[ye, yo, undo], "Все самолёты взлетели. Все было тихо. ВСЕ!", false),
            (&[always_yo, undo], "Все самолёты взлетели. Все было тихо. ВСЕ!", false),
            (&[ye, abort], "Все самолёты взлетели. Все было тихо. ВСЕ!", true),
            (&[ye, abort, undo, yo], "Все самолёты взлетели. Всё было тихо. ВСЕ!", false),
        ];

        for (index, (actions, expected_output, expected_finished)) in cases.iter().enumerate() {
            let mut session = start(SAMPLE, true);
            for action in actions.iter() {
                action(&mut session);
            }
            assert_eq!(session.output_text(), *expected_output, "case {index}");
            assert_eq!(session.is_finished(), *expected_finished, "case {index}");
        }
    }

    #[test]
    fn applied_counts_follow_the_decisions_without_changing_the_output() {
        // (actions on SAMPLE as letters: y = ё once, e = е once, a = abort; expected counts per rule ID)
        let cases: &[(&str, &[(&str, usize)])] = &[
            ("", &[("samolyot", 1)]),
            ("eyy", &[("samolyot", 1), ("vsyo", 2)]),
            ("eee", &[("samolyot", 1)]),
            ("ya", &[("samolyot", 1), ("vsyo", 1)]),
        ];
        for (actions, expected) in cases {
            let mut session = start(SAMPLE, true);
            for action in actions.chars() {
                match action {
                    'y' => session.choose(Letter::Yo, Scope::ThisOnce),
                    'e' => session.choose(Letter::Ye, Scope::ThisOnce),
                    _ => session.abort(),
                }
            }
            let before = session.output_text();
            let counts: Vec<(&str, usize)> =
                session.applied_by_rule().iter().map(|(rule, count)| (rule.id, *count)).collect();
            assert_eq!(counts, *expected, "actions {actions:?}");
            assert_eq!(session.output_text(), before, "counting changed the output");
        }
        // Words left as е without a decision are not counted.
        let skipped = start("все самолеты", false);
        let counts: Vec<(&str, usize)> = skipped.applied_by_rule().iter().map(|(rule, n)| (rule.id, *n)).collect();
        assert_eq!(counts, [("samolyot", 1)]);
    }

    #[test]
    fn actions_after_finish_are_harmless() {
        let mut session = start("все", true);
        session.choose(Letter::Yo, Scope::ThisOnce);
        session.choose(Letter::Ye, Scope::ThisOnce);
        assert_eq!(session.output_text(), "всё");
        assert!(session.undo());
        assert!(!session.undo());
    }

    #[test]
    fn not_asking_leaves_ambiguous_words_unchanged_but_marked() {
        let session = start("все самолеты", false);
        assert!(session.is_finished());
        assert_eq!(session.output_text(), "все самолёты");
        let marks: Vec<Mark> = session.segments().iter().map(|segment| segment.mark).collect();
        assert_eq!(marks, vec![Mark::Skipped, Mark::Plain, Mark::Automatic]);
    }

    #[test]
    fn segments_mark_the_current_candidate() {
        let session = start("все и все", true);
        let marks: Vec<Mark> = session.segments().iter().map(|segment| segment.mark).collect();
        assert_eq!(marks, vec![Mark::Current, Mark::Plain, Mark::Pending]);
    }

    #[test]
    fn unrelated_text_is_preserved_exactly() {
        let text = "  Ёлка,\n\tпоезд\r\n«ёж» — 42 ";
        let session = start(text, true);
        assert_eq!(session.output_text(), text);
    }

    #[test]
    fn processing_is_idempotent_for_obligatory_rules() {
        let once = start("Вертолетами и самолетов", true).output_text();
        let twice = start(&once, true).output_text();
        assert_eq!(once, "Вертолётами и самолётов");
        assert_eq!(twice, once);
    }
}
