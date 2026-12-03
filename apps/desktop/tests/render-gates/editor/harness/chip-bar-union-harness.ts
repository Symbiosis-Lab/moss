// Harness for the union-chip gate: the REAL ChipBar over the real stylesheets,
// fed children/series field definitions and a value. The gate clicks the real
// chip to open the real popover, so a renamed class or a changed structure in
// chip-bar.ts fails the gate instead of leaving a hand-written copy green.
// As the app's pages do: the desktop's host record before any UI module reads it.
import '../../../../app/platform/desktop-host';
import { ChipBar } from "@symbiosis-lab/moss-ui/ui/editor/chip-bar";
import { FrontmatterStore } from "@symbiosis-lab/moss-ui/ui/editor/frontmatter-store";
import { setLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';

const SCHEMA = {
  frontmatter: {
    fields: {
      children: {
        type: 'one-of', widget: 'union', priority: 10,
        one_of: [{ type: 'boolean', widget: 'checkbox' }, { type: 'string', widget: 'wikilink-picker' }],
      },
      series: {
        type: 'one-of', widget: 'union', priority: 10,
        one_of: [{ type: 'boolean', widget: 'checkbox' }, { type: 'array', widget: 'wikilink-list-picker' }],
      },
    },
  },
} as never;

(window as unknown as { mountUnion: (lang: string, values: Record<string, unknown>) => void }).mountUnion = (
  lang,
  values,
) => {
  setLocale(lang as never);
  const host = document.createElement('div');
  host.style.cssText = 'width:420px;margin:24px';
  document.body.appendChild(host);
  const store = new FrontmatterStore({ initial: values, requestSave: async () => {} });
  new ChipBar(SCHEMA, store).render(host);
};
