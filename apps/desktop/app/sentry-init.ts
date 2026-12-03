/**
 * Crash reporting for the app shell. Errors only: no tracing, replay,
 * sessions or client reports. The DSN is `window.__MOSS_APP__.sentry_dsn`,
 * injected by Rust (the same one the Rust side reports to).
 *
 * Rust holds the person's answer, given in the launcher, another webview.
 * `beforeSend` asks for it as each event is about to go, so a new answer holds
 * at once; no answer from Rust is a no.
 */

import * as Sentry from '@sentry/browser';
import type { ErrorEvent, Exception, StackFrame } from '@sentry/browser';

/** An error's name is free text, so only the engine's own pass. */
const ERROR_TYPES = new Set([
  'Error', 'AggregateError', 'DOMException', 'EvalError', 'InternalError', 'RangeError',
  'ReferenceError', 'SyntaxError', 'TypeError', 'URIError', 'UnhandledRejection',
]);

/** The app's own bundle, as `bundle_position` in log_report/gate.rs reads it. */
const BUNDLE = /^(?:tauri:\/\/localhost|https?:\/\/tauri\.localhost)\/assets\/[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)*\.js$/;
const FUNCTION = /^[A-Za-z0-9_$.<>]+$/;

function keepFrame(f: StackFrame): StackFrame {
  if (!f.filename || !BUNDLE.test(f.filename)) return { filename: '<other>' };
  return {
    filename: f.filename,
    function: f.function !== undefined && FUNCTION.test(f.function) ? f.function : '<other>',
    ...(f.lineno !== undefined ? { lineno: f.lineno } : {}),
    ...(f.colno !== undefined ? { colno: f.colno } : {}),
  };
}

function keepException(e: Exception): Exception {
  return {
    type: e.type !== undefined && ERROR_TYPES.has(e.type) ? e.type : 'Error',
    ...(e.stacktrace ? { stacktrace: { frames: (e.stacktrace.frames ?? []).map(keepFrame) } } : {}),
  };
}

/**
 * The event rebuilt from the keys a report may hold. JavaScript cannot tell a
 * constant message from a built one, so no message leaves.
 */
function keepNamed(e: ErrorEvent): ErrorEvent | null {
  const values = e.exception?.values;
  if (!values?.length) return null;
  const agent = e.request?.headers?.['User-Agent'];
  return {
    type: undefined,
    event_id: e.event_id,
    level: e.level,
    timestamp: e.timestamp,
    platform: e.platform,
    release: e.release,
    environment: e.environment,
    sdk: e.sdk && { name: e.sdk.name, version: e.sdk.version },
    ...(agent !== undefined ? { request: { headers: { 'User-Agent': agent } } } : {}),
    exception: { values: values.map(keepException) },
  };
}

let initialized = false;

const ANSWER_WAIT_MS = 1000;

/** Whether `maySend` says yes in time. */
async function saysYes(maySend: () => Promise<boolean>): Promise<boolean> {
  const late = new Promise<false>((no) => setTimeout(() => no(false), ANSWER_WAIT_MS));
  return (await Promise.race([maySend(), late])) === true;
}

/**
 * Start the client once. `maySend` reads the person's current answer.
 * `release` is in Sentry form, e.g. "moss@0.7.9", to match the Rust side.
 */
export function initSentry(dsn: string, maySend: () => Promise<boolean>, release?: string): void {
  if (initialized) return;
  initialized = true;

  Sentry.init({
    dsn,
    ...(release !== undefined ? { release } : {}),
    // Console arguments, clicked labels and addresses are free text. The
    // shell's warnings and errors reach the Rust log, whose gate keeps where
    // in the bundle they came from.
    integrations: (defaults) => defaults.filter((i) => i.name !== 'Breadcrumbs'),
    maxBreadcrumbs: 0,
    tracesSampleRate: 0,
    // Session and dropped-event reports bypass beforeSend.
    autoSessionTracking: false,
    sendClientReports: false,
    async beforeSend(event) {
      try {
        return (await saysYes(maySend)) ? keepNamed(event) : null;
      } catch {
        return null;
      }
    },
  });
}

/** @internal Unit tests only: allow another `initSentry`. */
export function _resetForTesting(): void {
  initialized = false;
}
