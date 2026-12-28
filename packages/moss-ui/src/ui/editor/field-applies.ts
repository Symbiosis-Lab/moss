import { chipLabel, displayable, getLocale, t } from "../i18n/index";
import type { FieldDefinition, PageFacts } from '@symbiosis-lab/moss-ui';

export const NO_PAGE_FACTS: PageFacts = { position: null, auto: {}, unread: [], folders: [], pictures: [] };

/** A field with no `applies_when` applies everywhere, and a fact not known yet rules nothing out. */
export function appliesHere(
  def: Pick<FieldDefinition, 'applies_when'> | null,
  { position, folders }: PageFacts,
  values: Record<string, unknown>,
): boolean {
  const when = def?.applies_when;
  if (!when) return true;
  return when.some((c) => {
    if ('in' in c) return !folders.length || folders.includes(c.in);
    if (!position) return true;
    if ('position' in c) return c.position === position;
    const value = values[c.set];
    return value != null && value !== '' && value !== false;
  });
}

/** The label in the interface language, else in its other script, else the English one, else any. */
function labelIn(labels: Record<string, string> | null | undefined): string | undefined {
  const given = Object.entries(labels ?? {}).map(([tag, label]) => [tag.toLowerCase(), label]);
  const locale = getLocale(), language = locale.split('-')[0];
  const label = given.find(([tag]) => tag === locale) ?? given.find(([tag]) => tag.split('-')[0] === language)
    ?? given.find(([tag]) => tag === 'en') ?? given[0];
  return label && displayable(label[1]);
}

/** What a field is called: the site's own label for it, else moss's, else its key. */
export function fieldLabel(def: Pick<FieldDefinition, 'labels'> | null | undefined, key: string): string {
  return labelIn(def?.labels) ?? chipLabel(key);
}

/** What a choice's value reads as: its label, or the value where it has none. A list reads each of its values so. */
export function choiceText<T>(def: Pick<FieldDefinition, 'enum_labels'> | null | undefined, value: T): T | string {
  if (Array.isArray(value)) return value.map((v) => choiceText(def, v)) as T;
  return (typeof value === 'string' ? labelIn(def?.enum_labels?.[value]) : undefined) ?? value;
}

/** A menu of `values` by their labels, led by an empty prompt. A `current` that is not among them comes next, as it is. */
export function choiceMenu(def: Pick<FieldDefinition, 'enum_labels'> | null | undefined, values: readonly string[], current = ''): HTMLSelectElement {
  const el = document.createElement('select');
  const own = current !== '' && !values.includes(current) ? [current] : [];
  for (const value of ['', ...own, ...values]) {
    const o = document.createElement('option');
    o.value = value;
    o.textContent = value ? choiceText(def, value) : t('chip.ui.select_placeholder');
    o.selected = value !== '' && value === current;
    el.appendChild(o);
  }
  return el;
}

/** The trailing "auto: …" on an add-list row, or null when the build picks nothing. */
export function autoHint(auto: PageFacts['auto'], key: string): HTMLElement | null {
  const value = auto[key];
  if (typeof value !== 'string' && typeof value !== 'boolean') return null;
  const hint = document.createElement('span');
  hint.className = 'orow-add-auto';
  const text = typeof value === 'boolean' ? t(value ? 'chip.ui.on' : 'chip.ui.off') : value;
  hint.textContent = t('chip.ui.auto_label', { value: text });
  return hint;
}
