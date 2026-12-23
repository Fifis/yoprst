//! Interactive resolution of candidates and assembly of the output text.
//!
//! A [`Session`] is created when the user presses the process button. Obligatory candidates (е → ё, and with the
//! check of written ё also ё → е) are applied at once; ambiguous ones become *pending* and are presented one at a
//! time, in textual order. The six interface buttons correspond to [`Session::choose`] (four combinations of letter
//! and scope), [`Session::undo`], and [`Session::abort`].
//!
//! The original text is never modified. The output is rebuilt from the original text and the list of decisions,
//! either as plain text ([`Session::output_text`]) or as annotated segments for highlighting ([`Session::segments`]).

use crate::engine::{with_ye, with_yo, Candidate, RuleBook};
use crate::markup::{protected_spans, Format};
use crate::rules::{Rule, RuleKind};
use std::collections::BTreeMap;

/// The state of one candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Obligatory, applied without asking: ё for [`RuleKind::ObligatoryYo`], е for [`RuleKind::ObligatoryYe`].
    Automatic,
    /// Ambiguous, waiting for the user.
    Pending,
    /// Ambiguous, the user chose ё.
    ChosenYo,
    /// Ambiguous, the user chose е.
    ChosenYe,
    /// Ambiguous, left as written without a decision (processing aborted, or asking disabled).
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
    /// Words broken by a hyphen and spaces that the engine recognised («перене- сённый»).
    broken_words: usize,
    /// One entry per user action: the candidates it changed and their previous decisions, for undo.
    history: Vec<Vec<(usize, Decision)>>,
}

impl Session {
    /// Finds the candidates in `text` and applies the obligatory ones.
    /// If `ask_about_ambiguous` is false, ambiguous candidates are left as written and only highlighted. Markup, as
    /// `format` defines it, and words with a stress mark are left untouched ([`crate::markup::protected_spans`]).
    pub fn start(
        text: &str, book: &RuleBook, enabled_rule_ids: &[String], ask_about_ambiguous: bool, format: Format,
    ) -> Session {
        let protected = protected_spans(text, format);
        let findings = book.examine(text, enabled_rule_ids, &protected);
        let candidates = findings.candidates;
        let mut decisions = Vec::with_capacity(candidates.len());
        for candidate in &candidates {
            let decision = match candidate.kind {
                RuleKind::ObligatoryYo | RuleKind::ObligatoryYe => Decision::Automatic,
                RuleKind::Ambiguous if ask_about_ambiguous => Decision::Pending,
                RuleKind::Ambiguous => Decision::Skipped,
            };
            decisions.push(decision);
        }
        let broken_words = findings.broken_words;
        Session { text: text.to_string(), candidates, decisions, broken_words, history: Vec::new() }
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

    /// The rule group that produced the current candidate.
    pub fn current_rule(&self) -> Option<&'static Rule> {
        let index = self.current_index()?;
        Some(self.candidates[index].rule)
    }

    /// The note of the dictionary entry behind the current candidate («мел — сущ., мёл — гл. мести»), if any.
    pub fn current_note(&self) -> Option<&'static str> {
        let index = self.current_index()?;
        self.candidates[index].note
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

    /// Number of words broken by a hyphen and spaces that were recognised («перене- сённый»); the interface then
    /// suggests removing such breaks with the reflower.
    pub fn broken_words(&self) -> usize {
        self.broken_words
    }

    /// How many letters each rule group has changed in the output so far (obligatory replacements, and ambiguous
    /// letters resolved otherwise than written), in the order of the rule table; groups that changed none are
    /// omitted. This only reads the decisions: the summary of the interface reports it.
    pub fn applied_by_rule(&self) -> Vec<(&'static Rule, usize)> {
        let mut counts: BTreeMap<usize, (&'static Rule, usize)> = BTreeMap::new();
        for (index, candidate) in self.candidates.iter().enumerate() {
            if self.letter(index) != &self.text[candidate.target_start..candidate.target_end] {
                counts.entry(candidate.rule_index).or_insert((candidate.rule, 0)).1 += 1;
            }
        }
        counts.into_values().collect()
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

    /// Stops asking: every pending candidate is left as written. The abort itself can be undone.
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

    /// Candidates with equal keys are «the same letter of the same word» for the «Всегда …» buttons: same rule group,
    /// same matched word up to letter case and to е/ё («все» and a checked «всё»), same position of the letter in it
    /// (т[её]м[её]н has two letters).
    fn grouping_key(&self, index: usize) -> (usize, String, usize) {
        let candidate = &self.candidates[index];
        let word = self.text[candidate.match_start..candidate.match_end].to_lowercase().replace('ё', "е");
        (candidate.rule_index, word, candidate.target_start - candidate.match_start)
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

    /// The processed text divided into plain stretches and annotated words.
    ///
    /// The engine sorts candidates by position, one per letter; each lies in a word (a hyphen-separated part), and
    /// the words of different candidates either coincide or do not overlap. A word with one candidate is one
    /// segment. A word with several (т[её]м[её]н) is cut after each candidate's letter, the last piece running to the
    /// end of the word, so that every letter keeps its own mark: «тё|мен».
    pub fn segments(&self) -> Vec<Segment> {
        let current = self.current_index();
        let mut segments = Vec::new();
        let mut position = 0;
        let mut index = 0;

        while index < self.candidates.len() {
            let word_start = self.candidates[index].word_start;
            let word_end = self.candidates[index].word_end;
            let mut next = index;
            while next < self.candidates.len() && self.candidates[next].word_start == word_start {
                next += 1;
            }

            if position < word_start {
                segments.push(Segment { text: self.text[position..word_start].to_string(), mark: Mark::Plain });
            }
            let mut piece_start = word_start;
            for piece in index..next {
                let candidate = &self.candidates[piece];
                let piece_end = if piece + 1 == next { word_end } else { candidate.target_end };
                let mut text = String::new();
                text.push_str(&self.text[piece_start..candidate.target_start]);
                text.push_str(self.letter(piece));
                text.push_str(&self.text[candidate.target_end..piece_end]);
                segments.push(Segment { text, mark: self.mark(piece, current) });
                piece_start = piece_end;
            }
            position = word_end;
            index = next;
        }

        if position < self.text.len() {
            segments.push(Segment { text: self.text[position..].to_string(), mark: Mark::Plain });
        }
        segments
    }

    /// The candidate's letter in the output, in the case of the original: as decided, or as written while undecided.
    fn letter(&self, index: usize) -> &str {
        let candidate = &self.candidates[index];
        let original = &self.text[candidate.target_start..candidate.target_end];
        match self.decisions[index] {
            Decision::Automatic if candidate.kind == RuleKind::ObligatoryYe => with_ye(original),
            Decision::Automatic | Decision::ChosenYo => with_yo(original),
            Decision::ChosenYe => with_ye(original),
            Decision::Pending | Decision::Skipped => original,
        }
    }

    fn mark(&self, index: usize, current: Option<usize>) -> Mark {
        match self.decisions[index] {
            Decision::Automatic => Mark::Automatic,
            Decision::ChosenYo => Mark::ChosenYo,
            Decision::ChosenYe => Mark::ChosenYe,
            Decision::Skipped => Mark::Skipped,
            Decision::Pending if current == Some(index) => Mark::Current,
            Decision::Pending => Mark::Pending,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::{test_data, ALL_CAPS, BROKEN_WORDS, CHECK_YO};

    const SAMPLE: &str = "Все самолеты взлетели. Все было тихо. ВСЕ!";

    fn book() -> RuleBook {
        RuleBook::compile(test_data::RULES, test_data::MORPHOLOGY).unwrap()
    }

    fn all_ids() -> Vec<String> {
        let mut ids: Vec<String> = test_data::RULES.iter().map(|rule| rule.id.to_string()).collect();
        ids.push(ALL_CAPS.id.to_string());
        ids
    }

    fn start(text: &str, ask: bool) -> Session {
        Session::start(text, &book(), &all_ids(), ask, Format::Plain)
    }

    #[test]
    fn markdown_code_and_addresses_keep_their_letters() {
        let book = book();
        let ids = all_ids();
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

    /// HTML and LaTeX markup keep their letters; prose between it is restored. Converted segment by segment, as the
    /// page shows them, the output reads as the whole output converted at once.
    #[test]
    fn html_and_latex_markup_keep_their_letters() {
        use crate::formats::{convert, convert_pieces};
        let (book, ids) = (book(), all_ids());
        let html = "<p title=\"самолеты\">Самолеты&nbsp;летят</p><!-- самолеты -->\n";
        let session = Session::start(html, &book, &ids, false, Format::Html);
        assert_eq!(session.output_text(), "<p title=\"самолеты\">Самолёты&nbsp;летят</p><!-- самолеты -->\n");
        let latex = "\\documentclass{article}\n\\begin{document}\nСамолеты \\verb|самолеты| --- $самолеты$.\n\
                     \\end{document}\n";
        let session = Session::start(latex, &book, &ids, false, Format::Latex);
        let output = session.output_text();
        assert!(output.contains("\nСамолёты \\verb|самолеты| --- $самолеты$.\n"), "{output}");
        let texts: Vec<String> = session.segments().into_iter().map(|segment| segment.text).collect();
        assert!(texts.len() > 1);
        for to in [Format::Plain, Format::Html] {
            assert_eq!(convert_pieces(&texts, Format::Latex, to).concat(), convert(&output, Format::Latex, to));
        }
    }

    /// A word with a stress mark is neither changed nor asked about, however the format writes the mark. The marks
    /// stand where the letters before them alone would match an entry. Words without a mark are treated as usual, and
    /// so is the unmarked part of a hyphenated word.
    #[test]
    fn words_with_a_stress_mark_keep_their_letters() {
        let (book, ids) = (book(), all_ids());
        let cases = [
            (Format::Plain, "самолета́, все́, верто- лета́"),
            (Format::Markdown, "**самолета́**, самолета&#769;"),
            (Format::Html, "<b>самолета&#x301;</b>, самолет&aacute;"),
            (Format::Latex, r"\emph{самолет\'{а}}, самолет\'а, самолет{\'а}"),
        ];
        for (format, stressed) in cases {
            let text = format!("{stressed}, самолет-разве́дчик, все");
            let session = Session::start(&text, &book, &ids, true, format);
            assert_eq!(session.output_text(), format!("{stressed}, самолёт-разве́дчик, все"));
            assert_eq!((session.automatic_count(), session.ambiguous_total(), session.broken_words()), (1, 1, 0));
        }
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

    #[test]
    fn each_letter_of_a_doubly_ambiguous_word_is_decided_separately() {
        let mut session = start("темен и темен", true);
        assert_eq!(session.current_note(), Some("темя — темён, тёмный — тёмен"));
        let pieces: Vec<(String, Mark)> = session.segments().into_iter().map(|s| (s.text, s.mark)).collect();
        let expected = [("те", Mark::Current), ("мен", Mark::Pending), (" и ", Mark::Plain), ("те", Mark::Pending),
                        ("мен", Mark::Pending)];
        let expected: Vec<(String, Mark)> = expected.iter().map(|(text, mark)| (text.to_string(), *mark)).collect();
        assert_eq!(pieces, expected);
        // «Всегда Ё» on the first letter reaches the first letter of the second word, and only it.
        session.choose(Letter::Yo, Scope::Everywhere);
        assert_eq!(session.output_text(), "тёмен и тёмен");
        session.choose(Letter::Ye, Scope::Everywhere);
        assert!(session.is_finished());
        assert_eq!(session.output_text(), "тёмен и тёмен");
    }

    #[test]
    fn written_yo_can_become_ye_and_broken_words_are_counted() {
        let mut ids = all_ids();
        ids.push(CHECK_YO.id.to_string());
        ids.push(BROKEN_WORDS.id.to_string());
        let mut session = Session::start("Всё о само- лете и афёре; всё.", &book(), &ids, true, Format::Plain);
        // The «е» dictionary turns «афёре» into «афере» at once; the written ё of «всё» are asked about.
        assert_eq!(session.broken_words(), 1);
        assert_eq!(session.current_word(), Some("Всё"));
        // «Всегда Е» reaches the second «всё» as well.
        session.choose(Letter::Ye, Scope::Everywhere);
        assert!(session.is_finished());
        assert_eq!(session.output_text(), "Все о само- лёте и афере; все.");
        let applied: Vec<(&str, usize)> =
            session.applied_by_rule().iter().map(|(rule, count)| (rule.id, *count)).collect();
        assert_eq!(applied, [("samolyot", 1), ("vsyo", 2), ("afera", 1)]);
        // Undone, the written ё are back as they were.
        session.undo();
        assert_eq!(session.output_text(), "Всё о само- лёте и афере; всё.");
    }
}
