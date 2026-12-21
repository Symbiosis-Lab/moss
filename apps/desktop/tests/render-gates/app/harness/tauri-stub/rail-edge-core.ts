/**
 * Stub for `@tauri-apps/api/core` behind the overlay-edge gate: a rail of
 * channels with LinkedIn among them, chosen on the post itself.
 */
const DUE = { at: 'goes', second: false };

const MARK = '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M4 4h16v16H4z"/></svg>';
const CHANNELS = ['bluesky', 'linkedin', 'substack'];

let linkedin = true;
const rows = () => CHANNELS.map((channel) => {
  const on = channel !== 'linkedin' || linkedin;
  return { channel, on, origin: on ? 'post' : null, rest: DUE, edit_goes: false };
});

export async function invoke(cmd: string, args?: { channel?: string; on?: boolean }): Promise<unknown> {
  if (cmd === 'get_syndicator_plugins') {
    return CHANNELS.map((name) => ({ name, version: '1.0.0', capabilities: ['syndicate'] }));
  }
  if (cmd === 'is_builtin_channel_installed') return true;
  if (cmd === 'get_channel_icon') return MARK;
  if (cmd === 'load_plugin_icon') throw new Error('no icon');
  if (cmd === 'read_post_channels') return rows();
  if (cmd === 'set_post_channel') {
    if (args?.channel === 'linkedin') linkedin = args.on === true;
    return rows();
  }
  return undefined;
}
