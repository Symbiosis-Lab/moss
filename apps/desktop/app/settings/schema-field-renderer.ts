/**
 * SchemaFieldRenderer — the settings page's side of the setup contract.
 *
 * Draws a plugin's declared `settings[]` (the folded list, whatever surface
 * the manifest wrote them on) through the shared field renderer, wires
 * save-on-commit, and serializes the plugin's config to TOML. Secrets are the
 * exception: they render through `declared_credentials`, which carries the
 * stored-state answer, and their values go to the keystore — never this file.
 */

import { commands } from "../bindings";
import { emit } from "../platform/listen";
import { openExternal } from "@symbiosis-lab/moss-ui/ui/utils/open-external";
import type { CredentialPrompt, JsonValue, PluginConfigInfo, SettingField } from "../bindings";
import { createFieldRow, drawFieldInput, redrawAmounts, whenMatches, type FieldInput } from "@symbiosis-lab/moss-ui/ui/shared/ui/setting-field-input";
import { createPillInput } from "@symbiosis-lab/moss-ui/ui/shared/ui/pill-select";
import { t } from "@symbiosis-lab/moss-ui/ui/i18n/index";

export interface SchemaFieldRendererOptions {
  pluginName: string;
  /** Called after a successful save (after writePluginFile + refreshSlotContent). */
  onSave?: () => void;
}

export class SchemaFieldRenderer {
  private pluginName: string;
  private onSave?: () => void;

  /** Timer IDs for feedback fade-out — cleared in destroy(). */
  private feedbackTimers: ReturnType<typeof setTimeout>[] = [];

  /**
   * Current values, keyed by config key — seeded from EVERY key the config
   * holds, not just the drawn fields, so a save from this page never drops a
   * hidden field's value or a key a stepped flow wrote.
   */
  private values: Record<string, JsonValue> = {};

  /** The drawn plain fields, for `when` re-evaluation after each save. */
  private drawn: { field: SettingField; input: FieldInput }[] = [];

  /** Keys declared `secret` — kept out of the serialized config whatever holds them. */
  private secretKeys = new Set<string>();

  constructor(options: SchemaFieldRendererOptions) {
    this.pluginName = options.pluginName;
    this.onSave = options.onSave;
  }

  /** Render all declared fields into `container`. */
  render(container: HTMLElement, config: PluginConfigInfo): void {
    // One owner: whatever surface hands this a container gets the row
    // grammar.
    container.classList.add("moss-info-grid");

    this.values = { ...config.config_values };
    this.drawn = [];
    this.secretKeys = new Set(
      config.settings.filter((f) => f.type === "secret").map((f) => f.key)
    );

    // Credentials sit where the manifest declares them, read from
    // `declared_credentials` — the list the publish gate reads, with the
    // stored-state answer — so the page never offers a key twice.
    const credentials = new Map(config.declared_credentials.map((need) => [need.key, need]));

    // A heading precedes the first field of each run of same-named groups,
    // in manifest order — the schema has no separate "groups" list, so
    // the run itself is the only signal.
    let previousGroup: string | null = null;
    for (const field of config.settings) {
      if (field.hidden) {
        credentials.delete(field.key);
        continue;
      }
      const need = field.type === "secret" ? credentials.get(field.key) : undefined;
      if (field.type === "secret" && !need) continue;

      const group = field.group || null;
      if (group && group !== previousGroup) {
        const heading = document.createElement("h3");
        heading.className = "moss-settings-section-title";
        heading.textContent = group;
        container.appendChild(heading);
      }
      previousGroup = group;

      if (need) {
        credentials.delete(need.key);
        this.renderCredential(container, need);
        continue;
      }
      const input = this.drawField(field, config.settings);
      this.drawn.push({ field, input });
      container.appendChild(input.el);
    }
    this.applyWhen();

    for (const need of credentials.values()) this.renderCredential(container, need);
  }

  private drawField(field: SettingField, among: SettingField[]): FieldInput {
    const input = drawFieldInput(field, this.values[field.key], {
      among,
      values: this.values,
      onCommit: () => void this.commit(field, input).then(() => field.format === "currency" && this.redrawAmounts(among)),
    });
    return input;
  }

  /** An amount is drawn in its currency's decimals, so a new one redraws it. */
  private redrawAmounts(among: SettingField[]): void {
    redrawAmounts(this.drawn, (key) => this.values[key], (field) => this.drawField(field, among));
    this.applyWhen();
  }

  /**
   * A `when` that stops matching hides its field rather than unmounting it —
   * the value survives, exactly as the stored config key does.
   */
  private applyWhen(): void {
    for (const { field, input } of this.drawn) {
      input.el.hidden = !whenMatches(field, this.values);
    }
  }

  /**
   * A credential the manifest declares, drawn as a stored-state secret field.
   * Without it, a token moss holds but the service rejects has no path back:
   * the publish gate asks only for what is missing.
   */
  private renderCredential(container: HTMLElement, need: CredentialPrompt): HTMLElement {
    const { row: fieldEl, body } = createFieldRow({
      label: need.label,
      dataset: { credential: need.key },
    });

    this.renderSecretField(body, need.key, need.help_url, need.stored);

    const feedbackEl = document.createElement("span");
    feedbackEl.className = "moss-input-feedback";
    feedbackEl.setAttribute("data-feedback-for", need.key);
    body.appendChild(feedbackEl);

    container.appendChild(fieldEl);
    return fieldEl;
  }

  /** Destroy: clear all pending feedback timers. */
  destroy(): void {
    this.feedbackTimers.forEach((t) => clearTimeout(t));
    this.feedbackTimers = [];
  }

  /**
   * A credential moss holds, never a value in config.toml.
   *
   * The field shows whether a secret is stored and offers to replace or remove
   * it; it never shows the value, and never reads it back — `stored` arrived
   * with the declaration, which is all a settings page is entitled to know.
   * The write goes straight to the keystore, bypassing the TOML serializer
   * entirely: a secret that reached config.toml would land in a file the
   * user's vault syncs, which is the whole thing this type exists to prevent.
   */
  private renderSecretField(
    fieldEl: HTMLElement,
    fieldName: string,
    helpUrl: string | null,
    stored: boolean
  ): void {
    const input = createPillInput({ type: "password" });
    input.setAttribute("data-field", fieldName);

    const remove = document.createElement("button");
    remove.type = "button";
    remove.className = "moss-link";
    remove.textContent = t("schema.secret_remove");
    remove.hidden = true;

    // Stored: the input stands down to a "Stored" placeholder the user can type
    // over. Typing IS replacing, so there is no Replace button to explain.
    const showStored = (isStored: boolean) => {
      remove.hidden = !isStored;
      input.placeholder = isStored ? t("schema.secret_stored") : "";
      input.value = "";
    };
    showStored(stored);

    input.addEventListener("blur", async () => {
      const value = input.value;
      if (value === "") return;
      const r = await commands.setPluginSecret(this.pluginName, fieldName, value);
      if (r.status !== "ok") {
        this.showFeedback(fieldEl, fieldName, t("schema.failed_to_save"), "moss-input-feedback--error");
        return;
      }
      showStored(true);
      this.showFeedback(fieldEl, fieldName, t("schema.saved"), "moss-input-feedback--success");
      this.onSave?.();
    });
    input.addEventListener("keydown", (e) => {
      if ((e as KeyboardEvent).key === "Enter") {
        e.preventDefault();
        input.blur();
      }
    });

    remove.addEventListener("click", async () => {
      const r = await commands.clearPluginSecret(this.pluginName, fieldName);
      if (r.status !== "ok") {
        this.showFeedback(fieldEl, fieldName, t("schema.failed_to_save"), "moss-input-feedback--error");
        return;
      }
      showStored(false);
      this.showFeedback(fieldEl, fieldName, t("schema.secret_removed"), "moss-input-feedback--success");
      this.onSave?.();
    });

    fieldEl.appendChild(input);
    fieldEl.appendChild(remove);

    // A field with no way to obtain the credential is a dead end — the same
    // reason moss's credential modal renders this link.
    if (helpUrl) {
      const help = document.createElement("button");
      help.type = "button";
      help.className = "moss-link--subtle";
      help.setAttribute("data-action", `help:${fieldName}`);
      help.textContent = t("credentials.get_one");
      help.addEventListener("click", () => void openExternal(helpUrl));
      fieldEl.appendChild(help);
    }
  }

  // ---------------------------------------------------------------------------
  // Save logic
  // ---------------------------------------------------------------------------

  private async commit(field: SettingField, input: FieldInput): Promise<void> {
    // A failing `pattern` blocks the save — the input already shows why.
    if (!input.valid()) return;

    const next = input.value();
    const previous = this.values[field.key];
    if (JSON.stringify(next) === JSON.stringify(previous ?? null)) return;

    // `null` (a blanked input) unsets the key, the same answer the setup
    // contract's merge gives a null submit — the declared default applies on
    // the next read.
    if (next === null) {
      delete this.values[field.key];
    } else {
      this.values[field.key] = next;
    }

    try {
      const result = await commands.writePluginFile(
        this.pluginName,
        "config.toml",
        this.serializeToToml()
      );
      if (result.status !== "ok") {
        this.showFeedback(input.el, field.key, t("schema.failed_to_save"), "moss-input-feedback--error");
        return;
      }
    } catch {
      this.showFeedback(input.el, field.key, t("schema.failed_to_save"), "moss-input-feedback--error");
      return;
    }

    this.applyWhen();
    this.showFeedback(input.el, field.key, t("schema.saved"), "moss-input-feedback--success");
    commands.refreshSlotContent().then(() => emit("refresh-preview")).catch((e) => console.error(`[settings] refreshSlotContent failed after field save: ${e}`));
    this.onSave?.();
  }

  private showFeedback(
    fieldEl: HTMLElement,
    fieldName: string,
    message: string,
    modifier: string
  ): void {
    const feedback =
      (fieldEl.querySelector(`[data-feedback-for="${fieldName}"]`) as HTMLElement) ??
      (fieldEl.querySelector(".moss-input-feedback") as HTMLElement);

    if (!feedback) return;

    feedback.textContent = message;
    feedback.className = `moss-input-feedback ${modifier}`;

    if (modifier === "moss-input-feedback--success") {
      const t1 = setTimeout(() => {
        feedback.classList.add("moss-input-feedback--fade-out");
        const t2 = setTimeout(() => {
          feedback.textContent = "";
          feedback.className = "moss-input-feedback";
        }, 300);
        this.feedbackTimers.push(t2);
      }, 2000);
      this.feedbackTimers.push(t1);
    }
  }

  /**
   * Serialize every held value to TOML, typed by the value itself — the field
   * vocabulary decides what is DRAWN, the value decides how it is written.
   * Secrets never appear here: their keys are never in `values` (the keystore
   * holds them), and the filter keeps one out even if a stray write put one in
   * config.toml — this file syncs with the user's vault.
   */
  private serializeToToml(): string {
    return Object.entries(this.values)
      .filter(([key]) => !this.secretKeys.has(key))
      .map(([key, value]) => {
        if (typeof value === "boolean" || typeof value === "number") {
          return `${key} = ${value}`;
        }
        if (Array.isArray(value)) {
          const items = value.map((v) => `"${escapeToml(String(v))}"`).join(", ");
          return `${key} = [${items}]`;
        }
        if (value === null) return null;
        if (typeof value === "object") return null;
        return `${key} = "${escapeToml(value)}"`;
      })
      .filter((line): line is string => line !== null)
      .join("\n");
  }
}

function escapeToml(value: string): string {
  return value.replace(/\\/g, "\\\\").replace(/"/g, '\\"');
}
