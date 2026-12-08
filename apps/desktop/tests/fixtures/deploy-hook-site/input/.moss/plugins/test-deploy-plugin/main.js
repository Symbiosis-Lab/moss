/**
 * Test Deploy Plugin
 *
 * A deploy hook that publishes nowhere. It writes down what moss handed it —
 * the site file list from the DeployContext — and then reads one of those
 * files back through `read_site_file`, which resolves under
 * `.moss/build.nosync/current`. If the driver enumerated one directory and the
 * plugin reads another, the two halves of `deploy-context.json` disagree and
 * the test that reads it says so.
 *
 * Idioms match `hooks-site`'s process plugin exactly: the global name comes
 * from the manifest, path info from `__MOSS_INTERNAL_CONTEXT__`, and host
 * calls go through `__TAURI__.core.invoke` the way the moss-api SDK does.
 */

window.TestDeployPlugin = {
  deploy: async function (context) {
    const internalCtx = window.__MOSS_INTERNAL_CONTEXT__;
    if (!internalCtx) {
      throw new Error('Internal context not available');
    }
    const { invoke } = window.__TAURI__.core;

    const siteFiles = (context.site_files || []).slice().sort();

    // The bytes, not the listing: `read_site_file` resolves under
    // `.moss/build.nosync/current`, so a zero here means the generation the plugin
    // can reach is not the one it was told about.
    let indexB64Len = -1;
    try {
      const b64 = await invoke('read_site_file', { relativePath: 'index.html' });
      indexB64Len = typeof b64 === 'string' ? b64.length : -1;
      // The home page as this publish sent it, for a test that asks which
      // build went out. `atob` keeps ASCII intact, which is all it reads.
      if (typeof b64 === 'string') {
        await invoke('write_plugin_file', {
          pluginName: internalCtx.plugin_name,
          projectPath: internalCtx.project_path,
          relativePath: 'published-index.html',
          content: atob(b64),
        });
      }
    } catch (error) {
      indexB64Len = -1;
    }

    await invoke('write_plugin_file', {
      pluginName: internalCtx.plugin_name,
      projectPath: internalCtx.project_path,
      relativePath: 'deploy-context.json',
      content: JSON.stringify(
        {
          site_files: siteFiles,
          total_files: context.project_info ? context.project_info.total_files : -1,
          index_b64_len: indexB64Len,
        },
        null,
        2,
      ),
    });

    // Fixed timestamp: the two parity legs record this verbatim into
    // `.moss/state.toml`, and a wall clock would make them differ by design.
    //
    // `message` is shaped like a real plugin's reachability sentence —
    // OnionPress returns either "Your site is live on Tor at <url>" or
    // "Published to <url>" depending on what its poll found — because the
    // terminal prints it verbatim and nothing else. Asserted by
    // deploy_plugin_route_test.
    return {
      success: true,
      message: 'test deploy hook executed — the site answered on its first probe',
      deployment: {
        method: 'test-deploy',
        url: 'https://test-deploy.invalid/site',
        deployed_at: '2026-01-01T00:00:00Z',
        metadata: { files: String(siteFiles.length) },
      },
    };
  },
};

console.log('[TestDeployPlugin] Plugin loaded');
