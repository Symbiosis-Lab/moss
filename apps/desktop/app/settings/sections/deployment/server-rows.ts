/**
 * The rows that describe "Your own server" in Settings › Publishing, below
 * the Host row: one Server field, the Address, and the steps of a check that
 * runs by itself once the Server is saved.
 *
 * The Server takes `deploy@example.com:/var/www/html`, an `sftp://` line, or
 * just `deploy@example.com`, and then the check finds the web folder the
 * address shows. The Address is the folder's own; Edit replaces it. When the
 * server refuses moss's key, Connect signs in once with the person's own ssh
 * (or the server's password) and adds it; the key line shows only when
 * nothing the person has signs in. Commands come by injection, so this file
 * imports neither `bindings` nor `platform/*`.
 */

import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { createInfoRow } from '../../settings-ui';
import { createCodeWithCopy } from '@symbiosis-lab/moss-ui/ui/shared/ui/copy-button';
import { createPillInput } from '@symbiosis-lab/moss-ui/ui/shared/ui/pill-select';

type Result<T> = { status: 'ok'; data: T } | { status: 'error'; error: string };

export interface ServerFieldsLike {
  user: string;
  host: string;
  folder: string;
}

export interface ServerRowsLike {
  server: ServerFieldsLike | null;
  address: string | null;
  key: string;
}

/** Why a step failed, typed: `kind` names the refusal, the rest fill its sentence. */
export type RefusalLike = { kind: string; reason?: string } & Record<string, string | number | undefined>;

export interface CheckStepLike {
  kind: 'reach' | 'trust' | 'sign_in' | 'write' | 'address';
  passed: boolean;
  refusal: RefusalLike | null;
}

export interface CheckedLike {
  steps: CheckStepLike[];
  trust: string | null;
  authorized_key: string | null;
  /** Web folders to pick from, when several take files and the address showed none. */
  folders: string[];
  address: string;
  /** The folder checked: the one found when none was given. */
  folder: string;
}

/** A publish can go ahead once moss has written in the server's folder. */
export function canPublish(checked: CheckedLike): boolean {
  return checked.steps.some((s) => s.kind === 'write' && s.passed);
}

export interface ServerRowsDeps {
  rows(): Promise<Result<ServerRowsLike>>;
  saveServer(text: string): Promise<Result<ServerFieldsLike>>;
  saveAddress(url: string): Promise<Result<null>>;
  check(trust: string | null): Promise<Result<CheckedLike>>;
  /** Add moss's key with the person's own ssh, or `password` once, then check. */
  connect(password: string | null): Promise<Result<CheckedLike>>;
  copy(text: string): Promise<void>;
  /** Called whenever what a publish needs changes: where it goes, and whether Check passed. */
  onState?(state: ServerState): void;
}

export interface ServerState {
  /** The host the site is served at: the Address's, else the server's. */
  host: string | null;
  passed: boolean;
}

export interface ServerRows {
  mount(grid: HTMLElement): void;
  destroy(): void;
}

/** The Server field's text: `user@host:/folder`, or `sftp://` when it carries a port. */
export function serverText(f: ServerFieldsLike): string {
  const [host, port] = f.host.split(/:(?=\d+$)/);
  if (port) return `${f.user}@${f.host}${f.folder}`;
  return f.folder ? `${f.user}@${host}:${f.folder}` : `${f.user}@${host}`;
}

/** The command that appends the key line on a server that still takes a password. */
export function addKeyCommand(f: ServerFieldsLike, key: string): string {
  const [host, port] = f.host.split(/:(?=\d+$)/);
  const p = port ? `-p ${port} ` : '';
  return `ssh ${p}${f.user}@${host} 'mkdir -p ~/.ssh && echo "${key}" >> ~/.ssh/authorized_keys'`;
}

type StringKey = Parameters<typeof t>[0];

/** A step in this app's language: what it proved, or why it stopped. */
export function stepText(step: CheckStepLike, f: ServerFieldsLike, address = ''): string {
  const r = step.refusal;
  if (!r) {
    const host = f.host.replace(/:\d+$/, '');
    return t(`deployment.server.step.${step.kind}` as StringKey, { host, user: f.user, folder: f.folder, address });
  }
  return t(`deployment.server.refusal.${r.kind}` as StringKey, r as Record<string, string | number>);
}

/** Refusals that ask the person something rather than stop them. */
const QUESTIONS = new Set(['unknown_host_key', 'which_folder', 'not_served', 'key_refused', 'needs_password']);
/** Sign-in refusals Connect gets past. */
const CONNECTS = new Set(['key_refused', 'needs_password', 'password_refused']);

export function createServerRows(deps: ServerRowsDeps): ServerRows {
  let destroyed = false;
  let owned: HTMLElement[] = [];
  let data: ServerRowsLike | null = null;

  const fields: ServerFieldsLike = { user: '', host: '', folder: '' };
  let server: HTMLInputElement;
  let serverCaption: HTMLElement;
  let address: HTMLInputElement;
  let addressText: HTMLElement;
  let addressCaption: HTMLElement;
  let keyRow: HTMLElement;
  let ledger: HTMLElement;
  let checkButton: HTMLButtonElement;
  let passed = false;

  function report(): void {
    let host: string | null = null;
    try {
      if (address.value.trim()) host = new URL(address.value.trim()).host;
    } catch {
      host = null;
    }
    host ??= fields.host ? fields.host.replace(/:\d+$/, '') : null;
    deps.onState?.({ host, passed });
  }

  function caption(text: string, warn = false): HTMLElement {
    const el = document.createElement('div');
    el.className = warn ? 'moss-field-caption moss-field-caption--warn' : 'moss-field-caption';
    el.textContent = text;
    return el;
  }

  function link(action: string, text: string, onClick: () => void): HTMLButtonElement {
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'moss-link';
    button.setAttribute('data-action', action);
    button.textContent = text;
    button.addEventListener('click', onClick);
    return button;
  }

  function body(...children: (HTMLElement | string)[]): HTMLElement {
    const el = document.createElement('div');
    el.append(...children);
    return el;
  }

  async function saveServer(text: string): Promise<void> {
    if (!text) return;
    const res = await deps.saveServer(text);
    if (destroyed) return;
    ledger.replaceChildren();
    passed = false;
    report();
    if (res.status === 'error') {
      serverCaption.replaceChildren(caption(res.error, true));
      return;
    }
    serverCaption.replaceChildren();
    Object.assign(fields, res.data);
    server.value = serverText(res.data);
    await runCheck();
  }

  async function saveAddress(): Promise<void> {
    const res = await deps.saveAddress(address.value.trim());
    if (destroyed) return;
    addressCaption.replaceChildren();
    if (res.status === 'error') {
      addressCaption.appendChild(caption(res.error, true));
      return;
    }
    report();
    await runCheck();
  }

  function stepRow(step: CheckStepLike, checked: CheckedLike): HTMLElement {
    const state = step.passed ? 'ok' : QUESTIONS.has(step.refusal?.kind ?? '') ? 'warn' : 'failed';
    const li = document.createElement('li');
    li.className = `moss-setup-row moss-setup-row--${state}`;
    li.setAttribute('data-step', step.kind);
    const icon = document.createElement('span');
    icon.className = `moss-setup-row__icon moss-setup-row__icon--${state}`;
    const label = document.createElement('span');
    label.className = 'moss-setup-row__label';
    label.textContent = stepText(step, fields, checked.address);
    li.append(icon, label);
    if (!step.passed && step.kind === 'trust' && checked.trust) {
      const trust = checked.trust;
      li.append(action(link('server-trust', t('deployment.server.trust'), () => void runCheck(trust))));
    }
    if (!step.passed && CONNECTS.has(step.refusal?.kind ?? '')) li.append(connectControls(step.refusal!.kind));
    if (step.refusal?.kind === 'which_folder') {
      for (const folder of checked.folders) {
        const pick = link('server-folder', folder, () => void saveServer(serverText({ ...fields, folder })));
        li.append(' · ', pick);
      }
    }
    return li;
  }

  /** A row's own action, on its line under the row's message. */
  function action(...children: (HTMLElement | string)[]): HTMLElement {
    const el = document.createElement('div');
    el.className = 'moss-setup-row__action';
    el.append(...children);
    return el;
  }

  /** Connect, with a password field once the server asks for one. */
  function connectControls(kind: string): HTMLElement {
    const wrap = action();
    const asks = kind !== 'key_refused';
    const password = createPillInput({ type: 'password', ariaLabel: t('deployment.server.password'), placeholder: t('deployment.server.password'), value: '' });
    password.setAttribute('data-field', 'server-password');
    password.autocomplete = 'current-password';
    const go = link('server-connect', t('deployment.server.connect'), () => {
      go.disabled = true;
      go.textContent = t('deployment.server.connecting');
      void show(deps.connect(asks ? password.value : null));
    });
    password.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && password.value) go.click();
    });
    if (asks) wrap.append(password, ' ');
    wrap.append(go, caption(t('deployment.server.connect_caption')));
    if (asks) queueMicrotask(() => password.focus());
    return wrap;
  }

  async function runCheck(trust: string | null = null): Promise<void> {
    checkButton.disabled = true;
    checkButton.textContent = t('deployment.server.checking');
    await show(deps.check(trust));
  }

  async function show(pending: Promise<Result<CheckedLike>>): Promise<void> {
    const res = await pending;
    if (destroyed) return;
    checkButton.disabled = false;
    checkButton.textContent = t('deployment.server.check');
    passed = res.status === 'ok' && canPublish(res.data);
    // Checks run by themselves; Check is offered only to retry after a fix on the server.
    checkButton.hidden = passed;
    report();
    if (res.status === 'error') {
      ledger.replaceChildren(caption(res.error, true));
      return;
    }
    if (!address.value.trim()) addressText.textContent = res.data.address;
    // The check may have found the folder: the field and the Write row name it.
    if (res.data.folder !== fields.folder) {
      fields.folder = res.data.folder;
      server.value = serverText(fields);
      server.dispatchEvent(new Event('input'));
    }
    const stop = res.data.steps.find((s) => !s.passed)?.refusal?.kind;
    // A row with its own action needs no Check beside it.
    checkButton.hidden = passed || stop === 'unknown_host_key' || stop === 'which_folder' || CONNECTS.has(stop ?? '');
    keyRow.hidden = !res.data.authorized_key || stop !== 'keys_only';
    const list = document.createElement('ul');
    list.className = 'moss-setup-status__rows';
    for (const step of res.data.steps) list.appendChild(stepRow(step, res.data));
    ledger.replaceChildren(list);
  }

  function render(grid: HTMLElement): void {
    const d = data!;
    const add = (el: HTMLElement) => {
      owned.push(el);
      grid.appendChild(el);
    };
    const onChange = (input: HTMLInputElement, save: () => Promise<void>) => {
      input.addEventListener('change', () => void save());
      input.addEventListener('keydown', (e) => {
        if (e.key === 'Enter') input.blur();
      });
    };

    const serverLabel = t('deployment.label.server');
    server = createPillInput({ type: 'text', ariaLabel: serverLabel, placeholder: 'deploy@example.com', value: d.server ? serverText(d.server) : '' });
    server.setAttribute('data-field', 'server-server');
    // The typed line is the whole setup, so the field shows all of it (capped at the column).
    const fit = () => { server.size = Math.max(20, server.value.length + 1); };
    server.addEventListener('input', fit);
    fit();
    serverCaption = document.createElement('div');
    onChange(server, () => saveServer(server.value.trim()));
    add(createInfoRow(serverLabel, body(server, serverCaption)));

    const addressLabel = t('deployment.label.address');
    address = createPillInput({ type: 'url', ariaLabel: addressLabel, placeholder: 'https://www.example.com', value: d.address ?? '' });
    address.setAttribute('data-field', 'server-address');
    address.hidden = true;
    addressText = document.createElement('span');
    addressText.setAttribute('data-slot', 'server-address');
    addressText.textContent = d.address ?? '';
    const edit = link('server-address-edit', t('deployment.server.edit'), () => {
      edit.hidden = true;
      addressText.hidden = true;
      address.hidden = false;
      address.focus();
    });
    addressCaption = document.createElement('div');
    onChange(address, saveAddress);
    add(createInfoRow(addressLabel, body(addressText, ' ', edit, address, addressCaption)));

    const copyCommand = link('server-copy-command', t('deployment.server.copy_command'), () => void deps.copy(addKeyCommand(fields, d.key)));
    copyCommand.className = 'moss-link--subtle';
    keyRow = createInfoRow(t('deployment.label.key'), body(createCodeWithCopy({ text: d.key, slot: 'server-key' }), caption(t('deployment.server.key_caption')), copyCommand));
    keyRow.hidden = true;
    add(keyRow);

    checkButton = link('server-check', t('deployment.server.check'), () => void runCheck());
    checkButton.hidden = true;
    ledger = document.createElement('div');
    ledger.setAttribute('data-slot', 'server-check-ledger');
    add(createInfoRow('', body(ledger, checkButton)));

    if (d.server) Object.assign(fields, d.server);
    report();
    if (d.server) void runCheck();
  }

  return {
    mount(grid) {
      void deps.rows().then((res) => {
        if (destroyed) return;
        if (res.status === 'error') {
          const row = createInfoRow(t('deployment.label.server'), caption(res.error, true));
          owned.push(row);
          grid.appendChild(row);
          return;
        }
        data = res.data;
        render(grid);
      });
    },
    destroy() {
      destroyed = true;
      for (const el of owned) el.remove();
      owned = [];
    },
  };
}

/** The commands these rows run, from the app's bindings. */
export interface ServerCommands {
  getServerRows(): Promise<Result<ServerRowsLike>>;
  saveServer(text: string): Promise<Result<ServerFieldsLike>>;
  saveServerAddress(url: string): Promise<Result<null>>;
  checkServer(trust: string | null): Promise<Result<CheckedLike>>;
  connectServer(password: string | null): Promise<Result<CheckedLike>>;
}

export function serverRowsCommands(c: ServerCommands, onState?: ServerRowsDeps['onState']): ServerRowsDeps {
  return {
    rows: () => c.getServerRows(),
    saveServer: (text) => c.saveServer(text),
    saveAddress: (url) => c.saveServerAddress(url),
    check: (trust) => c.checkServer(trust),
    connect: (password) => c.connectServer(password),
    copy: (text) => navigator.clipboard.writeText(text),
    onState,
  };
}

/*
 * The first-publish sheet's "Your own server" phase: these rows, and a
 * Publish button that waits for Check. A sheet never opens over a sheet, so
 * the rows swap in place of the mosspub.com form.
 */

export interface ServerSheetDeps {
  folderName: string;
  /** Where the mosspub.com form publishes, as the sheet names it. */
  mossHost: string;
  rows(onState: (s: ServerState) => void): ServerRowsDeps;
  setTarget(id: 'server' | 'moss'): Promise<{ status: 'ok' } | { status: 'error'; error: string }>;
  /** Close the sheet and publish through the folder's host. */
  publish(): void;
  /** Back to the mosspub.com form. */
  back(): void;
}

export interface ServerSheet {
  el: HTMLElement;
  destroy(): void;
}

export async function openServerSheet(deps: ServerSheetDeps): Promise<ServerSheet | string> {
  const set = await deps.setTarget('server');
  if (set.status === 'error') return set.error;

  const el = document.createElement('div');
  el.className = 'fp-server';
  const title = document.createElement('h2');
  title.className = 'moss-modal-title';
  title.textContent = t('deployment.host.server');
  const grid = document.createElement('div');
  grid.className = 'moss-info-grid';

  const actions = document.createElement('div');
  actions.className = 'fp-actions moss-modal-actions';
  const primary = document.createElement('button');
  primary.type = 'button';
  primary.className = 'moss-btn moss-btn-primary fp-primary';
  primary.setAttribute('data-action', 'server-publish');
  primary.disabled = true;
  primary.addEventListener('click', () => deps.publish());
  actions.appendChild(primary);

  const backRow = document.createElement('div');
  backRow.className = 'fp-switch';
  const back = document.createElement('button');
  back.type = 'button';
  back.className = 'moss-link--subtle';
  back.setAttribute('data-action', 'publish-mosspub-instead');
  back.textContent = t('publish.host_instead', { host: deps.mossHost });
  back.addEventListener('click', () => {
    back.disabled = true;
    void deps.setTarget('moss').then((res) => {
      back.disabled = false;
      if (res.status === 'ok') deps.back();
    });
  });
  backRow.appendChild(back);

  const label = (host: string | null) => t('publish.setup_title', { folder: deps.folderName, host: host ?? t('deployment.host.server') });
  primary.textContent = label(null);
  const rows = createServerRows(
    deps.rows((s) => {
      primary.textContent = label(s.host);
      // The steps can push Publish below a short window; once it can act, it is in view.
      if (s.passed && primary.disabled) primary.scrollIntoView?.({ block: 'nearest' });
      primary.disabled = !s.passed;
    }),
  );
  rows.mount(grid);
  el.append(title, grid, actions, backRow);
  return { el, destroy: () => rows.destroy() };
}
