/**
 * Harness for the hairline-hover render gate.
 *
 * Wires the SHIPPED classes — `ProgressPanel`, `PreviewHairline`, `ProgressSeam`
 * — the same way `PreviewManager` does (onContentChange -> seam.setVisible;
 * seam hover/click -> panel.onSeamHoverEnter/Leave/Click), so a hover that
 * reveals nothing here is a hover that reveals nothing in the real app.
 *
 * Never calls `ProgressPanel.init()`: that wires the Tauri/SSE event bus,
 * which is a separate seam already covered by the jsdom suite (it mocks
 * `listen`). What THIS gate exists to prove — real hover/focus/CSS behaviour
 * — starts one step later, at `bgTaskRowDecision` + `upsertTask` + the
 * hairline fill, which the two `fire*` hooks below drive directly, as the
 * real handlers do: only a build tick moves the fill.
 */
// As the app's pages do: the desktop's host record before any UI module reads it.
import '../../../../app/platform/desktop-host';
import { ProgressPanel } from "@symbiosis-lab/moss-ui/ui/preview/progress/progress-panel";
import { bgTaskRowDecision } from "@symbiosis-lab/moss-ui/ui/preview/progress/progress-panel-stage";
import { PreviewHairline } from "@symbiosis-lab/moss-ui/ui/preview/preview-hairline";
import { ProgressSeam } from "@symbiosis-lab/moss-ui/ui/preview/progress/progress-seam";

const titlebar = document.createElement('div');
titlebar.className = 'moss-titlebar';
const cluster = document.createElement('div');
cluster.className = 'moss-pill-cluster';
const pill = document.createElement('div');
pill.className = 'moss-nav-pill moss-glass-pill';
pill.innerHTML = '<span class="moss-url-text">a-site</span>';
cluster.appendChild(pill);
titlebar.appendChild(cluster);
document.body.appendChild(titlebar);

const hairline = new PreviewHairline();
const seam = new ProgressSeam();
const panel = new ProgressPanel(cluster);

seam.mount();
let panelContentPresent = false;
panel.onContentChange((present) => {
  panelContentPresent = present;
  seam.setVisible(present);
});
seam.setCallbacks({
  onHoverEnter: () => { if (panelContentPresent) panel.onSeamHoverEnter(); },
  onHoverLeave: () => panel.onSeamHoverLeave(),
  onClick: () => { if (panelContentPresent) panel.onSeamClick(); },
});

/** BackgroundProgress{task:"markdown"|"html_pages"} — the compiling primary
 *  label, the same producer preview-manager.ts's handleProgressUpdate drives
 *  the fill from. No task row: the primary bar IS the hover content. */
function fireBuildProgress(percent: number): void {
  panel.setStage('compiling');
  hairline.setBuildProgress(percent / 100);
}

/** Any other BackgroundProgress task (images, videos, assets, …) — the row
 *  bgTaskRowDecision creates. Background work never moves the fill. */
function fireBackgroundTask(task: string, current: number, total: number): void {
  const decision = bgTaskRowDecision({ task, current, total, message: '', isAdvisoryOnly: false, parentId: undefined });
  if (decision) panel.upsertTask(decision.task, { skipArrival: decision.skipArrival });
}

Object.assign(window as unknown as Record<string, unknown>, {
  __harness: { fireBuildProgress, fireBackgroundTask, panel, hairline, seam },
});
