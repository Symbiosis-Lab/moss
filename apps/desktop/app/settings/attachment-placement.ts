/**
 * Where a dropped image lands — the Site-settings preview's copy of the rule.
 *
 * Rust owns the real placement: `attachment_dir_for_page` in
 * ../../crates/moss-desktop/src/editor/attachments.rs decides the folder at store time. This
 * module exists only so the settings row can show the user, on every
 * keystroke, the folder their typing would produce — asking the backend per
 * keystroke would mean an IPC round-trip per character, and the one backend
 * function that already resolves a folder (`resolve_attachment_dir`) CREATES
 * it with `create_dir_all`, so calling it from a preview would litter the
 * user's site with directories as they type.
 *
 * Two implementations of one rule can drift, so they are pinned to one file:
 * tests/fixtures/attachment-placement.vectors.json, read directly by this
 * module's test AND by crates/moss-core/src/attachment_tests.rs. Change the
 * rule in either language and the other language's test goes red.
 *
 * Encoding (one stored string, three meanings):
 *   ""       → next to the page
 *   "./NAME" → a subfolder of the page's own folder
 *   "NAME"   → a folder relative to the site root
 */

import { isMarkdownFile } from '@symbiosis-lab/moss-ui/ui/editor/file-types';

/** Which of the three placements a stored value means. */
export type AttachmentMode = 'page' | 'beside' | 'root';

/** Why a folder value was refused. Mirrors the two Rust rejections. */
export type AttachmentFolderError = 'absolute' | 'dotdot';

/** The image name used in the example line. Any name would do; a stable one
 *  keeps the line from twitching while the user reads it. */
export const EXAMPLE_IMAGE_NAME = 'photo.png';

/** The sample page used when nothing is open in the editor. */
export const EXAMPLE_PAGE_PATH = 'posts/on-gardens.md';

/**
 * Project-relative folder (forward slashes, no trailing slash, `''` = site
 * root) where an image dropped into `pageRel` lands under `raw`.
 *
 * Port of `attachment_dir_for_page`. Keep the two in step via the vectors.
 */
export function attachmentDirForPage(raw: string, pageRel: string): string {
  const cut = pageRel.lastIndexOf('/');
  const pageDir = cut === -1 ? '' : pageRel.slice(0, cut);

  const value = raw.trim().replace(/\/+$/, '');
  if (value === '' || value === '.') return pageDir;

  if (value.startsWith('./')) {
    // Subfolder of the page's own folder — the stored value reads exactly
    // like the path it produces from the page's point of view.
    const rest = value.slice(2).replace(/^\/+/, '').replace(/\/+$/, '');
    if (rest === '') return pageDir;
    return pageDir === '' ? rest : `${pageDir}/${rest}`;
  }

  // Bare relative value: a folder relative to the site root.
  return value;
}

/**
 * Reject values that would escape the site: absolute paths and any `..`
 * component. Port of `validate_attachment_folder` — the backend stays
 * authoritative (it validates again before writing), this only makes the
 * refusal instant instead of a round-trip away.
 */
export function validateAttachmentFolder(raw: string): AttachmentFolderError | null {
  if (raw.startsWith('/') || raw.startsWith('\\')) return 'absolute';
  // Windows drive prefix on every platform — config.toml travels between
  // machines. Rust reads BYTE 1, so compare bytes: a non-ASCII first
  // character occupies more than one, and a UTF-16 index would disagree.
  if (new TextEncoder().encode(raw)[1] === 0x3a /* ':' */) return 'absolute';
  if (raw.split(/[/\\]/).some((c) => c === '..')) return 'dotdot';
  return null;
}

/** Which placement a stored value means. */
export function modeForRawValue(raw: string): AttachmentMode {
  if (raw === '') return 'page';
  return raw.startsWith('./') ? 'beside' : 'root';
}

/**
 * The folder name inside a stored value, or `''` when the value carries none.
 * `./assets` and `assets` both name the folder `assets` — which is what lets
 * the settings row carry a typed name across the two options unchanged.
 */
export function folderNameFromRaw(raw: string): string {
  return raw.startsWith('./') ? raw.slice(2) : raw;
}

/** The value to store for a placement + folder name. */
export function composeAttachmentFolder(mode: AttachmentMode, name: string): string {
  if (mode === 'page') return '';
  const trimmed = name.trim();
  return mode === 'beside' ? `./${trimmed}` : trimmed;
}

/**
 * Which page the example line should talk about: the one the user has open,
 * as a site-relative path, or a stand-in when there is none or the preview is
 * on a file that takes no attachments (a PDF, a picture).
 *
 * An absolute path from outside this site is discarded rather than shown —
 * the line's whole job is to be true, and a page moss is not building would
 * make it a guess.
 */
export function samplePagePath(
  openPath: string | null | undefined,
  projectRoot: string
): string {
  if (!openPath || !isMarkdownFile(openPath)) return EXAMPLE_PAGE_PATH;
  const page = openPath.replace(/\\/g, '/');
  if (!page.startsWith('/')) return page === '' ? EXAMPLE_PAGE_PATH : page;
  const root = projectRoot.replace(/\\/g, '/').replace(/\/+$/, '');
  if (root !== '' && page.startsWith(`${root}/`)) return page.slice(root.length + 1);
  return EXAMPLE_PAGE_PATH;
}

/**
 * The example line: `posts/on-gardens.md → posts/assets/photo.png`.
 * A description of what the current setting would do, computed from the same
 * rule the build uses.
 */
export function attachmentExampleLine(raw: string, pageRel: string): string {
  const dir = attachmentDirForPage(raw, pageRel);
  const target = dir === '' ? EXAMPLE_IMAGE_NAME : `${dir}/${EXAMPLE_IMAGE_NAME}`;
  return `${pageRel} → ${target}`;
}
