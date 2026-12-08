/**
 * Stub for `@tauri-apps/api/core` behind the channel-chip gate: four channels,
 * and a post on which the engine says three of them cannot take the page. Every
 * call is recorded on `__ipcCalls`, so the spec can see that a click wrote nothing.
 * The icons paint the way real channel logos do: a pale brand gradient, a
 * hardcoded brand colour, and `currentColor`.
 */
const DUE = { at: 'goes', second: false };

export const HIDDEN = 'the page is reached only by its link (`search_engines: false`)';

const ICONS: Record<string, string> = {
  matters: `<svg viewBox="0 0 24 24" width="24" height="24"><defs>
    <linearGradient id="g" x1="0" x2="1"><stop offset="0" stop-color="#d7eae1"/><stop offset="1" stop-color="#79b1a6"/></linearGradient>
    <linearGradient id="o" x1="0" x2="1"><stop offset="0" stop-color="#f4e2bc"/><stop offset="1" stop-color="#bf9f5e"/></linearGradient></defs>
    <circle cx="9" cy="12" r="7" fill="url(#o)"/><circle cx="15" cy="12" r="7" fill="url(#g)"/></svg>`,
  bluesky: '<svg viewBox="0 0 24 24" fill="#0085FF"><path d="M3 4h18v16H3z"/></svg>',
  substack: '<svg viewBox="0 0 24 24" fill="#FF6719"><path d="M4 3h16v3H4zm0 5h16v3H4zm0 5h16v8l-8-4-8 4z"/></svg>',
  threads: '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20zm0 4a6 6 0 1 1 0 12 6 6 0 0 1 0-12z"/></svg>',
};

const calls: string[] = [];
(globalThis as { __ipcCalls?: string[] }).__ipcCalls = calls;

export async function invoke(cmd: string, args?: { channelId?: string }): Promise<unknown> {
  calls.push(cmd);
  if (cmd === 'get_syndicator_plugins') {
    return [
      { name: 'matters', version: '1.0.0', capabilities: ['syndicate'] },
      { name: 'bluesky', version: '1.0.0', capabilities: ['syndicate'] },
      { name: 'substack', version: '1.0.0', capabilities: ['syndicate'] },
      { name: 'threads', version: '1.0.0', capabilities: ['syndicate'] },
    ];
  }
  if (cmd === 'is_builtin_channel_installed') return true;
  if (cmd === 'get_channel_icon') return ICONS[args?.channelId ?? ''];
  if (cmd === 'load_plugin_icon') throw new Error('no icon');
  if (cmd === 'read_post_channels') {
    return [
      { channel: 'matters', on: false, origin: 'unavailable', reason: HIDDEN, rest: DUE, edit_goes: false },
      { channel: 'bluesky', on: true, origin: 'post', rest: DUE, edit_goes: false },
      { channel: 'substack', on: false, origin: 'unavailable', reason: HIDDEN, rest: DUE, edit_goes: false },
      { channel: 'threads', on: false, origin: 'unavailable', reason: HIDDEN, rest: DUE, edit_goes: false },
    ];
  }
  return undefined;
}
