import type { FieldDefinition } from '@symbiosis-lab/moss-ui';
import { t } from '../i18n/index';
import { choiceMenu } from './field-applies';

// ── Autocorrect policy ───────────────────────────────────────────────
//
// Two classes of field:
//   Prose (text-area widget): descriptive text that benefits from OS-level
//     spellcheck and autocapitalize. We still disable autocorrect (OS
//     autocorrect silently rewrites URLs and field values mid-keystroke).
//   Identifier (text-input, tag-input, and any structured picker): machine-
//     readable values (slug, URL, lang, translationKey, tags …). Full
//     suppression: autocorrect + autocapitalize + spellcheck off, plus
//     autocomplete=off so the browser does not suggest previous field values.
//
// The discriminator is the WIDGET TYPE string — text-area is unambiguously
// prose; text-input is unambiguously identifier (even `title` uses text-input
// in the schema, so it follows the same rule for consistency).

export function applyCorrectionPolicy(
  el: HTMLInputElement | HTMLTextAreaElement,
  isProse: boolean,
): void {
  // autocorrect=off on all fields — OS autocorrect silently rewrites
  // structured values (URLs, dates, identifiers) mid-keystroke.
  el.setAttribute('autocorrect', 'off');
  if (isProse) {
    // Prose: keep OS-level spellcheck and autocapitalize (first-word cap,
    // proper-noun detection) — they help composition without mangling values.
    el.setAttribute('autocapitalize', 'sentences');
    el.spellcheck = true;
  } else {
    // Identifier: suppress all correction surfaces.
    el.setAttribute('autocapitalize', 'off');
    el.spellcheck = false;
    el.autocomplete = 'off';
  }
}

// ── Widget editors table ─────────────────────────────────────────────
// Every "simple" widget (i.e. anything that maps to a single <input>,
// <select>, or <textarea>) shares the same shell: pop header, focus on
// open, Escape to close, commit on edit. Per-widget differences are:
//   - element kind + initial value formatting
//   - which event fires the commit (input vs change)
//   - how to coerce the raw string back to the value the YAML cares about
//   - whether Enter closes the popover (true for text-input only — Enter
//     in a number field, date field, etc. is meaningful to the widget)
//
// Tag-input is NOT in this table: it has a different DOM (chip-list + add
// input) and multi-key handling (Enter to add, Backspace on empty to pop)
// that doesn't fold into the build/event/parse triple.

type WidgetInputEl = HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement;

interface WidgetEditorSpec {
  build(def: FieldDefinition | null, value: unknown): WidgetInputEl;
  event: 'change' | 'input';
  parse(raw: string): unknown;
  closeOnEnter?: boolean;
}

const URL_STARTS = ['https://', 'http://'];

/** Why what `el` holds cannot be saved, by the rule the build reads the field with (moss-core `parse_value`). */
export function valueProblem(el: WidgetInputEl, def: FieldDefinition | null): string | null {
  if (el instanceof HTMLInputElement && el.type === 'date') return el.validity.badInput ? t('chip.ui.bad_date') : null;
  const text = el.value.trim();
  if (def?.format !== 'url' || text === '' || text.startsWith('/')) return null;
  if (!URL_STARTS.some((start) => text.startsWith(start) && text.length > start.length)) return t('chip.ui.bad_link');
  return /\s/.test(text) ? t('chip.ui.link_has_spaces') : null;
}

/** Half of `https://` is not a mistake yet. */
export const isTypingUrlStart = (el: WidgetInputEl, def: FieldDefinition | null): boolean =>
  def?.format === 'url' && URL_STARTS.some((start) => start.startsWith(el.value.trim()));

export const WIDGET_EDITORS: Record<string, WidgetEditorSpec> = {
  'date-picker': {
    build: (_def, v) => {
      const el = document.createElement('input');
      el.type = 'date';
      const s = String(v ?? '');
      if (s) el.value = s.length > 10 ? s.slice(0, 10) : s;
      // Date fields are structured/identifier — full suppression.
      applyCorrectionPolicy(el, false);
      return el;
    },
    event: 'change',
    parse: (raw) => raw || null,
  },
  'select': {
    build: (def, v) => choiceMenu(def, def?.enum_values ?? [], String(v ?? '')),
    event: 'change',
    parse: (raw) => raw || null,
  },
  'text-area': {
    build: (_def, v) => {
      const el = document.createElement('textarea');
      el.value = String(v ?? '');
      el.rows = 3;
      // Prose widget: keep autocapitalize + spellcheck, only disable autocorrect.
      applyCorrectionPolicy(el, true);
      return el;
    },
    event: 'input',
    parse: (raw) => raw,
  },
  'number-input': {
    build: (_def, v) => {
      const el = document.createElement('input');
      el.type = 'number';
      el.value = v != null ? String(v) : '';
      // Numbers are structured — full suppression.
      applyCorrectionPolicy(el, false);
      return el;
    },
    event: 'input',
    parse: (raw) => raw ? Number(raw) : null,
  },
  'text-input': {
    build: (_def, v) => {
      const el = document.createElement('input');
      el.type = 'text';
      el.value = String(v ?? '');
      // Identifier widget: full suppression (url, slug, lang, translationKey,
      // title, publisher, external_url — all text-input fields are
      // machine-readable or short-form identifiers in the moss schema).
      applyCorrectionPolicy(el, false);
      return el;
    },
    event: 'input',
    parse: (raw) => raw,
    closeOnEnter: true,
  },
};
