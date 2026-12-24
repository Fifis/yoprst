//! Rule compilation and candidate detection.
//!
//! [`RuleBook::compile_all`] is the expensive step, run once at start-up: it parses the dictionaries
//! ([`crate::dictionary`]) and compiles all their patterns into two `RegexSet`s, one for common words and one for
//! proper names. [`RuleBook::examine`] is the cheap step, run each time the user presses the process button: it
//! returns the letters е that may need ё and, with [`CHECK_YO`], the letters ё written in the text that may need е.
//! It does not modify the text; [`crate::session`] decides what to do with each candidate.
//!
//! # Strategy
//!
//! The text is cut into words: letters joined by single hyphens. With [`BROKEN_WORDS`], words separated by a hyphen
//! and spaces («перене- сённый») are joined into one word, examined without that gap, unless the second is a
//! conjunction after a hanging hyphen («двух- и трёхэтажный»); if the joined word matches no entry, its pieces are
//! also examined as ordinary words. Every word and every run of its hyphen-separated parts
//! («кик-боксер» and «боксер») is a *span*; a span is tried only if it contains е (or ё, with [`CHECK_YO`]). This
//! reproduces «whole words, the hyphen being a boundary» without `\b`, which would push `regex` off its fast automaton
//! on Cyrillic text (hundreds of times slower). Each set answers in one pass which patterns match a span; only those
//! patterns are then run individually, to locate their `yoN` groups. The individual regexes are compiled lazily, on
//! first use, since most of the several thousand entries never match a given text.
//!
//! Common words are matched against the lower-cased span, proper names against the span as written and, if it has a
//! capital, also in lower case: the derivatives of names («пугачёвщин», «королёвск») are entered so. A span in capitals
//! (at least two letters, none lower-case) is processed only if the [`ALL_CAPS`] setting is enabled; proper names are
//! then tried with a capital first letter in each part («ПУГАЧЕВ» → «Пугачев») instead of as written. All these forms
//! keep the byte offsets of the original text.
//!
//! # Claims
//!
//! Each letter gathers the *claims* of the entries that match its spans: obligatory ё, ambiguous, or obligatory е
//! (the «е» dictionaries, which claim every ё written in the words they match). With [`CHECK_YO`], a span containing ё
//! is matched with every ё read as е, as an unёfied text would show it; an entry that matches such a word but puts no
//! ё where one is written marks that ё as *misplaced*. The claims decide in [`RuleBook::examine`]: a letter claimed by
//! an ambiguous entry, or by an obligatory ё entry and an obligatory е entry alike, is ambiguous. An obligatory entry
//! may therefore give its full Zaliznyak type («беречь»: берёг), as long as the forms that coincide with other words
//! («берег») stand in an ambiguous dictionary. When the group of that dictionary is disabled, nobody is asked, but its
//! words stay *reserved*: the obligatory entries of the same sort (common words or proper names) leave them alone.
//! Likewise, a name listed in the «е» dictionary of proper names («Киев») is out of reach of the common words («киёв»),
//! and a common word listed in the other («трехнотерии») is out of reach of the obligatory ones. An entry as broad as
//! «трёх-» with any continuation has its exceptions there.
//!
//! The runs of parts of a hyphenated word are examined from the longest to the shortest, and a letter claimed by a
//! longer run is out of reach of the entries for a shorter one: «тёмно-синий» is not the doubtful word «темно», nor
//! does the «е» entry «темным-темно» contain the word «тёмным». In a run that touches a protected range nothing is
//! claimed, but an «е» entry holds its letters there too: «темным-темно́», its second part protected by the stress
//! mark, keeps the «е» of the first.

use crate::dictionary::{parse_dictionary, Entry, Morphology};
use crate::rules::{Rule, RuleKind, ALL_CAPS, BROKEN_WORDS, CHECK_YO, CONFIRM_PROPER, MORPHOLOGY, RULES};
use regex::{Regex, RegexSet, RegexSetBuilder};
use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;

/// Conjunctions after a hanging hyphen («двух- и трёхэтажный», «северо- или южноамериканский»): a hyphen and spaces
/// before them break no word.
const HANGING_HYPHEN_CONJUNCTIONS: &[&str] = &["и", "или", "либо"];

/// The note shown with a written ё that the dictionaries put elsewhere in the word.
const MISPLACED_NOTE: &str = "«ё» стоит не там, где её ставит словарь";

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

/// A letter е that may need ё, or (with [`CHECK_YO`]) a written ё that may need е. All offsets are byte offsets into
/// the original UTF-8 text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// Index of the rule group in the rule book, and the group itself.
    pub rule_index: usize,
    pub rule: &'static Rule,
    /// [`RuleKind::ObligatoryYo`] turns е into ё, [`RuleKind::ObligatoryYe`] turns ё into е, and
    /// [`RuleKind::Ambiguous`] asks the user.
    pub kind: RuleKind,
    /// The note of the entry, if any («мел — сущ., мёл — гл. мести»).
    pub note: Option<&'static str>,
    /// The longest matched span (one word or hyphenated words): shown in questions and used for «Всегда …».
    pub match_start: usize,
    pub match_end: usize,
    /// The hyphen-separated part containing the letter: the stretch highlighted in the output.
    pub word_start: usize,
    pub word_end: usize,
    /// The letter (е, Е, ё, or Ё) to be decided.
    pub target_start: usize,
    pub target_end: usize,
}

/// The result of examining a text.
#[derive(Debug)]
pub struct Findings {
    /// The candidates, sorted by position.
    pub candidates: Vec<Candidate>,
    /// Words broken by a hyphen and spaces («перене- сённый») that were joined for examination.
    pub broken_words: usize,
}

/// A word of the text, by the byte ranges of its hyphen-separated parts. A word broken by a hyphen and spaces has a
/// gap («- ») that matching skips; the part «перене- сённый» runs across it.
struct Word {
    parts: Vec<Range<usize>>,
    gaps: Vec<Range<usize>>,
}

/// One span under examination: a run of parts of a word, with the gaps that lie inside it.
struct Span {
    range: Range<usize>,
    gaps: Vec<Range<usize>>,
    /// The number of parts in the run.
    parts: usize,
    /// Whether a part of the run is protected: then nothing in it is claimed, but an «е» entry still holds its letters.
    touches_protected: bool,
}

/// The settings and lookup tables of one examination, shared by all its spans.
struct Pass<'a> {
    text: &'a str,
    /// The text lower-cased letter by letter, with the same byte offsets.
    lower: &'a str,
    is_protected: &'a [bool],
    /// Whether each rule group is enabled, by rule index.
    enabled: &'a [bool],
    all_caps: bool,
    check_yo: bool,
}

/// What an entry says about one letter, from the weakest to the strongest: the strongest claim decides which entry
/// (rule group and note) a candidate shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Claim {
    /// The entry matches the word but puts no ё at this written ё.
    Misplaced,
    /// Obligatory ё.
    Yo,
    /// Obligatory е.
    Ye,
    Ambiguous,
}

/// Everything the entries say about the letters of a text, by byte offset.
#[derive(Default)]
struct Claims {
    hits: BTreeMap<usize, Hit>,
    /// Letters of ambiguous words whose group is disabled, with the sort of the entry (true for proper names).
    reserved: HashSet<(usize, bool)>,
    /// Letters of proper names that are spelt with е.
    names_with_ye: HashSet<usize>,
    /// Letters of common words that are spelt with е.
    words_with_ye: HashSet<usize>,
    /// The number of parts in the longest run that has claimed each letter.
    longest_run: HashMap<usize, usize>,
}

impl Claims {
    /// Notes that an entry for a run of `parts` parts claims a letter. Returns false if a longer run, examined before,
    /// has claimed it; the new claim is then void.
    fn admit(&mut self, letter: usize, parts: usize) -> bool {
        *self.longest_run.entry(letter).or_insert(parts) == parts
    }
}

/// What is known about one letter while the spans are examined.
struct Hit {
    target_end: usize,
    /// The entry of the strongest claim so far.
    entry_index: usize,
    strongest: Claim,
    claimed_yo: bool,
    claimed_ye: bool,
    claimed_ambiguous: bool,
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
            // The «е» dictionaries have no ё to restore: their entries claim the ё written in the words they match.
            let needs_target = rule.kind != RuleKind::ObligatoryYe;
            let lower_case_only = !rule.proper_names;
            let parsed =
                parse_dictionary(rule.file, rule.contents, &morphology, lower_case_only, needs_target, &mut warnings);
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

    /// The candidates of [`RuleBook::examine`] alone.
    pub fn find_candidates(
        &self, text: &str, enabled_ids: &[String], protected: &[Range<usize>],
    ) -> Vec<Candidate> {
        self.examine(text, enabled_ids, protected).candidates
    }

    /// Finds the candidates of the enabled rule groups. `enabled_ids` lists the enabled rule groups and settings
    /// ([`crate::rules::SETTINGS`]). Words touching a `protected` byte range ([`crate::markup::protected_spans`]:
    /// code, addresses, other markup, and words with a stress mark) are skipped.
    pub fn examine(&self, text: &str, enabled_ids: &[String], protected: &[Range<usize>]) -> Findings {
        let is_on = |id: &str| enabled_ids.iter().any(|enabled| enabled == id);
        let mut enabled = Vec::with_capacity(self.rules.len());
        for rule in self.rules {
            enabled.push(is_on(rule.id));
        }

        let mut is_protected = vec![false; text.len()];
        for range in protected {
            for flag in &mut is_protected[range.clone()] {
                *flag = true;
            }
        }

        let lower = lowercase_same_length(text);
        let pass = Pass {
            text,
            lower: &lower,
            is_protected: &is_protected,
            enabled: &enabled,
            all_caps: is_on(ALL_CAPS.id),
            check_yo: is_on(CHECK_YO.id),
        };
        let mut claims = Claims::default();
        let mut broken_words = 0;

        // Words separated only by a hyphen and spaces form one broken word, unless the second word is a conjunction
        // after a hanging hyphen. If the joined word matches no entry, its pieces are examined as ordinary words.
        let tokens: Vec<Range<usize>> = self.word.find_iter(text).map(|token| token.range()).collect();
        let mut first = 0;
        while first < tokens.len() {
            let mut last = first;
            if is_on(BROKEN_WORDS.id) {
                while last + 1 < tokens.len()
                    && is_break(&text[tokens[last].end..tokens[last + 1].start])
                    && !HANGING_HYPHEN_CONJUNCTIONS.contains(&&lower[tokens[last + 1].clone()])
                {
                    last += 1;
                }
            }
            if last == first {
                self.examine_word(&pass, &plain_word(tokens[first].clone(), text), &mut claims);
            } else {
                broken_words += 1;
                if !self.examine_word(&pass, &broken_word(&tokens[first..=last], text), &mut claims) {
                    for token in &tokens[first..=last] {
                        self.examine_word(&pass, &plain_word(token.clone(), text), &mut claims);
                    }
                }
            }
            first = last + 1;
        }

        // The claims of each letter decide what becomes of it.
        let confirm_proper = is_on(CONFIRM_PROPER.id);
        let mut candidates = Vec::with_capacity(claims.hits.len());
        for (target_start, hit) in claims.hits {
            let compiled = &self.entries[hit.entry_index];
            let rule = &self.rules[compiled.rule_index];
            if !hit.claimed_ambiguous && claims.reserved.contains(&(target_start, rule.proper_names)) {
                continue; // an ambiguous word whose group is disabled: left as written
            }
            if !rule.proper_names && claims.names_with_ye.contains(&target_start) {
                continue; // «Киев», claimed only by the common word «киёв»
            }
            if hit.strongest == Claim::Yo && !rule.proper_names && claims.words_with_ye.contains(&target_start) {
                continue; // «трехнотерии», claimed only by the rule for the compounds with «трёх-»
            }
            let written_yo = matches!(&text[target_start..hit.target_end], "ё" | "Ё");
            let kind = if hit.claimed_ambiguous || (hit.claimed_yo && hit.claimed_ye) {
                RuleKind::Ambiguous
            } else if hit.claimed_yo {
                if written_yo {
                    continue; // ё where an obligatory entry puts it
                }
                RuleKind::ObligatoryYo
            } else if hit.claimed_ye {
                if !written_yo {
                    continue; // е where an «е» entry wants it
                }
                RuleKind::ObligatoryYe
            } else if written_yo {
                RuleKind::Ambiguous // misplaced: claimed by no entry, though the word is known
            } else {
                continue;
            };
            // With CONFIRM_PROPER, proper names are never changed without asking.
            let kind = if confirm_proper && rule.proper_names { RuleKind::Ambiguous } else { kind };
            let note = if hit.strongest == Claim::Misplaced { Some(MISPLACED_NOTE) } else { compiled.entry.note };
            candidates.push(Candidate {
                rule_index: compiled.rule_index,
                rule,
                kind,
                note,
                match_start: hit.matched.start,
                match_end: hit.matched.end,
                word_start: hit.word.start,
                word_end: hit.word.end,
                target_start,
                target_end: hit.target_end,
            });
        }
        Findings { candidates, broken_words }
    }

    /// Examines every span of a word. Returns true if an entry matched a span that crosses a gap of a broken word.
    fn examine_word(&self, pass: &Pass, word: &Word, claims: &mut Claims) -> bool {
        let mut recognised_across_gap = false;
        // Every run of consecutive parts, from the whole hyphenated word down to its single parts.
        for parts in (1..=word.parts.len()).rev() {
            for first in 0..=word.parts.len() - parts {
                let last = first + parts - 1;
                let range = word.parts[first].start..word.parts[last].end;
                // Nothing may be claimed next to a protected letter, so a single part is skipped there. A longer run is
                // still looked up, since an «е» entry holds the letters of its other parts.
                let touches_protected = pass.is_protected[range.clone()].iter().any(|&flag| flag);
                if touches_protected && parts == 1 {
                    continue;
                }
                let gaps = word.gaps.iter().filter(|gap| range.start < gap.start && gap.end <= range.end).cloned();
                let span = Span { range: range.clone(), gaps: gaps.collect(), parts, touches_protected };
                let original = span.read(pass.text);
                let lowered = span.read(pass.lower);
                let has_yo = lowered.contains('ё');
                if !(lowered.contains('е') || (pass.check_yo && has_yo)) {
                    continue;
                }
                let in_capitals = is_in_capitals(&original);
                if in_capitals && !pass.all_caps {
                    continue;
                }

                // With CHECK_YO, the entries see the word with every ё read as е; the written ё are remembered.
                let mut written_yo = Vec::new();
                let (original, lowered) = if pass.check_yo && has_yo {
                    for (offset, c) in original.char_indices() {
                        if c == 'ё' || c == 'Ё' {
                            let start = span.to_text(offset);
                            written_yo.push(start..start + c.len_utf8());
                        }
                    }
                    (ye_same_length(&original), ye_same_length(&lowered))
                } else {
                    (original, lowered)
                };

                let mut matched = self.collect_hits(pass, &self.common, &lowered, &span, word, &written_yo, claims);
                if in_capitals {
                    let title_cased = title_case_same_length(&lowered);
                    matched |= self.collect_hits(pass, &self.proper, &title_cased, &span, word, &written_yo, claims);
                } else {
                    matched |= self.collect_hits(pass, &self.proper, &original, &span, word, &written_yo, claims);
                }
                // The derivatives of names stand in the dictionaries in lower case («пугачёвщин», «королёвск»), but
                // they also begin sentences and belong to names themselves («Королёвский район»).
                if original != lowered {
                    matched |= self.collect_hits(pass, &self.proper, &lowered, &span, word, &written_yo, claims);
                }
                if matched && !span.gaps.is_empty() {
                    recognised_across_gap = true;
                }
            }
        }
        recognised_across_gap
    }

    /// Runs one set on `haystack` (the span's text in some form with the same byte offsets) and records the claims
    /// of the matching, enabled entries. `written_yo` holds the letters ё of the span when they are being checked
    /// (empty otherwise). Returns true if any entry matched that is enabled or reserves its letters.
    #[allow(clippy::too_many_arguments)]
    fn collect_hits(
        &self, pass: &Pass, entry_set: &EntrySet, haystack: &str, span: &Span, word: &Word,
        written_yo: &[Range<usize>], claims: &mut Claims,
    ) -> bool {
        let mut matched_any = false;
        for position in entry_set.set.matches(haystack).iter() {
            let entry_index = entry_set.entry_indices[position];
            let compiled = &self.entries[entry_index];
            let rule = &self.rules[compiled.rule_index];
            let kind = rule.kind;
            let is_enabled = pass.enabled[compiled.rule_index];
            // The «е» dictionaries hold the letters е of their words, whether or not their group is enabled: a name
            // spelt with е is not the common word that looks like it, nor «трехнотерии» a compound with «трёх-», nor
            // «хай-тек» the sum of its parts.
            if kind == RuleKind::ObligatoryYe {
                for (offset, _) in haystack.match_indices(['е', 'Е']) {
                    let letter = span.to_text(offset);
                    if claims.admit(letter, span.parts) {
                        if rule.proper_names {
                            claims.names_with_ye.insert(letter);
                        } else {
                            claims.words_with_ye.insert(letter);
                        }
                    }
                }
            }
            // Nothing else is claimed where a part of the word is protected.
            if span.touches_protected {
                continue;
            }
            if !is_enabled && kind != RuleKind::Ambiguous {
                continue;
            }
            // Otherwise the «е» dictionaries speak only about letters already written as ё, when these are checked.
            if kind == RuleKind::ObligatoryYe && written_yo.is_empty() {
                continue;
            }
            let regex = compiled.regex.get_or_init(|| Regex::new(&compiled.entry.pattern).ok());
            let Some(captures) = regex.as_ref().and_then(|regex| regex.captures(haystack)) else { continue };
            matched_any = true;

            // A disabled ambiguous entry asks nothing, but it keeps its letters from the obligatory entries.
            if !is_enabled {
                for number in 1..=compiled.entry.targets {
                    let Some(letter) = captures.name(&format!("yo{number}")) else { continue };
                    let letter = span.to_text(letter.start());
                    if claims.admit(letter, span.parts) {
                        claims.reserved.insert((letter, rule.proper_names));
                    }
                }
                continue;
            }

            if kind == RuleKind::ObligatoryYe {
                for letter in written_yo {
                    if claims.admit(letter.start, span.parts) {
                        let part = part_of(word, letter);
                        record_hit(&mut claims.hits, letter.clone(), Claim::Ye, entry_index, span.range.clone(), part);
                    }
                }
                continue;
            }

            let claim = if kind == RuleKind::Ambiguous { Claim::Ambiguous } else { Claim::Yo };
            let mut claimed = Vec::new();
            for number in 1..=compiled.entry.targets {
                let Some(letter) = captures.name(&format!("yo{number}")) else { continue };
                let start = span.to_text(letter.start());
                let target = start..start + letter.len();
                // е is restored; a written ё is examined only when the ё are being checked, otherwise left alone.
                let written = &pass.text[target.clone()];
                let is_ye = written == "е" || written == "Е";
                let is_checked_yo = !written_yo.is_empty() && (written == "ё" || written == "Ё");
                if !is_ye && !is_checked_yo {
                    continue;
                }
                claimed.push(target.start);
                if claims.admit(target.start, span.parts) {
                    let part = part_of(word, &target);
                    record_hit(&mut claims.hits, target, claim, entry_index, span.range.clone(), part);
                }
            }
            // A written ё that this entry does not put there is misplaced, unless another entry claims it.
            for letter in written_yo {
                if !claimed.contains(&letter.start) {
                    let (hits, part) = (&mut claims.hits, part_of(word, letter));
                    record_hit(hits, letter.clone(), Claim::Misplaced, entry_index, span.range.clone(), part);
                }
            }
        }
        matched_any
    }
}

impl Span {
    /// The text of the span in `source` (the original text or a transform of it with the same byte offsets), without
    /// the gaps of a broken word.
    fn read(&self, source: &str) -> String {
        let mut output = String::with_capacity(self.range.len());
        let mut position = self.range.start;
        for gap in &self.gaps {
            output.push_str(&source[position..gap.start]);
            position = gap.end;
        }
        output.push_str(&source[position..self.range.end]);
        output
    }

    /// The offset in the original text of a byte offset in the span's text: each gap before it is added back.
    fn to_text(&self, offset: usize) -> usize {
        let mut position = self.range.start + offset;
        for gap in &self.gaps {
            if gap.start <= position {
                position += gap.len();
            }
        }
        position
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

/// Largest compiled size of each set. The default (10 MiB) refuses the common words since F030: their patterns, some
/// 7,700 since F035, need 18.5 MiB. This is a ceiling, not an allocation.
const SET_SIZE_BYTES: usize = 32 << 20;

/// Cache of the lazy automaton of each set. When it is too small (the default is 2 MiB), it fills, is cleared, and
/// fills again, and matching becomes some ten to a hundred times slower. For the patterns of F035, 12 MiB is far too
/// little and 16 MiB already suffices (measured natively). The cache grows only as far as a text needs.
const SET_CACHE_BYTES: usize = 32 << 20;

fn new_set(patterns: Vec<String>) -> Result<RegexSet, regex::Error> {
    RegexSetBuilder::new(patterns).size_limit(SET_SIZE_BYTES).dfa_size_limit(SET_CACHE_BYTES).build()
}

/// Records one claim on a letter. The strongest claim chooses the entry shown; the longest matched span is kept.
fn record_hit(
    hits: &mut BTreeMap<usize, Hit>, target: Range<usize>, claim: Claim, entry_index: usize, matched: Range<usize>,
    word: Range<usize>,
) {
    let hit = hits.entry(target.start).or_insert(Hit {
        target_end: target.end,
        entry_index,
        strongest: claim,
        claimed_yo: false,
        claimed_ye: false,
        claimed_ambiguous: false,
        matched: matched.clone(),
        word,
    });
    match claim {
        Claim::Misplaced => {}
        Claim::Yo => hit.claimed_yo = true,
        Claim::Ye => hit.claimed_ye = true,
        Claim::Ambiguous => hit.claimed_ambiguous = true,
    }
    if claim > hit.strongest {
        hit.strongest = claim;
        hit.entry_index = entry_index;
    }
    if matched.len() > hit.matched.len() {
        hit.matched = matched;
    }
}

/// True for the stretch between two words that marks a broken word: an ASCII hyphen followed by one or more ordinary
/// spaces, and nothing else (no line break, no dash).
fn is_break(between: &str) -> bool {
    match between.strip_prefix('-') {
        Some(spaces) => !spaces.is_empty() && spaces.chars().all(|c| c == ' '),
        None => false,
    }
}

/// A word as the word pattern finds it.
fn plain_word(token: Range<usize>, text: &str) -> Word {
    Word { parts: hyphen_parts(token, text), gaps: Vec::new() }
}

/// Words separated by breaks, joined into one: the last part of each word and the first part of the next become a
/// single part running across the gap.
fn broken_word(tokens: &[Range<usize>], text: &str) -> Word {
    let mut parts: Vec<Range<usize>> = Vec::new();
    let mut gaps = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        let mut token_parts = hyphen_parts(token.clone(), text);
        if index > 0 {
            let previous = parts.pop().expect("a word has at least one part");
            gaps.push(tokens[index - 1].end..token.start);
            token_parts[0] = previous.start..token_parts[0].end;
        }
        parts.extend(token_parts);
    }
    Word { parts, gaps }
}

/// The hyphen-separated part of `word` that contains `letter`: the stretch highlighted in the output.
fn part_of(word: &Word, letter: &Range<usize>) -> Range<usize> {
    for part in &word.parts {
        if part.contains(&letter.start) {
            return part.clone();
        }
    }
    letter.clone()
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

/// Reads every ё as е, keeping byte offsets (both letters take two bytes in UTF-8).
fn ye_same_length(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for c in text.chars() {
        output.push(match c {
            'ё' => 'е',
            'Ё' => 'Е',
            other => other,
        });
    }
    output
}

/// ё of the same case as the given letter е, Е, ё, or Ё; any other text is returned unchanged.
pub fn with_yo(letter: &str) -> &str {
    match letter {
        "е" | "ё" => "ё",
        "Е" | "Ё" => "Ё",
        other => other,
    }
}

/// е of the same case as the given letter е, Е, ё, or Ё; any other text is returned unchanged.
pub fn with_ye(letter: &str) -> &str {
    match letter {
        "е" | "ё" => "е",
        "Е" | "Ё" => "Е",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::test_data;

    fn book() -> RuleBook {
        RuleBook::compile(test_data::RULES, test_data::MORPHOLOGY).expect("test rules must compile")
    }

    /// All test rule groups and the settings that are on by default (all but CONFIRM_PROPER).
    fn all_ids() -> Vec<String> {
        let mut ids: Vec<String> = test_data::RULES.iter().map(|rule| rule.id.to_string()).collect();
        for setting in [ALL_CAPS, CHECK_YO, BROKEN_WORDS] {
            ids.push(setting.id.to_string());
        }
        ids
    }

    fn without(ids: Vec<String>, setting: &str) -> Vec<String> {
        ids.into_iter().filter(|id| id != setting).collect()
    }

    /// The text with obligatory replacements made and ambiguous letters shown as «[е|ё]».
    fn render(book: &RuleBook, text: &str, enabled: &[String], protected: &[Range<usize>]) -> String {
        let candidates = book.find_candidates(text, enabled, protected);
        let mut output = String::new();
        let mut position = 0;
        for candidate in candidates {
            output.push_str(&text[position..candidate.target_start]);
            let letter = &text[candidate.target_start..candidate.target_end];
            let upper = letter == "Е" || letter == "Ё";
            output.push_str(match (candidate.kind, upper) {
                (RuleKind::ObligatoryYo, _) => with_yo(letter),
                (RuleKind::ObligatoryYe, _) => with_ye(letter),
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
        assert_eq!(book.entry_count(), 11);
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
            // A lower-case entry in a proper-name dictionary also matches a capitalised word; not the other way round.
            ("пугачевщина, Пугачевщина", "пугачёвщина, Пугачёвщина"),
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
        let without_caps = without(all_ids(), ALL_CAPS.id);
        assert_eq!(render(&book, "САМОЛЕТ АРТЕМ самолет Артем", &without_caps, &[]), "САМОЛЕТ АРТЕМ самолёт Артём");
    }

    #[test]
    fn letters_already_written_as_yo_are_checked() {
        // (input, expected with CHECK_YO, expected without it)
        let cases: &[(&str, &str, &str)] = &[
            // Where an obligatory entry puts it, ё stays; in a word of an «е» dictionary it becomes е.
            ("самолёт, Артёмович", "самолёт, Артёмович", "самолёт, Артёмович"),
            ("афёра, Опёкой", "афера, Опекой", "афёра, Опёкой"),
            // Where an ambiguous entry puts it, ё is asked about, like е; both letters of тёмён separately.
            ("всё, Всё", "вс[е|ё], Вс[е|ё]", "всё, Всё"),
            ("тёмён", "т[е|ё]м[е|ё]н", "тёмён"),
            // A misplaced ё in a known word is asked about; the missing one is restored.
            ("вёртолет", "в[е|ё]ртолёт", "вёртолет"),
            // A word that the dictionaries do not know keeps its ё, and a word without ё is unaffected.
            ("ёжик, самолет", "ёжик, самолёт", "ёжик, самолёт"),
            ("ВСЁ", "ВС[Е|Ё]", "ВСЁ"),
        ];
        let book = book();
        for (input, with_check, without_check) in cases {
            assert_eq!(render(&book, input, &all_ids(), &[]), *with_check, "input: {input}");
            assert_eq!(render(&book, input, &without(all_ids(), CHECK_YO.id), &[]), *without_check, "{input}");
        }
        let candidates = book.find_candidates("вёртолет", &all_ids(), &[]);
        assert_eq!(candidates[0].note, Some(MISPLACED_NOTE));
    }

    #[test]
    fn words_broken_by_a_hyphen_and_spaces_are_joined() {
        // (input, expected with BROKEN_WORDS, expected without it, broken words recognised)
        let cases: &[(&str, &str, &str, usize)] = &[
            ("само- лет", "само- лёт", "само- лет", 1),
            ("Верто-  летами и само- лёт", "Верто-  лётами и само- лёт", "Верто-  летами и само- лёт", 2),
            ("Ар- тем Ар- темович", "Ар- тём Ар- тёмович", "Ар- тем Ар- темович", 2),
            // Not a broken word: the pieces are examined as they are («все» is ambiguous).
            ("все- и самолеты", "вс[е|ё]- и самолёты", "вс[е|ё]- и самолёты", 0),
            // Only a hyphen and spaces join: neither a line break nor a dash.
            ("само-\nлет, само – лет", "само-\nлет, само – лет", "само-\nлет, само – лет", 0),
        ];
        let book = book();
        for (input, joined, apart, count) in cases {
            assert_eq!(render(&book, input, &all_ids(), &[]), *joined, "input: {input}");
            assert_eq!(render(&book, input, &without(all_ids(), BROKEN_WORDS.id), &[]), *apart, "{input}");
            assert_eq!(book.examine(input, &all_ids(), &[]).broken_words, *count, "input: {input}");
        }
        // The highlighted word and the matched word run across the gap.
        let text = "на само- лете";
        let candidate = &book.find_candidates(text, &all_ids(), &[])[0];
        assert_eq!(&text[candidate.word_start..candidate.word_end], "само- лете");
        assert_eq!(&text[candidate.match_start..candidate.match_end], "само- лете");
    }

    #[test]
    fn proper_names_can_always_be_asked_about() {
        let book = book();
        let mut ids = all_ids();
        ids.push(CONFIRM_PROPER.id.to_string());
        assert_eq!(render(&book, "Артем на самолете", &ids, &[]), "Арт[е|ё]м на самолёте");
        // A proper name already written correctly is not asked about.
        assert_eq!(render(&book, "Артём", &ids, &[]), "Артём");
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
                enabled_by_default: true, file: "obligatory.txt", contents: "тёмен\nтёплых\n",
            },
            Rule {
                id: "vsyo", title: "", description: "", kind: RuleKind::Ambiguous, proper_names: false,
                enabled_by_default: true, file: "ambiguous.txt", contents: "т[её]м[её]н\n",
            },
            Rule {
                id: "names", title: "", description: "", kind: RuleKind::ObligatoryYo, proper_names: true,
                enabled_by_default: true, file: "names.txt", contents: "Лёв\tn_d1_p_1a\n",
            },
            Rule {
                id: "names-ambiguous", title: "", description: "", kind: RuleKind::Ambiguous, proper_names: true,
                enabled_by_default: true, file: "names-ambiguous.txt", contents: "Л[её]в\nТ[её]плых\n",
            },
        ];
        let book = RuleBook::compile(RULES, test_data::MORPHOLOGY).unwrap();
        let ids: Vec<String> = RULES.iter().map(|rule| rule.id.to_string()).collect();
        assert_eq!(render(&book, "темен", &ids, &[]), "т[е|ё]м[е|ё]н");
        let candidates = book.find_candidates("темен", &ids, &[]);
        assert!(candidates.iter().all(|candidate| candidate.rule.id == "vsyo"));
        assert_eq!(render(&book, "Лев и Лева", &ids, &[]), "Л[е|ё]в и Лёва");
        // A disabled ambiguous group asks nothing, but its words stay out of reach of the obligatory entries.
        let obligatory = vec!["samolyot".to_string(), "names".to_string()];
        assert_eq!(render(&book, "темен", &obligatory, &[]), "темен");
        assert_eq!(render(&book, "Лев и Лева", &obligatory, &[]), "Лев и Лёва");
        // It speaks only for its own sort: the surname «Теплых» does not hold back the common word.
        assert_eq!(render(&book, "Теплых дней", &ids, &[]), "Т[е|ё]плых дней");
        assert_eq!(render(&book, "Теплых дней", &obligatory, &[]), "Тёплых дней");
    }

    #[test]
    fn a_hyphenated_word_prevails_over_its_parts() {
        const RULES: &[Rule] = &[
            Rule {
                id: "obligatory", title: "", description: "", kind: RuleKind::ObligatoryYo, proper_names: false,
                enabled_by_default: true, file: "obligatory.txt",
                contents: "тёмно-[а-яё]+ый\nтёмным\nтёк\nзелён\tadj\n",
            },
            Rule {
                id: "ambiguous", title: "", description: "", kind: RuleKind::Ambiguous, proper_names: false,
                enabled_by_default: true, file: "ambiguous.txt", contents: "т[её]мно\nж[её]лтый-ж[её]лтый\n",
            },
            Rule {
                id: "ye", title: "", description: "", kind: RuleKind::ObligatoryYe, proper_names: false,
                enabled_by_default: true, file: "ye.txt", contents: "темным-темно\nхай-тек\n",
            },
        ];
        let morphology = "type\tregex\nadj\tый\n";
        let book = RuleBook::compile(RULES, morphology).unwrap();
        // (enabled groups, input, expected rendering)
        let cases: &[(&[&str], &str, &str)] = &[
            // The whole word is certain, its first part alone is not; the other part keeps its own entry.
            (&["obligatory", "ambiguous", "ye"], "темно-зеленый, темно", "тёмно-зелёный, т[е|ё]мно"),
            (&["obligatory", "ye"], "темно-зеленый, темно", "тёмно-зелёный, темно"),
            // «е» entries hold their letters even when their group is disabled.
            (&["obligatory", "ambiguous", "ye"], "темным-темно, темным", "темным-темно, тёмным"),
            (&["obligatory", "ambiguous", "ye"], "хай-тек, тек", "хай-тек, тёк"),
            (&["obligatory", "ambiguous"], "темным-темно, хай-тек", "темным-темно, хай-тек"),
            // A part examined alone does not outweigh the rest of the word.
            (&["obligatory", "ambiguous", "ye"], "желтый-желтый темным", "ж[е|ё]лтый-ж[е|ё]лтый тёмным"),
        ];
        for (enabled, input, expected) in cases {
            let ids: Vec<String> = enabled.iter().map(|id| id.to_string()).collect();
            assert_eq!(render(&book, input, &ids, &[]), *expected, "input: {input}, enabled: {enabled:?}");
        }
        // An «е» entry holds its word even if a part of it is protected (here, from byte 13 on); without such an entry
        // the other part is restored as usual.
        let ids: Vec<String> = ["obligatory", "ambiguous", "ye"].map(String::from).to_vec();
        assert_eq!(render(&book, "темным-темно", &ids, &[13..23]), "темным-темно");
        assert_eq!(render(&book, "темным-тек", &ids, &[13..19]), "тёмным-тек");
        // A written ё outside the first part belongs to the entry for its own part and is not misplaced.
        let checked: Vec<String> = ["obligatory", "ambiguous", "ye", "check-yo"].map(String::from).to_vec();
        assert_eq!(render(&book, "тёмно-зелёный, тёмным-темно", &checked, &[]), "тёмно-зелёный, темным-темно");
    }

    #[test]
    fn a_name_spelt_with_ye_is_not_the_common_word_that_looks_like_it() {
        const RULES: &[Rule] = &[
            Rule {
                id: "common", title: "", description: "", kind: RuleKind::ObligatoryYo, proper_names: false,
                enabled_by_default: true, file: "common.txt", contents: "киёв\n",
            },
            Rule {
                id: "names", title: "", description: "", kind: RuleKind::ObligatoryYo, proper_names: true,
                enabled_by_default: true, file: "names.txt", contents: "Алён\tn_d1_p_1a\n",
            },
            Rule {
                id: "names-ye", title: "", description: "", kind: RuleKind::ObligatoryYe, proper_names: true,
                enabled_by_default: true, file: "names-ye.txt", contents: "Киев\nАлен\tn_d2_m_1a\n",
            },
        ];
        let book = RuleBook::compile(RULES, test_data::MORPHOLOGY).unwrap();
        let ids = |list: &[&str]| -> Vec<String> { list.iter().map(|id| id.to_string()).collect() };
        // (enabled groups and settings, input, expected rendering)
        let cases: &[(&[&str], &str, &str)] = &[
            (&["common", "names", "names-ye", "all-caps"], "Киев, КИЕВ, набор киев", "Киев, КИЕВ, набор киёв"),
            // Also when the group is disabled.
            (&["common"], "Киев, набор киев", "Киев, набор киёв"),
            // Other names are not held back: «Алена» is «Алёна» rather than a case form of «Ален».
            (&["common", "names", "names-ye"], "Алена", "Алёна"),
        ];
        for (enabled, input, expected) in cases {
            assert_eq!(render(&book, input, &ids(enabled), &[]), *expected, "input: {input}");
        }
    }

    #[test]
    fn a_common_word_spelt_with_ye_is_an_exception_to_a_broad_entry() {
        const RULES: &[Rule] = &[
            Rule {
                id: "common", title: "", description: "", kind: RuleKind::ObligatoryYo, proper_names: false,
                enabled_by_default: true, file: "common.txt", contents: "трёх[а-яё]+\n",
            },
            Rule {
                id: "ye", title: "", description: "", kind: RuleKind::ObligatoryYe, proper_names: false,
                enabled_by_default: true, file: "ye.txt", contents: "трехнотерии\nтрехвостка\n",
            },
            Rule {
                id: "doubtful", title: "", description: "", kind: RuleKind::Ambiguous, proper_names: false,
                enabled_by_default: true, file: "doubtful.txt", contents: "тр[её]хвостка\n",
            },
        ];
        let book = RuleBook::compile(RULES, test_data::MORPHOLOGY).unwrap();
        let ids = |list: &[&str]| -> Vec<String> { list.iter().map(|id| id.to_string()).collect() };
        // (enabled groups and settings, input, expected rendering)
        let cases: &[(&[&str], &str, &str)] = &[
            (&["common", "ye"], "трехнотерии, Трехнотерии, трехротый", "трехнотерии, Трехнотерии, трёхротый"),
            // Also when the group is disabled.
            (&["common"], "трехнотерии, трехротый", "трехнотерии, трёхротый"),
            // An ambiguous entry still asks about its word.
            (&["common", "ye", "doubtful"], "трехвостка", "тр[е|ё]хвостка"),
            // A written ё is claimed by both entries, so it is asked about.
            (&["common", "ye", "check-yo"], "трёхнотерии, трёхротый", "тр[е|ё]хнотерии, трёхротый"),
        ];
        for (enabled, input, expected) in cases {
            assert_eq!(render(&book, input, &ids(enabled), &[]), *expected, "input: {input}");
        }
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
    fn letters_keep_their_case() {
        assert_eq!([with_yo("е"), with_yo("Е"), with_yo("ё"), with_yo("e")], ["ё", "Ё", "ё", "e"]); // Latin e last
        assert_eq!([with_ye("ё"), with_ye("Ё"), with_ye("е")], ["е", "Е", "е"]);
        assert_eq!(ye_same_length("Ёлка всё"), "Елка все");
        assert!(is_break("- ") && is_break("-   ") && !is_break("-") && !is_break("-\n") && !is_break(" - "));
    }
}
