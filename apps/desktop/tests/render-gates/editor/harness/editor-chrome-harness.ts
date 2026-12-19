// Harness for the editor-chrome geometry gates (bottom-chrome-pinning,
// breadcrumb-nav-clearance).
//
// It builds the editor webview's REAL structure — the nesting in
// app/editor/editor.html, which both gates depend on and neither can
// assume — and mounts a REAL CodeMirror view carrying the REAL
// insertBarExtension. The point is that the subject under test is shipped code:
// a bar that stopped appending itself to the pane, or a pill that stopped
// centring on it, fails here. A hand-written `<div class="insert-bar">` would
// only ever prove a picture.
//
// It also re-exports the shipped spine arithmetic on `window`, so the clearance
// gate can measure a real `.nav-right` in a real engine and feed it to the same
// two functions `applySpineAllocation` calls, rather than to a copy of them.

// As the app's pages do: the desktop's host record before any UI module reads it.
import '../../../../app/platform/desktop-host';
import { EditorView, keymap } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { autocompletion, startCompletion } from '@codemirror/autocomplete';
import { markdown } from '@codemirror/lang-markdown';
import { minimalSetup } from 'codemirror';
import { assetBrowseExtension } from "@symbiosis-lab/moss-ui/ui/editor/asset-picker/completion-strip";
import { insertBarExtension } from "@symbiosis-lab/moss-ui/ui/editor/cm-insert-bar";
import { DocStateCluster } from "@symbiosis-lab/moss-ui/ui/editor/doc-state-cluster";
import { applyTaskUpdate } from "@symbiosis-lab/moss-ui/ui/editor/inline-status";
import { slashMenuField } from "@symbiosis-lab/moss-ui/ui/editor/cm-slash-menu";
import { initTooltips } from '@symbiosis-lab/moss-ui/ui/components/tooltip';
import { installEditorFocusProbe } from '@symbiosis-lab/moss-ui/ui/lib/diag-editor';
import {
  allocateSpine,
  navReserve,
  segIconFloor,
  FT_PR_BASE,
  FT_NAV_GUTTER,
} from "@symbiosis-lab/moss-ui/ui/editor/tree/index";

/** Deep enough that .cm-scroller must scroll — the pinning gate's whole premise. */
const LONG_DOC = Array.from({ length: 400 }, (_, i) => `Line ${i + 1} of a long document.`).join(
  '\n',
);

/** One breadcrumb segment, markup-identical to FileTree's (icon + name span). */
function seg(name: string): HTMLElement {
  const el = document.createElement('span');
  el.className = 'seg bc';
  el.dataset.path = `/fixture/${name}`;
  const icon = document.createElement('span');
  icon.className = 'seg-icon';
  icon.textContent = '▸';
  const label = document.createElement('span');
  label.className = 'seg-name';
  label.textContent = name;
  el.append(icon, label);
  return el;
}

function build(): void {
  document.body.innerHTML = `
    <div class="moss-editor" id="moss-editor-root">
      <div class="nav-surface" id="nav-surface">
        <div class="nav-grid" id="nav-grid">
          <div class="nav-bc-strip" id="nav-bc-strip"></div>
        </div>
        <!-- SIBLING of #nav-grid, absolutely positioned over its right end.
             file-tree.ts reaches it as grid.parentElement.querySelector. -->
        <!-- The SVGs are copied from editor.html verbatim, and that matters:
             this cluster's width is the number the reservation is built from, so
             a stand-in of text glyphs would calibrate the whole gate against a
             cluster the app does not have. -->
        <div class="nav-right" id="nav-right">
          <button class="editor-create-btn" id="editor-create-btn" data-tooltip-kbd="⌘N">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v5h6"/><path d="M12 18v-6"/><path d="M9 15h6"/></svg>
          </button>
          <button class="editor-create-btn editor-create-caret" id="editor-create-caret">
            <svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><polyline points="6 9 12 15 18 9"/></svg>
          </button>
          <button class="editor-layout-btn" id="editor-layout-btn">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="15 3 21 3 21 9"/><polyline points="9 21 3 21 3 15"/><line x1="21" y1="3" x2="14" y2="10"/><line x1="3" y1="21" x2="10" y2="14"/></svg>
          </button>
          <span id="moss-save-status" data-inline-task-anchor="save"></span>
        </div>
      </div>
      <div class="divider" id="divider"></div>
      <div class="chip-bar" id="chip-bar"></div>
      <div class="editor-heading" id="editor-heading"></div>
      <div class="moss-editor-cm" id="moss-editor-cm"></div>
    </div>
  `;
}

function mountCrumbs(names: string[]): void {
  const strip = document.getElementById('nav-bc-strip')!;
  strip.innerHTML = '';
  for (const n of names) strip.appendChild(seg(n));
}

function mountEditor(): EditorView {
  return new EditorView({
    state: EditorState.create({
      doc: LONG_DOC,
      extensions: [
        minimalSetup,
        slashMenuField,
        keymap.of([]),
        insertBarExtension({}),
        markdown(),
        // The asset completion, for the browse-strip gate. Inert for every other
        // gate in this harness: no completion is ever opened, and an unopened
        // autocompletion() paints nothing.
        //
        // The OPTIONS are a fixture (the real ones come from Rust over IPC, and
        // this harness has no backend), but the STRIP is shipped code — the same
        // view plugin, mounted into the same library-owned tooltip DOM. What the
        // gate asks is where its box lands, which is the part a fixture cannot
        // fake.
        autocompletion({
          override: [
            (ctx) => {
              const m = /!\[\[([^\]]*)$/.exec(ctx.state.sliceDoc(0, ctx.pos));
              if (!m) return null;
              return {
                from: ctx.pos - m[1].length,
                filter: false,
                // One of each row kind up front, so the glyph gate can read
                // every `.cm-completionIcon-<kind>` the shipped CSS styles.
                options: Array.from({ length: 30 }, (_, i) => ({
                  label: `photo-${i}`,
                  type: ['page', 'asset', 'folder', 'generated', 'heading'][i % 5],
                  detail: 'a fairly long detail column, as real asset rows have',
                })),
              };
            },
          ],
        }),
        assetBrowseExtension({
          pagePath: () => 'posts/hello.md',
          projectRoot: () => '/vault',
        }),
      ],
    }),
    parent: document.getElementById('moss-editor-cm')!,
  });
}

build();
mountCrumbs(['home', 'writing', 'essays', 'notes', 'a-long-file-name']);
const view = mountEditor();
view.focus(); // presence = focus: the bar only paints for a focused editor

/** Opening another page: the surface mount empties the pane and builds a new view. */
function switchSurface(): void {
  view.destroy();
  document.getElementById('moss-editor-cm')!.innerHTML = '';
  mountEditor().focus();
  cluster?.ensureMounted();
}

/**
 * Mount the shipped doc-state cluster, wired to the bar the way editor-main
 * wires it. The gate needs the REAL element: its width is two icon buttons plus
 * a variable-width save badge, which is glyph metrics, not a constant.
 */
let cluster: DocStateCluster | null = null;
/**
 * @param badge text to put in the save anchor. The cluster's width is what the
 *   pill's reservation is built from, and the anchor is a variable-width slot:
 *   a `Failed: …` badge is the widest the cluster ever gets and 390px is where
 *   those extra pixels decide whether the pill still fits. Mounting it empty
 *   measures the buttons alone and calibrates the gate against the easy case.
 */
function mountCluster(badge = ''): void {
  const status = document.getElementById('moss-save-status');
  if (status) {
    status.textContent = '';
    if (badge) {
      // The REAL badge markup inline-status.ts builds, not bare text. The
      // truncation that bounds the cluster's width is scoped to
      // `.moss-inline-status__label`, so a text node would measure a cluster
      // no CSS in the app can constrain — the gate would then be asking its
      // question of a structure that never ships.
      const el = document.createElement('div');
      el.className = 'moss-inline-status';
      const glyph = document.createElement('span');
      glyph.className = 'moss-inline-status__glyph';
      glyph.setAttribute('aria-hidden', 'true');
      const label = document.createElement('span');
      label.className = 'moss-inline-status__label';
      label.textContent = badge;
      el.append(glyph, label);
      status.appendChild(el);
    }
  }
  if (cluster) return;
  cluster = new DocStateCluster({
    undo: () => {},
    redo: () => {},
    // Undo available, redo not — the state the cluster is in the instant it
    // first appears, and the one where the disabled rendering has to be
    // legible. Both-enabled measures a cluster the user rarely sees.
    canUndo: () => true,
    canRedo: () => false,
    holdsUncommittedOverlay: () => false,
  });
  cluster.mount(document.getElementById('moss-editor-cm')!);
}

/**
 * Put the caret in an `![[` position on the first line and open the completion.
 * Deliberately a call rather than the harness's default state: every other gate
 * in this file measures a document with no tooltip over it.
 */
function openAssetCompletion(): void {
  view.dispatch({ changes: { from: 0, insert: '![[cov\n' }, selection: { anchor: 6 } });
  view.focus();
  startCompletion(view);
}

function unmountCluster(): void {
  cluster?.destroy();
  cluster = null;
}

export type TooltipEdge =
  | 'left'
  | 'right'
  | 'center-left'
  | 'center-right'
  | 'top'
  | 'bottom'
  | 'bottom-right'
  | 'left-near-top';

/**
 * Mount a real `data-tooltip` trigger at a chosen spot in the viewport —
 * the editor webview's own OS rectangle has no canvas past its edges — and open its
 * tooltip via the real singleton (`initTooltips`/`show`), so the gate reads
 * the shipped tooltip.ts + tooltip.css, not a stand-in.
 *
 * Six placements, three different code paths:
 *   - `left`/`right`: the trigger is docked to that edge, so the preferred
 *     side has no room and the tooltip FLIPS. The subsequent clamp is a
 *     no-op here — the flipped side fits.
 *   - `center-left`/`center-right`: the trigger sits mid-pane with a tooltip
 *     wider than the room on EITHER side, so the flip happens AND the clamp
 *     that follows it actually moves the box. This is the narrow-pane case
 *     the fix exists for; without it the gate passes with EDGE_MARGIN = 0.
 *   - `top`/`bottom`: horizontally centred, so only the vertical clamp runs.
 */
let tooltipTrigger: HTMLElement | null = null;
function mountTooltipTrigger(edge: TooltipEdge): void {
  tooltipTrigger?.remove();
  const btn = document.createElement('button');
  btn.id = 'tooltip-edge-trigger';
  btn.textContent = '•';
  btn.style.position = 'fixed';
  btn.style.width = '20px';
  btn.style.height = '20px';
  // Long enough to exercise the flip (trigger.left - GAP - width goes
  // negative), short enough to actually fit within a 390px pane once flipped
  // — a tooltip WIDER than the pane is a separate, pre-existing "content
  // doesn't fit" case that EDGE_MARGIN cannot and isn't meant to solve.
  // `left`/`right`: long enough to force the flip (trigger.left - GAP - width
  // goes negative), short enough to fit once flipped — a tooltip WIDER than
  // the pane is a separate, pre-existing "content doesn't fit" case that
  // EDGE_MARGIN cannot and isn't meant to solve.
  // `center-*`: deliberately wider than the room on either side of a
  // mid-pane trigger in a 390px pane, so the clamp AFTER the flip is what
  // decides where the box lands. The spec asserts the resulting width.
  const text =
    edge === 'center-left' || edge === 'center-right'
      ? 'A tooltip too wide for either side of this pane'
      : edge === 'left' || edge === 'right'
        ? 'Reserved margin test'
        : edge === 'bottom-right'
          ? 'New page in William Blake — a hint far wider than the room beside it'
          : 'A short tooltip';
  btn.setAttribute('data-tooltip', text);
  switch (edge) {
    case 'left':
      btn.style.left = '0px';
      btn.style.top = '50%';
      btn.setAttribute('data-tooltip-position', 'left');
      break;
    case 'right':
      btn.style.right = '0px';
      btn.style.top = '50%';
      btn.setAttribute('data-tooltip-position', 'right');
      break;
    case 'center-left':
    case 'center-right':
      btn.style.left = 'calc(50% - 10px)';
      btn.style.top = '50%';
      btn.setAttribute('data-tooltip-position', edge === 'center-left' ? 'left' : 'right');
      break;
    case 'top':
      btn.style.left = '50%';
      btn.style.top = '0px';
      break;
    case 'bottom':
      btn.style.left = '50%';
      btn.style.bottom = '0px';
      break;
    case 'left-near-top':
      // Default placement (no data-tooltip-position), close enough to the top
      // that the VERTICAL clamp fires, but far enough that the trigger's
      // centre still sits inside the arrow's travel — the only band on this
      // axis where the arrow can reach the trigger at all. A 24.5px box
      // leaves [8, 16.5]; a centre at y=18 over a box clamped to top=8 wants
      // 10 of it.
      btn.style.left = '50%';
      btn.style.top = '8px';
      break;
    case 'bottom-right':
      // Flush right, near the top — where the create button actually sits.
      btn.style.right = '0px';
      btn.style.top = '40px';
      btn.setAttribute('data-tooltip-position', 'bottom');
      break;
  }
  document.body.appendChild(btn);
  tooltipTrigger = btn;
  btn.dispatchEvent(new MouseEvent('mouseover', { bubbles: true }));
}

/**
 * The editor's focus probe, on the REAL pane, over the REAL chrome. It is a
 * hit-testing question — which element the engine says is under a point — so it
 * can only be asked of an engine; jsdom returns nothing useful from
 * elementFromPoint and would report every arrangement as identical.
 *
 * `reparentHeading` reproduces what loadFile() does at mount: the inline title
 * is moved INTO `.cm-scroller`, which is why a click on it is a click inside
 * the pane the probe watches.
 */
const probeLog: string[] = [];
function installProbe(): void {
  installEditorFocusProbe(
    document.getElementById('moss-editor-cm')!,
    () => view,
    (m) => probeLog.push(m),
  );
}
function reparentHeading(text: string): void {
  const heading = document.getElementById('editor-heading')!;
  heading.textContent = text;
  heading.setAttribute('contenteditable', 'plaintext-only');
  view.scrollDOM.prepend(heading);
}
/**
 * An overlay the probe knows nothing about, covering the text — the `covered`
 * verdict's whole subject.
 *
 * A held editor draws nothing over its text, and the probe returns early on a
 * read-only view, so a plugin panel left mounted over the pane is the real shape
 * of this failure.
 */
function mountUnknownOverlay(): void {
  const overlay = document.createElement('div');
  overlay.className = 'plugin-panel-overlay';
  overlay.style.position = 'absolute';
  overlay.style.inset = '0';
  overlay.style.zIndex = '10';
  view.dom.appendChild(overlay);
}
function clearProbeLog(): void {
  probeLog.length = 0;
}

initTooltips();

declare global {
  interface Window {
    __chrome: {
      view: EditorView;
      mountCrumbs: (names: string[]) => void;
      mountCluster: (badge?: string) => void;
      unmountCluster: () => void;
      openAssetCompletion: () => void;
      mountTooltipTrigger: (edge: TooltipEdge) => void;
      installProbe: () => void;
      reparentHeading: (text: string) => void;
      mountUnknownOverlay: () => void;
      taskUpdate: typeof applyTaskUpdate;
      switchSurface: () => void;
      probeLog: string[];
      clearProbeLog: () => void;
      allocateSpine: typeof allocateSpine;
      navReserve: typeof navReserve;
      segIconFloor: typeof segIconFloor;
      FT_PR_BASE: number;
      FT_NAV_GUTTER: number;
    };
  }
}

window.__chrome = {
  view,
  mountCrumbs,
  mountCluster,
  unmountCluster,
  openAssetCompletion,
  mountTooltipTrigger,
  installProbe,
  reparentHeading,
  mountUnknownOverlay,
  taskUpdate: applyTaskUpdate,
  switchSurface,
  probeLog,
  clearProbeLog,
  allocateSpine,
  navReserve,
  segIconFloor,
  FT_PR_BASE,
  FT_NAV_GUTTER,
};
