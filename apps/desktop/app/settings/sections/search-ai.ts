/**
 * Search & AI: three switches, one use of the site's pages each (search
 * engines, AI answers, AI training). Each switch is a request, which the line
 * under them says once.
 */

import { searchAiCommands, type AiSettingsView } from '../../platform/search-ai';
import { openExternal } from '@symbiosis-lab/moss-ui/ui/utils/open-external';
import { createToggle } from '@symbiosis-lab/moss-ui/ui/shared/ui/toggle';
import { showToast } from '@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager';
import { t, type UiStringMap } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import type { SettingsSection } from './base-section';

type Use = 'search' | 'answers' | 'training';
type Uses = Record<Use, boolean>;

const USES: Use[] = ['search', 'answers', 'training'];
const DEFAULT_USES: Uses = { search: true, answers: true, training: false };
const WHO_FOLLOWS = 'https://mosspub.com/docs/on-the-web/who-follows/';

export class SearchAiSection implements SettingsSection {
  readonly id = 'ai';

  private container: HTMLElement | null = null;
  private view: AiSettingsView | null = null;

  constructor(private readonly projectPath: string) {}

  async mount(container: HTMLElement): Promise<void> {
    this.container = container;
    const r = await searchAiCommands.getAiSettings(this.projectPath).catch(() => null);
    this.view = r?.status === 'ok' ? r.data : null;
    this.render();
  }

  unmount(): void {
    this.container?.replaceChildren();
    this.container = null;
  }

  private uses(): Uses {
    const v = this.view;
    return v ? { search: v.search, answers: v.answers, training: v.training } : DEFAULT_USES;
  }

  /** Write the whole state, then redraw from what the build now reads. */
  private async save(next: Uses, focusSelector: string): Promise<void> {
    const r = await searchAiCommands
      .saveAiSettings(this.projectPath, next.search, next.answers, next.training)
      .catch((e: unknown) => ({ status: 'error' as const, error: String(e) }));
    if (r.status === 'ok') this.view = r.data;
    else showToast({ what: t('search_ai.save_failed', { err: r.error }), severity: 'Blocking' });
    this.render();
    this.container?.querySelector<HTMLElement>(focusSelector)?.focus();
  }

  private render(): void {
    const container = this.container;
    if (!container) return;
    const uses = this.uses();
    container.replaceChildren(
      ...USES.map((use) => {
        const row = document.createElement('div');
        row.className = 'moss-services-row';
        row.dataset.use = use;
        row.appendChild(createToggle({
          label: t(`search_ai.${use}.label` as keyof UiStringMap),
          description: t(`search_ai.${use}.desc` as keyof UiStringMap),
          checked: uses[use],
          onChange: (on) => void this.save({ ...uses, [use]: on }, `[data-use="${use}"] [role="switch"]`),
        }));
        return row;
      }),
      this.foot(uses),
    );
  }

  private foot(uses: Uses): HTMLElement {
    const foot = document.createElement('div');
    foot.className = 'moss-search-ai__foot';
    const said = document.createElement('span');
    said.textContent = t('search_ai.request');
    foot.append(said, link('who', t('search_ai.who_link'), () => void openExternal(WHO_FOLLOWS)));
    if (USES.some((use) => uses[use] !== DEFAULT_USES[use])) {
      foot.append(link('default', t('search_ai.use_default'), () => void this.save(DEFAULT_USES, '[data-use="search"] [role="switch"]')));
    }
    return foot;
  }
}

function link(action: string, text: string, press: () => void): HTMLButtonElement {
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'moss-link';
  button.dataset.action = action;
  button.textContent = text;
  button.addEventListener('click', press);
  return button;
}
