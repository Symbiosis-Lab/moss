// cm-reference-resolver.ts — the ONE push-resolution adapter.
//
// Batch-resolves BOTH embed targets (image-extract → is_embed:true) and link
// targets (link-extract → is_embed:false) through the single shared Tauri
// command `editorResolveReferences`, which routes every reference through
// moss-core's `classify_reference` — the same kernel the build pipeline uses.
//
// The same text may have four answers: links and embeds each have Markdown and wiki forms.
//
// Modeled on cm-asset-resolver.ts: a ViewPlugin (100ms debounce + batchResolve)
// populates a shared Map; a `refsResolvedEffect` is dispatched when a batch
// lands so decorations rebuild. It owns NO decorations of its own: the problem
// marks (cm-problems.ts), hover, cmd-click nav and image rendering all read
// its cache.

import { EditorView, ViewPlugin, ViewUpdate } from '@codemirror/view';
import { StateEffect, Extension } from '@codemirror/state';
import type { EditorState } from '@codemirror/state';
import { syntaxTree } from '@codemirror/language';
import { extractImageTargets, extractLinkTargets } from '@symbiosis-lab/moss-syntax/cm6';
import type { EditorReferenceResolution, RefTarget } from '@symbiosis-lab/moss-ui';
import { onMossEvent } from "../utils/moss-events";
import { bumpAssetBust } from './asset-bust';
import type { FileEventsCoordinator } from './editor-file-events';
import { engine } from '../engine';

/** Batch resolver signature — overridable for tests. */
export type BatchResolveReferencesFn = (
  targets: RefTarget[],
  fromFile: string,
) => Promise<EditorReferenceResolution[]>;

export type { FileEventsCoordinator };

export interface ReferenceResolverOptions {
  /** Called at resolve time to get the current file path. Pulled live so
   *  resolution survives a cross-directory move without a page reload. */
  getFromFile: () => string;
  debounceMs?: number;
  /** Override for testing — uses the Tauri command by default. */
  batchResolve?: BatchResolveReferencesFn;
  /**
   * Injectable for tests (DI precedent: preview-follower.ts). Defaults to the
   * real cross-webview event bus.
   */
  onMossEvent?: typeof onMossEvent;
  /**
   * Optional EditorFileEvents coordinator. When provided, the resolver registers
   * its FileChanged, SitePromoted and SourceAssetChanged handlers synchronously via the coordinator
   * instead of self-subscribing to the cross-webview bus. This de-risks
   * fallback: if absent, the existing self-subscription path is used unchanged
   * so standalone usage and existing unit tests keep working.
   */
  fileEvents?: FileEventsCoordinator;
}

/** Effect dispatched after a batch lands — consumers rebuild decorations. */
export const refsResolvedEffect = StateEffect.define<void>();

/** One place in the text asked about before its reference was resolved: `open` runs there when the resolver next answers, unless the text changes first. */
export const openWhenResolved = (open: (view: EditorView, at: number) => void) => ViewPlugin.fromClass(class {
  private at: number | null = null;
  constructor(private readonly view: EditorView) {}
  wait(at: number | null): void { this.at = at; }
  update(u: ViewUpdate): void {
    if (this.at === null) return;
    if (u.docChanged) this.at = null;
    else if (u.transactions.some((tr) => tr.effects.some((e) => e.is(refsResolvedEffect)))) {
      const at = this.at;
      this.at = null;
      // Opening dispatches, which an update may not do.
      queueMicrotask(() => open(this.view, at));
    }
  }
});

export interface ReferenceResolver {
  extension: Extension[];
  /**
   * Read-only lookup over the (text, is_embed, is_wiki) cache. Returns the always-filled
   * envelope (kind/resolved/url/…) once a batch has resolved this target in
   * this context, else undefined.
   */
  resolvedCache: {
    get(text: string, isEmbed: boolean, wiki?: boolean): EditorReferenceResolution | undefined;
  };
  /**
   * One target's envelope, resolved on the spot when no batch has reached it:
   * an editor made a moment ago (every load makes one) has an empty cache.
   */
  resolve(text: string, isEmbed: boolean, wiki?: boolean): Promise<EditorReferenceResolution | undefined>;
}

function keyOf(text: string, isEmbed: boolean, wiki = false): string {
  return `${text} ${isEmbed} ${wiki}`;
}

/**
 * Collect the (text, is_embed, is_wiki) targets for the whole document: every image /
 * asset embed (is_embed:true) and every navigable link (is_embed:false).
 *
 * Pure over EditorState — exported for tests.
 */
export function extractReferenceTargets(state: EditorState): RefTarget[] {
  const out: RefTarget[] = [];
  for (const { target, wiki } of extractImageTargets(state)) {
    if (target) out.push({ text: target, is_embed: true, is_wiki: wiki });
  }
  for (const { target, wiki } of extractLinkTargets(state)) {
    if (target) out.push({ text: target, is_embed: false, is_wiki: wiki });
  }
  return out;
}

export function createReferenceResolver(opts: ReferenceResolverOptions): ReferenceResolver {
  const batchResolve: BatchResolveReferencesFn =
    opts.batchResolve ??
    (async (targets, fromFile) => {
      const result = await engine.editorResolveReferences(targets, fromFile);
      if (result.status !== 'ok' || !Array.isArray(result.data)) return [];
      return result.data;
    });

  const debounceMs = opts.debounceMs ?? 100;
  const subscribe = opts.onMossEvent ?? onMossEvent;

  // Shared cache keyed by (text, is_embed, is_wiki).
  const internalCache = new Map<string, EditorReferenceResolution>();

  const resolvedCache = {
    get: (text: string, isEmbed: boolean, wiki?: boolean): EditorReferenceResolution | undefined =>
      internalCache.get(keyOf(text, isEmbed, wiki)),
  };

  // ── Batch-resolve ViewPlugin ───────────────────────────────────────────────
  let pendingTimer: ReturnType<typeof setTimeout> | null = null;
  let inFlight = false;
  // A revalidation (FileChanged / SitePromoted / SourceAssetChanged) resolves ALL current
  // targets and swaps the cache wholesale, vs a normal typing re-batch that only
  // fills UNCACHED targets. Set by the invalidation handlers, consumed by the
  // next runBatch. `revalidatePending` re-arms it if an invalidation lands while
  // a batch is already in flight, so an invalidation is never dropped.
  let revalidateAll = false;
  let revalidatePending = false;
  // Sources whose cache-bust token waits for the revalidation's swap. Bumped
  // earlier, a widget rebuilt in between pairs the new token with the old
  // envelope and fetches a path the file may just have left.
  const pendingBusts = new Set<string>();

  const plugin = ViewPlugin.fromClass(
    class {
      // FileChanged invalidation: when a file on disk changes (e.g. the user
      // creates/renames the target of a previously-broken reference), the cached
      // envelopes can go stale. Clear the whole cache and re-batch so EVERY
      // consumer reading this shared cache (image render, problem marks, hover,
      // cmd-click nav) sees fresh resolutions. The re-batch dispatches
      // `refsResolvedEffect`, which the problem field re-derives on.
      //
      // SourceAssetChanged: the watcher detected a real source-image change
      // (create/modify/delete/rename) BEFORE the rebuild-eligibility gate.
      // Bump the per-asset cache-bust token so the `?_t=<token>` in the resolved
      // URL changes → ImageBlockWidget.eq() sees a new widget → fresh <img> fetch.
      // Also clear the resolved cache so a deleted/renamed source re-resolves to
      // not-found instead of returning a stale envelope.
      //
      // SitePromoted: a new build is current, so an image's `rung_widths` can
      // have changed (a rung the server now vouches for, or none after an
      // edit). Earlier events cannot carry this: FileChanged diffs before the
      // background encoders finish, and AssetsSettled precedes the promotion
      // the server reads rungs from. An image whose rungs did not move keeps its
      // `srcset`, so its widget keeps its DOM.
      private unlistenFileChanged: (() => void) | null = null;
      private unlistenSitePromoted: (() => void) | null = null;
      private unlistenSourceAssetChanged: (() => void) | null = null;
      // Used by the fallback self-subscription path (no coordinator injected).
      private pending: Array<Promise<() => void>> = [];
      // True when this instance is wired through the coordinator (not self-subscribed).
      private usingCoordinator = false;

      constructor(view: EditorView) {
        this.scheduleBatch(view);

        if (opts.fileEvents) {
          // ── Coordinator path (synchronous registration) ──────────────────
          // All handlers are registered synchronously; unregister fns are stored
          // immediately. No promise-based teardown race to handle.
          this.usingCoordinator = true;
          this.unlistenFileChanged = opts.fileEvents.onFileChanged(() => {
            // Revalidate (resolve-all + synchronous swap), do NOT clear now — the
            // clear-then-async-refill window let a keystroke rebuild against an
            // empty cache and drop every image widget (the "CM6 shifted while
            // editing" churn from the editor's own auto-save FileChanged).
            revalidateAll = true;
            this.scheduleBatch(view);
          });
          this.unlistenSitePromoted = opts.fileEvents.onSitePromoted(() => {
            revalidateAll = true;
            this.scheduleBatch(view);
          });
          this.unlistenSourceAssetChanged = opts.fileEvents.onSourceAssetChanged((e) => {
            const path = e.path;
            if (!path) return;
            // The bumped `?_t=` gives the changed image a new URL, so a fresh
            // <img>; it is applied with the re-resolved envelopes.
            pendingBusts.add(path);
            // Revalidate-all + synchronous swap (not clear-then-async-refill): a
            // deleted/renamed source re-resolves to not-found and the modified
            // image re-renders with the bumped `?_t=`, while unchanged images keep
            // their URL and their widget DOM (no destroy/recreate flash).
            revalidateAll = true;
            this.scheduleBatch(view);
          });
        } else {
          // ── Self-subscription fallback path (promise-based) ───────────────
          // Kept exactly as before so standalone use + existing unit tests work.
          // FileChanged: a file appeared/renamed/deleted — cached envelopes can go
          // stale. Clear the whole cache and re-batch.
          const p1 = subscribe('FileChanged', () => {
            revalidateAll = true;
            this.scheduleBatch(view);
          });
          p1.then((u) => { this.unlistenFileChanged = u; });
          const p2 = subscribe('SitePromoted', () => {
            revalidateAll = true;
            this.scheduleBatch(view);
          });
          p2.then((u) => { this.unlistenSitePromoted = u; });
          // SourceAssetChanged: as on the coordinator path above.
          const p3 = subscribe('SourceAssetChanged', (msg: { payload?: { path?: string } }) => {
            const path = msg.payload?.path;
            if (!path) return;
            pendingBusts.add(path);
            revalidateAll = true;
            this.scheduleBatch(view);
          });
          p3.then((u) => { this.unlistenSourceAssetChanged = u; });
          this.pending = [p1, p2, p3];
        }
      }
      update(u: ViewUpdate) {
        // Re-batch on doc edits AND when the incremental parse ADVANCED. On a
        // large document the markdown parse is incremental: state creation
        // parses only a prefix and the parse worker extends the tree afterwards
        // via effect-only transactions (Language.setState — no docChanged). A
        // resolver gated on docChanged alone would scan an incomplete tree once
        // at startup and miss every embed/link beyond the parsed prefix, so a
        // trailing image stays raw until the user happens to type. The cheap
        // reference comparison picks up those parse-advance transactions — the
        // SAME guard imageBlockField/tableBlockField use to follow the parse.
        const treeAdvanced = syntaxTree(u.state) != syntaxTree(u.startState);
        if (u.docChanged || treeAdvanced) this.scheduleBatch(u.view);
      }
      destroy() {
        if (pendingTimer) { clearTimeout(pendingTimer); pendingTimer = null; }
        if (this.usingCoordinator) {
          // Coordinator path: unregister fns are synchronous, call directly.
          this.unlistenFileChanged?.();
          this.unlistenSitePromoted?.();
          this.unlistenSourceAssetChanged?.();
        } else {
          // Self-subscription fallback path: may race with a pending promise.
          this.unlistenFileChanged?.();
          this.unlistenSitePromoted?.();
          this.unlistenSourceAssetChanged?.();
          // If destroy runs before a subscribe() promise resolved, unlisten as
          // soon as it does — only for the slot that is still pending, so we never
          // call an already-resolved unlisten twice.
          if (!this.unlistenFileChanged) this.pending[0]?.then((u) => u());
          if (!this.unlistenSitePromoted) this.pending[1]?.then((u) => u());
          if (!this.unlistenSourceAssetChanged) this.pending[2]?.then((u) => u());
        }
        this.unlistenFileChanged = null;
        this.unlistenSitePromoted = null;
        this.unlistenSourceAssetChanged = null;
        this.pending = [];
      }
      scheduleBatch(view: EditorView) {
        if (pendingTimer) clearTimeout(pendingTimer);
        pendingTimer = setTimeout(() => {
          pendingTimer = null;
          void this.runBatch(view);
        }, debounceMs);
      }
      async runBatch(view: EditorView) {
        if (inFlight) {
          // An invalidation that lands mid-batch must not be dropped — re-arm it
          // so the cache still revalidates once the current batch settles.
          if (revalidateAll) revalidatePending = true;
          return;
        }
        const targets = extractReferenceTargets(view.state);
        const doRevalidate = revalidateAll;
        revalidateAll = false;
        const busts = doRevalidate ? [...pendingBusts] : [];
        if (doRevalidate) pendingBusts.clear();
        // A file change can affect any answer. Typing needs only new references.
        const wanted = new Map<string, RefTarget>();
        for (const t of targets) {
          const k = keyOf(t.text, t.is_embed, t.is_wiki);
          if (doRevalidate || !internalCache.has(k)) wanted.set(k, t);
        }
        if (!doRevalidate && wanted.size === 0) return;
        inFlight = true;
        try {
          const list = Array.from(wanted.values());
          const results = list.length ? await batchResolve(list, opts.getFromFile()) : [];
          // Defensive: a non-array result (e.g. an unmocked Tauri invoke
          // resolving undefined in tests) must not crash the resolver — leave
          // the cache untouched and let the next batch retry.
          if (!Array.isArray(results)) return;
          // Swap only once the whole batch has arrived, so widgets never see a gap.
          if (doRevalidate) internalCache.clear();
          list.forEach((t, i) => {
            const envelope = results[i];
            if (envelope) internalCache.set(keyOf(t.text, t.is_embed, t.is_wiki), envelope);
          });
          if (doRevalidate) for (const path of busts.splice(0)) bumpAssetBust(path);
          view.dispatch({ effects: refsResolvedEffect.of() });
        } finally {
          inFlight = false;
          // A batch that failed before its swap leaves its tokens to the next one.
          for (const path of busts) pendingBusts.add(path);
          if (revalidatePending) {
            revalidatePending = false;
            revalidateAll = true;
            this.scheduleBatch(view);
          }
        }
      }
    },
  );

  return {
    extension: [plugin] as Extension[],
    resolvedCache,
    resolve: async (text, isEmbed, wiki) => {
      const cached = internalCache.get(keyOf(text, isEmbed, wiki));
      if (cached) return cached;
      const results = await batchResolve([{ text, is_embed: isEmbed, is_wiki: wiki }], opts.getFromFile());
      return Array.isArray(results) ? results[0] : undefined;
    },
  };
}
