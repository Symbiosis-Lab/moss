/**
 * Stub for `@tauri-apps/api/core` in the channel-picker gate: the roster is
 * the one the harness put on `__mossRoster`, and adding or removing a plugin
 * flips its `installed` there, so the shipped page repaints from it.
 */
type Row = { id: string; installed: boolean };

export async function invoke(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  const roster = (globalThis as { __mossRoster?: Row[] }).__mossRoster ?? [];
  const set = (installed: boolean): null => {
    const row = roster.find((r) => r.id === (args?.pluginId ?? args?.channelId));
    if (row) row.installed = installed;
    return null;
  };
  if (cmd === 'get_available_channels') return structuredClone(roster);
  // A new user's config: preview features off.
  if (cmd === 'get_app_config') return {};
  // No icon: the tile falls back to the name's first letter.
  if (cmd === 'get_channel_icon') throw 'no icon';
  if (cmd === 'install_plugin' || cmd === 'install_builtin_channel') return set(true);
  if (cmd === 'uninstall_plugin' || cmd === 'uninstall_builtin_channel') return set(false);
  if (cmd === 'set_deploy_target') {
    (globalThis as { __mossDeployTarget?: unknown }).__mossDeployTarget = args?.targetId;
    return null;
  }
  return undefined;
}
