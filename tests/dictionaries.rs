//! The real dictionaries (`dictionary/`), as embedded in the program: they compile, and representative words are
//! restored, flagged, or left alone as they should be. The unit tests of the engine use a small fixed rule table;
//! these cases follow the dictionaries and are the place for regression examples of dictionary errors.

use yoprst::engine::{with_ye, with_yo, RuleBook};
use yoprst::rules::{RuleKind, ALL_CAPS, BROKEN_WORDS, CHECK_YO, CONFIRM_PROPER, RULES, SETTINGS};

/// The rule book is compiled once for all tests of this file (it takes a second or two in a debug build).
fn book() -> &'static RuleBook {
    // RuleBook compiles its individual regexes lazily and is therefore not `Sync`; each test thread gets its own.
    thread_local! {
        static BOOK: &'static RuleBook = Box::leak(Box::new(RuleBook::compile_all().expect("dictionaries compile")));
    }
    BOOK.with(|book| *book)
}

/// All rule groups and the settings that are on by default, as on a freshly opened page.
fn all_ids() -> Vec<String> {
    let mut ids: Vec<String> = RULES.iter().map(|rule| rule.id.to_string()).collect();
    for setting in SETTINGS {
        if setting.enabled_by_default {
            ids.push(setting.id.to_string());
        }
    }
    ids
}

fn without(setting: &str) -> Vec<String> {
    all_ids().into_iter().filter(|id| id != setting).collect()
}

/// The text with obligatory replacements made and ambiguous letters shown as «[е|ё]».
fn render(text: &str, enabled: &[String]) -> String {
    let mut output = String::new();
    let mut position = 0;
    for candidate in book().find_candidates(text, enabled, &[]) {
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
fn dictionaries_compile_and_every_warning_is_a_skipped_line() {
    let book = book();
    assert!(book.entry_count() > 2500, "only {} entries", book.entry_count());
    for warning in book.warnings() {
        // Every warning names a file and a line; none may report a pattern that failed to compile.
        assert!(warning.contains(".txt:") || warning.contains(".tsv:"), "{warning}");
        assert!(!warning.contains("не компилируется"), "{warning}");
    }
}

#[test]
fn representative_words() {
    // (input, expected rendering)
    let cases: &[(&str, &str)] = &[
        // Obligatory ё in the stem, case forms, capitals, hyphenated entries.
        ("вертолет", "вертолёт"),
        ("Вертолетами", "Вертолётами"),
        ("ВЕРТКИЙ", "ВЁРТКИЙ"),
        ("перевертыш", "перевёртыш"),
        ("по-самолетному", "по-самолётному"),
        ("кик-боксер", "кик-боксёр"),
        ("в-четвертых", "в-четвёртых"),
        // ё supplied by the ending of the declension type.
        ("сбережешь", "сбережёшь"),
        ("сберег", "сберёг"),
        ("возбужденный", "возбуждённый"),
        ("версты", "вёрсты"),
        // Already correct, or no ё in the form: unchanged.
        ("вертолёт сбережёшь", "вертолёт сбережёшь"),
        ("бережно", "бережно"),
        ("ведро", "ведро"),
        // Ambiguous: flagged, not changed.
        ("берег", "бер[е|ё]г"),
        ("маркер", "марк[е|ё]р"),
        ("передохнем", "передохн[е|ё]м"),
        ("темен", "т[е|ё]м[е|ё]н"),
        // Proper names: case-sensitive.
        ("Артема", "Артёма"),
        ("Чечней", "Чечнёй"),
        ("артема", "артема"),
        // The owner's sample sentences (dictionary/test.txt).
        ("Пчелы летали над елкой, а Артем смотрел на вертолет и бережно нес ведро.",
         "Пчёлы летали над ёлкой, а Артём смотрел на вертолёт и бережно нёс ведро."),
        ("Он берег берег, следил за его чистотой, выгребал мусор из песка.",
         "Он бер[е|ё]г бер[е|ё]г, следил за его чистотой, выгребал мусор из песка."),
    ];
    for (input, expected) in cases {
        assert_eq!(render(input, &all_ids()), *expected, "input: {input}");
    }
}

#[test]
fn regressions_of_dictionary_errors() {
    // (input, expected rendering); found on the de-ёfied README (F013), corrected in F014.
    let cases: &[(&str, &str)] = &[
        // «мёл» without -ся is ambiguous with «мел» (chalk); the other forms of «мести» stay obligatory.
        ("мел", "м[е|ё]л"),
        ("мелся, метешь, метемся", "мёлся, метёшь, метёмся"),
        // The bare short participle «развёрнут» is ambiguous with «развернут» (future tense); longer forms are not.
        ("развернут", "разв[е|ё]рнут"),
        ("развернутый, развернута", "развёрнутый, развёрнута"),
        ("провернут", "пров[е|ё]рнут"),
        // «Тёма» moved to the ambiguous proper names: capitalised it is asked about, lower case it is «тема».
        ("Тем не менее", "Т[е|ё]м не менее"),
        ("тема урока", "тема урока"),
        // «сел, села» (сесть) against «сёл, сёла» (село, plural): asked about; the other plural forms are obligatory.
        ("Артем сел в вертолет", "Артём с[е|ё]л в вертолёт"),
        ("села", "с[е|ё]ла"),
        ("по селам и селах", "по сёлам и сёлах"),
        ("селами, селу", "сёлами, селу"),
        // Keys renamed after Zaliznyak (F017): an unknown key would skip the line with a warning and lose the word.
        ("ноздрей, соплей", "ноздрёй, соплёй"),
        ("легонький", "лёгонький"),
        ("перелетный", "перелётный"),
        ("блекнуть, поблекнуть", "блёкнуть, поблёкнуть"),
        ("причесанный, отвлеченный", "причёсанный, отвлечённый"),
    ];
    for (input, expected) in cases {
        assert_eq!(render(input, &all_ids()), *expected, "input: {input}");
    }
}

#[test]
fn words_in_capitals() {
    let without_caps = without(ALL_CAPS.id);
    // (input, expected with the setting on, expected with it off)
    let cases: &[(&str, &str, &str)] = &[
        // «Пугач[её]в» stands among the ambiguous proper names: asked about in capitals as well.
        ("ЕМЕЛЬЯН ПУГАЧЕВ УСТРОИЛ БУНТ.", "ЕМЕЛЬЯН ПУГАЧ[Е|Ё]В УСТРОИЛ БУНТ.", "ЕМЕЛЬЯН ПУГАЧЕВ УСТРОИЛ БУНТ."),
        ("ВЕРТОЛЕТ АРТЕМА", "ВЕРТОЛЁТ АРТЁМА", "ВЕРТОЛЕТ АРТЕМА"),
        ("ПУГАЧЕВЩИНА", "ПУГАЧЁВЩИНА", "ПУГАЧЕВЩИНА"),
        // Words not in capitals are processed either way.
        ("Пугачев и вертолет", "Пугач[е|ё]в и вертолёт", "Пугач[е|ё]в и вертолёт"),
    ];
    for (input, with_setting, without_setting) in cases {
        assert_eq!(render(input, &all_ids()), *with_setting, "input: {input}");
        assert_eq!(render(input, &without_caps), *without_setting, "input without the setting: {input}");
    }
}

#[test]
fn letters_already_written_as_yo() {
    // (input, expected with the check, expected without it)
    let cases: &[(&str, &str, &str)] = &[
        // The «е» dictionaries: a written ё becomes е.
        ("афёра, опёка, гренадёр", "афера, опека, гренадер", "афёра, опёка, гренадёр"),
        // Correct ё stays; a missing one is restored either way.
        ("ещё вертолёт, ещё вертолет", "ещё вертолёт, ещё вертолёт", "ещё вертолёт, ещё вертолёт"),
        // An ambiguous word already written with ё is asked about.
        ("мёл", "м[е|ё]л", "мёл"),
        // A misplaced ё in a known word.
        ("вёртолет", "в[е|ё]ртолёт", "вёртолет"),
    ];
    for (input, with_check, without_check) in cases {
        assert_eq!(render(input, &all_ids()), *with_check, "input: {input}");
        assert_eq!(render(input, &without(CHECK_YO.id)), *without_check, "input without the check: {input}");
    }
}

#[test]
fn words_broken_by_a_hyphen_and_a_space() {
    // (input, expected with the setting, expected without it, recognised broken words)
    let cases: &[(&str, &str, &str, usize)] = &[
        ("Верто- лет и само- лет", "Верто- лёт и само- лёт", "Верто- лет и само- лет", 2),
        // Not in the dictionaries, but a broken word all the same: the interface suggests the reflower.
        ("перене- сённый вертолёт", "перене- сённый вертолёт", "перене- сённый вертолёт", 1),
        // A hanging hyphen before a conjunction is no break.
        ("двух- и трёхэтажный", "двух- и трёхэтажный", "двух- и трёхэтажный", 0),
        ("верто- лёт", "верто- лёт", "верто- лёт", 1),
    ];
    for (input, joined, apart, count) in cases {
        assert_eq!(render(input, &all_ids()), *joined, "input: {input}");
        assert_eq!(render(input, &without(BROKEN_WORDS.id)), *apart, "input without the setting: {input}");
        assert_eq!(book().examine(input, &all_ids(), &[]).broken_words, *count, "input: {input}");
    }
}

#[test]
fn proper_names_can_be_confirmed() {
    let mut ids = all_ids();
    ids.push(CONFIRM_PROPER.id.to_string());
    assert_eq!(render("Артем сел в вертолет", &ids), "Арт[е|ё]м с[е|ё]л в вертолёт");
    assert_eq!(render("Артем сел в вертолет", &all_ids()), "Артём с[е|ё]л в вертолёт");
}

#[test]
fn proper_names_can_be_disabled_independently() {
    let common_only = vec!["yo".to_string(), "yo-ye".to_string(), ALL_CAPS.id.to_string()];
    assert_eq!(render("Артем и вертолет", &common_only), "Артем и вертолёт");
}

/// Timing on a longer text; run with `cargo test --release -- --ignored --nocapture`.
#[test]
#[ignore]
fn timing() {
    use std::time::Instant;
    let start = Instant::now();
    let book = RuleBook::compile_all().unwrap();
    println!("compiled {} entries in {:?}", book.entry_count(), start.elapsed());
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/README.md")).unwrap();
    let text = text.replace('ё', "е").repeat(10);
    let start = Instant::now();
    let candidates = book.find_candidates(&text, &all_ids(), &[]);
    println!("{} bytes: {} candidates in {:?}", text.len(), candidates.len(), start.elapsed());
}

/// Prints the warnings; run with `cargo test --test dictionaries -- --ignored --nocapture warnings`.
#[test]
#[ignore]
fn warnings() {
    for warning in book().warnings() {
        println!("{warning}");
    }
}
