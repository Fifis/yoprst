# Glossary

**Rule** (rule group) — one stem dictionary of `dictionary/` with its kind, title, and hover description
(`src/rules.rs`); the interface enables or disables it as a whole, so proper names can be switched off independently.

**Rule table** — the list of rule groups (`RULES`). Order does not decide between them: a letter claimed by an
obligatory and an ambiguous entry alike is ambiguous.

**Entry** — one usable line of a stem dictionary, `stem⇥code⇥note`, turned into an anchored pattern (`dictionary::Entry`).

**Declension code** — the label after the stem (`adj_1a`, `n_d2_m_1a`, `v_irr`): the key of an ending regex in
`morphology.tsv`, appended to the stem. No code, or an empty ending, means the stem is a whole word. A row whose code
begins with «не+» gives the endings that the stems of that code also take with «не» in front («непрощённый»). The last
column of the table is the number of forms: the different strings that the regex matches, the empty one included.

**Base** — what a stem repeats after its first group of prefixes or first parts of compounds: «лёт» in
`(само|верто)лёт`; a stem without such a group is its own base. A base stands in one line only under each declension
code.

**Rule book** — the parsed and compiled form of all rule groups (`RuleBook`), built once at page load.

**Target group** — a numbered named group `(?P<yoN>[её])` made from each ё (and each manual `[её]`) of an entry.

**Target letter** — the е, Е, ё, or Ё captured by a target group; the only kind of character the engine changes.

**Span** — a word (letters joined by single hyphens) or a run of its hyphen-separated parts; the unit an entry must
match whole.

**Words in capitals** — a span of at least two letters with none in lower case; processed only when the setting
«Слова ЗАГЛАВНЫМИ» (`ALL_CAPS`) is on, as lower case and, for proper names, also title-cased.

**Candidate** — one target letter found in the text, with its rule group, kind, entry note, matched span, and word.

**Protected span** — a stretch of the text that keeps its letters whatever the rules say (`markup::protected_spans`):
in Markdown, code, addresses, reference labels, and HTML tags; in HTML, tags, comments, scripts, styles, and entities;
in LaTeX, escapes, commands, formulae, verbatim text, and comments (`formats::markup_spans`); in every format, words
with a stress mark. A rule match inside one, or across its edge, is discarded, but an «е» entry still holds the letters
of a hyphenated word that is protected in part («темным-темно́»).

**Stress mark** — what shows the stressed vowel of a word: a combining acute or grave accent («нагнета́л»), the accent
sign («нагнета´л»), an accented letter in place of the vowel («вечеркá»), or their notations in HTML (`&#769;`,
`&aacute;`) and LaTeX (`\'{а}`). A word with one, or the part of a hyphenated word that bears it, is a protected span.

**Format conversion** — `formats::convert`, shared with the reflower: the text is processed in its input format and
the result converted to the output format; the output pane converts each segment on its own (`convert_pieces`), so
that a change of the output format keeps the session's decisions. A change of the input format processes afresh.
In every case, the same format included, «…» is written as «...», or as `\ldots{}` in LaTeX, except inside web
addresses and LaTeX verbatim text, formulae, and comments.

**Obligatory ё** — rule kind `ObligatoryYo`: the ё spelling is the only correct one; applied without asking.

**Obligatory е** — rule kind `ObligatoryYe` (`dict-ye.txt`, `dict-proper-ye.txt`): a word written with е, never ё
(афера, гренадер); a written ё in it becomes е without asking, only with the check of written ё. An obligatory entry
of a common word cannot put ё into it, which makes these two files the place for the exceptions to an open entry.

**Open entry** — an entry of `dict-yo.txt` that accepts any continuation (`[а-яё]+`), such as the one for «трёх-» and
«четырёх-»: it also covers words that no dictionary lists («трёхротый»). What it matches cannot be counted.

**Check of written ё** — setting «Проверять имеющиеся «ё»» (`CHECK_YO`, on by default): letters already written as ё
are examined as well; a correct one is left alone, one in an «е» word is replaced, one in an ambiguous word is asked
about, and a misplaced one is asked about.

**Claim** — what one matching entry says about one letter: ё, е, either (ambiguous), or that a written ё is misplaced.
The claims of all entries on a letter decide its candidate kind (`engine::Claim`).

**Reserved letter** — a letter of an ambiguous word whose group is disabled: nobody is asked about it, but obligatory
entries of the same sort leave it as written («берег» does not become «берёг»).

**Homograph, variant** — the two sorts of ambiguous entries. Homographs are different words or forms that coincide
without ё (берег/берёг); their line lists only the coinciding forms. Variants are two accepted spellings of one word
(блекнуть/блёкнуть); their line carries the full type, and its note reads «возможны оба варианта».

**Misplaced ё** — a written ё in a word that the dictionaries know only with ё elsewhere («вёртолет»); asked about with
a note.

**Broken word** — a word split by a hyphen and one or more spaces («перене- сённый»), left by a removed line break.
With the setting «Слова с переносом» (`BROKEN_WORDS`, on by default) it is examined as one word, and the summary
suggests the reflower.

**Confirmation of proper names** — setting «Спрашивать об именах собственных» (`CONFIRM_PROPER`, off by default):
every letter that a proper-name dictionary would change is asked about instead.

**Setting** — an option switched like a rule group, whose id the engine reads among the enabled ones (`rules::SETTINGS`).

**Legend** (легенда) — the line under the decision buttons that shows a sample of each annotation colour and its
meaning.

**Ambiguous case** — rule kind `Ambiguous`: both е and ё produce real words (все/всё); the user decides.

**Session** — one processing run started by «Ёфицировать»: the candidates, their decisions, and the undo history.

**Decision** — the state of a candidate: `Automatic`, `Pending`, `ChosenYo`, `ChosenYe`, or `Skipped`.

**Current candidate** — the first pending candidate, about which the user is being asked.

**Grouping key** — rule group, lower-cased matched span read with е for ё, and position of the letter in it; candidates with equal keys
are treated alike by «Всегда Е/Ё».

**Segment** — a stretch of output text with a display mark (`plain`, `automatic`, `chosen-yo`, `chosen-ye`, `pending`,
`current`, `skipped`), rendered as a CSS class.

**Ambiguity mode** — interface option: «Спрашивать» (ask about each ambiguous case) or «Оставлять Е» (leave е and
only highlight).

**Summary** (сводка) — the block under the buttons: the current question, or the final counts, the rules that have
changed letters so far with their counts (`Session::applied_by_rule`), and the reflower hint if broken words were found.

**Journal** (журнал) — the timestamped log at the foot of the page (shared `journal.js`): loading, processing, copying,
and their timings; never the text itself.

**Stale output** — an output dimmed because the input or an option has changed since «Ёфицировать»; nothing is
recomputed until the button is pressed again. A change of a format radio is the exception: it processes or redraws at once.

**Language page** — `yoprst-<locale>.html`, the whole tool with its interface in one locale (ru, uk, en, fr), generated
at build time from `web/index.html` and the catalogues in `web/i18n/`. The text processed is Russian in every one.

**International page** — the `index.html` at the bare address (locale code `int`): the whole tool with a British
English interface, for visitors whose language has no page of its own; every rule is kept. The server sends other
visitors on to a language page by their earlier choice or their browser's language.
