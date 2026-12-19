/**
 * The launcher as a drop target for a folder, a Markdown file, an export zip
 * or a site's address dragged from a browser.
 *
 * Tauri's drag event carries the paths on enter, so the overlay asks Rust what
 * the drop would do (`launcher_classify_drop`) while the item is still held,
 * and the drop acts on the same classifier (`launcher_open_drop`), so what the
 * overlay says is what happens. Drops count only on the home view: not over
 * App Settings and not while something is already opening.
 */
import type { DropVerdict } from "../platform/launcher-window";
import { t } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { importDropSource } from "./import-door";

/** The parts of Tauri's `DragDropEvent` this module reads. */
export type LauncherDropEvent =
  | { type: "enter"; paths: string[]; position: { x: number; y: number } }
  | { type: "over"; position: { x: number; y: number } }
  | { type: "drop"; paths: string[]; position: { x: number; y: number } }
  | { type: "leave" };

export interface DropDeps {
  classify(paths: string[]): Promise<DropVerdict>;
  open(paths: string[]): Promise<void>;
  /** Hand an export file or an address to the import door. */
  importSource(source: string): Promise<void>;
  /** The address a drag with no files carries (a link from a browser), if any:
   *  Tauri's drag event reports only file paths. */
  dragAddress(): Promise<string | null>;
  /** True while the home view is showing and nothing is opening. */
  isHome(): boolean;
  setStatus(message: string, kind?: "info" | "error"): void;
}

type Glyph = "folder" | "new" | "file" | "refused";

const GLYPHS: Record<Glyph, string> = {
  folder: '<path d="M3 7.5a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
  new: '<path d="M3 7.5a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><path d="M12 10.5v5M9.5 13h5"/>',
  file: '<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5M8.5 13h7M8.5 16.5h5"/>',
  refused: '<circle cx="12" cy="12" r="8.5"/><path d="M6 6l12 12"/>',
};

export interface VerdictText {
  title: string;
  detail: string;
  refused: boolean;
  glyph: Glyph;
}

export function verdictText(v: DropVerdict): VerdictText {
  switch (v.kind) {
    case "Site":
      return { title: t("launcher.drop.site", { name: v.name }), detail: t("launcher.drop.site_detail", { location: v.location }), refused: false, glyph: "folder" };
    case "InsideSite":
      return { title: t("launcher.drop.inside", { site: v.site }), detail: t("launcher.drop.inside_detail", { folder: v.folder }), refused: false, glyph: "folder" };
    case "NewSite":
      return { title: t("launcher.drop.new", { name: v.name }), detail: t("launcher.drop.new_detail"), refused: false, glyph: "new" };
    case "Document":
      return { title: t("launcher.drop.document", { name: v.name }), detail: t("launcher.drop.document_detail"), refused: false, glyph: "file" };
    case "DocumentInOpenSite":
      return { title: t("launcher.drop.document_in_site", { name: v.name, site: v.site }), detail: t("launcher.drop.document_in_site_detail"), refused: false, glyph: "file" };
    case "Unsupported":
      return { title: t("launcher.drop.unsupported", { name: v.name }), detail: t("launcher.drop.unsupported_detail"), refused: true, glyph: "refused" };
    case "Several":
      return { title: t("launcher.drop.several"), detail: t("launcher.drop.several_detail", { count: String(v.count) }), refused: true, glyph: "refused" };
  }
}

/** How long a refused drop's message stays before the overlay clears. */
const REFUSAL_MS = 1500;

export function mountDrop(overlay: HTMLElement, deps: DropDeps): { handle(e: LauncherDropEvent): void } {
  // `source` set: the held item goes to the import door, not the folder opener.
  let held: { seq: number; paths: string[]; verdict: DropVerdict | null; source: string | null } | null = null;
  let seq = 0;
  let opening = false;
  let clearTimer = 0;

  const paint = (text: { title: string; detail: string; refused: boolean; glyph?: Glyph }): void => {
    window.clearTimeout(clearTimer);
    overlay.classList.toggle("launcher__drop--refused", text.refused);
    overlay.classList.remove("launcher__drop--dropped");
    const glyph = text.glyph
      ? `<svg class="launcher__drop-glyph" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${GLYPHS[text.glyph]}</svg>`
      : "";
    overlay.innerHTML = `${glyph}<p class="launcher__drop-title"></p><p class="launcher__drop-detail"></p>`;
    overlay.querySelector(".launcher__drop-title")!.textContent = text.title;
    overlay.querySelector(".launcher__drop-detail")!.textContent = text.detail;
    overlay.hidden = false;
  };

  const hide = (): void => {
    window.clearTimeout(clearTimer);
    held = null;
    overlay.hidden = true;
    overlay.classList.remove("launcher__drop--refused", "launcher__drop--dropped");
  };

  const offerImport = (mine: number, source: string, name: string): void => {
    if (held?.seq !== mine) return;
    held.source = source;
    paint({ title: t("launcher.drop.import", { name }), detail: "", refused: false, glyph: "file" });
  };

  const enter = (paths: string[]): void => {
    if (opening || !deps.isHome()) return;
    const mine = ++seq;
    held = { seq: mine, paths: [...paths], verdict: null, source: null };
    paint({ title: t("launcher.drop.reading"), detail: "", refused: false });
    const file = importDropSource(paths);
    if (file) return offerImport(mine, file, file.split(/[\\/]/).pop() || file);
    if (paths.length === 0) {
      void deps.dragAddress().then(
        (address) => (address ? offerImport(mine, address, new URL(address).host) : held?.seq === mine && hide()),
        () => { if (held?.seq === mine) hide(); },
      );
      return;
    }
    void deps.classify(paths).then(
      (verdict) => {
        if (held?.seq !== mine) return;
        held.verdict = verdict;
        paint(verdictText(verdict));
      },
      () => {
        if (held?.seq === mine) hide();
      },
    );
  };

  const drop = (paths: string[]): void => {
    if (opening || !deps.isHome() || !held || paths.join("\0") !== held.paths.join("\0")) return;
    const { verdict, source } = held;
    if (!source && verdict && verdictText(verdict).refused) {
      overlay.classList.add("launcher__drop--dropped");
      held = null;
      clearTimer = window.setTimeout(hide, REFUSAL_MS);
      return;
    }
    if (!source && paths.length === 0) return hide();
    opening = true;
    held = null;
    void (source ? deps.importSource(source) : deps.open(paths))
      .catch((err: unknown) => {
        deps.setStatus(typeof err === "string" ? err : t("launcher.open_failed"), "error");
      })
      .finally(() => {
        opening = false;
        hide();
      });
  };

  return {
    handle(e) {
      if (e.type === "enter") enter(e.paths);
      else if (e.type === "leave") {
        if (!opening && held) hide();
      } else if (e.type === "drop") drop(e.paths);
    },
  };
}

