// Guards on scripts/tauri-seam.mjs — the Tauri IPC seam map.
//
// Every case here is a bug the script actually shipped with, not a
// hypothetical. The seam map's whole value is being EXACT where a code-graph
// indexer is approximate, so a silent parse failure is worse than no tool: it
// reports live commands as dead. Three of these four unit tests lock in a
// silent-wrong-answer bug found during the first run.

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, test } from 'vitest';
import {
  buildSeamMap,
  findAliases,
  parseBindings,
  parseRegistry,
  parseRustCommands,
  ROOT,
} from '../tauri-seam.mjs';

describe('parseBindings', () => {
  test('pairs each camelCase wrapper with its snake_case command', () => {
    const pairs = parseBindings(`
export const commands = {
async buildFolder(folderPath: string) : Promise<Result<string, string>> {
    return { status: "ok", data: await TAURI_INVOKE("build_folder", { folderPath }) };
},
async runCacheGc() : Promise<null> {
    return await TAURI_INVOKE("run_cache_gc");
},
}`);
    expect(pairs.map((p) => [p.wrapper, p.command])).toEqual([
      ['buildFolder', 'build_folder'],
      ['runCacheGc', 'run_cache_gc'],
    ]);
  });

  // tauri-specta emits one invoke per wrapper. If that ever stops being true the
  // map would silently drop commands, so the parser must refuse to guess.
  test('throws rather than skip a wrapper with no invoke', () => {
    expect(() =>
      parseBindings(`
async orphanedWrapper() : Promise<void> {
},
async next() : Promise<void> {
    return await TAURI_INVOKE("next", {});
},`)
    ).toThrow(/no TAURI_INVOKE/);
  });
});

describe('parseRegistry', () => {
  // The real registry.rs has a comment mentioning `#[tauri::command]` inside
  // collect_commands![]. A lazy /\[([\s\S]*?)\]/ stopped at that comment's `]`
  // and returned 70 of 250 names with no error at all.
  test('bracket-matches past a `]` that appears inside a comment', () => {
    const names = parseRegistry(`
fn specta_builder() {
    ::tauri_specta::collect_commands![
        crate::build_shell::build_folder,
        // note: \`runtime::binary\`, not the re-export -- \`#[tauri::command]\`
        // generates helper macros in the defining module.
        crate::system::commands::get_system_status,
        plugins::plugin_runtime::get_plugin_env_var,
    ]
}`);
    expect(names).toContain('build_folder');
    expect(names).toContain('get_system_status');
    // The name AFTER the comment is the one a lazy match loses.
    expect(names).toContain('get_plugin_env_var');
    expect(names.size).toBe(3);
  });

  // The canonical list is a `macro_rules! command_list` body; dev-only commands
  // are spliced in at the CALL SITE. Reading only the body made the debug-built
  // `dev_simulate_panel_task` look bound-but-unregistered.
  test('picks up cfg-gated commands spliced in at the macro call site', () => {
    const names = parseRegistry(`
macro_rules! command_list {
    ($($dev:tt)*) => {
        ::tauri_specta::collect_commands![
            crate::build_shell::build_folder,
            $($dev)*
        ]
    };
}
pub fn specta_builder() -> Builder<tauri::Wry> {
    #[cfg(any(debug_assertions, feature = "dev-tools"))]
    let commands = command_list!(tasks_dev::dev_simulate_panel_task,);
    #[cfg(not(any(debug_assertions, feature = "dev-tools")))]
    let commands = command_list!();
}`);
    expect(names).toContain('build_folder');
    expect(names).toContain('dev_simulate_panel_task');
  });

  test('throws when the macro is gone rather than returning an empty set', () => {
    expect(() => parseRegistry('fn specta_builder() {}')).toThrow(/no collect_commands/);
  });
});

describe('parseRustCommands', () => {
  // plugins/runtime.rs puts `///` lines BETWEEN #[specta::specta] and the fn.
  // Breaking the scan on the first non-attribute line lost this command, which
  // then had a binding and no definition.
  test('finds a command whose doc comments are interleaved with its attributes', () => {
    const defs = parseRustCommands(ROOT);
    const at = defs.get('get_plugin_env_var');
    expect(at, 'get_plugin_env_var must resolve despite doc comments after the attribute').toBeTruthy();
    expect(at.file).toBe('../../crates/moss-desktop/src/plugins/runtime.rs');
  });
});

describe('the live seam', () => {
  const map = buildSeamMap();

  // The invariant that makes the map trustworthy: bindings.ts is generated from
  // registry.rs, so a bound command with no Rust definition means one of the two
  // parsers has gone stale — or bindings.ts was committed out of date.
  test('every bound command resolves to a Rust definition', () => {
    const missing = map.commands.filter((c) => !c.rust).map((c) => c.command);
    expect(missing).toEqual([]);
  });

  test('every bound command is registered in collect_commands![]', () => {
    const unregistered = map.commands.filter((c) => !c.registered).map((c) => c.command);
    expect(unregistered).toEqual([]);
  });

  // registry.rs's own module doc names exactly these as the invoke-only
  // commands that carry no specta binding (`starter_snapshot_rect` answers
  // with a raw binary ipc::Response, which has no specta type). If another
  // appears, either someone added an unbound command or the binding parser is
  // dropping one.
  test('the unbound set is exactly the documented invoke-only commands', () => {
    expect(map.unbound.map((u) => u.command).sort()).toEqual(['e2e_panel', 'e2e_window', 'starter_snapshot_rect']);
  });

  // A new alias must break the build, not quietly inflate the dead list.
  test('no unknown alias of the commands object exists', () => {
    expect([...findAliases()].sort()).toEqual(['commands', 'engine']);
  });

  test('a call through the engine client is a caller of its command', () => {
    const facts = map.commands.find((c) => c.command === 'page_facts');
    expect(facts.callers.some((c) => c.via === 'engine.pageFacts' && !c.test)).toBe(true);
  });

  test('both call forms resolve to the same command', () => {
    // commands.X through the generated bindings...
    const build = map.commands.find((c) => c.command === 'build_folder');
    expect(build.callers.some((c) => c.via.endsWith('.buildFolder'))).toBe(true);
    // ...and the raw string invoke the plugin API uses instead. moss-api is
    // outside the caller roots, so its built entry is read directly.
    const mossApiPath = resolve(
      ROOT,
      '../../packages/moss-api/dist/index.mjs',
    );
    const mossApi = readFileSync(mossApiPath, 'utf8');
    expect(mossApi).toMatch(/\.invoke\(["']get_plugin_env_var["']/);
    const env = map.commands.find((c) => c.command === 'get_plugin_env_var');
    expect(env.callers.every((c) => c.via.startsWith('invoke('))).toBe(true);
  });
});
