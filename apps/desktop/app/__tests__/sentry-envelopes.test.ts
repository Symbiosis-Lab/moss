/**
 * What leaves the shell, read from the envelopes.
 *
 * Without a yes, the shell's Sentry client sends nothing at all: not an
 * error, and not the session or dropped-event reports the SDK sends on its
 * own, which never pass through beforeSend. Runs the real SDK with a transport
 * that records every envelope instead of sending it.
 */

import { test, expect, vi } from 'vitest';

const { sent } = vi.hoisted(() => ({ sent: [] as string[] }));

vi.mock('@sentry/browser', async (importOriginal) => {
  const real = await importOriginal<typeof import('@sentry/browser')>();
  const transport = () => ({
    send: async (envelope: unknown) => {
      sent.push(JSON.stringify(envelope));
      return {};
    },
    flush: async () => true,
  });
  return { ...real, init: (options: Record<string, unknown>) => real.init({ ...options, transport }) };
});

import * as Sentry from '@sentry/browser';
import { initSentry, _resetForTesting } from '../sentry-init';

test('a planted title in the console, a click, an address or an error is in no envelope', async () => {
  const fetched = globalThis.fetch;
  globalThis.fetch = (async () => new Response('ok')) as typeof fetch;
  _resetForTesting();
  initSentry('https://key@crash.example.com/1', async () => true, 'moss@0.0.0');
  console.warn('[publish] could not read', '/Users/mira/Leaving the harbour.md', { title: 'Leaving the harbour' });
  document.body.innerHTML = '<button aria-label="Leaving the harbour">t</button>';
  document.querySelector('button')!.click();
  await fetch('https://mira.example/leaving-the-harbour');
  history.pushState({}, '', '/editor?file=Leaving%20the%20harbour.md');
  Sentry.addBreadcrumb({ message: 'Leaving the harbour' });
  Sentry.setTag('page', 'Leaving the harbour');
  Sentry.captureException(new Error('cannot open Leaving the harbour.md'));
  await Sentry.flush(1000);
  globalThis.fetch = fetched;
  expect(sent).toHaveLength(1);
  expect(sent[0]).toContain('"type":"Error"');
  expect(sent[0]).not.toMatch(/harbour|mira/i);
  sent.length = 0;
});

test('without a yes no envelope of any kind leaves the shell', async () => {
  _resetForTesting();
  initSentry('https://key@crash.example.com/1', async () => false, 'moss@0.0.0');
  Sentry.captureException(new Error('boom for alice@example.com'));
  await Sentry.flush(1000); // the drop is recorded once beforeSend has answered
  // Client reports of dropped events flush when the page is hidden.
  Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => 'hidden' });
  document.dispatchEvent(new Event('visibilitychange'));
  await Sentry.flush(1000);
  expect(sent).toEqual([]);
});
