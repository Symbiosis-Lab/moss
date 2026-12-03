import { describe, it, expect, vi } from 'vitest';
import { LoginAutoOpen } from '../login-auto-open';

function setup(panelOpen = false) {
  const connect = vi.fn().mockResolvedValue(undefined);
  const auto = new LoginAutoOpen(() => panelOpen, connect, vi.fn());
  return { auto, connect };
}

describe('LoginAutoOpen', () => {
  it('opens the login of the plugin the build named', () => {
    const { auto, connect } = setup();
    auto.needsConnection('/site', 'xcom');
    expect(connect.mock.calls).toEqual([['xcom']]);
  });

  it('opens each plugin once per folder, until the folder changes', () => {
    const { auto, connect } = setup();
    auto.needsConnection('/site', 'matters');
    auto.needsConnection('/site', 'matters');
    auto.needsConnection('/site', 'substack');
    auto.reset();
    auto.needsConnection('/site', 'matters');
    expect(connect.mock.calls).toEqual([['matters'], ['substack'], ['matters']]);
  });

  it('opens nothing over an open panel, and does not retry on the next build', () => {
    let open = true;
    const connect = vi.fn().mockResolvedValue(undefined);
    const auto = new LoginAutoOpen(() => open, connect, vi.fn());
    auto.needsConnection('/site', 'matters');
    open = false;
    auto.needsConnection('/site', 'matters');
    expect(connect).not.toHaveBeenCalled();
  });
});
