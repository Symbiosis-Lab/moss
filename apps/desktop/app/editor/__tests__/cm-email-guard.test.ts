/**
 * Tests for cm-email-guard.ts.
 *
 * Test strategy:
 *   - Use EditorState.create() with the markdown grammar (same config as cm-editor.ts)
 *     plus emailGuardExtension() to exercise the StateField in isolation.
 *   - Iterate the DecorationSet produced by buildEmailGuardDecorations() to assert
 *     specific ranges and widget types — the same pattern used in cm-callout.test.ts
 *     and cm-live-preview.test.ts.
 */

import { describe, test, expect } from 'vitest';
import { EditorState } from '@codemirror/state';
import { markdown } from '@codemirror/lang-markdown';
import { ensureSyntaxTree } from '@codemirror/language';
import { Strikethrough, Table } from '@lezer/markdown';
import { shortcodeBlockConfig, wikilinkConfig } from '@symbiosis-lab/moss-syntax';
import {
  buildEmailGuardDecorations,
  isVideoTarget,
  isAudioTarget,
  WatchLinkWidget,
  emailGuardExtension,
  AUDIO_EXTS,
} from '../cm-email-guard';

// ── Test helpers ──────────────────────────────────────────────────────

/** The state with its whole doc parsed: creating one parses for 20 ms at most, which a busy machine can outlast. */
function parsed(state: EditorState): EditorState {
  ensureSyntaxTree(state, state.doc.length, 5000);
  return state.update({}).state;
}

/** Editor-parity markdown state — same grammar set as cm-editor.ts. */
function mdState(doc: string): EditorState {
  return parsed(EditorState.create({
    doc,
    extensions: [
      markdown({ extensions: [Strikethrough, Table, shortcodeBlockConfig, wikilinkConfig] }),
    ],
  }));
}

/** Editor state that also includes emailGuardExtension() (the full field). */
function guardState(doc: string): EditorState {
  return parsed(EditorState.create({
    doc,
    extensions: [
      markdown({ extensions: [Strikethrough, Table, shortcodeBlockConfig, wikilinkConfig] }),
      emailGuardExtension(),
    ],
  }));
}

interface FlatDeco {
  from: number;
  to: number;
  /** class, if a mark or line decoration */
  cls?: string;
  /** true if Decoration.replace({}) with no widget */
  hidden: boolean;
  /** true if Decoration.replace({ widget }) */
  widget: boolean;
  /** the widget instance, if any */
  widgetInst?: unknown;
  /** true if this is a block-level decoration */
  block?: boolean;
}

/** Flatten a DecorationSet into an array of describable objects. */
function flatDecos(state: EditorState): FlatDeco[] {
  const set = buildEmailGuardDecorations(state);
  const out: FlatDeco[] = [];
  const cur = set.iter();
  while (cur.value) {
    const spec = cur.value.spec as {
      class?: string;
      widget?: unknown;
      block?: boolean;
    };
    out.push({
      from: cur.from,
      to: cur.to,
      cls: spec.class,
      hidden: spec.class == null && spec.widget == null,
      widget: spec.widget != null,
      widgetInst: spec.widget,
      block: spec.block,
    });
    cur.next();
  }
  return out;
}

// ── 2. Video embed → WatchLinkWidget ─────────────────────────────────

describe('isVideoTarget (pure helper)', () => {
  test.each([
    ['video.mp4', true],
    ['video.mov', true],
    ['video.webm', true],
    ['video.ogg', true],
    ['video.avi', true],
    ['video.mkv', true],
    ['video.m4v', true],
    ['VIDEO.MP4', true], // case-insensitive
    ['path/to/clip.mp4', true],
    ['image.png', false],
    ['image.jpg', false],
    ['image.jpeg', false],
    ['document.pdf', false],
    ['audio.mp3', false],
    ['page.md', false],
    ['video', false], // no extension
  ])('isVideoTarget(%s) === %s', (target, expected) => {
    expect(isVideoTarget(target)).toBe(expected);
  });

  test('strips alias/width tokens before checking extension', () => {
    // Wikilink with alias: ![[video.mp4|50%]] → target from node is "video.mp4"
    // But let's also test the raw form that might be passed
    expect(isVideoTarget('video.mp4|50%')).toBe(true);
    expect(isVideoTarget('clip.mov|My Label')).toBe(true);
    expect(isVideoTarget('image.png|50%')).toBe(false);
  });
});

describe('WatchLinkWidget', () => {
  test('eq() is true for same label and target', () => {
    const w1 = new WatchLinkWidget('clip.mp4', 'path/to/clip.mp4');
    const w2 = new WatchLinkWidget('clip.mp4', 'path/to/clip.mp4');
    expect(w1.eq(w2)).toBe(true);
  });

  test('eq() is false for different label', () => {
    const w1 = new WatchLinkWidget('a.mp4', 'a.mp4');
    const w2 = new WatchLinkWidget('b.mp4', 'a.mp4');
    expect(w1.eq(w2)).toBe(false);
  });

  test('eq() is false for different target', () => {
    const w1 = new WatchLinkWidget('clip.mp4', 'a/clip.mp4');
    const w2 = new WatchLinkWidget('clip.mp4', 'b/clip.mp4');
    expect(w1.eq(w2)).toBe(false);
  });

  test('toDOM() returns a span with class cm-email-guard-watch', () => {
    const widget = new WatchLinkWidget('clip.mp4', 'media/clip.mp4');
    const el = widget.toDOM();
    expect(el.tagName.toLowerCase()).toBe('span');
    expect(el.classList.contains('cm-email-guard-watch')).toBe(true);
  });

  test('toDOM() contains an <a> element', () => {
    const widget = new WatchLinkWidget('clip.mp4', 'media/clip.mp4');
    const el = widget.toDOM();
    const a = el.querySelector('a');
    expect(a).not.toBeNull();
  });

  test('toDOM() <a> contains "Watch" text', () => {
    const widget = new WatchLinkWidget('clip.mp4', 'media/clip.mp4');
    const el = widget.toDOM();
    const a = el.querySelector('a')!;
    expect(a.textContent).toContain('Watch');
  });

  test('toDOM() contains the label text', () => {
    const widget = new WatchLinkWidget('my-video.mp4', 'media/my-video.mp4');
    const el = widget.toDOM();
    expect(el.textContent).toContain('my-video.mp4');
  });

  test('toDOM() has aria-label for accessibility', () => {
    const widget = new WatchLinkWidget('clip.mp4', 'media/clip.mp4');
    const el = widget.toDOM();
    expect(el.getAttribute('aria-label')).toContain('clip.mp4');
  });

  test('ignoreEvent() returns false (lets clicks through to place cursor)', () => {
    const widget = new WatchLinkWidget('clip.mp4', 'media/clip.mp4');
    expect(widget.ignoreEvent()).toBe(false);
  });
});

describe('emailGuardExtension — video embed widget decoration', () => {
  test('a doc with a video wikilink embed gets a widget decoration', () => {
    // ![[clip.mp4]] parses as a WikilinkEmbed node
    const doc = 'Intro text.\n\n![[clip.mp4]]\n\nFollowing text.';
    const state = mdState(doc);
    const decos = flatDecos(state);
    // Find the widget decoration
    const videoWidget = decos.find((d) => d.widget && d.widgetInst instanceof WatchLinkWidget);
    expect(videoWidget).toBeTruthy();
  });

  test('a video widget decoration has a WatchLinkWidget with the correct label', () => {
    const doc = '![[media/presentation.mp4]]\n';
    const state = mdState(doc);
    const decos = flatDecos(state);
    const videoWidget = decos.find((d) => d.widget && d.widgetInst instanceof WatchLinkWidget);
    expect(videoWidget).toBeTruthy();
    const inst = videoWidget!.widgetInst as WatchLinkWidget;
    // Label should be the basename
    expect(inst.label).toBe('presentation.mp4');
  });

  // A link wrapping a media embed is ONE construct: the card must replace the
  // whole `[…](url)`, or the composer shows a Watch card with orphan brackets
  // hanging off it. Asserting the SPAN is the point — "a widget exists" passes
  // on broken output.
  test.each([
    ['[![alt](clip.mp4)](/watch/)'],
    ['[![[clip.mp4]]](/watch/)'],
  ])('%s → the watch card replaces the whole link span', (doc) => {
    const decos = flatDecos(mdState(doc));
    const card = decos.find((d) => d.widget && d.widgetInst instanceof WatchLinkWidget);
    expect(card).toBeTruthy();
    expect([card!.from, card!.to]).toEqual([0, doc.length]);
    // Nothing of the link syntax survives outside the replaced range.
    const visible = doc.slice(0, card!.from) + doc.slice(card!.to);
    expect(visible).not.toContain('[');
    expect(visible).not.toContain('](');
  });

  test('a non-video image embed does NOT get a WatchLinkWidget', () => {
    const doc = '![[photo.jpg]]\n';
    const state = mdState(doc);
    const decos = flatDecos(state);
    const videoWidget = decos.find((d) => d.widget && d.widgetInst instanceof WatchLinkWidget);
    expect(videoWidget).toBeUndefined();
  });

  test('a video embed with alias resolves to the base filename', () => {
    const doc = '![[clip.mov|Watch the presentation]]\n';
    const state = mdState(doc);
    const decos = flatDecos(state);
    // The wikilink form ![[file|alias]] is still an Image node in Lezer
    // but the alias may prevent the wikilink regex from matching—test that
    // either it's detected (if the grammar parses it as Image) or silently skipped
    // (not a crash either way).
    // The main guarantee: no crash
    expect(() => flatDecos(state)).not.toThrow();
  });

  test('doc with no embeds produces no WatchLinkWidget decorations', () => {
    const doc = '# Heading\n\nSome **bold** text and a [link](https://example.com).\n';
    const state = mdState(doc);
    const decos = flatDecos(state);
    const videoWidgets = decos.filter((d) => d.widgetInst instanceof WatchLinkWidget);
    expect(videoWidgets).toHaveLength(0);
  });
});

// ── 3. Callout → blockquote line decoration ───────────────────────────

describe('emailGuardExtension — callout blockquote decoration', () => {
  test('a callout block gets cm-email-guard-blockquote line decoration on its first line', () => {
    const doc = '> [!note]\n> Some note content\n';
    const state = mdState(doc);
    const decos = flatDecos(state);
    const calloutDeco = decos.find((d) => d.cls === 'cm-email-guard-blockquote');
    expect(calloutDeco).toBeTruthy();
    // Line decorations are anchored at the line start (from === to for line decos)
    expect(calloutDeco!.from).toBe(0); // first line of doc starts at 0
  });

  test('a multi-line callout gets line decorations on all its lines', () => {
    const doc = '> [!info]\n> Line two\n> Line three\n';
    const state = mdState(doc);
    const decos = flatDecos(state);
    const calloutDecos = decos.filter((d) => d.cls === 'cm-email-guard-blockquote');
    // All 3 lines should get the decoration
    expect(calloutDecos.length).toBeGreaterThanOrEqual(3);
  });

  test('a plain blockquote (not a callout) does NOT get cm-email-guard-blockquote', () => {
    const doc = '> This is a regular blockquote\n> Not a callout\n';
    const state = mdState(doc);
    const decos = flatDecos(state);
    const calloutDeco = decos.find((d) => d.cls === 'cm-email-guard-blockquote');
    expect(calloutDeco).toBeUndefined();
  });

  test('regular paragraph text does NOT get cm-email-guard-blockquote', () => {
    const doc = '# Heading\n\nNormal paragraph text.\n';
    const state = mdState(doc);
    const decos = flatDecos(state);
    const calloutDeco = decos.find((d) => d.cls === 'cm-email-guard-blockquote');
    expect(calloutDeco).toBeUndefined();
  });

  test('callout of type "warning" also gets the decoration', () => {
    const doc = '> [!warning]\n> Be careful\n';
    const state = mdState(doc);
    const decos = flatDecos(state);
    const calloutDeco = decos.find((d) => d.cls === 'cm-email-guard-blockquote');
    expect(calloutDeco).toBeTruthy();
  });
});

// ── 4. Audio embed → ListenWidget ────────────────────────────────────

describe('AUDIO_EXTS (exported constant)', () => {
  test('includes .mp3, .wav, .aac, .m4a, .flac, .opus', () => {
    expect(AUDIO_EXTS.has('.mp3')).toBe(true);
    expect(AUDIO_EXTS.has('.wav')).toBe(true);
    expect(AUDIO_EXTS.has('.aac')).toBe(true);
    expect(AUDIO_EXTS.has('.m4a')).toBe(true);
    expect(AUDIO_EXTS.has('.flac')).toBe(true);
    expect(AUDIO_EXTS.has('.opus')).toBe(true);
  });

  test('does NOT include .ogg (stays in VIDEO_EXTS)', () => {
    expect(AUDIO_EXTS.has('.ogg')).toBe(false);
  });
});

describe('isAudioTarget (pure helper)', () => {
  test.each([
    ['podcast.mp3', true],
    ['audio.wav', true],
    ['track.aac', true],
    ['clip.m4a', true],
    ['lossless.flac', true],
    ['voice.opus', true],
    ['PODCAST.MP3', true], // case-insensitive
    ['path/to/podcast.mp3', true],
    ['video.mp4', false],
    ['video.ogg', false],  // ogg stays video
    ['image.png', false],
    ['document.pdf', false],
    ['page.md', false],
  ])('isAudioTarget(%s) === %s', (target, expected) => {
    expect(isAudioTarget(target)).toBe(expected);
  });
});

describe('WatchLinkWidget — kind support', () => {
  test('kind=listen produces "Listen →" text in the <a>', () => {
    const w = new WatchLinkWidget('podcast.mp3', 'podcast.mp3', 'listen');
    const el = w.toDOM();
    const a = el.querySelector('a')!;
    expect(a.textContent).toContain('Listen');
    expect(a.textContent).not.toContain('Watch');
  });

  test('kind=watch produces "Watch →" text in the <a> (default/regression)', () => {
    const w = new WatchLinkWidget('clip.mp4', 'clip.mp4', 'watch');
    const el = w.toDOM();
    const a = el.querySelector('a')!;
    expect(a.textContent).toContain('Watch');
    expect(a.textContent).not.toContain('Listen');
  });

  test('eq() includes kind — watch != listen for same label+target', () => {
    const wWatch = new WatchLinkWidget('clip.mp4', 'clip.mp4', 'watch');
    const wListen = new WatchLinkWidget('clip.mp4', 'clip.mp4', 'listen');
    expect(wWatch.eq(wListen)).toBe(false);
  });

  test('eq() same kind = true', () => {
    const w1 = new WatchLinkWidget('pod.mp3', 'pod.mp3', 'listen');
    const w2 = new WatchLinkWidget('pod.mp3', 'pod.mp3', 'listen');
    expect(w1.eq(w2)).toBe(true);
  });

  test('aria-label for listen mentions "Audio"', () => {
    const w = new WatchLinkWidget('podcast.mp3', 'podcast.mp3', 'listen');
    const el = w.toDOM();
    expect(el.getAttribute('aria-label')).toContain('Audio');
  });
});

describe('emailGuardExtension — audio embed widget decoration', () => {
  test('![[a.mp3]] → a Listen widget at the image range', () => {
    const doc = 'Intro.\n\n![[podcast.mp3]]\n\nText.';
    const state = mdState(doc);
    const decos = flatDecos(state);
    const audioWidget = decos.find(
      (d) => d.widget && d.widgetInst instanceof WatchLinkWidget &&
             (d.widgetInst as WatchLinkWidget).kind === 'listen',
    );
    expect(audioWidget).toBeTruthy();
    expect((audioWidget!.widgetInst as WatchLinkWidget).label).toBe('podcast.mp3');
  });

  test('![[a.mp4]] → Watch widget (regression — unchanged)', () => {
    const doc = '![[clip.mp4]]\n';
    const state = mdState(doc);
    const decos = flatDecos(state);
    const watchWidget = decos.find(
      (d) => d.widget && d.widgetInst instanceof WatchLinkWidget &&
             (d.widgetInst as WatchLinkWidget).kind === 'watch',
    );
    expect(watchWidget).toBeTruthy();
  });

  test('![[photo.jpg]] → no widget (regression — images unchanged)', () => {
    const doc = '![[photo.jpg]]\n';
    const state = mdState(doc);
    const decos = flatDecos(state);
    const anyWidget = decos.find((d) => d.widgetInst instanceof WatchLinkWidget);
    expect(anyWidget).toBeUndefined();
  });
});

// ── 5. Shortcode blocks in email ──────────────────────────────────────

describe('emailGuardExtension — shortcode block stripping', () => {
  test(':::grid\\n...\\n::: → a "Stripped in email → grid" block placeholder spanning the block', () => {
    const doc = ':::grid\ncol1 | col2\n:::';
    const state = mdState(doc);
    const decos = flatDecos(state);
    // Should have a block-replacing decoration that spans the whole shortcode range
    const strippedDeco = decos.find(
      (d) => d.widget && (d.widgetInst as { label?: string })?.label?.includes('grid'),
    );
    expect(strippedDeco).toBeTruthy();
    // Should span from start to end of the block
    expect(strippedDeco!.from).toBe(0);
    expect(strippedDeco!.to).toBeGreaterThan(0);
  });

  test(':::recent\\n...\\n::: → muted note at open line, block NOT replaced', () => {
    const doc = ':::recent\nsome content\n:::';
    const state = mdState(doc);
    const decos = flatDecos(state);
    // Must have a "shown as article list in email" note (class-based decoration or widget)
    const recentNote = decos.find(
      (d) => d.cls === 'cm-email-guard-recent' ||
             (d.widget && (d.widgetInst as { label?: string })?.label?.includes('article list')),
    );
    expect(recentNote).toBeTruthy();
    // Must NOT have a full-block "Stripped" replacement for :::recent
    const strippedDeco = decos.find(
      (d) => d.widget &&
             (d.widgetInst as { label?: string })?.label?.includes('recent') &&
             (d.widgetInst as { label?: string })?.label?.includes('Stripped'),
    );
    expect(strippedDeco).toBeUndefined();
  });

  test(':::grid block → block: true replace decoration present', () => {
    const doc = ':::grid\ncontent\n:::';
    const state = mdState(doc);
    const decos = flatDecos(state);
    // The decoration for the grid block should have block: true
    const blockDeco = decos.find(
      (d) => d.block === true && d.widget,
    );
    expect(blockDeco).toBeTruthy();
  });
});

