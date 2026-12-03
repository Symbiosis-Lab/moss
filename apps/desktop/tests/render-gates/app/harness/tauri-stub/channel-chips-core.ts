/**
 * Stub for `@tauri-apps/api/core` behind the channel-chip gate: two channels,
 * and a post on which the engine says one of them cannot take the page. Every
 * call is recorded on `__ipcCalls`, so the spec can see that a click wrote nothing.
 */
const DUE = { at: 'goes', second: false };

export const HIDDEN = 'the page is reached only by its link (`search_engines: false`)';

const calls: string[] = [];
(globalThis as { __ipcCalls?: string[] }).__ipcCalls = calls;

export async function invoke(cmd: string): Promise<unknown> {
  calls.push(cmd);
  if (cmd === 'get_syndicator_plugins') {
    return [
      { name: 'matters', version: '1.0.0', capabilities: ['syndicate'] },
      { name: 'bluesky', version: '1.0.0', capabilities: ['syndicate'] },
    ];
  }
  if (cmd === 'is_builtin_channel_installed') return true;
  if (cmd === 'get_channel_icon' || cmd === 'load_plugin_icon') throw new Error('no icon');
  if (cmd === 'read_post_channels') {
    return [
      { channel: 'matters', on: false, origin: 'unavailable', reason: HIDDEN, rest: DUE, edit_goes: false },
      { channel: 'bluesky', on: true, origin: 'post', rest: DUE, edit_goes: false },
    ];
  }
  return undefined;
}
