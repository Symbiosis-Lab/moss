// Harness for the tooltip/toast/progress-panel layering render gate.
//
// Mounts the shipped tooltip singleton (`initTooltips` from
// `components/tooltip.ts`) plus two REAL higher-tier surfaces built through
// their shipped production functions, so a regression in the layering fix —
// not a hand-drawn stand-in of it — is what the gate can fail on:
//
//   - the send-logs toast's copy button, via the real `createCopyButton` /
//     `reconcileInlineCopy` (toast-dom.ts) inside the real
//     `#moss-toast-container` markup toast-manager.ts builds.
//   - the progress panel's per-file "open in editor" button, built the same
//     way `progress-panel-renderer.ts`'s `buildFileList` does (a
//     `.moss-link--subtle.moss-notice-file` button carrying `data-tooltip`),
//     inside the real `.moss-progress-panel[data-anchor="nav-pill"]` class
//     the anchored panel ships with.
//
// Both containers are the ambient-tier SOURCE the tooltip's elevation reads
// (`--z-toast` on both, per tokens.css/style.css) — nothing here restates
// that number, it is read off the live cascade exactly as `show()` itself
// does.

import { initTooltips } from '@symbiosis-lab/moss-ui/ui/components/tooltip';
import { reconcileInlineCopy } from '@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-dom';

/** Builds the real toast shell (icon + message + close), the same skeleton
 * `renderToast` in toast-manager.ts assembles, then reconciles a real inline
 * copy button into it — the send-logs "log sent" toast's own affordance. */
function mountToastWithCopyButton(): HTMLButtonElement {
  const container = document.createElement('div');
  container.id = 'moss-toast-container';
  document.body.appendChild(container);

  const toast = document.createElement('div');
  toast.className = 'moss-toast success';
  toast.innerHTML = `
    <span class="moss-toast-icon"></span>
    <span class="moss-toast-message"></span>
    <button class="moss-toast-close" aria-label="Dismiss">✕</button>
  `;
  const messageEl = toast.querySelector<HTMLElement>('.moss-toast-message')!;
  messageEl.textContent = 'Logs sent — ticket ';
  container.appendChild(toast);

  reconcileInlineCopy(toast, 'TCK-1234');
  return toast.querySelector<HTMLButtonElement>('.moss-copy-btn')!;
}

/** Builds the anchored progress panel's real class/attribute shell and one
 * `.moss-notice-file` trigger inside it, mirroring both `renderNotices`'s row
 * (severity dot + `.moss-notice-reason` + " · " separator — real DOM, since
 * that leading text is what keeps a real file button off the panel's own
 * left edge) and `buildFileList` itself (button, `.moss-link--subtle
 * .moss-notice-file`, `data-tooltip` carrying the full path).
 *
 * `[data-anchor="nav-pill"]`'s `top: calc(100% - 1px)` resolves against
 * whatever positioned ancestor contains it — in the shipped app that is the
 * small nav-pill, in this harness a stand-in of the same rough size, so the
 * panel lands just under it instead of against `contain: layout` body's full
 * height (the shipped nesting this harness does not otherwise reproduce). */
function mountProgressPanelFileLink(): HTMLButtonElement {
  const pillStandIn = document.createElement('div');
  pillStandIn.style.cssText = 'position:relative;width:300px;height:32px;margin:24px auto 0;';
  document.body.appendChild(pillStandIn);

  const panel = document.createElement('div');
  panel.className = 'moss-progress-panel';
  panel.setAttribute('data-anchor', 'nav-pill');
  pillStandIn.appendChild(panel);

  const row = document.createElement('div');
  row.className = 'moss-notice';
  const dot = document.createElement('span');
  dot.className = 'moss-severity-dot moss-severity-dot--degraded';
  dot.setAttribute('aria-hidden', 'true');
  row.appendChild(dot);
  const reason = document.createElement('span');
  reason.className = 'moss-notice-reason';
  reason.textContent = 'Missing image reference';
  row.appendChild(reason);
  row.appendChild(document.createTextNode(' · '));

  const files = document.createElement('span');
  files.className = 'moss-notice-files';
  const btn = document.createElement('button');
  btn.type = 'button';
  btn.className = 'moss-link--subtle moss-notice-file';
  btn.textContent = 'hero.jpg';
  btn.setAttribute('data-tooltip', 'assets/hero.jpg');
  files.appendChild(btn);
  row.appendChild(files);

  panel.appendChild(row);
  return btn;
}

function build(): void {
  initTooltips();
  window.__tooltipOcclusion = {
    toastCopyBtn: mountToastWithCopyButton(),
    noticeFileBtn: mountProgressPanelFileLink(),
  };
}

declare global {
  interface Window {
    __tooltipOcclusion: {
      toastCopyBtn: HTMLButtonElement;
      noticeFileBtn: HTMLButtonElement;
    };
  }
}

build();
