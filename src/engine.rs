//! Rule compilation and candidate detection.
//!
//! [`RuleBook::compile_all`] is the expensive step, run once at start-up: it parses the dictionaries
//! ([`crate::dictionary`]) and compiles all their patterns into two `RegexSet`s, one for common words and one for
//! proper names. [`RuleBook::find_candidates`] is the cheap step, run each time the user presses the process button:
//! it returns the positions of letters е that may need ё. It does not modify the text; [`crate::session`] decides
//! what to do with each candidate.
//!
//! # Strategy
//!
//! The text is cut into words: letters joined by single hyphens. Every word and every run of its hyphen-separated
//! parts («кик-боксер» and «боксер») is a *span*; a span is tried only if it contains е. This reproduces
//! «whole words, the hyphen being a boundary» without `\b`, which would push `regex` off its fast automaton on
//! Cyrillic text (hundreds of times slower). Each set answers in one pass which patterns match a span; only those
//! patterns are then run individually, to locate their `yoN` groups. The individual regexes are compiled lazily,
//! on first use, since most of the several thousand entries never match a given text.
//!
//! Common words are matched against the lower-cased span, proper names against the span as written. A span in
//! capitals (at least two letters, none lower-case) is processed only if the [`ALL_CAPS`] setting is enabled; proper
//! names are then also tried with a capital first letter in each part («ПУГАЧЕВ» → «Пугачев») and wholly in lower
//! case (entries such as «пугачёвщин»). All these forms keep the byte offsets of the original text.
//!
//! A letter claimed by several entries is a single candidate; it is ambiguous if any of them is ambiguous.

use crate::dictionary::{parse_dictionary, Entry, Morphology};
use crate::rules::{Rule, RuleKind, ALL_CAPS, MORPHOLOGY, RULES};
use regex::{Regex, RegexSet, RegexSetBuilder};
use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::ops::Range;

/// A dictionary entry with its regex, compiled on first use (`None` if it fails to compile).
struct CompiledEntry {
    rule_index: usize,
    entry: Entry,
    regex: OnceCell<Option<Regex>>,
}

/// A `RegexSet` over some of the entries, with the entry index of each of its patterns.
struct EntrySet {
    set: RegexSet,
    entry_indices: Vec<usize>,
}

/// All rule groups, parsed and compiled.
pub struct RuleBook {
    rules: &'static [Rule],
    entries: Vec<CompiledEntry>,
    common: EntrySet,
    proper: EntrySet,
    /// Words: letters joined by single hyphens.
    word: Regex,
    /// Malformed dictionary lines, skipped; reported to the user in the journal.
    warnings: Vec<String>,
}

/// A letter е that may need ё. All offsets are byte offsets into the original UTF-8 text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// Index of the rule group in the rule book, and the group itself.
    pub rule_index: usize,
    pub rule: &'static Rule,
    /// Ambiguous if any entry claiming the letter is ambiguous.
    pub kind: RuleKind,
    /// The note of the entry, if any («мел — сущ., мёл — гл. мести»).
    pub note: Option<&'static str>,
    /// The longest matched span (one word or hyphenated words): shown in questions and used for «Всегда …».
    pub match_start: usize,
    pub match_end: usize,
    /// The hyphen-separated part containing the letter: the stretch highlighted in the output.
    pub word_start: usize,
    pub word_end: usize,
    /// The letter е or Е to be turned into ё or Ё.
    pub target_start: usize,
    pub target_end: usize,
}

/// What is known about one letter while the spans are examined.
struct Hit {
    target_end: usize,
    entry_index: usize,
    ambiguous: bool,
    matched: Range<usize>,
    word: Range<usize>,
}

impl RuleBook {
    /// Parses and compiles the real dictionaries ([`crate::rules::RULES`]).
    pub fn compile_all() -> Result<RuleBook, String> {
        RuleBook::compile(RULES, MORPHOLOGY)
    }

    /// Parses and compiles the given rule groups. Malformed lines are skipped and listed in [`RuleBook::warnings`];
    /// an error is returned only if a whole set cannot be built.
    pub fn compile(rules: &'static [Rule], morphology_text: &'static str) -> Result<RuleBook, String> {
        let mut warnings = Vec::new();
        let morphology = Morphology::parse(morphology_text, &mut warnings);

        let mut entries = Vec::new();
        for (rule_index, rule) in rules.iter().enumerate() {
            let parsed = parse_dictionary(rule.file, rule.contents, &morphology, !rule.proper_names, &mut warnings);
            for entry in parsed {
                entries.push(CompiledEntry { rule_index, entry, regex: OnceCell::new() });
            }
        }

        let common = build_set(rules, &entries, false, &mut warnings)?;
        let proper = build_set(rules, &entries, true, &mut warnings)?;
        let word = Regex::new(r"\p{L}+(?:-\p{L}+)*").expect("the word pattern is valid");
        Ok(RuleBook { rules, entries, common, proper, word, warnings })
    }

    /// The rule groups in table order, for building the interface.
    pub fn rules(&self) -> &'static [Rule] {
        self.rules
    }

    /// Malformed dictionary lines that were skipped.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// Number of usable dictionary entries.
    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }

    /// Finds the candidates of the enabled rule groups, sorted by position. `enabled_rule_ids` may also contain
    /// [`ALL_CAPS`]`.id`. Words touching a `protected` byte range ([`crate::markup::protected_spans`]: code,
    /// addresses, and other markup) are skipped.
    pub fn find_candidates(
        &self, text: &str, enabled_rule_ids: &[String], protected: &[Range<usize>],
    ) -> Vec<Candidate> {
        let mut enabled = Vec::with_capacity(self.rules.len());
        for rule in self.rules {
            enabled.push(enabled_rule_ids.iter().any(|id| id == rule.id));
        }
        let all_caps_enabled = enabled_rule_ids.iter().any(|id| id == ALL_CAPS.id);

        let mut is_protected = vec![false; text.len()];
        for range in protected {
            for flag in &mut is_protected[range.clone()] {
                *flag = true;
            }
        }

        let lower = lowercase_same_length(text);
        let mut hits: BTreeMap<usize, Hit> = BTreeMap::new();

        for token in self.word.find_iter(text) {
            let parts = hyphen_parts(token.range(), text);
            // Every run of consecutive parts, from single parts to the whole hyphenated word.
            for first in 0..parts.len() {
                for last in first..parts.len() {
                    let span = parts[first].start..parts[last].end;
                    let original = &text[span.clone()];
                    let lowered = &lower[span.clone()];
                    if !lowered.contains('е') || is_protected[span.clone()].iter().any(|&flag| flag) {
                        continue;
                    }
                    let in_capitals = is_in_capitals(original);
                    if in_capitals && !all_caps_enabled {
                        continue;
                    }

                    self.collect_hits(&self.common, lowered, text, &span, &parts, &enabled, &mut hits);
                    if in_capitals {
                        let title_cased = title_case_same_length(lowered);
                        self.collect_hits(&self.proper, &title_cased, text, &span, &parts, &enabled, &mut hits);
                        self.collect_hits(&self.proper, lowered, text, &span, &parts, &enabled, &mut hits);
                    } else {
                        self.collect_hits(&self.proper, original, text, &span, &parts, &enabled, &mut hits);
                    }
                }
            }
        }

        let mut candidates = Vec::with_capacity(hits.len());
        for (target_start, hit) in hits {
            let compiled = &self.entries[hit.entry_index];
            candidates.push(Candidate {
                rule_index: compiled.rule_index,
                rule: &self.rules[compiled.rule_index],
                kind: if hit.ambiguous { RuleKind::Ambiguous } else { RuleKind::ObligatoryYo },
                note: compiled.entry.note,
                match_start: hit.matched.start,
                match_end: hit.matched.end,
                word_start: hit.word.start,
                word_end: hit.word.end,
                target_start,
                target_end: hit.target_end,
            });
        }
        candidates
    }

    /// Runs one set on `haystack` (a form of the span with the same byte offsets) and records the letters е that the
    /// `yoN` groups of the matching, enabled entries capture.
    #[allow(clippy::too_many_arguments)]
    fn collect_hits(
        &self, entry_set: &EntrySet, haystack: &str, text: &str, span: &Range<usize>, parts: &[Range<usize>],
        enabled: &[bool], hits: &mut BTreeMap<usize, Hit>,
    ) {
        for position in entry_set.set.matches(haystack).iter() {
            let entry_index = entry_set.entry_indices[position];
            let compiled = &self.entries[entry_index];
            if !enabled[compiled.rule_index] {
                continue;
            }
            let regex = compiled.regex.get_or_init(|| Regex::new(&compiled.entry.pattern).ok());
            let Some(captures) = regex.as_ref().and_then(|regex| regex.captures(haystack)) else { continue };
            let ambiguous = self.rules[compiled.rule_index].kind == RuleKind::Ambiguous;

            for number in 1..=compiled.entry.targets {
                let Some(letter) = captures.name(&format!("yo{number}")) else { continue };
                let target = span.start + letter.start()..span.start + letter.end();
                // Only е is restored; a letter already written as ё is left as it is.
                if yo_for(&text[target.clone()]).is_none() {
                    continue;
                }
                let word = parts.iter().find(|part| part.contains(&target.start)).cloned().unwrap_or(span.clone());
                record_hit(hits, target, entry_index, ambiguous, span.clone(), word);
            }
        }
    }
}

/// Builds the set of common-word or proper-name entries. If the set does not compile, the faulty patterns are
/// found one by one (slow, but only when a dictionary is broken), reported, and left out.
fn build_set(
    rules: &[Rule], entries: &[CompiledEntry], proper_names: bool, warnings: &mut Vec<String>,
) -> Result<EntrySet, String> {
    let mut entry_indices = Vec::new();
    for (index, compiled) in entries.iter().enumerate() {
        if rules[compiled.rule_index].proper_names == proper_names {
            entry_indices.push(index);
        }
    }
    let patterns = |indices: &[usize]| -> Vec<String> {
        indices.iter().map(|&index| entries[index].entry.pattern.clone()).collect()
    };
    if let Ok(set) = new_set(patterns(&entry_indices)) {
        return Ok(EntrySet { set, entry_indices });
    }

    let mut usable = Vec::new();
    for index in entry_indices {
        let compiled = &entries[index];
        match Regex::new(&compiled.entry.pattern) {
            Ok(_) => usable.push(index),
            Err(error) => {
                let file = rules[compiled.rule_index].file;
                warnings.push(format!("{file}:{}: выражение не компилируется: {error}", compiled.entry.line));
            }
        }
    }
    let set = new_set(patterns(&usable)).map_err(|error| format!("Словари не компилируются: {error}"))?;
    Ok(EntrySet { set, entry_indices: usable })
}

/// Cache of the lazy automaton of each set. The default (2 MiB) is too small for some 2,600 patterns: the cache
/// fills, is cleared, and fills again, and matching becomes a hundred times slower (48 s against 0.5 s for 320 KB of
/// text, measured natively; 8 MiB already suffices). The cache grows only as far as a text needs.
const SET_CACHE_BYTES: usize = 16 << 20;

fn new_set(patterns: Vec<String>) -> Result<RegexSet, regex::Error> {
    RegexSetBuilder::new(patterns).dfa_size_limit(SET_CACHE_BYTES).build()
}

/// Records one letter. An ambiguous entry takes precedence over an obligatory one; the longest span is kept.
fn record_hit(
    hits: &mut BTreeMap<usize, Hit>, target: Range<usize>, entry_index: usize, ambiguous: bool,
    matched: Range<usize>, word: Range<usize>,
) {
    match hits.get_mut(&target.start) {
        None => {
            hits.insert(target.start, Hit { target_end: target.end, entry_index, ambiguous, matched, word });
        }
        Some(hit) => {
            if ambiguous && !hit.ambiguous {
                hit.ambiguous = true;
                hit.entry_index = entry_index;
            }
            if matched.len() > hit.matched.len() {
                hit.matched = matched;
            }
        }
    }
}

/// The byte ranges of the hyphen-separated parts of a word.
fn hyphen_parts(word: Range<usize>, text: &str) -> Vec<Range<usize>> {
    let mut parts = Vec::new();
    let mut part_start = word.start;
    for (offset, c) in text[word.clone()].char_indices() {
        if c == '-' {
            parts.push(part_start..word.start + offset);
            part_start = word.start + offset + 1;
        }
    }
    parts.push(part_start..word.end);
    parts
}

/// True for a span of at least two letters with no lower-case letter («ПУГАЧЕВ», «ПО-САМОЛЕТНОМУ»).
fn is_in_capitals(span: &str) -> bool {
    let mut letters = 0;
    for c in span.chars() {
        if c.is_lowercase() {
            return false;
        }
        if c.is_alphabetic() {
            letters += 1;
        }
    }
    letters >= 2
}

/// Lower-cases letter by letter, keeping every byte offset: a letter whose lower case has another length in UTF-8
/// (none in Cyrillic) is kept as it is.
fn lowercase_same_length(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for c in text.chars() {
        let mut lower = c.to_lowercase();
        match (lower.next(), lower.next()) {
            (Some(single), None) if single.len_utf8() == c.len_utf8() => output.push(single),
            _ => output.push(c),
        }
    }
    output
}

/// Capitalises the first letter of each hyphen-separated part of a lower-cased span, keeping byte offsets.
fn title_case_same_length(lowered: &str) -> String {
    let mut output = String::with_capacity(lowered.len());
    let mut at_part_start = true;
    for c in lowered.chars() {
        if at_part_start && c.is_alphabetic() {
            let mut upper = c.to_uppercase();
            match (upper.next(), upper.next()) {
                (Some(single), None) if single.len_utf8() == c.len_utf8() => output.push(single),
                _ => output.push(c),
            }
        } else {
            output.push(c);
        }
        at_part_start = c == '-';
    }
    output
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
    use crate::rules::test_data;

    fn book() -> RuleBook {
        RuleBook::compile(test_data::RULES, test_data::MORPHOLOGY).expect("test rules must compile")
    }

    fn all_ids() -> Vec<String> {
        let mut ids: Vec<String> = test_data::RULES.iter().map(|rule| rule.id.to_string()).collect();
        ids.push(ALL_CAPS.id.to_string());
        ids
    }

    /// The text with obligatory ё restored and ambiguous letters shown as «[е|ё]».
    fn render(book: &RuleBook, text: &str, enabled: &[String], protected: &[Range<usize>]) -> String {
        let candidates = book.find_candidates(text, enabled, protected);
        let mut output = String::new();
        let mut position = 0;
        for candidate in candidates {
            output.push_str(&text[position..candidate.target_start]);
            let upper = &text[candidate.target_start..candidate.target_end] == "Е";
            output.push_str(match (candidate.kind, upper) {
                (RuleKind::ObligatoryYo, false) => "ё",
                (RuleKind::ObligatoryYo, true) => "Ё",
                (RuleKind::Ambiguous, false) => "[е|ё]",
                (RuleKind::Ambiguous, true) => "[Е|Ё]",
            });
            position = candidate.target_end;
        }
        output.push_str(&text[position..]);
        output
    }

    #[test]
    fn test_rules_compile_without_warnings() {
        let book = book();
        assert!(book.warnings().is_empty(), "{:?}", book.warnings());
        assert_eq!(book.entry_count(), 9);
    }

    #[test]
    fn restores_and_flags_expected_letters() {
        // (input, expected rendering)
        let cases: &[(&str, &str)] = &[
            // Obligatory ё in the stem, case forms, a hyphenated entry, punctuation boundaries.
            ("самолет", "самолёт"),
            ("Вертолетами и самолетов.", "Вертолётами и самолётов."),
            ("«по-самолетному»", "«по-самолётному»"),
            // Already ё, or a word the entry does not describe: unchanged.
            ("самолёт, самолетик, полет", "самолёт, самолетик, полет"),
            // Ambiguous: flagged, both letters of т[её]м[её]н separately; the hyphen is a boundary.
            ("Все", "Вс[е|ё]"),
            ("темен", "т[е|ё]м[е|ё]н"),
            ("все-таки", "вс[е|ё]-таки"),
            // Proper names: case-sensitive, ё from the ending of a patronymic, hyphenated names.
            ("Артем Артемович", "Артём Артёмович"),
            ("артем", "артем"),
            ("Берн-Джонс", "Бёрн-Джонс"),
            ("Тема урока", "Т[е|ё]ма урока"),
            ("тема", "тема"),
            // A lower-case entry in a proper-name dictionary matches only lower case (to be decided by the owner).
            ("пугачевщина, Пугачевщина", "пугачёвщина, Пугачевщина"),
            // Words in capitals: common words in lower case, proper names title-cased or lower-cased.
            ("САМОЛЕТ", "САМОЛЁТ"),
            ("ВСЕ", "ВС[Е|Ё]"),
            ("ЕМЕЛЬЯН АРТЕМ", "ЕМЕЛЬЯН АРТЁМ"),
            ("ПУГАЧЕВЩИНА", "ПУГАЧЁВЩИНА"),
            ("БЕРН-ДЖОНС", "БЁРН-ДЖОНС"),
            ("ТЕМА", "Т[Е|Ё]МА"),
            // A single capital letter is not «in capitals»; mixed case is matched as a common word.
            ("Е", "Е"),
            ("СамоЛет", "СамоЛёт"),
        ];
        let book = book();
        for (input, expected) in cases {
            assert_eq!(render(&book, input, &all_ids(), &[]), *expected, "input: {input}");
        }
    }

    #[test]
    fn words_in_capitals_are_left_alone_when_the_setting_is_off() {
        let book = book();
        let without_caps: Vec<String> = all_ids().into_iter().filter(|id| id != ALL_CAPS.id).collect();
        assert_eq!(render(&book, "САМОЛЕТ АРТЕМ самолет Артем", &without_caps, &[]), "САМОЛЕТ АРТЕМ самолёт Артём");
    }

    #[test]
    fn disabled_rule_groups_are_ignored() {
        let book = book();
        let only_samolyot = vec!["samolyot".to_string()];
        assert_eq!(render(&book, "все самолеты Артем", &only_samolyot, &[]), "все самолёты Артем");
        assert_eq!(render(&book, "все самолеты Артем", &[], &[]), "все самолеты Артем");
    }

    #[test]
    fn an_ambiguous_entry_prevails_over_an_obligatory_one() {
        // A dictionary conflict: «тёмен» obligatory in one group, т[её]м[её]н ambiguous in another.
        const RULES: &[Rule] = &[
            Rule {
                id: "samolyot", title: "", description: "", kind: RuleKind::ObligatoryYo, proper_names: false,
                enabled_by_default: true, file: "obligatory.txt", contents: "тёмен\n",
            },
            Rule {
                id: "vsyo", title: "", description: "", kind: RuleKind::Ambiguous, proper_names: false,
                enabled_by_default: true, file: "ambiguous.txt", contents: "т[её]м[её]н\n",
            },
        ];
        let book = RuleBook::compile(RULES, test_data::MORPHOLOGY).unwrap();
        let ids = vec!["samolyot".to_string(), "vsyo".to_string()];
        assert_eq!(render(&book, "темен", &ids, &[]), "т[е|ё]м[е|ё]н");
        let candidates = book.find_candidates("темен", &ids, &[]);
        assert!(candidates.iter().all(|candidate| candidate.rule.id == "vsyo"));
        // With the ambiguous group disabled, the obligatory entry applies.
        assert_eq!(render(&book, "темен", &ids[..1], &[]), "тёмен");
    }

    #[test]
    fn candidates_carry_word_match_and_note() {
        let book = book();
        let text = "кик-самолет темен";
        let candidates = book.find_candidates(text, &all_ids(), &[]);
        assert_eq!(candidates.len(), 3);
        assert_eq!(&text[candidates[0].word_start..candidates[0].word_end], "самолет");
        assert_eq!(&text[candidates[1].match_start..candidates[1].match_end], "темен");
        assert_eq!(candidates[1].note, Some("темя — темён, тёмный — тёмен"));
        assert_eq!(&text[candidates[2].target_start..candidates[2].target_end], "е");
    }

    #[test]
    fn protected_spans_and_their_edges_are_never_claimed() {
        let book = book();
        let text = "все `все` самолеты";
        let code = text.find('`').unwrap()..text.rfind('`').unwrap() + 1;
        let ids = all_ids();
        assert_eq!(render(&book, text, &ids, &[]), "вс[е|ё] `вс[е|ё]` самолёты");
        assert_eq!(render(&book, text, &ids, &[code.clone()]), "вс[е|ё] `все` самолёты");
        // A range covering only part of a word protects the whole word.
        assert_eq!(render(&book, text, &ids, &[code.start + 2..code.start + 3]), "вс[е|ё] `все` самолёты");
    }

    #[test]
    fn case_helpers_keep_byte_offsets() {
        assert_eq!(lowercase_same_length("ЁЛКА-Палка ß"), "ёлка-палка ß");
        assert_eq!(title_case_same_length("бёрн-джонс"), "Бёрн-Джонс");
        assert!(is_in_capitals("ПО-САМОЛЕТНОМУ") && !is_in_capitals("Е") && !is_in_capitals("ПугачЕВ"));
        // Cyrillic letters take two bytes each: «кик» 0..6, «бокс» 7..15, «ер» 16..20.
        assert_eq!(hyphen_parts(0..20, "кик-бокс-ер x"), [0..6, 7..15, 16..20]);
    }

    #[test]
    fn yo_preserves_case() {
        assert_eq!(yo_for("е"), Some("ё"));
        assert_eq!(yo_for("Е"), Some("Ё"));
        assert_eq!(yo_for("ё"), None);
        assert_eq!(yo_for("e"), None); // Latin e
    }
}
