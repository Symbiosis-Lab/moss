/**
 * credential-modal.ts — moss asking for a credential, so a plugin never has to.
 *
 * A deploy plugin declares what it needs (`contributes.deploy_target.setup`)
 * and moss collects it. That division is the point: a plugin drawing its own
 * password field teaches people to type credentials into whatever asks, which
 * is the habit phishing runs on. Here the chrome is always moss's, so "does
 * this window belong to moss" is a question the user can actually answer.
 *
 * The value goes to the credential store (`set_plugin_secret`), never to the
 * plugin's `config.toml` — see `identity::secrets` for why that matters.
 */

import { OutcomeModal } from "@symbiosis-lab/moss-ui/ui/shared/ui/outcome-modal";
import { openExternal } from "@symbiosis-lab/moss-ui/ui/utils/open-external";
import { onMossEvent } from "@symbiosis-lab/moss-ui/ui/utils/moss-events";
import { t } from "@symbiosis-lab/moss-ui/ui/i18n/index";

/**
 * What to ask for. Structural on purpose: this module sits behind the bindings
 * seam, so the caller does the IPC — both the reading of the needs and the
 * writing of the answers.
 */
export interface CredentialNeeds {
  plugin_name: string;
  credentials: { key: string; label: string; help_url: string | null }[];
  /**
   * Why moss is asking again — the plugin's own sentence, set only when a
   * plugin rejected a stored value. Rendered as TEXT, never as markup: the
   * words cross a sandbox boundary.
   */
  detail?: string | null;
}

export class CredentialModal extends OutcomeModal {
  private inputs = new Map<string, HTMLInputElement>();

  /**
   * `store` returns false when the write failed. `onDone(true)` means every
   * credential was stored — the caller re-fires the publish. `onDone(false)` is
   * Cancel, and drops it.
   */
  constructor(
    private needs: CredentialNeeds,
    private store: (key: string, value: string) => Promise<boolean>,
    onDone: (saved: boolean) => void
  ) {
    super(onDone);
  }

  renderContent(): HTMLElement {
    const wrap = document.createElement("div");

    const title = document.createElement("h2");
    title.className = "moss-modal-title";
    title.textContent = t("credentials.title", { plugin: this.needs.plugin_name });
    wrap.appendChild(title);

    // The plugin's reason comes first: the user asked to publish and is being
    // asked again instead.
    if (this.needs.detail) {
      const reason = document.createElement("p");
      reason.className = "moss-input-feedback moss-input-feedback--error";
      reason.setAttribute("data-slot", "detail");
      reason.textContent = this.needs.detail;
      wrap.appendChild(reason);
    }

    for (const need of this.needs.credentials) {
      const field = document.createElement("div");
      field.className = "moss-field";

      const label = document.createElement("span");
      label.className = "moss-label";
      label.textContent = need.label;
      field.appendChild(label);

      const input = document.createElement("input");
      input.type = "password";
      input.className = "moss-input";
      input.setAttribute("data-field", need.key);
      input.autocomplete = "off";
      input.spellcheck = false;
      field.appendChild(input);
      this.inputs.set(need.key, input);

      // A prompt with no way to obtain the credential is a dead end.
      if (need.help_url) {
        const help = document.createElement("button");
        help.type = "button";
        help.className = "moss-link--subtle";
        help.setAttribute("data-action", `help:${need.key}`);
        help.textContent = t("credentials.get_one");
        const url = need.help_url;
        help.addEventListener("click", () => void openExternal(url));
        field.appendChild(help);
      }

      wrap.appendChild(field);
    }

    const error = document.createElement("p");
    error.className = "moss-input-feedback moss-input-feedback--error";
    error.setAttribute("data-slot", "error");
    wrap.appendChild(error);

    // Footer contract: Cancel leading (real .moss-btn-secondary, never a text
    // link), the default/primary trailing. Cancel is appended FIRST — DOM
    // order is left-to-right in a plain row.
    const actions = document.createElement("div");
    actions.className = "moss-modal-actions";

    const cancel = document.createElement("button");
    cancel.type = "button";
    cancel.className = "moss-btn moss-btn-secondary";
    cancel.setAttribute("data-action", "cancel");
    cancel.textContent = t("credentials.cancel");
    cancel.addEventListener("click", () => this.close());
    actions.appendChild(cancel);

    const save = document.createElement("button");
    save.type = "button";
    save.className = "moss-btn moss-btn-primary";
    save.setAttribute("data-action", "save");
    save.textContent = t("credentials.save");
    save.addEventListener("click", () => void this.handleSave(save, error));
    actions.appendChild(save);

    wrap.appendChild(actions);
    return wrap;
  }

  /**
   * Store every field, then hand the publish back.
   *
   * All or nothing: a partial save would leave the gate still unsatisfied but
   * with some values banked, so the next attempt asks a different question
   * than the one the user just answered. An empty field is the same as no
   * answer — better to say so than to store an empty token that fails at the
   * far end with a service's error message.
   */
  private async handleSave(save: HTMLButtonElement, error: HTMLElement): Promise<void> {
    error.textContent = "";
    const values = new Map<string, string>();
    for (const [key, input] of this.inputs) {
      if (input.value === "") {
        error.textContent = t("credentials.all_required");
        input.focus();
        return;
      }
      values.set(key, input.value);
    }

    save.disabled = true;
    for (const [key, value] of values) {
      if (!(await this.store(key, value))) {
        error.textContent = t("credentials.failed");
        save.disabled = false;
        return;
      }
    }

    this.finish(true);
  }
}


/** The wire shape of `MossEvent::CredentialRequest`. */
export interface CredentialRequest {
  token: number;
  plugin: string;
  plugin_name: string;
  key: string;
  label: string;
  help_url: string | null;
  detail: string | null;
}

/**
 * Open moss's credential modal for one request and answer it.
 *
 * Exported for tests: the ports are injected so the flow can be exercised
 * without a Tauri bridge, and the assertion worth making is that exactly one
 * answer leaves for every request.
 */
export function answerCredentialRequest(
  request: CredentialRequest,
  ports: {
    store: (plugin: string, key: string, value: string) => Promise<boolean>;
    answer: (token: number, value: string | null) => void;
    open: (modal: CredentialModal) => void;
  }
): Promise<void> {
  return new Promise((resolve) => {
    // The value the modal stored, captured on the way past: the host needs to
    // hand it back to the plugin, and re-reading it is not offered — nothing in
    // moss may read a stored secret back out.
    let stored: string | null = null;
    let settled = false;
    const settle = (value: string | null) => {
      if (settled) return;
      settled = true;
      ports.answer(request.token, value);
      resolve();
    };

    const modal = new CredentialModal(
      {
        plugin_name: request.plugin_name,
        credentials: [
          { key: request.key, label: request.label, help_url: request.help_url },
        ],
        detail: request.detail,
      },
      async (key, value) => {
        const ok = await ports.store(request.plugin, key, value);
        if (ok) stored = value;
        return ok;
      },
      (saved) => settle(saved ? stored : null)
    );
    ports.open(modal);

    // A modal the screen refused — moss's own first-publish credential modal is
    // already up — never reaches its close path, so nothing would ever answer.
    // The plugin's hook is parked on this answer and the watchdog is held off
    // for as long as it waits, so a request that cannot be shown is cancelled
    // here rather than left to hang.
    if (!modal.isOpen()) settle(null);
  });
}

/**
 * The two IPC calls this needs, in the shape `bindings.ts` already has — passed
 * in rather than imported, because this module sits behind the bindings seam.
 */
export interface CredentialPromptPorts {
  setPluginSecret(plugin: string, key: string, value: string): Promise<{ status: string }>;
  submitCredentialPrompt(token: number, value: string | null): Promise<unknown>;
  abandonCredentialPrompts(): Promise<unknown>;
}

/**
 * Wire the listener for the lifetime of the shell.
 *
 * Abandoning first is not housekeeping: a reload takes the modal with it while
 * the plugin's hook stays parked, and the watchdog is held off for exactly as
 * long as a question is open. Anything still parked when this runs has no
 * surface left to answer it.
 */
export async function mountCredentialPromptListener(
  commands: CredentialPromptPorts
): Promise<void> {
  void commands.abandonCredentialPrompts();
  // One question at a time. Two plugins can be parked at once on the Rust side
  // and a second must not silently drop the first — but only one modal of a
  // given class can hold the screen, so the second is opened when the first has
  // been answered. The Rust map stays the single record of what is parked.
  let queue: Promise<void> = Promise.resolve();
  await onMossEvent("CredentialRequest", (msg) => {
    const request = msg.payload as CredentialRequest;
    queue = queue.then(() =>
      answerCredentialRequest(request, {
        store: (plugin, key, value) =>
          commands.setPluginSecret(plugin, key, value).then((r) => r.status === "ok"),
        answer: (token, value) => void commands.submitCredentialPrompt(token, value),
        open: (modal) => modal.open(),
      })
    );
  });
}
