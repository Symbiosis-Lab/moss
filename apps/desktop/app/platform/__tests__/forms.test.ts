import { describe, it, expect, vi, beforeEach } from 'vitest';

const { requestForms, emailListForms } = vi.hoisted(() => ({ requestForms: vi.fn(), emailListForms: vi.fn() }));
vi.mock('../../bindings', () => ({ commands: { requestForms, emailListForms, requestFormEntries: vi.fn(), emailFormResponses: vi.fn(), emailRetryDelivery: vi.fn() } }));

import { formsCommands } from '../forms';

const form = (scope: string) => ({ scope, pages: [], responses: 1, notSent: 0, questions: null, sentTo: null });
const ok = <T>(data: T) => ({ status: 'ok' as const, data });

beforeEach(() => vi.clearAllMocks());

describe('listForms', () => {
  it('lists the request forms on a site seta cannot answer for', async () => {
    requestForms.mockResolvedValue(ok([form('report')]));
    emailListForms.mockRejectedValue(new Error('no newsletter'));
    expect(await formsCommands.listForms('/site')).toEqual(ok([{ ...form('report'), kind: 'request' }]));
    emailListForms.mockResolvedValue({ status: 'error', error: 'offline' });
    expect(await formsCommands.listForms('/site')).toEqual(ok([{ ...form('report'), kind: 'request' }]));
  });

  it('lists subscribe forms first, each tagged with its kind', async () => {
    requestForms.mockResolvedValue(ok([form('report')]));
    emailListForms.mockResolvedValue(ok([form('')]));
    const listed = await formsCommands.listForms('/site');
    expect(listed.status === 'ok' && listed.data.map((f) => `${f.kind}:${f.scope}`)).toEqual(['subscribe:', 'request:report']);
  });

  it("says seta's reason when nothing is left to list", async () => {
    requestForms.mockResolvedValue(ok([]));
    emailListForms.mockResolvedValue({ status: 'error', error: 'HTTP 404' });
    expect(await formsCommands.listForms('/site')).toEqual({ status: 'error', error: 'HTTP 404' });
  });
});
