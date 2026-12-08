/**
 * The Subscribers panel's Newsletter service row: seta, or a service plugin
 * the site connects by a pasted key. Two halves make its state: the folder's
 * `[channels.email] provider` line and seta's connection record. Everything a
 * service is called, links to or checks comes from its plugin's
 * `provider` manifest; nothing here names one. The pasted key lives
 * in this row's memory only, from the paste to the list pick.
 */

import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { createPillInput, createPillSelect } from '@symbiosis-lab/moss-ui/ui/shared/ui/pill-select';
import { manifestWords } from '@symbiosis-lab/moss-ui/ui/shared/ui/site-settings-form';
import { runAction } from '@symbiosis-lab/moss-ui/ui/shared/ui/run-action';

import type {
  ConnectAnswer, Connection, Credential, ListPick, NewsletterPart, NewsletterRefusal, NewsletterStatus, ReplacedKey,
  Result as Answer, Sender, SenderAnswer, SenderSource, ServiceList,
} from '../../../platform/newsletter';

export type { Connection, Credential, NewsletterPart, NewsletterStatus };
export type Result<T> = Answer<T, string>;

/** An installed plugin that provides the newsletter, with its one key. */
export interface ServicePlugin {
  id: string;
  name: string;
  key: Credential;
  /** What the key needs, in the service's own word. */
  needs: string;
  newsletter: NewsletterPart;
  translations: Partial<Record<string, Record<string, string>>>;
}

export interface NewsletterServiceDeps {
  locale: string;
  status(): Promise<Result<NewsletterStatus>>;
  plugins(): Promise<ServicePlugin[]>;
  setService(name: string | null): Promise<Result<null>>;
  connect(key: string, list: ListPick | null): Promise<Result<ConnectAnswer>>;
  pickSender(sender: Sender): Promise<Result<SenderAnswer>>;
  disconnect(): Promise<Result<null>>;
  /** Opens the catalog at its newsletter services. */
  moreServices(): void;
  confirmDisconnect(message: string): Promise<boolean>;
  /** Fills `el` with the plugin's version and any update offer. */
  version(el: HTMLElement, pluginId: string): void;
  confirmRemove(name: string): Promise<boolean>;
  /** Uninstalls the plugin from the folder. */
  remove(pluginId: string): Promise<boolean>;
  toast(what: string): void;
  /** Called when the tab's lamp should change. */
  onAttention(lit: boolean): void;
}

/** What the row holds between seta's answers. */
export type Phase =
  | { at: 'rest' }
  | { at: 'key' }
  | { at: 'checking'; key: string }
  | { at: 'refused'; key: string; refused: NewsletterRefusal | 'shape' }
  | { at: 'lists'; key: string; account: string; lists: ServiceList[]; posting: boolean }
  | { at: 'left'; keyLeft: string | null; replaced: ReplacedKey | null }
  | { at: 'senderRefused' };

export type Scene =
  | { name: 'seta' }
  | { name: 'stillConnected'; service: string }
  | { name: 'offline'; service: string }
  | { name: 'key'; service: string; waiting: number; checking: boolean; error: string | null; alert: 'no_answer' | 'webhooks_full' | null }
  | { name: 'list'; service: string; account: string; lists: ServiceList[]; posting: boolean }
  | { name: 'connected'; service: string; list: string; sending: number }
  | { name: 'paused'; service: string; list: string; line: string }
  | { name: 'keyLeft'; service: string; list: string; line: string }
  | { name: 'sendFrom'; service: string; list: string; senders: SenderSource[]; sender: Sender | null }
  | { name: 'noSender'; service: string; list: string }
  | { name: 'cannotSend'; service: string; list: string }
  | { name: 'senderRefused'; service: string; list: string }
  | { name: 'fromMoss'; service: string; list: string };

/** The paste with the spaces and line breaks a copy carries, or null when it is not this service's key. */
export function keyOf(paste: string, credential: Credential): string | null {
  const key = paste.replace(/\s+/g, '');
  const [fewest, most] = typeof credential.length === 'number' ? [credential.length, credential.length] : credential.length;
  const count = [...key].length;
  return key.startsWith(credential.prefix ?? '') && count >= fewest && count <= most ? key : null;
}

const KEY_ERROR: Partial<Record<NewsletterRefusal | 'shape', (service: string, permission: string) => string>> = {
  shape: (service) => t('newsletter_service.key_not_service', { service }),
  auth: (service) => t('newsletter_service.key_unknown', { service }),
  scopes: (_, permission) => t('newsletter_service.key_not_full', { permission }),
  unreachable: () => t('newsletter_service.unreachable'),
};

/**
 * The scene for the line, seta's answer and the row's own phase. `name` is
 * the service's name; `permission` its word for the access the key needs.
 */
export function scene(status: NewsletterStatus, phase: Phase, name: string, permission: string): Scene {
  if (!status.service) {
    const record = status.seta?.connection;
    return record ? { name: 'stillConnected', service: name } : { name: 'seta' };
  }
  const service = name;
  if (phase.at === 'checking') return { name: 'key', service, waiting: 0, checking: true, error: null, alert: null };
  if (phase.at === 'refused') {
    const alert = phase.refused === 'unknown' ? 'no_answer' : phase.refused === 'webhooks_full' ? 'webhooks_full' : null;
    return { name: 'key', service, waiting: 0, checking: false, error: KEY_ERROR[phase.refused]?.(service, permission) ?? null, alert };
  }
  if (phase.at === 'lists') return { name: 'list', service, account: phase.account, lists: phase.lists, posting: phase.posting };
  if (!status.seta) return { name: 'offline', service };
  const { connection, waiting } = status.seta;
  if (phase.at === 'key' || !connection || connection.state !== 'connected') {
    return { name: 'key', service, waiting: connection ? 0 : waiting, checking: false, error: null, alert: null };
  }
  const list = connection.list ?? '';
  if (phase.at === 'left') {
    const line = phase.replaced
      ? t('newsletter_service.old_key_left', { service, account: phase.replaced.account, id: phase.replaced.keyId })
      : t('newsletter_service.key_left', { service, id: phase.keyLeft ?? '' });
    return { name: 'keyLeft', service, list, line };
  }
  if (connection.pausedFor) {
    const line = {
      key: () => t('newsletter_service.key_refused', { service, count: waiting }),
      list: () => t('newsletter_service.list_gone', { service, list, count: waiting }),
      service: () => t('newsletter_service.not_answering', { service, count: waiting }),
      other: () => t('newsletter_service.not_answering', { service, count: waiting }),
    }[connection.pausedFor]();
    return { name: 'paused', service, list, line };
  }
  if (phase.at === 'senderRefused' || connection.fromMoss?.about === 'sender') return { name: 'senderRefused', service, list };
  if (connection.fromMoss) return { name: 'fromMoss', service, list };
  if (waiting > 0) return { name: 'connected', service, list, sending: waiting };
  if (!connection.canSend) return { name: 'cannotSend', service, list };
  if (connection.senders.length === 0) return { name: 'noSender', service, list };
  return { name: 'sendFrom', service, list, senders: connection.senders, sender: connection.sender };
}

/** The scenes that light the Subscribers tab's lamp. */
export const needsAttention = (s: Scene): boolean => s.name === 'paused' || s.name === 'senderRefused' || s.name === 'fromMoss';

const MORE = '\u0000more';

export function mountNewsletterService(row: HTMLElement, deps: NewsletterServiceDeps): { refresh(): Promise<void> } {
  let status: NewsletterStatus = { service: null, seta: null };
  let plugins: ServicePlugin[] = [];
  let phase: Phase = { at: 'rest' };

  const plugin = (id: string | null) => plugins.find((p) => p.id === id) ?? null;
  const el = <K extends keyof HTMLElementTagNameMap>(tag: K, cls: string, text?: string) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  };
  const line = (label: string | null, ...children: Node[]) => {
    const r = el('div', 'moss-newsletter-service__row');
    r.append(el('span', 'moss-label moss-newsletter-service__label', label ?? ''), ...children);
    return r;
  };
  const button = (text: string, kind: 'primary' | 'secondary' | 'subtle', onClick: (b: HTMLButtonElement) => void) => {
    const b = el('button', kind === 'subtle' ? 'moss-link--subtle' : `moss-btn moss-btn-${kind} moss-btn--small`, text);
    b.type = 'button';
    b.addEventListener('click', () => onClick(b));
    return b;
  };
  const outLink = (text: string, url: string | null | undefined) => {
    const a = el('a', 'moss-link moss-newsletter-service__out', text);
    if (url) { a.href = url; a.target = '_blank'; a.rel = 'noopener'; }
    return a;
  };
  const lamp = (tone: 'current' | 'attention' | 'pending', words: string) => {
    const s = el('span', 'moss-newsletter-service__lamp');
    s.append(el('span', `moss-settings-tabs-dot moss-settings-tabs-dot--${tone}`), document.createTextNode(words));
    s.firstElementChild!.setAttribute('aria-hidden', 'true');
    return s;
  };
  const alert = (...children: Node[]) => {
    const a = el('div', 'moss-newsletter-service__alert');
    a.append(...children);
    return a;
  };

  function serviceMenu(current: string | null): HTMLSelectElement {
    const options = [{ value: '', label: t('newsletter_service.seta') },
      ...plugins.map((p) => ({ value: p.id, label: p.name })),
      { value: MORE, label: t('newsletter_service.more_services') }];
    const select = createPillSelect({ options, value: current ?? '' });
    select.setAttribute('aria-label', t('newsletter_service.label'));
    select.addEventListener('change', () => {
      const picked = select.value;
      if (picked === MORE) { select.value = current ?? ''; deps.moreServices(); return; }
      void runAction({ name: 'settings.newsletter-service', trigger: select, run: () => deps.setService(picked || null),
        onOk: () => { status = { ...status, service: picked || null }; phase = { at: picked ? 'key' : 'rest' }; draw(); } });
    });
    return select;
  }

  function header(service: string, tone: 'current' | 'attention' | 'pending', words: string): HTMLElement {
    const disconnect = button(t('newsletter_service.disconnect'), 'subtle', (b) => void disconnectFrom(service, b));
    return line(t('newsletter_service.label'), lamp(tone, words), el('span', 'moss-newsletter-service__spacer'), disconnect);
  }

  async function disconnectFrom(service: string, trigger: HTMLElement): Promise<void> {
    if (!(await deps.confirmDisconnect(t('newsletter_service.disconnect_confirm', { service })))) return;
    await runAction({ name: 'settings.newsletter-disconnect', trigger, run: deps.disconnect,
      onOk: () => { phase = { at: 'rest' }; deps.toast(t('newsletter_service.disconnected_toast', { service })); } });
    await refresh();
  }

  /** The plugin's version and Remove, under every scene its line is set in. */
  function upkeep(p: ServicePlugin): HTMLElement {
    const version = el('span', 'moss-settings-version-row');
    deps.version(version, p.id);
    const remove = button(t('site_settings.remove'), 'subtle', (b) => void removeService(p, b));
    remove.setAttribute('aria-label', t('channels.click_to_remove', { name: p.name }));
    return line(null, version, el('span', 'moss-newsletter-service__spacer'), remove);
  }

  /**
   * Disconnects first, so seta keeps no key for a service the folder no longer
   * has, then uninstalls, then returns the line to seta. A failed uninstall
   * leaves the line, so Remove stays; a failed line change leaves the menu,
   * where seta is one pick away.
   */
  async function removeService(p: ServicePlugin, trigger: HTMLElement): Promise<void> {
    if (!(await deps.confirmRemove(p.name))) return;
    let uninstalled = false;
    const removed = await runAction({ name: 'settings.newsletter-remove', trigger, run: async (): Promise<Result<null>> => {
      if (status.seta?.connection) {
        const out = await deps.disconnect();
        if (out.status !== 'ok') return out;
      }
      if (!(await deps.remove(p.id))) return { status: 'error', error: p.id };
      uninstalled = true;
      return deps.setService(null);
    }, failMessage: (error) => (uninstalled ? t('action.failed', { error }) : t('plugin.remove_failed', { name: p.name })) });
    if (removed !== undefined) phase = { at: 'rest' };
    await refresh();
  }

  function keySteps(p: ServicePlugin): HTMLElement {
    const words = manifestWords(p.translations as Record<string, Record<string, string>>, deps.locale);
    const ol = el('ol', 'moss-newsletter-service__steps');
    p.newsletter.steps.forEach((step, i) => {
      const li = el('li', '');
      // `{name}` is the key's name, always `moss`, which seta looks for; `{permission}` the service's own word.
      const parts = words(step).replaceAll('{permission}', p.needs).split('{name}');
      parts.forEach((part, j) => {
        if (j > 0) li.append(el('code', 'moss-newsletter-service__mono', 'moss'));
        li.append(document.createTextNode(part));
      });
      if (i === 0) {
        const a = outLink(`${li.textContent} ↗`, p.key.url);
        li.replaceChildren(a);
      }
      ol.append(li);
    });
    return ol;
  }

  function keyField(p: ServicePlugin, s: Extract<Scene, { name: 'key' }>): Node[] {
    const input = createPillInput({ value: '', placeholder: '' });
    input.type = 'password';
    input.id = 'moss-newsletter-service-key';
    input.autocomplete = 'off';
    if (s.error) { input.setAttribute('aria-invalid', 'true'); input.setAttribute('aria-describedby', 'moss-newsletter-service-error'); }
    if (phase.at === 'refused' || phase.at === 'checking') input.value = phase.key;
    const connectButton = button(s.checking ? t('newsletter_service.connecting') : t('newsletter_service.connect'), 'primary', () => void connect(p, input.value, null, connectButton));
    if (s.checking) connectButton.setAttribute('aria-busy', 'true');
    const label = el('label', 'moss-label moss-newsletter-service__label', t('newsletter_service.api_key'));
    label.htmlFor = input.id;
    const field = el('div', 'moss-newsletter-service__row');
    field.append(label, input, connectButton);
    const out: Node[] = [field];
    if (s.error) {
      const error = el('div', 'moss-newsletter-service__error', s.error);
      error.id = 'moss-newsletter-service-error';
      out.push(error);
    }
    if (s.alert) {
      const tryAgain = button(t('newsletter_service.try_again'), 'secondary', (b) => void connect(p, input.value, null, b));
      out.push(s.alert === 'no_answer'
        ? alert(lamp('attention', t('newsletter_service.no_answer', { service: s.service })), tryAgain)
        : alert(lamp('attention', t('newsletter_service.webhooks_full', { service: s.service })),
          outLink(t('newsletter_service.remove_webhook', { service: s.service }), p.newsletter.webhooks_url), tryAgain));
    }
    return out;
  }

  async function connect(p: ServicePlugin, paste: string, list: ListPick | null, trigger: HTMLElement): Promise<void> {
    const key = list ? (phase.at === 'lists' ? phase.key : '') : keyOf(paste, p.key);
    if (!key) { phase = { at: 'refused', key: paste, refused: 'shape' }; draw(); return; }
    phase = list && phase.at === 'lists' ? { ...phase, posting: true } : { at: 'checking', key };
    draw();
    const answer = await runAction({ name: 'settings.newsletter-connect', trigger, run: () => deps.connect(key, list) });
    if (!answer) { phase = { at: 'refused', key, refused: 'unreachable' }; draw(); return; }
    if (answer.kind === 'refused') phase = { at: 'refused', key, refused: answer.refused };
    else if (answer.kind === 'lists') phase = { at: 'lists', key, account: answer.account, lists: answer.lists, posting: false };
    else {
      deps.toast(t('newsletter_service.connected_toast', { service: p.name, list: answer.list.name }));
      const left = answer.keyLeft !== null || answer.replacedKeyLeft !== null;
      phase = left ? { at: 'left', keyLeft: answer.keyLeft, replaced: answer.replacedKeyLeft } : { at: 'rest' };
      await refresh();
      return;
    }
    draw();
  }

  function listPick(p: ServicePlugin, s: Extract<Scene, { name: 'list' }>): Node[] {
    const NEW = '\u0000new';
    const options = [{ value: '', label: '' }, ...s.lists.map((l) => ({ value: l.id, label: `${l.name} · ${l.count.toLocaleString(deps.locale)}` })),
      { value: NEW, label: t('newsletter_service.new_list') }];
    const select = createPillSelect({ options, value: '' });
    select.setAttribute('aria-label', t('newsletter_service.list'));
    if (s.posting) select.setAttribute('aria-disabled', 'true');
    const out: Node[] = [line(t('newsletter_service.label'), serviceMenu(p.id), el('span', 'moss-newsletter-service__muted', s.account)),
      line(t('newsletter_service.list'), select)];
    select.addEventListener('change', () => {
      if (s.posting || !select.value) return;
      if (select.value !== NEW) { void connect(p, '', select.value, select); return; }
      const name = createPillInput({ value: '', placeholder: t('newsletter_service.new_list_name') });
      name.setAttribute('aria-label', t('newsletter_service.new_list_name'));
      const make = button(t('newsletter_service.connect'), 'primary', (b) => {
        if (name.value.trim()) void connect(p, '', { new: name.value.trim() }, b);
      });
      row.append(line(null, name, make));
      name.focus();
    });
    return out;
  }

  function senderPick(s: Extract<Scene, { name: 'sendFrom' }>): HTMLElement {
    const value = (src: SenderSource) => ('domain' in src ? `@${src.domain}` : src.email);
    const options = s.senders.map((src) => ({ value: value(src),
      label: 'domain' in src ? t('newsletter_service.address_at', { domain: src.domain }) : `${src.name} <${src.email}>` }));
    const select = createPillSelect({ options, value: s.sender?.email ?? '' });
    select.setAttribute('aria-label', t('newsletter_service.send_from'));
    select.addEventListener('change', () => {
      const src = s.senders.find((x) => value(x) === select.value);
      if (!src || 'domain' in src) return;
      void runAction({ name: 'settings.newsletter-sender', trigger: select, run: () => deps.pickSender(src), onOk: (answer) => {
        if (answer.kind === 'saved') deps.toast(t('newsletter_service.sender_saved_toast', { address: answer.sender.email }));
        else phase = answer.refused === 'cannot_send' ? phase : { at: 'senderRefused' };
        void refresh();
      } });
    });
    return line(t('newsletter_service.send_from'), select);
  }

  function draw(): void {
    // With no line, a record left in seta is the one installed service's.
    const p = plugin(status.service) ?? (status.seta?.connection ? plugins[0] ?? null : null);
    const name = p?.name ?? status.service ?? '';
    const s = scene(status, phase, name, p?.needs ?? '');
    deps.onAttention(needsAttention(s));
    row.dataset.scene = s.name;
    const reconnect = (text: string) => button(text, 'primary', () => { phase = { at: 'key' }; draw(); });
    const parts: Node[] = (() => {
      switch (s.name) {
        case 'seta': return [line(t('newsletter_service.label'), serviceMenu(null))];
        case 'stillConnected': return [line(t('newsletter_service.label'), serviceMenu(null),
          el('span', 'moss-newsletter-service__muted', t('newsletter_service.still_connected', { service: s.service })),
          el('span', 'moss-newsletter-service__spacer'),
          button(t('newsletter_service.disconnect'), 'subtle', (b) => void disconnectFrom(s.service, b)))];
        case 'offline': return [line(t('newsletter_service.label'), serviceMenu(status.service),
          el('span', 'moss-newsletter-service__muted', t('newsletter_service.unreachable')))];
        case 'key': {
          const menu = line(t('newsletter_service.label'), serviceMenu(status.service));
          if (s.waiting > 0) menu.append(el('span', 'moss-newsletter-service__muted', t('newsletter_service.waiting', { count: s.waiting })));
          return p ? [menu, ...(s.alert === 'no_answer' ? [] : [keySteps(p)]), ...keyField(p, s)] : [menu];
        }
        case 'list': return p ? listPick(p, s) : [];
        case 'connected': return [header(s.service, 'pending', t('newsletter_service.catching_up', { service: s.service, list: s.list, count: s.sending }))];
        case 'paused': return [header(s.service, 'attention', t('newsletter_service.connected', { service: s.service, list: s.list })),
          alert(lamp('attention', s.line), reconnect(t('newsletter_service.reconnect')))];
        case 'keyLeft': {
          const url = p?.key.url;
          return [header(s.service, 'current', t('newsletter_service.connected', { service: s.service, list: s.list })),
            alert(lamp('attention', s.line), outLink(t('newsletter_service.delete_in', { service: s.service }), url),
              button(t('newsletter_service.done'), 'subtle', () => { phase = { at: 'rest' }; draw(); }))];
        }
        case 'sendFrom': return [header(s.service, 'current', t('newsletter_service.connected', { service: s.service, list: s.list })), senderPick(s)];
        case 'noSender': return [header(s.service, 'current', t('newsletter_service.connected', { service: s.service, list: s.list })),
          alert(lamp('attention', t('newsletter_service.sending_from_moss')),
            outLink(t('newsletter_service.add_sender', { service: s.service }), p?.newsletter.senders_url),
            button(t('newsletter_service.try_again'), 'secondary', () => void refresh()))];
        case 'cannotSend': return [header(s.service, 'current', t('newsletter_service.connected', { service: s.service, list: s.list })),
          alert(reconnect(t('newsletter_service.reconnect_to_send', { service: s.service })))];
        case 'fromMoss': return [header(s.service, 'current', t('newsletter_service.connected', { service: s.service, list: s.list })),
          alert(lamp('attention', t('newsletter_service.sending_from_moss')))];
        case 'senderRefused': return [header(s.service, 'attention', t('newsletter_service.connected', { service: s.service, list: s.list })),
          alert(lamp('attention', t('newsletter_service.sender_refused', { service: s.service })), reconnect(t('newsletter_service.reconnect')))];
      }
    })();
    if (p && p.id === status.service && s.name !== 'list') parts.push(upkeep(p));
    row.replaceChildren(...parts);
  }

  async function refresh(): Promise<void> {
    const [next, installed] = await Promise.all([deps.status(), deps.plugins()]);
    plugins = installed;
    if (next.status === 'ok') status = next.data;
    if (phase.at === 'refused' || phase.at === 'checking') phase = { at: 'rest' };
    draw();
  }

  draw();
  void refresh();
  return { refresh };
}
