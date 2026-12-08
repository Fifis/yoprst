# Architecture of «Ёпрст»

The application is a static website: an HTML page, a stylesheet, a small interface script, and a WebAssembly module
compiled from Rust. Nothing runs on the server; no text leaves the browser.

## Modules

| File | Responsibility |
|---|---|
| `src/rules.rs` | Linguistic data: the rule groups (`RULES`), one per stem dictionary of `dictionary/` embedded with `include_str!` (id, title, hover description, kind, proper names or not, default state); the words-in-capitals setting `ALL_CAPS`; `morphology.tsv` as `MORPHOLOGY`; a small rule table for unit tests. |
| `src/dictionary.rs` | Parses `morphology.tsv` and the stem dictionaries (`stem⇥code⇥note`, comments, blank lines), glues stem and ending, turns each ё and each manual `[её]` into `(?P<yoN>[её])`, other groups into `(?:…)`, and anchors `^(?:…)$`. Malformed lines become warnings. |
| `src/markup.rs` | The page's `Format` (plain text or Markdown) and `protected_spans`: in Markdown, front matter, fenced and indented code, code spans, link destinations, autolinks and bare addresses, reference and footnote labels, and HTML tags. |
| `src/engine.rs` | Compiles the entries once (`RuleBook::compile_all`) into two `RegexSet`s, common words and proper names; individual regexes are compiled lazily. `RuleBook::find_candidates` cuts the text into words and their hyphen-separated runs, matches common words in lower case and proper names as written (words in capitals also title-cased and lower-cased), and returns one candidate per letter е, ambiguous if any claiming entry is, outside the protected spans. |
| `src/session.rs` | Interactive resolution: decisions per candidate, «Всегда …» grouping, undo, abort, plain-text output, annotated segments. |
| `src/web.rs` | `wasm-bindgen` façade (`WebEngine`, `WebSession`); compiled only for `wasm32`. No linguistic logic. |
| `web/index.html`, `web/app.css` | Template of the language pages: layout with `{{key}}` placeholders, annotation colours; Trunk directives and the footer with the build stamp. |
| `web/i18n/` | `site.json` (slug, address, locales ru, uk, en, fr; default ru) and one catalogue per locale: page strings and the runtime messages (`msg.*`). The build writes `yoprst-<locale>.html` from the template and turns `index.html` into the International page (English interface, every rule kept). |
| `web/app.js` | Loads the module, builds rule checkboxes, wires buttons to session methods, renders segments as spans, the summary (question or final counts, rules that put ё), and the journal; messages through `t()`. Rule titles and descriptions stay Russian. |
| `web/shared/`, `tools/shared/` | Files common to the triad, copied from `reconciler/shared/` by `sync-shared.sh`: dark theme `triad.css`, `.htaccess` (MIME type, caching, language redirect of the bare address), `wasm-ready.js` (waits for Trunk's loader), `i18n.js` (messages, language links), shared catalogues `i18n/`, build-stamp hook with the page generator `localise.py` (Google Analytics in release builds), shared release procedure. Not edited here. |
| `Trunk.toml`, `deploy.sh` | Trunk builds `dist/` (pinned `wasm-bindgen` and `wasm-opt`, content hashes); `deploy.sh` runs the shared procedure: tests, `trunk build --release`, SFTP mirror with `lftp`. |

Dependencies point strictly downwards: `web` → `session` → `engine` → `dictionary`, `rules`, with `session` also using `markup`. Everything except `web` is plain
native Rust and is tested with `cargo test`.

## Rule format

Each pattern is compiled case-insensitively and must contain one named group `(?P<target>е)` enclosing the single
letter to be restored. The engine changes only that letter, preserving case (е → ё, Е → Ё). Rules are applied in
table order; a match overlapping a stretch claimed by an earlier rule is discarded.

Rule kinds: `ObligatoryYo` (applied automatically) and `Ambiguous` (presented to the user). Obligatory е and proper
names are not yet represented.

## Data flow

1. Page load: `app.js` waits for the module (`wasmReady()`), then calls `new WebEngine()`, which parses the embedded
   dictionaries and compiles the two sets (about 1.6 s in the browser). Checkboxes are generated from `engine.rules()`:
   the four rule groups and the words-in-capitals setting; the journal records the loading time and lists the skipped
   dictionary lines (`engine.warnings()`).
2. «Ёфицировать» or Ctrl+Enter in the input: `app.js` reads the input text, the checked rule ids, the ambiguity mode, and
   the format, and calls `engine.process(...)`, which returns a `WebSession`. The input and output format radios move
   together, since ё restoration converts nothing between formats.
3. `Session::start` asks `markup::protected_spans` what the format protects, then obtains sorted `Candidate`s, one
   per letter, from the engine outside those spans, marks obligatory ones `Automatic`
   and ambiguous ones `Pending` (or `Skipped` if asking is disabled).
4. Each decision button calls one session method; every action is recorded for «Отменить последнюю».
5. After every action `app.js` calls `session.segments()` and redraws the output pane; each segment's mark is used as
   its CSS class; a word with several ambiguous letters is cut so that each letter keeps its mark. The summary shows the current question or the final counts, then `session.applied_by_rule()`: how
   many ё each rule has put so far. Copying (a selection, or the whole result by «Копировать») yields plain text.
6. Edits of the input and option changes never recompute: they mark the output stale until the next «Ёфицировать».

## Known limitations

* Entries matching across a space (`сам[- ]сём`) are found only in their hyphenated form, since words are cut at
  spaces.
* `dict-ye.txt`, `dict-proper-ye.txt` (de-ёfication), `dict-mistakes.txt`, and `dict-yo-partial.txt` are not used yet.
* A lower-case entry of a proper-name dictionary (`пугачёвщин`) does not match a capitalised word (owner's decision
  pending).
* Each set keeps a lazy-automaton cache of up to 16 MiB (`SET_CACHE_BYTES`); the default 2 MiB made matching a
  hundred times slower.
