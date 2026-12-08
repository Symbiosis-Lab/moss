//! Sync test: a Tauri plugin the app's own frontend calls must be granted by a
//! capability that covers moss's own pages.
//!
//! ## Why this exists
//!
//! A capability with `"local": false` applies ONLY to remote URLs. moss's own
//! windows — shell, editor, launcher — are a LOCAL origin
//! (`tauri://` in a release build, the dev URL in development), so a permission
//! granted only there reaches none of them.
//!
//! A grant like `dialog:allow-open` on a `local: false` capability denies
//! every editor call at the ACL. Nothing fails loudly — the rejection
//! lands in a `catch` that only writes to the console, so the buttons simply
//! read as dead.
//!
//! The rule this locks in: **if the frontend imports `@tauri-apps/plugin-X`,
//! some capability with `local` unset-or-true must carry an `X:` permission.**
//!
//! ## Core APIs are checked by command, not prefix
//!
//! A CORE api import (`@tauri-apps/api/webview`) never matches the `plugin-`
//! scan, and collapsing every grant to its prefix (`core` from `core:default`)
//! would make every missing `core:*:*` grant invisible. So the core APIs are
//! checked by COMMAND:
//! [`core_api_calls`] names the handful of core calls production code makes and
//! the command each one invokes, and [`commands_granted_locally`] expands the
//! capabilities into the concrete command names they allow, following
//! `default` sets through `gen/schemas/acl-manifests.json` — the same table
//! Tauri's own resolver reads. A grant that is merely *named* is not enough;
//! the command has to come out the other end.
//!
//! ## What this does NOT catch
//!
//! Scope. `fs:allow-stat` (say) can be granted and still deny a specific path
//! because the fs plugin's scope excludes it. This test only proves the
//! permission reaches moss's own pages at all.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Plugins the frontend imports but deliberately does not have granted, with
/// the consequence spelled out. An entry here is a known gap, not a pass.
fn known_gaps() -> BTreeMap<&'static str, &'static str> {
    BTreeMap::from([(
        "fs",
        "editor-main.ts handleEditorFileDrop() calls stat() to tell a dropped \
         folder from a dropped file. Ungranted, the stat rejects and its catch \
         treats every drop as a file, so an OS folder drop emits a file embed \
         instead of ![[name/]]. Granting it needs an fs scope for arbitrary \
         user paths; the durable fix is a Rust command, not a wider scope.",
    )])
}

/// Core-API calls production frontend code makes, and the command each one
/// invokes. Core APIs are not plugins, so nothing else in this file finds them.
///
/// Hand-maintained, and kept complete by two inverse checks rather than by
/// hope. It is NOT small by construction: the depcruise rule that funnels
/// `@tauri-apps/*` imports through `apps/desktop/app/platform/` is baselined and
/// shrink-only, and three non-platform importers are already grandfathered in
/// `scripts/depcruise-baseline.json` — so a new core-API call outside
/// `platform/` is legal there today.
///
/// What keeps this honest: [`every_core_api_importer_is_known`] fails the day
/// a file starts importing `@tauri-apps/api/*`, and
/// [`every_chained_core_api_method_is_accounted_for`] fails the day an existing
/// importer chains a method this table does not name. A key is the WHOLE call,
/// matched exactly against what [`chained_core_api_methods`] reconstructs, so
/// an entry answers for one handle and not its sibling; the command names are
/// checked against the ACL manifest by
/// [`every_core_api_command_in_the_table_exists`], so a typo is red rather
/// than a silent pass.
fn core_api_calls() -> BTreeMap<&'static str, &'static str> {
    BTreeMap::from([
        // platform/webview-focus.ts — the keyboard handoff into the editor
        // panel. Ungranted, every keystroke after a click on the panel went to
        // the wrong webview.
        ("getCurrentWebview().setFocus(", "set_webview_focus"),
        // platform/window.ts — the race-free initial pull; events drive
        // the rest, so an ungranted read degrades quietly instead of failing.
        ("getCurrentWindow().isFullscreen(", "is_fullscreen"),
        // platform/launcher-window.ts — on Windows the launcher turns its decorations
        // off and draws minimize and close itself; ungranted, both buttons do nothing.
        ("getCurrentWindow().minimize(", "minimize"),
        ("getCurrentWindow().close(", "close"),
        // platform/window.ts — the caption overlay uses these to sync the maximize button's
        // glyph and handle maximize/restore on Windows.
        ("getCurrentWindow().toggleMaximize(", "toggle_maximize"),
        ("getCurrentWindow().isMaximized(", "is_maximized"),
    ])
}

/// Production files that import a core API (`@tauri-apps/api/*`), and why.
///
/// The list is the gate: a new importer is a new place a core-API call can
/// appear, and [`core_api_calls`] cannot be complete unless this set is known.
/// Adding a file here is the moment to add its calls to that table.
fn core_api_importers() -> BTreeMap<&'static str, &'static str> {
    BTreeMap::from([
        ("app/bindings.ts", "generated: a WebviewWindow TYPE import, no call"),
        (
            "app/platform/invoke.ts",
            "the IPC seam — `invoke`/`Channel` from api/core, the transport every \
             moss command rides. Not a command itself, so it needs no entry in \
             core_api_calls(); found by this gate on the day it was written, \
             which the depcruise rule had not.",
        ),
        ("app/platform/listen.ts", "the event seam — re-exports listen/emit"),
        ("app/platform/webview.ts", "onDragDropEvent, the Finder drop seam"),
        ("app/platform/webview-focus.ts", "the keyboard handoff into the editor panel"),
        ("app/platform/launcher-window.ts", "the launcher's own Windows caption: minimize and close"),
        ("app/platform/window.ts", "the fullscreen seam: the race-free initial isFullscreen() pull"),
    ])
}

/// Chained core-API calls that reach no Tauri command, so [`core_api_calls`]
/// has nothing to say about them. Keyed by the whole call, handle included,
/// for the reason [`chained_core_api_methods`] gives.
fn core_api_methods_without_a_command() -> BTreeMap<&'static str, &'static str> {
    BTreeMap::from([(
        "getCurrentWebview().onDragDropEvent(",
        "an event subscription (core:event), not a command invocation",
    )])
}

/// Production frontend sources paired with their repo-relative paths.
fn production_frontend_files() -> Vec<(String, String)> {
    let mut out = Vec::new();
    let frontend = repo_root().join("apps/desktop");
    let mut stack = vec![frontend.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_dir() {
                // Test doubles are not production call sites.
                if path != frontend.join("tests") && name != "__tests__" && name != "__mocks__" && name != "node_modules" {
                    stack.push(path);
                }
                continue;
            }
            if path.extension().is_none_or(|e| e != "ts") {
                continue;
            }
            if name.ends_with(".test.ts") || name == "test-setup.ts" {
                continue;
            }
            let Ok(src) = std::fs::read_to_string(&path) else { continue };
            let rel = path
                .strip_prefix(&frontend)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, src));
        }
    }
    out.sort();
    out
}

/// Every `handle().method(` written against a core-API handle, with the file
/// it appears in — as the WHOLE call, handle included.
///
/// The handle is half the identity, not decoration: `getCurrentWindow()` and
/// `getCurrentWebview()` both have `setFocus`, and they reach different
/// commands under different permissions. Matching the method name alone let a
/// webview call be accounted for by a window entry — the same handle/permission
/// mix-up this whole file was written for.
///
/// Chained calls only. `const w = getCurrentWindow(); w.setTitle()` escapes
/// this — [`every_core_api_importer_is_known`] is what bounds where such a
/// line could be written at all.
fn chained_core_api_methods() -> BTreeSet<(String, String)> {
    let mut found = BTreeSet::new();
    for (rel, src) in production_frontend_files() {
        for handle in ["getCurrentWindow()", "getCurrentWebview()"] {
            for tail in src.split(handle).skip(1) {
                let Some(rest) = tail.trim_start().strip_prefix('.') else { continue };
                let rest = rest.trim_start();
                let method: String =
                    rest.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
                // A call, not a prose mention of the property.
                if method.is_empty() || !rest[method.len()..].starts_with('(') {
                    continue;
                }
                found.insert((rel.clone(), format!("{handle}.{method}(")));
            }
        }
    }
    found
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().and_then(std::path::Path::parent).unwrap().to_path_buf()
}

/// Every production frontend `.ts` file's source, minus test doubles.
fn production_frontend_sources() -> Vec<String> {
    production_frontend_files().into_iter().map(|(_, src)| src).collect()
}

/// Every `@tauri-apps/plugin-X` imported by production frontend code.
fn plugins_imported_by_frontend() -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for src in production_frontend_sources() {
        for line in src.lines() {
            // Only real imports — a plugin named in prose does not count.
            if !line.contains("from '@tauri-apps/plugin-") {
                continue;
            }
            let rest = line.split("from '@tauri-apps/plugin-").nth(1).unwrap_or("");
            let plugin: String =
                rest.chars().take_while(|c| c.is_ascii_lowercase() || *c == '-').collect();
            if !plugin.is_empty() {
                found.insert(plugin);
            }
        }
    }
    found
}

/// Every capability file in `capabilities/`, parsed.
fn all_capabilities() -> Vec<serde_json::Value> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("capabilities");
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("capabilities/ must exist").flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let src = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{} is unreadable: {e}", path.display()));
        let json: serde_json::Value = serde_json::from_str(&src)
            .unwrap_or_else(|e| panic!("{} is not valid JSON: {e}", path.display()));
        out.push(json);
    }
    out
}

/// Every capability that covers LOCAL pages. `local` defaults to true
/// (tauri_utils::acl::capability), so only an explicit `false` is skipped —
/// and a capability with `"local": false` applies to REMOTE urls only, which
/// moss has none of.
fn local_capabilities() -> Vec<serde_json::Value> {
    all_capabilities()
        .into_iter()
        .filter(|json| json.get("local").and_then(serde_json::Value::as_bool) != Some(false))
        .collect()
}

/// `gen/schemas/acl-manifests.json` — the resolver's own permission→command
/// table. Codegen output and gitignored, but this is an integration test: it
/// runs after `cargo build`, which writes it.
fn acl_manifest() -> serde_json::Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("gen/schemas/acl-manifests.json");
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{} must exist (run a build first): {e}", path.display()));
    serde_json::from_str(&raw).expect("valid acl manifest")
}

/// Expand permission names into the concrete commands they allow.
///
/// `core:default` expands to nine `core:*:default` sets, each of which expands
/// again — so this walks rather than looks up once. `seen` bounds it against a
/// cycle in the manifest.
fn expand_permissions(mut queue: Vec<String>) -> BTreeSet<String> {
    let manifest = acl_manifest();
    let mut commands = BTreeSet::new();
    let mut seen = BTreeSet::new();
    while let Some(perm) = queue.pop() {
        if !seen.insert(perm.clone()) {
            continue;
        }
        // "core:webview:allow-set-webview-focus" -> module "core:webview",
        // name "allow-set-webview-focus"; "dialog:allow-open" -> "dialog".
        let (module, name) = match perm.rsplit_once(':') {
            Some((module, name)) => (module.to_string(), name.to_string()),
            None => (perm.clone(), "default".to_string()),
        };
        let Some(entry) = manifest.get(&module) else { continue };
        let node = if name == "default" {
            entry.get("default_permission")
        } else {
            entry
                .get("permissions")
                .and_then(|p| p.get(&name))
                .or_else(|| entry.get("permission_sets").and_then(|p| p.get(&name)))
        };
        let Some(node) = node else { continue };
        for cmd in node.pointer("/commands/allow").and_then(|c| c.as_array()).into_iter().flatten()
        {
            if let Some(cmd) = cmd.as_str() {
                commands.insert(cmd.to_string());
            }
        }
        for nested in node.get("permissions").and_then(|p| p.as_array()).into_iter().flatten() {
            if let Some(nested) = nested.as_str() {
                // A nested name may be bare ("allow-version") or fully
                // qualified ("core:app:default").
                queue.push(if nested.contains(':') {
                    nested.to_string()
                } else {
                    format!("{module}:{nested}")
                });
            }
        }
    }
    commands
}

/// The concrete commands one capability allows.
fn expand_capability_commands(capability: &serde_json::Value) -> BTreeSet<String> {
    expand_permissions(
        capability["permissions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p.as_str())
            .map(str::to_string)
            .collect(),
    )
}

/// Every concrete command name reachable from a capability that covers local
/// pages.
fn commands_granted_locally() -> BTreeSet<String> {
    local_capabilities().iter().flat_map(|c| expand_capability_commands(c)).collect()
}

/// The windows moss actually creates. `tauri.conf.json` declares only `main`;
/// the other three are made at runtime, so a capability's
/// `windows` list is the only place they are written down.
///
/// A stale list narrows this gate silently — a fifth window nobody added here
/// is a window no test asks about — so `every_moss_window_is_listed` reads the
/// labels back out of the source that creates them.
const MOSS_WINDOWS: &[&str] = &["main", "preview", "action-panel", "launcher"];

/// The list above is not a second spelling of the labels — it is the same
/// constants the window builders pass, so a rename that misses one is caught
/// here rather than by a capability quietly covering nothing.
///
/// Blind spot, stated because it is the interesting half: this cannot see a
/// FIFTH window added with a fresh constant. What it does see is the failure
/// mode that has actually happened — a label spelled twice and changed once.
/// The plugin-owned webview (`browser-panel`) is deliberately absent: it
/// loads plugin and remote content, not moss's own frontend, and no
/// capability grants its remote pages anything.
#[test]
fn moss_window_labels_match_the_constants_that_create_them() {
    assert_eq!(
        MOSS_WINDOWS,
        &[
            "main",
            moss::system::window_controller::PREVIEW_LABEL,
            moss::plugins::commands::ACTION_PANEL_LABEL,
            moss::startup::launcher::LAUNCHER_LABEL,
        ]
    );
}

/// Window labels each locally-granted command reaches.
///
/// `commands_granted_locally` unions every local capability and so answers
/// "granted somewhere". That is not the question to ask: a
/// webview-focus grant can exist on a capability that does not cover the window
/// making the call. An absent scope means every window (Tauri's default),
/// which is why the value is a set and not a flag.
///
/// Two details of the capability format are easy to get wrong,
/// and both fail OPEN — they widen what the gate believes is reachable, so the
/// gate goes green on a grant that does not reach the caller:
///
/// * A capability may scope by `webviews` INSTEAD of `windows`. moss labels
///   each webview after its window, so either key names the same set; reading
///   only `windows` made an action-panel-scoped capability look unscoped.
/// * Both keys hold GLOB patterns, not literal labels. `"*"` and `"action-*"`
///   are legal and match; comparing them as strings matched nothing.
fn windows_per_granted_command() -> BTreeMap<String, BTreeSet<String>> {
    let mut per_command: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for json in local_capabilities() {
        // Each key that is PRESENT narrows; an absent key constrains nothing.
        // Intersection, not union: `windows: ["main"]` with
        // `webviews: ["action-panel"]` reaches neither window, and reading it
        // as "both" is the fail-open this gate exists to stop.
        let windows: BTreeSet<String> = ["windows", "webviews"]
            .iter()
            .filter_map(|key| json.get(key).and_then(|w| w.as_array()))
            .fold(MOSS_WINDOWS.iter().map(|w| w.to_string()).collect(), |acc, list| {
                let patterns: Vec<&str> = list.iter().filter_map(|w| w.as_str()).collect();
                acc.into_iter()
                    .filter(|label| patterns.iter().any(|p| glob_matches(p, label)))
                    .collect()
            });
        for cmd in expand_capability_commands(&json) {
            per_command.entry(cmd).or_default().extend(windows.iter().cloned());
        }
    }
    per_command
}

/// Tauri's capability globs, to the depth moss uses them: `*` matches any run
/// of characters, everything else is literal. A `?` or a character class would
/// need a real matcher — assert rather than pass one silently, since a pattern
/// this cannot read would fail open exactly like the bug above.
fn glob_matches(pattern: &str, label: &str) -> bool {
    assert!(
        !pattern.contains(['?', '[']),
        "{pattern:?} uses a glob feature this gate cannot evaluate; teach it the syntax \
         rather than letting the window check pass by default"
    );
    let parts: Vec<&str> = pattern.split('*').collect();
    let Some(rest) = label.strip_prefix(parts[0]) else { return false };
    if parts.len() == 1 {
        // No `*` at all: a literal, and `strip_prefix` alone would accept any
        // longer label.
        return rest.is_empty();
    }
    let mut rest = rest;
    for part in &parts[1..parts.len() - 1] {
        let Some(at) = rest.find(part) else { return false };
        rest = &rest[at + part.len()..];
    }
    rest.ends_with(parts[parts.len() - 1])
}

/// Permission prefixes (`dialog` from `dialog:allow-open`) granted by every
/// capability that covers local pages.
fn permissions_granted_locally() -> BTreeSet<String> {
    let mut granted = BTreeSet::new();
    for json in local_capabilities() {
        for perm in json["permissions"].as_array().into_iter().flatten() {
            if let Some(name) = perm.as_str() {
                granted.insert(name.split(':').next().unwrap_or(name).to_string());
            }
        }
    }
    granted
}

/// The table above can only be complete if the set of files that could add to
/// it is known. Depcruise does not bound it — its `@tauri-apps/*` rule is
/// baselined and shrink-only, with three non-platform importers already
/// grandfathered — so this does.
/// Granted somewhere is not granted where the call is made.
///
/// A grant can exist on the wrong
/// capability. Every other check here unions the capabilities and so cannot
/// see that shape: move `core:webview:allow-set-webview-focus` into a
/// launcher-only capability tomorrow and they all stay green while the editor
/// keyboard handoff breaks again. moss draws its UI in four windows and every
/// core-API call site is in shared frontend code, so the honest requirement is
/// that a core-API command reach all four.
#[test]
fn every_core_api_command_reaches_every_moss_window() {
    let per_command = windows_per_granted_command();
    let mut short = Vec::new();
    for command in core_api_calls().values() {
        let Some(windows) = per_command.get(*command) else { continue };
        let missing: Vec<&&str> =
            MOSS_WINDOWS.iter().filter(|w| !windows.contains(**w)).collect();
        if !missing.is_empty() {
            short.push(format!("{command}: not granted to {missing:?}"));
        }
    }
    assert!(
        short.is_empty(),
        "{short:?} — a core-API call site is in shared frontend code and can run in any \
         window, so a window-scoped grant fails exactly where it is not listed. Widen the \
         capability's `windows`, or add the window here if moss stopped creating it."
    );
}

#[test]
fn every_core_api_importer_is_known() {
    let known = core_api_importers();
    let mut found: Vec<String> = Vec::new();
    for (rel, src) in production_frontend_files() {
        if src.contains("from '@tauri-apps/api/")
            || src.contains("from \"@tauri-apps/api/")
            || src.contains("import('@tauri-apps/api/")
        {
            found.push(rel);
        }
    }
    let unknown: Vec<&String> = found.iter().filter(|f| !known.contains_key(f.as_str())).collect();
    assert!(
        unknown.is_empty(),
        "new core-API importer(s) {unknown:?}. A core API is not a plugin, so nothing else in \
         this file finds its calls: add the file to core_api_importers() and every command it \
         invokes to core_api_calls(), or the grant it needs can go missing silently — which is \
         how the editor keyboard handoff broke."
    );
    let gone: Vec<&&str> =
        known.keys().filter(|k| !found.iter().any(|f| f == *k)).collect();
    assert!(gone.is_empty(), "core_api_importers() lists {gone:?}, which no longer import a core API");
}

/// A known importer chaining a NEW method is the other half: the file is
/// already on the list, so `every_core_api_importer_is_known` stays green while
/// an ungranted command ships.
#[test]
fn every_chained_core_api_method_is_accounted_for() {
    let table = core_api_calls();
    let commandless = core_api_methods_without_a_command();
    let mut unaccounted = Vec::new();
    for (file, call) in chained_core_api_methods() {
        if commandless.contains_key(call.as_str()) || table.contains_key(call.as_str()) {
            continue;
        }
        unaccounted.push(format!("{file}: {call})"));
    }
    assert!(
        unaccounted.is_empty(),
        "core-API method(s) {unaccounted:?} are called but named nowhere. Add the call to \
         core_api_calls() with the command it invokes, or to \
         core_api_methods_without_a_command() if it reaches no command at all."
    );
}

#[test]
fn every_frontend_plugin_is_granted_to_local_pages() {
    let granted = permissions_granted_locally();
    let gaps = known_gaps();
    let mut missing = Vec::new();

    for plugin in plugins_imported_by_frontend() {
        if granted.contains(&plugin) || gaps.contains_key(plugin.as_str()) {
            continue;
        }
        missing.push(plugin);
    }

    assert!(
        missing.is_empty(),
        "frontend imports @tauri-apps/plugin-{{{}}} but no capability with local pages grants \
         it — every call will be denied at the ACL and reject at runtime. Add the permission to \
         capabilities/default.json (a local:false capability covers only remote pages), or record it in known_gaps() with its consequence.",
        missing.join(", ")
    );
}

/// No capability lists remote URLs: remote pages moss shows get no IPC, and
/// moss's own pages are a local origin, the dev server included.
#[test]
fn no_capability_grants_ipc_to_remote_pages() {
    for json in all_capabilities() {
        assert!(
            json.get("remote").is_none(),
            "capability {} grants IPC to remote pages; remote content moss shows must have none",
            json.get("identifier").and_then(serde_json::Value::as_str).unwrap_or("<unnamed>")
        );
    }
}

#[test]
fn the_dialog_grant_stays_on_a_local_capability() {
    // The regression that motivated this file: the grant existed, but only on
    // the remote-only capability, so the editor's file pickers were dead.
    assert!(
        permissions_granted_locally().contains("dialog"),
        "dialog:allow-open must be granted by a capability covering moss's own pages, or the \
         insert bar's Media/Gallery/Hero pickers and the file tree's Move-to picker do nothing"
    );
}

#[test]
fn every_core_api_call_reaches_a_granted_command() {
    let granted = commands_granted_locally();
    let sources = production_frontend_sources();
    let mut missing = Vec::new();

    for (call, command) in core_api_calls() {
        if !sources.iter().any(|src| src.contains(call)) {
            continue;
        }
        if !granted.contains(command) {
            missing.push(format!("{call}) needs `{command}`"));
        }
    }

    assert!(
        missing.is_empty(),
        "the frontend makes a core-API call whose command no local capability grants, so it is \
         refused at the ACL and rejects at runtime — usually into a `catch` that only writes to \
         the console, which is why this class of bug reaches users silently. Add the permission \
         to capabilities/default.json. Missing: {}",
        missing.join("; ")
    );
}

#[test]
fn every_core_api_command_in_the_table_exists() {
    // The table above is hand-written, so a typo would make the gate pass by
    // checking a command nobody invokes. Every name must appear in the ACL
    // manifest — the same file the resolver reads.
    let manifest_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("gen/schemas/acl-manifests.json");
    let raw = std::fs::read_to_string(manifest_path).expect("acl manifest");

    for (call, command) in core_api_calls() {
        assert!(
            raw.contains(&format!("\"{command}\"")),
            "core_api_calls() maps `{call}` to `{command}`, which no permission in the ACL \
             manifest allows — the name is wrong, and the gate would pass on nothing"
        );
    }
}

#[test]
fn the_webview_focus_grant_survives() {
    // The second bug this file grew for: keyboard handoff into the action
    // panel, refused at the ACL because `core:default` does not include it.
    assert!(
        commands_granted_locally().contains("set_webview_focus"),
        "set_webview_focus must be granted by a capability covering moss's own pages, or a click \
         on the editor panel leaves the keyboard pointed at the previous webview"
    );
}
