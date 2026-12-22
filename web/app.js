// Ёпрст: interface glue between the HTML page and the WebAssembly engine.
//
// All linguistic work and all session state (decisions, undo, abort) live in Rust; this script only reads the
// options when the user presses a button, calls the engine, and renders the structured result as coloured spans,
// the summary under the buttons, and the journal at the foot of the page. No text ever leaves the browser, and the
// journal records counts and timings, never the text itself.

import { connectLocaleLinks, t } from './shared/i18n.js';
import { createJournal } from './shared/journal.js';
import { linkScrolling } from './shared/scroll.js';
import { wasmReady } from './shared/wasm-ready.js';

// Messages come from the page's own catalogue (web/i18n/<locale>.json, keys msg.*, embedded at build time); the
// rule titles and descriptions are the engine's and stay Russian in every interface language.
const element = (id) => document.getElementById(id);
const log = createJournal(element('log'));
// A text carried over from another language page is restored before anything else happens.
connectLocaleLinks(element('input-text'));
// The input and output scroll together; the output is the input with some letters changed, so in proportion.
const scrolling = linkScrolling(element('input-text'), element('output-text'));

let engine = null;              // WebEngine: compiled rules, created once
let session = null;             // WebSession: the current processing run
let finishLogged = false;       // the journal notes the end of each session once
const ruleDescriptions = new Map();  // rule ID → description, for the tooltips of the summary

async function main() {
  try {
    // Trunk's loader, appended to the page at build time, instantiates the module; wait for its exports.
    const { WebEngine } = await wasmReady();
    engine = new WebEngine();
  } catch (error) {
    log(t('load-failed', { error }));
    return;
  }

  buildRuleOptions();
  wireButtons();
  element('report').textContent = t('placeholder');
  element('button-process').disabled = false;
  element('button-sample').disabled = false;
  log(t('loaded', { milliseconds: Math.round(performance.now()), rules: ruleDescriptions.size }));
  // Malformed dictionary lines, skipped by the engine: technical messages in Russian, like the rule descriptions.
  for (const warning of engine.warnings()) log(warning);
}

// One checkbox per rule; the rule description is shown on hover.
function buildRuleOptions() {
  const fieldset = element('rule-options');
  for (const rule of engine.rules()) {
    ruleDescriptions.set(rule.id, rule.description);
    const label = document.createElement('label');
    label.title = rule.description;
    label.className = rule.kind;

    const checkbox = document.createElement('input');
    checkbox.type = 'checkbox';
    checkbox.id = `rule-${rule.id}`;
    checkbox.value = rule.id;
    checkbox.checked = rule.enabled_by_default;

    label.append(checkbox, ' ' + rule.title);
    fieldset.append(label);
  }
}

function wireButtons() {
  element('button-process').addEventListener('click', startProcessing);

  // Each decision button calls the session method of the same meaning, then redraws.
  const actions = {
    'button-replace-ye': (s) => s.replace_with_ye(),
    'button-replace-yo': (s) => s.replace_with_yo(),
    'button-always-ye': (s) => s.always_ye(),
    'button-always-yo': (s) => s.always_yo(),
    'button-undo': (s) => s.undo_last(),
    'button-abort': (s) => s.abort(),
  };
  for (const [id, action] of Object.entries(actions)) {
    element(id).addEventListener('click', () => {
      if (session) { action(session); render(); }
    });
  }

  // Copying from the output yields plain text only, without highlighting.
  element('output-text').addEventListener('copy', (event) => {
    event.clipboardData.setData('text/plain', window.getSelection().toString());
    event.preventDefault();
  });

  // The copy button takes the whole result from the engine as plain text, not from the coloured spans.
  element('button-copy').addEventListener('click', async () => {
    if (!session) return;
    try {
      await navigator.clipboard.writeText(session.output_text(outputFormat()));
      log(t('copied'));
      // For a second the button says «Copied» in the accent colour and takes no click (triad.css, .copied).
      const button = element('button-copy');
      button.disabled = true;
      button.classList.add('copied');
      setTimeout(() => {
        button.classList.remove('copied');
        button.disabled = !session;
      }, 1000);
    } catch {
      log(t('copy-failed'));
    }
  });

  // Ctrl+Enter (or Cmd+Enter) in the input processes like the button.
  element('input-text').addEventListener('keydown', (event) => {
    if ((event.ctrlKey || event.metaKey) && event.key === 'Enter') {
      event.preventDefault();
      startProcessing();
    }
  });

  // Edits and option changes never recompute the output; they dim an existing result and say so once.
  element('input-text').addEventListener('input', markStale);
  element('options').addEventListener('change', markStale);

  // Unlike the options, a format change updates the output at once. A new input format changes what is markup, so
  // the text is processed afresh (if there is any); a new output format only converts the result, keeping the
  // decisions made so far (src/formats.rs).
  for (const choice of document.querySelectorAll('input[name="input-format"]')) {
    choice.addEventListener('change', () => {
      if (element('input-text').value !== '') startProcessing();
    });
  }
  for (const choice of document.querySelectorAll('input[name="output-format"]')) {
    choice.addEventListener('change', () => {
      if (session) render();
    });
  }

  // The sample replaces the input and is announced as an ordinary edit, so that an earlier result is marked stale.
  element('button-sample').addEventListener('click', async () => {
    try {
      const response = await fetch('./static/test.txt');
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      element('input-text').value = await response.text();
      log(t('sample-loaded', { count: Array.from(element('input-text').value).length }));
      element('input-text').dispatchEvent(new Event('input', { bubbles: true }));
    } catch {
      log(t('sample-failed'));
    }
  });
}

function markStale() {
  const output = element('output-text');
  if (!session || output.classList.contains('stale')) return;
  output.classList.add('stale');
  log(t('stale', { process: t('process') }));
}

// Options are read only here, when the user explicitly starts processing.
function startProcessing() {
  const enabledRuleIds = [...element('rule-options').querySelectorAll('input[type=checkbox]:checked')]
    .map((checkbox) => checkbox.value);
  const askAboutAmbiguous = document.querySelector('input[name=ambiguity-mode]:checked').value === 'ask';
  // Markup keeps its letters: in Markdown code, addresses, reference labels, and tags; in HTML tags and entities;
  // in LaTeX commands, formulae, verbatim text, and comments (src/markup.rs).
  const format = document.querySelector('input[name="input-format"]:checked').value;

  if (session) session.free();  // release the previous run's memory in the WebAssembly heap
  const text = element('input-text').value;
  const started = performance.now();
  session = engine.process(text, enabledRuleIds, askAboutAmbiguous, format);
  // A number, not a string, so that t() writes the decimal separator of the page's locale.
  const milliseconds = Number((performance.now() - started).toFixed(1));
  finishLogged = false;
  element('output-text').classList.remove('stale');
  element('button-copy').disabled = false;
  log(t('processed', { characters: Array.from(text).length, automatic: session.automatic_count(),
                      total: session.ambiguous_total(), milliseconds }));
  if (session.broken_words() > 0) {
    log(t('broken-words', { count: session.broken_words() }) + t('reflower-name') + '.');
  }
  render();
}

// The output format chosen on the page; the result is converted to it whenever it is shown or copied.
function outputFormat() {
  return document.querySelector('input[name="output-format"]:checked').value;
}

// Rebuilds the output pane from the session's segments, in the output format, and updates the buttons and the summary.
function render() {
  const output = element('output-text');
  output.replaceChildren();
  let currentSpan = null;

  for (const segment of session.segments(outputFormat())) {
    if (segment.mark === 'plain') {
      output.append(segment.text);
    } else {
      const span = document.createElement('span');
      span.className = segment.mark;
      span.textContent = segment.text;
      output.append(span);
      if (segment.mark === 'current') currentSpan = span;
    }
  }
  // The word awaiting a decision is brought into view, and the input follows it; otherwise the output is brought to
  // the place of the input in view.
  if (currentSpan) currentSpan.scrollIntoView({ block: 'center', behavior: 'smooth' });
  else scrolling.align();

  const finished = session.is_finished();
  for (const id of ['button-replace-ye', 'button-replace-yo', 'button-always-ye', 'button-always-yo',
                    'button-abort']) {
    element(id).disabled = finished;
  }
  element('button-undo').disabled = !session.can_undo();

  renderSummary(finished);
  if (finished && !finishLogged && session.ambiguous_total() > 0) {
    log(t('session-finished', { automatic: session.automatic_count(), total: session.ambiguous_total() }));
  }
  finishLogged = finished;
}

// The summary: the question about the current word, or the final counts; then the rules that have changed letters so
// far, each with its description as a tooltip; then, if words broken by a hyphen and a space were found, a link to the
// reflower, which removes such breaks. Built from text nodes only, never from HTML strings.
function renderSummary(finished) {
  const state = document.createElement('p');
  state.textContent = finished
    ? t('finished', { automatic: session.automatic_count(), total: session.ambiguous_total() })
    : t('question', { number: session.ambiguous_resolved() + 1, total: session.ambiguous_total(),
                      word: session.current_word(), description: session.current_rule_description() });

  const applied = document.createElement('p');
  const tallies = session.applied_by_rule();
  if (tallies.length === 0) {
    applied.textContent = t('none-applied');
  } else {
    applied.append(t('applied'));
    tallies.forEach((tally, index) => {
      if (index > 0) applied.append('; ');
      const name = document.createElement('span');
      name.textContent = tally.title;
      name.title = ruleDescriptions.get(tally.id) ?? '';
      applied.append(name, ` ×${tally.count}`);
      tally.free();  // the record lives in the WebAssembly heap
    });
    applied.append('.');
  }
  element('report').replaceChildren(state, applied);

  const brokenWords = session.broken_words();
  if (brokenWords > 0) {
    const hint = document.createElement('p');
    const link = document.createElement('a');
    link.href = t('reflower-href');
    link.textContent = t('reflower-name');
    hint.append(t('broken-words', { count: brokenWords }), link, '.');
    element('report').append(hint);
  }
}

main();
