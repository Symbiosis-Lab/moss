/**
 * The Analytics row's plugin line: an installed plugin that counts the site's
 * visits, connected by a pasted key. Connected, it names the plugin; not yet,
 * it holds the key field. The key goes straight to the app, which keeps it.
 */

import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { createPillInput } from '@symbiosis-lab/moss-ui/ui/shared/ui/pill-select';
import { runAction } from '@symbiosis-lab/moss-ui/ui/shared/ui/run-action';

/** An installed plugin with an analytics part and a key sign-in. */
export interface AnalyticsPlugin { id: string; name: string; needs: string | null }

/** Why the plugin did not connect, as the app's `PartRefusal` says it. */
export type Refusal =
  | { kind: 'not_served' } | { kind: 'sign_in' } | { kind: 'missing_permission'; needs: string | null }
  | { kind: 'wrong_key'; shape: string } | { kind: 'failed'; message: string };

export interface AnalyticsServiceDeps {
  plugins(): Promise<AnalyticsPlugin[]>;
  /** The plugin the site's analytics names, if any. */
  connected(): Promise<string | null>;
  connect(plugin: string, key: string): Promise<{ refused: Refusal | null }>;
}

type Answer<T, E> = { status: 'ok'; data: T } | { status: 'error'; error: E };

/** The app's commands this line calls, as the bindings type them; mirrored because depcruise admits no new importer of bindings, type-only included. */
export interface AnalyticsCommands {
  getInstalledPluginConfigs(): Promise<Answer<Array<{
    plugin_id: string; plugin_name: string; account: { kind: string } | null; provider: Array<{ part: string; needs?: string | null }>;
  }>, string>>;
  analyticsPlugin(folderPath: string): Promise<Answer<string | null, string>>;
  connectAnalytics(folderPath: string, plugin: string, key: string | null): Promise<Answer<string, Refusal>>;
}

export function analyticsServiceDeps(commands: AnalyticsCommands, folder: string): AnalyticsServiceDeps {
  return {
    plugins: async () => {
      const r = await commands.getInstalledPluginConfigs();
      if (r.status !== 'ok') return [];
      return r.data.flatMap(({ plugin_id: id, plugin_name: name, account, provider }) => {
        const part = provider.find((e) => e.part === 'analytics');
        return part && account?.kind === 'key' ? [{ id, name, needs: part.needs ?? null }] : [];
      });
    },
    connected: async () => {
      const r = await commands.analyticsPlugin(folder);
      return r.status === 'ok' ? r.data : null;
    },
    connect: async (plugin, key) => {
      const r = await commands.connectAnalytics(folder, plugin, key);
      return { refused: r.status === 'ok' ? null : r.error };
    },
  };
}

/** The newsletter row's key words, which say the same of any pasted key. */
export function refusalWords(r: Refusal, p: AnalyticsPlugin): string {
  switch (r.kind) {
    case 'wrong_key': return `${t('newsletter_service.key_not_service', { service: p.name })} ${r.shape}`;
    case 'sign_in': return t('newsletter_service.key_unknown', { service: p.name });
    case 'missing_permission': return t('newsletter_service.key_not_full', { permission: r.needs ?? p.needs ?? '' });
    case 'not_served': return t('newsletter_service.no_answer', { service: p.name });
    case 'failed': return r.message;
    default: { const unknown: never = r; return unknown; }
  }
}

/**
 * Places the Analytics row, which has no switch, only when such a plugin is installed. With
 * several installed and none connected it offers the first: one exists today.
 */
export async function mountAnalyticsService(place: (row: HTMLElement) => void, deps: AnalyticsServiceDeps): Promise<void> {
  const read = await Promise.all([deps.plugins(), deps.connected()]).catch((e: unknown) => { console.warn('[services] analytics plugins:', e); return null; });
  if (!read) return;
  const [plugins, connected] = read;
  const p = plugins.find((x) => x.id === connected) ?? plugins[0];
  if (!p) return;
  const row = document.createElement('div');
  row.className = 'moss-services-row';
  row.dataset.service = 'analytics';
  const body = document.createElement('div');
  body.className = 'moss-toggle__body';
  const label = document.createElement('span');
  label.className = 'moss-toggle__label';
  label.textContent = t('services.analytics.label');
  const desc = document.createElement('span');
  desc.className = 'moss-toggle__description';
  desc.textContent = t('services.analytics.desc');
  body.append(label, desc);
  const line = document.createElement('div');
  line.className = 'moss-services-row__helper';
  row.append(body, line);
  place(row);

  const countedBy = () => {
    const again = document.createElement('button');
    again.type = 'button';
    again.className = 'moss-link--subtle';
    again.textContent = t('newsletter_service.reconnect');
    again.addEventListener('click', () => keyField(true));
    line.replaceChildren(`${t('services.analytics.counted_by', { service: p.name })} `, again);
  };
  function keyField(focus: boolean): void {
    const input = createPillInput({ type: 'password', placeholder: t('newsletter_service.api_key'), ariaLabel: `${p.name} ${t('newsletter_service.api_key')}` });
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'moss-btn moss-btn-primary moss-btn--small';
    button.textContent = t('newsletter_service.connect');
    const said = document.createElement('div');
    said.setAttribute('role', 'status');
    button.addEventListener('click', async () => {
      said.textContent = '';
      const answer = await runAction({ name: 'settings.analytics-connect', trigger: button, busyLabel: t('newsletter_service.connecting'), run: () => deps.connect(p.id, input.value.trim()) });
      if (!answer) return;
      if (answer.refused) { said.textContent = refusalWords(answer.refused, p); return; }
      countedBy();
    });
    line.replaceChildren(`${p.name} `, input, button, said);
    if (focus) input.focus();
  }
  if (p.id === connected) countedBy(); else keyField(false);
}
