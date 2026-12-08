/** Lights the Subscribers tab while its panel is closed: seta's newsletter status, read on the attention schedule. */

import { AttentionRefreshScheduler, type AttentionRefreshOptions } from '@symbiosis-lab/moss-ui/ui/shared/attention-refresh';
import { needsAttention, scene, type NewsletterStatus, type Result } from './newsletter-service';

const FIVE_MINUTES = 5 * 60_000;

export function watchNewsletterLamp(
  status: () => Promise<Result<NewsletterStatus>>,
  light: (lit: boolean) => void,
  options: Partial<AttentionRefreshOptions> = {},
): { ready: Promise<boolean>; stop(): void } {
  const scheduler = new AttentionRefreshScheduler({
    cadenceMs: FIVE_MINUTES,
    ...options,
    refresh: async () => {
      const answer = await status();
      if (answer.status !== 'ok') return false;
      // Only the resting scene matters here; the names feed words the lamp never shows.
      const resting = scene(answer.data, { at: 'rest' }, '', '');
      // No word from seta is unknown, not well: the lamp keeps what it showed.
      if (resting.name === 'offline') return false;
      light(needsAttention(resting));
      return true;
    },
  });
  scheduler.start();
  return { ready: scheduler.triggerBackground(), stop: () => scheduler.stop() };
}
