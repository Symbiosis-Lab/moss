/**
 * Stub for `@tauri-apps/api/core` in the plugin-site-settings gate: the
 * plugin's table comes from the fixture the harness put on `__mossSiteValues`,
 * and every write is recorded on `__mossSiteWrites` so the spec can read what
 * the shipped form sent. The catalog's answer is `__mossChannels`, held until the spec resolves
 * `__mossChannelsHeld`, so a gate can watch the page while the answer is on its way.
 * A site secret's state is `__mossSecret`; a set waits on `__mossSecretHeld` when
 * the spec holds it, and `__mossSecretRefusal` or `__mossSecretStatusFails`, as a
 * Tauri command does, rejects with a plain string. `__mossLive` is what the service says of the settings it
 * applies as they are saved, and `__mossLiveAsked` each choice sent to it.
 */
type SecretState = { connected: boolean; host: string | null; read_at: number | null; error: string | null };
type Store = { __mossLive?: unknown; __mossLiveAsked?: unknown[]; __mossSecret?: SecretState; __mossSecretHeld?: Promise<void>; __mossSecretRefusal?: string; __mossSecretStatusFails?: string; __mossSecretSets?: (string | null)[]; __mossConfig?: Record<string, unknown>; __mossIcon?: string; __mossAccountFails?: boolean; __mossFinishLogin?: (name?: string, fail?: boolean) => void; __mossSiteAdds?: unknown[]; __mossSiteValues?: unknown; __mossSiteWrites?: unknown[]; __mossChannels?: unknown[]; __mossChannelsHeld?: Promise<void> };

export async function invoke(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  const g = globalThis as Store;
  if (cmd === 'read_plugin_site_settings') return structuredClone(g.__mossSiteValues ?? {});
  if (cmd === 'save_plugin_site_settings') {
    (g.__mossSiteWrites ??= []).push(...((args?.changes as unknown[]) ?? []));
    // A top-level value lands in the file, as the command writes it, for the page to read again.
    for (const [path, value] of (args?.changes as [string[], unknown][]) ?? [])
      if (path.length === 1) g.__mossSiteValues = { ...(g.__mossSiteValues as object), [path[0]!]: value };
    return null;
  }
  if (cmd === 'add_plugin_site_entry') {
    const id = String(args?.name).toLowerCase().replace(/[^a-z0-9]+/g, '-');
    (g.__mossSiteAdds ??= []).push(structuredClone([args?.path, args?.name, args?.entry]));
    return id;
  }
  if (cmd === 'get_available_channels') {
    await g.__mossChannelsHeld;
    return structuredClone(g.__mossChannels ?? []);
  }
  if (cmd === 'plugin_live_settings') {
    (g.__mossLiveAsked ??= []).push(args?.keep ?? null);
    return structuredClone(g.__mossLive ?? { state: 'live' });
  }
  if (cmd === 'plugin_site_secret_status') {
    if (g.__mossSecretStatusFails) throw g.__mossSecretStatusFails;
    return structuredClone(g.__mossSecret ?? { connected: false, host: null, read_at: null, error: null });
  }
  if (cmd === 'set_plugin_site_secret') {
    const value = (args?.value as string | null) ?? null;
    (g.__mossSecretSets ??= []).push(value);
    await g.__mossSecretHeld;
    if (g.__mossSecretRefusal) throw g.__mossSecretRefusal;
    g.__mossSecret = value ? { connected: true, host: new URL(value.replace(/^webcal:/, 'https:')).host, read_at: null, error: null } : { connected: false, host: null, read_at: null, error: null };
    return structuredClone(g.__mossSecret);
  }
  if (cmd === 'get_plugin_state') return { config: JSON.stringify(g.__mossConfig ?? {}) };
  if (cmd === 'get_channel_icon') return g.__mossIcon ?? '';
  if (cmd === 'channel_account') {
    if (g.__mossAccountFails) return { state: 'unread', name: null, bound: true, why: 'HTTP 500' };
    const name = g.__mossConfig?.boundUserName;
    return typeof name === 'string' ? { state: 'signed-in', name } : { state: 'no-account' };
  }
  if (cmd === 'sign_out_account') {
    g.__mossConfig = { ...g.__mossConfig, boundUserName: undefined };
    return null;
  }
  if (cmd === 'connect_account') return new Promise((resolve, reject) => {
    g.__mossFinishLogin = (name, fail) => {
      if (fail) { reject('login failed'); return; }
      if (name) g.__mossConfig = { ...g.__mossConfig, boundUserName: name };
      resolve(null);
    };
  });
  return undefined;
}
