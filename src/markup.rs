//! Markup and words with a stress mark, which ё restoration must leave untouched.
//!
//! [`protected_spans`] lists the byte ranges of a text in which no letter may change. In every format they include the
//! words with a stress mark, whose reading the author has already shown («нагнета́л»). Plain text has no others. In
//! Markdown they are the parts that are not Russian prose, or in which a changed letter would break something:
//! front matter, fenced and indented code, code spans, link and image destinations, autolinks and bare web
//! addresses, reference labels and definitions, footnote labels, and HTML tags. Headings, emphasis, lists,
//! quotations, and tables are prose whose markup characters ё restoration never alters, so they need no protection;
//! nor does a backtick, which is never changed. In HTML and LaTeX the spans are those of
//! [`crate::formats::markup_spans`]: tags, comments, scripts, styles, and entities; escapes, verbatim text, formulae,
//! comments, and command names.
//!
//! [`crate::engine::RuleBook::find_candidates`] treats the spans as already claimed, so a rule matching inside one,
//! or across its edge, is discarded and the letter stays as written.

use regex::Regex;
use std::ops::Range;
use std::sync::LazyLock;

/// The format of the text being processed, as chosen on the page; shared with the conversion of the output.
pub use crate::formats::Format;

/// The byte ranges of `text` in which ё restoration must change nothing, in order of discovery (they may overlap).
pub fn protected_spans(text: &str, format: Format) -> Vec<Range<usize>> {
    let mut spans = match format {
        Format::Plain => Vec::new(),
        Format::Markdown => markdown_spans(text),
        Format::Html | Format::Latex => crate::formats::markup_spans(text, format),
    };
    let stressed_word = if format == Format::Latex { &STRESSED_WORD_LATEX } else { &STRESSED_WORD };
    spans.extend(stressed_word.find_iter(text).map(|found| found.range()));
    spans
}

/// What marks the stressed vowel of a word: the combining grave and acute accents after it («нагнета́л»), the accent
/// sign («нагнета´л»), and an accented letter in its place, mostly a Latin one («нагнетáл», «БÉРЕГ»).
const STRESS_MARKS: &str = "\u{300}\u{301}´áéíóúýàèìòùѐѝÁÉÍÓÚÝÀÈÌÒÙЀЍ";

/// Accent commands of LaTeX with their vowel: `\'{а}`, `\'а`, or `{\'а}`, and the same with a grave accent. Elsewhere
/// `\'` marks no stress: in Markdown it is an escaped apostrophe.
const LATEX_ACCENT: &str = r"\{?\\['`]\{?\p{L}\}{0,2}";

static STRESSED_WORD: LazyLock<Regex> = LazyLock::new(|| stressed_word(Vec::new()));
static STRESSED_WORD_LATEX: LazyLock<Regex> = LazyLock::new(|| stressed_word(vec![LATEX_ACCENT.to_owned()]));

/// The pattern of a word with a stress mark, `marks` being the format's own ways to write one. Of a hyphenated word it
/// takes only the part that bears the mark, which says nothing about the others: «самолет-разве́дчик» still becomes
/// «самолёт-разве́дчик». A word broken by a hyphen and spaces («вы́- нес») is taken with all its pieces, since they are
/// not words of their own.
fn stressed_word(mut marks: Vec<String>) -> Regex {
    // Every combining mark counts, so that a «й» or «ё» written as two characters does not cut a word either.
    marks.push(r"[\x{300}-\x{36F}]".to_owned());
    // The marks as they are and as HTML entities, by name and by decimal or hexadecimal number.
    marks.push("&[aeiouy]?acute;|&[aeiou]grave;".to_owned());
    for mark in STRESS_MARKS.chars() {
        let code = mark as u32;
        marks.push(format!("{mark}|&#0*{code};|&#x0*{code:x};"));
    }
    let mark = marks.join("|");
    let letter = format!(r"(?:\p{{L}}|{mark})");
    Regex::new(&format!(r"(?i)(?:{letter}+- +)*{letter}*(?:{mark}){letter}*(?:- +{letter}+)*")).unwrap()
}

/// A list item's marker: up to three spaces, then -, +, or *, or a number followed by . or ), then a space or the
/// end of the line. A list's indented lines are its own paragraphs, not code.
static LIST_ITEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^ {0,3}(?:[-+*]|[0-9]{1,9}[.)])(?:[ \t]|$)").unwrap());

/// An opening code fence: up to three spaces, then three or more backticks or tildes (group 1).
static FENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^ {0,3}(`{3,}|~{3,})").unwrap());

/// A reference definition, `[label]: destination "title"`: the whole line is link machinery, and its label must stay
/// identical to the label used in the text.
static REFERENCE_DEFINITION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^ {0,3}\[[^\]]+\]:").unwrap());

/// Inline constructs, each protected whole:
/// - code spans with double backticks, which may hold a lone backtick (``a ` b``), or single ones (`код`); here
///   neither may contain a line break;
/// - autolinks <https://…> and HTML tags or comments on one line, whose attributes and addresses are not prose;
/// - a link or image destination, `](адрес)`, from the bracket to the closing parenthesis;
/// - a full reference, `][метка]`, and a footnote label, `[^метка]`, which must match their definitions;
/// - a bare web address, up to whitespace or an angle bracket.
/// Link text, between the brackets, remains prose.
static INLINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"``(?:[^`\n]|`[^`\n])+``|`[^`\n]+`",
        r"|<[A-Za-z][A-Za-z0-9+.-]*:[^<>\s]*>|<[A-Za-z/!][^<>\n]*>",
        r"|\]\([^)\n]*\)",
        r"|\]\[[^\]\n]*\]|\[\^[^\]\n]+\]",
        r"|(?:https?://|www\.)[^\s<>]+",
    ))
    .unwrap()
});

/// Block-level spans line by line, then inline spans over the whole text (whose matches inside code blocks are
/// harmless duplicates).
fn markdown_spans(text: &str) -> Vec<Range<usize>> {
    let mut spans = Vec::new();
    // Each line with its byte offset; the line keeps its \n so that the offsets add up.
    let mut lines = Vec::new();
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        lines.push((offset, line));
        offset += line.len();
    }

    // Front matter: a first line of --- up to the next line of --- or ..., inclusive.
    let mut index = 0;
    if lines.first().is_some_and(|(_, line)| line.trim_end() == "---") {
        let closing = lines.iter().skip(1).position(|(_, line)| matches!(line.trim_end(), "---" | "..."));
        if let Some(position) = closing {
            index = position + 2;
            spans.push(0..lines[index - 1].0 + lines[index - 1].1.len());
        }
    }

    let mut after_blank = true;
    let mut in_list = false;
    while index < lines.len() {
        let (start, line) = lines[index];
        let blank = line.trim().is_empty();

        // A fenced block runs to a closing fence of the same character, at least as long, or to the end of the text.
        if let Some(opening) = FENCE.captures(line).and_then(|captures| captures.get(1)) {
            let fence = opening.as_str();
            let fence_character = fence.chars().next().unwrap_or('`');
            let mut end = index + 1;
            while end < lines.len() {
                let candidate = lines[end].1.trim();
                let closes = candidate.starts_with(fence) && candidate.chars().all(|c| c == fence_character);
                end += 1;
                if closes {
                    break;
                }
            }
            let (last_start, last_line) = lines[end - 1];
            spans.push(start..last_start + last_line.len());
            index = end;
            after_blank = false;
            continue;
        }

        // Indented code: after a blank line and outside a list, lines indented by four spaces or a tab, together with
        // the blank lines between them.
        let indented = line.starts_with("    ") || line.starts_with('\t');
        if indented && after_blank && !in_list && !blank {
            let mut end = index + 1;
            let mut last = index;
            while end < lines.len() {
                let next = lines[end].1;
                if next.starts_with("    ") || next.starts_with('\t') {
                    last = end;
                } else if !next.trim().is_empty() {
                    break;
                }
                end += 1;
            }
            let (last_start, last_line) = lines[last];
            spans.push(start..last_start + last_line.len());
            index = last + 1;
            after_blank = false;
            continue;
        }

        if REFERENCE_DEFINITION.is_match(line) {
            spans.push(start..start + line.len());
        }

        // A list begins at a marker and lasts while blocks are indented or are further items; an unindented line
        // after a blank line, or an unindented quotation, ends it.
        let unindented = !line.starts_with([' ', '\t']);
        if LIST_ITEM.is_match(line) {
            in_list = true;
        } else if !blank && unindented && (after_blank || line.starts_with('>')) {
            in_list = false;
        }
        after_blank = blank;
        index += 1;
    }

    for found in INLINE.find_iter(text) {
        spans.push(found.range());
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The outermost protected pieces of a Markdown text, in order (a span inside another is left out).
    fn protected(text: &str) -> Vec<&str> {
        let mut spans = protected_spans(text, Format::Markdown);
        spans.sort_by_key(|span| (span.start, std::cmp::Reverse(span.end)));
        let mut pieces = Vec::new();
        let mut covered = 0;
        for span in spans {
            if span.end > covered {
                pieces.push(&text[span.clone()]);
                covered = span.end;
            }
        }
        pieces
    }

    #[test]
    fn plain_text_protects_nothing() {
        assert!(protected_spans("`все` и https://ru.wikipedia.org/wiki/Все", Format::Plain).is_empty());
        assert_eq!(Format::from_name("markdown"), Format::Markdown);
        assert_eq!(Format::from_name("plain"), Format::Plain);
        assert_eq!(Format::from_name("unknown"), Format::Plain);
    }

    /// A word with a stress mark is protected, in whatever way the mark is written; its neighbours are not.
    #[test]
    fn words_with_a_stress_mark_are_protected() {
        // (format, text, protected pieces)
        let cases: &[(Format, &str, &[&str])] = &[
            // A combining accent over any vowel, acute or grave; the accent sign; accented letters, also in capitals.
            (Format::Plain, "Все нагнета́л, бе́рег все", &["нагнета́л", "бе́рег"]),
            (Format::Plain, "а\u{300}виабо́ев, за´мок", &["а\u{300}виабо́ев", "за´мок"]),
            (Format::Plain, "вечеркá, уединéнный, МÓРЕ, ýзел", &["вечеркá", "уединéнный", "МÓРЕ", "ýзел"]),
            // Only the marked part of a hyphenated word, but every piece of a broken one.
            (Format::Plain, "самолет-разве́дчик, че́м-нибу́дь", &["разве́дчик", "че́м", "нибу́дь"]),
            (Format::Plain, "все вы́- нес, пере-  нéс все", &["вы́- нес", "пере-  нéс"]),
            (Format::Plain, "все – э́то, все--э́то, э́то - все", &["э́то", "э́то", "э́то"]),
            // «ё» and «й» written as two characters.
            (Format::Plain, "еще\u{308} кра́и\u{306}нее все", &["еще\u{308}", "кра́и\u{306}нее"]),
            // No stress marks: an emoji's variation selector, an escaped apostrophe, other entities.
            (Format::Plain, "❗\u{FE0F}Все, ℹ\u{FE0F}Все", &[]),
            (Format::Markdown, r"\'все\' и все&nbsp;же, все&#8230;", &[]),
            // Entities, by number and by name.
            (Format::Markdown, "нагнета&#769;л, бер&#233;г, М&#xD3;РЕ", &["нагнета&#769;л", "бер&#233;г", "М&#xD3;РЕ"]),
            (Format::Html, "все нагнета&#x0301;л", &["&#x0301;", "нагнета&#x0301;л"]),
            (Format::Html, "нагнет&aacute;л&nbsp;все", &["&aacute;", "&nbsp;", "нагнет&aacute;л"]),
            // Accent commands of LaTeX, where the mark stands before the vowel.
            (Format::Latex, r"все нагнет\'{а}л, нагнет\'ал", &[r"нагнет\'{а}л", r"нагнет\'ал"]),
            (Format::Latex, r"\'{Э}то нагнет{\'а}л, черно-б\'елый", &[r"\'{Э}то", r"нагнет{\'а}л", r"б\'елый"]),
            (Format::Latex, r"\textbf{нагнета́л} все", &[r"\textbf", "нагнета́л"]),
        ];
        for (format, text, expected) in cases {
            let pieces: Vec<&str> = protected_spans(text, *format).into_iter().map(|span| &text[span]).collect();
            assert_eq!(pieces, *expected, "{format:?}: {text}");
        }
    }

    /// HTML and LaTeX protect their markup, never the prose between it.
    #[test]
    fn html_and_latex_protect_their_markup() {
        let pieces = |text, format| -> Vec<&str> {
            protected_spans(text, format).into_iter().map(|span| &text[span]).collect()
        };
        let html = "<p title=\"Все\">Все&nbsp;пришли</p><!-- все --><script>var все;</script>";
        assert_eq!(pieces(html, Format::Html), ["<p title=\"Все\">", "&nbsp;", "</p>", "<!-- все -->",
            "<script>var все;</script>"]);
        let latex = "Все \\textbf{все} $все$ \\verb|все| % все\n";
        assert_eq!(pieces(latex, Format::Latex), ["\\textbf", "$все$", "\\verb|все|", "% все"]);
    }

    #[test]
    fn markdown_protects_code_addresses_labels_and_tags() {
        // (input, protected pieces)
        let cases: &[(&str, &[&str])] = &[
            ("Все `все` и ``a ` все``.", &["`все`", "``a ` все``"]),
            ("[самолет](https://все.рф/Самолет \"Все\")", &["](https://все.рф/Самолет \"Все\")"]),
            ("См. <https://все.рф/>, www.все.рф и [все][метка][^все].", &["<https://все.рф/>", "www.все.рф", "][метка]",
                "[^все]"]),
            ("<span title=\"все\">все</span>", &["<span title=\"все\">", "</span>"]),
            ("[метка]: https://все.рф \"Все\"\nВсе.", &["[метка]: https://все.рф \"Все\"\n"]),
            // Prose with markup: nothing to protect.
            ("# Все\n\n- все *самолеты*\n> **все**\n| все | все |", &[]),
        ];
        for (input, expected) in cases {
            assert_eq!(protected(input), *expected, "input: {input}");
        }
    }

    #[test]
    fn markdown_protects_code_blocks_and_front_matter() {
        let text = "---\ntitle: Все\n---\nВсе.\n\n```rust\nlet все = 1;\n```\nВсе.\n\n    все\n\n    все\nВсе.\n";
        assert_eq!(protected(text), ["---\ntitle: Все\n---\n", "```rust\nlet все = 1;\n```\n", "    все\n\n    все\n"]);
        // An unclosed fence runs to the end of the text.
        assert_eq!(protected("Все.\n~~~\nвсе\n"), ["~~~\nвсе\n"]);
        // A list's indented paragraph is prose, until an unindented line after a blank ends the list.
        assert!(protected("- все\n\n    все самолеты\n").is_empty());
        assert_eq!(protected("- все\n\nВсе.\n\n    все\n"), ["    все\n"]);
        // Indentation without a blank line before it continues a paragraph.
        assert!(protected("Все\n    самолеты\n").is_empty());
    }
}
