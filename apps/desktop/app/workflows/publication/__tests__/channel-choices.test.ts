import { test, expect, vi } from 'vitest';
import { ChannelChoices } from '../channel-choices';
import { setPostChannel, readPostChannels, type ChannelChoice } from '../../../platform/copies';

vi.mock('../../../platform/copies', () => ({
  setPostChannel: vi.fn(), readPostChannels: vi.fn(), removeCopy: vi.fn(), postAgain: vi.fn(),
}));

function answer(on: boolean) {
  const choice: ChannelChoice = {
    channel: 'matters', on, origin: on ? 'post' : 'left-out',
    rest: { at: 'goes', second: false }, edit_goes: true, opens_editor: false,
  };
  return { status: 'ok' as const, data: [choice] };
}

async function setup() {
  let folder = '/a';
  const paint = vi.fn();
  const choices = new ChannelChoices({
    page: () => ({ folder, source: 'one.md' }),
    paint,
  });
  vi.mocked(readPostChannels).mockResolvedValue(answer(false));
  await choices.refresh();
  return { choices, paint, move: (to = '/b') => { folder = to; } };
}

test('successful write survives a read started before it commits', async () => {
  const { choices, paint } = await setup();
  let finish!: () => void;
  vi.mocked(setPostChannel).mockImplementation(() => new Promise((resolve) => {
    finish = () => {
      vi.mocked(readPostChannels).mockResolvedValue(answer(true));
      resolve(answer(true));
    };
  }));
  const save = choices.toggle('matters', true);
  const read = choices.refresh();
  await Promise.resolve();
  finish();
  await Promise.all([save, read]);
  expect(choices.writing).toBe(false);
  expect(choices.settled).toBe(true);
  expect(paint).toHaveBeenLastCalledWith(answer(true).data);
});

test('same relative source in a different folder is unsettled', async () => {
  const { choices, move } = await setup();
  move();
  expect(choices.settled).toBe(false);
});

test('an unsuccessful channel read is unsettled', async () => {
  const { choices } = await setup();
  vi.mocked(readPostChannels).mockResolvedValue({ status: 'error', error: 'unreadable' });
  await choices.refresh();
  expect(choices.settled).toBe(false);
});

test('a visit ending cannot turn a committed write into a rejection or leave its old rows settled', async () => {
  const { choices, paint, move } = await setup();
  vi.mocked(setPostChannel).mockResolvedValueOnce(answer(true));
  const saving = choices.toggle('matters', true);
  move();
  expect(await saving).toEqual({ kind: 'committed', page: { folder: '/a', source: 'one.md' } });
  expect(paint).toHaveBeenCalledOnce();
  move('/a');
  expect(choices.settled).toBe(false);
});

test('no page rejects a write before a command is sent', async () => {
  const choices = new ChannelChoices({ page: () => null, paint: vi.fn() });
  expect(choices.settled).toBe(false);
  vi.mocked(setPostChannel).mockClear();
  expect(await choices.toggle('matters', true)).toEqual({ kind: 'rejected' });
  expect(setPostChannel).not.toHaveBeenCalled();
});

test.each(['command', 'transport'])('a %s failure may follow a write and causes a reread without retry', async (kind) => {
  const { choices, paint } = await setup();
  const write = vi.mocked(setPostChannel).mockClear();
  if (kind === 'command') write.mockResolvedValueOnce({ status: 'error', error: 'the post could not be read back' });
  else write.mockRejectedValueOnce(new Error('reply lost'));
  vi.mocked(readPostChannels).mockResolvedValue(answer(true));
  expect(await choices.toggle('matters', true)).toEqual({ kind: 'unknown', page: { folder: '/a', source: 'one.md' } });
  await vi.waitFor(() => expect(paint).toHaveBeenLastCalledWith(answer(true).data));
  expect(write).toHaveBeenCalledOnce();
});

test('a missing article and a failed read both drop targets, only a real list restores readiness', async () => {
  const { choices } = await setup();
  vi.mocked(readPostChannels)
    .mockResolvedValueOnce({ status: 'ok', data: null })
    .mockResolvedValueOnce({ status: 'error', error: 'unreadable' })
    .mockResolvedValueOnce({ status: 'ok', data: [] });
  expect(await choices.refresh()).toBe('unresolved');
  expect(choices.of('matters')).toBeUndefined();
  expect(choices.settled).toBe(false);
  expect(await choices.refresh()).toBe('failed');
  expect(choices.settled).toBe(false);
  expect(await choices.refresh()).toBe('ready');
  expect(choices.settled).toBe(true);
});

test('a replaced read reports that a newer answer won', async () => {
  const { choices } = await setup();
  const older = choices.refresh();
  const newer = choices.refresh();
  expect(await newer).toBe('ready');
  expect(await older).toBe('superseded');
});
