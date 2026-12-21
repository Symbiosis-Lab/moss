//! Copies the browser editor bundle (`pnpm run build:browser` output,
//! `../../apps/desktop/dist-browser/editor-main.js` + `../../apps/desktop/dist-browser/editor.css`) into
//! `OUT_DIR` so `editor_routes.rs`'s `include_str!` never needs the node
//! build to have run. A fresh checkout has no `dist-browser/` — it's
//! gitignored build output — so without this, `cargo check`/`cargo clippy`
//! fail on a path, not a 404 with context.
//!
//! When the real file is missing, writes a placeholder carrying
//! `PLACEHOLDER_MARKER` instead, so the crate still compiles, and warns.
//! `editor_routes::is_placeholder_bundle` checks the embedded text for that
//! same marker at startup and refuses to run rather than serve it.

use std::fs;
use std::path::Path;

/// Keep in sync with the identical literal in `src/editor_routes.rs` — the
/// two can't share a `const` across the build script / crate boundary, so
/// this comment is the drift guard.
const PLACEHOLDER_MARKER: &str = "__MOSS_SERVER_MISSING_BROWSER_BUNDLE__";

fn main() {
    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR not set by cargo");

    for name in ["editor-main.js", "editor.css"] {
        let src = format!("../../apps/desktop/dist-browser/{name}");
        println!("cargo:rerun-if-changed={src}");

        let dest = Path::new(&out_dir).join(name);
        match fs::read_to_string(&src) {
            Ok(contents) => {
                fs::write(&dest, contents)
                    .unwrap_or_else(|e| panic!("crates/moss-server/build.rs: failed to write {dest:?}: {e}"));
            }
            Err(_) => {
                fs::write(&dest, format!("/* {PLACEHOLDER_MARKER} */\n")).unwrap_or_else(|e| {
                    panic!("crates/moss-server/build.rs: failed to write placeholder {dest:?}: {e}")
                });
                println!(
                    "cargo:warning=moss-server: dist-browser/{name} missing; run pnpm run build:browser before using the binary"
                );
            }
        }
    }
}
