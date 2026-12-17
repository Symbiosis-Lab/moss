/**
 * PluginCatalogSection — the settings page where channels are added and
 * removed.
 *
 * It rests on every plugin, built-in (email) or from a plugin (Matters,
 * Mastodon), drawn alike, under a filter by what each contributes. A door
 * picks the segment: the channel rail's ＋ opens Channels, "Add a host…" Hosts.
 *
 * After add/remove, emits PLUGIN_INSTALLED / PLUGIN_UNINSTALLED events
 * and re-renders the grid to reflect the updated state.
 */

import { commands } from "../../bindings";
import type { AvailablePlugin } from "../../bindings";
import type { SettingsSection } from "./base-section";
import { createChannelIcon, updateChannelIconBadge, type ChannelIconBadge } from "@symbiosis-lab/moss-ui/ui/components/channel-icon";
import { InstallRing } from "@symbiosis-lab/moss-ui/ui/components/install-ring";
import { eventBus, Events } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import { createStateMessage } from "@symbiosis-lab/moss-ui/ui/shared/ui/state-message";
import { onMossEvent } from "@symbiosis-lab/moss-ui/ui/utils/moss-events";
import { DEPLOY_TARGET_CHANGED } from "./deployment/host-row";
import { t, channelName } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { askTrust, onTrustChange, refreshTrust, trustBeforeInstall, trustRow } from "../../workflows/folder-trust/folder-trust";
import { rowName, ringLabels, tooltipText } from "./plugin-catalog/labels";
import { IN_VIEW, markOf, strongestMark, type CatalogView } from "./plugin-catalog/views";
import { SegmentBar, VIEW_LABEL, createPanel, labelPanel } from "./plugin-catalog/segments";
import { watchBuild, type BuildWatch } from "./plugin-catalog/build-watch";
import { confirmRemove, removePlugin } from "./plugin";
import { AddedLines } from "./plugin-catalog/line";
import {
  getStackDownload,
  subscribeStackDownloads,
  setStackDownloadSurfaceVisible,
  retryStackDownload,
  startStackDownload,
} from "./stack-download";

/**
 * Does this tile's click drive the install lifecycle the ring animates?
 *
 * Both refusals that answer NO already return early from
 * `handleChannelAction`: an untrusted tile's click asks to trust the folder
 * (the minus would be a lie: the folder must be trusted first), and a refused tile
 * that is not installed has nothing to install. Mounting a ring there drew a
 * resting plus or minus under the amber badge, which shares its corner.
 * Keeping the answer in one place is what stops the two from disagreeing.
 */
function clickDrivesTheRing(channel: AvailablePlugin): boolean {
  if (!channel.refusal) return true;
  return channel.installed === true && channel.refusal.kind !== 'untrusted';
}

const BADGE: Record<ReturnType<typeof markOf>, ChannelIconBadge | undefined> = {
  none: undefined,
  attention: { kind: "dot", tone: "attention" },
  // The same hue unfilled: an update is something available, not wrong.
  offer: { kind: "circle", tone: "attention" },
};

export class PluginCatalogSection implements SettingsSection {
  readonly id = "plugin-catalog";

  private container: HTMLElement | null = null;
  private abortController: AbortController | null = null;

  // Track which channels are currently in the process of being added/removed
  private pendingActions = new Set<string>();

  // Monotonic render generation. A remount mid-render gives the old render
  // a live container and controller again, so only the epoch tells it to drop
  // out at its next await instead of drawing a second grid.
  private renderEpoch = 0;

  // Survives re-renders while mounted; unmount returns it to every plugin, so
  // a door that chose a view never decides the next plain open.
  private view: CatalogView = 'all';
  // Set only by the Host row's "Add a host…"; a press reads it once, so a
  // segment chosen during its install does not undo the choice of host.
  private adoptHosts = false;
  // The roster leaves out preview plugins while Preview features is off; the
  // hint says so, so a short list is not taken for all there is.
  private previewOff = false;
  private previewHint: ReturnType<typeof previewHint> | null = null;
  private unsubPreview: (() => void) | null = null;

  // Every row is drawn once per open; a segment only hides the rows outside
  // it, so a switch replaces no node, not even a running ring's.
  private segments: SegmentBar | null = null;
  private panel: HTMLElement | null = null;
  private empty: HTMLElement | null = null;

  /** Choose what the page shows. Safe before mount: it applies on the first draw. */
  show(view: CatalogView, { adoptHosts = false } = {}): void {
    this.view = view;
    this.adoptHosts = adoptHosts;
    this.applyView();
  }

  // Machine-scoped stack-download feed (`stack-download.ts`). While mounted the tile is the download surface; the ambient
  // hairline/toast take over when the catalog is closed.
  private unsubDownloads: (() => void) | null = null;
  private unsubTrust: (() => void) | null = null;

  /**
   * One InstallRing per rendered tile — the plus/ring/check/minus affordance.
   * The ring OWNS the tile while it is running: nothing re-renders the grid
   * mid-flight, because a re-render replaces the node and turns the morph
   * into a jump cut. That was the whole reason the previous vocabulary never
   * reached the screen.
   */
  private rings = new Map<string, InstallRing>();
  /**
   * The roster the last render drew, kept only so an id-only path can still
   * find a row's name. A registry plugin's name lives on its row and nowhere
   * else — there is no key to fall back to — so a label resolved from an id
   * alone would Title-Case it and warn on every install.
   */
  private roster: AvailablePlugin[] = [];
  /**
   * Added rows come first when the page opens; after that a tile keeps its
   * place, so a second press never lands on another plugin.
   */
  private order: string[] = [];
  private addedAtOpen = new Set<string>();

  /** The page that draws each plugin: opening it, and the rail's name for it (null when its settings are on its line). */
  pages: { open(pluginId: string): void; label(pluginId: string): string | null } | null = null;
  readonly lines = new AddedLines({
    tileOf: (id) => this.tileOf(id),
    openPlugin: (id) => this.pages?.open(id),
    partLabel: (id) => this.pages?.label(id) ?? null,
    remove: (id) => { const row = this.roster.find((r) => r.id === id); if (row) void this.handleChannelAction(row, 'remove'); },
  });

  /** A link that named a plugin drawn here opens its line. */
  reveal(pluginId: string): void {
    const row = this.roster.find((r) => r.id === pluginId);
    if (row?.installed) this.lines.show(pluginId, rowName(row));
  }

  async mount(container: HTMLElement): Promise<void> {
    this.container = container;
    this.abortController = new AbortController();
    setStackDownloadSurfaceVisible(true);
    this.unsubDownloads = subscribeStackDownloads(() => this.applyDownloadStates());
    const preview = onMossEvent('PreviewFeatures', () => void this.renderCatalog());
    this.unsubPreview = () => void preview.then((unlisten) => unlisten());
    this.unsubTrust = onTrustChange(() => void this.repaintTrust());
    await this.renderCatalog();
  }

  unmount(): void {
    // Cancel any pending operations
    if (this.abortController) {
      this.abortController.abort();
      this.abortController = null;
    }
    this.pendingActions.clear();
    this.view = 'all';
    this.adoptHosts = false;
    this.segments = null;
    this.panel = null;
    this.empty = null;
    this.order = [];
    this.addedAtOpen.clear();
    this.unsubDownloads?.();
    this.unsubDownloads = null;
    this.unsubTrust?.();
    this.unsubTrust = null;
    this.unsubPreview?.();
    this.unsubPreview = null;
    this.previewHint = null;
    for (const ring of this.rings.values()) ring.destroy();
    this.rings.clear();
    this.lines.close();
    // The region sits outside the container, so clearing the container leaves
    // it: closed mid-install, its "Adding…" would be read on every later open.
    this.liveRegion?.remove();
    this.liveRegion = null;
    setStackDownloadSurfaceVisible(false);

    if (this.container) {
      this.container.innerHTML = "";
      this.container = null;
    }
  }

  // --- Private helpers ---

  /**
   * Has this render been overtaken? Checked after EVERY await, not just at
   * entry — a download adopted (or a tile clicked) during the roster fetch
   * marks a ring busy, and a render that carried on regardless would destroy
   * the very ring that is mid-morph and then start a second `run()` for the
   * same channel.
   */
  private staleRender(epoch: number): boolean {
    return !this.container
      || !!this.abortController?.signal.aborted
      || epoch !== this.renderEpoch
      || this.anyRingBusy();
  }

  private async renderCatalog(): Promise<void> {
    if (!this.container) return;
    // A running ring owns its tile. Re-rendering would replace the node the
    // morph is drawing into, so the truthful repaint waits until every ring
    // is at rest; each `run()` re-renders itself when it finishes.
    if (this.anyRingBusy()) return;
    const epoch = ++this.renderEpoch;

    // Stale-while-revalidate: a roster from an earlier render paints at once
    // — reopening the catalog must not blank a grid we already drew — and the
    // fetch below repaints only if the registry's answer actually changed.
    // Only a first-ever open shows the loading state.
    if (this.roster.length > 0) {
      await this.paintRoster(epoch);
      if (this.staleRender(epoch)) return;
    } else {
      this.container.replaceChildren(createStateMessage({
        variant: "loading",
        title: t('channels.loading'),
      }));
    }

    const [result, config] = await Promise.all([
      commands.getAvailableChannels(),
      commands.getAppConfig().catch(() => null),
    ]);

    // Check if we were unmounted or superseded during the async call
    if (this.staleRender(epoch)) return;

    if (result.status === "error") {
      // With a stale grid on screen, keep it — an error page over a readable
      // roster answers less than the roster does.
      if (this.roster.length > 0) return;
      this.container.innerHTML = "";
      this.container.appendChild(createStateMessage({
        variant: "error",
        title: t('channels.load_failed'),
        description: result.error,
      }));
      return;
    }

    // OnionPress is a real bundled channel now (build-config.toml), so it
    // arrives in the roster like any other; the machine-scoped stack download
    // overlays its tile via the stack-download feed. No synthetic rows.
    const drawn = this.roster.length > 0 && this.drawsSameRows(result.data);
    this.roster = result.data;
    this.previewOff = config?.status === "ok" && config.data.experimental?.preview_features !== true;
    // The same rows: change what changed in place, so nothing is drawn twice.
    if (drawn) return this.paintInPlace();
    await this.paintRoster(epoch);
  }

  /** Draw every row of `this.roster`, then show the view's. */
  private async paintRoster(epoch: number): Promise<void> {
    const rows = this.inOpenOrder([...this.roster]);
    const iconMap = await this.loadChannelIcons(rows);
    if (this.staleRender(epoch) || !this.container) return;

    for (const ring of this.rings.values()) ring.destroy();
    this.rings.clear();

    // Two lists: what was added when the catalog opened, then the rest. A row
    // keeps its list while the catalog is open, whatever it becomes.
    const lists = [
      rows.filter((row) => this.addedAtOpen.has(row.id)),
      rows.filter((row) => !this.addedAtOpen.has(row.id)),
    ].filter((group) => group.length > 0).map((group) => {
      const list = document.createElement("div");
      list.className = "moss-plugin-catalog-list";
      for (const channel of group) list.appendChild(this.drawTile(channel, iconMap.get(channel.id) ?? null));
      return list;
    });
    this.segments ??= new SegmentBar((view) => { if (view !== this.view) this.show(view); });
    this.panel = createPanel();
    this.panel.append(...lists);
    this.previewHint = previewHint();
    const trust = trustRow();
    this.container.replaceChildren(...(trust ? [trust] : []), this.segments.element, this.panel, this.previewHint.element);
    this.applyView();

    // A stack download that is still in flight — or that died while the
    // catalog was closed — has to be visible on the fresh tile. Otherwise
    // reopening Settings shows a bare plus, which reads as "never attempted".
    for (const channel of rows) {
      const phase = getStackDownload(channel.id)?.phase;
      if (phase === 'downloading') void this.driveStack(channel.id);
      else if (phase === 'failed') {
        this.rings.get(channel.id)?.failed(ringLabels(this.nameOf(channel.id), true));
      }
    }
  }

  /**
   * A download that STARTED elsewhere (the ambient feed, not a click here)
   * adopts its tile's ring. Progress ticks need no handler at all — the ring
   * polls `getStackDownload` per frame, which is one clock instead of two.
   */
  private applyDownloadStates(): void {
    if (!this.container) return;
    for (const [id, ring] of this.rings) {
      if (ring.isBusy) continue;
      if (getStackDownload(id)?.phase !== 'downloading') continue;
      void this.driveStack(id);
    }
  }

  /**
   * Phase-change announcements for screen readers (start / failed / ready) —
   * a polite live region re-created as needed, since renderCatalog wipes the
   * container. Progress ticks are deliberately silent (the caption that
   * carries them is aria-hidden).
   */
  private liveRegion: HTMLElement | null = null;
  private announce(text: string): void {
    if (!this.container) return;
    // The region lives OUTSIDE the container, as a sibling. Inside it, the
    // "ready" announcement was written and then destroyed by the truthful
    // repaint's `innerHTML = ''` in the same synchronous block — removed
    // before the browser painted, so it was never spoken.
    if (!this.liveRegion || !this.liveRegion.isConnected) {
      this.liveRegion = document.createElement('div');
      this.liveRegion.className = 'visually-hidden';
      this.liveRegion.setAttribute('role', 'status');
      this.liveRegion.setAttribute('aria-live', 'polite');
      (this.container.parentElement ?? this.container).appendChild(this.liveRegion);
    }
    this.liveRegion.textContent = text;
  }

  /** `rows` in this open's order; a row not drawn before joins the end, added first. */
  private inOpenOrder(rows: AvailablePlugin[]): AvailablePlugin[] {
    const placed = (row: AvailablePlugin) => this.order.indexOf(row.id);
    const fresh = rows
      .filter((row) => placed(row) < 0)
      .sort((a, b) => Number(b.installed === true) - Number(a.installed === true));
    this.order.push(...fresh.map((row) => row.id));
    for (const row of fresh) if (row.installed) this.addedAtOpen.add(row.id);
    return rows.sort((a, b) => placed(a) - placed(b));
  }

  /** The rows a view draws. Its segment's lamp is read from the same list. */
  private rowsIn(view: CatalogView): AvailablePlugin[] {
    return this.roster.filter(IN_VIEW[view]);
  }

  /** Select the view's segment and hide every row outside it. */
  private applyView(): void {
    if (!this.segments || !this.panel || !this.previewHint) return;
    const hosts = this.view === 'hosts';
    this.previewHint.element.hidden = !this.previewOff;
    this.previewHint.text.data = t(hosts ? 'channels.hosts_preview_hint' : 'channels.preview_hint');
    this.segments.render((view) => this.rowsIn(view).length > 0, this.view);
    labelPanel(this.panel, this.view);
    const inView = new Set(this.rowsIn(this.view).map((row) => row.id));
    for (const list of this.panel.querySelectorAll<HTMLElement>(".moss-plugin-catalog-list")) {
      const rows = [...list.querySelectorAll<HTMLElement>(".moss-plugin-catalog-item")];
      for (const row of rows) row.hidden = !inView.has(row.dataset.pluginId!);
      list.hidden = rows.every((row) => row.hidden);
    }
    this.empty?.remove();
    if (inView.size === 0) {
      const title = t(hosts ? 'channels.no_hosts' : 'channels.none');
      this.empty = createStateMessage({ variant: "empty", title });
      this.panel.append(this.empty);
    }
    this.paintViewMarks();
  }

  /**
   * A segment whose rows are off screen wears the strongest mark among them,
   * and says each in words, so a refusal or an offer is never out of sight.
   */
  private paintViewMarks(): void {
    const onScreen = IN_VIEW[this.view];
    for (const tab of this.segments?.tabs() ?? []) {
      const view = tab.dataset.view as CatalogView;
      tab.querySelector(".moss-settings-tabs-dot")?.remove();
      this.segments?.element.querySelector(`#${tab.id}-said`)?.remove();
      for (const attr of ["aria-describedby", "data-tooltip", "data-tooltip-position", "data-mark"]) tab.removeAttribute(attr);
      const behind = this.rowsIn(view).filter((row) => !onScreen(row));
      const mark = strongestMark(behind);
      if (mark === 'none') continue;
      const lamp = document.createElement("span");
      lamp.className = `moss-settings-tabs-dot moss-settings-tabs-dot--${mark}`;
      lamp.setAttribute("aria-hidden", "true");
      tab.appendChild(lamp);
      // Refusals first: a plugin that will not run outranks a newer version.
      const said = [
        ...behind.filter((row) => markOf(row) === 'attention').map((row) => this.tooltipFor(row)),
        ...behind
          .filter((row) => markOf(row) === 'offer')
          .map((row) => `${rowName(row)}: ${t('plugin.version.update', { version: row.update_available! })}`),
      ].join(' · ');
      tab.dataset.mark = mark;
      // A description, not the name: the tab stays "Hosts" for its panel and
      // for Voice Control.
      const words = document.createElement("span");
      words.id = `${tab.id}-said`;
      words.hidden = true;
      words.textContent = said;
      this.segments!.element.appendChild(words);
      tab.setAttribute("aria-describedby", words.id);
      tab.setAttribute("data-tooltip", said);
      tab.setAttribute("data-tooltip-position", "top");
    }
  }

  /**
   * One plugin's tile: logo, name and a reserved percent line. The whole tile
   * is the button; the ring round its logo is mounted only where a press
   * drives one, so `rings` has an entry per tile that animates.
   */
  private drawTile(channel: AvailablePlugin, iconSvg: string | null): HTMLElement {
    const row = document.createElement("button");
    row.type = "button";
    row.className = "moss-plugin-catalog-item";
    row.dataset.pluginId = channel.id;
    // The roster is replaced after every press, so a handler reads the row
    // it is about at the time it runs, never the one it was drawn from.
    const current = () => this.roster.find((r) => r.id === channel.id) ?? channel;
    row.addEventListener("click", () => void this.handleChannelAction(current()));

    const icon = document.createElement("span");
    icon.className = "moss-plugin-catalog-icon";
    icon.appendChild(createChannelIcon({
      iconSvg,
      fallbackLetter: rowName(channel),
    }));

    const name = document.createElement("span");
    name.className = "moss-plugin-catalog-name";
    name.textContent = rowName(channel);

    // aria-hidden: it changes on every progress tick, and assistive tech is
    // told about phase changes through `announce`, never ticks.
    const pct = document.createElement("span");
    pct.className = "moss-plugin-catalog-pct";
    pct.setAttribute("aria-hidden", "true");

    row.append(icon, name, pct);
    this.paintTile(row, channel);
    return row;
  }

  /** Put the add/remove ring round the logo of a tile whose press drives one. */
  private mountRing(row: HTMLElement, channel: AvailablePlugin): InstallRing {
    const icon = row.querySelector<HTMLElement>(".moss-plugin-catalog-icon")!;
    const pct = row.querySelector<HTMLElement>(".moss-plugin-catalog-pct")!;
    const current = () => this.roster.find((r) => r.id === channel.id) ?? channel;
    const ring = new InstallRing(icon, channel.installed ? 'minus' : 'plus');
    ring.onText = (caption, tooltip) => {
      const text = caption ?? "";
      if (pct.textContent !== text) pct.textContent = text;
      // The refusal outranks whatever the control would say: the percent
      // still ticks, but the row's sentence stays the reason it will not run.
      if (current().refusal) return;
      // Only on change: `onText` runs per frame, and `data-tooltip` is under a
      // MutationObserver (components/tooltip.ts) that re-renders a hovered
      // tooltip on every write.
      if (row.getAttribute('data-tooltip') !== tooltip) {
        row.setAttribute('data-tooltip', tooltip);
        row.setAttribute('aria-label', tooltip);
      }
    };
    this.rings.set(channel.id, ring);
    return ring;
  }

  /**
   * The facts on a row that can change while it is on screen: its sentence
   * (tooltip and accessible name), its mark and its control's rest pose. A
   * refusal or an update is a fact about the plugin, not a step in adding it,
   * so it is marked on the icon and outlives the ring's poses.
   */
  private paintTile(row: HTMLElement, channel: AvailablePlugin): void {
    const said = this.tooltipFor(channel);
    row.setAttribute("aria-label", said);
    row.setAttribute("data-tooltip", said);
    row.setAttribute("data-tooltip-position", "top");
    const icon = row.querySelector<HTMLElement>(".moss-plugin-catalog-icon");
    if (icon) updateChannelIconBadge(icon, BADGE[markOf(channel)]);
    // An added tile rests without its minus: a press opens its line, and Remove is there.
    row.toggleAttribute("data-added", channel.installed === true);
    // Whether the row has a control at all is a fact that changes too: a
    // withdrawn plugin once removed has nothing left to add.
    const ring = this.rings.get(channel.id);
    if (!clickDrivesTheRing(channel)) {
      if (ring && !ring.isBusy) {
        ring.destroy();
        this.rings.delete(channel.id);
      }
    } else if (ring) {
      ring.set(channel.installed ? 'minus' : 'plus');
    } else {
      this.mountRing(row, channel);
    }
  }

  /** A changed folder answer swaps the trust row and repaints the rows in place. */
  private async repaintTrust(): Promise<void> {
    const next = trustRow();
    const shown = this.container?.querySelector(".moss-folder-trust-row");
    if (shown) next ? shown.replaceWith(next) : shown.remove();
    else if (next) this.container?.prepend(next);
    await this.settle();
  }

  /** Every drawn row, and the segments' marks, repainted from `this.roster`. */
  private paintInPlace(): void {
    for (const channel of this.roster) {
      const row = this.tileOf(channel.id);
      if (row) this.paintTile(row, channel);
    }
    this.applyView();
  }

  /** Does `next` hold exactly the rows drawn? */
  private drawsSameRows(next: AvailablePlugin[]): boolean {
    const ids = (rows: AvailablePlugin[]) => rows.map((r) => r.id).sort().join("\n");
    return ids(next) === ids(this.roster);
  }

  /**
   * After a press settles, read the roster again and repaint in place. What
   * the press changed can reach past `installed`: a removed plugin's offered
   * update, a refusal the new install meets. A redraw would drop focus, hover
   * and a screen reader's place, so no row is drawn again.
   */
  private async settle(): Promise<void> {
    const live = () => !!this.container && !this.abortController?.signal.aborted;
    if (!live()) return;
    const result = await commands.getAvailableChannels();
    if (!live()) return;
    if (result.status === "ok") this.roster = result.data;
    this.paintInPlace();
  }

  private tileOf(id: string): HTMLElement | null {
    return this.container?.querySelector<HTMLElement>(
      `.moss-plugin-catalog-item[data-plugin-id="${CSS.escape(id)}"]`,
    ) ?? null;
  }

  /** Mark a row busy for the length of its work, so a second press waits. */
  private async busy<T>(id: string, work: () => Promise<T>): Promise<T> {
    const row = this.tileOf(id);
    row?.setAttribute("aria-busy", "true");
    try {
      return await work();
    } finally {
      row?.removeAttribute("aria-busy");
    }
  }

  /**
   * Load SVG icons for all channels in parallel.
   * Uses getChannelIcon which handles both built-in and plugin icons.
   */
  private async loadChannelIcons(channels: AvailablePlugin[]): Promise<Map<string, string>> {
    const iconMap = new Map<string, string>();

    const iconPromises = channels.map(async (channel) => {
      const iconResult = await commands.getChannelIcon(channel.id);
      if (iconResult.status === "ok") {
        iconMap.set(channel.id, iconResult.data);
      }
    });

    await Promise.all(iconPromises);
    return iconMap;
  }

  /**
   * Add or remove a channel.
   *
   * The ring is the whole feedback surface, and it is the SAME animation
   * whichever branch runs below — an 80ms bundled file copy, a 2.5s rebuild
   * that puts the newsletter footer on the page, or a six-second stack
   * download. What differs is only what `work` waits for and whether
   * `progress` has a real number to report.
   */
  /** `press`: the plugin's tile, or Remove on its line. A tile press on an added plugin opens the line. */
  private async handleChannelAction(channel: AvailablePlugin, press: 'tile' | 'remove' = 'tile'): Promise<void> {
    if (this.pendingActions.has(channel.id)) return;
    const adopt = this.adoptHosts;

    // A withdrawn version — or one this moss is too old for — cannot be
    // installed, and the click must not look like it worked: without this the ring plays its whole success
    // choreography and the tile flips to installed, for a plugin the next
    // load refuses with nothing on screen. `install_plugin` refuses it in
    // Rust too — this is so the refusal never has to be animated. Removing an
    // already-installed revoked plugin stays available, which is the one
    // action a user in this state actually wants.
    if (channel.refusal && !channel.installed) return;

    // A plugin in a folder the person has not trusted: the remedy is the
    // folder's answer, and trusting it repaints every tile through
    // `onTrustChange`. No ring — nothing is being installed or removed.
    if (channel.refusal?.kind === 'untrusted') {
      await askTrust();
      return;
    }

    // Installing code moss did not ship into a folder not yet trusted asks
    // first, the row showing the press; a no cancels it. Built-ins have no origin.
    const outside = channel.origin === 'registry' || channel.origin === 'sideloaded';
    if (!channel.installed && outside && !(await this.busy(channel.id, () => trustBeforeInstall(rowName(channel))))) return;

    // Every remaining branch animates the ring, so from here a tile without
    // one — or with one mid-flight — has nothing to do.
    const ring = this.rings.get(channel.id);
    if (!ring || ring.isBusy) return;

    // A failed stack download retries in place — the tile IS the retry
    // affordance, and the ring uncurls out of the ✗ it is already showing.
    const failedStack = getStackDownload(channel.id)?.phase === 'failed';
    if (failedStack) {
      await this.driveStack(channel.id);
      return;
    }

    if (channel.installed && press === 'tile') {
      this.lines.toggle(channel.id, rowName(channel));
      return;
    }

    if (channel.installed && !(await this.busy(channel.id, () => confirmRemove(rowName(channel))))) return;

    this.pendingActions.add(channel.id);
    const installing = !channel.installed;
    this.announce(installing
      ? t('channels.adding', { name: rowName(channel) })
      : t('channels.removing', { name: rowName(channel) }));

    const build = watchBuild();
    let outcome: 'installed' | 'removed' | 'failed';
    try {
      outcome = await this.busy(channel.id, () => ring.run({
        installing,
        // The number of what this click waits for: a stack channel waits on
        // a container pull, not on the site's rebuild.
        progress: () => channel.requires_stack
          ? (getStackDownload(channel.id)?.pct ?? null)
          : build.pct(),
        labels: ringLabels(this.nameOf(channel.id), installing),
        work: () => this.performChannelAction(channel, build, adopt),
      }));
    } finally {
      build.stop();
      this.pendingActions.delete(channel.id);
    }

    if (outcome === 'failed') {
      // No repaint: a fresh render rebuilds every tile at its rest pose and
      // would replace the ✗ with a plain plus one frame after painting it.
      this.announce(t('channels.install_failed_caption'));
      return;
    }
    this.announce(t(outcome === 'installed' ? 'channels.ready' : 'channels.removed', { name: rowName(channel) }));
    // The click closure captured `channel` at render time. If the repaint
    // below is suppressed (another tile's ring still running), that stale
    // `installed` would run the wrong branch on the next click — installing
    // an already-installed channel. The ring's outcome is the truth.
    channel.installed = outcome === 'installed';
    // Now that the ring is at rest, repaint in place from the source of truth.
    // A changed folder answer repaints through `onTrustChange`.
    if (!(await refreshTrust())) await this.settle();
  }

  /**
   * The actual work behind one click. Resolves only when the user can SEE the
   * result — for a builtin channel that means after the rebuild has sealed,
   * not when the command returns, because the command returns before the
   * generation is on disk.
   */
  private async performChannelAction(channel: AvailablePlugin, build: BuildWatch, adopt: boolean): Promise<boolean> {
    if (channel.source === "builtin") {
      // Built-in channels: install/uninstall via dedicated commands. Emit
      // CHANNEL_INSTALL_CHANGED (not PLUGIN_INSTALLED) — the latter triggers
      // a rebuild path the backend already owns for built-ins.
      const result = channel.installed
        ? await commands.uninstallBuiltinChannel(channel.id)
        : await commands.installBuiltinChannel(channel.id);
      if (result.status !== "ok") return false;
      eventBus.emit(Events.CHANNEL_INSTALL_CHANGED, {
        channelId: channel.id,
        installed: !channel.installed,
      });
      await build.sealed();
      if (!channel.installed && adopt) await this.adoptAsHost(channel);
      return true;
    }

    if (channel.installed) return await removePlugin(channel.id);

    const result = await commands.installPlugin(channel.id);
    if (result.status !== "ok") return false;
    eventBus.emit(Events.PLUGIN_INSTALLED, { pluginId: channel.id });
    // Stack-backed channels (e.g. OnionPress): installing the embassy plugin
    // is instant; the stack itself is the long part. Keep the SAME ring
    // running across both, so the user sees one arc, not two.
    if (channel.requires_stack) {
      void startStackDownload(channel.id);
      if (!(await this.stackSettled(channel.id))) return false;
    }
    if (adopt) await this.adoptAsHost(channel);
    return true;
  }

  /**
   * Make a channel the site's host, immediately after installing it.
   *
   * Only when the Host row's "Add a host…" opened the catalog (`app.ts`):
   * arriving that way is already a statement about where THIS site
   * publishes, so it is the consent signal. The Hosts segment is not.
   *
   * Runs after the stack settles, not after the plugin copy. For a stack-backed
   * channel like OnionPress the plugin install is instant and the stack is the
   * whole wait; adopting at the earlier point would name a host that cannot
   * publish yet, and a failed stack would leave the site pointed at it.
   *
   * NON-FATAL by construction. The channel is installed either way and the Host
   * row still offers it, so the cost of failing here is one dropdown click —
   * never a failed install. The ring has already shown the install as done by
   * the time this runs, so it must not be able to turn that into an error.
   */
  private async adoptAsHost(channel: AvailablePlugin): Promise<void> {
    if (!channel.contributions?.includes('deploy_target')) return;
    try {
      const res = await commands.setDeployTarget(channel.id);
      if (res.status !== 'ok') {
        console.error('[channels] could not set the new host:', res.error);
        return;
      }
      // Same notification the Host row's own dropdown fires, so the Publish
      // button re-routes without waiting for the Deployment tab to remount.
      document.dispatchEvent(new CustomEvent(DEPLOY_TARGET_CHANGED));
    } catch (e) {
      console.error('[channels] could not set the new host:', e);
    }
  }

  /** Run (or adopt) a stack download on its tile's ring. */
  private async driveStack(id: string): Promise<void> {
    const ring = this.rings.get(id);
    if (!ring || ring.isBusy) return;
    const failed = getStackDownload(id)?.phase === 'failed';
    const outcome = await this.busy(id, () => ring.run({
      installing: true,
      progress: () => getStackDownload(id)?.pct ?? null,
      labels: ringLabels(this.nameOf(id), true),
      work: async () => {
        if (failed) retryStackDownload(id);
        return await this.stackSettled(id);
      },
    }));
    if (outcome === 'failed') {
      this.announce(t('channels.download_failed_tooltip', { name: this.nameOf(id) }));
      return;
    }
    this.announce(t('channels.ready', { name: this.nameOf(id) }));
    const row = this.roster.find((channel) => channel.id === id);
    if (row) row.installed = true;
    await this.settle();
  }

  /** Resolve when the stack download for `id` reaches a terminal state. */
  private stackSettled(id: string): Promise<boolean> {
    const verdict = () => {
      const d = getStackDownload(id);
      if (!d) return true;                        // gone = finished
      if (d.phase === 'failed') return false;
      return null;
    };
    const now = verdict();
    if (now !== null) return Promise.resolve(now);
    return new Promise((resolve) => {
      const unsub = subscribeStackDownloads(() => {
        const v = verdict();
        if (v === null) return;
        unsub();
        resolve(v);
      });
    });
  }

  private anyRingBusy(): boolean {
    for (const ring of this.rings.values()) if (ring.isBusy) return true;
    return false;
  }

  /**
   * The label for an id, via the row it came from when there is one.
   *
   * These strings reach `aria-label`, not only a tooltip, so a registry
   * plugin resolved from its id alone would announce a Title-Cased id while
   * its tile shows the published name.
   */
  private nameOf(id: string): string {
    const row = this.roster.find((channel) => channel.id === id);
    return row ? rowName(row) : channelName(id);
  }

  /** The pending set is the only thing [`tooltipText`] cannot read for itself. */
  private tooltipFor(channel: AvailablePlugin): string {
    return tooltipText(channel, this.pendingActions.has(channel.id));
  }
}

/** Points at the switch that lists preview plugins; App Settings holds it. */
function previewHint() {
  const hint = document.createElement("p");
  hint.className = "moss-plugin-catalog-preview-hint";
  const open = document.createElement("button");
  open.type = "button";
  open.className = "moss-link";
  open.textContent = t('settings.app_settings_link');
  open.addEventListener("click", () => void commands.openAppSettings());
  const text = document.createTextNode("");
  hint.append(text, " ", open);
  return { element: hint, text };
}
