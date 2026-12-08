import { expect, type Page } from '@playwright/test';
import type { TemplateMeta } from '@symbiosis-lab/moss-ui';
import type { ScrapeResult } from '../../../../app/bindings';
import { readFileSync } from 'node:fs';
import { SHEETS, bundleHarness } from './mount-file-tree';

/**
 * Serve the create-menu harness into a page: the branch's real stylesheets
 * plus a bundle of the SHIPPED FileTree controller and CreateFlow, mounted in
 * the real `.nav-right` chrome (create-menu-harness.ts).
 *
 * Bundled through mount-file-tree.ts's stub plugin: the Tauri boundary is the
 * same recording `commands` proxy, so a gate reads `window.__calls` to see
 * that a menu item reached the host. The only fixture this mount adds is the
 * template list the proxy answers `listTemplates` with.
 */

export interface MountCreateMenuOptions {
  /**
   * What `commands.listTemplates()` answers. Default none — the menu as a
   * fresh site sees it.
   */
  templates?: TemplateMeta[];
  /**
   * The action panel's width. The editor webview IS the panel, so this is
   * the viewport width — the edge the right-aligned menu is pinned against.
   */
  width?: number;
  /** The panel's height, for the gates that need a short one — set here,
   *  before the mount, because a resize AFTER it drops the page's focus in
   *  Chromium and every focus assertion afterwards reads inactive. */
  height?: number;
  /** False mounts a loose document's folder (document mode): no site, so no template store. */
  site?: boolean;
  /** What `commands.startNativeImportTask()` answers: the pages an import wrote and the pages the folder had. */
  imported?: Pick<ScrapeResult, 'total_pages' | 'kept_pages'>;
}

// style.css @imports the toast sheet, and SHEETS strips imports.
const TOAST_SHEET = readFileSync(
  new URL('../../../../node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/toast.css', import.meta.url), 'utf8');

export async function mountCreateMenu(page: Page, opts: MountCreateMenuOptions = {}): Promise<void> {
  const width = opts.width ?? 320;
  await page.setViewportSize({ width, height: opts.height ?? 600 });
  await page.setContent(
    '<!doctype html><html><head><meta charset="utf-8">' +
      '<style>html,body{margin:0;height:100%}#moss-tree-root{height:220px}</style>' +
      '</head><body></body></html>',
  );
  await page.evaluate(([templates, site, imported]) => {
    (window as unknown as { __templates: unknown; __site: boolean }).__templates = templates;
    (window as unknown as { __site: boolean }).__site = site as boolean;
    (window as unknown as { __imported: unknown }).__imported =
      imported && { success: true, failed_pages: 0, error: null, ...imported };
  }, [opts.templates ?? [], opts.site ?? true, opts.imported ?? null] as const);
  for (const content of [...SHEETS, TOAST_SHEET]) await page.addStyleTag({ content });
  await page.addScriptTag({ content: await bundleHarness('create-menu-harness.ts') });
  await expect(page.locator('body[data-create-ready]')).toHaveCount(1);
}
