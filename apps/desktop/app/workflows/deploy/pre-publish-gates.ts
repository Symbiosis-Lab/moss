/**
 * pre-publish-gates.ts — everything a Publish click asks before it publishes.
 *
 * Nine questions, one shape: evaluate, and either let the publish through or
 * hand back the way out to show instead. They were five hand-written branches
 * inside `handleDeployClick`, all with the same body — which is why a fourth
 * and a fifth grew the file rather than the list. Here the ORDER IS DATA, so
 * adding a sixth is a row, and a test can read the order instead of the source.
 *
 * The order is not arbitrary. Everything knowable at t=0 is asked at t=0: the
 * cheapest and most local first (a broken image reference, read off disk), the
 * costliest last (the plugin's own probe, a cold engine spawn plus whatever
 * network call it makes). And every gate re-runs on its own when the publish
 * re-fires, which is what makes the resume nothing but "click again".
 *
 * Structural on purpose: this module sits behind the bindings seam, so the
 * caller does every IPC call and hands the answers over.
 */

import { eventBus, Events, type PushNoticeEvent, type ClearNoticeEvent } from "@symbiosis-lab/moss-ui/ui/context/event-bus";
import { t } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { CredentialModal, type CredentialNeeds } from "./credential-modal";
import { probeModalIfNotReady, type Probe } from "./setup-probe-modal";
import type { PublishScope } from './publish-receipt';
import type { PublishPreflightProjection, PendingRemovals, UnlinkedFolder, MembersFile } from '../../platform/fs';
import {
  refreshAndOpenPublishPreflight,
  MembersFilesModal,
  RemovedAddressModal,
  UnlinkedFoldersModal,
  hostOf,
  type PublishPreflightOpenRequest,
} from './publish-preflight-modal';
import type { PublishPreflightStore } from '@symbiosis-lab/moss-ui/ui/shared/preflight-store';
import { error } from '@symbiosis-lab/moss-ui/ui/log';

/** Checking can withdraw a target. Another visit's rail, the same page opened again included, cannot grant one. */
export function checkedScope(pressed: PublishScope, current: PublishScope): PublishScope {
  if (pressed === current || pressed.retry) return pressed;
  if (pressed.sourcePath !== current.sourcePath || pressed.visit !== current.visit) return { ...pressed, byName: true };
  const keep = (p: string) => current.platforms.includes(p);
  const platforms = pressed.platforms.filter(keep);
  return {
    ...pressed, platforms,
    copiesDue: pressed.copiesDue.filter(keep),
    editors: pressed.editors?.filter(keep),
    byName: pressed.byName || current.byName || platforms.length !== current.platforms.length || platforms.length !== pressed.platforms.length,
  };
}

/** The projection gate is fail-open only when its transport read rejects; Rust
 * remains the deploy authority. A broken projection still stops immediately. */
export async function runPublishPreflightGate(
  store: PublishPreflightStore<PublishPreflightProjection>,
  folder: string,
  open: (request: PublishPreflightOpenRequest) => void,
): Promise<boolean> {
  try {
    return await refreshAndOpenPublishPreflight(store, folder, open);
  } catch {
    error('[DEPLOY] publish-preflight refresh failed; continuing to backend');
    return false;
  }
}

/** What `get_deploy_config` says, narrowed to what the gates read. */
export interface DeployConfigLike {
  site_id?: string | null;
  deploy_method?: string | null;
  site_url?: string | null;
}

/** What `check_publish_setup` says, narrowed to what the gates read. */
export interface PublishSetupLike {
  plugin: string;
  plugin_name: string;
  wants_check: boolean;
  /** Every credential the contribution declares, each saying whether moss
   *  already holds it. One list, two readings: the gate below asks for the
   *  `!stored` ones, and the probe modal's `moss:credentials` action offers
   *  all of them, because correcting a bad token is not supplying a missing
   *  one. */
  credentials: (CredentialNeeds["credentials"][number] & { stored: boolean })[];
}

/**
 * How to show the way out of a gate that stopped the publish.
 *
 * A gate that has already spoken for itself returns [`spokenAlready`]: the
 * stale-source gate posts its rows into the progress panel's advisory zone,
 * which is a louder surface than a modal and needs no second window.
 */
export type GateStop = () => void;

/** For a gate whose own surface has already appeared — or, when a gate could
 *  not run at all, for a stop with nowhere to send the reader. */
const spokenAlready: GateStop = () => {};

/** One question, asked before publishing. */
export interface PrePublishGate {
  /** Stable name: what a log line and the ordering test call this gate. */
  id: string;
  /** `null` lets the publish through; a [`GateStop`] holds it. */
  check(): Promise<GateStop | null>;
  /** About the website upload: a publish that sends only channels skips it. */
  site?: true;
}

/** Everything the gates need from the app, and nothing they can reach alone. */
export interface GateDeps {
  /** Opens the preflight modal and says `true` when the folder's pages are broken. */
  publishPreflight(): Promise<boolean>;
  /** Site-root-relative unresolved inputs of the selected sealed build.
   *  `null` for a failed query, which blocks publish. */
  staleSources(): Promise<string[] | null>;
  /** The engine's pending removals: pages this publish would take offline
   *  although the author did not delete their source, and has not accepted,
   *  with the redirects that keep the moved ones. Asked afresh on every
   *  click, so what the engine remembers is the only record of acceptance. */
  pendingRemovals(): Promise<PendingRemovals>;
  /** Write one proposed redirect; resolves to what is still pending once it
   *  has built, or `null` when it could not be written. */
  addRedirect(from: string, to: string): Promise<PendingRemovals | null>;
  /** Record the author's acceptance of exactly `paths`, the rows they were
   *  shown. Resolves to the paths the engine ignored (no longer pending), or
   *  `null` when it could not be recorded. */
  acceptRemovedAddresses(paths: string[]): Promise<string[] | null>;
  /** Folders ordered by hand whose pages don't link to each other and whose
   *  home page has not said whether they should; none once this click chose to
   *  publish them as they are. */
  unlinkedFolders(): Promise<UnlinkedFolder[]>;
  /** Write the answer on a folder's home page; resolves to the folders still
   *  unanswered once it has built, or `null` when it could not be written. */
  answerUnlinkedFolder(home: string, links: boolean): Promise<UnlinkedFolder[] | null>;
  /** The files of members pages not shown to the author yet as they are now,
   *  and how to record that they have been. */
  membersFiles(): Promise<{ untold: MembersFile[]; tell(): void }>;
  /** `null` for unreadable as well as unset: both mean "not configured". */
  deployConfig(): Promise<DeployConfigLike | null>;
  setupNeeds(): Promise<PublishSetupLike | null>;
  storeSecret(plugin: string, key: string, value: string): Promise<boolean>;
  /** Throws when the probe failed — the modal says so rather than publishing. */
  runSetupCheck: Probe;
  /** Bring moss's stack up — the remedy behind a host `moss:stack` blocker. */
  startStack(): Promise<void>;
  /** The two wizards, opened by the caller. Both reach the app shell — the
   *  OnionPress one for its command adapter, the first-publish one through
   *  `UIUtils` — and importing either here would close a cycle back onto
   *  deploy-handler. The credential modal, which needs nothing but this gate's
   *  own answer, is built below. */
  openOnionPressWizard(): void;
  openFirstPublishModal(options?: { server?: boolean }): void;
  /** Whether the folder has a server saved for publishing to its own server. */
  serverSet(): Promise<boolean>;
  /** Re-fire the click once the user has answered a gate. `asTheyAre` goes on
   *  past the unlinked folders, for the rest of this click only. */
  retry(asTheyAre?: boolean): void;
}

/** What the click needs to know after every gate has been asked. */
export interface PrePublishOutcome {
  /** The gate that held the publish and the way out it offers, or `null` to
   *  go ahead. The caller opens it, so the button can be handed back first. */
  stoppedBy: { gate: string; open: GateStop } | null;
  /** The config the gates read, which the publish itself needs too. */
  config: DeployConfigLike | null;
}

/**
 * The removal gate's commands, wired to the app's commands for `folder`.
 * `commands` is passed in, not imported: this module sits behind the bindings
 * seam, so the caller hands over the seam.
 */
export function removalGateDeps(
  folder: string,
  commands: {
    getPendingRemovals(folder: string): Promise<PendingRemovals>;
    addRedirect(
      folder: string,
      from: string,
      to: string,
    ): Promise<{ status: "ok"; data: null } | { status: "error"; error: unknown }>;
    readyToPublishFolder(folder: string): Promise<{ status: "ok"; data: null } | { status: "error"; error: unknown }>;
    acceptRemovedAddresses(
      folder: string,
      paths: string[],
    ): Promise<{ status: "ok"; data: string[] } | { status: "error"; error: unknown }>;
  },
): Pick<GateDeps, "pendingRemovals" | "addRedirect" | "acceptRemovedAddresses"> {
  return {
    pendingRemovals: () => commands.getPendingRemovals(folder),
    addRedirect: async (from, to) => {
      if ((await commands.addRedirect(folder, from, to)).status === "error") return null;
      // Readiness rebuilds for the write, so the answer is never the record before it.
      if ((await commands.readyToPublishFolder(folder)).status === "error") return null;
      return commands.getPendingRemovals(folder);
    },
    acceptRemovedAddresses: (paths) =>
      commands.acceptRemovedAddresses(folder, paths).then((r) => (r.status === "ok" ? r.data : null)),
  };
}

/** The unlinked-folder gate's commands, wired as `removalGateDeps` is.
 *  `asTheyAre` is the author's choice, on this click, to publish them unanswered. */
export function unlinkedGateDeps(
  folder: string,
  asTheyAre: boolean,
  store: PublishPreflightStore<PublishPreflightProjection>,
  commands: {
    answerUnlinkedFolder(folder: string, home: string, links: boolean): Promise<{ status: "ok" | "error" }>;
    readyToPublishFolder(folder: string): Promise<{ status: "ok" | "error" }>;
  },
): Pick<GateDeps, "unlinkedFolders" | "answerUnlinkedFolder"> {
  const unlinked = async () => (await store.refresh(folder))?.unlinked_folders ?? [];
  return {
    // Unreadable never holds the publish: the engine still has its own checks.
    unlinkedFolders: async () => (asTheyAre ? [] : unlinked().catch(() => [])),
    answerUnlinkedFolder: async (home, links) => {
      if ((await commands.answerUnlinkedFolder(folder, home, links)).status === "error") return null;
      // Readiness rebuilds for the write, so the answer is never the record before it.
      if ((await commands.readyToPublishFolder(folder)).status === "error") return null;
      return unlinked().catch(() => null);
    },
  };
}

/** What this run has shown for each folder. Publish in the dialog asks the gates
 *  again, so without it an app that cannot store would never get past them. */
const toldMembersFiles = new Map<string, string[]>();

/** The members-files gate's reads. What was shown is kept with the app, not in
 *  the folder: it is about this person, and changes nothing published. */
export function membersFilesGateDeps(
  folder: string,
  store: PublishPreflightStore<PublishPreflightProjection>,
): Pick<GateDeps, "membersFiles"> {
  const key = `moss.members-files.told:${folder}`;
  const told = (): string[] => {
    try { return toldMembersFiles.get(key) ?? JSON.parse(localStorage.getItem(key) ?? "[]"); } catch { return []; }
  };
  return {
    membersFiles: async () => {
      const files = (await store.refresh(folder).catch(() => null))?.members_files ?? [];
      const before = new Set(told());
      return {
        untold: files.filter((file) => !before.has(JSON.stringify(file))),
        tell: () => {
          const now = files.map((file) => JSON.stringify(file));
          toldMembersFiles.set(key, now);
          try { localStorage.setItem(key, JSON.stringify(now)); } catch { /* asked again after a restart */ }
        },
      };
    },
  };
}

/**
 * The gates, in the order a Publish click asks them.
 *
 * Exported as data so the order is readable — by a test, and by the next
 * person adding one. Two gates ask for the config and two for the setup needs;
 * `runPrePublishGates` hands in a deps whose reads are shared, so each costs
 * one IPC round trip per click.
 */
export function prePublishGates(deps: GateDeps): PrePublishGate[] {
  return [
    {
      // The folder's own pages: a missing picture or a linked draft stops the
      // site going out. The modal it opens is its own surface.
      id: "publish-preflight",
      site: true,
      check: async () => ((await deps.publishPreflight()) ? spokenAlready : null),
    },
    {
      // A read of the active folder's selected sealed generation, no network.
      id: "stale-sources",
      site: true,
      check: async () => {
        const stale = await deps.staleSources();
        return refuseIfContentStale(stale) ? spokenAlready : null;
      },
    },
    {
      // The OnionPress FIRST publish gets its own wizard (pick an onion name →
      // deploy → success) rather than the moss first-publish choice or a silent
      // plugin deploy. `deploy_method` is the persisted current target; a first
      // publish is "onionpress selected, no onion address persisted yet". Once
      // a name is registered, later publishes fall through to the ordinary
      // plugin deploy — a re-push to the same address, no wizard.
      id: "onionpress-first-publish",
      check: async () => {
        const config = await deps.deployConfig();
        const first = config?.deploy_method === "onionpress" && !config.site_url;
        return first ? () => deps.openOnionPressWizard() : null;
      },
    },
    {
      id: "no-deploy-config",
      check: async () => {
        const config = await deps.deployConfig();
        const configured = config && (config.site_id || config.deploy_method);
        if (!configured) return () => deps.openFirstPublishModal();
        // Choosing your own server is saved as the sheet opens, so a sheet
        // closed before a server was given opens again rather than failing.
        if (config.deploy_method === "server" && !(await deps.serverSet())) return () => deps.openFirstPublishModal({ server: true });
        return null;
      },
    },
    {
      // A page the site has served is a promise to every link stored
      // elsewhere. Asked once the target is known (before
      // that, a first-publish wizard is the right screen) and before the
      // credential checks. The engine refuses the same publish
      // (`deploy::refuse_publish`); this turns the refusal into a choice.
      // A redirect is written from the modal and answers once it has built;
      // when nothing is left pending the modal closes and re-fires the click.
      // Accepting records the rows shown and re-fires the click, which asks
      // the engine again: anything a rebuild added meanwhile opens the modal
      // again with only what is still pending.
      id: "removed-addresses",
      site: true,
      check: async () => {
        const pending = await deps.pendingRemovals();
        if (!pending.removals.length) return null;
        const host = hostOf((await deps.deployConfig())?.site_url);
        return () =>
          new RemovedAddressModal({
            pending,
            host,
            onRedirect: deps.addRedirect,
            onCleared: deps.retry,
            onAccept: async (paths) => {
              const ignored = await deps.acceptRemovedAddresses(paths);
              if (ignored) deps.retry();
              return ignored !== null;
            },
          }).open();
      },
    },
    {
      // A look an update took away, or a new folder that never had it: the
      // folder cannot say which, so it asks until the home page answers.
      id: "unlinked-folders",
      site: true,
      check: async () => {
        const folders = await deps.unlinkedFolders();
        if (!folders.length) return null;
        return () =>
          new UnlinkedFoldersModal({
            folders,
            onAnswer: deps.answerUnlinkedFolder,
            onPublish: () => deps.retry(true),
          }).open();
      },
    },
    {
      // Who can open the files of a members page. Each file is shown once, and
      // again only when that changes.
      id: "members-files",
      site: true,
      check: async () => {
        const { untold, tell } = await deps.membersFiles();
        if (!untold.length) return null;
        return () => new MembersFilesModal({ files: untold, onPublish: () => { tell(); deps.retry(); } }).open();
      },
    },
    {
      // The declared half of the setup gate, and it is free: the manifest and
      // the credential store answer it with no plugin code running.
      id: "declared-credentials",
      site: true,
      check: async () => {
        const setup = await deps.setupNeeds();
        // Only the ones moss does not hold: a stored credential may still be
        // the wrong one, but that is the probe's discovery, not this gate's.
        const missing = setup?.credentials.filter((c) => !c.stored) ?? [];
        if (!setup || missing.length === 0) return null;
        // In-session only: a persisted intent would fire against a folder the
        // user has moved on from.
        const store = (key: string, value: string) =>
          deps.storeSecret(setup.plugin, key, value);
        return () =>
          new CredentialModal(
            { plugin_name: setup.plugin_name, credentials: missing },
            store,
            (saved) => {
              if (saved) deps.retry();
            }
          ).open();
      },
    },
    {
      // The other half is not free — it dispatches the plugin's own
      // `check_setup`, so it runs only when the manifest said there is
      // something a declaration cannot answer. Unlike every gate above, a
      // FAILURE here holds the publish: the plugin is the only thing that can
      // see whether it can publish, and a broken probe means a publish that
      // would fail later with a worse message.
      id: "plugin-probe",
      site: true,
      check: async () => {
        const setup = await deps.setupNeeds();
        if (!setup?.wants_check) return null;
        const modal = await probeModalIfNotReady(
          setup.plugin_name,
          (action, values) => deps.runSetupCheck(action, values),
          (ready) => {
            if (ready) deps.retry();
          },
          // The plugin's escape hatch for "your token is the problem". It
          // returns a `moss:credentials` action; moss draws the field, as
          // always — the plugin never gets one.
          () => collectCredentials(setup, deps),
          () => deps.startStack()
        );
        return modal ? () => modal.open() : null;
      },
    },
  ];
}

/**
 * Open moss's credential modal over the probe modal. Resolves `null` when the
 * user saved, or the reason the probe modal should stay put.
 *
 * Every declared credential is offered, not just the missing ones: the probe
 * reached here because a token moss already holds was rejected, and a modal
 * that skipped it would ask for nothing.
 *
 * A contribution that declares none is refused rather than shown an empty
 * modal. Saving nothing reports success, so the probe would re-run, return the
 * same need, and offer the same empty modal — the forever-loop this action
 * exists to break, now claiming the user had fixed it.
 */
function collectCredentials(
  setup: PublishSetupLike,
  deps: GateDeps
): Promise<string | null> {
  if (setup.credentials.length === 0) {
    return Promise.resolve(t("setup_probe.no_credentials", { plugin: setup.plugin_name }));
  }
  return new Promise((resolve) => {
    const modal = new CredentialModal(
      { plugin_name: setup.plugin_name, credentials: setup.credentials },
      (key, value) => deps.storeSecret(setup.plugin, key, value),
      (saved) => resolve(saved ? null : "")
    );
    modal.open();
    // The screen refused it — moss's own credential modal is already up — so
    // nothing would ever resolve this and the probe modal would stay busy.
    if (!modal.isOpen()) resolve("");
  });
}

/** Advisory rows the stale-source gate pushed on its last evaluation. */
let lastStaleSourceKeys: string[] = [];

/**
 * Surface the selected build's unresolved inputs and report whether publishing
 * must stop.
 *
 * One notice row per SOURCE: `list_stale_sources` already names the page,
 * `config.toml`, or the stylesheet this build could not read completely,
 * so — unlike missing media — there is no per-page fan-out to do first. The
 * rows land in the same advisory zone `refuseIfMediaMissing`'s do, for the
 * same reason: `Blocking` is what makes the panel surface itself with no
 * modal of its own.
 *
 * Every evaluation first clears the rows the LAST evaluation pushed (same
 * discipline as `refuseIfMediaMissing`) — see that function's
 * comment for why, including the dismissal-acknowledgement side effect.
 *
 * The Rust side refuses the same publish independently from the exact sealed
 * manifest's input evidence, which is
 * what makes the guarantee true for the CLI and for plugin deploys. This
 * exists for the part a refusal alone can't do: turn the verdict into rows
 * you can click.
 */
function refuseIfContentStale(stale: string[] | null): boolean {
  for (const key of lastStaleSourceKeys) {
    eventBus.emit<ClearNoticeEvent>(Events.CLEAR_NOTICE, { task: key });
  }
  lastStaleSourceKeys = [];

  if (stale === null) {
    const key = "deploy:stale-sources-query";
    eventBus.emit<PushNoticeEvent>(Events.PUSH_NOTICE, {
      task: key,
      item: null,
      reason: t('deploy_toast.readiness_unknown'),
      severity: "Blocking",
      scope: "File",
    });
    lastStaleSourceKeys = [key];
    return true;
  }
  if (stale.length === 0) return false;

  const keys: string[] = [];
  for (const source of stale) {
    // Keyed by source so a re-click replaces the row instead of stacking a
    // second copy of the same problem.
    const key = `deploy:stale-source:${source}`;
    keys.push(key);
    eventBus.emit<PushNoticeEvent>(Events.PUSH_NOTICE, {
      task: key,
      item: source,
      reason: t('deploy_toast.stale_source_row'),
      severity: "Blocking",
      scope: "File",
    });
  }

  keys.push("deploy:stale-sources");
  eventBus.emit<PushNoticeEvent>(Events.PUSH_NOTICE, {
    task: "deploy:stale-sources",
    item: null,
    reason: stale.length === 1
      ? t('deploy_toast.stale_source_one')
      : t('deploy_toast.stale_source_many', { n: String(stale.length) }),
    severity: "Blocking",
    scope: "File",
  });

  lastStaleSourceKeys = keys;
  return true;
}

/**
 * Ask every gate in order and stop at the first that holds the publish.
 *
 * `channelsOnly` is a publish that uploads no website: the gates about the
 * website's pages are not asked, since nothing of the site goes out.
 *
 * The caller paints the loading state before this runs and restores it when
 * something comes back stopped, so the gate's own surface opens on top of a
 * button that is no longer pretending to publish.
 */
export async function runPrePublishGates(deps: GateDeps, channelsOnly = false): Promise<PrePublishOutcome> {
  const shared = shareReads(deps);
  for (const gate of prePublishGates(shared)) {
    if (channelsOnly && gate.site) continue;
    // A gate whose IPC REJECTS could not ask its question, so it holds the
    // publish with nothing to open: the caller hands the button back and the
    // click is repeatable. Letting the rejection escape instead left
    // `isDeploying` true and the button spinning with no way out.
    const open = await gate.check().catch((err) => {
      console.error(`[deploy] the ${gate.id} gate failed:`, err);
      return spokenAlready;
    });
    if (open) return { stoppedBy: { gate: gate.id, open }, config: await shared.configAsRead() };
  }
  return { stoppedBy: null, config: await shared.configAsRead() };
}

/**
 * One click's shared reads.
 *
 * Two gates ask for the config and two for the setup needs; each costs an IPC
 * round trip, and asking twice could also answer differently mid-click. The
 * in-flight promise IS the answer — nothing copies it out — so `configAsRead`
 * can report "no gate asked" (`null`) without a second field to keep in step.
 */
function shareReads(deps: GateDeps): GateDeps & { configAsRead(): Promise<DeployConfigLike | null> } {
  let config: Promise<DeployConfigLike | null> | null = null;
  let setup: Promise<PublishSetupLike | null> | null = null;
  return {
    ...deps,
    deployConfig: () => (config ??= deps.deployConfig()),
    setupNeeds: () => (setup ??= deps.setupNeeds()),
    // A read that failed already held the publish at the gate that asked.
    configAsRead: async () => config?.catch(() => null) ?? null,
  };
}
