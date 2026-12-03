import { getLocale, t } from "../i18n/index";
import type { FieldDefinition, PageFacts } from '@symbiosis-lab/moss-ui';

export const NO_PAGE_FACTS: PageFacts = { position: null, auto: {}, folders: [] };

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
    return 'position' in c ? c.position === position : values[c.set] != null && values[c.set] !== '';
  });
}

/**
 * What a choice's value reads as: its label in the interface language, else the
 * English one, else any it has. A value without a label is returned as it is.
 */
export function choiceText<T>(def: Pick<FieldDefinition, 'enum_labels'> | null | undefined, value: T): T | string {
  const labels = typeof value === 'string' ? def?.enum_labels?.[value] : undefined;
  if (!labels) return value;
  const inLang = (lang: string) => Object.entries(labels).find(([tag]) => tag.toLowerCase() === lang)?.[1];
  return inLang(getLocale()) ?? inLang('en') ?? Object.values(labels)[0] ?? value;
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
