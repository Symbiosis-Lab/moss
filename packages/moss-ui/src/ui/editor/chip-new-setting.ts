// The add list's last row when the search matches no field: a setting of the
// writer's own. Choosing it turns the list into one line (the name, its kind,
// Add); Add declares the field in the site's config and hands back the
// schema that has it.

import type { DeclaredField } from '@symbiosis-lab/moss-ui';
import { t, type UiStringMap } from '../i18n/index';
import { engine } from '../engine';

/** The kinds a writer picks from here; the others need more than a type, which only the config file says. */
const KINDS = ['text', 'number', 'date', 'url', 'page'] as const;

export interface NewSettingHooks {
  /** The kind line is showing: the menu stops reading arrows, Enter and Tab, which now belong to the line. */
  hold(): void;
  declared(field: DeclaredField): void;
}

export function newSettingRow(name: string, list: HTMLElement, hooks: NewSettingHooks): HTMLElement {
  const row = document.createElement('div');
  row.className = 'orow orow-add moss-menu-row';
  row.setAttribute('role', 'option');
  const label = document.createElement('span');
  label.className = 'orow-add-label';
  label.textContent = t('chip.ui.new_setting', { name });
  row.appendChild(label);
  row.addEventListener('click', () => {
    hooks.hold();
    list.replaceChildren(kindLine(name, hooks));
    list.querySelector('select')?.focus();
  });
  return row;
}

function kindLine(name: string, hooks: NewSettingHooks): HTMLElement {
  const line = document.createElement('div');
  line.className = 'omenu-new-setting';
  const nameEl = document.createElement('span');
  nameEl.className = 'orow-add-label';
  nameEl.textContent = name;
  const kind = document.createElement('select');
  kind.setAttribute('aria-label', name);
  for (const k of KINDS) kind.add(new Option(t(`chip.ui.kind.${k}` as keyof UiStringMap), k));
  const add = document.createElement('button');
  add.type = 'button';
  add.className = 'moss-btn moss-btn-primary';
  add.textContent = t('chip.ui.add_setting');
  const problem = document.createElement('span');
  problem.setAttribute('role', 'alert');
  add.addEventListener('click', async () => {
    add.disabled = true;
    const result = await engine.declareField(name, kind.value);
    add.disabled = false;
    if (result.status === 'ok') hooks.declared(result.data);
    else problem.textContent = result.error;
  });
  line.append(nameEl, kind, add, problem);
  return line;
}
