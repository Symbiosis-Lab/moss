/**
 * Harness for the plugin-settings-form-controls render gate.
 *
 * Mounts the SHIPPED `SchemaFieldRenderer` over a fixture `PluginConfigInfo`
 * modelled on the IPFS plugin:
 * a "Provider" group with a select and a `when`-gated text field, a
 * "Publishing" group with a toggle and a text field, an "Advanced" group with
 * one more toggle, and a declared stored credential. Nothing here draws a
 * `<select>`/`<input>`/`.moss-toggle__switch` by hand — a call site that stops
 * using `createPillSelect`/`createPillInput`/`createToggle`, or a stylesheet
 * that stops styling one, fails in the spec, not here.
 *
 * The Tauri IPC boundary is stubbed by the spec's esbuild `alias` (reusing
 * `harness/tauri-stub/`, the same three files the launcher-settings gate
 * uses) — everything inside that boundary, including the save round trip
 * `SchemaFieldRenderer.commit()` drives, is the shipped module graph. Forcing
 * `window.__TAURI__` truthy is what the node_rpc-reveal assertion needs:
 * `commit()` only calls `applyWhen()` again after `writePluginFile` resolves
 * "ok", and `platform/invoke.ts` picks the stubbed `tauriInvoke` over its
 * browser HTTP-carrier fallback (which has no server here to answer) only
 * when `inTauri()` is true.
 */
(globalThis as unknown as { __TAURI__: { core: unknown } }).__TAURI__ = { core: {} };

import { SchemaFieldRenderer } from '../../../../app/settings/schema-field-renderer';
import { answer } from './tauri-stub/core';
import type { CredentialPrompt, PluginConfigInfo, SettingField } from '../../../../app/bindings';

// The save round trip: the write succeeds, and the preview it refreshes is not here.
answer('write_plugin_file', () => null);
answer('refresh_slot_content', () => null);

const field = (over: Partial<SettingField> & Pick<SettingField, 'key' | 'type'>): SettingField => ({
  label: over.key,
  ...over,
});

const credential: CredentialPrompt = {
  key: 'api_token',
  label: 'API token',
  help_url: null,
  stored: true,
};

const config: PluginConfigInfo = {
  plugin_id: 'ipfs',
  plugin_name: 'IPFS',
  account: null,
  provider: [],
  contributions: [],
  // Order is the fixture's whole signal: SchemaFieldRenderer has no separate
  // "groups" list, so a run of consecutive same-`group` fields is what draws
  // one heading — provider/node_rpc share "Provider", use_ipns/gateway
  // share "Publishing", co_pin alone earns "Advanced".
  settings: [
    field({
      key: 'provider',
      type: 'string',
      label: 'Provider',
      description: 'Where content is pinned.',
      group: 'Provider',
      options: [
        { value: 'pinata', label: 'Pinata' },
        { value: 'local', label: 'Local node' },
      ],
    }),
    field({
      key: 'node_rpc',
      type: 'string',
      label: 'Node RPC',
      description: "Local Kubo node's RPC endpoint.",
      group: 'Provider',
      placeholder: 'http://127.0.0.1:5001',
      when: { provider: 'local' },
    }),
    field({
      key: 'use_ipns',
      type: 'boolean',
      label: 'IPNS name',
      description: 'Publish via a stable IPNS name.',
      group: 'Publishing',
    }),
    field({
      key: 'gateway',
      type: 'string',
      label: 'Gateway',
      description: 'Custom gateway host for portable links.',
      group: 'Publishing',
    }),
    field({
      key: 'co_pin',
      type: 'boolean',
      label: 'Co-pin',
      description: 'Pin to both backends at once.',
      group: 'Advanced',
    }),
  ],
  // provider starts on "pinata" — node_rpc's `when` must not match yet, so the
  // gate can see it hidden before it can see it revealed.
  config_values: { provider: 'pinata' },
  declared_credentials: [credential],
  login_capable: false,
  runs_binaries: [],
  runs_any_binary: false,
  site_settings: null,
  translations: {},
};

// `.moss-settings-content`'s own box (style.css) minus the chrome that class
// pulls in from the surrounding modal — "-like" because this harness mounts
// no modal, only the width and padding a plugin's settings tab actually
// renders inside.
const outer = document.createElement('div');
outer.className = 'moss-settings-content-like';
outer.style.cssText = 'box-sizing:border-box;width:640px;padding:24px 32px;';
document.body.appendChild(outer);

const mount = document.createElement('div');
outer.appendChild(mount);

new SchemaFieldRenderer({ pluginName: config.plugin_id }).render(mount, config);
