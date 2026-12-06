# Glossary

**Rule** — an entry of the rule table (`src/rules.rs`): a regular expression with a `target` group, a kind, a title,
and a hover description. Can be enabled or disabled in the interface.

**Rule table** — the ordered list of rules (`RULES`). Earlier rules take precedence over later ones on overlap.

**Rule book** — the compiled form of the whole rule table (`RuleBook`), built once at page load.

**Target letter** — the single е/Е enclosed by the `(?P<target>…)` group; the only character a rule may change.

**Candidate** — a match of an enabled rule in the text: the matched word plus the position of its target letter.

**Obligatory ё** — rule kind `ObligatoryYo`: the ё spelling is the only correct one; applied without asking.

**Ambiguous case** — rule kind `Ambiguous`: both е and ё produce real words (все/всё); the user decides.

**Session** — one processing run started by «Ёфицировать»: the candidates, their decisions, and the undo history.

**Decision** — the state of a candidate: `Automatic`, `Pending`, `ChosenYo`, `ChosenYe`, or `Skipped`.

**Current candidate** — the first pending candidate, about which the user is being asked.

**Grouping key** — rule plus lower-cased matched word; candidates with equal keys are treated alike by «Всегда Е/Ё».

**Segment** — a stretch of output text with a display mark (`plain`, `automatic`, `chosen-yo`, `chosen-ye`, `pending`,
`current`, `skipped`), rendered as a CSS class.

**Ambiguity mode** — interface option: «Спрашивать» (ask about each ambiguous case) or «Оставлять Е» (leave е and
only highlight).
