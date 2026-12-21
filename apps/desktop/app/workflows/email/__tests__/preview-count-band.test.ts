import { describe, test, expect } from 'vitest';
import { previewCountBand } from '../audience-display';

describe('previewCountBand', () => {
  // Representative values
  test('40 → amber (too short)', () => expect(previewCountBand(40)).toBe('amber'));
  test('70 → neutral', () => expect(previewCountBand(70)).toBe('neutral'));
  test('92 → accent (sweet zone)', () => expect(previewCountBand(92)).toBe('accent'));
  test('120 → neutral', () => expect(previewCountBand(120)).toBe('neutral'));
  test('140 → amber (soft warn)', () => expect(previewCountBand(140)).toBe('amber'));
  test('160 → danger (too long)', () => expect(previewCountBand(160)).toBe('danger'));

  // Boundaries
  test('54 → amber (last amber before neutral)', () => expect(previewCountBand(54)).toBe('amber'));
  test('55 → neutral (first neutral)', () => expect(previewCountBand(55)).toBe('neutral'));
  test('84 → neutral (last neutral before accent)', () => expect(previewCountBand(84)).toBe('neutral'));
  test('85 → accent (first accent)', () => expect(previewCountBand(85)).toBe('accent'));
  test('100 → accent (last accent)', () => expect(previewCountBand(100)).toBe('accent'));
  test('101 → neutral (first neutral after accent)', () => expect(previewCountBand(101)).toBe('neutral'));
  test('130 → neutral (last neutral before amber)', () => expect(previewCountBand(130)).toBe('neutral'));
  test('131 → amber (first soft-warn amber)', () => expect(previewCountBand(131)).toBe('amber'));
  test('150 → amber (last amber before danger)', () => expect(previewCountBand(150)).toBe('amber'));
  test('151 → danger (first danger)', () => expect(previewCountBand(151)).toBe('danger'));
});
