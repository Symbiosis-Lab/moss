#!/usr/bin/env python3
"""Regenerate the fixture archives. Timestamps are pinned so the bytes, and
the SHA-256 the fixture index pins at serve time, are stable across runs."""
import hashlib, pathlib, zipfile

ROOT = pathlib.Path(__file__).parent
MAIN_JS = """/**
 * e2e registry fixture plugin. Same shape as tests/fixtures/hooks-site's
 * test-hook-plugin: the process hook writes a marker into the plugin's own
 * storage, which is how the spec knows the installed code actually ran.
 * VERSION is in the marker so an update is proved by what ran, not by a file
 * name.
 */
window.E2eHookPlugin = {
  process: async function () {
    const internalCtx = window.__MOSS_INTERNAL_CONTEXT__;
    if (!internalCtx) throw new Error('Internal context not available');
    const { invoke } = window.__TAURI__.core;
    await invoke('write_plugin_file', {
      pluginName: internalCtx.plugin_name,
      projectPath: internalCtx.project_path,
      relativePath: 'hook-executed.marker',
      content: 'VERSION ' + 'VERSION_PLACEHOLDER' + '\\n',
    });
    return { success: true };
  },
};
"""
for version in ["1.0.0", "1.1.0"]:
    manifest = ('{\n  "name": "e2e-hook-plugin",\n  "version": "%s",\n'
                '  "description": "Registry e2e fixture: writes a marker when its process hook runs",\n'
                '  "capabilities": ["process"],\n  "entry": "main.js",\n  "global_name": "E2eHookPlugin"\n}\n' % version)
    out = ROOT / f"e2e-hook-plugin-{version}.zip"
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for name, body in [("manifest.json", manifest), ("main.js", MAIN_JS.replace("VERSION_PLACEHOLDER", version))]:
            info = zipfile.ZipInfo(name, date_time=(2026, 9, 3, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            z.writestr(info, body)
    print(out.name, hashlib.sha256(out.read_bytes()).hexdigest()[:12])

# A declarative plugin whose settings live in the site's own config table:
# no entry, nothing runs, so the spec sees only what moss's form writes.
SETTINGS_MANIFEST = """{
  "name": "e2e-settings-plugin",
  "version": "1.0.0",
  "description": "Registry e2e fixture: settings kept in the site's own config",
  "contributes": {
    "site_settings": {
      "settings": [
        {"key": "currency", "type": "string", "label": "Currency"},
        {"key": "services", "type": "map", "label": "Services", "add_label": "Add service", "items": {"type": "object", "fields": [
          {"key": "name", "type": "string", "label": "Name"},
          {"key": "charge", "type": "string", "label": "Charge", "default": "hourly", "options": [
            {"value": "hourly", "label": "By the hour"}, {"value": "fixed", "label": "Fixed price"}]},
          {"key": "per_hour", "type": "number", "label": "Rate per hour", "scale": 100, "when": {"charge": "hourly"}},
          {"key": "hours", "type": "object", "label": "Hours", "when": {"charge": "hourly"}, "fields": [
            {"key": "min", "type": "number", "label": "From", "default": 1},
            {"key": "max", "type": "number", "label": "To", "default": 4}]},
          {"key": "minutes", "type": "number", "label": "Length", "unit": "minutes", "default": 60, "when": {"charge": "fixed"}},
          {"key": "price", "type": "number", "label": "Price", "scale": 100, "default": 0, "when": {"charge": "fixed"}}]}}
      ]
    }
  }
}
"""
out = ROOT / "e2e-settings-plugin-1.0.0.zip"
with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
    info = zipfile.ZipInfo("manifest.json", date_time=(2026, 9, 3, 0, 0, 0))
    info.compress_type = zipfile.ZIP_DEFLATED
    z.writestr(info, SETTINGS_MANIFEST)
print(out.name, hashlib.sha256(out.read_bytes()).hexdigest()[:12])
