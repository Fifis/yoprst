# Architecture of «Ёпрст»

The application is a static website: an HTML page, a stylesheet, a small interface script, and a WebAssembly module
compiled from Rust. Nothing runs on the server; no text leaves the browser.

## Modules

| File | Responsibility |
|---|---|
| `src/rules.rs` | Linguistic data: the ordered rule table (`RULES`), each rule with id, title, hover description, kind, default state, and pattern. |
| `src/engine.rs` | Compiles all rules once (`RuleBook::compile_all`) and finds candidates in a text (`RuleBook::find_candidates`). |
| `src/session.rs` | Interactive resolution: decisions per candidate, «Всегда …» grouping, undo, abort, plain-text output, annotated segments. |
| `src/web.rs` | `wasm-bindgen` façade (`WebEngine`, `WebSession`); compiled only for `wasm32`. No linguistic logic. |
| `web/index.html`, `web/app.css` | Layout, static interface strings, annotation colours; Trunk directives and the footer with the build stamp. |
| `web/app.js` | Loads the module, builds rule checkboxes, wires buttons to session methods, renders segments as spans, the summary (question or final counts, rules that put ё), and the journal. |
| `web/shared/`, `tools/shared/` | Files common to the triad, copied from `reconciler/shared/` by `sync-shared.sh`: dark theme `triad.css`, `.htaccess` (MIME type, caching), `wasm-ready.js` (waits for Trunk's loader), build-stamp hook, shared release procedure. Not edited here. |
| `Trunk.toml`, `deploy.sh` | Trunk builds `dist/` (pinned `wasm-bindgen` and `wasm-opt`, content hashes); `deploy.sh` runs the shared procedure: tests, `trunk build --release`, SFTP mirror with `lftp`. |

Dependencies point strictly downwards: `web` → `session` → `engine` → `rules`. Everything except `web` is plain
native Rust and is tested with `cargo test`.

## Rule format

Each pattern is compiled case-insensitively and must contain one named group `(?P<target>е)` enclosing the single
letter to be restored. The engine changes only that letter, preserving case (е → ё, Е → Ё). Rules are applied in
table order; a match overlapping a stretch claimed by an earlier rule is discarded.

Rule kinds: `ObligatoryYo` (applied automatically) and `Ambiguous` (presented to the user). Obligatory е and proper
names are not yet represented.

## Data flow

1. Page load: `app.js` waits for the module (`wasmReady()`), then calls `new WebEngine()`, which compiles all rules.
   Rule checkboxes are generated from `engine.rules()`; the journal records the loading time.
2. «Ёфицировать» or Ctrl+Enter in the input: `app.js` reads the input text, the checked rule ids, and the ambiguity mode, and calls
   `engine.process(...)`, which returns a `WebSession`.
3. `Session::start` obtains sorted, non-overlapping `Candidate`s from the engine, marks obligatory ones `Automatic`
   and ambiguous ones `Pending` (or `Skipped` if asking is disabled).
4. Each decision button calls one session method; every action is recorded for «Отменить последнюю».
5. After every action `app.js` calls `session.segments()` and redraws the output pane; each segment's mark is used as
   its CSS class. The summary shows the current question or the final counts, then `session.applied_by_rule()`: how
   many ё each rule has put so far. Copying (a selection, or the whole result by «Копировать») yields plain text.
6. Edits of the input and option changes never recompute: they mark the output stale until the next «Ёфицировать».

## Known limitations

* One regex pass per enabled rule. A large dictionary will need a candidate-selection stage (e.g. a `RegexSet`
  pre-filter) before per-rule matching.
* The rules are compiled into the binary; loading the external dictionary files is not yet implemented.
