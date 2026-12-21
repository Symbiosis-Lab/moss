/**
 * The starter picker's left-panel controller. Runs in the editor
 * (action-panel) webview — the same place `folder-mode-handlers.ts` lives —
 * and owns everything the "Starter folder" card's click starts: fetching the list,
 * rendering cards, wiring hover/click/arrow-keys/Escape through
 * the shared `stepStarterPicker` reducer, and relaying what the frame should
 * show to the main webview (`preview/starters/starter-frame-bridge.ts`) with
 * `emitTo`. Webviews are isolated, so the relay is the only way across.
 *
 * What each starter is doing (poster, downloading, ready, failed, needs a
 * newer moss) is not decided here: Rust owns it and this picker mirrors its
 * rows in a `StarterStore` for the length of one open, painting the card's
 * status area in place from them. Intent goes the other way, as
 * `starterWant` — on open for the starter on screen, on the hover dwell, on
 * click, on keyboard focus moves — and nothing here fetches or builds.
 *
 * Cards are laid out like moss's own summary cards in list layout
 * (`.moss-cards[data-layout="list"]`, see `folder-mode.css`'s doc on that
 * section) — a fixed cover, title, one purpose line, one fill line, a status
 * area, and a quiet demo link. Every gesture is ONE delegated listener on the root
 * (a row carries no listeners, as in the
 * file tree), resolved at fire time by `closest()`.
 * `paintPreviewed`/`paintSelected` therefore mutate the affected cards'
 * class/attributes in place rather than replacing any card's markup
 * wholesale — nothing about a card's layout ever changes after mount, only
 * its border colour, so there is nothing else to re-render.
 *
 * The desktop fills the host's `starterPicker` with it (`platform/desktop-host.ts`).
 * It imports `StarterRow`/the reducer from
 * `shared/starters/` rather than `preview/starters/` because
 * `interim-editor-no-shell-reach-in` forbids the editor tree reaching into
 * `preview/`.
 */

// popup-dismiss: inline card list in the onboarding page, not a floating surface.
import { t } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { emitTo } from "../../platform/listen";
import { warn } from "@symbiosis-lab/moss-ui/ui/log";
import { openExternal } from "@symbiosis-lab/moss-ui/ui/utils/open-external";
import type { StarterSignals } from "../../shared/starters/starter-signals";
import { onFolderModeUnmount } from "@symbiosis-lab/moss-ui/ui/editor/folder-mode/folder-mode";
import type { StarterPickerOpen } from "@symbiosis-lab/moss-ui/ui/host";
import { stepStarterPicker, type StarterPickerState } from "../../shared/starters/starter-picker-state";
import { posterSrc, type StarterRow } from "../../shared/starters/starter-row";
import {
  connectStarterStore,
  createStarterStore,
  progressOf,
  type StarterFailure,
  type StarterProgress,
  type StarterState,
  type StarterStore,
} from "../../shared/starters/starter-store";
import { isDarkTheme } from "@symbiosis-lab/moss-ui/ui/shared/theme";
import { showToast } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager";
import { starterCommands as commands, type StarterApplyError } from "../../platform/site-creation";
import { onMossEvent } from "@symbiosis-lab/moss-ui/ui/utils/moss-events";

const ATTR = "data-starter";

/** Hover intent dwell (mouse only): a mouseover only switches the previewed
 *  starter after the pointer rests on a card this long — the 600ms crossfade
 *  means sweeping the pointer across cards would otherwise start a fade for
 *  every card passed over. Keyboard (ArrowUp/ArrowDown) and click stay immediate. Exported so
 *  tests advance fake timers by this exact value rather than a hardcoded
 *  duplicate. */
export const HOVER_DWELL_MS = 120;

function sendStarterSignal<K extends keyof StarterSignals>(
  name: K,
  ...payload: StarterSignals[K] extends undefined ? [] : [StarterSignals[K]]
): void {
  void emitTo("main", name, payload[0]);
}

/** What the frame in the main webview hears from this picker. */
const relay = {
  switchTo: (index: number) => sendStarterSignal("starter-switch-to", { index }),
  cleared: () => sendStarterSignal("starter-preview-cleared"),
};


/** Lifecycle of the picker's listeners — one AbortController per open,
 *  mirroring the URL card's `urlCardAbort` discipline in folder-mode-
 *  handlers.ts: torn down on Back, Escape-to-cards, or folder-mode unmount,
 *  so a stale keydown handler can never survive past the list it was wired
 *  for. Also the one place `starter_preview_stop` is called — leaving a
 *  server running past the picker would otherwise leak past a folder switch. */
let pickerAbort: AbortController | null = null;
let pickerUnmountDisposer: (() => void) | null = null;

function teardown(stopPreview: boolean): void {
  if (pickerAbort) {
    pickerAbort.abort();
    pickerAbort = null;
  }
  if (pickerUnmountDisposer) {
    pickerUnmountDisposer();
    pickerUnmountDisposer = null;
  }
  if (stopPreview) void commands.starterPreviewStop().finally(relay.cleared);
}

export async function openStarterPicker(deps: StarterPickerOpen): Promise<void> {
  const starters: StarterRow[] = await commands.starterList();
  const cardsRoot = deps.host.querySelector<HTMLElement>(".moss-folder-mode__cards");
  if (!cardsRoot) return;
  // No index yet (first run, offline): nothing to choose from, and nothing bundled to offer instead.
  if (starters.length === 0) {
    showEmpty(cardsRoot, deps);
    return;
  }
  // Listen first, then seed: this picker's store lives exactly as long as it is open.
  const store = createStarterStore();
  const unlisten = await connectStarterStore(store, {
    starterStates: commands.starterStates,
    onState: (handler) => onMossEvent("StarterState", (msg) => handler(msg.payload)),
  });
  cardsRoot.dataset.pickerOpen = "true";
  cardsRoot.innerHTML = renderList(starters, deps.folderName, isDarkTheme());
  wireList(cardsRoot, starters, deps, store, unlisten);
}

/** Stops any preview the picker started, then goes back. */
function leavePicker(deps: StarterPickerOpen): void {
  teardown(true);
  deps.back();
}

/** The picker with no starters: one plain line and the way back. Opening it again asks Rust again, which fetches the index once there is a connection. */
function showEmpty(root: HTMLElement, deps: StarterPickerOpen): void {
  teardown(false);
  const abort = new AbortController();
  pickerAbort = abort;
  root.dataset.pickerOpen = "true";
  root.innerHTML = `
    <div class="moss-folder-mode__cards-divider">${escapeText(t("onboard.starter.heading"))}</div>
    <p class="moss-starter-named" ${ATTR}-empty>${escapeText(t("onboard.starter.empty"))}</p>
    <div class="moss-folder-mode__starter-actions">
      <button type="button" class="moss-link moss-link--subtle" ${ATTR}-back>${escapeText(t("onboard.flow.back_to_options"))}</button>
    </div>
  `;
  const back = root.querySelector<HTMLElement>(`[${ATTR}-back]`);
  back?.addEventListener("click", () => leavePicker(deps), { signal: abort.signal });
  root.addEventListener("keydown", (ev) => ev.key === "Escape" && leavePicker(deps), { signal: abort.signal });
  back?.focus();
}

function coverMarkup(row: StarterRow, dark: boolean): string {
  const src = posterSrc(row, dark);
  return src ? `<img src="${escapeAttr(src)}" alt="" draggable="false" />` : "";
}

/** A quiet link to a full site made with this starter, when its manifest names one. */
function demoLink(row: StarterRow, index: number): string {
  if (!row.available || !row.demo_url) return "";
  return `<button type="button" class="moss-link moss-link--subtle moss-starter-card__demo" ${ATTR}-demo="${index}">${escapeText(t("onboard.starter.see_demo"))}</button>`;
}

function cardMarkup(row: StarterRow, index: number, dark: boolean): string {
  const desc = row.line ? `<p class="moss-starter-card__desc">${escapeText(row.line)}</p>` : "";
  // The fill line and the demo link are one unit: both are about the demo, so the link sits right after the line.
  const link = demoLink(row, index);
  const meta = row.credit || link ? `<p class="moss-starter-card__meta">${escapeText(row.credit)}${row.credit && link ? " " : ""}${link}</p>` : "";
  return `
    <div
      class="moss-starter-card"
      ${ATTR}-card="${index}"
      role="option"
      aria-selected="false"
      tabindex="${index === 0 ? "0" : "-1"}"
      ${row.available ? "" : "data-unavailable"}>
      <div class="moss-starter-card__cover">${coverMarkup(row, dark)}</div>
      <div class="moss-starter-card__body">
        <p class="moss-starter-card__title">${escapeText(row.name)}</p>
        ${desc}
        ${meta}
        <div class="moss-starter-card__status" ${ATTR}-status="${index}" aria-live="polite"></div>
      </div>
    </div>
  `;
}

/** A progress bar for one download, labelled `label`. Empty: `paintProgress` gives it its values, and moves the same
 *  bar on each later row. */
function progressMarkup(label: string): string {
  return `<div class="moss-starter-card__progress" role="progressbar" aria-label="${escapeAttr(label)}" aria-valuemin="0" aria-valuemax="100"><span></span></div>`;
}

/** Moves the status area's bar to `progress` in place, so its width transition runs, and adds the "Preparing" line
 *  once the bytes are all in and the archive unpacks: the one change the live region announces. */
function paintProgress(status: HTMLElement, progress: StarterProgress): void {
  const bar = status.querySelector<HTMLElement>('[role="progressbar"]');
  if (!bar) return;
  const { percent, preparing } = progressOf(progress);
  // No aria-valuenow while the length is unknown or the archive unpacks: an indeterminate bar.
  if (progress.total > 0 && !preparing) bar.setAttribute("aria-valuenow", String(percent));
  else bar.removeAttribute("aria-valuenow");
  if (preparing) bar.setAttribute("aria-valuetext", t("onboard.starter.preparing"));
  else bar.removeAttribute("aria-valuetext");
  bar.querySelector("span")!.style.width = `${percent}%`;
  if (preparing && !status.querySelector(".moss-starter-card__status-text")) {
    bar.insertAdjacentHTML("afterend", `<p class="moss-starter-card__status-text">${escapeText(t("onboard.starter.preparing"))}</p>`);
  }
}

/** Which markup the status area holds. Rows that keep the key (a download's progress) leave it in place. */
function statusKey(state: StarterState, applying: StarterProgress | null): string {
  if (applying) return "applying";
  if (state.kind === "failed") return `failed:${state.reason}`;
  if (state.kind === "unavailable") return `unavailable:${state.needs}`;
  return state.kind;
}

/** The card's status area for what its starter is doing — the contract's card column:
 *  the copy's progress while "Use this
 *  starter" runs, whatever the preview is doing; otherwise nothing while a poster or ready,
 *  a progress bar while downloading, a failure with Retry, or the version a starter needs.
 *  A failure names its starter to a screen reader, which hears it without the card around it. */
function statusMarkup(state: StarterState, applying: StarterProgress | null, index: number, name: string): string {
  if (applying) return progressMarkup(t("onboard.starter.copying"));
  switch (state.kind) {
    case "downloading":
      return progressMarkup(t("onboard.starter.downloading"));
    case "failed": {
      const message = t(state.reason === "connection" ? "onboard.starter.needs_connection" : "onboard.starter.failed");
      const whose = `<span class="moss-starter-card__unseen">${escapeText(t("onboard.starter.status_of", { name }))} </span>`;
      // No `retry_after` is the kill list's verdict: no amount of Retry fetches it.
      const retry = state.retry_after === null ? "" : `<button type="button" class="moss-link moss-link--subtle" ${ATTR}-retry="${index}">${escapeText(t("onboard.starter.retry"))}</button>`;
      return `<p class="moss-starter-card__status-text">${whose}${escapeText(message)}</p>${retry}`;
    }
    case "unavailable":
      return `<p class="moss-starter-card__status-text">${escapeText(t("onboard.starter.needs_moss", { version: state.needs }))}</p>`;
    default:
      return "";
  }
}

function renderList(starters: StarterRow[], folderName: string, dark: boolean): string {
  const cards = starters.map((row, i) => cardMarkup(row, i, dark)).join("");
  return `
    <div class="moss-folder-mode__cards-divider">${escapeText(t("onboard.starter.heading"))}</div>
    <div class="moss-starter-list" role="listbox" ${ATTR}-list tabindex="-1">${cards}</div>
    <p class="moss-starter-named">${escapeText(t("onboard.starter.will_be_named", { name: folderName }))}</p>
    <div class="moss-folder-mode__starter-actions">
      <button type="button" class="moss-link moss-link--subtle" ${ATTR}-back>${escapeText(t("onboard.flow.back_to_options"))}</button>
      <button type="button" class="moss-btn moss-btn-primary" disabled ${ATTR}-use>${escapeText(t("onboard.starter.use_button"))}</button>
    </div>
  `;
}

function wireList(root: HTMLElement, starters: StarterRow[], deps: StarterPickerOpen, store: StarterStore, unlisten: () => void): void {
  teardown(false);
  const abort = new AbortController();
  pickerAbort = abort;
  const { signal } = abort;
  signal.addEventListener("abort", unlisten);

  // Hover intent dwell state for this picker session — see HOVER_DWELL_MS's
  // doc. Local to this `wireList` call so a fresh picker session never
  // inherits a timer a previous one scheduled.
  let hoverDwellTimer: ReturnType<typeof setTimeout> | null = null;
  let hoverDwellIndex: number | null = null;
  const clearHoverDwell = () => {
    if (hoverDwellTimer !== null) {
      clearTimeout(hoverDwellTimer);
      hoverDwellTimer = null;
    }
    hoverDwellIndex = null;
  };

  pickerUnmountDisposer = onFolderModeUnmount(() => {
    clearHoverDwell();
    teardown(true);
  });

  const count = starters.length;
  let state: StarterPickerState = { previewed: 0, selected: null };

  const cardEl = (index: number) => root.querySelector<HTMLElement>(`[${ATTR}-card="${index}"]`);
  const listEl = root.querySelector<HTMLElement>(`[${ATTR}-list]`);
  const useBtn = root.querySelector<HTMLButtonElement>(`[${ATTR}-use]`);

  // What's actually painted right now — tracked separately from
  // `state.previewed` for the same reason the old row picker tracked it:
  // every call site below updates `state` via `stepStarterPicker` *before*
  // calling `paintPreviewed`, so reading `state.previewed` from inside it
  // for "the old card" would already see the new value.
  let renderedPreviewed = 0;

  /** Move the `--previewed` class and roving tabindex from the old card to
   *  `index`, in place — the ONLY markup mutation hover/arrow-keys ever
   *  make (nothing about a card's layout changes on hover, only
   *  the border colour). Focus follows so Up/Down keep working without a
   *  separate click. */
  const paintPreviewed = (index: number) => {
    const prev = cardEl(renderedPreviewed);
    if (prev && prev !== cardEl(index)) {
      prev.classList.remove("moss-starter-card--previewed");
      prev.tabIndex = -1;
    }
    const next = cardEl(index);
    if (next) {
      next.classList.add("moss-starter-card--previewed");
      next.tabIndex = 0;
      next.focus();
    }
    renderedPreviewed = index;
  };

  // "Use this starter folder" is applying: the card shows the copy's progress from the row's `applying`.
  let applying = false;

  /** "Use this starter folder" is enabled for a selected, available starter that this moss can use. While it applies it
   *  says so and refuses clicks with `aria-disabled` rather than `disabled`: WebKit drops focus from a focused
   *  button that turns disabled, and the person's focus is on it. */
  const refreshUse = () => {
    if (!useBtn) return;
    const row = state.selected === null ? undefined : starters[state.selected];
    useBtn.disabled = !applying && (!row?.available || store.stateOf(row.id).kind === "unavailable");
    for (const attr of ["aria-disabled", "aria-busy"]) {
      if (applying) useBtn.setAttribute(attr, "true");
      else useBtn.removeAttribute(attr);
    }
    useBtn.textContent = t(applying ? "onboard.starter.use_busy" : "onboard.starter.use_button");
  };

  /** Move the persistent `aria-selected` accent border to `index` and
   *  enable "Use this starter folder". Separate from `paintPreviewed`: a selection
   *  survives hovering elsewhere, a previewed index doesn't. */
  const paintSelected = (index: number) => {
    for (const el of root.querySelectorAll<HTMLElement>(`[${ATTR}-card][aria-selected="true"]`)) {
      el.setAttribute("aria-selected", "false");
    }
    cardEl(index)?.setAttribute("aria-selected", "true");
    refreshUse();
  };

  /** Repaint one card's status area from the store, in place: only that area's content changes, never the card's
   *  markup around it, and the markup itself only when what it shows changes kind (`statusKey`); a download's next
   *  row moves the bar already there. */
  const paintStatus = (index: number) => {
    const row = starters[index];
    const card = cardEl(index);
    if (!row || !card) return;
    const current = store.stateOf(row.id);
    const copying = store.applyingOf(row.id);
    const status = card.querySelector<HTMLElement>(`[${ATTR}-status]`);
    if (status) {
      const key = statusKey(current, copying);
      if (status.dataset.kind !== key) {
        status.dataset.kind = key;
        status.innerHTML = statusMarkup(current, copying, index, row.name);
      }
      const progress = copying ?? (current.kind === "downloading" ? current : null);
      if (progress) paintProgress(status, progress);
    }
    card.toggleAttribute("data-unavailable", !row.available || current.kind === "unavailable");
  };
  starters.forEach((_, i) => paintStatus(i));
  const unsubscribeStore = store.subscribe((changed) => {
    const index = starters.findIndex((row) => row.id === changed.id);
    if (index >= 0) paintStatus(index);
    refreshUse();
  });
  signal.addEventListener("abort", unsubscribeStore);

  /** Says this starter is wanted: Rust fetches it if it is not already there (one download at a time, newest intent first). */
  const want = (index: number) => {
    const row = starters[index];
    if (row?.available) void commands.starterWant(row.id);
  };

  const applyStarter = async () => {
    const row = state.selected === null ? undefined : starters[state.selected];
    if (applying || !row?.available) return;
    applying = true;
    refreshUse();
    try {
      const result = await commands.starterApply(deps.folderPath, row.id);
      if (result.status === "error") {
        applyFailed(row.id, result.error);
        return;
      }
      // Back or Escape closed the picker while it copied: the panel is no longer this picker's to open a file in.
      if (!signal.aborted) await deps.loadHome(result.data);
    } catch (err) {
      applyFailed(row.id, { kind: "other", detail: String(err) });
    } finally {
      applying = false;
      refreshUse();
    }
  };

  /** Switch the frame's active guest to `index` and say the starter is wanted. */
  const previewIndex = (index: number) => {
    relay.switchTo(index);
    want(index);
  };

  const backToCards = () => {
    clearHoverDwell();
    leavePicker(deps);
  };

  root.addEventListener(
    "click",
    (ev) => {
      // Click is immediate, no dwell (design) — it always wins over a hover
      // still waiting to switch.
      clearHoverDwell();
      const el = ev.target as HTMLElement;
      if (el.closest(`[${ATTR}-back]`)) {
        backToCards();
        return;
      }
      if (el.closest(`[${ATTR}-use]`)) {
        void applyStarter();
        return;
      }
      const retryBtn = el.closest<HTMLElement>(`[${ATTR}-retry]`);
      if (retryBtn) {
        const index = Number(retryBtn.getAttribute(`${ATTR}-retry`));
        const row = starters[index];
        if (row) void commands.starterRetry(row.id);
        // The button goes as the card's status moves on; focus stays with the card it was on.
        cardEl(index)?.focus();
        return;
      }
      const demoBtn = el.closest<HTMLElement>(`[${ATTR}-demo]`);
      if (demoBtn) {
        const url = starters[Number(demoBtn.getAttribute(`${ATTR}-demo`))]?.demo_url;
        if (url) void openExternal(url);
        return;
      }
      const card = el.closest<HTMLElement>(`[${ATTR}-card]`);
      if (card) {
        const index = Number(card.getAttribute(`${ATTR}-card`));
        state = stepStarterPicker(state, { type: "Select", index }, count);
        paintPreviewed(state.previewed);
        paintSelected(index);
        previewIndex(index);
      }
    },
    { signal },
  );

  // A mouseover doesn't switch the preview on its own — it (re)schedules a
  // dwell timer, and only the timer's own fire applies the Hover action.
  // `mouseover` re-fires while the pointer sits still over a card's own
  // descendant elements, so a repeat for the index already pending or
  // already previewed is a no-op rather than a timer restart.
  listEl?.addEventListener(
    "mouseover",
    (ev) => {
      const card = (ev.target as HTMLElement).closest<HTMLElement>(`[${ATTR}-card]`);
      if (!card) return;
      const index = Number(card.getAttribute(`${ATTR}-card`));
      if (index === state.previewed) {
        clearHoverDwell();
        return;
      }
      if (index === hoverDwellIndex) return;
      clearHoverDwell();
      hoverDwellIndex = index;
      hoverDwellTimer = setTimeout(() => {
        hoverDwellTimer = null;
        hoverDwellIndex = null;
        const next = stepStarterPicker(state, { type: "Hover", index }, count);
        if (next === state) return;
        state = next;
        paintPreviewed(state.previewed);
        previewIndex(state.previewed);
      }, HOVER_DWELL_MS);
    },
    { signal },
  );

  // `mouseleave` (unlike `mouseout`) doesn't fire when the pointer moves
  // between child cards, only when it actually leaves the list's own
  // bounds — exactly the "pointer leaves the card list" gesture the design
  // asks for, with no extra bookkeeping. Also cancels a pending hover dwell
  // (leaving the card before then cancels it) — otherwise a
  // stale timer could fire after the pointer is already gone and switch
  // back out from under this handler's own "Leave" result.
  listEl?.addEventListener(
    "mouseleave",
    () => {
      clearHoverDwell();
      const next = stepStarterPicker(state, { type: "Leave" }, count);
      if (next === state) return;
      state = next;
      paintPreviewed(state.previewed);
      previewIndex(state.previewed);
    },
    { signal },
  );

  listEl?.addEventListener(
    "keydown",
    (ev) => {
      // Keyboard is immediate, no dwell (design) — it always wins over a
      // hover still waiting to switch.
      clearHoverDwell();
      // Retry and the demo link are real <button>s; Enter on one
      // already fires a click (handled above) — without this guard, the Enter
      // branch below would ALSO select whatever card happens to be previewed,
      // a double action the button's own click never asked for. Arrow keys
      // still move through the list from Retry or the demo link.
      const target = ev.target as HTMLElement;
      const onCardButton = target.closest(`[${ATTR}-retry], [${ATTR}-demo]`) !== null;
      if (ev.key === "ArrowDown" || ev.key === "ArrowUp") {
        ev.preventDefault();
        const next = stepStarterPicker(state, { type: ev.key === "ArrowDown" ? "ArrowDown" : "ArrowUp" }, count);
        if (next === state) return;
        state = next;
        paintPreviewed(state.previewed);
        previewIndex(state.previewed);
      } else if (ev.key === "Enter") {
        if (onCardButton) return;
        ev.preventDefault();
        state = stepStarterPicker(state, { type: "Select", index: state.previewed }, count);
        paintPreviewed(state.previewed);
        paintSelected(state.previewed);
        previewIndex(state.previewed);
      } else if (ev.key === "Escape") {
        // Escape always goes back — there is no picker
        // state for the reducer to represent that transition into, so it
        // is handled directly rather than through `stepStarterPicker`.
        ev.preventDefault();
        backToCards();
      }
    },
    { signal },
  );

  // Card 0 previewed and focused on mount so Up/Down work at once (the
  // "Starter folder" card just clicked is gone, so focus would otherwise fall to
  // <body>) — and it is the starter on screen, so it is wanted at once, same
  // as any other hover.
  paintPreviewed(0);
  previewIndex(0);
}

/** "Use this starter folder" failed: the person reads words for what they can do about it; the error itself goes to the log. */
const APPLY_FAILED = {
  disk: "onboard.starter.apply_failed_disk",
  connection: "onboard.starter.apply_failed_connection",
  verify: "onboard.starter.apply_failed",
  other: "onboard.starter.apply_failed",
} as const satisfies Record<StarterFailure, string>;

function applyFailed(id: string, error: StarterApplyError): void {
  void warn(`starter ${id}: apply failed (${error.kind}): ${error.detail}`);
  showToast({ what: t(APPLY_FAILED[error.kind]), severity: "Blocking" });
}

function escapeText(s: string): string {
  return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

function escapeAttr(s: string): string {
  return s.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
}
