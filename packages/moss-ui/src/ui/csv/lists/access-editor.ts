// The editor for "Who can read": everyone, subscribers, or one of the site's
// lists. Lists live in a hidden folder, so this is the only way to one: each
// can be opened from any page, whether or not the page uses it.

import type { FieldDefinition } from '@symbiosis-lab/moss-ui';
import type { ListsRead } from '../../../engine.generated';
import { formatNumber, getLocale, t } from '../../i18n/index';
import { listKey } from './list-path';
import { choiceText } from '../../editor/field-applies';

const BUILT_IN = ['everyone', 'subscribers'];
const PEN = '<svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true"><path d="M9.2 2.4 11.6 4.8 4.8 11.6 2 12l.4-2.8z" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/></svg>';

export interface AccessLists {
  read(): Promise<ListsRead>;
  /** Null once made, else the sentence that says why not. */
  create(name: string): Promise<string | null>;
  open(name: string, made: boolean): void;
}

export interface AccessEditorOptions {
  def: FieldDefinition | null;
  /** The value in the file. */
  stored: unknown;
  label: string;
  lists: AccessLists;
  commit(value: string): void;
  close(): void;
}

interface Row { value: string; text: string; people?: number; why?: string; list?: boolean }

export function buildAccessEditor(o: AccessEditorOptions): HTMLElement {
  const stored = String(o.stored ?? '').trim();
  const root = document.createElement('div');
  root.className = 'pop-who';
  const choices = document.createElement('div');
  choices.setAttribute('role', 'radiogroup');
  choices.setAttribute('aria-label', o.label);
  for (const value of BUILT_IN) choices.appendChild(row({ value, text: String(choiceText(o.def, value)) }));
  root.append(choices, newList());
  void o.lists.read().then(addLists, () => {});
  return root;

  function addLists(read: ListsRead): void {
    const rows: Row[] = [
      ...read.lists.map((l) => ({ value: l.name, text: l.name, people: l.people, list: true })),
      // Its own text is what is wrong with it, so it can be opened to be put right.
      ...read.refused.filter((f) => f.reason === 'file').map((f) => {
        const name = f.file.replace(/\.csv$/i, '');
        return { value: name, text: name, why: f.detail[0] ?? '', list: true };
      }),
    ];
    const known = [...BUILT_IN, ...rows.map((r) => r.value)].some((v) => listKey(v) === listKey(stored));
    if (stored && !known) rows.push({ value: stored, text: t('lists.missing_option', { name: stored }) });
    const order = new Intl.Collator(getLocale());
    rows.sort((a, b) => order.compare(a.text, b.text));
    if (rows.length) choices.append(document.createElement('hr'), ...rows.map(row));
  }

  function row(r: Row): HTMLElement {
    const el = document.createElement('div');
    el.className = 'pop-who-row';
    const label = el.appendChild(document.createElement('label'));
    const radio = label.appendChild(document.createElement('input'));
    radio.type = 'radio';
    radio.name = 'who-can-read';
    radio.value = r.value;
    radio.checked = listKey(r.value) === listKey(stored);
    radio.disabled = r.why !== undefined;
    radio.addEventListener('change', () => o.commit(r.value));
    radio.addEventListener('keydown', closeOnKey);
    const name = label.appendChild(document.createElement('span'));
    name.className = 'pop-who-name';
    name.textContent = r.text;
    if (r.people !== undefined || r.why) {
      const note = label.appendChild(document.createElement('span'));
      note.className = r.why ? 'pop-who-why' : 'pop-who-count';
      note.textContent = r.why || formatNumber(r.people!);
      if (!r.why) note.setAttribute('aria-label', r.people === 1 ? t('lists.person_one') : t('lists.people', { n: formatNumber(r.people!) }));
    }
    if (r.list) {
      const edit = el.appendChild(document.createElement('button'));
      edit.type = 'button';
      edit.className = 'pop-who-edit';
      edit.setAttribute('aria-label', t('lists.edit', { name: r.value }));
      edit.innerHTML = PEN;
      edit.addEventListener('click', () => { o.close(); o.lists.open(r.value, false); });
    }
    return el;
  }

  function newList(): HTMLElement {
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'pop-who-new';
    button.textContent = t('lists.new_link');
    button.addEventListener('click', () => {
      const field = nameField();
      button.replaceWith(field);
      field.querySelector('input')!.focus();
    });
    return button;
  }

  function nameField(): HTMLElement {
    const box = document.createElement('div');
    box.className = 'pop-who-create';
    const input = box.appendChild(document.createElement('input'));
    input.type = 'text';
    input.className = 'pop-input';
    input.placeholder = t('lists.name_placeholder');
    input.setAttribute('aria-label', t('lists.name_placeholder'));
    input.autocomplete = 'off';
    input.spellcheck = false;
    const error = document.createElement('div');
    error.className = 'pop-who-error';
    error.id = 'pop-who-error';
    error.setAttribute('role', 'alert');
    let making = false;
    const make = async () => {
      const name = input.value.trim().normalize('NFC');
      if (!name || making) return;
      making = true;
      const refused = await o.lists.create(name);
      making = false;
      if (refused === null) {
        o.commit(name);
        o.close();
        o.lists.open(name, true);
        return;
      }
      error.textContent = refused;
      box.appendChild(error);
      input.setAttribute('aria-invalid', 'true');
      input.setAttribute('aria-describedby', error.id);
    };
    input.addEventListener('keydown', (e) => {
      // Enter also accepts what an input method is composing.
      if (e.isComposing || e.keyCode === 229) return;
      if (e.key === 'Enter') { e.preventDefault(); void make(); } else closeOnKey(e);
    });
    return box;
  }

  function closeOnKey(e: KeyboardEvent): void {
    if (e.key !== 'Enter' && e.key !== 'Escape') return;
    // Unconsumed, WebKit finishes the keystroke in whatever takes focus next.
    e.preventDefault();
    o.close();
  }
}
