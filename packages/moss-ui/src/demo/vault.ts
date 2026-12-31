/**
 * The folder the docs demo edits: files, folders, templates and one page's
 * versions, held in memory and lost with the page. It answers with the shapes
 * the engine's commands answer with, so the editor runs unchanged.
 *
 * Left out on purpose: a rename or a move rewrites no links, and a delete
 * finds no references. Frontmatter is one `key: value` per line, no nesting.
 */
import { isHttpUrl } from '../ui/shared/url-scheme';
import { folderHomeTakeover } from '../ui/editor/session/node-class';
import type {
  DirEntry, EditorFileInfo, EditorReferenceResolution, EngineResult, HeadingState, JsonValue, PagePosition, PageSource, ParsedFrontmatter,
  PickedRef, RenameRefsSummary, ResolvedAsset, RestoreReport, SaveResult, TemplateMeta, TreeNode, UndoResult,
  VersionContent, VersionList, VersionRow, VersionScope, WikilinkCompletion,
} from '@symbiosis-lab/moss-ui';

const ok = <T>(data: T): EngineResult<T> => ({ status: "ok", data });
const err = <T>(error: string): EngineResult<T> => ({ status: "error", error });

/** File names that are a folder's home page, the first found winning. */
const INDEX_STEMS = ["index", "readme", "_index", "main"];

function parentOf(path: string): string {
  const idx = path.lastIndexOf("/");
  return idx <= 0 ? "/" : path.slice(0, idx);
}

function baseName(path: string): string {
  const idx = path.lastIndexOf("/");
  return idx === -1 ? path : path.slice(idx + 1);
}

function join(dir: string, name: string): string {
  return dir.endsWith("/") ? `${dir}${name}` : `${dir}/${name}`;
}

function stem(name: string): string {
  const idx = name.lastIndexOf(".");
  return idx <= 0 ? name : name.slice(0, idx);
}

/** A name as an address has it. */
const slug = (name: string): string => name.toLowerCase().replaceAll(" ", "-");

/** Whether a file's name makes it its folder's own page (crates/moss-core/src/home.rs, is_home_file). */
const isHomeName = (path: string, folderName: string): boolean => {
  const name = slug(stem(baseName(path)));
  return INDEX_STEMS.includes(name) || name === slug(folderName);
};

/** The last part of the name, so no name reaches another folder. */
function sanitizeName(raw: string): string {
  const base = raw.split("/").pop()!.split("\\").pop()!.trim();
  return base || "untitled";
}

function withMdExt(name: string): string {
  return /\.[^./]+$/.test(name) ? name : `${name}.md`;
}

/** `base`, or the first free of `base-2`, `base-3`, …, the number before the extension. */
function withCollisionSuffix(taken: (candidate: string) => boolean, base: string): string {
  if (!taken(base)) return base;
  const dot = base.lastIndexOf(".");
  const head = dot > 0 ? base.slice(0, dot) : base;
  const ext = dot > 0 ? base.slice(dot) : "";
  for (let n = 2; n < 1000; n++) {
    const candidate = `${head}-${n}${ext}`;
    if (!taken(candidate)) return candidate;
  }
  throw new Error(`too many collisions on ${base}`);
}

function todayIso(now: Date = new Date()): string {
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, "0");
  const d = String(now.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

/** A page made from a template keeps its settings but not its name, and takes today's date. */
function fromTemplate(fm: Record<string, JsonValue>, today: string): Record<string, JsonValue> {
  const { title: _title, ...rest } = fm;
  return "date" in rest ? { ...rest, date: today } : rest;
}

function parseScalar(raw: string): JsonValue {
  const v = raw.trim();
  if (v === "true") return true;
  if (v === "false") return false;
  if (/^-?\d+(\.\d+)?$/.test(v)) return Number(v);
  if (v.length >= 2 && v.startsWith('"') && v.endsWith('"')) {
    return v.slice(1, -1).replace(/\\"/g, '"').replace(/\\\\/g, "\\");
  }
  if (v.length >= 2 && v.startsWith("'") && v.endsWith("'")) {
    return v.slice(1, -1).replace(/''/g, "'");
  }
  return v;
}

export function parseFlatFrontmatter(raw: string): Pick<ParsedFrontmatter, 'body' | 'has_frontmatter'> & { frontmatter: Record<string, JsonValue> } {
  const lines = raw.split("\n");
  if (lines[0] !== "---") return { frontmatter: {}, body: raw, has_frontmatter: false };
  const closeAt = lines.indexOf("---", 1);
  if (closeAt === -1) return { frontmatter: {}, body: raw, has_frontmatter: false };
  const frontmatter: Record<string, JsonValue> = {};
  for (const line of lines.slice(1, closeAt)) {
    if (!line.trim()) continue;
    const colon = line.indexOf(":");
    if (colon === -1) continue;
    frontmatter[line.slice(0, colon).trim()] = parseScalar(line.slice(colon + 1));
  }
  const body = lines.slice(closeAt + 1).join("\n").replace(/^\n/, "");
  return { frontmatter, body, has_frontmatter: true };
}

interface FileRecord {
  frontmatter: Record<string, JsonValue>;
  body: string;
  mtime: number;
}

interface TemplateRecord {
  id: string;
  name: string;
  kind: "page" | "folder";
  created_at: string;
  frontmatter: Record<string, JsonValue>;
  body: string;
}

/** A picture in the folder: its file name at the root, and what the engine would measure. */
export interface Picture { name: string; width: number; height: number; size: number }

type Moved = RenameRefsSummary["moved"][number];

export class Vault {
  private files = new Map<string, FileRecord>();
  private pictures: Picture[] = [];
  private dirs = new Map<string, number>(); // abs path -> mtime, root included
  private templates = new Map<string, TemplateRecord>();
  private mtimeCounter = 1_790_000_000;
  private templateSeq = 0;
  private undoStore = new Map<string, Moved[]>();
  private undoSeq = 0;

  constructor(readonly root: string, readonly rootName: string, readonly lang: string) {
    this.dirs.set(root, this.touch());
  }

  private touch(): number {
    return this.mtimeCounter++;
  }

  private ensureDir(abs: string): void {
    if (this.dirs.has(abs)) return;
    this.ensureDir(parentOf(abs));
    this.dirs.set(abs, this.touch());
  }

  private exists(abs: string): boolean {
    return this.files.has(abs) || this.dirs.has(abs);
  }

  seedFile(relPath: string, frontmatter: Record<string, JsonValue>, body: string): void {
    const abs = join(this.root, relPath);
    this.ensureDir(parentOf(abs));
    this.files.set(abs, { frontmatter, body, mtime: this.touch() });
  }

  seedPictures(pictures: Picture[]): void {
    this.pictures = pictures;
  }

  private directChildren(dirAbs: string): { dirs: string[]; files: string[] } {
    const dirs: string[] = [];
    const files: string[] = [];
    for (const d of this.dirs.keys()) if (d !== dirAbs && parentOf(d) === dirAbs) dirs.push(d);
    for (const f of this.files.keys()) if (parentOf(f) === dirAbs) files.push(f);
    const byMtimeDesc = (a: string, b: string) => this.mtimeOf(b) - this.mtimeOf(a);
    dirs.sort(byMtimeDesc);
    files.sort(byMtimeDesc);
    return { dirs, files };
  }

  private mtimeOf(abs: string): number {
    return this.files.get(abs)?.mtime ?? this.dirs.get(abs) ?? 0;
  }

  /** The engine's election (crates/moss-core/src/home.rs): the page marked `home: true`, else an index page, else the one
   *  named as its folder, else the first by name, which the root does not take: there the app offers to create a home page. */
  private homeOf(dirAbs: string, folderName: string): string | null {
    const { files } = this.directChildren(dirAbs);
    if (files.length === 0) return null;
    for (const f of files) if (this.files.get(f)!.frontmatter.home === true) return f;
    for (const name of INDEX_STEMS) {
      const index = files.find((f) => stem(baseName(f)).toLowerCase() === name);
      if (index) return index;
    }
    const selfNamed = files.find((f) => isHomeName(f, folderName));
    if (selfNamed) return selfNamed;
    if (dirAbs === this.root) return null;
    return [...files].sort((a, b) => baseName(a).localeCompare(baseName(b)))[0];
  }

  private buildNode(abs: string, name: string): TreeNode {
    if (!this.dirs.has(abs)) {
      const rec = this.files.get(abs)!;
      return {
        name, path: abs, is_dir: false, modified: rec.mtime,
        publish_date: null, date_source: "none", is_home: false,
        file_id: null, children: null, hidden: 0,
      };
    }
    const { dirs, files } = this.directChildren(abs);
    const homeAbs = this.homeOf(abs, name);
    const dirNodes = dirs.map((d) => this.buildNode(d, baseName(d)));
    const fileNodes = files.map((f) => {
      const node = this.buildNode(f, baseName(f));
      node.is_home = f === homeAbs;
      return node;
    });
    const children = this.inSiteOrder([...dirNodes, ...fileNodes]);
    const modified = children.length > 0
      ? Math.max(...children.map((c) => c.modified ?? 0))
      : this.dirs.get(abs)!;
    return {
      name, path: abs, is_dir: true, modified,
      publish_date: null, date_source: "none", is_home: false,
      file_id: null, children, hidden: 0,
    };
  }

  /** The site's own order, as the app's tree lists a folder (crates/moss-core/src/source_edit/tree.rs): the home page,
   *  then the pages and folders, newest first where half the pages have a date, else by title. */
  private inSiteOrder(nodes: TreeNode[]): TreeNode[] {
    const facts = new Map(nodes.map((node) => {
      const page = node.is_dir ? node.children!.find((c) => c.is_home)?.path : node.path;
      const fm = page ? this.files.get(page)!.frontmatter : {};
      return [node, { date: typeof fm.date === "string" ? fm.date : "", label: typeof fm.title === "string" ? fm.title : node.name }];
    }));
    const pages = nodes.filter((node) => !node.is_dir && !node.is_home);
    const dated = pages.filter((node) => facts.get(node)!.date).length;
    const byDate = dated > 0 && dated * 2 >= pages.length;
    return nodes.sort((a, b) => {
      const [x, y] = [facts.get(a)!, facts.get(b)!];
      return Number(b.is_home) - Number(a.is_home) || (byDate ? y.date.localeCompare(x.date) : 0) || x.label.localeCompare(y.label);
    });
  }

  /** Every page as its file's text, keyed by its path inside the folder: what the page preview renders. */
  texts(): Record<string, string> {
    const at = this.root.length + 1;
    const out: Record<string, string> = {};
    for (const [abs, { frontmatter, body }] of this.files) {
      const fields = Object.entries(frontmatter).map(([key, value]) => `${key}: ${JSON.stringify(value)}\n`).join("");
      out[abs.slice(at)] = fields ? `---\n${fields}---\n\n${body}` : body;
    }
    return out;
  }

  listTree(): EngineResult<TreeNode> {
    return ok(this.buildNode(this.root, this.rootName));
  }

  listDirectory(path: string): EngineResult<DirEntry[]> {
    if (!this.dirs.has(path)) return err(`Not a directory: ${path}`);
    const { dirs, files } = this.directChildren(path);
    const toEntry = (abs: string, isDir: boolean): DirEntry => ({
      name: baseName(abs), path: abs, is_dir: isDir,
      modified: this.mtimeOf(abs), file_id: null,
    });
    return ok([...dirs.map((d) => toEntry(d, true)), ...files.map((f) => toEntry(f, false))]);
  }

  parseFrontmatter(filePath: string): EngineResult<ParsedFrontmatter> {
    const rec = this.files.get(filePath);
    if (!rec) return err(`No such file: ${filePath}`);
    return ok({ hash: String(rec.mtime), frontmatter: rec.frontmatter, body: rec.body, has_frontmatter: true });
  }

  saveEditorContent(filePath: string, frontmatter: JsonValue, body: string): EngineResult<SaveResult> {
    const fm = (frontmatter && typeof frontmatter === "object" && !Array.isArray(frontmatter))
      ? (frontmatter as Record<string, JsonValue>)
      : {};
    this.ensureDir(parentOf(filePath));
    const mtime = this.touch();
    this.files.set(filePath, { frontmatter: fm, body, mtime });
    return ok({ status: "saved", hash: String(mtime) });
  }

  getFileInfo(filePath: string): EngineResult<EditorFileInfo> {
    const rec = this.files.get(filePath);
    if (!rec) return err(`No such file: ${filePath}`);
    const bytes = new TextEncoder().encode(rec.body).length;
    return ok({ size: bytes, modified: new Date(rec.mtime * 1000).toISOString(), width: null, height: null });
  }

  readSourceText(filePath: string): EngineResult<string> {
    const rec = this.files.get(filePath);
    return rec ? ok(rec.body) : err(`No such file: ${filePath}`);
  }

  /** Whether the page is its folder's own, by its marker or its name. */
  private isFolderPage(filePath: string, frontmatter: Record<string, JsonValue>): boolean {
    const parent = parentOf(filePath);
    return frontmatter.home === true || isHomeName(filePath, parent === this.root ? this.rootName : baseName(parent));
  }

  /** The page's `title:`, or its filename when it has none. `title: ""` hides it, and so does being the site's home or
   *  marked `home: true`; a folder's own page shows it unless its text has a heading of its own
   *  (crates/moss-core/src/heading/state.rs, editor_heading). */
  headingState(filePath: string, frontmatter: JsonValue): HeadingState {
    const fm = (frontmatter ?? {}) as Record<string, JsonValue>;
    const { title } = fm;
    const atRoot = parentOf(filePath) === this.root;
    const ownHeading = /^# \S/m.test(this.files.get(filePath)?.body ?? "");
    const shown = !this.isFolderPage(filePath, fm) || (!atRoot && fm.home !== true && !ownHeading);
    if (typeof title === "string") return { visible: shown && title.trim() !== "", text: title, source: "Title" };
    return { visible: shown, text: stem(baseName(filePath)).replace(/[-_]/g, " "), source: "Filename" };
  }

  position(filePath: string): PagePosition {
    const dir = parentOf(filePath);
    if (this.homeOf(dir, baseName(dir)) !== filePath) return "page";
    return dir === this.root ? "home" : "folder";
  }

  /** Where the built site would have this page or folder. */
  urlOf(path: string): string {
    const dir = this.dirs.has(path) || this.position(path) !== "page" ? (this.dirs.has(path) ? path : parentOf(path)) : path;
    return `${slug(dir.slice(this.root.length).replace(/\.md$/, ""))}/`;
  }

  /** The page behind an address; for a folder with none, the home file that would be its page. */
  pageSource(url: string): PageSource {
    const at = (path: string) => this.urlOf(path).replace(/^\/|\/$/g, "");
    const asked = decodeURIComponent(url).replace(/^\/|\/$/g, "");
    const page = [...this.files.keys()].find((f) => at(f) === asked) ?? null;
    const folder = page ? undefined : [...this.dirs.keys()].find((d) => at(d) === asked);
    const name = folder && baseName(folder);
    return {
      source_path: page, is_article: page !== null && this.position(page) === "page",
      takeover: folder && name ? folderHomeTakeover(folder, name) : null,
    };
  }

  sectionFolders(): string[] {
    return [...this.dirs.keys()].filter((d) => d !== this.root).map((d) => d.slice(this.root.length + 1));
  }

  /** The pages and folders whose name holds `prefix`, as `[[` offers them. */
  linkTargets(prefix: string): WikilinkCompletion[] {
    const q = prefix.toLowerCase();
    const pages = [...this.files.keys()].map((f): WikilinkCompletion => ({ insert: stem(baseName(f)), label: stem(baseName(f)), detail: null, kind: "page" }));
    const folders = this.sectionFolders().map((d): WikilinkCompletion => ({ insert: `${d}/`, label: `${d}/`, detail: null, kind: "folder" }));
    return [...pages, ...folders].filter((row) => row.label.toLowerCase().includes(q));
  }

  /** The pictures whose name holds `prefix`, as `![[` offers them. */
  pictureTargets(prefix: string): WikilinkCompletion[] {
    const q = prefix.toLowerCase();
    return this.pictures.filter((p) => p.name.toLowerCase().includes(q)).map((p) => ({ insert: p.name, label: p.name, detail: null, kind: "asset" }));
  }

  resolveAsset(name: string): ResolvedAsset | null {
    const picture = this.pictures.find((p) => p.name === name);
    if (!picture) return null;
    return {
      absolute_path: join(this.root, name), request_url: `/${name}`, mime_type: "image/jpeg", width: picture.width, height: picture.height,
      size_bytes: picture.size, provenance: "literal", rung_widths: [], offers_original: false,
    };
  }

  resolveReference(text: string, isEmbed: boolean): EditorReferenceResolution {
    if (isHttpUrl(text)) {
      return { target: text, is_embed: isEmbed, kind: { kind: "external", data: { url: text } }, resolved: null, url: null, anchor: null, resolved_path: null, message: null, candidates: [] };
    }
    const picture = this.resolveAsset(text);
    if (picture) {
      return { target: text, is_embed: isEmbed, kind: { kind: "image" }, resolved: picture, url: null, anchor: null, resolved_path: text, message: null, candidates: [] };
    }
    const name = text.split("#")[0];
    const page = [...this.files.keys()].find((f) => stem(baseName(f)) === baseName(name)) ?? null;
    return {
      target: text, is_embed: isEmbed,
      kind: page ? (isEmbed ? { kind: "transclusion" } : { kind: "link", data: { anchor: null } }) : { kind: "not-found" },
      resolved: null, url: page && this.urlOf(page), anchor: null, resolved_path: page, message: null, candidates: [],
    };
  }

  createFiles(files: { dir: string; name: string; frontmatter: Record<string, JsonValue> }[]): EngineResult<string[]> {
    const created: string[] = [];
    for (const f of files) {
      const name = withMdExt(sanitizeName(f.name));
      const abs = join(f.dir, name);
      if (this.exists(abs)) return err(`'${name}' already exists`);
      this.ensureDir(f.dir);
      this.files.set(abs, { frontmatter: f.frontmatter, body: "", mtime: this.touch() });
      created.push(abs);
    }
    return ok(created);
  }

  private relative(abs: string): string {
    return abs.slice(this.root.length).replace(/^\//, "");
  }

  /** A new entry for a page goes in its folder when the page is that folder's own page, else in a folder named for it.
   *  The app's rule is `destination_for_page` in crates/moss-build/src/editor/rename_plan/create_for_page.rs; engine.test.ts holds this to its tests. */
  pageDestination(page: string): EngineResult<{ dir: string; becomes_folder: boolean }> {
    const rec = this.files.get(page);
    if (!rec) return err(`No such file: ${page}`);
    const parent = parentOf(page);
    const dir = this.relative(parent);
    if (this.isFolderPage(page, rec.frontmatter)) {
      return ok({ dir, becomes_folder: false });
    }
    return ok({ dir: dir ? `${dir}/${stem(baseName(page))}` : stem(baseName(page)), becomes_folder: true });
  }

  /** Makes the page's folder if it needs one, then the page or folder in it; the reference is the name alone. */
  createForPage(page: string, kind: "page" | "folder", name: string, frontmatter: Record<string, JsonValue>): EngineResult<{ path: string; reference: string; summary: RenameRefsSummary }> {
    const dest = this.pageDestination(page);
    if (dest.status === "error") return dest;
    const clean = sanitizeName(name);
    let moved: Moved[] = [];
    if (dest.data.becomes_folder) {
      const folder = join(this.root, dest.data.dir);
      const made = this.createFolder(parentOf(folder), baseName(folder));
      if (made.status === "error") return made;
      const result = this.moveEntries([page], folder);
      if (result.status === "error") return result;
      moved = result.data.moved;
    }
    const inDir = join(this.root, dest.data.dir);
    let dir = inDir;
    if (kind === "folder") {
      const made = this.createFolder(inDir, clean);
      if (made.status === "error") return made;
      dir = made.data;
    }
    const created = this.createFiles([{ dir, name: kind === "folder" ? `${clean}.md` : clean, frontmatter }]);
    if (created.status === "error") return created;
    return ok({
      path: this.relative(created.data[0]),
      reference: kind === "folder" ? `![[${clean}/]]` : `[[${stem(baseName(created.data[0]))}]]`,
      summary: this.summarize(moved),
    });
  }

  createFolder(parentDir: string, name: string): EngineResult<string> {
    const clean = sanitizeName(name);
    const abs = join(parentDir, clean);
    if (this.exists(abs)) return err(`'${clean}' already exists`);
    this.ensureDir(parentDir);
    this.dirs.set(abs, this.touch());
    return ok(abs);
  }

  /** Moves a page, or a folder with everything in it. */
  private renameEntry(oldPath: string, newPath: string): EngineResult<null> {
    if (!this.exists(oldPath)) return err(`No such entry: ${oldPath}`);
    if (this.exists(newPath)) return err(`'${baseName(newPath)}' already exists`);
    this.ensureDir(parentOf(newPath));
    if (this.files.has(oldPath)) {
      const rec = this.files.get(oldPath)!;
      this.files.delete(oldPath);
      this.files.set(newPath, { ...rec, mtime: this.touch() });
      return ok(null);
    }
    const prefix = `${oldPath}/`;
    const movedFiles = [...this.files.keys()].filter((p) => p === oldPath || p.startsWith(prefix));
    const movedDirs = [...this.dirs.keys()].filter((d) => d === oldPath || d.startsWith(prefix));
    for (const d of movedDirs) {
      const mtime = this.dirs.get(d)!;
      this.dirs.delete(d);
      this.dirs.set(newPath + d.slice(oldPath.length), mtime);
    }
    for (const p of movedFiles) {
      const rec = this.files.get(p)!;
      this.files.delete(p);
      this.files.set(newPath + p.slice(oldPath.length), rec);
    }
    return ok(null);
  }

  private summarize(moved: Moved[]): RenameRefsSummary {
    const undo_id = `undo-${++this.undoSeq}`;
    this.undoStore.set(undo_id, moved);
    return { moved, edited_link_count: 0, edited_pages: [], skipped_pages: [], in_cloud_pages: [], undo_id };
  }

  renameEntryWithRefs(oldPath: string, newPath: string): EngineResult<RenameRefsSummary> {
    const isDir = this.dirs.has(oldPath);
    const result = this.renameEntry(oldPath, newPath);
    if (result.status === "error") return result;
    return ok(this.summarize([{ old_path: oldPath, new_path: newPath, is_dir: isDir }]));
  }

  undoRename(undoId: string): EngineResult<UndoResult> {
    const moved = this.undoStore.get(undoId);
    if (!moved) return err(`Nothing to undo for id '${undoId}' (already undone, or too old)`);
    this.undoStore.delete(undoId);
    const restored: string[] = [];
    for (const m of [...moved].reverse()) {
      const result = this.renameEntry(m.new_path, m.old_path);
      if (result.status === "ok") restored.push(m.old_path);
    }
    return ok({ restored_files: restored, skipped: [] });
  }

  duplicateEntry(path: string): EngineResult<string> {
    const dir = parentOf(path);
    const name = withCollisionSuffix((c) => this.exists(join(dir, c)), baseName(path));
    const dest = join(dir, name);
    if (this.files.has(path)) {
      const rec = this.files.get(path)!;
      this.files.set(dest, { frontmatter: { ...rec.frontmatter }, body: rec.body, mtime: this.touch() });
      return ok(dest);
    }
    if (this.dirs.has(path)) {
      const prefix = `${path}/`;
      this.dirs.set(dest, this.touch());
      for (const d of [...this.dirs.keys()]) {
        if (d !== path && d.startsWith(prefix)) this.dirs.set(dest + d.slice(path.length), this.touch());
      }
      for (const [p, rec] of this.files) {
        if (p === path || p.startsWith(prefix)) {
          this.files.set(dest + p.slice(path.length), { frontmatter: { ...rec.frontmatter }, body: rec.body, mtime: this.touch() });
        }
      }
      return ok(dest);
    }
    return err(`No such entry: ${path}`);
  }

  /** The engine's `asset_ref_in` form: page-relative inside the page's folder, `/`-rooted otherwise. */
  assetRefForPath(absPath: string, fromPage: string): EngineResult<PickedRef> {
    if (!absPath.startsWith(`${this.root}/`)) return err("Paths must be within the project directory");
    const rel = absPath.slice(this.root.length + 1);
    const pageRel = fromPage.startsWith(`${this.root}/`) ? fromPage.slice(this.root.length + 1) : fromPage;
    const pageDir = pageRel.includes("/") ? `${pageRel.slice(0, pageRel.lastIndexOf("/"))}/` : "";
    const insert = (rel.startsWith(pageDir) ? rel.slice(pageDir.length) : `/${rel}`).replaceAll(" ", "%20");
    return ok({ row: { insert, label: baseName(rel), detail: insert, kind: "asset" }, embed: `![[${insert}]]` });
  }

  private removeSubtree(path: string): void {
    const prefix = `${path}/`;
    for (const d of [...this.dirs.keys()]) if (d === path || d.startsWith(prefix)) this.dirs.delete(d);
    for (const f of [...this.files.keys()]) if (f === path || f.startsWith(prefix)) this.files.delete(f);
  }

  deleteEntries(paths: string[]): EngineResult<null> {
    for (const p of paths) {
      if (this.exists(p)) this.removeSubtree(p);
    }
    return ok(null);
  }

  /** All or none. What is in a moved folder travels with it, and what is already in `targetDir` stays. */
  moveEntries(paths: string[], targetDir: string): EngineResult<RenameRefsSummary> {
    if (!this.dirs.has(targetDir)) return err(`Target '${targetDir}' is not a directory`);
    const moves: Moved[] = [];
    const taken = (path: string) => this.exists(path) || moves.some((m) => m.new_path === path);
    for (const path of new Set(paths)) {
      if (paths.some((other) => path.startsWith(`${other}/`))) continue;
      const refuse = (why: string) => err<RenameRefsSummary>(`Failed to move '${path}': ${why}`);
      if (!this.exists(path)) return refuse("No such file or directory");
      if (`${targetDir}/`.startsWith(`${path}/`)) return refuse("Invalid argument");
      if (parentOf(path) === targetDir) continue;
      const name = withCollisionSuffix((c) => taken(join(targetDir, c)), baseName(path));
      moves.push({ old_path: path, new_path: join(targetDir, name), is_dir: this.dirs.has(path) });
    }
    for (const m of moves) this.renameEntry(m.old_path, m.new_path);
    return ok(this.summarize(moves));
  }

  createTemplate(sourcePath: string, name: string, isHome: boolean): EngineResult<string> {
    const rec = this.files.get(sourcePath);
    if (!rec) return err(`No such file: ${sourcePath}`);
    const id = `tpl-${++this.templateSeq}`;
    this.templates.set(id, {
      id, name, kind: isHome ? "folder" : "page", created_at: todayIso(),
      frontmatter: { ...rec.frontmatter }, body: rec.body,
    });
    return ok(id);
  }

  listTemplates(): EngineResult<TemplateMeta[]> {
    return ok([...this.templates.values()].map(({ id, name, kind, created_at }) => ({ id, name, kind, created_at, folder: null, langs: [] })));
  }

  renameTemplate(id: string, newName: string): EngineResult<null> {
    const t = this.templates.get(id);
    if (!t) return err(`No such template: ${id}`);
    t.name = newName;
    return ok(null);
  }

  deleteTemplate(id: string): EngineResult<null> {
    return this.templates.delete(id) ? ok(null) : err(`No such template: ${id}`);
  }

  instantiateTemplate(id: string, targetDir: string, name: string): EngineResult<string> {
    const t = this.templates.get(id);
    if (!t) return err(`No such template: ${id}`);
    const fm = fromTemplate(t.frontmatter, todayIso());
    if (t.kind === "page") {
      return this.seedInstantiated(targetDir, name, fm, t.body);
    }
    const folderName = sanitizeName(name);
    const folderAbs = join(targetDir, folderName);
    if (this.exists(folderAbs)) return err(`'${folderName}' already exists`);
    this.ensureDir(targetDir);
    this.dirs.set(folderAbs, this.touch());
    return this.seedInstantiated(folderAbs, `${folderName}.md`, fm, t.body);
  }

  private seedInstantiated(dir: string, name: string, frontmatter: Record<string, JsonValue>, body: string): EngineResult<string> {
    const cleanName = withMdExt(sanitizeName(name));
    const abs = join(dir, cleanName);
    if (this.files.has(abs)) return err(`'${cleanName}' already exists`);
    this.ensureDir(dir);
    this.files.set(abs, { frontmatter, body, mtime: this.touch() });
    return ok(abs);
  }

  // One page has a recorded history, the one that opens.
  private versionsTrackedAbs: string | null = null;
  private versionsTrackedRel: string | null = null;
  private versionRecords: VersionRecord[] = [];
  private versionSeq = 0;

  private toVersionRow(rec: VersionRecord): VersionRow {
    return { id: rec.id, published_at: rec.publishedAt, target: "demo", trigger: rec.trigger, label: rec.label, changed: 1, added: 0, removed: 0 };
  }

  /** The pages with no history, relative to the root. */
  private otherFilesRel(): string[] {
    const prefix = `${this.root}/`;
    const rels: string[] = [];
    for (const abs of this.files.keys()) {
      if (abs === this.versionsTrackedAbs) continue;
      if (abs.startsWith(prefix)) rels.push(abs.slice(prefix.length));
    }
    return rels;
  }

  /** `older` is newest first; the live version is the page's own text. */
  seedVersions(relPath: string, older: { publishedAt: string; trigger: "publish" | "manual"; label: string | null; body: string }[]): void {
    const abs = join(this.root, relPath);
    const current = this.files.get(abs);
    if (!current) throw new Error(`seedVersions: no such file ${relPath}`);
    this.versionsTrackedAbs = abs;
    this.versionsTrackedRel = relPath;
    const live: VersionRecord = { id: `v${++this.versionSeq}`, publishedAt: new Date().toISOString(), trigger: "publish", label: null, live: true, snapshot: current.body };
    const olderRecs: VersionRecord[] = older.map((h) => ({ id: `v${++this.versionSeq}`, publishedAt: h.publishedAt, trigger: h.trigger, label: h.label, live: false, snapshot: h.body }));
    this.versionRecords = [live, ...olderRecs];
  }

  listVersions(_scope: VersionScope, version: string | null): EngineResult<VersionList> {
    if (!this.versionsTrackedAbs || !this.versionsTrackedRel) return err("versions not seeded");
    const liveId = this.versionRecords.find((r) => r.live)?.id ?? null;
    const base = { live_id: liveId, has_multiple_targets: false, store_dir: `${this.root}/.moss/history`, to_trash: [] };

    const drillDown = this.versionRecords.find((r) => r.id === version);
    if (drillDown) {
      return ok({
        ...base, rows: [],
        changed_since: [{ source_path: this.versionsTrackedRel, verb: "edited" }],
        unchanged: this.otherFilesRel(),
      });
    }
    // The page with the history is in every scope the demo can open.
    return ok({ ...base, rows: this.versionRecords.map((r) => this.toVersionRow(r)), changed_since: [], unchanged: [] });
  }

  readVersion(id: string, path: string): EngineResult<VersionContent> {
    const rec = this.versionRecords.find((r) => r.id === id);
    if (!rec) return ok({ kept: false, unreadable: false, text: null });
    if (path === this.versionsTrackedRel || join(this.root, path) === this.versionsTrackedAbs) {
      return ok({ kept: true, unreadable: false, text: rec.snapshot });
    }
    // No version changed any other page, so each holds its present text.
    const other = this.files.get(join(this.root, path)) ?? this.files.get(path);
    return ok({ kept: true, unreadable: false, text: other ? other.body : "" });
  }

  /** Keeps the page as it is now. */
  saveVersion(label: string | null): EngineResult<VersionRow> {
    if (!this.versionsTrackedAbs) return err("versions not seeded");
    const current = this.files.get(this.versionsTrackedAbs);
    for (const r of this.versionRecords) r.live = false;
    const rec: VersionRecord = { id: `v${++this.versionSeq}`, publishedAt: new Date().toISOString(), trigger: "manual", label, live: true, snapshot: current ? current.body : "" };
    this.versionRecords.unshift(rec);
    return ok(this.toVersionRow(rec));
  }

  /** Keeps the present text as its own version first, so Undo can return to it. */
  restoreVersion(id: string): EngineResult<RestoreReport> {
    if (!this.versionsTrackedAbs || !this.versionsTrackedRel) return err("versions not seeded");
    const target = this.versionRecords.find((r) => r.id === id);
    if (!target) return err(`No such version: ${id}`);
    const current = this.files.get(this.versionsTrackedAbs);
    const preId = `v${++this.versionSeq}`;
    for (const r of this.versionRecords) r.live = false;
    this.versionRecords.unshift({ id: preId, publishedAt: new Date().toISOString(), trigger: "restore", label: "Before restoring", live: false, snapshot: current ? current.body : "" });
    this.files.set(this.versionsTrackedAbs, { frontmatter: current?.frontmatter ?? {}, body: target.snapshot, mtime: this.touch() });
    target.live = true;
    return ok({ restored: [this.versionsTrackedRel], failed: [], trashed: [], undo_id: preId });
  }
}

interface VersionRecord {
  id: string;
  publishedAt: string;
  trigger: "publish" | "manual" | "restore";
  label: string | null;
  live: boolean;
  snapshot: string;
}
