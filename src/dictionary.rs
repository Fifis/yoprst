//! Dictionary parsing and morphological gluing.
//!
//! Turns the lines of a stem dictionary (`dictionary/dict-*.txt`) and the endings of `dictionary/morphology.tsv`
//! into regular-expression patterns, as `dictionary/Ё-техзадание.md` prescribes:
//!
//! 1. the declension code after the stem is replaced by the ending regex of that code, by plain concatenation; if
//!    the table also has the code with «не+» before it, the stem may begin with «не» and then takes those endings;
//! 2. every ё outside square brackets — in the stem or in the ending — becomes a numbered named group
//!    `(?P<yo1>[её])`, `(?P<yo2>[её])`, …; so does a manual class `[её]` (written in the `*-yo-ye` dictionaries);
//! 3. every other group becomes non-capturing: `(…)` → `(?:…)`;
//! 4. the whole is anchored to a complete word: `^(?:…)$` (the engine cuts the text into words itself).
//!
//! The position of a `yoN` group tells the engine which е to change. Because the group accepts both letters, a word
//! already spelt with ё matches too and is left as it is, so repeated processing changes nothing.
//!
//! This module only builds pattern strings and reports malformed lines as warnings; [`crate::engine`] compiles and
//! applies them. Entry point: [`parse_dictionary`], with a [`Morphology`] from [`Morphology::parse`].

use std::collections::HashMap;

/// Ending regexes by declension code, read from `morphology.tsv`.
pub struct Morphology {
    endings: HashMap<&'static str, &'static str>,
}

/// One usable dictionary line, glued and converted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Line number in the dictionary file, for messages.
    pub line: usize,
    /// Stem and code as written, without the note and the trailing comment.
    pub source: &'static str,
    /// Optional explanation from the third column, shown to the user for ambiguous words.
    pub note: Option<&'static str>,
    /// The anchored pattern `^(?:…)$` with `yo1…yoN` groups.
    pub pattern: String,
    /// Number of `yoN` groups in the pattern (at least one).
    pub targets: usize,
}

impl Morphology {
    /// Reads the TSV table (code, ending regex, note, examples, number of forms), of which only the first two columns are
    /// used. The header line, comment lines beginning with «#», and blank lines are skipped. Endings that do not compile
    /// are dropped with a warning.
    pub fn parse(text: &'static str, warnings: &mut Vec<String>) -> Morphology {
        let mut endings = HashMap::new();
        for (index, raw) in text.lines().enumerate() {
            let line = index + 1;
            if raw.trim().is_empty() || raw.starts_with('#') || raw.starts_with("type\t") {
                continue;
            }
            let fields: Vec<&str> = raw.split('\t').collect();
            let code = fields[0].trim();
            let ending = fields.get(1).copied().unwrap_or("").trim();
            if let Err(error) = regex::Regex::new(ending) {
                warnings.push(format!("morphology.tsv:{line}: окончание кода {code} не компилируется: {error}"));
                continue;
            }
            if endings.insert(code, ending).is_some() {
                warnings.push(format!("morphology.tsv:{line}: код {code} повторяется; используется последний"));
            }
        }
        Morphology { endings }
    }

    /// The ending regex of a code; an empty string for codes such as `adv` or `v_irr`.
    pub fn ending(&self, code: &str) -> Option<&'static str> {
        self.endings.get(code).copied()
    }
}

/// Parses one stem dictionary. `file` is used in warnings only. When `lower_case_only` is set (dictionaries of
/// common words, which the engine matches against lower-cased words), an upper-case letter in a stem is reported,
/// since such a stem could never match. When `needs_target` is set (the ё dictionaries), a line with neither ё nor
/// [её] is reported; the «е» dictionaries (афера, опека) consist of such lines and do not set it.
pub fn parse_dictionary(
    file: &str, text: &'static str, morphology: &Morphology, lower_case_only: bool, needs_target: bool,
    warnings: &mut Vec<String>,
) -> Vec<Entry> {
    let mut entries = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let line = index + 1;
        let Some((stem, code, note, source)) = split_line(raw) else { continue };

        // A space outside a character class is almost always a tab typed as spaces.
        if has_space_outside_class(stem) {
            warnings.push(format!("{file}:{line}: пробел в основе (вместо табулятора?): «{stem}»"));
            continue;
        }
        if lower_case_only && stem.chars().any(|c| c.is_uppercase()) {
            warnings.push(format!("{file}:{line}: заглавная буква в словаре нарицательных слов: «{stem}»"));
            continue;
        }

        // An absent or empty code means that the stem is a whole word.
        let ending = match code {
            None => "",
            Some(code) => match morphology.ending(code) {
                Some(ending) => ending,
                None => {
                    warnings.push(format!("{file}:{line}: неизвестный код «{code}» («{stem}»)"));
                    continue;
                }
            },
        };

        // A participle also takes «не-», but in its full forms alone («непрощённый», «не прощён»), so the table lists
        // their endings separately, under the code of the participle with «не+» before it.
        let ending = match code.and_then(|code| morphology.ending(&format!("не+{code}"))) {
            Some(full_ending) => format!("{ending}|не{stem}{full_ending}"),
            None => ending.to_string(),
        };

        let (pattern, targets) = build_pattern(stem, &ending);
        if targets == 0 && needs_target {
            warnings.push(format!("{file}:{line}: ни «ё», ни «[её]» — нечего восстанавливать: «{source}»"));
            continue;
        }
        entries.push(Entry { line, source, note, pattern, targets });
    }
    entries
}

/// Splits a line into stem, optional code, optional note, and the source (stem and code as written).
/// Returns `None` for blank lines and comment lines (any line beginning with «#», including «##»).
fn split_line(raw: &'static str) -> Option<(&'static str, Option<&'static str>, Option<&'static str>, &'static str)> {
    if raw.trim().is_empty() || raw.starts_with('#') {
        return None;
    }
    // A trailing comment begins with a space or a tab followed by «#».
    let mut content = raw;
    for marker in [" #", "\t#"] {
        if let Some(position) = content.find(marker) {
            content = &content[..position];
        }
    }
    let content = content.trim_end();
    let mut fields = content.split('\t');
    let stem = fields.next().unwrap_or("").trim();
    let code = fields.next().map(str::trim).filter(|code| !code.is_empty());
    let note = fields.next().map(str::trim).filter(|note| !note.is_empty());
    // The source is the content up to the note, for messages.
    let source = match content.match_indices('\t').nth(1) {
        Some((position, _)) => content[..position].trim_end(),
        None => content,
    };
    if stem.is_empty() {
        return None;
    }
    Some((stem, code, note, source))
}

/// Glues stem and ending and converts the result as described in the module documentation.
/// Returns the anchored pattern and the number of `yoN` groups.
pub fn build_pattern(stem: &str, ending: &str) -> (String, usize) {
    let chars: Vec<char> = stem.chars().chain(ending.chars()).collect();
    let mut pattern = String::from("^(?:");
    let mut targets = 0;
    let mut index = 0;

    while index < chars.len() {
        let c = chars[index];

        // An escaped character is copied with its backslash and never interpreted.
        if c == '\\' && index + 1 < chars.len() {
            pattern.push(c);
            pattern.push(chars[index + 1]);
            index += 2;
            continue;
        }

        // A character class is copied whole, except a class of exactly е and ё, which is an ambiguous slot.
        if c == '[' {
            let mut end = index + 1;
            while end < chars.len() && chars[end] != ']' {
                end += 1;
            }
            let last = end.min(chars.len() - 1);
            let class: String = chars[index..=last].iter().collect();
            match class.as_str() {
                "[её]" | "[ёе]" => {
                    targets += 1;
                    pattern.push_str(&format!("(?P<yo{targets}>[её])"));
                }
                "[ЕЁ]" | "[ЁЕ]" => {
                    targets += 1;
                    pattern.push_str(&format!("(?P<yo{targets}>[ЕЁ])"));
                }
                _ => pattern.push_str(&class),
            }
            index = last + 1;
            continue;
        }

        match c {
            '(' if chars.get(index + 1) != Some(&'?') => pattern.push_str("(?:"),
            'ё' => {
                targets += 1;
                pattern.push_str(&format!("(?P<yo{targets}>[её])"));
            }
            'Ё' => {
                targets += 1;
                pattern.push_str(&format!("(?P<yo{targets}>[ЕЁ])"));
            }
            _ => pattern.push(c),
        }
        index += 1;
    }

    pattern.push_str(")$");
    (pattern, targets)
}

/// True if the stem contains a space that is not inside square brackets (`сам[- ]сём` is legitimate).
fn has_space_outside_class(stem: &str) -> bool {
    let mut inside_class = false;
    for c in stem.chars() {
        match c {
            '[' => inside_class = true,
            ']' => inside_class = false,
            ' ' if !inside_class => return true,
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const MORPHOLOGY: &str = "type\tregex\tnote\texample\n\
        # a comment line\n\
        adj_1a\t((ы([йех]|ми?)|о(го|му?|[еюй])|ая|ую)|[аоы])?\tприл. тип 1а\tувёртливый\n\
        v_8b/b, ё_g\t(е(чь|г(ут?|л[аои]|и(те)?)|жё(м(те)?|те?|шь))|ёг(ши)?)(с[ья])?\tгл.\tберечь\n\
        broken\t(а\tнезакрытая скобка\t—\n\
        v_irr\t\tгл. нерег.\tреветь\n\
        p_p_b\tён(ный)?\tприч.\tпрощённый\n\
        не+p_p_b\tённый\tприч. с «не-»\tнепрощённый\n";

    #[test]
    fn patterns_are_glued_numbered_and_anchored() {
        // (stem, ending, expected pattern, expected number of targets)
        let cases: &[(&str, &str, &str, usize)] = &[
            ("(пере|у)вёртлив", "([аоы])?", "^(?:(?:пере|у)в(?P<yo1>[её])ртлив(?:[аоы])?)$", 1),
            // ё only in the ending; two alternatives give two numbered groups.
            ("бер", "(жё(шь)|ёг)", "^(?:бер(?:ж(?P<yo1>[её])(?:шь)|(?P<yo2>[её])г))$", 2),
            // Manual ambiguous slots, in either order; other classes stay as they are.
            ("т[её]м[ёе]н", "", "^(?:т(?P<yo1>[её])м(?P<yo2>[её])н)$", 2),
            ("лё[хш]ин", "", "^(?:л(?P<yo1>[её])[хш]ин)$", 1),
            // Capital Ё in a proper name keeps its case class.
            ("Ёлкин", "", "^(?:(?P<yo1>[ЕЁ])лкин)$", 1),
            // Existing non-capturing groups and escapes are left alone; no ё means no target.
            ("(?:а|б)\\(", "", "^(?:(?:а|б)\\()$", 0),
        ];
        for (stem, ending, expected, targets) in cases {
            assert_eq!(build_pattern(stem, ending), (expected.to_string(), *targets), "stem {stem}");
        }
    }

    #[test]
    fn morphology_skips_header_comments_and_broken_endings() {
        let mut warnings = Vec::new();
        let morphology = Morphology::parse(MORPHOLOGY, &mut warnings);
        assert!(morphology.ending("adj_1a").is_some());
        assert_eq!(morphology.ending("v_irr"), Some(""));
        assert_eq!(morphology.ending("broken"), None);
        assert_eq!(morphology.ending("type"), None);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].starts_with("morphology.tsv:5:"));
    }

    #[test]
    fn dictionary_lines_are_parsed_and_malformed_ones_reported() {
        const DICTIONARY: &str = "# comment\n\
            ## also a comment, not a header\n\
            \n\
            (пере|у)вёртлив\tadj_1a\n\
            (по|при|с|у)бер\tv_8b/b, ё_g  # trailing comment\n\
            м[её]л\tv_irr\tмел — сущ., мёл — гл.\n\
            вёртче\n\
            шлепок\n\
            выдерн\tv_xx\n\
            см[её]танн  adj_1a\n\
            сам[- ]шёст\n";
        let mut warnings = Vec::new();
        let morphology = Morphology::parse(MORPHOLOGY, &mut Vec::new());
        let entries = parse_dictionary("test.txt", DICTIONARY, &morphology, true, true, &mut warnings);

        let summary: Vec<(usize, &str, Option<&str>, usize)> =
            entries.iter().map(|entry| (entry.line, entry.source, entry.note, entry.targets)).collect();
        assert_eq!(summary, [
            (4, "(пере|у)вёртлив\tadj_1a", None, 1),
            (5, "(по|при|с|у)бер\tv_8b/b, ё_g", None, 2),
            (6, "м[её]л\tv_irr", Some("мел — сущ., мёл — гл."), 1),
            (7, "вёртче", None, 1),
            (11, "сам[- ]шёст", None, 1),
        ]);
        // No target, unknown code, and spaces instead of a tab.
        let lines: Vec<&str> = warnings.iter().map(|w| w.split(' ').next().unwrap()).collect();
        assert_eq!(lines, ["test.txt:8:", "test.txt:9:", "test.txt:10:"], "{warnings:?}");
    }

    #[test]
    fn participles_take_ne_in_their_full_forms_only() {
        let morphology = Morphology::parse(MORPHOLOGY, &mut Vec::new());
        const DICTIONARY: &str = "(по|у)мощ\tp_p_b\nёрнич\tadj_1a\n";
        let entries = parse_dictionary("test.txt", DICTIONARY, &morphology, true, true, &mut Vec::new());
        // «помощён», «помощённый», «непомощённый», but not «непомощён»; every ё keeps a number of its own.
        assert_eq!(entries[0].pattern, "^(?:(?:по|у)мощ(?P<yo1>[её])н(?:ный)?|не(?:по|у)мощ(?P<yo2>[её])нный)$");
        assert_eq!(entries[0].targets, 2);
        // A code without a «не+» row is unaffected.
        assert!(!entries[1].pattern.contains("не"));
    }

    #[test]
    fn upper_case_is_reported_only_in_common_dictionaries() {
        let morphology = Morphology::parse(MORPHOLOGY, &mut Vec::new());
        let mut warnings = Vec::new();
        assert!(parse_dictionary("common", "Артём\n", &morphology, true, true, &mut warnings).is_empty());
        assert_eq!(warnings.len(), 1);
        assert_eq!(parse_dictionary("proper", "Артём\n", &morphology, false, true, &mut warnings).len(), 1);
    }

    #[test]
    fn ye_dictionaries_need_no_target() {
        let morphology = Morphology::parse(MORPHOLOGY, &mut Vec::new());
        let mut warnings = Vec::new();
        let entries = parse_dictionary("dict-ye.txt", "опек\nгренадер\n", &morphology, true, false, &mut warnings);
        assert_eq!(entries.len(), 2);
        assert!(warnings.is_empty(), "{warnings:?}");
    }
}
