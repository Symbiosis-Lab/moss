/**
 * The engine's commands, answered from the demo's folder. Typed as the engine's
 * own client, so a command that changes shape stops compiling here. A command
 * missing from the list answers with an error and a console warning, which
 * `scripts/check-docs-demo.mjs` fails on.
 */
import { ENGINE_PARAMS } from '@symbiosis-lab/moss-ui';
import type { ContentSchema, EngineClient, EngineResult, EngineTransport } from '@symbiosis-lab/moss-ui';
import { NO_PAGE_FACTS } from '../ui/editor/field-applies';
import schema from './builtin-schema.generated.json';
import { refuse } from './refuse';
import type { DemoComments } from './comments';
import type { Vault } from './vault';

const ok = <T>(data: T): EngineResult<T> => ({ status: 'ok', data });

export function demoCommands(v: Vault, comments?: DemoComments, builtUrl: (relPath: string) => string | null = (rel) => v.urlOf(`${v.root}/${rel}`)): Partial<EngineClient> {
  return {
    editorBootstrap: async () => ok({
      schema: schema as unknown as ContentSchema,
      project_path: v.root, initial_file: null, root_name: v.rootName, editor_root: null, tokens: {},
    }),
    listTree: async () => v.listTree(),
    listDirectory: async (path) => v.listDirectory(path),
    parseFrontmatter: async (path) => v.parseFrontmatter(path),
    readSourceText: async (path) => v.readSourceText(path),
    saveEditorContent: async (path, frontmatter, body) => v.saveEditorContent(path, frontmatter, body),
    getFileInfo: async (path) => v.getFileInfo(path),
    computeHeadingState: async (path, frontmatter) => ok(v.headingState(path, frontmatter)),
    describeSourceRole: async (path) => ok({ slot: null, language: null, can_be_page: path.endsWith('.md') }),
    pageFacts: async (path) => ok({ ...NO_PAGE_FACTS, position: v.position(path) }),
    pageComments: async (path) => ok(comments?.on(path) ?? { comments: [] }),
    validateContent: async () => ok([]),
    scanShortcodes: async () => ok({ blocks: [], legacy_dash: false }),
    getPublishPreflight: async () => ok(null),
    listVaultTerms: async () => ok({ kinds: {} }),
    siteLanguages: async () => ok({ default_lang: v.lang, trees: [] }),
    pageTranslations: async () => ok([]),
    derivationState: async () => ok([]),
    listSectionFolders: async () => ok(v.sectionFolders()),

    resolvePageSource: async (url) => ok(v.pageSource(url)),
    resolveUrlForFile: async (path) => ok(builtUrl(path.slice(v.root.length + 1))),
    resolveExpectedUrlForFile: async (path) => ok(builtUrl(path.slice(v.root.length + 1))),
    resolveUrlForFolder: async (path) => ok(v.urlOf(path)),
    wikilinkCompletions: async (prefix, _from, syntax, page, kinds) => {
      if (page !== null) return ok([]);
      const pictures = syntax === 'embed' || kinds?.includes('Image') ? v.pictureTargets(prefix) : [];
      return ok(pictures.length || kinds?.length ? pictures : v.linkTargets(prefix));
    },
    editorResolveReferences: async (targets) => ok(targets.map((t) => v.resolveReference(t.text, t.is_embed))),
    editorResolveAsset: async (name) => ok(v.resolveAsset(name)),
    assetRefForPath: async (path, fromPage) => v.assetRefForPath(path, fromPage),

    createFiles: async (files) => v.createFiles(files),
    createFolder: async (parent, name) => v.createFolder(parent, name),
    renameEntryWithRefs: async (from, to) => v.renameEntryWithRefs(from, to),
    pageDestination: async (page) => v.pageDestination(page),
    createForPage: async (page, kind, name, frontmatter) => v.createForPage(page, kind, name, frontmatter ?? {}),
    moveEntries: async (paths, dir) => v.moveEntries(paths, dir),
    undoRename: async (id) => v.undoRename(id),
    duplicateEntry: async (path) => v.duplicateEntry(path),
    deleteEntries: async (paths) => v.deleteEntries(paths),
    scanReferencesForDelete: async () => ok({ hits: [], in_cloud: [] }),
    cleanReferencesAndDelete: async (paths) => v.deleteEntries(paths),

    listTemplates: async () => v.listTemplates(),
    createTemplate: async (source, name, isHome) => v.createTemplate(source, name, isHome),
    renameTemplate: async (id, name) => v.renameTemplate(id, name),
    deleteTemplate: async (id) => v.deleteTemplate(id),
    instantiateTemplate: async (id, dir, name) => v.instantiateTemplate(id, dir, name),

    listVersions: async (scope, version) => v.listVersions(scope, version),
    readVersion: async (id, path) => v.readVersion(id, path),
    saveVersion: async (label) => v.saveVersion(label),
    restoreVersion: async (id) => v.restoreVersion(id),
  };
}

/** Carries each command to the folder, as `engineClient` asks: it rejects with the engine's error string. */
export function demoTransport(v: Vault, comments?: DemoComments, builtUrl?: (relPath: string) => string | null): EngineTransport {
  const commands = demoCommands(v, comments, builtUrl) as Record<string, ((...args: unknown[]) => Promise<EngineResult<unknown>>) | undefined>;
  return async (cmd, args) => {
    const answer = commands[cmd.replace(/_([a-z])/g, (_, c: string) => c.toUpperCase())];
    if (!answer) {
      console.warn(`[demo] ${cmd} has no answer`);
      refuse(cmd, 'in-app');
      throw 'Not available in this demo';
    }
    const result = await answer(...ENGINE_PARAMS[cmd].map((name) => args[name]));
    if (result.status === 'error') throw result.error;
    return result.data;
  };
}
