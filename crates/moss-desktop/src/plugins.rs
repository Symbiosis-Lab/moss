//! Plugin system for moss
//!
//! Provides a flexible plugin architecture for extending moss functionality
//! throughout the build and publishing pipeline.
//!
//! # Overview
//!
//! The plugin system enables extensibility through lifecycle hooks while maintaining
//! the core simplicity of the moss desktop app. Plugins are stored per-project in
//! `.moss/plugins/` for version control and isolation.
//!
//! ## Design Principles
//!
//! 1. **Per-project storage** - Plugins live in `.moss/plugins/` within each project
//!    - Project-specific plugin versions
//!    - Easier version control
//!    - No global state pollution
//!    - Aligns with local-first philosophy
//!
//! 2. **Non-blocking execution** - Plugins cannot break core functionality
//!    - Graceful degradation if plugins fail
//!    - Errors are logged but don't halt build
//!    - Clear separation of concerns
//!
//! 3. **Browser-first approach** - For syndicators, prefer browser automation over APIs
//!    - Works universally (Medium, Substack, Dev.to, etc.)
//!    - No API keys required initially
//!    - User sees exactly what will be posted
//!    - Platform-specific UI handled naturally
//!
//! # Plugin Categories
//!
//! - **Generators** - Transform source to HTML (Hugo, Astro, etc.)
//! - **Publishers** - Deploy sites to hosting (GitHub Pages, Netlify, mosspub.com)
//! - **Syndicators** - POSSE to platforms (Matters, Twitter, Mastodon)
//! - **Slot Providers** - Declare content for template injection slots
//! - **Processors** - Transform files pre-generation (Word→MD, etc.)
//!
//! # Plugin Lifecycle Hooks
//!
//! Plugins can implement any combination of these hooks, which are executed at
//! specific points in the build and publishing pipeline:
//!
//! 1. **`on_init()`** - Plugin initialization and setup
//!    - Called when plugin is first loaded
//!    - Use for configuration validation
//!
//! 2. **`on_process_file()`** - Transform files before generation
//!    - Called after folder analysis in `crate::build::build_folder()`
//!    - Use for fetching external content (e.g., Matters.town comments)
//!    - Use for file transformations (Word→MD)
//!    - Integrated in the build pipeline
//!
//! 3. **`on_generate_html()`** - Markdown → HTML transformation
//!    - Alternative static site generators (Hugo, Astro)
//!    - Replaces default moss generator
//!
//! 4. **`on_process_html()`** - Enhance generated HTML
//!    - Inject scripts, add social buttons
//!    - Modify final HTML before serving
//!
//! 5. **`on_deploy()`** - Push to hosting platforms
//!    - Alternative deployment methods
//!    - See `crate::preview::commands::publish_to_github_pages()` for reference
//!
//! 6. **`publish_copy()`** and the other copy hooks - POSSE to external platforms
//!    - moss plans each copy when a publish lands; `plugins::syndicate::send_copies` sends them once it is live
//!    - Example: matters plugin
//!    - Receives one copy job at a time
//!
//! # Plugin Storage Structure
//!
//! ```text
//! project-folder/
//! ├── .moss/
//! │   ├── plugins/
//! │   │   └── matters/                 # Plugin directory
//! │   │       ├── manifest.json        # Plugin metadata
//! │   │       └── main.js              # Plugin code
//! │   ├── syndication/                 # Plugin data storage
//! │   │   └── article-name/
//! │   │       └── matters.json         # Fetched comments, likes
//! │   ├── config.toml                  # Plugin configuration
//! │   └── site/                        # Generated output (cleaned on rebuild)
//! ```
//!
//! # Hook Execution Flow
//!
//! ```text
//! ┌──────────────┐
//! │ moss build │
//! └──────┬───────┘
//!        │
//!        v
//! ┌────────────────┐
//! │ Scan folder    │  build::analysis::scan_folder()
//! └──────┬─────────┘
//!        │
//!        v
//! ┌──────────────────┐
//! │ on_process_file  │  ← Plugin Hook #1 (fetch external data)
//! └──────┬───────────┘
//!        │
//!        v
//! ┌─────────────────┐
//! │ Generate HTML   │  build::generate_blocking_content()
//! └──────┬──────────┘
//!        │
//!        v
//! ┌─────────────┐
//! │ Deploy site │  preview::commands::publish_to_github_pages()
//! └──────┬──────┘
//!        │
//!        v
//! ┌──────────────┐
//! │ publish_copy │  ← Plugin Hook #2 (POSSE to platforms)
//! └──────────────┘
//! ```
//!
//! # Usage Example
//!
//! ```ignore
//! use crate::plugins::{PluginManager, PluginContext};
//!
//! # async fn example() -> Result<(), String> {
//! // Initialize plugin manager for a project
//! let manager = PluginManager::new("/path/to/project", app_handle)?;
//!
//! // Build context with build data
//! let context = manager.build_context(
//!     "/path/to/project",
//!     "/path/to/project/.moss",
//!     "/path/to/project/.moss/site",
//!     "HomepageWithCollections",
//!     vec!["posts".to_string()],
//!     10,
//!     Some("index.md".to_string()),
//! );
//!
//! // Execute hooks for all plugins
//! let updated_context = manager.execute_hook("on_process_file", context).await?;
//! # Ok(())
//! # }
//! ```
//!
//! # Reference Implementation
//!
//! The **matters** plugin serves as the reference implementation:
//!
//! - Category: Syndicator
//! - Hook: `syndicate`
//! - Purpose: POSSE to Matters.town (Web3 publishing platform)
//! - Method: Browser automation via Tauri WebviewWindow
//! - Location: `matters-test/.moss/plugins/matters/`
//!
//! See the plugin documentation in the matters-test directory for implementation details.
//!
//! # Module Structure
//!
//! - [`types`] - Core type definitions (PluginManifest, PluginContext, etc.)
//! - [`discovery`] - Plugin loading and configuration reading
//! - [`manager`] - Plugin orchestration and hook execution
//! - [`commands`] - Tauri commands for frontend plugin interaction
//! - [`bundled`] - Bundled plugin embedding and extraction

pub use moss_build::plugins::bundled;
// The `include_dir!` embed and its seed — `pub` so an integration test can
// seed the set the crossed readers see, as startup does.
pub mod bundled_embed;

pub use moss_build::plugins::plugin_dir;
pub mod commands;
pub(crate) mod cookie_store;
pub use moss_build::plugins::project_files;
pub use moss_build::plugins::contributions;
pub use moss_build::plugins::discovery;
// Off-webview plugin execution engine, under the app's own spelling.
pub use moss_build::engine;
// App-side part of the acceptance suite (adapter/sink/bundled); the
// engine-only half travels with the engine.
#[cfg(test)]
mod engine_acceptance;
pub use moss_build::plugins::fingerprint;
pub use moss_build::plugins::install;
pub use moss_build::plugins::manager;
pub mod plugin_config;
pub use moss_build::plugins::manager::engine_adapter as plugin_engine;
pub mod plugin_install;
pub mod runtime;
// Back-compat: `plugins::plugin_runtime::cmd_name` keeps working.
pub use runtime as plugin_runtime;
pub use moss_build::plugins::registry;
pub use moss_build::plugins::manager::signal_route;
pub mod syndicate;
pub mod tauri_app_host;
pub use moss_build::plugins::setup;
pub use moss_build::plugins::types;
// Reachability probe + failure classifier for the login browser-panel.
pub mod login_probe;
pub(crate) mod live_sync;

pub use manager::PluginManager;
pub use types::{
    AddressKind, Capability, ConfigureDomainContext, DeployAddress, DeployResult, DeploymentInfo,
    DnsTarget, HookResult, ProcessContext, ProjectInfo, Toast, ToastOutcome,
    TriggerContext,
};

