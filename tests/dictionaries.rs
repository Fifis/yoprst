//! The real dictionaries (`dictionary/`), as embedded in the program: they compile, and representative words are
//! restored, flagged, or left alone as they should be. The unit tests of the engine use a small fixed rule table;
//! these cases follow the dictionaries and are the place for regression examples of dictionary errors.

use std::collections::{BTreeMap, BTreeSet};
use std::iter::Peekable;
use std::str::Chars;

use yoprst::dictionary::{parse_dictionary, Morphology};
use yoprst::engine::{with_ye, with_yo, RuleBook};
use yoprst::markup::{protected_spans, Format};
use yoprst::rules::{RuleKind, ALL_CAPS, BROKEN_WORDS, CHECK_YO, CONFIRM_PROPER, MORPHOLOGY, RULES, SETTINGS};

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

/// The text with obligatory replacements made and ambiguous letters shown as «[е|ё]»; as on the page, protected words
/// (in plain text, those with a stress mark) are left alone.
fn render(text: &str, enabled: &[String]) -> String {
    let mut output = String::new();
    let mut position = 0;
    for candidate in book().find_candidates(text, enabled, &protected_spans(text, Format::Plain)) {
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
        ("в-четвертых", "в-четвёртых"),
        // ё supplied by the ending of the declension type.
        ("сбережешь", "сбережёшь"),
        ("сберег", "сберёг"),
        ("возбужденный", "возбуждённый"),
        ("верстам", "вёрстам"),
        // Ordinary words of yox.txt that both old lists lacked (F033).
        ("определенностью, корчевщика, схлебанный", "определённостью, корчёвщика, схлёбанный"),
        ("клеванное, клеван, оленек, оленька", "клёванное, клёван, оленёк, оленька"),
        ("Вышний Волочек, из Волочка", "Вышний Волочёк, из Волочка"),
        // Already correct, or no ё in the form: unchanged.
        ("вертолёт сбережёшь", "вертолёт сбережёшь"),
        ("бережно", "бережно"),
        ("бедро", "бедро"),
        // Ambiguous: flagged, not changed.
        ("берег", "бер[е|ё]г"),
        ("маркер", "марк[е|ё]р"),
        ("кик-боксер", "кик-бокс[е|ё]р"),
        ("передохнем", "передохн[е|ё]м"),
        ("темен", "т[е|ё]м[е|ё]н"),
        // Proper names: case-sensitive.
        ("Артема", "Артёма"),
        ("Чечней", "Чечнёй"),
        ("артема", "артема"),
        // The owner's sample sentences (dictionary/test.txt).
        ("Пчелы летали над елкой, а Артем смотрел на вертолет и бережно нес ведро.",
         "Пч[е|ё]лы летали над ёлкой, а Артём смотрел на вертолёт и бережно нёс в[е|ё]дро."),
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
        ("ноздрею, соплею", "ноздрёю, соплёю"),
        ("легонький", "лёгонький"),
        ("перелетный", "перелётный"),
        ("блекнуть, поблекнуть", "бл[е|ё]кнуть, побл[е|ё]кнуть"),
        ("причесанный, отвлеченный", "причёсанный, отвлечённый"),
        // Seven stems are gone that already held a letter of their ending («блёстк» + «ка») or were misspelt (F045):
        // other lines give the real words, and the non-words stay as they are written.
        ("блестка, блесточек, нахлестка, изреченный", "блёстка, блёсточек, нахлёстка, изречённый"),
        ("подъемный, остроребрый, привнесенность", "подъёмный, острорёбрый, привнесённость"),
        ("блесткка, блесточкка, нахлесткка, изречененный", "блесткка, блесточкка, нахлесткка, изречененный"),
        ("подемный, отроребрый, привннесенность", "подемный, отроребрый, привннесенность"),
        // Twelve more entries of this kind are repaired (F046); «тётонек», «подтрёпывающий», and «стартерный» were
        // not recognised at all before.
        ("тетонек, тетонька, подтрепывающий", "тётонек, тётонька, подтрёпывающий"),
        ("стартерный, стартерного", "старт[е|ё]рный, старт[е|ё]рного"),
        ("еж-рыба, еж-рыбы, картежный, поемный, рева", "ёж-рыба, ёж-рыбы, картёжный, поёмный, рёва"),
        ("перемеженный, смеженный, вразумленный", "перемежённый, смежённый, вразумлённый"),
        ("подсоединенный, присоединен, самолетостроение", "подсоединённый, присоединён, самолётостроение"),
        ("задерганный, задерганна, издерганно", "задёрганный, задёрганна, издёрганно"),
        ("картежнный, вразуменный, полтрепывающий", "картежнный, вразуменный, полтрепывающий"),
        ("задерганнный, подединенный, тетоньек", "задерганнный, подединенный, тетоньек"),
    ];
    for (input, expected) in cases {
        assert_eq!(render(input, &all_ids()), *expected, "input: {input}");
    }
}

#[test]
fn words_of_the_2026_list() {
    // (input, expected rendering); the list is «Новый список (2026)» of the dictionaries (F030).
    let cases: &[(&str, &str)] = &[
        // Nouns, adjectives, and verbs of the types added to morphology.tsv, with ё in the ending or beside it.
        ("днем, ремнем, свекор, деготь, желудь, чаев", "днём, ремнём, свёкор, дёготь, жёлудь, чаёв"),
        ("теплый, черный, трехлетний, далекий", "тёплый, чёрный, трёхлетний, далёкий"),
        ("несет, вез, метет, грёб, печет", "несёт, вёз, метёт, грёб, печёт"),
        ("учтет, сотрет, умрет, бьет, поет, дает", "учтёт, сотрёт, умрёт, бьёт, поёт, даёт"),
        ("возьмет, начнет, живет, стрижет, жует", "возьмёт, начнёт, живёт, стрижёт, жуёт"),
        // Compounds with «трёх-» and prefixes joined in one line.
        ("трехъязычный, трехколесный", "трёхъязычный, трёхколёсный"),
        // Their counterparts with «четырёх-», also after tens, before hundreds, and with a second ё (F032).
        ("четырехугольник, четырехэтажному", "четырёхугольник, четырёхэтажному"),
        ("двадцатичетырехлетний, четырехсотлетию", "двадцатичетырёхлетний, четырёхсотлетию"),
        ("трехсотый, четырехсотой, трехсотлетие", "трёхсотый, четырёхсотой, трёхсотлетие"),
        ("Четырехзвездочный, ЧЕТЫРЕХКОЛЕСНЫЙ", "Четырёхзвёздочный, ЧЕТЫРЁХКОЛЁСНЫЙ"),
        ("четырехсотрублевая, четырехпролетный", "четырёхсотрублёвая, четырёхпролётный"),
        ("четырехзамещенный, четырехзамещено", "четырёхзамещённый, четырёхзамещено"),
        ("четырехэтажек, четырехклинок, четырехлеток", "четырёхэтажек, четырёхклинок, четырёхлеток"),
        ("перенес, превознес, соотнес", "перенёс, превознёс, соотнёс"),
        // The unstressed ending of the names of type 2a (the ё of the stem is asked about since F035: «лень», «Лель»).
        ("Леней, Лелей", "Л[е|ё]ней, Л[е|ё]лей"),
        // Parts of hyphenated words and well-known names that a short stem might claim.
        ("хай-тек, прет-а-порте, Гебекли-Тепе", "хай-тек, прет-а-порте, Гебекли-Тепе"),
        ("Тер-Петросян, Лев Толстой, Белла", "Тер-Петросян, Лев Толстой, Белла"),
        ("о Белле, о Бёлля", "о Б[е|ё]лле, о Бёлля"),
        // Surnames that coincide with a new common word are asked about when capitalised.
        ("Теплых, Лосев, Кениг, Теткин", "Т[е|ё]плых, Лос[е|ё]в, К[е|ё]ниг, Т[е|ё]ткин"),
        ("теплых дней", "тёплых дней"),
        // Words of the Wiktionary that were missing altogether (F035): stems, prefixes, compounds, and names.
        ("коаленок, киноприемам, пневмоподъемник, сухпаек", "коалёнок, киноприёмам, пневмоподъёмник, сухпаёк"),
        ("пленкообразующий, трехслоен, разъемище", "плёнкообразующий, трёхслоен, разъёмище"),
        ("екарный, ешкин, артемовчанин", "ёкарный, ёшкин, артёмовчанин"),
        ("Йенчепинг, Геппинген, Тоехаси, Расемон", "Йёнчёпинг, Гёппинген, Тоёхаси, Расёмон"),
        // Single forms that the types lacked: imperatives in -мте, gerunds in -вши, comparatives in -ей.
        ("начнемте, пойдемте, дернувши", "начнёмте, пойдёмте, дёрнувши"),
        ("осведомленней, просвещеннее", "осведомлённей, просвещённее"),
        // Headwords of Zaliznyak that no entry covered (F038), and single forms of theirs.
        ("свертыш, заческа, желтозерный, бомбежный", "свёртыш, зачёска, желтозёрный, бомбёжный"),
        ("полуверст, скирдомет, кондакарем", "полувёрст, скирдомёт, кондакарём"),
        ("закопченность, перенапряженность", "закопчённость, перенапряжённость"),
        // The variant in -ье of the verbal nouns, and compounds that had only one of the two numerals (F038).
        ("подергиванья, трехлетье, четырехстишье", "подёргиванья, трёхлетье, четырёхстишье"),
        ("трехполярный, четырехгодовой, четырехступенный", "трёхполярный, четырёхгодовой, четырёхступенный"),
        // «Двухвостый» is spelt with one «х»; its counterparts occur with one, which may be «тре-», and with two.
        ("трехвостый, треххвостый, треххолмие", "тр[е|ё]хвостый, трёххвостый, трёххолмие"),
        // Familiar names and their derivatives (F038); «Ленка» is no form of «Лёнька».
        ("Ленька, Ленькин, Ленка, Артемка, Федорыч", "Лёнька, Лёнькин, Ленка, Артёмка, Фёдорыч"),
        ("Потебней, Хейзинги, Гнездово, Пустозерский", "Потебнёй, Хёйзинги, Гнёздово, Пустозёрский"),
        ("Бьерн, Монтре, Новоселовка, Сакре-Кер", "Бьёрн, Монтрё, Новосёловка, Сакре-Кёр"),
        // «Дёж» is the genitive plural of «дежа», but not a part of this name.
        ("деж, Георгиу-Деж", "дёж, Георгиу-Деж"),
        // Older and newer lines joined (F044): prefixes of both on one base, and the bare verb with its derivatives.
        ("вертолет, авианалет, учтенный, прочтенный", "вертолёт, авианалёт, учтённый, прочтённый"),
        ("заершенный, подвершенный, бредет, забредет", "заершённый, подвершённый, бредёт, забредёт"),
        // Words whose own lines were dropped, since the line of an adjective or a noun covers them (F044).
        ("изумленно, смущенно, напряженнее, расчетливее", "изумлённо, смущённо, напряжённее, расчётливее"),
        ("объемистее, ожесточеннее, подчеркиванье", "объёмистее, ожесточённее, подчёркиванье"),
    ];
    for (input, expected) in cases {
        assert_eq!(render(input, &all_ids()), *expected, "input: {input}");
    }
}

#[test]
fn ambiguous_forms_of_full_paradigms() {
    // (input, expected rendering). An obligatory entry carries its full type after Zaliznyak («о?бер⇥v_8b/b, ё_g»); the
    // forms that are also another word stand in the ambiguous dictionaries, and the engine lets those prevail (F031).
    let cases: &[(&str, &str)] = &[
        // Frequent words with both readings.
        ("Все пассажиры самолета на месте. Все готово.", "Вс[е|ё] пассажиры самолёта на месте. Вс[е|ё] готово."),
        ("версты, ноздрей, полет, лет", "в[е|ё]рсты, ноздр[е|ё]й, пол[е|ё]т, л[е|ё]т"),
        ("ведро, ведер", "в[е|ё]дро, вёдер"),
        ("утро вечера мудренее", "утро вечера мудр[е|ё]нее"),
        // The reading with ё is rare here, but it exists: by the owner's decision, these are always asked about.
        ("перед, лет, самое, далеко", "пер[е|ё]д, л[е|ё]т, само[е|ё], дал[е|ё]ко"),
        ("Небо, Умел, Пахнет", "Н[е|ё]бо, Ум[е|ё]л, Пахн[е|ё]т"),
        // Verbs: the colliding form is asked about, the rest of the paradigm is certain.
        ("берет, берешь, берем", "бер[е|ё]т, берёшь, берём"),
        ("запрет, запрешь, запрем", "запр[е|ё]т, запрёшь, запрём"),
        ("оберег, обережешь", "обер[е|ё]г, обережёшь"),
        ("шлем, шлешь, шлет", "шл[е|ё]м, шлёшь, шлёт"),
        // Nouns: plural against genitive singular, ending against ending.
        ("звезды, звездам, звезд", "зв[е|ё]зды, звёздам, звёзд"),
        ("ружье, ружьем", "ружь[е|ё], ружьём"),
        ("гребнем, гребнет", "гребн[е|ё]м, гребнёт"),
        // Two permissible variants: every form is asked about.
        ("маневр, маневров", "ман[е|ё]вр, ман[е|ё]вров"),
        // One letter is doubtful, another in the same word is not: an obligatory entry supplies the latter.
        ("желтощекий, трехведерная", "ж[е|ё]лтощёкий, трёхв[е|ё]д[е|ё]рная"),
        ("четырехведерный, четырехвесельный", "четырёхв[е|ё]д[е|ё]рный, четырёхв[е|ё]сельный"),
        // «сём» of «сей», «усёнки» of «усы», «пеклёванный» of «пеклевать», against «сема», «усенок», an adjective.
        ("о сем, усенками, пеклеванную", "о с[е|ё]м, ус[е|ё]нками, пекл[е|ё]ванную"),
        ("усенка, усенков", "усенка, усенков"),
        // With a capital it may be «О́ленек» of «О́ленька»; the village, matched as a whole word, stays certain.
        ("Оленек, оленек, Усть-Оленек", "Олен[е|ё]к, оленёк, Усть-Оленёк"),
        // «Чёркать» and «черкать» are equal variants (F034), but their passive participle has ё in either case.
        ("исчеркать, начеркал, черкающий", "исч[е|ё]ркать, нач[е|ё]ркал, ч[е|ё]ркающий"),
        ("черкание, исчерканный, черкнуть", "ч[е|ё]ркание, исчёрканный, черкнуть"),
        // The comparative of «ядрёный» looks like the imperative of «ядренеть», but only in this form.
        ("ядреней, ядренее, ядренейте", "ядр[е|ё]ней, ядрёнее, ядренейте"),
        // Only the listed forms are asked about: «стрёмит» is slang, but nobody doubts «стремится».
        ("стремит, стремится", "стр[е|ё]мит, стремится"),
        // Twins found by taking the dots off the words of the Wiktionary (F035): other words, …
        ("тех, причем, своем, лес, королева", "т[е|ё]х, прич[е|ё]м, сво[е|ё]м, л[е|ё]с, корол[е|ё]ва"),
        // («Серена» has two doubtful letters: «Сёрена» of «Сёрен», «Серёна» the river, and «Сере́на» the name; F038)
        ("Серена, Тед, Негош", "С[е|ё]р[е|ё]на, Т[е|ё]д, Н[е|ё]гош"),
        // … variants of the same word, …
        ("акушерка, вахтер, комбайнерша", "акуш[е|ё]рка, вахт[е|ё]р, комбайн[е|ё]рша"),
        ("засеченный, рассеченный, взрыкнет", "засеч[е|ё]нный, рассечённый, взрыкн[е|ё]т"),
        // … or one form of another word: «неизменен» belongs to «неизменный» as well as to «неизменённый».
        ("неизмененный, неизменен, неизменный", "неизменённый, неизмен[е|ё]н, неизменный"),
        // Capitalised, these may be forms of names («Семённа», «Чёрч», «Лёвка»); in lower case there is nothing to ask.
        ("Семенной, Черчу, Левкой", "Сем[е|ё]нной, Ч[е|ё]рчу, Л[е|ё]вкой"),
        ("семенной, черчу, левкой", "семенной, черчу, левкой"),
        // Words of F038 with a variant in Zaliznyak or with a twin: a diminutive, an alloy, a participle, a mineral.
        ("безвесельный, пелесый, разметчик", "безв[е|ё]сельный, пел[е|ё]сый, разм[е|ё]тчик"),
        ("Темка, Алфер, Дарена, Сера", "Т[е|ё]мка, Алф[е|ё]р, Дар[е|ё]на, С[е|ё]ра"),
        ("темка, алфер, дарена, сера", "темка, алфер, дарена, сера"),
        // The lake and the ancient country are spelt with е; the reedy backwater and the noise-maker raise a question.
        ("Ильменем, ильменем, Шумер, шумер", "Ильменем, ильмен[е|ё]м, Шумер, шум[е|ё]р"),
    ];
    for (input, expected) in cases {
        assert_eq!(render(input, &all_ids()), *expected, "input: {input}");
    }
}

#[test]
fn corrected_types_of_older_entries() {
    // (input, expected rendering): words that a wrong type or prefix used to spoil (F031).
    let cases: &[(&str, &str)] = &[
        ("подземный, наземный, чернозёмный", "подземный, наземный, чернозёмный"),
        ("отрежет, отречется", "отрежет, отречётся"),
        ("чертеж, чертежа", "чертёж, чертежа"),
        ("летнее, летный, вертолетный", "летнее, л[е|ё]тный, вертолётный"),
        ("сожжена, зажжены, сожженный", "сожжена, зажжены, сожжённый"),
        ("рассмеется, смеет", "рассмеётся, смеет"),
        // «переплётен» of one entry and «переплетён» of another used to be added up to «переплётён».
        ("переплетен, переплетный, наметен", "переплетён, переплётный, наметён"),
        // Real words lost with those corrections: a comparative and the first part of a compound (F032).
        ("мимолетнее, двулетней", "мимолётнее, двулетней"),
        ("переплетно-брошюровочный", "переплётно-брошюровочный"),
        // Genitives that look like comparatives in -ей, and short forms without any comparative (F035).
        ("четвертей, шерстей, печеней, жеребей", "четвертей, шерстей, печеней, жеребей"),
        ("сам-четверт, вишнево-синий, червлена", "сам-четвёрт, вишнёво-синий, червлёна"),
        // Prefixes that made participles or past forms with a wrong ё.
        ("выкорчеван, выметан, подметен, остережена", "выкорчеван, выметан, подметён, остережена"),
        ("поналег, приотлег, наслег", "поналёг, приотлёг, наслег"),
        ("найденный, обретший, дешевейший", "найденный, обретший, дешевейший"),
    ];
    for (input, expected) in cases {
        assert_eq!(render(input, &all_ids()), *expected, "input: {input}");
    }
}

#[test]
fn participles_with_the_prefix_ne() {
    // (input, expected rendering): «не-» is added by the «не+…» rows of morphology.tsv, in the full forms only (F038).
    let cases: &[(&str, &str)] = &[
        ("непрощенный, неподключенными, незамерзшее", "непрощённый, неподключёнными, незамёрзшее"),
        ("некрученая, непокоренных", "некручёная, непокорённых"),
        // Where the participle itself is asked about, or coincides with an adjective once «не-» stands before it.
        ("несовершенный, непочтенный", "несоверш[е|ё]нный, непочт[е|ё]нный"),
        // The short forms belong to adjectives («неприли́чен», «незаме́тен»).
        ("неприличен, несложен, незаметен, невинен", "неприличен, несложен, незаметен, невинен"),
        // Adjectives whose stem looks like that of a participle.
        ("некоренные, нетленный, несравненный", "некоренные, нетленный, несравненный"),
    ];
    for (input, expected) in cases {
        assert_eq!(render(input, &all_ids()), *expected, "input: {input}");
    }
}

#[test]
fn compounds_with_three_and_four() {
    // (input, expected rendering): one rule covers all words with «трёх-» and «четырёх-», listed or not (F043).
    let cases: &[(&str, &str)] = &[
        ("трехротый, четырехрозеточный, четырехэкранный", "трёхротый, четырёхрозеточный, четырёхэкранный"),
        ("трехшаг, трехслойно, трехмерен, о трехстах", "трёхшаг, трёхслойно, трёхмерен, о трёхстах"),
        ("Трехротый, ЧЕТЫРЕХРОТЫЙ, двух- и трехротый", "Трёхротый, ЧЕТЫРЁХРОТЫЙ, двух- и трёхротый"),
        // After other numerals, and after each other.
        ("двадцатитрехкилограммовый, стотрехметровый", "двадцатитрёхкилограммовый, стотрёхметровый"),
        ("трехсотчетырехлитровый, трехчетырехдневный", "трёхсотчетырёхлитровый, трёхчетырёхдневный"),
        // A second ё is restored in the stems that the rule names.
        ("трехщеточный, тридцатичетырехколесный", "трёхщёточный, тридцатичетырёхколёсный"),
        ("четырехзвездник, трехозерный", "четырёхзвёздник, трёхозёрный"),
        ("трехперсток, трехрассеченные", "трёхпёрсток, трёхрассечённые"),
        ("трехзерный, трехзерновой", "трёхзёрный, трёхзерновой"),
        // The numerals themselves and the shortest words have entries of their own.
        ("трех, четырех, трехой", "трёх, четырёх, трёхой"),
        // Where «трех-» is not «три», the «е» dictionaries hold the word.
        ("Трехины, трехнотерии, трехманнитом", "Трехины, трехнотерии, трехманнитом"),
        ("Дэнни Трехо, Арне Трехолта, Трехлебовым", "Дэнни Трехо, Арне Трехолта, Трехлебовым"),
        ("в Трехонетове, Трехеви, Жана Трехета", "в Трехонетове, Трехеви, Жана Трехета"),
        // In these it is the second letter that is ё.
        ("Трехалево, Трехалевская волость, Трехейе", "Трехалёво, Трехалёвская волость, Трехёйе"),
        // Words and names that have both readings are asked about.
        ("трехвостка, Трехденево, Трехлетову", "тр[е|ё]хвостка, Тр[е|ё]хденево, Тр[е|ё]хлетову"),
    ];
    for (input, expected) in cases {
        assert_eq!(render(input, &all_ids()), *expected, "input: {input}");
    }
}

#[test]
fn derivatives_of_names_with_a_capital() {
    // (input, expected rendering): the dictionaries have these entries in lower case, but a capital is usual (F038).
    let cases: &[(&str, &str)] = &[
        ("Буденновка, буденновка", "Будённовка, будённовка"),
        ("Кельнский собор, кельнский", "Кёльнский собор, кёльнский"),
        ("Королевский, Рублевское", "Корол[е|ё]вский, Рубл[е|ё]вское"),
        // «Лёнин» is the possessive of «Лёня»: a word with two readings is asked about, however rare one of them is.
        ("Ленин, ленин", "Л[е|ё]нин, л[е|ё]нин"),
        // Names that are always spelt with е are not claimed by the derivatives.
        ("Киев, Одер, Ленинград", "Киев, Одер, Ленинград"),
    ];
    for (input, expected) in cases {
        assert_eq!(render(input, &all_ids()), *expected, "input: {input}");
    }
}

#[test]
fn surnames_and_their_adjectives() {
    // (input, expected rendering)
    let cases: &[(&str, &str)] = &[
        ("Курышев и курышевский", "Курыш[е|ё]в и курыш[е|ё]вский"),
        ("Озерников, Белозеров, белозеровская", "Оз[е|ё]рников, Белоз[е|ё]ров, белоз[е|ё]ровская"),
        // Some adjectives are certain although the surname is not.
        ("Хрущев, хрущевский", "Хрущ[е|ё]в, хрущёвский"),
        // Capitalised, it may be the surname; in lower case it is the plural of «ёршик».
        ("Ершиков, ершиков", "[Е|Ё]ршиков, ёршиков"),
        ("Недешевой, недешевой", "Нед[е|ё]ш[е|ё]вой, недешёвой"),
        // Names spelt with е are out of reach of the common words that look like them.
        ("Киев, Загреб, Тесла", "Киев, Загреб, Тесла"),
        // «Федо́р» is the genitive plural of «Федора»; the patronymic has no such twin.
        ("Федор, Федора, Федорович", "Ф[е|ё]дор, Ф[е|ё]дора, Фёдорович"),
    ];
    for (input, expected) in cases {
        assert_eq!(render(input, &all_ids()), *expected, "input: {input}");
    }
}

#[test]
fn hyphenated_words_and_their_parts() {
    // (input, expected rendering)
    let cases: &[(&str, &str)] = &[
        ("темно-синий, черно-желто-белого", "тёмно-синий, чёрно-жёлто-белого"),
        ("темным-темно, черным-черно", "темным-темно, черным-черно"),
        ("тепа, Гебекли-Тепе", "тёпа, Гебекли-Тепе"),
        ("в отеле, в мини-отеле", "в от[е|ё]ле, в мини-отеле"),
        ("чем-то, все-таки", "ч[е|ё]м-то, всё-таки"),
        ("трех-четырехэтажный, юбку-четырехклинку", "трёх-четырёхэтажный, юбку-четырёхклинку"),
        ("альма-матер, бизнес-вумен, Кабо-Верде", "альма-матер, бизнес-вумен, Кабо-Верде"),
    ];
    for (input, expected) in cases {
        assert_eq!(render(input, &all_ids()), *expected, "input: {input}");
    }
}

/// In `dict-proper-yo-ye.txt` the adjective of a surname stands on the line after it (Курышёв, курышёвский).
#[test]
fn adjectives_stand_next_to_their_surnames() {
    let names = RULES.iter().find(|rule| rule.file == "dict-proper-yo-ye.txt").expect("the ambiguous proper names");
    // The stem and the type of every entry, without headings, notes, and comments.
    let mut entries: Vec<(&str, &str)> = Vec::new();
    for line in names.contents.lines().filter(|line| !line.starts_with('#')) {
        if let Some((stem, rest)) = line.split_once('\t') {
            entries.push((stem, rest.split(['\t', ' ']).next().unwrap_or_default()));
        }
    }
    let mut pairs = 0;
    for (index, (surname, code)) in entries.iter().enumerate() {
        let adjective = format!("{}ск", surname.to_lowercase());
        if *code == "n_fam_ovevin" && entries.iter().any(|(stem, _)| *stem == adjective) {
            assert_eq!(entries[index + 1].0, adjective, "the line after {surname}");
            pairs += 1;
        }
    }
    assert!(pairs > 1500, "only {pairs} pairs");
}

/// Words with the same base, type, and note share one line, which lists their prefixes and first parts: a second line
/// means that a word was added without a look at the older ones.
#[test]
fn a_base_stands_once_under_its_type() {
    assert_eq!(base_of("(вы|(по)?на)?дёргива"), "дёргива");
    assert_eq!(base_of("(мино|пуле)мётик"), "мётик");
    assert_eq!(base_of("темнё(хо|ше)н"), "темнё(хо|ше)н");

    let mut repeated = Vec::new();
    for rule in RULES {
        let mut known = BTreeSet::new();
        for line in rule.contents.lines().filter(|line| !line.starts_with('#')) {
            // A line without a type is a whole word or an irregular pattern, not a base.
            let entry = line.split(" #").next().unwrap_or_default().trim_end();
            let Some((stem, type_and_note)) = entry.split_once('\t') else { continue };
            if !known.insert((base_of(stem), type_and_note)) {
                repeated.push(format!("{}: {stem} {type_and_note}", rule.file));
            }
        }
    }
    assert!(repeated.is_empty(), "add the prefixes to the older line with this base:\n{}", repeated.join("\n"));
}

/// A stem stops where its ending begins: `блёстк` with a type that adds «ка» compiles, but it matches «блёсткка» and no
/// word at all, which nothing else would report.
#[test]
fn a_stem_stops_where_its_ending_begins() {
    assert!(repeats_its_ending("блёстк", "ка"));
    assert!(repeats_its_ending("речён", "ённый"));
    assert!(!repeats_its_ending("дёрган", "ный"));
    assert!(!repeats_its_ending("строени", "и"));

    let mut endings = BTreeMap::new();
    for line in MORPHOLOGY.lines().skip(1).filter(|line| !line.is_empty() && !line.starts_with('#')) {
        let fields: Vec<&str> = line.split('\t').collect();
        endings.insert(fields[0], forms(fields[1]));
    }

    let mut overlong = Vec::new();
    for rule in RULES {
        for line in rule.contents.lines().filter(|line| !line.starts_with('#')) {
            let entry = line.split(" #").next().unwrap_or_default().trim_end();
            let mut fields = entry.split('\t');
            let (Some(stem), Some(code)) = (fields.next(), fields.next()) else { continue };
            let Some(endings) = endings.get(code) else { continue };
            // The forms of an open pattern such as «см[её]танн?[а-яё]*» cannot be listed.
            if stem.contains(['*', '+']) {
                continue;
            }
            // A dot in a stem stands for a second, certain ё.
            let stem_forms = forms(&stem.replace('.', "ё"));
            if stem_forms.iter().any(|stem| endings.iter().any(|ending| repeats_its_ending(stem, ending))) {
                overlong.push(format!("{}: {stem} {code}", rule.file));
            }
        }
    }
    assert!(overlong.is_empty(), "cut the letters that the type adds from these stems:\n{}", overlong.join("\n"));
}

/// Whether a stem ends with the first letters of its ending. Where the two meet, Russian has a double letter in three
/// cases only: «нн» after a vowel («дёрган-ный»), and «ее» and «ии» after a consonant («коле-е», «строени-и»).
fn repeats_its_ending(stem: &str, ending: &str) -> bool {
    let mut letters = stem.chars().rev();
    let (Some(last), Some(next)) = (letters.next(), ending.chars().next()) else { return false };
    if last != next {
        // The suffix of participles twice: «речён-ённый».
        return stem.ends_with("ён") && ending.starts_with("ён");
    }
    let after_vowel = letters.next().is_some_and(|letter| "аеёиоуыэюя".contains(letter));
    match last {
        'н' => !after_vowel,
        'е' | 'и' => after_vowel,
        _ => true,
    }
}

/// The part of a stem that follows its first group of alternatives; a stem without such a group is its own base.
fn base_of(stem: &str) -> &str {
    if !stem.starts_with('(') {
        return stem;
    }
    let mut depth = 0;
    for (position, sign) in stem.char_indices() {
        match sign {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            let rest = &stem[position + 1..];
            return rest.strip_prefix('?').unwrap_or(rest);
        }
    }
    stem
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
        ("ядрёнеет, ядрёный", "ядренеет, ядрёный", "ядрёнеет, ядрёный"),
        // Correct ё stays; a missing one is restored either way.
        ("ещё вертолёт, ещё вертолет", "ещё вертолёт, ещё вертолёт", "ещё вертолёт, ещё вертолёт"),
        // An ambiguous word already written with ё is asked about.
        ("мёл", "м[е|ё]л", "мёл"),
        // It prevails over the «е» dictionaries too: «усёнки» is asked about, but only «усенка» is right.
        ("усёнки, усёнка", "ус[е|ё]нки, усенка", "усёнки, усёнка"),
        // A misplaced ё in a known word.
        ("вёртолет", "в[е|ё]ртолёт", "вёртолет"),
        // The exceptions to the rule for «трёх-»: a name is put right, a word that the rule covers is asked about.
        ("Дэнни Трёхо, трёхнотерии", "Дэнни Трехо, тр[е|ё]хнотерии", "Дэнни Трёхо, трёхнотерии"),
        ("трёхщёточный, четырёхрозеточный", "трёхщёточный, четырёхрозеточный", "трёхщёточный, четырёхрозеточный"),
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
        // Left apart, «лет» is a word of its own («десять лет»).
        ("Верто- лет и само- лет", "Верто- лёт и само- лёт", "Верто- л[е|ё]т и само- л[е|ё]т", 2),
        // Not in the dictionaries, but a broken word all the same: the interface suggests the reflower.
        ("перене- сённый вертолёт", "перене- сённый вертолёт", "перене- сённый вертолёт", 1),
        // A hanging hyphen before a conjunction is no break.
        ("двух- и трёхэтажный", "двух- и трёхэтажный", "двух- и трёхэтажный", 0),
        ("верто- лёт", "верто- лёт", "верто- л[е|ё]т", 1),
    ];
    for (input, joined, apart, count) in cases {
        assert_eq!(render(input, &all_ids()), *joined, "input: {input}");
        assert_eq!(render(input, &without(BROKEN_WORDS.id)), *apart, "input without the setting: {input}");
        assert_eq!(book().examine(input, &all_ids(), &[]).broken_words, *count, "input: {input}");
    }
}

/// A word with a stress mark stays as written: cut at the mark, «нагнета́л» would become «нагнёта́л». The mark may also
/// stand in the second half of a compound, so «трехэта́жный» keeps its «е» as well.
#[test]
fn words_with_a_stress_mark() {
    let unchanged = [
        "нагнета́л", "чье́й", "пролете́вшим", "голго́чет", "извести́те", "ре́зчике", "ВСЕ́", "звони´те", "трехэта́жный",
        "вечеркá", "уединéнный", // an accented Latin letter
        "че́м-нибу́дь", "темным-темно́", // both parts marked; an «е» entry for the whole word
    ];
    for word in unchanged {
        assert_eq!(render(word, &all_ids()), word);
    }
    // The unmarked part of a hyphenated word and the neighbours are restored or asked about as usual.
    let restored = [
        ("взлетно-поса́дочная", "взлётно-поса́дочная"),
        ("черно-бе́лый, черно-бéлый", "ч[е|ё]рно-бе́лый, ч[е|ё]рно-бéлый"),
        ("чье́й самолет", "чье́й самолёт"),
    ];
    for (input, expected) in restored {
        assert_eq!(render(input, &all_ids()), expected);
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

/// All strings that a pattern matches. The dictionaries write patterns with letters, classes without ranges, groups,
/// alternatives, and «?», so the list is finite; other signs are refused, since the count would be wrong.
fn forms(pattern: &str) -> BTreeSet<String> {
    assert!(!pattern.contains(['*', '+', '{', '.', '\\', '^', '$']), "cannot list the forms of {pattern}");
    alternatives(&mut pattern.chars().peekable())
}

/// Reads the alternatives of one group, up to its closing bracket or the end of the pattern.
fn alternatives(pattern: &mut Peekable<Chars>) -> BTreeSet<String> {
    let mut finished = BTreeSet::new();
    let mut branch = BTreeSet::from([String::new()]);
    while let Some(sign) = pattern.next() {
        // What can stand in this place: the strings of a group, the letters of a class, or a single letter.
        let mut options = match sign {
            ')' => break,
            '|' => {
                finished.append(&mut branch);
                branch.insert(String::new());
                continue;
            }
            '(' => alternatives(pattern),
            '[' => pattern.by_ref().take_while(|letter| *letter != ']').map(String::from).collect(),
            letter => BTreeSet::from([letter.to_string()]),
        };
        if pattern.next_if_eq(&'?').is_some() {
            options.insert(String::new());
        }
        let mut longer = BTreeSet::new();
        for start in &branch {
            for end in &options {
                longer.insert(format!("{start}{end}"));
            }
        }
        branch = longer;
    }
    finished.append(&mut branch);
    finished
}

/// The fifth column of `morphology.tsv` is quoted in public, so it must follow every change of a pattern.
#[test]
fn the_table_states_how_many_forms_each_pattern_matches() {
    // The ten forms of «амёба», among them the one without an ending, which two of the «?» allow.
    let listed = ["", "а", "ам", "ами", "ах", "е", "ой", "ою", "у", "ы"];
    assert!(forms("(а(ми?|х)?|[уеы]|о[йю])?").iter().eq(listed));
    // A string that two alternatives produce counts once.
    assert!(forms("(а|ам?)и?").iter().eq(["а", "аи", "ам", "ами"]));

    let mut wrong = Vec::new();
    for line in MORPHOLOGY.lines().skip(1).filter(|line| !line.is_empty() && !line.starts_with('#')) {
        let fields: Vec<&str> = line.split('\t').collect();
        let count = forms(fields[1]).len().to_string();
        if fields.get(4) != Some(&count.as_str()) {
            wrong.push(format!("{}: {count}, not {:?}", fields[0], fields.get(4)));
        }
    }
    assert!(wrong.is_empty(), "numbers to correct in the column «forms» of morphology.tsv:\n{}", wrong.join("\n"));
}

/// Prints the size of the dictionaries of ё, which the page quotes (`about.size` in web/i18n/): the patterns and the
/// words, as typed without the dots, that they match.
/// Run with `cargo test --test dictionaries -- --ignored --nocapture totals`.
#[test]
#[ignore]
fn totals() {
    let morphology = Morphology::parse(MORPHOLOGY, &mut Vec::new());
    let (mut patterns, mut endless) = (0, 0);
    let (mut words, mut words_once) = (BTreeSet::new(), BTreeSet::new());
    for rule in RULES.iter().filter(|rule| rule.kind != RuleKind::ObligatoryYe) {
        for entry in parse_dictionary(rule.file, rule.contents, &morphology, false, true, &mut Vec::new()) {
            patterns += 1;
            // What «жёлто-[а-яё-]+» matches cannot be counted.
            if entry.pattern.contains(['*', '+']) {
                endless += 1;
                continue;
            }
            // Back from the finished pattern to plain groups and ё; a dot in a stem stands for a second, certain ё.
            let mut pattern = entry.pattern.replace(['^', '$'], "").replace("(?:", "(").replace('.', "ё");
            for number in 1..=entry.targets {
                pattern = pattern.replace(&format!("(?P<yo{number}>[её])"), "ё");
                pattern = pattern.replace(&format!("(?P<yo{number}>[ЕЁ])"), "Ё");
            }
            let entry_forms = forms(&pattern);
            for form in entry_forms.iter().filter(|form| form.contains(['ё', 'Ё'])) {
                let word = form.replace('ё', "е").replace('Ё', "Е");
                // The patterns of verbs accept «-ся» and «-сь» after any ending, though only one of the two is Russian.
                let twin = form.strip_suffix("сь").map(|start| format!("{start}ся"));
                if !twin.is_some_and(|twin| entry_forms.contains(&twin)) {
                    words_once.insert(word.clone());
                }
                words.insert(word);
            }
        }
    }
    println!("{patterns} patterns, {endless} of them without an end and left out of the count");
    println!("{} words; {} if «-ся» and «-сь» count once", words.len(), words_once.len());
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
