//! Rule compilation and candidate detection.
//!
//! [`RuleBook::compile_all`] is the expensive step: it compiles every rule of [`crate::rules::RULES`] once, at
//! start-up. [`RuleBook::find_candidates`] is the cheap step, run each time the user presses the process button:
//! it scans the text with the enabled rules and returns the positions of letters that may need ё. It does not
//! modify the text; [`crate::session`] decides what to do with each candidate.
//!
//! Current strategy: one pass over the text per enabled rule. This is adequate for a small rule table; a large
//! dictionary will require a candidate-selection stage (e.g. a `RegexSet` pre-filter) before per-rule matching.

use crate::rules::{Rule, RuleKind, RULES};
use regex::{Regex, RegexBuilder};
use std::ops::Range;

/// Name of the capture group that must enclose the letter to be restored.
const TARGET_GROUP: &str = "target";

/// A rule together with its compiled regular expression.
pub struct CompiledRule {
    pub rule: &'static Rule,
    regex: Regex,
}

/// All rules, compiled and kept in table order.
pub struct RuleBook {
    rules: Vec<CompiledRule>,
}

/// A place in the text where a rule matched. All offsets are byte offsets into the original UTF-8 text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// Index into [`crate::rules::RULES`] of the rule that produced the candidate.
    pub rule_index: usize,
    pub kind: RuleKind,
    /// The whole match (normally one word), used for highlighting and for «Всегда …» grouping.
    pub match_start: usize,
    pub match_end: usize,
    /// The single letter е or Е to be turned into ё or Ё.
    pub target_start: usize,
    pub target_end: usize,
}

impl RuleBook {
    /// Compiles every rule in the table. Fails with a human-readable message naming the faulty rule.
    pub fn compile_all() -> Result<RuleBook, String> {
        let mut rules = Vec::with_capacity(RULES.len());
        for rule in RULES {
            let regex = RegexBuilder::new(rule.pattern)
                .case_insensitive(true)
                .build()
                .map_err(|error| format!("Правило «{}»: ошибка в регулярном выражении: {error}", rule.id))?;

            let has_target = regex.capture_names().any(|name| name == Some(TARGET_GROUP));
            if !has_target {
                return Err(format!("Правило «{}»: нет группы (?P<{TARGET_GROUP}>…)", rule.id));
            }
            rules.push(CompiledRule { rule, regex });
        }
        Ok(RuleBook { rules })
    }

    /// The compiled rules in table order, for building the interface.
    pub fn rules(&self) -> &[CompiledRule] {
        &self.rules
    }

    /// Finds all candidates of the enabled rules, sorted by position.
    ///
    /// Rules are applied in table order. A match that overlaps a stretch already claimed by an earlier rule is
    /// discarded, so the earlier, more specific rule always wins and no letter is ever claimed twice. The `protected`
    /// byte ranges ([`crate::markup::protected_spans`]: code, addresses, and other markup) count as claimed from the
    /// start, so no rule matches in them or across their edges.
    pub fn find_candidates(
        &self, text: &str, enabled_rule_ids: &[String], protected: &[Range<usize>],
    ) -> Vec<Candidate> {
        let mut candidates: Vec<Candidate> = Vec::new();
        // One flag per byte of the text: true if the byte lies inside an accepted match or a protected span.
        let mut claimed = vec![false; text.len()];
        for span in protected {
            for flag in &mut claimed[span.clone()] {
                *flag = true;
            }
        }

        for (rule_index, compiled) in self.rules.iter().enumerate() {
            let is_enabled = enabled_rule_ids.iter().any(|id| id == compiled.rule.id);
            if !is_enabled {
                continue;
            }

            for captures in compiled.regex.captures_iter(text) {
                let whole = captures.get(0).expect("group 0 always exists");
                let Some(target) = captures.name(TARGET_GROUP) else { continue };

                // Defensive check: a faulty pattern could capture something other than a single е/Е.
                if yo_for(target.as_str()).is_none() {
                    continue;
                }
                let overlaps = claimed[whole.start()..whole.end()].iter().any(|&is_claimed| is_claimed);
                if overlaps {
                    continue;
                }
                for flag in &mut claimed[whole.start()..whole.end()] {
                    *flag = true;
                }

                candidates.push(Candidate {
                    rule_index,
                    kind: compiled.rule.kind,
                    match_start: whole.start(),
                    match_end: whole.end(),
                    target_start: target.start(),
                    target_end: target.end(),
                });
            }
        }

        candidates.sort_by_key(|candidate| candidate.match_start);
        candidates
    }
}

/// Returns ё of the same case as the given letter, or `None` if it is not exactly one е or Е.
pub fn yo_for(letter: &str) -> Option<&'static str> {
    match letter {
        "е" => Some("ё"),
        "Е" => Some("Ё"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_rule_ids() -> Vec<String> {
        RULES.iter().map(|rule| rule.id.to_string()).collect()
    }

    /// Returns the matched words of all candidates, for compact assertions.
    fn matched_words(text: &str, enabled: &[String]) -> Vec<String> {
        let book = RuleBook::compile_all().expect("rule table must compile");
        let candidates = book.find_candidates(text, enabled, &[]);
        candidates.iter().map(|c| text[c.match_start..c.match_end].to_string()).collect()
    }

    #[test]
    fn rule_table_compiles() {
        assert!(RuleBook::compile_all().is_ok());
    }

    #[test]
    fn detects_expected_words() {
        // (input, expected matched words)
        let cases: &[(&str, &[&str])] = &[
            ("самолет", &["самолет"]),
            ("Вертолетами и самолетов", &["Вертолетами", "самолетов"]),
            ("САМОЛЕТ.", &["САМОЛЕТ"]),
            ("«Все» — все!", &["Все", "все"]),
            // Already correct, or outside the rules: no candidates.
            ("самолёт, всё", &[]),
            ("самолетик", &[]),
            ("полет", &[]),
            ("весь, вселенная", &[]),
        ];
        for (input, expected) in cases {
            assert_eq!(matched_words(input, &all_rule_ids()), *expected, "input: {input}");
        }
    }

    #[test]
    fn disabled_rules_are_ignored() {
        let only_samolyot = vec!["samolyot".to_string()];
        assert_eq!(matched_words("все самолеты", &only_samolyot), vec!["самолеты"]);
        assert!(matched_words("все самолеты", &[]).is_empty());
    }

    #[test]
    fn target_is_the_single_ye_letter() {
        let book = RuleBook::compile_all().unwrap();
        let text = "Вертолеты";
        let candidate = &book.find_candidates(text, &all_rule_ids(), &[])[0];
        assert_eq!(&text[candidate.target_start..candidate.target_end], "е");
        assert_eq!(candidate.kind, RuleKind::ObligatoryYo);
    }

    #[test]
    fn protected_spans_and_their_edges_are_never_claimed() {
        let book = RuleBook::compile_all().unwrap();
        let text = "все `все` самолеты";
        let code = text.find('`').unwrap()..text.rfind('`').unwrap() + 1;
        let words = |protected: &[Range<usize>]| -> Vec<&str> {
            let found = book.find_candidates(text, &all_rule_ids(), protected);
            found.iter().map(|c| &text[c.match_start..c.match_end]).collect()
        };
        assert_eq!(words(&[]), ["все", "все", "самолеты"]);
        assert_eq!(words(&[code.clone()]), ["все", "самолеты"]);
        // A span covering only part of a word protects the whole word.
        assert_eq!(words(&[code.start + 2..code.start + 3]), ["все", "самолеты"]);
    }

    #[test]
    fn yo_preserves_case() {
        assert_eq!(yo_for("е"), Some("ё"));
        assert_eq!(yo_for("Е"), Some("Ё"));
        assert_eq!(yo_for("ё"), None);
        assert_eq!(yo_for("e"), None); // Latin e
    }
}
