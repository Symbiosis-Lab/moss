/**
 * Deploy-target "Host" row for the deployment tab.
 *
 * Always rendered as a dropdown — even with one target — so the control
 * never shape-shifts when a second target appears. "Add a host…" ends the
 * menu when the catalog has a host to add. The menu is the shared ctx-menu (roving focus,
 * arrow keys, Home/End, Enter/Space, Escape, focus back to the trigger); the
 * trigger is a .moss-pill-combo glass pill — the choose-one twin of the Domain
 * row's .moss-pill-input.
 */

import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { runGuarded } from '@symbiosis-lab/moss-ui/ui/shared/ui/guarded-async';
import { openCtxMenu, type CtxMenuEntry, type CtxMenuHandle } from '@symbiosis-lab/moss-ui/ui/shared/ui/ctx-menu';

export interface HostTarget {
  id: string;
  label: string;
}

/**
 * Fired on `document` once a new deploy target has been PERSISTED — never on
 * the optimistic paint, for the same reason the trigger reverts on failure: a
 * host the backend rejected is not the host anything should name.
 *
 * A DOM event rather than the app event bus because the two ends live in
 * different halves of the app (Settings and the publish button) and this
 * module stays deliberately off the bindings/tauri importer allowlist.
 */
export const DEPLOY_TARGET_CHANGED = 'moss:deploy-target-changed';

/**
 * Structural shape of `commands.getDeployTargets()`'s `Result<DeployTargets,
 * string>` — declared locally so this module stays off the bindings/tauri
 * importer allowlist. The generated result assigns to it structurally.
 */
export type DeployTargetsResultLike =
  | { status: 'ok'; data: { targets: Array<{ id: string; name: string }>; current: string } }
  | { status: 'error'; error: string };

/**
 * Map the real `get_deploy_targets` result onto the Host row's shape
 * ({id,name}→{id,label}, current→currentId). Anything other than a well-formed
 * `ok` result — an error, or a missing/malformed payload — falls back to a
 * moss-only row so the control ALWAYS renders (and "Add a host…" stays
 * reachable) rather than throwing out of the dropdown's async getTargets.
 */
export function mapDeployTargets(
  res: DeployTargetsResultLike | null | undefined,
): { targets: HostTarget[]; currentId: string } {
  if (res && res.status === 'ok' && res.data && Array.isArray(res.data.targets)) {
    return {
      targets: res.data.targets.map((tgt) => ({
        id: tgt.id,
        label: tgt.id === 'server' ? t('deployment.host.server') : tgt.name,
      })),
      currentId: res.data.current ?? 'moss',
    };
  }
  return { targets: [{ id: 'moss', label: t('deployment.host.moss') }], currentId: 'moss' };
}

/** Structural Result slice of `commands.setDeployTarget` — declared locally
 * for the same reason as DeployTargetsResultLike. */
export type SetDeployTargetResultLike =
  | { status: 'ok'; data?: unknown }
  | { status: 'error'; error: string };

export interface HostRowProps {
  /** Fetch the selectable targets and which one is current. */
  getTargets(): Promise<{ targets: HostTarget[]; currentId: string }>;
  /** Last-known answer to `getTargets`, painted before any fetch. Without it
   * the trigger's first frame reads the literal 'moss' at a site whose real
   * host the caller already resolved. */
  initial?: { targets: HostTarget[]; currentId: string };
  /**
   * A target was chosen. The caller owns persistence and returns the write's
   * Result so the row can undo its optimistic paint: on an error-shaped
   * Result OR a rejection the trigger falls back to the previous target
   * instead of claiming a host that never saved.
   */
  onSelect(id: string): Promise<SetDeployTargetResultLike | undefined>;
  /** "Add a host…" — the caller navigates to the deploy-filtered catalog. */
  onAddHost(): void;
  /** Read as the menu opens: false leaves "Add a host…" out, so it never
   * opens a catalog with no host in it. Absent means offer it. */
  canAddHost?(): boolean;
}

export interface HostRow {
  el: HTMLElement;
  /** Re-fetch targets and re-render the trigger. */
  refresh(): Promise<void>;
  destroy(): void;
}

const CHEVRON_SVG =
  '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg>';

export function createHostRow(props: HostRowProps): HostRow {
  let targets: HostTarget[] = props.initial?.targets ?? [];
  let currentId = props.initial?.currentId ?? 'moss';
  /** The last id the backend CONFIRMED (refresh, or a persist's ok). Reverts
   * land here, never on the previous ON-SCREEN value — with two overlapping
   * failed persists (A→B→C, both fail) the previous on-screen value is B, a
   * host that never persisted either. */
  let persistedId = props.initial?.currentId ?? 'moss';
  let menu: CtxMenuHandle | null = null;
  let destroyed = false;

  const wrap = document.createElement('div');
  wrap.className = 'moss-host-menu-wrap';

  const trigger = document.createElement('button');
  trigger.type = 'button';
  trigger.className = 'moss-pill-combo moss-host-trigger';
  trigger.setAttribute('data-action', 'host-trigger');
  trigger.setAttribute('aria-haspopup', 'menu');
  trigger.setAttribute('aria-expanded', 'false');
  wrap.appendChild(trigger);

  function currentLabel(): string {
    return targets.find((h) => h.id === currentId)?.label ?? currentId;
  }

  /** Undo an optimistic selection whose persist failed. */
  function revertTo(prev: string): void {
    currentId = prev;
    renderTrigger();
  }

  function renderTrigger(): void {
    trigger.innerHTML = '';
    const label = document.createElement('span');
    label.textContent = currentLabel();
    trigger.appendChild(label);
    const chev = document.createElement('span');
    chev.className = 'moss-pill-combo-caret';
    chev.innerHTML = CHEVRON_SVG;
    trigger.appendChild(chev);
  }

  /** Pick a target: optimistic paint, then persist; a failed persist snaps back. */
  function select(target: HostTarget): void {
    if (target.id === currentId) return;
    // Optimistic paint, guarded: the persist has TWO failure shapes (an
    // error-shaped Result, or a rejection from the bindings wrapper) and
    // either one must snap the trigger back — a trigger that keeps
    // claiming an unpersisted host is a permanent lie. runGuarded alone
    // never sees a Result error, so `.status` is checked explicitly.
    //
    // Failure handling has two rules, both needed once selects can
    // overlap: a revert fires only while THIS selection still owns the
    // trigger (a stale failure must not clobber a newer click), and it
    // lands on `persistedId` — the last id the backend confirmed — never
    // on the previous on-screen value, which with overlapping failures
    // (A→B→C, both fail) is itself an unpersisted optimistic paint.
    currentId = target.id;
    renderTrigger();
    const failed = (): void => {
      if (currentId === target.id) revertTo(persistedId);
    };
    void runGuarded({
      action: () => props.onSelect(target.id),
      onOk: (res) => {
        if (res?.status === 'error') failed();
        else {
          persistedId = target.id;
          document.dispatchEvent(new CustomEvent(DEPLOY_TARGET_CHANGED));
        }
      },
      onError: failed,
      stale: () => destroyed,
    });
  }

  function openMenu(keyboard: boolean): void {
    trigger.setAttribute('aria-expanded', 'true');
    menu = openCtxMenu({
      entries: [
        ...targets.map((target): CtxMenuEntry => ({
          id: `host:${target.id}`,
          label: target.label,
          current: target.id === currentId,
          action: () => select(target),
        })),
        ...(props.canAddHost?.() === false
          ? []
          : [
              { kind: 'separator' } as const,
              { id: 'add-host', label: t('deployment.host.add'), action: () => props.onAddHost() },
            ]),
      ],
      position: { kind: 'below', anchor: trigger },
      outsideAnchor: trigger,
      ariaLabel: t('deployment.label.host'),
      focusFirst: keyboard,
      logSurface: 'host-picker',
      onClose: () => {
        menu = null;
        trigger.setAttribute('aria-expanded', 'false');
      },
    });
    // Never narrower than the pill trigger it drops from.
    menu.el.style.minWidth = `${Math.max(220, trigger.offsetWidth)}px`;
  }

  // A click with no pointer behind it (detail 0) is the keyboard's Enter or
  // Space on the focused trigger: land on the first row, as a menu button does.
  trigger.addEventListener('click', (e) => {
    if (menu) menu.close();
    else openMenu(e.detail === 0);
  });

  renderTrigger();

  return {
    el: wrap,
    async refresh() {
      // Same rule as every other async UI action here: the roster read may
      // reject (the bindings wrapper rethrows an `Error`-shaped backend error),
      // and the row may be destroyed mid-flight. Neither may throw out of a
      // caller that fires this as `void row.refresh()`, and neither may write
      // a label into a detached node — the trigger keeps its last-known target
      // and stays clickable.
      await runGuarded({
        action: () => props.getTargets(),
        onOk: (res) => {
          targets = res.targets;
          currentId = res.currentId;
          persistedId = res.currentId; // the roster read IS backend truth
          renderTrigger();
        },
        onError: (message) => console.error('[host-row] deploy targets read failed:', message),
        stale: () => destroyed,
      });
    },
    destroy() {
      destroyed = true;
      menu?.close();
      wrap.remove();
    },
  };
}

/**
 * The full "Host" field row (label + body + dropdown) for the
 * deployment tab's info grid.
 *
 * `captionSlot` is a dedicated block container BELOW the pill trigger where
 * the section renders the account line. It must be block-level: the menu wrap is inline-flex,
 * so inline captions appended next to it would flow onto the pill's line.
 * `row.refresh()` only rewrites the trigger, never this slot.
 */
export function createHostField(props: HostRowProps): {
  el: HTMLElement;
  row: HostRow;
  captionSlot: HTMLElement;
} {
  const field = document.createElement('div');
  field.className = 'moss-field moss-field--inline';
  field.setAttribute('data-field', 'host');

  const label = document.createElement('span');
  label.className = 'moss-label';
  label.textContent = t('deployment.label.host');

  const body = document.createElement('div');
  body.className = 'moss-field-body';

  const row = createHostRow(props);
  body.appendChild(row.el);

  const captionSlot = document.createElement('div');
  captionSlot.className = 'moss-host-captions';
  captionSlot.setAttribute('data-slot', 'host-captions');
  body.appendChild(captionSlot);

  field.appendChild(label);
  field.appendChild(body);
  return { el: field, row, captionSlot };
}
