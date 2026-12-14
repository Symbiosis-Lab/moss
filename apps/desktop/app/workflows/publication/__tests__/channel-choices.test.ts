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
  return { choices, paint, move: () => { folder = '/b'; } };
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
