import { describe, it, expect, vi, beforeAll, beforeEach } from 'vitest';
import { bindCadenceListener } from '../cadence-listener';

function setDocumentHidden(hidden: boolean): void {
  Object.defineProperty(document, 'hidden', { value: hidden, writable: true, configurable: true });
}

describe('bindCadenceListener — initial report at bind time', () => {
  beforeEach(() => {
    setDocumentHidden(false);
  });

  it('reports "live" immediately when bound while visible', () => {
    setDocumentHidden(false);
    const report = vi.fn();
    bindCadenceListener(report);
    expect(report).toHaveBeenCalledWith('live');
  });

  it('reports "background" immediately when bound while already hidden (tray start / show-after-paint)', () => {
    setDocumentHidden(true);
    const report = vi.fn();
    bindCadenceListener(report);
    expect(report).toHaveBeenCalledWith('background');
  });
});

describe('bindCadenceListener — transitions', () => {
  const report = vi.fn();

  // Bound once — the listener is meant to live for the app's whole life, so
  // binding it again per test would accumulate duplicate listeners on the
  // shared jsdom `document` instead of testing the real one-listener shape.
  beforeAll(() => {
    bindCadenceListener(report);
  });

  beforeEach(() => {
    report.mockClear();
    setDocumentHidden(false);
  });

  it('reports "background" when the document becomes hidden', () => {
    setDocumentHidden(true);
    document.dispatchEvent(new Event('visibilitychange'));

    expect(report).toHaveBeenCalledWith('background');
  });

  it('reports "live" when the document becomes visible again', () => {
    setDocumentHidden(true);
    document.dispatchEvent(new Event('visibilitychange'));
    setDocumentHidden(false);
    document.dispatchEvent(new Event('visibilitychange'));

    expect(report).toHaveBeenLastCalledWith('live');
  });
});
