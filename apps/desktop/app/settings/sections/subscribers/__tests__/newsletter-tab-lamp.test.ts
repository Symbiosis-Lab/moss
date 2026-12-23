import { describe, expect, it, vi } from 'vitest';
import { watchNewsletterLamp } from '../newsletter-tab-lamp';
import type { Connection, NewsletterStatus, Result } from '../newsletter-service';

const connection = (over: Partial<Connection>): Connection => ({
  state: 'connected', pausedFor: null, account: 'a', list: 'Readers', canSend: true, sender: null, senders: [], fromMoss: null, ...over,
});
const ok = (connection: Connection | null): Result<NewsletterStatus> =>
  ({ status: 'ok', data: { service: 'sendgrid', seta: { connection, waiting: 0 } } });

const quiet = {
  addVisibilityChangeListener: () => () => {}, addFocusChangeListener: () => () => {}, addOnlineListener: () => () => {},
  isHidden: () => true, isFocused: () => false, setTimeoutFn: () => 0, clearTimeoutFn: () => {},
};

async function lampFor(answer: Result<NewsletterStatus>): Promise<ReturnType<typeof vi.fn>> {
  const light = vi.fn();
  const lamp = watchNewsletterLamp(async () => answer, light, quiet);
  await lamp.ready;
  lamp.stop();
  return light;
}

describe('watchNewsletterLamp', () => {
  it('lights the tab when seta has paused sending', async () => {
    expect(await lampFor(ok(connection({ pausedFor: 'key' })))).toHaveBeenCalledWith(true);
  });

  it('lights the tab when the service refused the sender', async () => {
    expect(await lampFor(ok(connection({ fromMoss: { about: 'sender' } })))).toHaveBeenCalledWith(true);
  });

  it('puts the lamp out for a working connection', async () => {
    expect(await lampFor(ok(connection({})))).toHaveBeenCalledWith(false);
  });

  it('leaves the lamp alone when seta does not answer', async () => {
    expect(await lampFor({ status: 'error', error: 'offline' })).not.toHaveBeenCalled();
    expect(await lampFor({ status: 'ok', data: { service: 'sendgrid', seta: null } })).not.toHaveBeenCalled();
  });
});
