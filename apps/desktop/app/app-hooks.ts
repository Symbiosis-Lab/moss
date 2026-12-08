/**
 * Project-open hooks coordination for the app shell.
 *
 * `runHooksOnce()` caches the in-flight `runProjectOpenHooks` promise so
 * concurrent callers (boot path, folder-switch path, future plugin paths)
 * share one Rust round-trip per folder lifecycle. The Rust coordinator's
 * single-flight lock thus becomes defense-in-depth — without this cache,
 * the loser of the JS-side race would receive `all_skipped` and falsely
 * conclude "not moss-hosted" and skip registering the Analytics tab.
 *
 * `resetHooksCache()` MUST be called at the start of every folder switch
 * so the new folder's coordinator call isn't served the previous folder's
 * cached promise.
 */

import { commands } from "./bindings";
import type { ReconcileOutcome } from "./bindings";
import { t } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { AnalyticsSection } from "./settings/sections/analytics";
import { eventBus, Events, type FirstPublishCompleteEvent } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import type { SettingsSection } from "./settings/sections/base-section";
import type { ToastOptions, ToastAdvisory } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager";
import { askAtOpen, resetFolderTrust } from "./workflows/folder-trust/folder-trust";
import { cancelQueued, queueOrRun } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/overlay-toast-gate";

type RunHooksResult = Awaited<ReturnType<typeof commands.runProjectOpenHooks>>;

let inflight: Promise<RunHooksResult> | null = null;
let generation = 0;

export function runHooksOnce(): Promise<RunHooksResult> {
  if (!inflight) {
    inflight = commands.runProjectOpenHooks().finally(() => {
      inflight = null;
    });
  }
  return inflight;
}

const TRUST_DIALOG_ID = "folder-trust-dialog";

export function resetHooksCache(): void {
  // A question still queued behind the overlay asks about the previous
  // folder; its Trust would record the next one.
  cancelQueued(TRUST_DIALOG_ID);
  resetFolderTrust();
  inflight = null;
  generation++;
}

export function currentHooksGeneration(): number {
  return generation;
}

// Test-only exports.
export const __test__runHooksOnce = runHooksOnce;
export const __test__resetHooksCache = resetHooksCache;
export const __test__currentHooksGeneration = currentHooksGeneration;

/**
 * Why this call is happening — same shape as the Matters plugin's
 * `isUserPresent(trigger)`: a fact the CALLER knows and the
 * coordinator does not guess. "background" is the boot-time open of the
 * folder moss is already pointed at; "user_action" is the user choosing a
 * different one (reinitializeSettingsForFolder, off the recents menu or
 * an Open Folder pick).
 */
type ApplyTrigger = "background" | "user_action";

function isUserPresent(trigger: ApplyTrigger): boolean {
  return trigger === "user_action";
}

interface ApplyOpts {
  trigger: ApplyTrigger;
  modal: {
    registerSection: (section: SettingsSection, asId?: string) => void;
    unregisterSection: (id: string) => void;
  };
  store: { set: (v: ReconcileOutcome) => void };
  toast: {
    showToast: (advisory: ToastAdvisory, opts?: ToastOptions) => void;
    showAck: (what: string, opts?: ToastOptions) => void;
  };
}

export function applyHooksReport(report: RunHooksResult, opts: ApplyOpts): void {
  if (report.status !== "ok") {
    console.warn(`[project-open] hook coordinator failed: ${report.error}`);
    return;
  }

  const {
    pull_site_data,
    migrate_legacy_config,
    reconcile_identity,
    reconcile_identity_outcome,
    folder_trust,
  } = report.data;

  // A folder's plugins do not run until the folder is trusted. The question
  // has no other home, so it shows whatever the trigger, gated only by
  // overlay-toast-gate.ts: the site opens first.
  queueOrRun(TRUST_DIALOG_ID, () => askAtOpen(folder_trust ?? { answer: null, plugins: [] }));

  // AnalyticsSection: register on success, unregister on skipped (a site
  // moss does not host yet; registerAnalyticsOnFirstPublish adds it later).
  // Unregister here (rather than synchronously in reinitializeSettingsForFolder)
  // delays the tab-hide until the new outcome is known.
  if (pull_site_data.kind !== "skipped") {
    opts.modal.registerSection(new AnalyticsSection({ initialPullOutcome: pull_site_data }));
  } else {
    opts.modal.unregisterSection("analytics");
  }

  if (migrate_legacy_config.kind === "failed") {
    console.warn(`[project-open] config migration failed: ${migrate_legacy_config.error}`);
  }
  if (reconcile_identity.kind === "failed") {
    console.warn(`[project-open] identity reconcile failed: ${reconcile_identity.error}`);
  }

  if (reconcile_identity_outcome) {
    // The store write is not gated — settings UI (deployment.ts) reads it
    // synchronously and must see the outcome the moment this coordinator
    // has it, overlay or not. Only the TOAST waits, and only for a
    // background-discovered outcome: a boot-time reconcile the user did not
    // ask for stays in its other home, the Deployment row (deployment.ts
    // subscribes to the same store write above); a folder switch — the user
    // acting — still gets the toast, same rule as Matters' notifySessionExpired.
    opts.store.set(reconcile_identity_outcome);
    const kind = reconcile_identity_outcome.state.kind;
    if (kind === "network_error" && isUserPresent(opts.trigger)) {
      queueOrRun("reconcile-network-error-toast", () => {
        opts.toast.showToast(
          {
            what: `Couldn't verify your email with seta — open Settings → Publishing to retry.`,
            severity: "NeedsAction",
          },
          { duration: 5000 },
        );
      });
    } else if (kind === "revoked") {
      // Revoked is visible in the Deployment row —
      // no toast, the signal lives in exactly one home.
      console.warn("[reconcile] access revoked — email cleared locally, re-verification required");
    }
  }
}

/** A first publish to moss makes the site one moss hosts, so its Analytics
 *  tab appears then rather than at the next folder open. Returns the
 *  unsubscribe. */
export function registerAnalyticsOnFirstPublish(modal: Pick<ApplyOpts["modal"], "registerSection"> & { getSectionIds(): Iterable<string> }): () => void {
  return eventBus.on<FirstPublishCompleteEvent>(Events.FIRST_PUBLISH_COMPLETE, (e) => {
    // Registering again would swap out a mounted instance without unmounting it.
    if (e.method === "moss" && !Array.from(modal.getSectionIds()).includes("analytics")) modal.registerSection(new AnalyticsSection());
  });
}
