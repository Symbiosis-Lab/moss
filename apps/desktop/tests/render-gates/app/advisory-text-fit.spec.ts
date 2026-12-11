import { test, expect, type Page } from '../../support/browser-test';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import type { AppLocale } from '@symbiosis-lab/moss-ui/ui/i18n/ui-strings';
import type { AdvisoryEntry } from "@symbiosis-lab/moss-ui/ui/preview/progress/progress-panel-stage";
import type { StackStepDetail } from '../../../app/settings/sections/stack-download';
import { importBundled } from '../../../scripts/node-bundle.mjs';

const APP_MODULES = `
  export { setLocale, t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
  export { checkingReason, terminalReason, liveTitle } from './app/shared/publish-verify-strings';
  export { groupNotices, computeStageLabel } from '@symbiosis-lab/moss-ui/ui/preview/progress/progress-panel-stage';
  export { stackDownloadLabel, stackFailureNotice } from './app/settings/sections/stack-download';
`;
const {
  setLocale, t, checkingReason, terminalReason, liveTitle,
  groupNotices, computeStageLabel, stackDownloadLabel, stackFailureNotice,
} = await importBundled<
  typeof import('@symbiosis-lab/moss-ui/ui/i18n/index') &
  typeof import('../../../app/shared/publish-verify-strings') &
  typeof import("@symbiosis-lab/moss-ui/ui/preview/progress/progress-panel-stage") &
  typeof import('../../../app/settings/sections/stack-download')
>(APP_MODULES);

/**
 * Render gate: every string that can flow into the advisory window fits it.
 *
 * The head of `.moss-notice-reason` is the wording contract's "visible at rest"
 * half, so it WRAPS rather than ellipsising (which would
 * cut the 90s publish-verify sentence and its "· 1:23" ticker); quietness is a
 * per-string line budget instead of a clamp.
 *
 * "Fits" and "how many lines" are text-metrics questions with no answer
 * outside an engine — glyph widths differ per family, per locale, and per
 * engine, and jsdom measures every string at 0px. So this gate composes the
 * REAL strings (through the real i18n table, the real wording module and the
 * real `groupNotices` splitter) in all THREE locales, mounts them in the real
 * panel cascade at BOTH surface widths (300px, and 280px — the ≤700px token;
 * the panel is fixed-width, so window size matters only through that flip),
 * and asserts in BOTH engines:
 *
 *   1. nothing is clipped or overflows the panel — every head is wholly
 *      visible at rest, ticker included;
 *   2. the publish-verify ladder stays QUIET: ≤3 resting lines per rung, so
 *      a wording edit that turns the seam surface into a wall of text goes
 *      red here instead of shipping;
 *   3. the 1 Hz ticker cannot jitter the panel height second to second
 *      (tabular digits + the NBSP weld);
 *   4. the same family's toast half: the live Ack's inline HOST link — a v3
 *      .onion host is 62 unbreakable chars — stays inside the message column
 *      at the narrow shelf, and the status line's rung-1 receipt fits.
 *
 * The panel's other text column, the TASK row (`.moss-progress-task-label`), is held
 * to the same rule: every step key the Rust contract can emit is composed through the
 * real `stackDownloadLabel`, in both its unmeasured and percent-bearing forms, and held
 * to the same 3-line resting budget.
 *
 *   npx playwright test -c playwright/advisory-text-fit.config.ts
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');

/** `@import`s would need a server; every sheet is inlined explicitly instead. */
const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const css = (p: string): string => stripImports(readFileSync(resolve(ROOT, p), 'utf8'));
const tokensCss = css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css');
const primitivesCss = css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css');
const toastCss = css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/toast.css');
const appCss = css("node_modules/@symbiosis-lab/moss-ui/src/ui/style.css");

const LOCALES: AppLocale[] = ['en', 'zh-hans', 'zh-hant'];

/**
 * The two real panel widths: 300px at rest, 280px under the ≤700px media
 * query (tokens.css `--moss-surface-width`). Viewport width flips the token
 * for real — no var override, the same cascade the app runs.
 */
const VIEWPORTS = [
  { name: 'default', width: 1200, height: 800 },
  { name: 'narrow', width: 640, height: 800 },
];

/** A worst-case v3 onion host: 56 base32 chars + ".onion" = 62, unbreakable. */
const ONION_HOST = 'a'.repeat(24) + 'b'.repeat(16) + 'c'.repeat(16) + '.onion';

interface NoticeCase {
  id: string;
  reason: string;
  item?: string;
  /** Resting-line budget; verify-ladder rows carry the quietness cap. */
  maxLines: number;
}

/**
 * Every producer that can put text in the notices rail, composed through the
 * real wording paths for one locale. Budgets: the publish-verify ladder is the
 * always-on seam narration, capped at 3 resting lines; the rest are bounded
 * incident notices, allowed a fourth on the narrow surface before they count
 * as a wall of text.
 */
function noticeCases(locale: AppLocale): NoticeCase[] {
  setLocale(locale);
  return [
    // ── The publish-verify ladder (deploy-handler postCheckingAdvisory) ──
    { id: 'verify-10s', reason: checkingReason(42, null), maxLines: 3 },
    { id: 'verify-90s', reason: checkingReason(95, null), maxLines: 3 },
    // The widest ticker a real check reaches before terminal (m:ss → mm:ss).
    { id: 'verify-90s-wide', reason: checkingReason(605, null), maxLines: 3 },
    { id: 'verify-tor', reason: checkingReason(130, 75), maxLines: 3 },
    // Terminal: head at rest, body + diagnosis folded by the splitter.
    { id: 'verify-terminal', reason: terminalReason('000:rc=7'), maxLines: 3 },
    // ── deploy-handler / pre-publish-gates PUSH_NOTICE producers ──
    { id: 'site-live-gate', reason: t('deploy_toast.publish_site_first'), maxLines: 4 },
    { id: 'no-subscribers', reason: t('deploy_toast.no_subscribers_yet'), maxLines: 4 },
    { id: 'draft-not-emailed', reason: t('deploy_toast.draft_not_emailed'), maxLines: 4 },
    // ── Panel-internal advisories (progress-panel.ts advisories.set) ──
    {
      id: 'publish-error',
      reason: `${t('preview.publish_failed')} — Connection reset by peer (os error 54)`,
      maxLines: 4,
    },
    {
      id: 'server-failed',
      reason: `${t('preview.server_failed_title')} — EADDRINUSE: address already in use`,
      maxLines: 4,
    },
    // Composed as waiting-screen.ts stalledAdvisoryReason/unavailableAdvisoryReason
    // do (not imported: that module drags the blueprint-grid DOM helpers in).
    {
      id: 'cloud-stalled',
      reason: `${t('preview.waiting_stalled')} — ${t('preview.waiting_stalled_hint')}`,
      maxLines: 4,
    },
    {
      id: 'cloud-unavailable',
      reason: `${t('preview.cloud_unavailable_one', { file: 'IMG_20260814_213045_panorama_final_v3.jpeg' })} — ${t('preview.cloud_unavailable_hint_one')}`,
      maxLines: 4,
    },
    // ── A failed stack install (stack-download stackFailureNotice) ──
    // Both branches: moss's own localized sentence for a reason code it
    // recognizes, and the unrecognized case where the machine's words ride
    // along as evidence and are therefore unbounded in length.
    {
      id: 'stack-fail-coded',
      reason: stackFailureNotice('onionpress', 'already-starting: start: refused — PID 4823').head,
      maxLines: 4,
    },
    {
      id: 'stack-fail-raw',
      reason: (() => {
        const { head, detail } = stackFailureNotice(
          'onionpress',
          'OnionPress start exited with exit status: 1 — Error response from daemon: pull access denied',
        );
        return `${head} — ${detail}`;
      })(),
      maxLines: 4,
    },
  ];
}

/**
 * Every stage the install narration can name, composed through the REAL
 * `stackDownloadLabel`/`describeStackStep` — the sentence that lands in the
 * panel's task row while a stack installs.
 *
 * Two forms per step, because they compose differently: before the first tick
 * there is no percent and the label is "Adding X — <stage>"; after it, the
 * widest one, "X (installing… 100%) — <stage>". The byte-bearing steps get
 * their widest realistic operands rather than a bare verb.
 */
function narrationLabels(locale: AppLocale): { id: string; label: string }[] {
  setLocale(locale);
  const bytes = { bytesDone: 1288490188, bytesTotal: 1503238553 };
  const steps: StackStepDetail[] = [
    { step: 'queued', bytesDone: null, bytesTotal: null, pct: null },
    { step: 'connecting', bytesDone: null, bytesTotal: null, pct: null },
    { step: 'downloading', pct: null, ...bytes },
    { step: 'stopping', bytesDone: null, bytesTotal: null, pct: null },
    { step: 'mounting', bytesDone: null, bytesTotal: null, pct: null },
    { step: 'copying', bytesDone: null, bytesTotal: null, pct: null },
    { step: 'provisioning', bytesDone: null, bytesTotal: null, pct: null },
    { step: 'preparing', bytesDone: null, bytesTotal: null, pct: null },
    { step: 'pulling', pct: null, ...bytes },
    { step: 'containers', bytesDone: null, bytesTotal: null, pct: null },
    { step: 'tor', bytesDone: null, bytesTotal: null, pct: 95 },
    { step: 'waiting', bytesDone: null, bytesTotal: null, pct: null },
    { step: 'ready', bytesDone: null, bytesTotal: null, pct: null },
  ];
  const rows: { id: string; label: string }[] = [];
  for (const detail of steps) {
    for (const pct of [null, 100] as const) {
      rows.push({
        id: `narrate-${detail.step}-${pct === null ? 'unmeasured' : 'pct'}`,
        label: stackDownloadLabel('onionpress', { phase: 'downloading', pct, detail }),
      });
    }
  }
  return rows;
}

/** Run the real splitter so head/detail land exactly as the renderer's would. */
function toRows(cases: NoticeCase[]) {
  return cases.map((c) => {
    const entry: AdvisoryEntry = {
      task: c.id,
      item: c.item ?? null,
      reason: c.reason,
      severity: 'NeedsAction',
      scope: 'Remote',
    };
    const vm = groupNotices([entry])[0];
    return {
      id: c.id,
      reason: vm.reason,
      files: vm.files,
      detail: vm.detail ?? null,
      maxLines: c.maxLines,
    };
  });
}

type Row = ReturnType<typeof toRows>[number];

/**
 * The anchored panel inside its cluster, exactly as the renderer mounts it
 * (renderNotices DOM; preview-surface-geometry.spec.ts is the shape source).
 */
async function mountPanel(page: Page, rows: Row[]): Promise<void> {
  await page.setContent(
    `<!doctype html><html><head><meta charset="utf-8">
     <style>html,body{margin:0;background:#faf8f5}.moss-titlebar{position:relative;height:48px}body{height:720px}</style>
     </head><body>
       <div class="moss-titlebar"><div class="moss-pill-cluster">
         <div class="moss-nav-pill moss-glass-pill"><span class="moss-url-text">site</span></div>
         <div class="moss-progress-panel" data-anchor="nav-pill">
           <div class="moss-status-block">
             <div class="moss-status-line" data-kind="receipt" data-clear="false">
               <span class="moss-status-line__verb" id="receipt-verb"></span>
             </div>
           </div>
           <div class="moss-notices" id="notices"></div>
         </div>
       </div></div>
     </body></html>`,
  );
  for (const content of [tokensCss, primitivesCss, appCss]) {
    await page.addStyleTag({ content });
  }
  await page.addStyleTag({
    content: '*,*::before,*::after{transition:none!important;animation:none!important}',
  });
  await page.evaluate((data) => {
    const rail = document.getElementById('notices')!;
    for (const row of data) {
      const el = document.createElement('div');
      el.className = 'moss-notice';
      el.setAttribute('data-case', row.id);
      const dot = document.createElement('span');
      dot.className = 'moss-severity-dot moss-severity-dot--degraded';
      el.appendChild(dot);
      const reason = document.createElement('span');
      reason.className = 'moss-notice-reason';
      reason.textContent = row.reason;
      el.appendChild(reason);
      if (row.files.length > 0) {
        el.appendChild(document.createTextNode(' · '));
        const files = document.createElement('span');
        files.className = 'moss-notice-files';
        for (const f of row.files) {
          const btn = document.createElement('button');
          btn.type = 'button';
          btn.className = 'moss-link--subtle moss-notice-file';
          btn.textContent = f;
          files.appendChild(btn);
        }
        el.appendChild(files);
      }
      if (row.detail) {
        const details = document.createElement('details');
        details.className = 'moss-notice-detail';
        const summary = document.createElement('summary');
        summary.className = 'moss-notice-detail-toggle';
        summary.textContent = 'Details';
        details.appendChild(summary);
        const content = document.createElement('span');
        content.className = 'moss-notice-detail-content';
        content.textContent = row.detail;
        details.appendChild(content);
        el.appendChild(details);
      }
      rail.appendChild(el);
    }
  }, rows);
}

/**
 * The panel's TASK list, mounted with the renderer's own row DOM
 * (`buildTaskContent`). `data-narrate` is the marker a stage-sentence row
 * carries; without it `.moss-progress-task-label` is `nowrap` + ellipsis and a
 * label like "OnionPress (installing… 45%) — Waiting for Tor to bootstrap" is
 * cut at the channel name, throwing away the half that IS the narration.
 */
async function mountNarrationTasks(
  page: Page,
  rows: { id: string; label: string }[],
): Promise<void> {
  await mountPanel(page, []);
  await page.evaluate((data) => {
    const panel = document.querySelector('.moss-progress-panel')!;
    const list = document.createElement('div');
    list.className = 'moss-progress-task-list';
    for (const row of data) {
      const el = document.createElement('div');
      el.className = 'moss-progress-task';
      el.setAttribute('data-task-id', row.id);
      el.setAttribute('data-narrate', '');
      const info = document.createElement('div');
      info.className = 'moss-progress-task-info';
      const label = document.createElement('span');
      label.className = 'moss-progress-task-label';
      label.textContent = row.label;
      info.appendChild(label);
      el.appendChild(info);
      list.appendChild(el);
    }
    panel.insertBefore(list, document.getElementById('notices'));
  }, rows);
}

interface RowFit {
  id: string;
  clippedX: boolean;
  clippedY: boolean;
  insidePanel: boolean;
  lines: number;
}

async function measureRows(page: Page): Promise<RowFit[]> {
  return page.evaluate(() => {
    const panel = document.querySelector('.moss-progress-panel')! as HTMLElement;
    const pr = panel.getBoundingClientRect();
    return [...document.querySelectorAll('.moss-notice')].map((rowEl) => {
      const reason = rowEl.querySelector('.moss-notice-reason') as HTMLElement;
      const rr = reason.getBoundingClientRect();
      const lineHeight = parseFloat(getComputedStyle(reason).lineHeight);
      return {
        id: rowEl.getAttribute('data-case') || '',
        clippedX: reason.scrollWidth > reason.clientWidth + 1,
        clippedY: reason.scrollHeight > reason.clientHeight + 1,
        insidePanel: rr.right <= pr.right + 1 && rr.left >= pr.left - 1,
        lines: Math.round(rr.height / lineHeight),
      };
    });
  });
}

for (const vp of VIEWPORTS) {
  for (const locale of LOCALES) {
    test.describe(`${vp.name} / ${locale}`, () => {
      test.use({ viewport: { width: vp.width, height: vp.height } });

      test('every rail string is wholly visible at rest, within its line budget', async ({ page }) => {
        const rows = toRows(noticeCases(locale));
        await mountPanel(page, rows);
        const fits = await measureRows(page);
        expect(fits.map((f) => f.id)).toEqual(rows.map((r) => r.id));
        for (const [i, fit] of fits.entries()) {
          expect.soft(fit.clippedX, `[${fit.id}] head clipped horizontally`).toBe(false);
          expect.soft(fit.clippedY, `[${fit.id}] head clipped vertically`).toBe(false);
          expect.soft(fit.insidePanel, `[${fit.id}] head inside the panel`).toBe(true);
          expect
            .soft(fit.lines, `[${fit.id}] resting lines over budget`)
            .toBeLessThanOrEqual(rows[i].maxLines);
        }
        expect(test.info().errors).toHaveLength(0);
      });

      /**
       * The install narration, which is the whole point of the row: a stage
       * sentence the user reads while a stack installs. During a real OnionPress install
       * the advisory once said nothing, partly because of this label. `.moss-progress-task-label` is `nowrap` +
       * `text-overflow: ellipsis`, so "OnionPress (installing… 45%) — Waiting
       * for Tor to bootstrap" clipped at the channel name and the stage — the
       * only part that changes, and the only part worth reading — was elided.
       *
       * Same instrument as the rail above, same budget: whole at rest, ≤3
       * resting lines so the task list cannot become a wall of text.
       */
      test('every install stage sentence is wholly visible at rest, within 3 lines', async ({ page }) => {
        const rows = narrationLabels(locale);
        await mountNarrationTasks(page, rows);
        const fits = await page.evaluate(() => {
          const panel = document.querySelector('.moss-progress-panel')! as HTMLElement;
          const pr = panel.getBoundingClientRect();
          return [...document.querySelectorAll('.moss-progress-task')].map((rowEl) => {
            const el = rowEl.querySelector('.moss-progress-task-label') as HTMLElement;
            const r = el.getBoundingClientRect();
            return {
              id: rowEl.getAttribute('data-task-id') || '',
              clippedX: el.scrollWidth > el.clientWidth + 1,
              clippedY: el.scrollHeight > el.clientHeight + 1,
              insidePanel: r.right <= pr.right + 1 && r.left >= pr.left - 1,
              lines: Math.round(r.height / parseFloat(getComputedStyle(el).lineHeight)),
            };
          });
        });
        expect(fits.map((f) => f.id)).toEqual(rows.map((r) => r.id));
        for (const fit of fits) {
          expect.soft(fit.clippedX, `[${fit.id}] stage clipped horizontally`).toBe(false);
          expect.soft(fit.clippedY, `[${fit.id}] stage clipped vertically`).toBe(false);
          expect.soft(fit.insidePanel, `[${fit.id}] stage inside the panel`).toBe(true);
          expect.soft(fit.lines, `[${fit.id}] resting lines over budget`).toBeLessThanOrEqual(3);
        }
        expect(test.info().errors).toHaveLength(0);
      });

      test('the escalated ticker never orphans, and second-ticks cannot move the panel height', async ({ page }) => {
        setLocale(locale);
        // Five consecutive seconds at the escalated rung: same rung, only the
        // digits change. tabular-nums + the NBSP weld mean identical geometry.
        const seconds = [95, 96, 97, 98, 99];
        const reasons = seconds.map((s) => checkingReason(s, null));
        await mountPanel(page, toRows([{ id: 'tick', reason: reasons[0], maxLines: 3 }]));
        const heights: number[] = [];
        let tickerDetached = false;
        for (const reason of reasons) {
          const m = await page.evaluate((text) => {
            const el = document.querySelector('.moss-notice-reason') as HTMLElement;
            el.textContent = text;
            const rect = el.getBoundingClientRect();
            // The ticker is welded to the sentence: the LAST text fragment on
            // the last rendered line must be wider than the bare "· m:ss" —
            // i.e. the elapsed shares its line with at least the last word.
            const range = document.createRange();
            range.selectNodeContents(el);
            const lineRects = [...range.getClientRects()];
            const last = lineRects[lineRects.length - 1];
            const tickerAlone = last.width < 60 && lineRects.length > 1;
            return { height: rect.height, tickerAlone };
          }, reason);
          heights.push(m.height);
          tickerDetached ||= m.tickerAlone;
        }
        expect(new Set(heights).size, `heights jittered across seconds: ${heights}`).toBe(1);
        expect(tickerDetached, 'the "· m:ss" ticker rendered alone on its own line').toBe(false);
      });


      test('the cloud progress message wraps without cropping its text', async ({ page }) => {
        setLocale(locale);
        const { text } = computeStageLabel({
          stage: 'materializing', provider: 'Google Drive', downloaded: 1234, total: 4646,
        });
        await mountPanel(page, []);
        const fit = await page.evaluate((message) => {
          const verb = document.getElementById('receipt-verb')!;
          verb.textContent = message;
          const line = verb.closest('.moss-status-line')!;
          line.setAttribute('data-kind', 'running');
          const range = document.createRange();
          range.selectNodeContents(verb);
          const bounds = line.getBoundingClientRect();
          return [...range.getClientRects()].every((rect) =>
            rect.left >= bounds.left - 0.5 && rect.right <= bounds.right + 0.5 &&
            rect.top >= bounds.top - 0.5 && rect.bottom <= bounds.bottom + 0.5);
        }, text);
        expect(fit, `${locale}: progress text cropped by the status line`).toBe(true);
      });
    });
  }

  test.describe(`${vp.name} / expanded cloud notice`, () => {
    test.use({ viewport: { width: vp.width, height: vp.height } });

    test('keeps full Unicode cloud paths reachable inside a short viewport', async ({ page }) => {
      await page.setViewportSize(vp.name === 'narrow'
        ? { width: 400, height: 360 }
        : { width: vp.width, height: 420 });
      await mountPanel(page, toRows([{
        id: 'cloud-unavailable-many',
        reason: 'Couldn’t read 180 files — moss will retry these files. The preview may show older content until they succeed. Examples: a.md, b.md, c.md.',
        maxLines: 4,
      }]));
      await page.evaluate(() => {
        const oldDetail = document.querySelector('.moss-notice-detail');
        const hint = document.createElement('span');
        hint.className = 'moss-notice-cloud-hint';
        hint.textContent = oldDetail?.querySelector('.moss-notice-detail-content')?.textContent ?? '';
        oldDetail?.replaceWith(hint);
        const disclosure = document.createElement('details');
        disclosure.className = 'moss-notice-cloud-files';
        const summary = document.createElement('summary');
        summary.className = 'moss-notice-cloud-files-toggle';
        summary.textContent = 'Show all 180 files';
        disclosure.appendChild(summary);
        const content = document.createElement('div');
        content.className = 'moss-notice-cloud-files-content';
        const list = document.createElement('ul');
        for (let index = 0; index < 180; index++) {
          const item = document.createElement('li');
          item.textContent = `文章/長いフォルダー/${index}-very-long-🌿-chapter-name.md`;
          list.appendChild(item);
        }
        content.appendChild(list);
        disclosure.appendChild(content);
        disclosure.open = true;
        document.querySelector('.moss-notice')!.appendChild(disclosure);
      });

      const before = await page.evaluate(() => {
        const rail = document.querySelector('.moss-notices')! as HTMLElement;
        const panel = document.querySelector('.moss-progress-panel')! as HTMLElement;
        return {
          railBottom: rail.getBoundingClientRect().bottom,
          panelBottom: panel.getBoundingClientRect().bottom,
          viewportBottom: innerHeight,
          overflowY: getComputedStyle(rail).overflowY,
          count: rail.querySelectorAll('.moss-notice-cloud-files li').length,
          overflowX: rail.scrollWidth > rail.clientWidth + 1,
        };
      });
      expect(before.railBottom, 'notice rail extends below viewport').toBeLessThanOrEqual(before.viewportBottom + 1);
      expect(before.panelBottom, 'drawer extends below viewport').toBeLessThanOrEqual(before.viewportBottom + 1);
      expect(['auto', 'scroll']).toContain(before.overflowY);
      expect(before.count).toBe(180);
      expect(before.overflowX).toBe(false);

      await page.screenshot({
        path: test.info().outputPath(
          `moss-cloud-full-list-${test.info().project.name}-${vp.name}-initial.png`,
        ),
      });

      const lastFile = page.locator('.moss-notice-cloud-files li').last();
      await lastFile.scrollIntoViewIfNeeded();
      await expect(lastFile).toBeInViewport();
      await page.screenshot({
        path: test.info().outputPath(
          `moss-cloud-full-list-${test.info().project.name}-${vp.name}.png`,
        ),
      });
    });
  });

  test.describe(`${vp.name} / toast`, () => {
    test.use({ viewport: { width: vp.width === 640 ? 360 : vp.width, height: vp.height } });

    test('the live Ack contains a v3 onion host without overflowing', async ({ page }) => {
      setLocale('en');
      await page.setContent(
        `<!doctype html><html><head><meta charset="utf-8">
         <style>body{margin:0;background:#faf8f5;font-family:-apple-system,system-ui,sans-serif}
         :root{--moss-border-radius:8px;--z-toast:200}</style>
         </head><body><div id="moss-toast-container">
           <div class="moss-toast success" data-test="live">
             <span class="moss-toast-message">${liveTitle()}<a class="moss-toast-action moss-toast-inline-link" href="http://${ONION_HOST}/">${ONION_HOST}</a></span>
             <button class="moss-toast-close" aria-label="Close">✕</button>
           </div>
         </div></body></html>`,
      );
      for (const content of [tokensCss, primitivesCss, toastCss]) {
        await page.addStyleTag({ content });
      }
      const m = await page.evaluate(() => {
        const toast = document.querySelector('.moss-toast') as HTMLElement;
        const msg = toast.querySelector('.moss-toast-message') as HTMLElement;
        const link = toast.querySelector('.moss-toast-inline-link') as HTMLElement;
        const lineHeight = parseFloat(getComputedStyle(msg).lineHeight);
        return {
          overflow: toast.scrollWidth > toast.clientWidth + 1,
          linkRight: link.getBoundingClientRect().right,
          msgRight: msg.getBoundingClientRect().right,
          linkHeight: link.getBoundingClientRect().height,
          lineHeight,
          viewportRight: document.documentElement.clientWidth,
          toastRight: toast.getBoundingClientRect().right,
        };
      });
      expect.soft(m.overflow, 'toast scrolls horizontally').toBe(false);
      expect.soft(m.linkRight, 'host link past the message column').toBeLessThanOrEqual(m.msgRight + 1);
      expect.soft(m.toastRight, 'toast past the viewport').toBeLessThanOrEqual(m.viewportRight + 1);
      // nowrap holds: the label never breaks onto two lines — it elides instead.
      expect.soft(m.linkHeight, 'host label broke across lines').toBeLessThanOrEqual(m.lineHeight + 1);
      expect(test.info().errors).toHaveLength(0);
    });
  });
}
