// list-file.ts — what a file in the lists folder adds to the CSV view: marks on rows that
// are not addresses, the people count, the pages the list is for, and the way to give a
// headerless list its header. The address rule is the engine's; this only draws its answer.

import type { Report } from '../../../engine.generated';
import type { CsvMark } from '../cm-csv';
import type { CsvEditor } from '../csv-view';
import { t } from '../../i18n/index';
import { pastedAddresses } from './paste-addresses';

const EXAMPLE = 'name@example.org';

export interface ListFileApi {
  /** The engine's reading of `text`; null when it could not be read. */
  check(text: string): Promise<Report | null>;
  /** Source paths of the pages the list is for. */
  pagesOf(key: string): Promise<string[]>;
  openPage(path: string): void;
}

export interface ListFileOptions {
  csv: CsvEditor;
  text: () => string;
  /** Insert `text` at a document offset: one step of the editor's history. */
  insertAt: (at: number, text: string) => void;
  api: ListFileApi;
  /** The list's key, to find its pages. */
  key: string;
  debounceMs?: number;
}

export interface ListFile {
  /** The text changed: read it again shortly. */
  changed(): void;
  destroy(): void;
}

const BOM = '﻿';

export function marksOf(report: Report): CsvMark[] {
  return report.rows.map((r) => r.reason === 'repeat'
    ? { row: r.row, level: 'dim', message: t('lists.repeat', { n: r.repeatOf ?? 0 }) }
    : { row: r.row, level: 'warn', message: t('lists.not_address') });
}

const unusableKey = { 'no-email-column': 'lists.no_email_column', 'too-many-rows': 'lists.over_cap', 'too-large': 'lists.over_cap' } as const;

function part(text: string, className?: string): HTMLElement {
  const el = document.createElement('span');
  if (className) el.className = className;
  el.textContent = text;
  return el;
}

/** The pages a list is for, by name, each a link to the page. */
export function pageLinks(pages: string[], open: (path: string) => void): HTMLElement {
  const links = part('', 'moss-list-pages');
  pages.forEach((path, i) => {
    if (i > 0) links.append(', ');
    const a = document.createElement('a');
    a.href = '#';
    a.dataset.page = path;
    a.textContent = path.replace(/\.md$/i, '').replace(/\/index$/, '');
    a.addEventListener('click', (e) => { e.preventDefault(); open(path); });
    links.appendChild(a);
  });
  return links;
}

function summaryOf(report: Report, pages: string[], o: ListFileOptions): Node {
  const root = document.createElement('span');
  const bits: Node[] = [];
  if (report.unusable) bits.push(part(t(unusableKey[report.unusable]), 'moss-list-unusable'));
  else bits.push(part(report.people === 1 ? t('lists.person_one') : t('lists.people', { n: report.people })));
  const skipped = report.rows.filter((r) => r.reason === 'not-address').length;
  if (skipped > 0) bits.push(part(skipped === 1 ? t('lists.skipped_one') : t('lists.skipped', { n: skipped })));
  if (report.header === 'absent') {
    const add = document.createElement('button');
    add.type = 'button';
    add.className = 'moss-list-action';
    add.dataset.action = 'add-header';
    add.textContent = t('lists.add_header');
    add.addEventListener('click', () => {
      const text = o.text();
      o.insertAt(text.startsWith(BOM) ? 1 : 0, 'email\n');
    });
    const wrap = part(`${t('lists.no_header')} · `);
    wrap.appendChild(add);
    bits.push(wrap);
  }
  if (pages.length > 0) bits.push(pageLinks(pages, o.api.openPage));
  bits.forEach((b, i) => { if (i > 0) root.append(' · '); root.appendChild(b); });
  return root;
}

export function attachListFile(o: ListFileOptions): ListFile {
  let pages: string[] = [];
  let latest = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let destroyed = false;

  async function check(): Promise<void> {
    const mine = ++latest;
    const report = await o.api.check(o.text());
    if (destroyed || mine !== latest) return;
    o.csv.setMarks(report ? marksOf(report) : []);
    o.csv.setSummary(report ? summaryOf(report, pages, o) : null);
  }

  o.csv.setPasteRows(pastedAddresses);
  o.csv.setPlaceholder(EXAMPLE);
  void o.api.pagesOf(o.key).catch(() => [] as string[]).then((p) => { pages = p; void check(); });

  return {
    changed: () => {
      clearTimeout(timer);
      timer = setTimeout(() => void check(), o.debounceMs ?? 200);
    },
    destroy: () => { destroyed = true; clearTimeout(timer); },
  };
}
