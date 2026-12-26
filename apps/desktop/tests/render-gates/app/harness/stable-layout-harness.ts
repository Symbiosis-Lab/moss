/** Shipped controllers, with held IPC and events at the desktop bridge. */
import '../../../../app/platform/desktop-host';
import { DeploymentSection } from '../../../../app/settings/sections/deployment';
import { DomainPanelController } from '../../../../app/settings/sections/deployment/domain-panel';
import { SubscribersSection } from '../../../../app/settings/sections/subscribers';
import { eventBus, Events } from '@symbiosis-lab/moss-ui/ui/context/event-bus';
import { SetupPanel } from '../../../../app/settings/sections/deployment/setup-panel';
import { SettingsModal } from '../../../../app/settings/settings-modal';
import { reportPublishProgress } from '../../../../app/shared/publish-progress';
import { ServicesSection } from '../../../../app/settings/sections/services';
import { SearchAiSection } from '../../../../app/settings/sections/search-ai';
import { AnalyticsSection } from '../../../../app/settings/sections/analytics';
import { FormsSection } from '../../../../app/settings/sections/forms';
import { ChannelsSection, PluginSection } from '../../../../app/settings/sections/plugin';
import { setLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import type { PluginConfigInfo } from '../../../../app/bindings';
import booking from './fixtures/booking-site-settings.json';
import accounts from './fixtures/plugin-accounts.json';

const snapshot = {
  is_purchased: false, started_at: 0, last_tick_at: 0,
  hostname: [{ host: 'example.com', kind: 'apex', is_canonical: true }],
  probe: [{ kind: 'reachable', host: 'example.com', state: 'failed' }],
};
const calls: { cmd: string; args?: Record<string, unknown> }[] = [];
const callbacks = new Map<number, (event: unknown) => void>();
const listeners = new Map<string, Set<number>>();
const held = new Set<string>();
const releases = new Map<string, { resolve(value: unknown): void; reject(error: unknown): void }>();
const subscribers = ['a', 'b', 'c'].map((name) => ({
  email: `${name}@example.com`, scope: '', status: 'confirmed', subscribedAt: '2026-06-01', legacyPreScope: false,
}));
const answers: Record<string, unknown> = {
  deployment_setup_get_snapshot: snapshot,
  email_site_langs: [], email_list_subscribers: subscribers,
  readers_to_add: { count: 0, when: 'daily_limit', not_added: [] }, email_sync_subscribers: false,
  get_deployment_status: { has_deployment: false, url: null },
  get_identity: { pubkey: 'p', email: 'owner@example.com' },
  get_deploy_targets: { targets: [{ id: 'moss', name: 'moss hosting' }], current: 'moss' },
  get_available_channels: [],
  get_domain_status: { domain: 'example.com', dns_configured: false, deploy_method: 'moss', site_id: 'gate',
    dns_target: { records: [{ record_type: 'A', name: '@', value: '192.0.2.1' }] } },
  get_domain_status_for_host: { dns_ok: false, cert_ok: false, last_checked: 0, first_configured_at: null },
  get_hosting_environment: { site_suffix: '.mosspub.com', is_production: false, environment: 'staging', site_name: null },
  check_subscription_status: { plan: 'trial', active: true, daysRemaining: 10 },
  get_assignable_domains: [], get_moss_seta_url: 'http://127.0.0.1',
  suggest_domains_fast: { lookup: [], suggestions: [], available_count: 0 },
  suggest_domains_extended: { lookup: [], suggestions: [], available_count: 0 },
  probe_domain: { host: 'example.com', checked_at: 1, https: { kind: 'silent', reason: 'connection refused' },
    records: [{ status: 'missing', expected: { record_type: 'A', name: '@', value: '192.0.2.1' } }] },
  get_domain_cdn: { cdn_status: 'disabled' },

};
let nextId = 0;
let unmount = () => {};
Object.assign(globalThis, {
  __TAURI__: { core: {} },
  __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
  __TAURI_INTERNALS__: {
    transformCallback: (fn: (event: unknown) => void) => { callbacks.set(++nextId, fn); return nextId; },
    unregisterCallback: (id: number) => callbacks.delete(id),
    invoke: async (cmd: string, args?: Record<string, unknown>) => {
      calls.push({ cmd, args });
      if (cmd === 'plugin:event|listen') {
        const event = args!.event as string;
        const ids = listeners.get(event) ?? new Set<number>();
        ids.add(args!.handler as number); listeners.set(event, ids);
        return args!.handler;
      }
      if (cmd === 'plugin:event|unlisten') {
        listeners.get(args!.event as string)?.delete(args!.eventId as number); return;
      }
      if (held.has(cmd)) return new Promise((resolve, reject) => releases.set(cmd, { resolve, reject }));
      return answers[cmd] ?? null;
    },
  },
  layoutGate: {
    calls, snapshot, answers,
    hold: (cmd: string) => held.add(cmd),
    release: (cmd: string, fail = false) => {
      held.delete(cmd);
      const pending = releases.get(cmd); releases.delete(cmd);
      if (fail) pending?.reject('held failure'); else pending?.resolve(answers[cmd] ?? null);
    },
    emit: (event: string, payload: unknown) => {
      for (const id of listeners.get(event) ?? []) callbacks.get(id)?.({ event, id, payload });
    },
    unmount: () => unmount(),
    refreshSubscribers: () => eventBus.emit(Events.EMAIL_SUBSCRIBERS_CHANGED, {}),
    /** What the publish button reports; it lives outside Settings, which only reads it. */
    reportPublishProgress,
    /** The whole Settings modal on one of its pages, with every page registered. */
    openSettings: async (section: string, locale: string) => {
      setLocale(locale as Parameters<typeof setLocale>[0]);
      const plugin = (id: string, name: string, more: object) => ({
        plugin_id: id, plugin_name: name, settings: [], config_values: {}, declared_credentials: [],
        login_capable: false, runs_binaries: [], runs_any_binary: false, site_settings: null, translations: {}, ...more,
      }) as unknown as PluginConfigInfo;
      const modal = new SettingsModal();
      modal.registerSection(new DeploymentSection('/gate/folder'), 'deployment');
      modal.registerSection(new ServicesSection({ projectPath: '/gate/folder' } as ConstructorParameters<typeof ServicesSection>[0]));
      modal.registerSection(new SearchAiSection('/gate/folder'));
      modal.registerSection(new AnalyticsSection());
      modal.registerSection(new SubscribersSection({ projectPath: '/gate/folder' }));
      modal.registerSection(new FormsSection({ projectPath: '/gate/folder', openPage() {}, editPage() {}, onAttention() {} } as ConstructorParameters<typeof FormsSection>[0]));
      // Mastodon 0.3.1's Account setting, whose row Channels draws under the name.
      const account = { settings: [{ key: 'account', type: 'acct', label: 'Account', placeholder: '@name@server' }] };
      modal.registerSection(new ChannelsSection(accounts.map(({ manifest }) => plugin(manifest.name, manifest.display_name, { login_capable: true, ...(manifest.name === 'mastodon' && { site_settings: account }) })), { email: true }));
      modal.registerSection(new PluginSection(plugin('booking', booking.plugin_name, { site_settings: booking.site_settings, translations: booking.translations })));
      await modal.open(section);
    },
    mount: async (kind = 'setup') => {
      const host = document.createElement('div');
      host.id = 'controller';
      host.className = 'moss-modal moss-modal--settings visible';
      host.style.cssText = 'position:static;display:block;transform:none;box-shadow:none;width:540px;padding:16px;height:auto;';
      document.body.appendChild(host);
      if (kind === 'domain-panel') {
        host.innerHTML = '<div class="moss-info-grid"><div class="moss-field moss-field--inline" data-field="domain"><span class="moss-label">Domain</span><div class="moss-field-body"></div></div></div>';
        const panel = new DomainPanelController(host.querySelector<HTMLElement>('.moss-field-body')!, {
          ariaLabel: 'Domain', placeholder: 'Search', onOpen() {}, onInput() {}, onEscape() {}, openUrl() {}, copy() {}, onQuietLink() {},
        });
        Object.assign((globalThis as any).layoutGate, { renderDomain: (input: any) => panel.render(input) });
        panel.render({ panel: null, pillValue: 'first.example' });
        unmount = () => panel.destroy();
        return;
      }
      if (kind.startsWith('deployment')) answers.get_deployment_status = { has_deployment: true, url: 'https://example.com' };
      if (kind === 'deployment-email') answers.get_identity = { pubkey: 'p', email: null };
      const panel = kind.startsWith('deployment') ? new DeploymentSection('/gate/folder')
        : kind === 'subscribers' ? new SubscribersSection({ projectPath: '/gate/folder' }) : new SetupPanel(host);
      unmount = () => panel.unmount();
      await panel.mount(host);
    },
  },
});
