import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { createInfoRow } from '../settings-ui';

export interface BackgroundPollerOptions {
  /** Returns the container element to append the offline hint to, or null if unmounted */
  hintContainer: () => HTMLElement | null;
  /** Called when connectivity returns (window 'online') or tab becomes visible after a failure */
  onRetry: () => void;
}

/** Why a poll produced nothing: the network is down, the server answered and said no, or a plugin said why in its own words. */
export type PollFailure = 'offline' | 'refused' | { words: string };

const sameFailure = (a: PollFailure, b: PollFailure): boolean =>
  typeof a === 'object' && typeof b === 'object' ? a.words === b.words : a === b;

/**
 * Seta errors reach the frontend as their Display text. A transport failure
 * (`HTTP request failed`, `I/O error`) is the only kind that means offline; an
 * answer from the server (`API error: 403 - ...`, identity, quota) is not.
 * A call that threw (`null`) never reached a verdict, so it stays offline.
 */
export function classifyPollFailure(
  results: Array<{ status: string; error?: unknown } | null | undefined>,
): PollFailure {
  const answeredNo = results.some(
    (r) =>
      r?.status === 'error' &&
      typeof r.error === 'string' &&
      !/^(HTTP request failed|I\/O error)/.test(r.error),
  );
  return answeredNo ? 'refused' : 'offline';
}

export class BackgroundPoller {
  private _options: BackgroundPollerOptions;
  private _hintEl: HTMLElement | null = null;
  private _hintKind: PollFailure = 'offline';
  private _onOnline: () => void;
  private _onVisibilityChange: () => void;

  constructor(options: BackgroundPollerOptions) {
    this._options = options;

    // Only retry the FAILED poll on reconnect / re-focus. If the offline hint
    // is not showing, the section is healthy and there is nothing to retry.
    this._onOnline = () => {
      if (this._hintEl !== null) {
        this._options.onRetry();
      }
    };

    this._onVisibilityChange = () => {
      if (!document.hidden && this._hintEl !== null) {
        this._options.onRetry();
      }
    };
  }

  /** Wire retry hooks: window 'online' + document 'visibilitychange'. Both fire
   *  onRetry only while the offline hint is showing (i.e. a poll has failed). */
  start(): void {
    window.addEventListener('online', this._onOnline);
    document.addEventListener('visibilitychange', this._onVisibilityChange);
  }

  /**
   * Append the offline hint to hintContainer(), if not already present.
   *
   * Enters through the same label+body row shape every other occupant of a
   * `.moss-info-grid` uses (`createInfoRow`), with an empty label — a bare
   * `<p>` auto-placed into the grid instead landed in the 9rem label column
   * and wrapped mid-sentence.
   */
  showOfflineHint(failure: PollFailure = 'offline'): void {
    if (this._hintEl) {
      if (sameFailure(this._hintKind, failure)) return;
      this.clearOfflineHint();
    }
    const container = this._options.hintContainer();
    if (!container) return;
    const p = document.createElement('p');
    p.className = 'moss-settings-poll-hint';
    p.textContent = typeof failure === 'object' ? failure.words : t(failure === 'refused' ? 'deployment.poll.refused' : 'setup.offline_banner');
    this._hintKind = failure;
    const row = createInfoRow('', p);
    container.appendChild(row);
    this._hintEl = row;
  }

  /** Remove the offline hint element if present */
  clearOfflineHint(): void {
    if (this._hintEl) {
      this._hintEl.remove();
      this._hintEl = null;
    }
  }

  /** Remove event listeners and hint element */
  destroy(): void {
    window.removeEventListener('online', this._onOnline);
    document.removeEventListener('visibilitychange', this._onVisibilityChange);
    this.clearOfflineHint();
  }
}
