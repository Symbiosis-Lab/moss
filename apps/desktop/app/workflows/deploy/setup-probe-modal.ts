/**
 * setup-probe-modal.ts — what the plugin can see and the manifest cannot say.
 *
 * The declared `setup` block answers everything a declaration can: which
 * credentials, which of them this user's settings select. This modal is the
 * rest — a daemon that must be running, a name that must be claimed — where
 * only the plugin knows the answer and often only the plugin can fix it.
 *
 * It is a conversation, not a verdict: the plugin returns blockers, moss
 * draws them, and submitting a blocker's form calls the same hook again with
 * that blocker's id and the values. The plugin does the work and answers with
 * the next state, until it says ready. The wait is deliberately unbounded — a
 * submit can be "start the daemon" — so Cancel is the escape, not a timeout.
 */

import { OutcomeModal } from "@symbiosis-lab/moss-ui/ui/shared/ui/outcome-modal";
import {
  drawFieldInput,
  redrawAmounts,
  type FieldInput,
  type SettingField,
  type SettingValue,
} from "@symbiosis-lab/moss-ui/ui/shared/ui/setting-field-input";
import { t } from "@symbiosis-lab/moss-ui/ui/i18n/index";

interface DrawnField { field: SettingField; input: FieldInput }

/**
 * Structural on purpose: this module sits behind the bindings seam, so it
 * declares the verdict shapes it consumes. The generated `bindings` types
 * are assignable to these, and the compiler checks that where the caller's
 * IPC result flows into a `Probe`.
 */
export interface SetupForm {
  fields?: SettingField[];
  submit: string;
}

export interface SetupBlocker {
  id: string;
  message?: string;
  form?: SetupForm | null;
  field_errors?: { [key in string]: string } | null;
}

export type SetupVerdict =
  | { status: "ready" }
  | { status: "blocked"; blockers?: SetupBlocker[] };

/**
 * Ask the plugin, carrying the blocker id the user answered and the submitted
 * values (`null, null` on the first ask).
 *
 * Structural on purpose: this module sits behind the bindings seam, so the
 * caller does the IPC. It resolves `null` for a plugin that has no verdict to
 * give — no deploy plugin, or one without the hook — and throws when the probe
 * itself failed.
 */
export type Probe = (
  action: string | null,
  values: Record<string, SettingValue> | null
) => Promise<SetupVerdict | null>;

/**
 * Blocker ids reserved for moss. An id under this prefix is HANDLED HERE and
 * never reaches the plugin.
 *
 * The prefix is reserved as a whole rather than one id at a time: a plugin
 * that ships a blocker called `moss:credentials` today would be silently
 * shadowed the day moss defines it, and a shadowed button is a button that
 * does something other than what its author wrote. So an unrecognized `moss:`
 * id is refused in the modal instead — the plugin author sees it, the user is
 * not left clicking a button moss quietly reinterpreted. The registry
 * validator should refuse such a manifest outright; until it does, this is
 * where the collision surfaces.
 */
export const MOSS_ACTION_PREFIX = "moss:";

/**
 * "The fix is a credential." moss opens its own credential modal instead of
 * dispatching to the hook.
 *
 * Without it, the canonical failure has no exit: the probe gets a 401 and
 * returns "your token was rejected", and the only button re-probes, which
 * returns the same blocker forever. The store still holds the bad value, so
 * the declared-credentials gate — which asks only for what is MISSING —
 * never fires either.
 */
export const CREDENTIALS_ACTION = `${MOSS_ACTION_PREFIX}credentials`;

/**
 * "The fix is moss's own stack." The host materializes a failed `stack` need
 * as a blocker with this id — a plugin-reported error could never wire the
 * remedy, because starting the stack is moss's, not the plugin's.
 */
export const STACK_ACTION = `${MOSS_ACTION_PREFIX}stack`;

/**
 * Bring the stack up (install if needed). Resolves when the bring-up settles;
 * the probe then re-runs from the top and the host re-evaluates the need.
 */
export type StartStack = () => Promise<void>;

/**
 * Collect the contribution's declared credentials in moss's own modal.
 *
 * Resolves `null` when the user saved — the probe then re-runs from the top,
 * because a new credential invalidates whatever the last verdict said, not
 * just the blocker whose form was submitted. Anything else is a reason to
 * stay put, in [`handleMossAction`]'s vocabulary: empty for a cancel, and a
 * sentence for a refusal the user needs to read.
 */
export type CollectCredentials = () => Promise<string | null>;

/**
 * A probe that failed, said as a blocker with nothing to submit.
 *
 * The plugin is the only thing that knows whether it can publish, so a probe
 * that cannot answer is not a publish that should proceed quietly — it is one
 * that would fail later with the service's error instead of the plugin's.
 */
export function probeFailure(message: string): SetupBlocker {
  return { id: "probe_failed", message };
}

/**
 * Run the first probe and build the modal it calls for, or `null` when the
 * plugin says it is ready and the publish should just proceed.
 *
 * The caller only decides whether to suspend the publish; which answers
 * deserve a window is this module's question. A probe that threw is one of
 * them — see [`probeFailure`].
 */
export async function probeModalIfNotReady(
  pluginName: string,
  probe: Probe,
  onDone: (ready: boolean) => void,
  collectCredentials: CollectCredentials,
  startStack: StartStack
): Promise<SetupProbeModal | null> {
  let blockers: SetupBlocker[];
  try {
    const verdict = await probe(null, null);
    if (!verdict || verdict.status === "ready") return null;
    blockers = verdict.blockers ?? [];
  } catch (e) {
    blockers = [probeFailure(e instanceof Error ? e.message : String(e))];
  }
  return new SetupProbeModal(pluginName, blockers, probe, onDone, collectCredentials, startStack);
}

export class SetupProbeModal extends OutcomeModal {
  private body: HTMLElement | null = null;
  private busy = false;
  /** The drawn form inputs of the current render, keyed by blocker id. */
  private forms = new Map<string, DrawnField[]>();

  /**
   * `onDone(true)` means the plugin said ready — the caller re-fires the
   * publish. `onDone(false)` is Cancel, and drops it.
   */
  constructor(
    private pluginName: string,
    private blockers: SetupBlocker[],
    private reprobe: Probe,
    onDone: (ready: boolean) => void,
    private collectCredentials: CollectCredentials,
    private startStack: StartStack
  ) {
    super(onDone);
  }

  /** A submit may be mid-flight; abandoning it would leave a half-done setup. */
  protected dismissable(): boolean {
    return !this.busy;
  }

  renderContent(): HTMLElement {
    const wrap = document.createElement("div");

    const title = document.createElement("h2");
    title.className = "moss-modal-title";
    title.textContent = t("setup_probe.title", { plugin: this.pluginName });
    wrap.appendChild(title);

    this.body = document.createElement("div");
    wrap.appendChild(this.body);
    this.renderBlockers();

    // Every blocker draws its own inline submit; Cancel is the one action
    // for the dialog as a whole, so it gets its own `.moss-modal-actions`
    // footer rather than sitting loose as a bare sibling.
    const actions = document.createElement("div");
    actions.className = "moss-modal-actions";

    const cancel = document.createElement("button");
    cancel.type = "button";
    cancel.className = "moss-btn moss-btn-secondary";
    cancel.setAttribute("data-action", "cancel");
    cancel.textContent = t("setup_probe.cancel");
    cancel.addEventListener("click", () => this.close());
    actions.appendChild(cancel);
    wrap.appendChild(actions);

    return wrap;
  }

  /** Redrawn whole on every answer: the next state is a new list of blockers. */
  private renderBlockers(): void {
    const body = this.body;
    if (!body) return;
    body.replaceChildren();
    this.forms = new Map();

    for (const blocker of this.blockers) {
      const row = document.createElement("div");
      row.className = "moss-field";
      row.setAttribute("data-need", blocker.id);

      if (blocker.message) {
        const message = document.createElement("p");
        message.className = "moss-settings-description";
        message.textContent = blocker.message;
        row.appendChild(message);
      }

      const form = blocker.form;
      if (form) {
        const drawn: DrawnField[] = [];
        const among = form.fields ?? [];
        const draw = (field: SettingField): FieldInput =>
          drawFieldInput(field, field.default ?? undefined, {
            among,
            values: Object.fromEntries(drawn.map(({ input }) => [input.key, input.value() ?? undefined])),
            onCommit: () => {
              if (field.format === "currency") redrawAmounts(drawn, (key) => among.find((f) => f.key === key)?.default ?? undefined, draw);
            },
          });
        for (const field of among) {
          const input = draw(field);
          const fieldError = blocker.field_errors?.[field.key];
          if (fieldError) input.setError(fieldError);
          drawn.push({ field, input });
          row.appendChild(input.el);
        }
        this.forms.set(blocker.id, drawn);

        const submit = document.createElement("button");
        submit.type = "button";
        submit.className = "moss-btn";
        submit.setAttribute("data-action", blocker.id);
        submit.textContent = form.submit;
        submit.disabled = this.busy;
        submit.addEventListener("click", () => void this.submit(blocker.id));
        row.appendChild(submit);
      }

      body.appendChild(row);
    }

    const error = document.createElement("p");
    error.className = "moss-input-feedback moss-input-feedback--error";
    error.setAttribute("data-slot", "error");
    body.appendChild(error);
  }

  private async submit(action: string): Promise<void> {
    if (this.busy) return;

    // A failing `pattern` blocks the submit locally; the field says why.
    const inputs = (this.forms.get(action) ?? []).map(({ input }) => input);
    if (inputs.some((input) => !input.valid())) return;
    const values: Record<string, SettingValue> = {};
    for (const input of inputs) {
      const value = input.value();
      if (value !== null) values[input.key] = value;
    }

    this.busy = true;
    this.renderBlockers();

    // Reserved ids are moss's, not the plugin's — see [`MOSS_ACTION_PREFIX`].
    // `busy` stays set across moss's own modal so this one cannot be
    // light-dismissed out from under it.
    let ask: string | null = action;
    if (action.startsWith(MOSS_ACTION_PREFIX)) {
      const refusal = await this.handleMossAction(action);
      if (refusal !== null) {
        this.busy = false;
        this.renderBlockers();
        // After the redraw: `renderBlockers` rebuilds the error slot.
        if (refusal !== "") this.setError(refusal);
        return;
      }
      // What moss's own action changed invalidates the whole verdict, not
      // the one blocker whose button was clicked — the probe restarts from
      // the top.
      ask = null;
    }

    let verdict: SetupVerdict | null;
    try {
      verdict = await this.reprobe(ask, ask === null ? null : values);
    } catch (e) {
      this.busy = false;
      this.renderBlockers();
      this.setError(e instanceof Error ? e.message : String(e));
      return;
    }

    this.busy = false;
    if (!verdict || verdict.status === "ready") {
      this.finish(true);
      return;
    }

    this.blockers = verdict.blockers ?? [];
    this.renderBlockers();
  }

  private setError(message: string): void {
    const slot = this.body?.querySelector('[data-slot="error"]');
    if (slot) slot.textContent = message;
  }

  /**
   * Run one of moss's own actions.
   *
   * `null` means "done, now re-probe". A string is a reason to stay put, and
   * an empty one is the user cancelling — nothing to say about that.
   *
   * An id moss does not recognize is REFUSED, not forwarded: forwarding would
   * hand the plugin an id it may already use for something else the day moss
   * defines it, which is the silent shadowing the prefix exists to prevent.
   */
  private async handleMossAction(action: string): Promise<string | null> {
    if (action === STACK_ACTION) {
      await this.startStack();
      return null;
    }
    if (action !== CREDENTIALS_ACTION) {
      return t("setup_probe.reserved_action", { id: action });
    }
    return this.collectCredentials();
  }
}
