/**
 * PluginSection — an installed plugin's account row and settings, drawn as a
 * rail page (a plugin that adds a part), as a block on Channels, or as fields
 * beneath a part's picker or on the plugin's catalog line. Its version and
 * Remove are on the catalog line.
 */

import { commands, type PluginConfigInfo } from "../../bindings";

export type { PluginConfigInfo };
import { createChannelIcon } from "@symbiosis-lab/moss-ui/ui/components/channel-icon";
import type { SettingsSection } from "./base-section";
import { SchemaFieldRenderer } from "../schema-field-renderer";
import { eventBus, Events } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import { t, channelName } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { onMossEvent } from "@symbiosis-lab/moss-ui/ui/utils/moss-events";
import { bindAction } from "@symbiosis-lab/moss-ui/ui/shared/ui/run-action";
import { createPillInput } from "@symbiosis-lab/moss-ui/ui/shared/ui/pill-select";
import { createLiveSettingsRow } from "../live-settings-row";
import { drawSiteSettings, manifestWords, sameSettings, translateFields, type SettingTable } from "@symbiosis-lab/moss-ui/ui/shared/ui/site-settings-form";
import type { SiteSettingField } from "@symbiosis-lab/moss-ui/ui/shared/ui/setting-field-input";
import { getLocale } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { openExternal } from "@symbiosis-lab/moss-ui/ui/utils/open-external";
import { info } from "@symbiosis-lab/moss-ui/ui/log";
import { mossConfirm } from "@symbiosis-lab/moss-ui/ui/shared/ui/moss-alert";
import { CHANNELS_PART } from "./plugin-catalog/views";

/** Every removal asks first: one stray press must not take a channel away. */
function unwrap<T>(result: { status: "ok"; data: T } | { status: "error"; error: string }): T {
  if (result.status === "error") throw new Error(result.error);
  return result.data;
}

/** Why moss made no call to a service, in words the person can act on. */
function saidOf(name: string, error: string): string {
  switch (error) {
    case "not_listed": return t("plugin.call.not_listed", { name });
    case "no_list": return t("plugin.call.no_list");
    case "not_published": return t("plugin.call.not_published");
    case "unavailable": return t("live_settings.reason.unavailable");
    case "not_owner": return t("live_settings.reason.not_owner");
    case "unsupported_address": return t("live_settings.reason.unsupported_address");
    default: return error;
  }
}

export function confirmRemove(name: string): Promise<boolean> {
  return mossConfirm(t("channels.remove_confirm", { name }), { confirmLabel: t("site_settings.remove"), destructive: true });
}

/**
 * Remove a plugin from the folder and tell the shell. The one removal both
 * this page and the catalog tile run. It lives here because this page loads
 * without the catalog.
 */
export async function removePlugin(pluginId: string): Promise<boolean> {
  const result = await commands.uninstallPlugin(pluginId);
  if (result.status !== "ok") return false;
  eventBus.emit(Events.PLUGIN_UNINSTALLED, { pluginId });
  return true;
}

/**
 * `page`: the plugin's own rail page. `block`: one plugin among others, its
 * account row naming it. `fields`: beneath something that already names it,
 * so the account row is drawn only for a sign-in.
 */
export type PluginBodyMode = "page" | "block" | "fields";

/** What the manifest grants this plugin to run, or null for most plugins, which run nothing. */
export function requiresText(config: PluginConfigInfo): string | null {
  // The blanket grant admits every executable, so it outranks any names
  // beside it — saying "runs git" there would understate what moss allows.
  return config.runs_any_binary
    ? t("plugin.runs_any_binary")
    : config.runs_binaries.length > 0
      ? t("plugin.runs_binaries", { binaries: config.runs_binaries.join(", ") })
      : null;
}

/** Whether a `fields` body would draw anything. */
export function hasSettings(config: PluginConfigInfo): boolean {
  return config.login_capable ||
    config.settings.some((f) => !f.hidden && f.type !== "secret") ||
    config.declared_credentials.length > 0 ||
    config.site_settings !== null;
}

export class PluginSection implements SettingsSection {
  readonly id: string;

  private pluginConfig: PluginConfigInfo;
  private mode: PluginBodyMode;
  private container: HTMLElement | null = null;
  private renderer: SchemaFieldRenderer | null = null;
  private mountId = 0;
  private unhear: ReturnType<typeof onMossEvent>[] = [];

  constructor(pluginConfig: PluginConfigInfo, mode: PluginBodyMode = "page") {
    this.pluginConfig = pluginConfig;
    this.mode = mode;
    this.id = pluginConfig.plugin_id;
  }

  /** The rail row's text: the plugin's own name, in the language shown now. */
  get tabLabel(): string {
    return manifestWords(this.pluginConfig.translations, getLocale())(this.pluginConfig.plugin_name);
  }

  async mount(container: HTMLElement): Promise<void> {
    this.container = container;
    const mountId = ++this.mountId;
    container.dataset.pluginSettings = "";

    // Always read fresh config values from disk
    const config = await this.freshConfig();

    if (mountId !== this.mountId) return;
    if (this.mode !== "fields" || config.login_capable) container.appendChild(this.buildConnectionRow(config, mountId));

    const fields = document.createElement("div");
    fields.dataset.slot = "plugin-fields";
    container.appendChild(fields);

    // --- Config fields, and the credentials the manifest declares ---
    // Both lists, not just one: a deploy target commonly declares nothing but
    // one credential, and gating on the plain fields alone left that plugin's
    // token with no page to be corrected on.
    const hasFields =
      config.settings.some((f) => !f.hidden && f.type !== "secret") ||
      config.declared_credentials.length > 0;
    if (hasFields) {
      const fieldsContainer = document.createElement("div");

      this.renderer = new SchemaFieldRenderer({
        pluginName: config.plugin_id,
      });
      this.renderer.render(fieldsContainer, config);
      fields.appendChild(fieldsContainer);
    }

    if (config.site_settings) {
      await this.mountSiteSettings(fields, config, config.site_settings, mountId);
      if (mountId !== this.mountId) return;
    }

  }

  /**
   * The settings the plugin keeps in its own table of the site's config, read
   * fresh from the file and written back one key path per commit, then its
   * action buttons. The manifest's words are shown in the reader's language.
   */
  private async mountSiteSettings(
    container: HTMLElement,
    config: PluginConfigInfo,
    site: NonNullable<PluginConfigInfo["site_settings"]>,
    mountId: number,
  ): Promise<void> {
    const pluginId = config.plugin_id;
    const inFile = async (): Promise<SettingTable | null> => {
      const read = await commands.readPluginSiteSettings(pluginId).catch(() => null);
      const data = read?.status === "ok" ? read.data : null;
      return data && typeof data === "object" && !Array.isArray(data) ? (data as SettingTable) : null;
    };
    const values = (await inFile()) ?? {};
    if (mountId !== this.mountId) return;
    const locale = getLocale();
    const fields = translateFields(site.settings as unknown as SiteSettingField[], config.translations, locale);

    const tr = manifestWords(config.translations, locale);
    const said = <T,>(answer: { status: "ok"; data: T } | { status: "error"; error: string }) =>
      answer.status === "error" ? { ...answer, error: saidOf(config.plugin_name, answer.error) } : answer;
    const form = document.createElement("div");
    form.setAttribute("data-slot", "site-settings");
    const liveKeys = site.live?.keys ?? [];
    const live = site.live && createLiveSettingsRow({
      fields,
      keys: liveKeys,
      status: async (keep) => unwrap(await commands.pluginLiveSettings(pluginId, keep)),
      reason: (key) => saidOf(config.plugin_name, key),
      adopted: () => void drawn.reread(inFile),
    });
    if (live) {
      container.appendChild(live.element);
      void live.refresh();
    }
    const drawn = drawSiteSettings(form, fields, values, {
      write: async (changes) => {
        const saved = (await commands.savePluginSiteSettings(pluginId, changes)).status === "ok";
        if (saved && changes.some(([path]) => liveKeys.includes(path[0]!))) void live?.changed();
        return saved;
      },
      add: async (path, name, entry) => unwrap(await commands.addPluginSiteEntry(pluginId, path, name, entry as never)),
      actions: (site.actions ?? []).map((a) => ({ ...a, label: tr(a.label), group: tr(a.group) })),
      run: async (action) => {
        const answer = said(await commands.callPluginAction(pluginId, action.id));
        // The host hands back only an https address from the signed answer.
        if (answer.status === "ok" && answer.data) await openExternal(answer.data);
        return answer;
      },
      secrets: (site.secrets ?? []).map((s) => ({ ...s, label: tr(s.label), group: tr(s.group), pattern_message: tr(s.pattern_message) })),
      secret: {
        status: async (id) => unwrap(said(await commands.pluginSiteSecretStatus(pluginId, id))),
        set: async (id, value) => unwrap(said(await commands.setPluginSiteSecret(pluginId, id, value))),
      },
    });
    container.appendChild(form);

    const fileChanged = async (paths: string[]) => {
      if (!paths.includes(".moss/config.toml")) return;
      const now = await inFile();
      if (mountId !== this.mountId) return;
      if (now && liveKeys.some((key) => !sameSettings(now[key], values[key]))) void live?.changed();
      void drawn.reread(inFile);
    };
    this.unhear.push(
      onMossEvent("SourceContentChanged", ({ payload }) => void fileChanged(payload.paths)),
      onMossEvent("LiveSettingsSettled", () => void live?.refresh()),
    );
  }

  /** A stored identity is a binding, not proof that the provider session is valid. */
  private buildConnectionRow(config: PluginConfigInfo, mountId: number): HTMLElement {
    const row = document.createElement("div");
    row.dataset.slot = "plugin-account";
    if (config.login_capable) row.className = "moss-settings-connection-row";
    if (this.mode === "fields") return this.fillAccount(row, config, mountId);

    const [icon, name] = channelHead(config.plugin_id, this.tabLabel, () => mountId === this.mountId);
    row.appendChild(icon);
    if (this.mode === "block") row.appendChild(name);
    return this.fillAccount(row, config, mountId);
  }

  /** The account state and its Sign in or Sign out, for a plugin that signs in. */
  private fillAccount(row: HTMLElement, config: PluginConfigInfo, mountId: number): HTMLElement {
    if (!config.login_capable) return row;

    const identity = document.createElement("span");
    identity.className = "moss-settings-connection-status";
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "moss-link";
    const signInLabel = t("plugin.connection.connect");
    btn.textContent = signInLabel;
    row.setAttribute("role", "group");
    row.setAttribute("aria-label", this.tabLabel);
    const signOut = document.createElement("button");
    signOut.type = "button";
    signOut.className = "moss-link";
    signOut.textContent = t("plugin.connection.sign_out");
    signOut.hidden = true;
    // What the sign-in asks before it starts, written by moss to the plugin's
    // settings: asked by the first press, drawn nowhere else.
    const asks = (config.sign_in_asks ?? []).map((ask) => {
      const saved = config.config_values[ask.key];
      const input = createPillInput({
        value: typeof saved === "string" ? saved : "",
        placeholder: ask.placeholder ?? ask.label ?? "",
        ariaLabel: ask.label ?? ask.key,
      });
      input.dataset.askKey = ask.key;
      return input;
    });
    const asked = () => Object.fromEntries(asks.map((input) => [input.dataset.askKey!, input.value.trim()]));
    const readyToSignIn = () => asks.every((input) => input.value.trim() !== "");
    const ask = (open: boolean) => {
      for (const input of asks) input.hidden = !open;
      btn.disabled = open && !readyToSignIn();
    };
    /** Opened with its text selected, so typing replaces a saved or failed answer rather than adding to it. */
    const askAgain = () => {
      if (!asks.length) return;
      ask(true);
      asks[0].focus();
      asks[0].select();
    };
    for (const input of asks) {
      input.addEventListener("input", () => { btn.disabled = !readyToSignIn(); });
      input.addEventListener("keydown", (event) => {
        if (event.key === "Enter" && !event.isComposing && readyToSignIn()) btn.click();
        if (event.key !== "Escape") return;
        event.stopPropagation();
        ask(false);
        btn.focus();
      });
    }
    ask(false);
    /** What the row's one button does: never two at once. */
    let offered: "sign-in" | "recheck" | "sign-out" | null = null;
    const offer = (next: typeof offered) => {
      offered = next;
      btn.hidden = next !== "sign-in" && next !== "recheck";
      btn.textContent = next === "recheck" ? t("copies.action.retry") : signInLabel;
      signOut.hidden = next !== "sign-out";
      ask(false);
    };
    offer(null);
    const failure = document.createElement("span");
    failure.dataset.slot = "plugin-login-error";
    failure.setAttribute("role", "status");
    /** The binding read against this computer's session, so another computer's sign-in is not shown as this one's. A check that fails `again` offers the sign-in, which replaces what it could not read. */
    const showAccount = async (again = false) => {
      const result = await commands.channelAccount(config.plugin_id);
      if (mountId !== this.mountId) return;
      const account = result.status === "ok" ? result.data : null;
      const unread = account === null || (account.state === "unread" && account.why !== null);
      // A bound folder this window may not check is taken at its binding.
      const signedIn = account?.state === "signed-in" || (account?.state === "unread" && account.bound);
      const name = account === null || account.state === "no-account" || account.state === "signed-out" ? null : account.name;
      identity.textContent = name ?? (signedIn && !unread ? t("plugin.connection.signed_in") : "");
      failure.textContent = unread ? t("plugin.connection.account_unread", { name: this.tabLabel }) : "";
      offer(unread ? (again ? "sign-in" : "recheck") : signedIn ? "sign-out" : "sign-in");
      if (unread) info(`[plugin] ${config.plugin_id} account unread: ${result.status === "error" ? result.error : account?.state === "unread" ? account.why : ""}`);
    };
    void showAccount();
    bindAction(signOut, {
      name: "settings.plugin-sign-out",
      busyLabel: t("plugin.connection.signing_out"),
      run: () => commands.signOutAccount(config.plugin_id),
      // Redrawn on every outcome: a step that failed may still have signed the
      // folder out. Hiding the pressed button would drop focus to the body.
      restore: () => {
        const pressed = document.activeElement === signOut;
        void showAccount().then(() => { if (pressed && !btn.hidden) btn.focus(); });
      },
      failMessage: (error) => t("plugin.connection.sign_out_failed", { name: this.tabLabel, error }),
    });
    // A press while the sign-in spins starts it again: the person's browser tells
    // moss nothing when they close its tab. Only the newest press updates the row;
    // a double-click is one press.
    let press = 0;
    btn.addEventListener("click", async (event) => {
      if (event.detail > 1 || mountId !== this.mountId) return;
      if (offered === "sign-in" && asks[0]?.hidden && !btn.hasAttribute("aria-busy")) {
        askAgain();
        return;
      }
      const mine = ++press;
      const current = () => mine === press && mountId === this.mountId;
      const recheck = offered === "recheck";
      for (const input of asks) input.hidden = true;
      btn.setAttribute("aria-busy", "true");
      btn.textContent = recheck ? t("copies.action.retry") : t("plugin.connection.connecting");
      const spinner = document.createElement("span");
      spinner.dataset.slot = "plugin-login-spinner";
      spinner.setAttribute("aria-hidden", "true");
      btn.prepend(spinner);
      failure.textContent = "";
      let failed = false;
      // Only the plugin's own sentence is shown; host text stays in the log.
      let reason = t("plugin.connection.connect_failed", { name: this.tabLabel });
      try {
        if (recheck) return await showAccount(true);
        const result = await commands.connectAccount(config.plugin_id, asked());
        if (!current()) return;
        if (result.status === "error") {
          failed = true;
          if (result.error.kind === "said") reason = result.error.message;
        } else {
          // Success and panel dismissal both return ok; neither proves a live session.
          await showAccount();
        }
      } catch (error) {
        failed = true;
        info(`[plugin] connect_account rejected: ${String(error)}`);
      } finally {
        if (current()) {
          btn.removeAttribute("aria-busy");
          if (failed) {
            offer("sign-in");
            btn.textContent = t("copies.action.retry");
            failure.textContent = reason;
            askAgain();
          } else {
            const pressed = document.activeElement === btn;
            offer(offered);
            if (pressed && !signOut.hidden) signOut.focus();
          }
        }
      }
    });
    row.append(identity, ...asks, btn, signOut, failure);
    return row;
  }

  private async freshConfig(): Promise<PluginConfigInfo> {
    try {
      const result = await commands.getPluginState(this.id);
      if (result.status === "ok" && result.data.config) {
        // Merge onto the cached config_values (which already carries the
        // manifest's declared defaults — `collect_installed_plugin_configs`
        // merges them backend-side) rather than replacing it wholesale.
        // Persisted values still win on a conflicting key; a field the user
        // has never touched keeps showing its default instead of reverting to
        // "off" on every fresh read.
        return {
          ...this.pluginConfig,
          config_values: { ...this.pluginConfig.config_values, ...JSON.parse(result.data.config) },
        };
      }
    } catch { /* fall back to cached */ }
    return this.pluginConfig;
  }

  unmount(): void {
    this.mountId++;
    this.unhear.splice(0).forEach((heard) => void heard.then((stop) => stop()));

    if (this.renderer) {
      this.renderer.destroy();
      this.renderer = null;
    }
    if (this.container) {
      delete this.container.dataset.pluginSettings;
      this.container.innerHTML = "";
      this.container = null;
    }
  }
}

export interface PluginFields { slot: HTMLElement; remove(): void }

/** A plugin's settings in a slot placed after `anchor`, or null when it has none to draw. */
export function mountFieldsAfter(anchor: Element, config: PluginConfigInfo): PluginFields | null {
  if (!hasSettings(config)) return null;
  const slot = document.createElement("div");
  slot.dataset.slot = "plugin-fields-after";
  slot.dataset.pluginId = config.plugin_id;
  anchor.after(slot);
  const body = new PluginSection(config, "fields");
  void body.mount(slot);
  return { slot, remove: () => { body.unmount(); slot.remove(); } };
}

/**
 * Channels: every channel the site posts to, one block each, with its account
 * row (Sign in or Sign out on the line) and its few settings beneath.
 */
export class ChannelsSection implements SettingsSection {
  readonly id = CHANNELS_PART;

  private blocks: PluginSection[] = [];
  private container: HTMLElement | null = null;

  constructor(private readonly configs: PluginConfigInfo[], private readonly opts: { email: boolean } = { email: false }) {}

  async mount(container: HTMLElement): Promise<void> {
    this.container = container;
    const list = document.createElement("div");
    list.className = "moss-settings-channels";
    if (this.opts.email) list.appendChild(emailBlock());
    const mounts = this.configs.map((config) => {
      const block = document.createElement("section");
      block.className = "moss-settings-channel";
      block.dataset.pluginId = config.plugin_id;
      list.appendChild(block);
      const body = new PluginSection(config, "block");
      this.blocks.push(body);
      return body.mount(block);
    });
    container.appendChild(list);
    await Promise.all(mounts);
  }

  /** Bring one channel's block into view, for a link that named the channel. */
  reveal(pluginId: string): void {
    const block = this.container?.querySelector<HTMLElement>(`[data-plugin-id="${CSS.escape(pluginId)}"]`);
    block?.scrollIntoView({ block: "nearest" });
    block?.querySelector<HTMLElement>("button:not([hidden])")?.focus({ preventScroll: true });
  }

  unmount(): void {
    for (const block of this.blocks) block.unmount();
    this.blocks = [];
    this.container?.replaceChildren();
    this.container = null;
  }
}

/** A channel's icon, drawn from the catalog's sanitized resolver while `live`, and its name. */
function channelHead(id: string, name: string, live: () => boolean): [HTMLElement, HTMLElement] {
  const icon = document.createElement("div");
  icon.dataset.slot = "plugin-icon";
  icon.setAttribute("role", "img");
  icon.setAttribute("aria-label", name);
  const drawIcon = (svg: string | null) => {
    const glyph = createChannelIcon({ iconSvg: svg, fallbackLetter: name });
    glyph.setAttribute("aria-hidden", "true");
    icon.replaceChildren(glyph);
  };
  drawIcon(null);
  void commands.getChannelIcon(id).then((result) => {
    if (live() && result.status === "ok") drawIcon(result.data);
  }).catch(() => { /* Keep the initial when the icon is unavailable. */ });
  const label = document.createElement("span");
  label.className = "moss-label";
  label.dataset.slot = "plugin-name";
  label.textContent = name;
  return [icon, label];
}

/**
 * The built-in email channel's line. It signs in with the folder, so it has no
 * account row of its own; its settings are the Subscribers page.
 */
function emailBlock(): HTMLElement {
  const block = document.createElement("section");
  block.className = "moss-settings-channel";
  block.dataset.pluginId = "email";
  block.dataset.pluginSettings = "";
  const row = document.createElement("div");
  row.dataset.slot = "plugin-account";
  const link = document.createElement("button");
  link.type = "button";
  link.className = "moss-link";
  link.textContent = t("settings.tab.subscribers" as Parameters<typeof t>[0]);
  link.addEventListener("click", () => eventBus.emit(Events.OPEN_SETTINGS_MODAL, { section: "email" }));
  row.append(...channelHead("email", channelName("email", null), () => block.isConnected), link);
  block.appendChild(row);
  return block;
}

/**
 * The installed version, and the offer to take a newer one.
 *
 * Asks the catalog rather than being told: the same command the tile reads,
 * so the offer here and the badge there can never disagree, and the answer
 * carries the kill list and the version floor the backend already applied.
 *
 * Fills a row the render already placed. A plugin page that waited on a
 * network-backed answer to draw its own settings would be blank for as long
 * as the catalog took. The row keeps its line while it is empty, whatever
 * the answer, so nothing under it moves; an update refills this same element.
 */
export async function fillVersionRow(el: HTMLElement, pluginId: string, live: () => boolean = () => true): Promise<void> {
  if (!live()) return;
  const channels = await commands.getAvailableChannels().catch(() => null);
  if (!live() || channels?.status !== "ok") return;
  el.replaceChildren();
  const row = channels.data.find((c) => c.id === pluginId);
  // A row with no version is one the generated type allows and moss does
  // not produce; there is nothing to say about a version that is not there,
  // and "Version " with a blank after it is worse than saying nothing.
  if (!row?.installed || !row.version) return;

  const status = document.createElement("span");
  status.className = "moss-settings-version-status";
  status.textContent = t("plugin.version.installed", { version: row.version });
  el.appendChild(status);

  // No offer is the common case and says so with the version alone. Whether
  // there is one to make was decided by the backend, against the kill list
  // and the version floor, so nothing here re-tests it.
  if (row.update_available) {
    const btn = document.createElement("button");
    btn.className = "moss-link";
    btn.textContent = t("plugin.version.update", { version: row.update_available });
    // The update is a download that can run for a while, so the button goes
    // busy in the click's own frame. It is also the only way an update is
    // ever taken: moss offers, and a person decides.
    bindAction(btn, {
      name: "settings.plugin-update",
      busyLabel: t("plugin.version.updating"),
      run: () => commands.updatePlugin(pluginId),
      // Refilled on every outcome, not only success, and that is what says
      // what happened: the version changes and the button goes on success,
      // and on a stale offer — the catalog withdrew the version between the
      // draw and the click — the button goes without the version changing.
      // No success toast either; the row is where the question was asked.
      restore: () => void fillVersionRow(el, pluginId, live),
      // No detail interpolated. The reasons are moss's own sentences, so
      // English from Rust would print beside a translated frame, and the
      // install path next door already answers a failure with one localized
      // line and leaves the diagnosis in the log.
      failMessage: () => t("plugin.version.update_failed"),
    });
    el.appendChild(btn);
  }
}
