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
| `web/index.html`, `web/style.css` | Layout, static interface strings, annotation colours. |
| `web/app.js` | Loads the module, builds rule checkboxes, wires buttons to session methods, renders segments as spans. |
| `deploy.sh` | Tests, release build, `wasm-bindgen`, optional `wasm-opt`, assembly of `dist/`, SFTP upload with `lftp`. |

Dependencies point strictly downwards: `web` → `session` → `engine` → `rules`. Everything except `web` is plain
native Rust and is tested with `cargo test`.

## Rule format

Each pattern is compiled case-insensitively and must contain one named group `(?P<target>е)` enclosing the single
letter to be restored. The engine changes only that letter, preserving case (е → ё, Е → Ё). Rules are applied in
table order; a match overlapping a stretch claimed by an earlier rule is discarded.

Rule kinds: `ObligatoryYo` (applied automatically) and `Ambiguous` (presented to the user). Obligatory е and proper
names are not yet represented.

## Data flow

1. Page load: `app.js` calls `init()`, then `new WebEngine()`, which compiles all rules. Rule checkboxes are generated
   from `engine.rules()`.
2. «Ёфицировать»: `app.js` reads the input text, the checked rule ids, and the ambiguity mode, and calls
   `engine.process(...)`, which returns a `WebSession`.
3. `Session::start` obtains sorted, non-overlapping `Candidate`s from the engine, marks obligatory ones `Automatic`
   and ambiguous ones `Pending` (or `Skipped` if asking is disabled).
4. Each decision button calls one session method; every action is recorded for «Отменить последнюю».
5. After every action `app.js` calls `session.segments()` and redraws the output pane; each segment's mark is used as
   its CSS class. Copying from the output yields plain text.

## Known limitations

* One regex pass per enabled rule. A large dictionary will need a candidate-selection stage (e.g. a `RegexSet`
  pre-filter) before per-rule matching.
* The rules are compiled into the binary; loading the external dictionary files is not yet implemented.
