/**
 * Email-faithful guard for the composer's CM6 body editor.
 *
 * Provides a StateField<DecorationSet> that enforces email rendering
 * constraints on the composer's live preview:
 *
 *   1. **Video / social embed → "Watch →" link placeholder** (IMPORTANT): Any
 *      Image node that the Lezer grammar parses (both `![alt](url)` and
 *      `![[file]]`) whose target ends with a video extension (.mp4, .mov,
 *      .webm, .ogg, .avi, .mkv) is replaced with a `WatchLinkWidget` because
 *      email clients cannot play video. The widget renders an accessible
 *      `<a>` element with "Watch →" text and the filename as context, styled
 *      email-like.
 *
 *   2. **Callouts → blockquote styling** (IMPORTANT): Callout blocks (`> [!type]`)
 *      detected via the Lezer tree receive a line decoration applying the
 *      `.cm-email-guard-blockquote` class (a simple left-border blockquote look
 *      that email-safe clients support) so the email preview approximates the
 *      rendered fallback. This does NOT conflict with calloutExtension's own
 *      `.cm-callout-block` class — both line decorations coexist on the same
 *      line (CM6 allows multiple line decorations).
 *
 * Architecture notes:
 *   - Block-level replacing decorations MUST live in a StateField, NOT a
 *     ViewPlugin (CM6 rule: ViewPlugin block-replacement desyncs selection/gutter).
 *   - The extension is self-contained: all email logic lives here, not in
 *     cm-editor.ts or cm-live-preview.ts.
 *   - Assets remain source-resolved via moss-source://.
 *   - Injected via `extraExtensions`, so it runs AFTER cm-live-preview's
 *     decorations. Block-replace decorations do not fight with inline marks
 *     because they occupy disjoint ranges (frontmatter block and video line vs.
 *     body content lines); callout line decorations only ADD a class.
 */

import { StateField, type Extension } from '@codemirror/state';
import {
  Decoration,
  type DecorationSet,
  EditorView,
  WidgetType,
} from '@codemirror/view';
import { syntaxTree } from '@codemirror/language';
import type { EditorState } from '@codemirror/state';
import { embedParts, isEmbedNode, linkUnitOfEmbed, shortcodeBlocksIn } from '@symbiosis-lab/moss-syntax/cm6';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';

// ── Constants ─────────────────────────────────────────────────────────

/** Video file extensions that email clients cannot play. */
const VIDEO_EXTS = new Set(['.mp4', '.mov', '.webm', '.ogg', '.avi', '.mkv', '.m4v', '.wmv']);

/**
 * Audio file extensions that email clients cannot play inline.
 * Note: .ogg is intentionally absent — it belongs to VIDEO_EXTS.
 */
export const AUDIO_EXTS = new Set(['.mp3', '.wav', '.aac', '.m4a', '.flac', '.opus']);

/** `[!type]` pattern on the first line of a Blockquote — mirrors cm-callout.ts. */
const CALLOUT_OPEN = /^>\s*\[!(\w+)\]/;

/** True when the target filename (path) has a video extension. */
export function isVideoTarget(target: string): boolean {
  const lower = target.toLowerCase().replace(/\|.*$/, ''); // strip width/alias tokens
  const dotPos = lower.lastIndexOf('.');
  if (dotPos < 0) return false;
  // Also strip any trailing `|width` after the extension (e.g. file.mp4|50%)
  const ext = lower.slice(dotPos).split(/[|?#]/)[0];
  return VIDEO_EXTS.has(ext);
}

/** True when the target filename (path) has an audio extension. */
export function isAudioTarget(target: string): boolean {
  const lower = target.toLowerCase().replace(/\|.*$/, ''); // strip width/alias tokens
  const dotPos = lower.lastIndexOf('.');
  if (dotPos < 0) return false;
  const ext = lower.slice(dotPos).split(/[|?#]/)[0];
  return AUDIO_EXTS.has(ext);
}

// ── WatchLinkWidget ───────────────────────────────────────────────────

/**
 * Placeholder widget for video/audio embeds that email clients cannot play.
 * Renders as an accessible `<a>` with "Watch →" or "Listen →" text + the embed
 * filename as a context label. Email-clients will receive the plain inline link
 * from the final rendered HTML; the widget is editor-only.
 */
export class WatchLinkWidget extends WidgetType {
  constructor(
    /** Display label — the basename or alias of the embed target. */
    readonly label: string,
    /** The raw target string (file path, URL, or wikilink target). */
    readonly target: string,
    /** 'watch' for video embeds, 'listen' for audio embeds. */
    readonly kind: 'watch' | 'listen' = 'watch',
  ) { super(); }

  eq(other: WatchLinkWidget): boolean {
    return other.label === this.label && other.target === this.target && other.kind === this.kind;
  }

  toDOM(): HTMLElement {
    const wrap = document.createElement('span');
    wrap.className = 'cm-email-guard-watch';
    const mediaType = this.kind === 'listen' ? 'Audio' : 'Video';
    wrap.setAttribute('aria-label', `${mediaType} embed: ${this.label}`);

    const a = document.createElement('a');
    a.className = 'cm-email-guard-watch-link';
    a.href = '#';
    // Prevent navigation inside the editor
    a.addEventListener('click', (e) => e.preventDefault(), { passive: false });
    a.textContent = this.kind === 'listen' ? 'Listen →' : 'Watch →';

    const lbl = document.createElement('span');
    lbl.className = 'cm-email-guard-watch-label';
    lbl.textContent = ` ${this.label}`;

    wrap.appendChild(a);
    wrap.appendChild(lbl);
    return wrap;
  }

  /** Let clicks through so the user can place cursor on this line. */
  ignoreEvent() { return false; }
}

// ── Shortcode strip widget ────────────────────────────────────────────

/**
 * Block placeholder replacing a shortcode that has no email output.
 * Renders as a muted "Stripped in email → {name}" pill.
 */
class StrippedShortcodeWidget extends WidgetType {
  /** The label exposed for test assertions. */
  readonly label: string;

  constructor(readonly name: string) {
    super();
    this.label = t('heading.stripped_in_email', { name });
  }

  eq(other: StrippedShortcodeWidget): boolean {
    return other.name === this.name;
  }

  toDOM(): HTMLElement {
    // A `block: true` replace widget needs a BLOCK root: CM6 sizes it with
    // getBoundingClientRect(), which on an inline box returns the font content
    // box, not the line box the widget occupies — under-recording its height
    // and drifting the height map exactly like a vertical margin would (see
    // the header of cm-block-embeds.css).
    const wrap = document.createElement('div');
    wrap.className = 'cm-email-guard-stripped';
    wrap.setAttribute('aria-label', this.label);
    wrap.textContent = this.label;
    return wrap;
  }

  ignoreEvent() { return false; }
}

/**
 * Inline note widget for `:::recent` shortcodes — these produce a real article
 * list in email so they are NOT stripped; we just annotate the open line.
 */
class RecentNoteWidget extends WidgetType {
  readonly label = '(shown as article list in email)';

  eq(_other: RecentNoteWidget): boolean { return true; }

  toDOM(): HTMLElement {
    const wrap = document.createElement('span');
    wrap.className = 'cm-email-guard-recent';
    wrap.setAttribute('aria-label', this.label);
    wrap.textContent = ` ${this.label}`;
    return wrap;
  }

  ignoreEvent() { return false; }
}

// ── Helpers ───────────────────────────────────────────────────────────

/** Basename of a path (last segment after last `/`). */
function basename(target: string): string {
  const s = target.replace(/\/+$/, '');
  const i = s.lastIndexOf('/');
  return i >= 0 ? s.slice(i + 1) : s;
}

// ── Core decoration builder ───────────────────────────────────────────

interface GuardRange {
  from: number;
  to: number;
  deco: Decoration;
}

/**
 * Build the email-guard decoration set for the current editor state.
 *
 * Exported for unit tests — production code uses this via the StateField.
 */
export function buildEmailGuardDecorations(state: EditorState): DecorationSet {
  const ranges: GuardRange[] = [];

  // ── 1. Video/audio embed → WatchLinkWidget / ListenWidget ────────
  // ── 2. Callout → blockquote line decoration ───────────────────────
  // Walk the syntax tree once for both.
  syntaxTree(state).iterate({
    enter(node) {
      // Video/audio embed detection — `![alt](url)` is an `Image`, `![[file]]`
      // is a `WikilinkEmbed`; isEmbedNode covers both.
      if (isEmbedNode(node.name)) {
        // One tree accessor for both syntaxes — no local re-scan of the source.
        // `.trim()` stays here: embedParts deliberately leaves a markdown
        // image's URL untrimmed for the extractor's benefit.
        const target = embedParts(node, state.doc)?.target.trim();
        // When the embed is the whole text of a link (`[![[clip.mp4]]](/u)`),
        // the card replaces the WHOLE link span. Replacing only the embed
        // would leave the `[` and `](/u)` orphaned around the widget — the
        // decoration source that renders a construct owns hiding its syntax
        // There is deliberately no `Link` branch here.
        const unit = linkUnitOfEmbed(node.node, state.doc);
        const from = unit ? unit.link.from : node.from;
        const to = unit ? unit.link.to : node.to;
        if (target) {
          if (isVideoTarget(target)) {
            const name = basename(target.split('|')[0].trim());
            ranges.push({
              from,
              to,
              deco: Decoration.replace({
                widget: new WatchLinkWidget(name, target, 'watch'),
              }),
            });
          } else if (isAudioTarget(target)) {
            const name = basename(target.split('|')[0].trim());
            ranges.push({
              from,
              to,
              deco: Decoration.replace({
                widget: new WatchLinkWidget(name, target, 'listen'),
              }),
            });
          }
        }
        return false; // atomic — never descend
      }

      // Callout detection — mirrors extractCalloutBlocks in cm-callout.ts
      if (node.name === 'Blockquote') {
        const firstLine = state.doc.lineAt(node.from);
        const m = CALLOUT_OPEN.exec(state.doc.sliceString(firstLine.from, firstLine.to));
        if (m) {
          // Apply blockquote-style line decoration to EVERY line of the callout
          // so it reads as a simple blockquote in the email preview.
          // We iterate lines within [node.from, node.to].
          let pos = firstLine.from;
          while (pos <= node.to) {
            const ln = state.doc.lineAt(pos);
            ranges.push({
              from: ln.from,
              to: ln.from,
              deco: Decoration.line({ class: 'cm-email-guard-blockquote' }),
            });
            if (ln.to >= node.to) break;
            pos = ln.to + 1;
          }
        }
        return false; // never descend into nested blockquotes
      }
    },
  });

  // ── 4. Shortcode blocks → strip or annotate ───────────────────────
  // Paired from the tree here rather than read from moss-syntax's block field,
  // so the guard works in a state that does not install that field.
  for (const block of shortcodeBlocksIn(state, syntaxTree(state))) {
    if (block.name === 'recent') {
      // :::recent has real email output (article list) — do NOT strip it.
      // Emit a muted inline note at the start of the open-fence line.
      const openLine = state.doc.lineAt(block.from);
      ranges.push({
        from: openLine.from,
        to: openLine.from,
        deco: Decoration.widget({
          widget: new RecentNoteWidget(),
          side: 1, // after the line content
        }),
      });
    } else {
      // All other shortcodes are stripped in email — replace the whole block
      // (open fence through close fence) with a single block placeholder.
      ranges.push({
        from: block.from,
        to: block.to,
        deco: Decoration.replace({
          block: true,
          widget: new StrippedShortcodeWidget(block.name),
        }),
      });
    }
  }

  // Sort required for Decoration.set — by ascending from, then to.
  ranges.sort((a, b) => a.from - b.from || a.to - b.to);
  return Decoration.set(ranges.map((r) => r.deco.range(r.from, r.to)), true);
}

// ── StateField ────────────────────────────────────────────────────────

function emailGuardField(): StateField<DecorationSet> {
  return StateField.define<DecorationSet>({
    create(state) {
      return buildEmailGuardDecorations(state);
    },
    update(_, tr) {
      // Rebuild on doc or selection changes, and when the incremental parse
      // has advanced (large docs — the tree is initially partial).
      const treeAdvanced = syntaxTree(tr.state) !== syntaxTree(tr.startState);
      if (!tr.docChanged && !tr.selection && !treeAdvanced) return _;
      return buildEmailGuardDecorations(tr.state);
    },
    provide(f) {
      return EditorView.decorations.from(f);
    },
  });
}

// ── Public API ────────────────────────────────────────────────────────

/**
 * CM6 `Extension` that enforces email rendering constraints on the composer
 * body editor:
 *
 *   - Replaces video / social embed nodes with a "Watch →" link widget
 *   - Applies `.cm-email-guard-blockquote` line decoration to callout blocks
 *
 * Wire into `CmEditor` via `extraExtensions: [emailGuardExtension()]`.
 */
export function emailGuardExtension(): Extension {
  return emailGuardField();
}
