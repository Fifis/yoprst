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
    /// The spelling with е is obligatory (афера, опека): an ё written in such a word is a mistake and becomes е.
    /// These groups act only on words already written with ё, and only when [`CHECK_YO`] is enabled. Besides, a proper
    /// name listed there («Киев») is always out of reach of the common words («киёв»), and a common word
    /// («трехнотерии») of the obligatory entries (the rule for «трёх-»).
    ObligatoryYe,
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
/// ambiguous entry, or by obligatory entries that disagree (ё in one dictionary, е in another), is ambiguous. An entry
/// of an obligatory dictionary may thus describe the whole paradigm; its homographs belong in an ambiguous dictionary.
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
        id: "ye",
        title: "Ошибочное «ё»",
        description: "Слова, в которых «ё» часто ставят по ошибке: афера, опека, гренадер. Написанная в них «ё» \
                      заменяется на «е», если включено «Проверять имеющиеся «ё»» (словарь dict-ye.txt).",
        kind: RuleKind::ObligatoryYe,
        proper_names: false,
        enabled_by_default: true,
        file: "dict-ye.txt",
        contents: include_str!("../dictionary/dict-ye.txt"),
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
    Rule {
        id: "proper-ye",
        title: "Имена собственные: ошибочное «ё»",
        description: "Имена, в которых «ё» ставят по ошибке: Ален. Регистр учитывается; действует, если включено \
                      «Проверять имеющиеся «ё»» (словарь dict-proper-ye.txt).",
        kind: RuleKind::ObligatoryYe,
        proper_names: true,
        enabled_by_default: true,
        file: "dict-proper-ye.txt",
        contents: include_str!("../dictionary/dict-proper-ye.txt"),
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

/// Words already written with ё are checked as well (after V. G. Ivanov's «Проверять расстановку «ё»»). Each such word
/// is looked up with every ё read as е: an ё that an obligatory entry puts there stays; one that an ambiguous entry
/// puts there becomes a question; one in a word of the «е» dictionaries becomes е; one in a known word whose entries
/// put no ё there is asked about as misplaced. An ё in an unknown word is left alone. When off, ё is never touched.
pub const CHECK_YO: Setting = Setting {
    id: "check-yo",
    title: "Проверять имеющиеся «ё»",
    description: "Проверять, верно ли стоят уже написанные «ё»: ошибочная «ё» (афёра) заменяется на «е», а в \
                  неоднозначных словах (всё/все) и при «ё» не на своём месте задаётся вопрос.",
    enabled_by_default: true,
};

/// A word broken by a hyphen followed by spaces («перене- сённый»: a hyphenation whose line break was later replaced
/// by a space) is examined as one word. Only an ASCII hyphen followed by one or more ordinary spaces counts; a hyphen
/// alone is a compound («кое-как»), and a hyphen before a line break is left to the reflower. The text keeps its
/// hyphen and spaces.
pub const BROKEN_WORDS: Setting = Setting {
    id: "broken-words",
    title: "Слова с переносом («перене- сённый»)",
    description: "Склеивать для проверки части слова, разделённые дефисом и пробелом. Сам перенос в тексте \
                  остаётся; убрать такие переносы поможет Устражёпер.",
    enabled_by_default: true,
};

/// Obligatory replacements in proper names are asked about instead of being applied (after V. G. Ivanov's «Всегда
/// подтверждать замену для имён собственных»). Off by default, as in his program.
pub const CONFIRM_PROPER: Setting = Setting {
    id: "confirm-proper",
    title: "Спрашивать об именах собственных",
    description: "Не менять «е» и «ё» в именах собственных без подтверждения: каждое такое слово становится вопросом.",
    enabled_by_default: false,
};

/// The settings in the order of the interface, after the rule groups.
pub const SETTINGS: &[Setting] = &[CHECK_YO, BROKEN_WORDS, CONFIRM_PROPER, ALL_CAPS];

/// Ending regexes of the declension types (code, regex, note, examples).
pub const MORPHOLOGY: &str = include_str!("../dictionary/morphology.tsv");

/// A small rule table for unit tests, independent of the real dictionaries, which keep changing.
#[cfg(test)]
pub mod test_data {
    use super::{Rule, RuleKind};

    pub const MORPHOLOGY: &str = "type\tregex\tnote\texample\n\
        n_d2_m_1a\t(а(ми?|х)?|[уеы]|о[вм])?\tсущ. 2 скл. м. р. тип 1а\tперелёт\n\
        n_d1_p_1a\t(а(ми?|х)?|[уеы]|о[йю])?\tимя собств. тип 1а\tАлёна\n\
        n_pat_ov\tов((ич(а(ми?|х)?|[уи]|е[мй]?)?)|(н(а(ми?|х)?|[ыеу]|о[йю]))|ен)\tотчества\tАртёмович\n\
        n_d1_f_1a\t(а(ми?|х)?|[уеы]|о[йю])?\tсущ. 1 скл. ж. р. тип 1а\tафера\n";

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
        Rule {
            id: "afera", title: "Ошибочное «ё»", description: "Афера.", kind: RuleKind::ObligatoryYe,
            proper_names: false, enabled_by_default: true, file: "afera.txt",
            contents: "афер\tn_d1_f_1a\nопек\tn_d1_f_1a\n",
        },
    ];
}
