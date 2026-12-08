# Glossary

**Rule** (rule group) — one stem dictionary of `dictionary/` with its kind, title, and hover description
(`src/rules.rs`); the interface enables or disables it as a whole, so proper names can be switched off independently.

**Rule table** — the list of rule groups (`RULES`). Order does not decide between them: a letter claimed by an
obligatory and an ambiguous entry alike is ambiguous.

**Entry** — one usable line of a stem dictionary, `stem⇥code⇥note`, turned into an anchored pattern (`dictionary::Entry`).

**Declension code** — the label after the stem (`adj_1a`, `n_d2_m_1a`, `v_irr`): the key of an ending regex in
`morphology.tsv`, appended to the stem. No code, or an empty ending, means the stem is a whole word.

**Rule book** — the parsed and compiled form of all rule groups (`RuleBook`), built once at page load.

**Target group** — a numbered named group `(?P<yoN>[её])` made from each ё (and each manual `[её]`) of an entry.

**Target letter** — the е/Е captured by a target group; the only kind of character the engine changes.

**Span** — a word (letters joined by single hyphens) or a run of its hyphen-separated parts; the unit an entry must
match whole.

**Words in capitals** — a span of at least two letters with none in lower case; processed only when the setting
«Слова ЗАГЛАВНЫМИ» (`ALL_CAPS`) is on, as lower case and, for proper names, also title-cased.

**Candidate** — one target letter found in the text, with its rule group, kind, entry note, matched span, and word.

**Protected span** — a stretch of the text that keeps its letters whatever the rules say (`markup::protected_spans`):
in Markdown, code, addresses, reference labels, and HTML tags. A rule match inside one, or across its edge, is
discarded. Plain text has none.

**Obligatory ё** — rule kind `ObligatoryYo`: the ё spelling is the only correct one; applied without asking.

**Ambiguous case** — rule kind `Ambiguous`: both е and ё produce real words (все/всё); the user decides.

**Session** — one processing run started by «Ёфицировать»: the candidates, their decisions, and the undo history.

**Decision** — the state of a candidate: `Automatic`, `Pending`, `ChosenYo`, `ChosenYe`, or `Skipped`.

**Current candidate** — the first pending candidate, about which the user is being asked.

**Grouping key** — rule group, lower-cased matched span, and position of the letter in it; candidates with equal keys
are treated alike by «Всегда Е/Ё».

**Segment** — a stretch of output text with a display mark (`plain`, `automatic`, `chosen-yo`, `chosen-ye`, `pending`,
`current`, `skipped`), rendered as a CSS class.

**Ambiguity mode** — interface option: «Спрашивать» (ask about each ambiguous case) or «Оставлять Е» (leave е and
only highlight).

**Summary** (сводка) — the block under the buttons: the current question, or the final counts, and the rules that have
put ё so far with their counts (`Session::applied_by_rule`).

**Journal** (журнал) — the timestamped log at the foot of the page (shared `journal.js`): loading, processing, copying,
and their timings; never the text itself.

**Stale output** — an output dimmed because the input or an option has changed since «Ёфицировать»; nothing is
recomputed until the button is pressed again.

**Language page** — `yoprst-<locale>.html`, the whole tool with its interface in one locale (ru, uk, en, fr), generated
at build time from `web/index.html` and the catalogues in `web/i18n/`. The text processed is Russian in every one.

**International page** — the `index.html` at the bare address (locale code `int`): the whole tool with a British
English interface, for visitors whose language has no page of its own; every rule is kept. The server sends other
visitors on to a language page by their earlier choice or their browser's language.
