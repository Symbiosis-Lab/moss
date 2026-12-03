//! The compile-time half of the bundled plugins: the `include_dir!` embed and
//! the constants `build.rs` writes from `build-config.toml`. Everything else
//! about bundled plugins reads them through the [`BundledSet`] this builds,
//! which is what lets that code run in a binary that embeds nothing.

use include_dir::{include_dir, Dir};
use moss_build::plugins::discovery::BundledSet;

// build.rs fills bundled-plugins/ with the registry releases build-config.toml pins.
static BUNDLED_PLUGINS: Dir = include_dir!("$CARGO_MANIFEST_DIR/../../bundled-plugins");

// BUNDLED_PLUGIN_NAMES - list of plugins bundled with the app
// DEFAULT_DEPLOYER - default deployer plugin name for auto-publish
mod build_config {
    include!(concat!(env!("OUT_DIR"), "/build_config.rs"));
}

/// Seed moss-build with what this binary IS — its version, which the plugin
/// floor check and the `User-Agent` read, and the plugins it carries — and
/// return the set in force. Startup calls it once; a test that reads bundled
/// plugins or the version calls it first, because the crossed readers see
/// only what was seeded.
pub fn seed() -> &'static BundledSet {
    moss_build::system::seed_app_version(env!("CARGO_PKG_VERSION"));
    moss_build::plugins::discovery::seed_bundled_set(BundledSet {
        names: build_config::BUNDLED_PLUGIN_NAMES,
        root: &BUNDLED_PLUGINS,
        default_deployer: build_config::DEFAULT_DEPLOYER,
    })
}

#[cfg(test)]
mod tests {
    use moss_build::plugins::bundled::{get_bundled_plugin_bundle_source, get_bundled_plugin_names};

    /// A bundle that dynamic-imports or inlines `@tauri-apps/api`
    /// cannot load on the QuickJS engine.
    #[test]
    fn bundled_plugin_bundles_have_no_dynamic_import_or_tauri_internals() {
        super::seed();
        let names = get_bundled_plugin_names();
        assert!(!names.is_empty(), "build_config must list bundled plugins");
        for name in names {
            let src = get_bundled_plugin_bundle_source(name)
                .unwrap_or_else(|| panic!("bundled plugin '{name}' missing main.bundle.js"));
            assert!(!src.contains("import("), "'{name}' bundle contains a runtime dynamic import");
            assert!(!src.contains("__TAURI_INTERNALS__"), "'{name}' bundle references __TAURI_INTERNALS__");
        }
    }
}
