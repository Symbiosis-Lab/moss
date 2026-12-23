// App Settings' About section: About, Check for Updates, Keyboard Shortcuts
// and Quit. macOS keeps these in its app menu, so the section is drawn only
// elsewhere. Rust words it (`about_section`); the two buttons that act are
// sent back through `toast_action`, like the update line's.
import { BaseModal } from "@symbiosis-lab/moss-ui/ui/shared/ui/base-modal";
import { t, type UiStringMap } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { isMacPlatform, kbdLabel, UNDO_KEY, REDO_KEY } from "@symbiosis-lab/moss-ui/ui/utils/kbd-label";
import { readAboutSection, runUpdateAction, type AboutSection } from "../platform/launcher-window";
import { APP_KEYS } from "../shared/app-keys";

/** The keys every platform binds, named by the labels their buttons already carry. */
const SHORTCUTS: ReadonlyArray<readonly [keyof UiStringMap, string]> = [
  ["toolbar.toggle_full_width", APP_KEYS.fullWidth],
  ["tree.new_page", APP_KEYS.newPage],
  ["tree.new_folder", APP_KEYS.newFolder],
  ["editor.undo", UNDO_KEY],
  ["editor.redo", REDO_KEY],
  ["find.label", APP_KEYS.find],
  ["app.reload", APP_KEYS.reload],
  ["launcher.settings", APP_KEYS.settings],
];

let titleIds = 0;

/** A small dialog with a title, its body, and OK. */
class AboutDialog extends BaseModal {
  private readonly titleId = `launcher-about-title-${titleIds++}`;

  constructor(private readonly title: string, private readonly body: HTMLElement) {
    super();
    this.container.classList.add("moss-modal--confirm", "launcher__about-dialog");
    this.container.setAttribute("aria-labelledby", this.titleId);
  }

  renderContent(): HTMLElement {
    const wrap = document.createElement("div");
    wrap.className = "moss-stack";
    const title = document.createElement("h2");
    title.className = "moss-modal-title";
    title.id = this.titleId;
    title.textContent = this.title;
    const actions = document.createElement("div");
    actions.className = "moss-modal-actions";
    const ok = document.createElement("button");
    ok.type = "button";
    ok.className = "moss-btn moss-btn-primary";
    ok.textContent = t("dialog.ok");
    ok.addEventListener("click", () => this.close());
    actions.appendChild(ok);
    wrap.append(title, this.body, actions);
    return wrap;
  }
}

function versionBody(version: string): HTMLElement {
  const p = document.createElement("p");
  p.className = "moss-modal-body moss-text--muted";
  p.textContent = version;
  return p;
}

function shortcutsBody(): HTMLElement {
  const grid = document.createElement("dl");
  grid.className = "moss-info-grid moss-modal-body launcher__shortcuts";
  for (const [label, spec] of SHORTCUTS) {
    const name = document.createElement("dt");
    name.textContent = t(label);
    const keys = document.createElement("dd");
    const kbd = document.createElement("kbd");
    kbd.textContent = kbdLabel(spec);
    keys.appendChild(kbd);
    grid.append(name, keys);
  }
  return grid;
}

/**
 * Draw the section into `host`, or nothing on macOS. Resolves once drawn;
 * a failed read leaves it empty rather than half-worded.
 */
export async function mountAbout(host: HTMLElement, read: () => Promise<AboutSection> = readAboutSection): Promise<void> {
  host.replaceChildren();
  host.hidden = true;
  if (isMacPlatform()) return;
  const about = await read().catch(() => null);
  if (!about) return;

  const button = (label: string, run: () => void): HTMLButtonElement => {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "moss-link--subtle";
    b.textContent = label;
    b.addEventListener("click", run);
    return b;
  };
  const send = (key: string) => () => void runUpdateAction(key).catch(() => {});
  host.append(
    button(about.about, () => new AboutDialog(about.name, versionBody(about.version)).open()),
    button(about.check.label, send(about.check.event)),
    button(about.shortcuts, () => new AboutDialog(about.shortcuts, shortcutsBody()).open()),
    button(about.quit.label, send(about.quit.event)),
  );
  host.hidden = false;
}
