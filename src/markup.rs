//! Markup that ё restoration must leave untouched.
//!
//! [`protected_spans`] lists the byte ranges of a text in which no letter may change. Plain text has none. In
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
    match format {
        Format::Plain => Vec::new(),
        Format::Markdown => markdown_spans(text),
        Format::Html | Format::Latex => crate::formats::markup_spans(text, format),
    }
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
