/**
 * An added plugin's line in the catalog: its name and version with any update
 * offer, a link to the page that draws its settings (or those settings here,
 * for a plugin no page draws), what it runs, and Remove.
 */
import { t } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { PluginSection, fillVersionRow, hasSettings, requiresText, type PluginConfigInfo } from "../plugin";

export interface LineOptions {
  id: string;
  name: string;
  config: PluginConfigInfo | undefined;
  /** The name of the page that draws its settings; null when they are drawn on this line. */
  part: string | null;
  openPart: () => void;
  remove: () => void;
}

function drawPluginLine(o: LineOptions): { el: HTMLElement; body: PluginSection | null } {
  const el = document.createElement("div");
  el.className = "moss-plugin-catalog-line";
  el.id = `moss-plugin-line-${o.id}`;
  el.dataset.pluginId = o.id;
  el.setAttribute("role", "group");
  el.setAttribute("aria-label", o.name);

  const head = document.createElement("div");
  head.className = "moss-plugin-catalog-line-head";
  const title = document.createElement("span");
  title.className = "moss-label";
  title.textContent = o.name;
  const version = document.createElement("span");
  version.className = "moss-settings-version-row";
  head.append(title);
  // Asked once the line is placed; a closed line is out of the page and takes no late answer.
  queueMicrotask(() => void fillVersionRow(version, o.id, () => el.isConnected));
  if (o.part) {
    const link = document.createElement("button");
    link.type = "button";
    link.className = "moss-link";
    link.textContent = o.part;
    link.addEventListener("click", o.openPart);
    head.appendChild(link);
  }
  const remove = document.createElement("button");
  remove.type = "button";
  remove.className = "moss-link--subtle";
  remove.textContent = t("site_settings.remove");
  remove.setAttribute("aria-label", t("channels.click_to_remove", { name: o.name }));
  remove.addEventListener("click", o.remove);
  head.appendChild(remove);
  el.append(head, version);

  const runs = o.config ? requiresText(o.config) : null;
  if (runs) {
    const row = document.createElement("div");
    row.className = "moss-settings-requires-row";
    row.textContent = runs;
    el.appendChild(row);
  }
  if (!o.config || o.part || !hasSettings(o.config)) return { el, body: null };
  const slot = document.createElement("div");
  slot.dataset.slot = "plugin-line-settings";
  el.appendChild(slot);
  const body = new PluginSection(o.config, "fields");
  void body.mount(slot);
  return { el, body };
}

/**
 * The one open line under the added list. A press on an added tile opens its
 * line and a second press closes it; Remove there runs the same confirm and
 * ring a press on the tile used to.
 */
export class AddedLines {
  private configs = new Map<string, PluginConfigInfo>();
  private open: { id: string; el: HTMLElement; body: PluginSection | null } | null = null;

  constructor(private readonly hooks: {
    tileOf: (id: string) => HTMLElement | null;
    openPlugin: (id: string) => void;
    partLabel: (id: string) => string | null;
    remove: (id: string) => void;
  }) {}

  setPluginConfigs(configs: PluginConfigInfo[]): void {
    this.configs = new Map(configs.map((c) => [c.plugin_id, c]));
  }

  toggle(id: string, name: string): void {
    const wasOpen = this.open?.id === id;
    this.close();
    if (!wasOpen) this.show(id, name);
  }

  show(id: string, name: string): void {
    if (this.open?.id !== id) {
      this.close();
      const tile = this.hooks.tileOf(id);
      if (!tile) return;
      const { el, body } = drawPluginLine({
        id,
        name,
        config: this.configs.get(id),
        part: this.hooks.partLabel(id),
        openPart: () => this.hooks.openPlugin(id),
        remove: () => this.hooks.remove(id),
      });
      (tile.parentElement ?? tile).after(el);
      tile.setAttribute("aria-expanded", "true");
      tile.setAttribute("aria-controls", el.id);
      this.open = { id, el, body };
    }
    this.open?.el.scrollIntoView({ block: "nearest" });
  }

  close(): void {
    if (!this.open) return;
    this.open.body?.unmount();
    this.open.el.remove();
    this.hooks.tileOf(this.open.id)?.setAttribute("aria-expanded", "false");
    this.open = null;
  }
}
