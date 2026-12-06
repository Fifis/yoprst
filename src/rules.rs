//! Linguistic data: the ordered table of ё-restoration rules.
//!
//! This module contains data only; [`crate::engine`] interprets it. Adding a rule should not require touching
//! the engine. Order matters: when two rules match overlapping stretches of text, the earlier rule wins.
//!
//! # Rule format
//!
//! Every pattern is compiled case-insensitively and must contain exactly one named capture group `target`
//! that encloses the single letter `е` to be restored as `ё`. The engine changes only that letter and preserves
//! its case (е → ё, Е → Ё), so a word containing several occurrences of е is handled safely. All other groups
//! should be non-capturing `(?:…)`.
//!
//! The patterns follow the dictionary convention of `DICTIONARY.md`: optional prefixes, the root split around
//! the target letter, and an ending regex taken from the Zaliznyak declension type.

/// How a rule's matches are treated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleKind {
    /// The spelling with ё is obligatory: replace without asking.
    ObligatoryYo,
    /// Both е and ё yield real words (все/всё): flag the match for the user to decide.
    Ambiguous,
}

/// One entry of the rule table.
#[derive(Debug)]
pub struct Rule {
    /// Stable identifier, used by the interface to enable or disable the rule.
    pub id: &'static str,
    /// Short label shown next to the checkbox.
    pub title: &'static str,
    /// Longer explanation shown on mouse hover.
    pub description: &'static str,
    pub kind: RuleKind,
    pub enabled_by_default: bool,
    pub pattern: &'static str,
}

/// The rule table, in order of application.
pub const RULES: &[Rule] = &[
    // самолёт, вертолёт: masculine 2nd declension, Zaliznyak type 1a.
    //   (?:само|верто)                — first parts of the compound (prefixoids);
    //   л(?P<target>е)т               — the root «лёт», with the misspelt «е» captured as the target;
    //   (?:а(?:ми?|х)?|[уеы]|о[вм])?  — case endings: -а, -ам, -ами, -ах, -у, -е, -ы, -ов, -ом, or none.
    // The trailing \b rejects diminutives such as «самолетик», which this rule does not describe.
    Rule {
        id: "samolyot",
        title: "самолёт, вертолёт",
        description: "Обязательное «ё»: «самолёт», «вертолёт» и все их падежные формы (тип склонения 1a по Зализняку).",
        kind: RuleKind::ObligatoryYo,
        enabled_by_default: true,
        pattern: r"\b(?:само|верто)л(?P<target>е)т(?:а(?:ми?|х)?|[уеы]|о[вм])?\b",
    },
    // все / всё: the plural pronoun and the neuter singular coincide without ё; only the context decides.
    // Known limitation: «все-таки» is also flagged (correctly «всё-таки»), since `regex` has no look-ahead.
    Rule {
        id: "vsyo",
        title: "все / всё",
        description: "Неоднозначный случай: «все» (мн. ч.) или «всё» (ед. ч. ср. р.). Решение принимает пользователь.",
        kind: RuleKind::Ambiguous,
        enabled_by_default: true,
        pattern: r"\bвс(?P<target>е)\b",
    },
];
