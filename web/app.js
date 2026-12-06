// Ёпрст: interface glue between the HTML page and the WebAssembly engine.
//
// All linguistic work and all session state (decisions, undo, abort) live in Rust; this script only reads the
// options when the user presses a button, calls the engine, and renders the structured result as coloured spans.
// No text ever leaves the browser.

import { wasmReady } from './shared/wasm-ready.js';

// Interface messages, kept together to ease translation.
const MESSAGES = {
  ready: 'Готово к работе. Вставьте текст слева и нажмите «Ёфицировать».',
  loadFailed: 'Не удалось загрузить модуль WebAssembly: ',
  question: (resolved, total, word, description) =>
    `Неоднозначный случай ${resolved + 1} из ${total}: «${word}». ${description}`,
  finished: (automatic, total) =>
    `Готово. Обязательных замен: ${automatic}. Неоднозначных случаев: ${total}.`,
};

const element = (id) => document.getElementById(id);

let engine = null;   // WebEngine: compiled rules, created once
let session = null;  // WebSession: the current processing run

async function main() {
  try {
    // Trunk's loader, appended to the page at build time, instantiates the module; wait for its exports.
    const { WebEngine } = await wasmReady();
    engine = new WebEngine();
  } catch (error) {
    element('status').textContent = MESSAGES.loadFailed + error;
    return;
  }

  buildRuleOptions();
  wireButtons();
  element('button-process').disabled = false;
  element('status').textContent = MESSAGES.ready;
}

// One checkbox per rule; the rule description is shown on hover.
function buildRuleOptions() {
  const fieldset = element('rule-options');
  for (const rule of engine.rules()) {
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
}

// Options are read only here, when the user explicitly starts processing.
function startProcessing() {
  const enabledRuleIds = [...element('rule-options').querySelectorAll('input[type=checkbox]:checked')]
    .map((checkbox) => checkbox.value);
  const askAboutAmbiguous = document.querySelector('input[name=ambiguity-mode]:checked').value === 'ask';

  if (session) session.free();  // release the previous run's memory in the WebAssembly heap
  session = engine.process(element('input-text').value, enabledRuleIds, askAboutAmbiguous);
  render();
}

// Rebuilds the output pane from the session's segments and updates buttons and status.
function render() {
  const output = element('output-text');
  output.replaceChildren();
  let currentSpan = null;

  for (const segment of session.segments()) {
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
  if (currentSpan) currentSpan.scrollIntoView({ block: 'center', behavior: 'smooth' });

  const finished = session.is_finished();
  for (const id of ['button-replace-ye', 'button-replace-yo', 'button-always-ye', 'button-always-yo',
                    'button-abort']) {
    element(id).disabled = finished;
  }
  element('button-undo').disabled = !session.can_undo();

  element('status').textContent = finished
    ? MESSAGES.finished(session.automatic_count(), session.ambiguous_total())
    : MESSAGES.question(session.ambiguous_resolved(), session.ambiguous_total(), session.current_word(),
                        session.current_rule_description());
}

main();
