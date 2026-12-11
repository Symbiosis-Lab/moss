/**
 * Folder trust: one question, "Trust “<folder>”?", asked the first time a
 * folder carrying plugins moss did not ship is opened. Trusting it runs every
 * plugin in it, now and later; not trusting it leaves them off.
 *
 * The one owner of the open folder's answer. Four surfaces read it: the
 * question at open, the "Plugins off" chip that asks it again, the publish
 * button, which waits while a deploy plugin is off, and Settings → Plugins,
 * which can take the answer back. Every answer goes through `setTrust`, so the
 * record, the rebuild and the repaint are one path.
 *
 */

import { getFolderTrust, setFolderTrust, type FolderTrust } from "../../platform/plugin-trust";
import { andList, onLocaleChange, t } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { mossConfirm } from "@symbiosis-lab/moss-ui/ui/shared/ui/moss-alert";
import { showToast } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager";

let getFolder: () => string | null = () => null;
let state: FolderTrust = { answer: null, plugins: [] };
let asking = false;
/** Bumped when a folder closes, so an answer about it is not recorded. */
let generation = 0;
const listeners = new Set<() => void>();

/** Wire the chip and remember how to find the open folder. Called once. */
export function initFolderTrust(getFolderPath: () => string | null): void {
  getFolder = getFolderPath;
  document.getElementById("moss-plugins-chip")?.addEventListener("click", () => void askTrust());
  onLocaleChange(renderChip);
  renderChip();
}

/** Called whenever the answer or the plugins change. Returns the unsubscribe. */
export function onTrustChange(cb: () => void): () => void {
  listeners.add(cb);
  return () => listeners.delete(cb);
}

function setState(next: FolderTrust): void {
  state = next;
  renderChip();
  for (const cb of [...listeners]) cb();
}

/** A folder closed or another opened: forget the old one's answer. */
export function resetFolderTrust(): void {
  generation++;
  // The question still up asks about the folder that closed; its Trust would
  // record the next one, since the backend records the folder open then.
  if (asking) document.querySelector<HTMLButtonElement>('.moss-modal--confirm.visible [data-action="cancel"]')?.click();
  asking = false;
  setState({ answer: null, plugins: [] });
}

export function folderName(folder: string): string {
  return folder.split(/[\\/]/).filter(Boolean).pop() ?? folder;
}

/** Nothing to trust, and never asked. */
function nothingToTrust(): boolean {
  return state.answer === null && state.plugins.length === 0;
}

function publishWaits(): boolean {
  return state.plugins.some((p) => p.waiting && p.deploys);
}

function waiting(): string[] {
  return state.plugins.filter((p) => p.waiting).map((p) => p.display_name);
}

function renderChip(): void {
  const chip = document.getElementById("moss-plugins-chip");
  if (!chip) return;
  chip.hidden = waiting().length === 0 || asking;
  chip.textContent = t("trust.chip");
  chip.setAttribute("data-tooltip", t("trust.off"));
}

/** Record the answer, then re-read the folder so every surface repaints. */
export async function setTrust(trusted: boolean): Promise<boolean> {
  const folder = getFolder();
  const r = await setFolderTrust(trusted).catch(() => null);
  if (r?.status !== "ok") {
    showToast({ what: t("trust.failed", { folder: folderName(folder ?? "") }), severity: "Blocking" });
    return false;
  }
  const read = await getFolderTrust().catch(() => null);
  setState(read?.status === "ok" ? read.data : { ...state, answer: trusted });
  return true;
}

/** The preview's Trust notice was pressed: ask only while this folder has plugins waiting, naming them from state, never from the page. */
export function askTrustFromPreview(): void {
  if (waiting().length > 0) void askTrust();
}

/**
 * Re-read the open folder after its plugins changed: an install may have
 * recorded the answer, and a plugin may have arrived from outside the app.
 * Resolves to whether anything changed; a change repaints every surface.
 */
export async function refreshTrust(): Promise<boolean> {
  const asked = generation;
  const read = await getFolderTrust().catch(() => null);
  if (asked !== generation || read?.status !== "ok") return false;
  if (JSON.stringify(read.data) === JSON.stringify(state)) return false;
  setState(read.data);
  return true;
}

/**
 * Ask "Trust “<folder>”?". `extra` names a plugin about to be installed, which
 * is not in the folder yet. Declining records "not trusted", so the folder is
 * not asked again by itself; the chip asks again. Resolves to whether the
 * folder is trusted afterwards.
 */
export async function askTrust(extra: string[] = []): Promise<boolean> {
  const folder = getFolder();
  if (!folder || asking) return false;
  // mossConfirm answers no while another confirm holds the screen. That is
  // not the person's answer: leave the folder unasked, and the chip asks it.
  if (document.querySelector(".moss-modal--confirm.visible")) return false;
  const names = [...new Set([...state.plugins.map((p) => p.display_name), ...extra])];
  asking = true;
  renderChip();
  const asked = generation;
  const yes = await mossConfirm(t("trust.title", { folder: folderName(folder) }), {
    body: t("trust.body", { names: andList(names) }),
    confirmLabel: t("trust.trust"),
    cancelLabel: t("trust.open_without"),
  });
  if (asked !== generation) return false;
  asking = false;
  renderChip();
  if (yes) return setTrust(true);
  if (state.answer !== false) await setTrust(false);
  return false;
}

/** The open report's answer. Asks only a folder never asked whose plugins wait. */
export function askAtOpen(trust: FolderTrust): void {
  setState(trust);
  if (trust.answer === null && waiting().length > 0) void askTrust();
}

/**
 * Before installing a plugin moss did not ship: a trusted folder asks nothing,
 * and a folder never asked that carries no other plugin takes the install as
 * its answer (the backend records it). Otherwise ask; a no cancels the install.
 */
export async function trustBeforeInstall(name: string): Promise<boolean> {
  await refreshTrust();
  if (state.answer === true || nothingToTrust()) return true;
  return askTrust([name]);
}

/** The publish button waits while a deploy plugin is off. */
export function applyPublishWait(button: HTMLButtonElement, inFlight: boolean): boolean {
  const waits = !inFlight && publishWaits();
  button.classList.toggle("disabled", waits);
  if (!waits) {
    button.removeAttribute("aria-disabled");
    return false;
  }
  button.disabled = false;
  button.setAttribute("aria-disabled", "true");
  button.setAttribute("data-tooltip", t("trust.publish_waits"));
  return true;
}

/** A click on the waiting publish button asks the question instead. */
export function publishWaitClick(): boolean {
  if (!publishWaits()) return false;
  void askTrust();
  return true;
}

/**
 * Settings → Plugins' first line: "Trusted · Stop trusting" or "Not trusted ·
 * Trust". `null` for a folder with nothing to trust and no answer.
 */
export function trustRow(): HTMLElement | null {
  if (nothingToTrust()) return null;
  const trusted = state.answer === true;
  const row = document.createElement("p");
  row.className = "moss-folder-trust-row";
  const label = document.createElement("span");
  label.textContent = t(trusted ? "trust.trusted" : "trust.not_trusted");
  const action = document.createElement("button");
  action.type = "button";
  action.className = "moss-link";
  action.textContent = t(trusted ? "trust.stop_trusting" : "trust.trust");
  action.addEventListener("click", () => void (trusted ? setTrust(false) : askTrust()));
  row.append(label, " · ", action);
  return row;
}
