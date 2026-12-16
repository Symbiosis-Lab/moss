import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, test } from 'vitest';
import {
  areaOfPosition,
  pictureFraming, pictureWithWhole, pictureWithPosition, framingOfSegments, pointOfPosition, segmentsWithPosition,
} from '../image-position';

type Expected = string | { focus: [number, number] } | { area: [number, number, number, number] } | null;
interface Vectors {
  position_words: { input: string; position: Expected; note: string }[];
  frame_segments: { input: string; fit: string | null; position: Expected; align: string | null; note: string }[];
  embed_writes: { embed: string; word: string; written: string; note: string }[];
}

// moss's own answers (crates/moss-core/tests/it/position_vectors.rs checks the parser against this file).
const vectors = JSON.parse(readFileSync(
  (import.meta.dirname + "/../../../../../../moss-syntax/fixtures/position.vectors.json"), 'utf8',
)) as Vectors;

/** A name stands for a point on a 3x3 grid: its words say which edge each axis sits on. */
function pointOfName(name: string): { x: number; y: number } {
  const words = name.split('-');
  const x = words.includes('left') ? 0 : words.includes('right') ? 100 : 50;
  const y = words.includes('top') ? 0 : words.includes('bottom') ? 100 : 50;
  return { x, y };
}

function expectPoint(actual: ReturnType<typeof pointOfPosition>, expected: Expected) {
  if (expected === null) return expect(actual).toBeNull();
  if (typeof expected === 'object' && 'area' in expected) {
    const [x, y, w, h] = expected.area;
    return expect(actual).toEqual({ x: x + Math.ceil(w / 2), y: y + Math.ceil(h / 2) });
  }
  const want = typeof expected === 'string' ? pointOfName(expected) : { x: expected.focus[0], y: expected.focus[1] };
  expect(actual).toEqual(want);
}

describe('the grammar agrees with moss position vectors', () => {
  test('the vectors loaded', () => {
    expect(vectors.position_words.length).toBeGreaterThan(30);
    expect(vectors.frame_segments.length).toBeGreaterThan(20);
  });

  test.each(vectors.position_words.map((v) => [v.input, v] as const))('position word %j', (_, v) => {
    expectPoint(pointOfPosition(v.input), v.position);
  });

  test.each(vectors.frame_segments.map((v) => [v.input, v] as const))('frame segment %j', (_, v) => {
    expectPoint(pointOfPosition(framingOfSegments([v.input]).word ?? ''), v.position);
    // A segment moss reads anything from is the frame's options, so a new position joins it
    // rather than becoming a segment of its own (an unknown word is a caption, left alone).
    const isFrame = v.fit !== null || v.position !== null || v.align !== null || v.input.startsWith('color=');
    expect(segmentsWithPosition([v.input], 'center')).toHaveLength(isFrame ? 1 : 2);
  });
});

describe('an area word', () => {
  test('an area word reads as its rectangle, and a malformed one as none', () => {
    for (const r of vectors.position_words) {
      const want = typeof r.position === 'object' && r.position !== null && 'area' in r.position ? r.position.area : null;
      const got = areaOfPosition(r.input);
      expect(got === null ? null : [got.x, got.y, got.w, got.h], r.input).toEqual(want);
    }
  });
});

describe('segmentsWithPosition', () => {
  test('replaces the position and keeps the other keywords', () => {
    expect(segmentsWithPosition(['cover top'], 'focus:20%,62%')).toEqual(['cover focus:20%,62%']);
    expect(segmentsWithPosition(['cover bottom-left'], 'center')).toEqual(['cover center']);
  });
  test('removes both words of a two-word position', () => {
    expect(segmentsWithPosition(['top left cover'], 'bottom')).toEqual(['bottom cover']);
  });
  test('keeps a width segment and a caption segment untouched', () => {
    expect(segmentsWithPosition(['50%', 'cover top'], 'left')).toEqual(['50%', 'cover left']);
    expect(segmentsWithPosition(['Left hand, 1998', 'cover'], 'top')).toEqual(['Left hand, 1998', 'cover top']);
  });
  test('adds to the frame segment when there is no position, else a segment of its own', () => {
    expect(segmentsWithPosition(['cover'], 'top')).toEqual(['cover top']);
    expect(segmentsWithPosition(['50%'], 'top')).toEqual(['50%', 'top']);
    expect(segmentsWithPosition([], 'top')).toEqual(['top']);
  });
});

describe('embeds', () => {
  test('a wikilink embed with no pipe gains one', () => {
    expect(pictureWithPosition('![[photo.jpg]]', 'focus:20%,62%')).toBe('![[photo.jpg|focus:20%,62%]]');
  });
  test('a wikilink embed keeps its other options', () => {
    expect(pictureWithPosition('![[photo.jpg|cover top]]', 'bottom-right')).toBe('![[photo.jpg|cover bottom-right]]');
    expect(pictureWithPosition('![[photo.jpg|focus:1%,2%|50%]]', 'center')).toBe('![[photo.jpg|center|50%]]');
  });
  test.each(vectors.embed_writes)('$note', (v) => {
    expect(pictureWithPosition(v.embed, v.word)).toBe(v.written);
  });
  test('a markdown image reads its position from its brackets', () => {
    expect(pictureFraming('![a view|cover top](photo.jpg)').word).toBe('top');
    expect(pictureFraming('![top](photo.jpg)').word).toBeNull();
  });
  test('text that is not an embed is returned as it was', () => {
    expect(pictureWithPosition('plain', 'top')).toBe('plain');
  });
  test('reads the position back', () => {
    expect(pictureFraming('![[photo.jpg|cover top]]').word).toBe('top');
    expect(pictureFraming('![[photo.jpg|focus:20%,62%]]').word).toBe('focus:20%,62%');
    expect(pictureFraming('![[photo.jpg|cover]]').word).toBeNull();
    expect(pictureFraming('![[photo.jpg]]').word).toBeNull();
  });
});

describe('an embed\'s framing', () => {
  test('reads the position word as written and whether the picture shows whole', () => {
    expect(pictureFraming('![[a.jpg|focus:10%,20%,30%,40%|whole]]')).toEqual({ word: 'focus:10%,20%,30%,40%', whole: true });
    expect(pictureFraming('![a view|top-left](a.jpg)')).toEqual({ word: 'top-left', whole: false });
    expect(pictureFraming('![[a.jpg|60%]]')).toEqual({ word: null, whole: false });
  });
  test('whole is added to the frame words, or taken off, and nothing else moves', () => {
    expect(pictureWithWhole('![[a.jpg|60%]]', true)).toBe('![[a.jpg|60%|whole]]');
    expect(pictureWithWhole('![[a.jpg|focus:1%,2%|whole]]', false)).toBe('![[a.jpg|focus:1%,2%]]');
    expect(pictureWithWhole('![[a.jpg|cover whole]]', false)).toBe('![[a.jpg|cover]]');
    expect(pictureWithWhole('![[a.jpg]]', true)).toBe('![[a.jpg|whole]]');
  });
});

describe("a fence's picture attribute", () => {
  test('its frame words are read after the path, and a bare value is kept bare', () => {
    expect(pictureFraming('image="a.jpg|focus:1%,2%,3%,4%|whole"')).toEqual({ word: 'focus:1%,2%,3%,4%', whole: true });
    expect(pictureFraming('image=a.jpg')).toEqual({ word: null, whole: false });
    expect(pictureWithWhole('image="a.jpg|whole"', false)).toBe('image=a.jpg');
  });
  test('a new position is quoted, with any quote or backslash in the path escaped', () => {
    expect(pictureWithPosition('image=a.jpg', 'top')).toBe('image="a.jpg|top"');
    expect(pictureWithPosition('image="my \\"best\\".jpg"', 'focus:5%,6%')).toBe('image="my \\"best\\".jpg|focus:5%,6%"');
  });
});
