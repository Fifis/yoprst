# Architecture of «Ёпрст»

The application is a static website: an HTML page, a stylesheet, a small interface script, and a WebAssembly module
compiled from Rust. Nothing runs on the server; no text leaves the browser.

## Modules

| File | Responsibility |
|---|---|
| `src/rules.rs` | Linguistic data: the rule groups (`RULES`), one per stem dictionary of `dictionary/` embedded with `include_str!` (id, title, hover description, kind, proper names or not, default state); the settings (`SETTINGS`: check of written ё `CHECK_YO`, broken words `BROKEN_WORDS`, confirmation of proper names `CONFIRM_PROPER`, words in capitals `ALL_CAPS`), switched like rule groups; `morphology.tsv` as `MORPHOLOGY`; a small rule table for unit tests. |
| `src/dictionary.rs` | Parses `morphology.tsv` and the stem dictionaries (`stem⇥code⇥note`, comments, blank lines), glues stem and ending (and, for a code that the table also lists with «не+» before it, «не», stem, and that ending), turns each ё and each manual `[её]` into `(?P<yoN>[её])`, other groups into `(?:…)`, and anchors `^(?:…)$`. Malformed lines become warnings. The last column of the table, the number of forms, is for readers only; `tests/dictionaries.rs` checks it. |
| `src/formats.rs` | The four formats (plain text, Markdown, HTML, LaTeX): `markup_spans` of HTML and LaTeX, and the conversion of the result between formats (`convert`, `convert_pieces`). Shared verbatim with the reflower, adapted from ШиК. |
| `src/markup.rs` | The page's `Format` (from `formats`) and `protected_spans`: in HTML and LaTeX those of `formats::markup_spans`; in Markdown, front matter, fenced and indented code, code spans, link destinations, autolinks and bare addresses, reference and footnote labels, and HTML tags; in every format, words with a stress mark, in whatever notation the format has for it (`stressed_word`). |
| `src/engine.rs` | Compiles the entries once (`RuleBook::compile_all`) into two `RegexSet`s, common words and proper names; individual regexes are compiled lazily. `RuleBook::examine` cuts the text into words and their hyphen-separated runs (joining words broken by a hyphen and spaces), matches common words in lower case and proper names as written (words in capitals also title-cased and lower-cased; with the check of written ё also read with е), collects the claims of the entries on each letter е or ё outside the protected spans (see «Which entry prevails»), and resolves them into one candidate per letter (`ObligatoryYo`, `ObligatoryYe`, or `Ambiguous`), with the number of broken words; `find_candidates` returns the candidates alone. |
| `src/session.rs` | Interactive resolution: decisions per candidate, «Всегда …» grouping, undo, abort, plain-text output, annotated segments. |
| `src/web.rs` | `wasm-bindgen` façade (`WebEngine`, `WebSession`); compiled only for `wasm32`. No linguistic logic. |
| `web/index.html`, `web/app.css` | Template of the language pages: layout with `{{key}}` placeholders, annotation colours; Trunk directives and the footer with the build stamp. |
| `web/i18n/` | `site.json` (slug, address, locales ru, uk, en, fr; default ru) and one catalogue per locale: page strings and the runtime messages (`msg.*`). The build writes `yoprst-<locale>.html` from the template and turns `index.html` into the International page (English interface, every rule kept). |
| `web/app.js` | Loads the module, builds rule checkboxes, wires buttons to session methods, renders segments as spans, links the scrolling of the two panes (`shared/scroll.js`, in proportion; the input follows the output to each ambiguous word), the summary (question or final counts, rules that changed letters, a link to the reflower if broken words were found), and the journal; messages through `t()`. Rule titles and descriptions stay Russian. |
| `web/shared/`, `tools/shared/` | Files common to the triad, copied from `reconciler/shared/` by `sync-shared.sh`: dark theme `triad.css`, `.htaccess` (MIME type, caching, language redirect of the bare address), `wasm-ready.js` (waits for Trunk's loader), `i18n.js` (messages, language links), build-stamp hook with the page generator `localise.py` (Google Analytics in release builds), shared release procedure. Not edited here. |
| `Trunk.toml`, `deploy.sh` | Trunk builds `dist/` (pinned `wasm-bindgen` and `wasm-opt`, content hashes); `deploy.sh` runs the shared procedure: tests, `trunk build --release`, SFTP mirror with `lftp`. |

Dependencies point strictly downwards: `web` → `session` → `engine` → `dictionary`, `rules`, with `session` also using `markup`, which uses `formats`; `web` converts the output through `formats`. Everything except `web` is plain
native Rust and is tested with `cargo test`.

## Rule format

Each pattern is compiled case-insensitively and must contain one named group `(?P<target>е)` enclosing the single
letter to be restored. The engine changes only that letter, preserving case (е → ё, Е → Ё). The order of the rule table
does not matter: the entries claim letters, and the claims are weighed afterwards.

Rule kinds: `ObligatoryYo` (ё applied automatically), `ObligatoryYe` (a written ё turned into е automatically, only
with the check of written ё), and `Ambiguous` (presented to the user). Every entry claims each of its letters: ё for
`ObligatoryYo`, е for `ObligatoryYe`, either for `Ambiguous`; a written ё matched only by an entry that puts it elsewhere
in the word is *misplaced*. A letter with an ambiguous claim, or with claims for both letters, is ambiguous; with
`CONFIRM_PROPER`, so is every letter claimed by a proper-name entry.

### Which entry prevails

An obligatory entry carries one full Zaliznyak type, even if some of its forms coincide with other words: «беречь» is
`о?бер` with `v_8b/b, ё_g`, although its «берёг» looks like «берег». The coinciding forms stand in an ambiguous
dictionary, and nothing is cut out of the obligatory pattern by hand. Four rules make this safe:

1. **Ambiguous before obligatory.** One ambiguous claim makes the letter ambiguous, whatever the obligatory entries say.
   The «е» dictionaries are no exception: «усёнки» is asked about, although `dict-ye.txt` holds «усенок».
2. **A disabled ambiguous group keeps its words.** Nobody is asked, but the letters are *reserved*: obligatory entries
   of the same sort (common words or proper names) leave them as written, so «берег» does not become «берёг». The sorts
   are kept apart, or the surname «Тёплых» would hold back the adjective «тёплых».
3. **A word spelt with е is not the one that looks like it.** The names of `dict-proper-ye.txt` («Киев») are out of
   reach of the obligatory common entries («киёв»), and so are the common words of `dict-ye.txt` («трехнотерии», against
   the open entry for «трёх-»), whether or not their group is enabled.
4. **The whole before its parts.** The runs of a hyphenated word are examined from the longest to the shortest, and a
   letter claimed by a longer run is closed to shorter ones: «тёмно-синий» is certain although «темно» is ambiguous, and
   «темным-темно» keeps its е although «тёмным» is certain. The entries of the «е» dictionaries hold their letters in
   the same way («хай-тек» against «тёк»), whether or not their group is enabled.

Four consequences for whoever edits the dictionaries:

* An ambiguous line must not be deleted as superfluous because an obligatory entry covers the same word: it is the
  ambiguous line that prevents a silent ё.
* In an ambiguous line every «ё» is a question. A certain ё of the same word is therefore written as a dot
  (`ж[её]лтощ.к`), and an obligatory entry must supply it (`желтощёк`); otherwise that letter is silently left as е.
* A lower-case entry of a proper-name dictionary (`королёвск`, `пугачёвщин`) also matches a capitalised word
  («Королёвский район»), whereas a capitalised entry (`Тём`) never matches a lower-case word. A new name should be tried
  at the beginning of a sentence: «Дарена» may also be a participle; then the name belongs to `dict-proper-yo-ye.txt`.
* One open entry of `dict-yo.txt` covers every word that begins with «трёх-» or «четырёх-», so a compound needs no line
  of its own. Only a stem with a second ё must be added to those that the entry lists («трёхщёточный»), and a word whose
  «трех-» is not the numeral to the «е» dictionaries («трехнотерии», «Трехолт»).

Besides, a base stands once under its type: a new prefix or first part goes into the group of the line that already has
the base (`(само|верто)лёт`), and a test refuses a second line with the same base, type, and note. Words that merely
look alike stay apart («разбережён» is from «бередить», «сбережён» from «беречь»), and so does a word whose own family
stands together («подъёмщик» is next to «подъём», not among «приёмщик» and «заёмщик»). A stem, for its part, stops
where its ending begins, and another test refuses it if it does not: `блёстк` with a type that adds «ка» matches only
«блёсткка».

## Data flow

1. Page load: `app.js` waits for the module (`wasmReady()`), then calls `new WebEngine()`, which parses the embedded
   dictionaries and compiles the two sets (about 2.5 s in the browser). Checkboxes are generated from `engine.rules()`:
   the six rule groups and the four settings; the journal records the loading time and lists the skipped
   dictionary lines (`engine.warnings()`).
2. «Ёфицировать» or Ctrl+Enter in the input: `app.js` reads the input text, the checked rule ids, the ambiguity mode, and
   the input format, and calls `engine.process(...)`, which returns a `WebSession`. A change of the input format
   processes afresh at once (if there is text); a change of the output format only redraws.
3. `Session::start` asks `markup::protected_spans` which parts are markup or stressed words, then obtains sorted
   `Candidate`s, one per letter, from the engine outside those spans, marks obligatory ones `Automatic`
   and ambiguous ones `Pending` (or `Skipped` if asking is disabled).
4. Each decision button calls one session method; every action is recorded for «Отменить последнюю».
5. After every action `app.js` calls `session.segments(outputFormat)`, which converts each segment to the output
   format, and redraws the output pane; each segment's mark is used as
   its CSS class; a word with several ambiguous letters is cut so that each letter keeps its mark. The summary shows the current question or the final counts, then `session.applied_by_rule()`: how
   many letters each rule has changed so far, and, if `session.broken_words()` is not zero, a link to the reflower.
   The legend under the decision buttons names each annotation colour. Copying (a selection, or the whole result by «Копировать») yields plain text.
6. Edits of the input and option changes (other than the formats) never recompute: they mark the output stale until the next «Ёфицировать».

## Known limitations

* Entries matching across a space (`сам[- ]сём`) are found only in their hyphenated form, since words are cut at
  spaces.
* `dict-mistakes.txt` and `dict-yo-partial.txt` are not used yet.
* A broken word is recognised only when a hyphen is followed by ordinary spaces; a hyphen at the end of a line is left
  to the reflower. A hyphen and spaces before «и», «или», «либо» are a hanging hyphen («двух- и трёхэтажный»), not a
  break.
* A word with a stress mark is left as written, so «трехэта́жный» keeps its «е», although the mark says nothing about it.
  In a hyphenated word only the marked part is left alone («взлетно-поса́дочная» → «взлётно-поса́дочная»). An apostrophe
  («нагнета'л») or a vowel in bold type is not taken for a stress mark and still cuts the word.
* Each set may compile to 32 MiB (`SET_SIZE_BYTES`); the default 10 MiB refuses the common words, which need 18.5 MiB.
  Its lazy-automaton cache may grow to 32 MiB (`SET_CACHE_BYTES`); the default 2 MiB made matching a hundred times
  slower. Both have to grow with the dictionary: when they are too small, compilation fails or matching slows down.
