/**
 * Browser harness for the deploy upload readout.
 *
 * Mounts the progress panel's status BLOCK exactly as
 * `progress-panel-renderer.ts` builds it — headline (`verb` + right-anchored,
 * aria-hidden `count`), detail row (filename + rate), condition line — inside a
 * nav-pill anchored `.moss-progress-panel`, and fills the slots from the REAL
 * `formatSizePair` / `formatRate` / `splitFilePath`.
 *
 * The vitest suite asserts the strings. What it cannot assert is pixels: U+2007
 * only holds a column if the font says its advance equals a digit's, and which
 * of five children ellipsizes when 264px isn't enough is a layout fact, not a
 * string fact. That question is the whole reason for the ledger — a single row lets the two incompressible children
 * take everything and truncate the rest.
 */

import {
  formatSizePair,
  formatRate,
} from "@symbiosis-lab/moss-ui/ui/preview/progress/upload-format";
import { splitFilePath } from "@symbiosis-lab/moss-ui/ui/preview/progress/upload-file";

interface Ledger {
  block: HTMLElement;
  line: HTMLElement;
  count: HTMLElement;
  detail: HTMLElement;
  file: HTMLElement;
  rate: HTMLElement;
  condition: HTMLElement;
}

interface UploadHarnessApi {
  /** Render one tick of the full ledger. */
  render(
    done: number,
    total: number,
    bytesPerSec: number | null,
    file?: string,
  ): Ledger;
  /** Set the panel width, to check the 280px (<700px viewport) rung too. */
  setWidth(px: number): void;
  /** A column of representative ticks, for the screenshot. */
  renderAll(): void;
}

declare global {
  interface Window {
    uploadHarness: UploadHarnessApi;
  }
}

const CONDITION = 'Rebuild paused until upload finishes';
const FILE = 'assets/video/harvest-timelapse.mp4';

function panel(): HTMLElement {
  const p = document.createElement('div');
  p.className = 'moss-progress-panel';
  p.dataset.anchor = 'nav-pill';
  // The real panel is absolutely positioned inside the pill cluster; static
  // here so several can be stacked for a screenshot. Width, padding, glass and
  // type all stay exactly as shipped.
  p.style.position = 'static';
  p.style.margin = '12px auto';
  p.style.transform = 'none';
  p.style.translate = 'none';
  return p;
}

function span(cls: string, text: string): HTMLSpanElement {
  const el = document.createElement('span');
  el.className = cls;
  el.textContent = text;
  return el;
}

function ledger(
  verbText: string,
  countText: string,
  filePath: string | null,
  rateText: string | null,
): Ledger {
  const block = document.createElement('div');
  block.className = 'moss-status-block moss-status-block--ledger';

  const line = document.createElement('div');
  line.className = 'moss-status-line';
  line.setAttribute('data-kind', 'running');
  line.setAttribute('aria-atomic', 'true');
  line.setAttribute('role', 'status');
  line.setAttribute('aria-live', 'polite');
  line.appendChild(span('moss-status-line__verb', verbText));
  const count = span('moss-status-line__count', countText);
  count.setAttribute('aria-hidden', 'true');
  line.appendChild(count);
  block.appendChild(line);

  const detail = document.createElement('div');
  detail.className = 'moss-status-detail';
  detail.setAttribute('aria-hidden', 'true');
  const file = span('moss-status-detail__file', '');
  if (filePath != null) {
    const parts = splitFilePath(filePath);
    file.append(
      span('moss-status-detail__dir', parts.dir),
      span('moss-status-detail__base', parts.base),
    );
    detail.appendChild(file);
  }
  const rate = span('moss-status-detail__rate', rateText ?? '');
  if (rateText != null) detail.appendChild(rate);
  block.appendChild(detail);

  const condition = document.createElement('div');
  condition.className = 'moss-status-condition';
  condition.textContent = CONDITION;
  block.appendChild(condition);

  return { block, line, count, detail, file, rate, condition };
}

window.uploadHarness = {
  render(done, total, bytesPerSec, file = FILE) {
    document.body.textContent = '';
    const p = panel();
    const parts = ledger(
      'Uploading…',
      formatSizePair(done, total),
      file || null,
      formatRate(bytesPerSec),
    );
    p.appendChild(parts.block);
    document.body.appendChild(p);
    return parts;
  },
  setWidth(px) {
    const p = document.querySelector('.moss-progress-panel') as HTMLElement | null;
    if (p) p.style.width = `${px}px`;
  },
  renderAll() {
    document.body.textContent = '';
    const ticks: [number, number, number | null][] = [
      [0, 1.85e9, null],
      [4.1e6, 58e6, 2.1e6],
      [12.4e6, 58e6, 9.9e6],
      [12.4e6, 58e6, 10.0e6],
      [58e6, 58e6, 2.1e6],
      [412e3, 880e3, 640e3],
      [420e6, 1.85e9, 12.4e6],
    ];
    for (const [done, total, rate] of ticks) {
      const p = panel();
      p.appendChild(
        ledger('Uploading…', formatSizePair(done, total), FILE, formatRate(rate)).block,
      );
      document.body.appendChild(p);
    }
  },
};
