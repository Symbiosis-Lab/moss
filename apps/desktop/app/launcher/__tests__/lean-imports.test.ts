import { describe, test, expect } from "vitest";
import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";

// The launcher webview must not pull the heavy settings graph.
// This is a direct-import regression guard PLUS a 1-level transitive guard:
// the only settings primitives App Settings imports (shared/ui/toggle, settings/
// settings-ui) must stay zero-import leaves, so they cannot transitively pull
// the heavy graph. (Full transitive safety rests on that zero-import property.)

const APP = resolve(__dirname, "..", ".."); // app
// The UI's shared files live in the moss-ui package; the paths below are the same under it.
const UI = resolve(APP, "..", "node_modules", "@symbiosis-lab", "moss-ui", "src", "ui");
const read = (f: string) => readFileSync(existsSync(resolve(APP, f)) ? resolve(APP, f) : resolve(UI, f), "utf8");
const LAUNCHER_FILES = [
  "launcher/launcher.ts",
  "launcher/app-settings.ts",
  "launcher/sites.ts",
  "launcher/drop.ts",
  "launcher/import-door.ts",
  "launcher/update-line.ts",
  "launcher/about.ts",
  "launcher/first-open-consent.ts",
];
const FORBIDDEN = ["settings-modal", "settings-tabs"];
// window-drag.ts is imported by app-settings.ts for markDragRegion; it must stay
// a zero-import leaf so the launcher can't transitively pull a heavier graph.
// shared/editor-font-size.ts is the aA stepper's pure logic (presets,
// persistence, scale math), imported since the Editor row moved into the
// launcher settings form — pure by rule
// (shared/ is zero-I/O), so zero-import is its natural state.
const MUST_BE_ZERO_IMPORT = [
  "shared/ui/toggle.ts",
  "settings/settings-ui.ts",
  "window-drag.ts",
  "shared/editor-font-size.ts",
  "shared/app-keys.ts",
];
// The launcher's two non-leaf allowances, imported for the aA stepper's
// cross-window broadcast (same decision as above). Not zero-import — the glue
// NEEDS the Tauri event API — so instead their import graphs are enumerated
// exactly: any new specifier fails here and must be justified in this list,
// which is what keeps the heavy settings graph unreachable transitively.
const BOUNDED_IMPORTS: Record<string, string[]> = {
  // pure leaf + the event seam below
  "utils/editor-font-scale.ts": ["../shared/editor-font-size", "../host"],
  // The host record, whose engine and bus carry the events, plus the engine
  // contract's event types. The contract import is TYPE-ONLY (asserted below),
  // so it is erased at compile time and pulls no runtime graph into the bundle.
  "utils/moss-events.ts": ["../host", "@symbiosis-lab/moss-ui"],
  // The platform seam for launcher window control: minimize/close for the
  // caption buttons moss draws where it owns the whole Windows caption.
  // @tauri-apps/api/window is a sibling module of the core package the
  // launcher bundle already carries, so it opens no new graph. The seam exists because depcruise's
  // `interim-bindings-tauri-importers` reserves @tauri-apps/* imports to
  // platform/ — launcher.ts cannot call getCurrentWindow() directly, which is
  // what this thin wrapper buys.
  // Plus, for the site list, drops and New site…: the generated command
  // wrappers, the event seam for the Undo signal, and the event API's types.
  "platform/launcher-window.ts": ["@tauri-apps/api/window", "@tauri-apps/api/event", "../bindings", "./listen"],
  // The OS drag event: a sibling module of the core package, plus its guard.
  "platform/webview.ts": ["@tauri-apps/api/webview", "@tauri-apps/api/event", "./in-tauri"],
  // The two home modules import only types from the seam (erased) and i18n.
  // The row menu is the app's menu primitive, whose graph is i18n, the toast
  // runtime's types, the outside-dismiss helper and the tooltip leaf.
  "launcher/sites.ts": ["../platform/launcher-window", "@symbiosis-lab/moss-ui/ui/i18n/index", "@symbiosis-lab/moss-ui/ui/shared/ui/ctx-menu"],
  "launcher/drop.ts": ["../platform/launcher-window", "@symbiosis-lab/moss-ui/ui/i18n/index", "./import-door"],
  // The import door is DOM and i18n; the source contract is a type-only import.
  "launcher/import-door.ts": ["../platform/site-creation", "@symbiosis-lab/moss-ui/ui/i18n/index"],
  // The seam, i18n (already in the bundle through the door) for the words of a
  // refusal, and the dialog plugin's thin invoke wrapper for Choose file….
  "platform/site-creation.ts": ["../bindings", "@symbiosis-lab/moss-ui/ui/i18n/index", "@tauri-apps/plugin-dialog"],
  // Worded in Rust, so it needs only the seam.
  "launcher/update-line.ts": ["../platform/launcher-window"],
  // The shared modal (its one import is the tooltip leaf launcher.ts already
  // loads), i18n and the shortcut labels, all in the bundle already.
  "launcher/about.ts": [
    "@symbiosis-lab/moss-ui/ui/shared/ui/base-modal",
    "@symbiosis-lab/moss-ui/ui/i18n/index",
    "@symbiosis-lab/moss-ui/ui/utils/kbd-label",
    "../platform/launcher-window",
    // The shell's key table, a zero-import leaf (above), so the list and the keys are one.
    "../shared/app-keys",
  ],
  // The shared modal, busy press and link opener, over i18n and the seam.
  "launcher/first-open-consent.ts": [
    "../platform/launcher-window",
    "@symbiosis-lab/moss-ui/ui/i18n/index",
    "@symbiosis-lab/moss-ui/ui/shared/ui/base-modal",
    "@symbiosis-lab/moss-ui/ui/shared/ui/run-action",
    "@symbiosis-lab/moss-ui/ui/utils/open-external",
  ],
};

const hasImport = (src: string) => /^\s*import\s/m.test(src);

/** Module specifiers from real `import ... from "x"` / `import "x"` statements
 *  (NOT substrings in comments — the cautionary "do not import settings-modal"
 *  note must not trip the guard). */
function importSources(src: string): string[] {
  const out: string[] = [];
  const fromRe = /^\s*import\b[^;]*?\bfrom\s*["']([^"']+)["']/gm;
  const bareRe = /^\s*import\s*["']([^"']+)["']/gm;
  let m: RegExpExecArray | null;
  while ((m = fromRe.exec(src))) out.push(m[1]);
  while ((m = bareRe.exec(src))) out.push(m[1]);
  return out;
}

describe("launcher lean-imports invariant", () => {
  for (const f of LAUNCHER_FILES) {
    test(`${f} does not import the heavy settings graph`, () => {
      const sources = importSources(read(f));
      for (const bad of FORBIDDEN) {
        const offender = sources.find((s) => s.includes(bad));
        expect(offender, `${f} must not import a module matching "${bad}" (found: ${offender ?? "none"})`).toBeUndefined();
      }
    });
  }
  for (const f of MUST_BE_ZERO_IMPORT) {
    test(`${f} stays zero-import (transitive-leak guard)`, () => {
      const src = read(f);
      expect(
        hasImport(src),
        `${f} gained an import — it must stay a zero-import leaf so the launcher can't transitively pull the heavy graph`,
      ).toBe(false);
    });
  }
  for (const [f, allowed] of Object.entries(BOUNDED_IMPORTS)) {
    test(`${f} imports only its enumerated modules (bounded-graph guard)`, () => {
      const sources = importSources(read(f));
      for (const s of sources) {
        expect(
          allowed.includes(s),
          `${f} gained an import of "${s}" — extend BOUNDED_IMPORTS deliberately (with a reason) or the launcher bundle grows`,
        ).toBe(true);
      }
    });
  }
  test("moss-events imports the engine contract as type-only (erased, pulls no runtime graph)", () => {
    const src = read("utils/moss-events.ts");
    const contractImports = src.match(/^\s*import\b[^;]*?\bfrom\s*["']@symbiosis-lab\/moss-ui["']/gm) ?? [];
    expect(contractImports.length).toBeGreaterThan(0);
    for (const line of contractImports) {
      expect(/^\s*import\s+type\b/.test(line), `non-type-only contract import: ${line.trim()}`).toBe(true);
    }
  });
});
