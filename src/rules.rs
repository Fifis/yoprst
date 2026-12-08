//! Linguistic data: the rule groups, one per stem dictionary, and the declension endings.
//!
//! This module contains data only. The dictionaries themselves live in `dictionary/` and are embedded in the
//! program at compile time, so the page needs no extra downloads; [`crate::dictionary`] parses them and
//! [`crate::engine`] applies them. Each [`Rule`] here is a whole dictionary that the interface can switch on or off
//! (proper names can thus be disabled independently); the individual regular expressions are its entries.
//! Adding an entry or a declension type means editing the dictionary files only.
//!
//! The format of the dictionaries and the construction of the patterns are described in
//! `dictionary/Ё-техзадание.md`.

/// How the entries of a rule group are treated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleKind {
    /// The spelling with ё is obligatory: replace without asking.
    ObligatoryYo,
    /// Both е and ё yield real words (мел/мёл): flag the letter for the user to decide.
    Ambiguous,
}

/// One rule group: a stem dictionary with its interface label.
#[derive(Debug, PartialEq, Eq)]
pub struct Rule {
    /// Stable identifier, used by the interface to enable or disable the group.
    pub id: &'static str,
    /// Short label shown next to the checkbox.
    pub title: &'static str,
    /// Longer explanation shown on mouse hover and with ambiguous words.
    pub description: &'static str,
    pub kind: RuleKind,
    /// Proper names are matched with their case as written; common words are matched in lower case.
    pub proper_names: bool,
    pub enabled_by_default: bool,
    /// File name, for warnings about malformed lines.
    pub file: &'static str,
    /// The dictionary text: `stem⇥code⇥note` per line.
    pub contents: &'static str,
}

/// A processing switch that is not a dictionary but is offered among the rules in the interface.
#[derive(Debug)]
pub struct Setting {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub enabled_by_default: bool,
}

/// The rule groups in the order of the interface. Order does not decide between rules: a letter claimed by an
/// obligatory and an ambiguous entry alike is treated as ambiguous.
pub const RULES: &[Rule] = &[
    Rule {
        id: "yo",
        title: "Обязательное «ё»",
        description: "Слова, в которых всегда пишется «ё»: гримёр, лисёнок, вертолёт (словарь dict-yo.txt).",
        kind: RuleKind::ObligatoryYo,
        proper_names: false,
        enabled_by_default: true,
        file: "dict-yo.txt",
        contents: include_str!("../dictionary/dict-yo.txt"),
    },
    Rule {
        id: "yo-ye",
        title: "«е» или «ё»",
        description: "Слова, у которых правильны оба написания с разным смыслом: мел/мёл, маркер/маркёр. \
                      Решение принимает пользователь (словарь dict-yo-ye.txt).",
        kind: RuleKind::Ambiguous,
        proper_names: false,
        enabled_by_default: true,
        file: "dict-yo-ye.txt",
        contents: include_str!("../dictionary/dict-yo-ye.txt"),
    },
    Rule {
        id: "proper-yo",
        title: "Имена собственные с «ё»",
        description: "Имена, фамилии и топонимы, всегда пишущиеся с «ё»: Артём, Пугачёв, Могилёв. Регистр учитывается \
                      (словарь dict-proper-yo.txt).",
        kind: RuleKind::ObligatoryYo,
        proper_names: true,
        enabled_by_default: true,
        file: "dict-proper-yo.txt",
        contents: include_str!("../dictionary/dict-proper-yo.txt"),
    },
    Rule {
        id: "proper-yo-ye",
        title: "Имена собственные: «е» или «ё»",
        description: "Имена и фамилии, встречающиеся в обоих написаниях или совпадающие с нарицательными словами: \
                      Тёма/тема, Аксёнов/Аксенов. Решение принимает пользователь (словарь dict-proper-yo-ye.txt).",
        kind: RuleKind::Ambiguous,
        proper_names: true,
        enabled_by_default: true,
        file: "dict-proper-yo-ye.txt",
        contents: include_str!("../dictionary/dict-proper-yo-ye.txt"),
    },
];

/// Words written entirely in capitals (at least two letters: «ЕМЕЛЬЯН ПУГАЧЕВ») are processed as if written in
/// lower case; proper names among them are also tried with a capital first letter. When off, such words are left
/// untouched.
pub const ALL_CAPS: Setting = Setting {
    id: "all-caps",
    title: "Слова ЗАГЛАВНЫМИ",
    description: "Обрабатывать слова, написанные целиком заглавными буквами (ЕМЕЛЬЯН ПУГАЧЕВ → ЕМЕЛЬЯН ПУГАЧЁВ).",
    enabled_by_default: true,
};

/// Ending regexes of the declension types (code, regex, note, examples).
pub const MORPHOLOGY: &str = include_str!("../dictionary/morphology.tsv");

/// A small rule table for unit tests, independent of the real dictionaries, which keep changing.
#[cfg(test)]
pub mod test_data {
    use super::{Rule, RuleKind};

    pub const MORPHOLOGY: &str = "type\tregex\tnote\texample\n\
        n_d2_m_1a\t(а(ми?|х)?|[уеы]|о[вм])?\tсущ. 2 скл. м. р. тип 1а\tперелёт\n\
        n_d1_p_1a\t(а(ми?|х)?|[уеы]|о[йю])?\tимя собств. тип 1а\tАлёна\n\
        n_pat_ov\tов((ич(а(ми?|х)?|[уи]|е[мй]?)?)|(н(а(ми?|х)?|[ыеу]|о[йю]))|ен)\tотчества\tАртёмович\n";

    pub const RULES: &[Rule] = &[
        Rule {
            id: "samolyot", title: "самолёт", description: "Обязательное «ё».", kind: RuleKind::ObligatoryYo,
            proper_names: false, enabled_by_default: true, file: "samolyot.txt",
            contents: "(само|верто)лёт\tn_d2_m_1a\nпо-самолётному\n",
        },
        Rule {
            id: "vsyo", title: "все / всё", description: "Все или всё.", kind: RuleKind::Ambiguous,
            proper_names: false, enabled_by_default: true, file: "vsyo.txt",
            contents: "вс[её]\nт[её]м[её]н\t\tтемя — темён, тёмный — тёмен\n",
        },
        Rule {
            id: "names", title: "Имена с «ё»", description: "Имена.", kind: RuleKind::ObligatoryYo,
            proper_names: true, enabled_by_default: true, file: "names.txt",
            contents: "Артём\tn_d1_p_1a\nАртём\tn_pat_ov\nпугачёвщин\tn_d1_p_1a\nБёрн-Джонс\n",
        },
        Rule {
            id: "names-ambiguous", title: "Имена: е или ё", description: "Тёма или тема.",
            kind: RuleKind::Ambiguous, proper_names: true, enabled_by_default: true, file: "names-ambiguous.txt",
            contents: "Т[её]м\tn_d1_p_1a\n",
        },
    ];
}
