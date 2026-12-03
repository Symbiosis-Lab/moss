import { describe, it, expect, vi, beforeEach } from 'vitest';

const { mockGet, mockSet } = vi.hoisted(() => ({ mockGet: vi.fn(), mockSet: vi.fn() }));
vi.mock('../../../bindings', () => ({
  commands: {
    emailGetSendMode: (...a: unknown[]) => mockGet(...a),
    emailSetSendMode: (...a: unknown[]) => mockSet(...a),
  },
}));

import { normalizeEmailSendMode } from '../normalize-send-mode';

describe('normalizeEmailSendMode', () => {
  beforeEach(() => {
    mockGet.mockReset();
    mockSet.mockReset();
    mockSet.mockResolvedValue({ status: 'ok', data: null });
  });

  it('resets a stored "test" mode to "all"', async () => {
    mockGet.mockResolvedValue({ status: 'ok', data: { mode: 'test', address: 'me@example.com' } });
    await normalizeEmailSendMode('/p');
    expect(mockSet).toHaveBeenCalledWith('/p', { mode: 'all' });
  });

  it('resets a stored "scope" mode to "all"', async () => {
    mockGet.mockResolvedValue({ status: 'ok', data: { mode: 'scope', value: 'en' } });
    await normalizeEmailSendMode('/p');
    expect(mockSet).toHaveBeenCalledWith('/p', { mode: 'all' });
  });

  it('does nothing when already "all"', async () => {
    mockGet.mockResolvedValue({ status: 'ok', data: { mode: 'all' } });
    await normalizeEmailSendMode('/p');
    expect(mockSet).not.toHaveBeenCalled();
  });

  it('does nothing for an empty project path', async () => {
    await normalizeEmailSendMode('');
    expect(mockGet).not.toHaveBeenCalled();
    expect(mockSet).not.toHaveBeenCalled();
  });

  it('does not throw when the get fails', async () => {
    mockGet.mockResolvedValue({ status: 'error', error: 'boom' });
    await expect(normalizeEmailSendMode('/p')).resolves.toBeUndefined();
    expect(mockSet).not.toHaveBeenCalled();
  });
});
