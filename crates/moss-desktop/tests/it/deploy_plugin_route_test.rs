//! `moss publish` on a folder whose `[hooks] deploy` names a plugin, in both
//! binaries and with no window.
//!
//! ## Why this exists
//!
//! `execute_deploy` had no end-to-end test anywhere in the tree: one caller
//! (the app's `deploy_site_body`) and two source scans. Everything the plugin
//! deploy route does after the build — enumerate the generation, hand it to a
//! hook, record what the hook reported — was therefore proved only by the app
//! running for real. This drives it as a child process, on both binaries, over
//! a vault that carries its own plugin.
//!
//! Nothing here reaches a network. The fixture's plugin publishes nowhere: it
//! writes the context it was handed into its own plugin storage and returns a
//! `deployment` with an invalid URL and a fixed timestamp.
//!
//! ## The five things it asserts, and what each one alone can catch
//!
//! 1. **The hook ran.** No `deploy-context.json` means the route never
//!    reached `execute_deploy` — which is what happens in the app binary on
//!    a display-less Linux box (`tauri::Builder::build()` panics in GTK
//!    init).
//! 2. **The file list is non-empty and identical on both legs, and the bytes
//!    behind it are reachable.** The deploy context enumerates one directory
//!    and `read_site_file` resolves under `.moss/build.nosync/current`; a driver that
//!    ran the hook before the build sealed, or that listed a generation
//!    `current` does not point at, ships one tree while reporting another. The
//!    plugin records both halves and this compares them.
//! 3. **`.moss/state.toml` carries the plugin's URL.** The publish record
//!    every surface reads. Without it a publish that visibly succeeded leaves
//!    the deploy tab saying the folder has never been published. The
//!    plugin's `metadata` rides the same write — `record_landing` hands
//!    `record_publish` the map whole, and for OnionPress its `generation` key
//!    is what `stack_serving::verify::pending_verification` derives a later
//!    verdict from — but no per-key pin lives here: this fixture's method is
//!    `test-deploy`, so nothing on this leg arms verification and an
//!    assertion on one key would prove only that the fixture still emits it.
//! 4. **The publish record landed under the plugin's target slot**, carrying
//!    the generation the build sealed. This is the one no cheaper layer can
//!    see. A driver that loses the manifest refuses before any bytes move
//!    (`one_shot::require_sealed`) and fails at assertion 1. What stays
//!    invisible is the write: everything
//!    `record_landing` does after the plugin reports success is best-effort by
//!    design, because a failed record must cost one degraded change set and
//!    never a publish. So it logs a warning and returns, and the publish still
//!    reports success with the right URL — assertions 1–3 all pass. Three
//!    things can go wrong behind that: `slot_for` not mapping the plugin's
//!    method to a slot (so nothing is keyed anywhere), the snapshot write
//!    failing, and the generation id not being carried out of the sealed
//!    manifest into the record. Each leaves the next change set unable to say
//!    what is already live, and nothing but this assertion reports it.
//! 5. **The terminal echoed the plugin's own sentence.** stdout stays the URL
//!    alone (the stdout contract), and stderr carries the plugin's `message`
//!    unchanged — the only reachability answer on this route. The negative
//!    half of the assertion is what keeps a synthesized upload/remove count
//!    from coming back.
//!
//! ## Running it
//!
//! ```bash
//! xvfb-run -a cargo test --test deploy_plugin_route_test
//! ```
//!
//! `xvfb-run` is belt-and-braces here rather than a requirement: the point is
//! that neither binary opens a display on this path.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::copy_dir;
use copy_dir::copy_dir_recursive;

use crate::moss_cli_bin;

/// The plugin ships inside the vault and nothing installs it, so both legs
/// must consent to it.
const PLUGIN: &str = "test-deploy-plugin";
/// The `method` the fixture's hook reports, which is also its publish slot:
/// `slot_for` passes a non-`moss` method through whole.
const METHOD: &str = "test-deploy";
const URL: &str = "https://test-deploy.invalid/site";
/// The fixture hook's `message`, shaped like a real plugin's reachability
/// sentence. This is what the terminal prints on stderr
/// instead of a count moss synthesized, so it has to survive the whole route:
/// hook → `DeployResult` → `plugin_push::report_for` → `cli::deploy::report`.
const MESSAGE: &str = "test deploy hook executed — the site answered on its first probe";

fn fixture_input() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent().and_then(std::path::Path::parent)
        .expect("crates/moss-desktop has a parent")
        .join("apps/desktop/tests/fixtures/deploy-hook-site/input")
}

struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What the fixture's deploy hook wrote down about the context it received.
struct Recorded {
    site_files: Vec<String>,
    total_files: i64,
    index_b64_len: i64,
}

/// Run `moss publish <vault> --allow-plugins` and read back everything the
/// publish left on disk.
fn deploy_leg(leg: &str, binary: &Path, vault: &Path) -> Recorded {
    let output = Command::new(binary)
        .args(["publish", &vault.to_string_lossy(), "--allow-plugins"])
        .output()
        .unwrap_or_else(|e| panic!("leg {leg}: spawn {}: {e}", binary.display()));
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    assert!(
        output.status.success(),
        "leg {leg}: `moss publish` failed with {:?} using {}\n--- stdout ---\n{stdout}\n\
         --- stderr ---\n{stderr}",
        output.status.code(),
        binary.display(),
    );

    // (1) The hook ran at all.
    let recorded_path =
        vault.join(".moss/plugins").join(PLUGIN).join("deploy-context.json");
    let raw = std::fs::read_to_string(&recorded_path).unwrap_or_else(|e| {
        panic!(
            "leg {leg}: the deploy hook never ran — no {} ({e})\n--- stdout ---\n{stdout}\n\
             --- stderr ---\n{stderr}",
            recorded_path.display()
        )
    });
    let json: serde_json::Value =
        serde_json::from_str(&raw).unwrap_or_else(|e| panic!("leg {leg}: {raw}: {e}"));

    // The URL the plugin reported is the only thing on stdout.
    assert_eq!(stdout.trim(), URL, "leg {leg}: stdout must be the published URL alone");

    // (5) And the plugin's own sentence is what stderr says about the publish.
    // It must not be dropped and replaced with "published — N uploaded, 0
    // removed", where the 0 would be hardcoded; a plugin is the only thing on this
    // route that knows whether the site is actually reachable.
    assert!(
        stderr.contains(MESSAGE),
        "leg {leg}: stderr does not carry the plugin's own message {MESSAGE:?}\n\
         --- stderr ---\n{stderr}"
    );
    assert!(
        !stderr.contains("removed"),
        "leg {leg}: stderr reports a far-end file count moss cannot know\n\
         --- stderr ---\n{stderr}"
    );

    Recorded {
        site_files: json["site_files"]
            .as_array()
            .unwrap_or_else(|| panic!("leg {leg}: no site_files in {raw}"))
            .iter()
            .map(|v| v.as_str().unwrap_or_default().to_string())
            .collect(),
        total_files: json["total_files"].as_i64().unwrap_or(-1),
        index_b64_len: json["index_b64_len"].as_i64().unwrap_or(-1),
    }
}

/// (3) + (4): what the publish recorded about itself, read off the vault.
fn assert_publish_was_recorded(leg: &str, vault: &Path) {
    let state = std::fs::read_to_string(vault.join(".moss/state.toml"))
        .unwrap_or_else(|e| panic!("leg {leg}: no .moss/state.toml after a publish: {e}"));
    assert!(
        state.contains(URL),
        "leg {leg}: .moss/state.toml records no deployment URL — the deploy tab would say \
         this folder has never published:\n{state}"
    );

    let records_dir = vault.join(".moss/deploy/records");
    let prefix = format!("{METHOD}-");
    let record = std::fs::read_dir(&records_dir)
        .unwrap_or_else(|e| {
            panic!(
                "leg {leg}: no publish records at {} ({e}) — `record_landing` writes this \
                 best-effort and logs on failure, so the publish reported success either \
                 way and this is the only place it shows",
                records_dir.display()
            )
        })
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(&prefix))
        })
        .unwrap_or_else(|| {
            panic!(
                "leg {leg}: no publish record under the `{METHOD}` slot in {}",
                records_dir.display()
            )
        });

    let snap: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&record).expect("read publish record"))
            .expect("publish record is JSON");
    assert_eq!(snap["target"].as_str(), Some(METHOD), "leg {leg}: record names the wrong target");
    assert!(
        snap["generation_id"].as_str().is_some_and(|g| !g.is_empty()),
        "leg {leg}: the publish record carries no generation, so it was not written from the \
         manifest this build sealed"
    );
    assert!(
        snap["files"].as_object().is_some_and(|f| !f.is_empty()),
        "leg {leg}: the publish record lists no files, so the next change set has nothing to \
         diff against"
    );
}

/// Both binaries publish the same vault through the same plugin, with no
/// window and no network.
#[test]
fn a_plugin_routed_publish_runs_headless_in_both_binaries() {
    let input = fixture_input();
    assert!(input.is_dir(), "fixture missing: {}", input.display());

    let base = std::env::temp_dir()
        .join(format!("moss_deploy_plugin_route_{}", uuid::Uuid::new_v4()));
    let _cleanup = Cleanup(base.clone());

    // Same folder name on both legs: the vault's basename is the site name and
    // reaches the deploy context's `folder_name`.
    let legs = [
        ("A", moss_cli_bin::app_binary(), base.join("a").join("deploy-vault")),
        ("B", moss_cli_bin::cli_binary(), base.join("b").join("deploy-vault")),
    ];

    let mut recorded = Vec::new();
    for (leg, binary, vault) in &legs {
        copy_dir_recursive(&input, vault).expect("stage vault");
        recorded.push(deploy_leg(leg, binary, vault));
        assert_publish_was_recorded(leg, vault);
    }

    // (2) The list is real, the bytes behind it are reachable, and the two
    // legs were handed the same tree.
    for ((leg, _, _), rec) in legs.iter().zip(&recorded) {
        assert!(
            rec.site_files.iter().any(|f| f == "index.html"),
            "leg {leg}: the deploy context listed no index.html — {:?}",
            rec.site_files
        );
        assert_eq!(
            rec.total_files as usize, rec.site_files.len(),
            "leg {leg}: the context's own count disagrees with its list"
        );
        assert!(
            rec.index_b64_len > 0,
            "leg {leg}: the plugin was told about index.html but could not read it back. The \
             context enumerates one directory and `read_site_file` resolves under \
             .moss/build.nosync/current; this is the two disagreeing"
        );
    }
    assert_eq!(
        recorded[0].site_files, recorded[1].site_files,
        "the two binaries handed the deploy hook different site trees"
    );
}
