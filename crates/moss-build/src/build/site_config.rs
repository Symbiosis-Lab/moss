//! The build's config readers — `.moss/config.toml`, `.moss/state.toml`, and
//! the one app-level flag the pipeline consults.
//!
//! Moved from `domain/config.rs` (2026-08-27): the reader
//! family crosses into the build tree so it travels into `crates/moss-build`
//! with the pipeline; the modal-driven writers stay app-side in
//! `domain/config.rs`, which re-exports these readers so existing paths keep
//! working. `ManagedToml` and the one write primitive joined this crate on
//! 2026-09-07 (`vault::config`) so `moss env` writes in
//! both binaries. The eviction-aware read lives here because the
//! cloud-readiness machinery is already in-cluster.

use crate::config::deployment::DomainDeploymentConfig;
use crate::config::environment::{parse_env_name, HostingEnvironment};
use crate::config::services::ServicesConfig;
use crate::config::ConfigFile;
use std::path::Path;
use toml::Value;

/// Reads a moss-managed TOML file, returning `None` only when it is genuinely
/// absent.
///
/// This replaces the `path.exists()` pre-check these functions used to open
/// with. `exists()` is a stat, and a stat succeeds for a cloud-evicted file
/// whose bytes are not here — while on macOS 12-13 it does the opposite, since
/// an evicted file's real path returns ENOENT and the data hides in a
/// `.name.icloud` sibling. Both readings are wrong, in opposite directions.
/// Absence has to be proven from the error, which is what
/// `is_definitely_absent` does.
pub fn read_managed_toml(path: &Path) -> Result<Option<String>, String> {
    match crate::build::cloud_readiness::read_to_string_with_materialize_wait(
        path,
        crate::build::cloud_readiness::INTERACTIVE_DEADLINE,
    ) {
        Ok(content) => Ok(Some(content)),
        Err(e) if crate::build::icloud::is_definitely_absent(path, &e) => Ok(None),
        Err(e) => Err(format!("Failed to read {}: {}", path.display(), e)),
    }
}

/// The no-wait twin of [`read_managed_toml`], for a caller that must answer
/// before a download completes rather than wait on it — a pre-build guard
/// scanning several candidate folders, not a build step already committed to
/// reading this one file. Built on
/// [`crate::build::cloud_readiness::probe_input`] instead of the
/// materialize-wait reader, so it never blocks: a file still in the cloud
/// folds into `Err` here, the same bucket a real I/O error lands in, never
/// into `Ok(None)`. `None` stays reserved for a file
/// [`crate::build::icloud::is_definitely_absent`] can prove is gone, so a
/// caller can never mistake "still downloading" for "never existed".
pub fn read_managed_toml_no_wait(path: &Path) -> Result<Option<String>, String> {
    use crate::build::cloud_readiness::Found;
    match crate::build::cloud_readiness::probe_input(path) {
        Ok(Found::Bytes(bytes)) => String::from_utf8(bytes)
            .map(Some)
            .map_err(|e| format!("{} is not valid UTF-8: {}", path.display(), e)),
        Ok(Found::InCloud) => Err(format!("{} is still in the cloud", path.display())),
        Err(e) if crate::build::icloud::is_definitely_absent(path, &e) => Ok(None),
        Err(e) => Err(format!("Failed to read {}: {}", path.display(), e)),
    }
}

/// Read and parse `.moss/config.toml`, or an empty config when the file is
/// genuinely absent.
///
/// **This is where the two halves of the reader meet.** The read is
/// eviction-aware — [`read_managed_toml`] proves absence from the error rather
/// than from a stat, so an iCloud-evicted config never reads as "no settings".
/// The parsing and every lookup are [`crate::config::ConfigFile`]'s, in
/// the open crate, so a `moss-cli` that reads the same file with
/// `std::fs::read_to_string` interprets it identically.
///
/// Parsed once per call, so a caller that wants several keys should hold the
/// result rather than ask again — asking again is a second read of a file that
/// may have changed in between.
pub fn read_project_config(project_path: &str) -> Result<ConfigFile, String> {
    project_config_read_with(project_path, read_managed_toml)
}

/// Reads one managed `.moss/*.toml`: [`read_managed_toml`], or its no-wait twin.
pub type TomlReader = fn(&Path) -> Result<Option<String>, String>;

fn project_config_read_with(project_path: &str, read: TomlReader) -> Result<ConfigFile, String> {
    let config_path = Path::new(project_path).join(".moss").join("config.toml");
    match read(&config_path)? {
        Some(text) => ConfigFile::parse(&text),
        None => Ok(ConfigFile::empty()),
    }
}

/// The settings a build goes by, refused when the scan read the folder under
/// other plain folders: what strangers wrote may be in its result whole.
pub(crate) fn parse_as_scanned(text: &str, scanned: &moss_core::frontmatter::plain_folders::PlainFolders) -> Result<ConfigFile, String> {
    let config = ConfigFile::parse(text)?;
    if config.plain_folders()? != *scanned {
        return Err("`[build] plain` or `guest` changed while the site was being read. Build it again.".into());
    }
    Ok(config)
}

/// Why this moss is too old for a site. An older engine meeting newer syntax
/// renders it wrong without an error, so the folder has to say so: preview
/// still renders (with a notice), while every door that reaches an audience
/// refuses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unmet {
    /// `.moss/config.toml` was saved by a moss whose settings schema this one
    /// predates. No version: which later release reads it is unknowable here.
    SchemaAhead { found: u32 },
    /// A `min_moss_version` above this moss, from the site or a plugin.
    Needs { version: String, by: NeededBy },
    /// A plugin `min_moss_version` that is not a version: the loader refuses
    /// the plugin, so the doors refuse the site.
    UnreadableFloor { floor: String, plugin: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NeededBy {
    Site,
    Plugin(String),
}

impl Unmet {
    /// `Needs` when `floor`, asked for by `by`, is above this moss.
    pub fn needs(floor: &str, by: NeededBy) -> Option<Unmet> {
        (crate::system::meets_floor(floor) == Some(false)).then(|| Unmet::Needs { version: floor.to_string(), by })
    }
}

impl std::fmt::Display for Unmet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let running = crate::system::app_version();
        match self {
            Unmet::SchemaAhead { found } => write!(
                f,
                "This site's .moss/config.toml is schema_version {found}, newer than this app \
                 supports (up to {}). Acting now would use every unrecognized setting at its \
                 default. Update moss first.",
                crate::config::migrations::CURRENT_VERSION,
            ),
            Unmet::Needs { version, by: NeededBy::Site } => write!(
                f,
                "This site needs moss {version} or later (min_moss_version in .moss/config.toml); \
                 this is moss {running}, which may render it wrong. Update moss first.",
            ),
            Unmet::Needs { version, by: NeededBy::Plugin(name) } => write!(
                f,
                "The {name} plugin in this site needs moss {version} or later; this is moss \
                 {running}. Update moss first.",
            ),
            Unmet::UnreadableFloor { floor, plugin } => write!(
                f,
                "The {plugin} plugin in this site names a moss version moss can't read: \
                 {floor}. Update or remove the plugin.",
            ),
        }
    }
}

/// Whether this moss is new enough for the site: the folder's settings
/// schema, its `min_moss_version`, and each plugin manifest's, whichever asks
/// for most. The site's own floor asks for nothing when it does not parse; a
/// plugin's refuses, as the loader refuses that plugin.
pub fn moss_requirement(cfg: &ConfigFile, plugins_dir: &Path) -> Option<Unmet> {
    if let Some(found) = cfg.schema_version_ahead() {
        return Some(Unmet::SchemaAhead { found });
    }
    let site = cfg.min_moss_version().and_then(|v| Unmet::needs(v, NeededBy::Site));
    // Site last, so it names the requirement when a plugin asks for the same.
    plugin_requirements(plugins_dir)
        .into_iter()
        .chain(site)
        .max_by_key(|unmet| match unmet {
            Unmet::Needs { version, .. } => crate::system::version_core(version),
            Unmet::SchemaAhead { .. } | Unmet::UnreadableFloor { .. } => None,
        })
}

/// Each plugin floor this moss does not meet, read without loading the
/// plugin: a refused plugin's floor still counts, since the site may not work
/// without it. A manifest that cannot be read or is not JSON contributes nothing.
fn plugin_requirements(plugins_dir: &Path) -> Vec<Unmet> {
    use crate::plugins::install::registry_client::enforce::Refusal;
    let Ok(entries) = std::fs::read_dir(plugins_dir) else { return Vec::new() };
    entries
        .flatten()
        .filter_map(|entry| {
            let manifest = crate::plugins::bundled::read_installed_floor(&entry.path())?;
            let plugin = moss_core::untrusted_text::bounded(&manifest.name, moss_core::untrusted_text::MAX_NAME);
            match manifest.refusal()? {
                Refusal::Incompatible { needs, .. } => Some(Unmet::Needs { version: needs, by: NeededBy::Plugin(plugin) }),
                Refusal::UnreadableFloor { floor } => Some(Unmet::UnreadableFloor { floor, plugin }),
                _ => None,
            }
        })
        .collect()
}

/// The shared refusal every outward door (publish, syndicate, email send)
/// goes through before acting on a site: a moss too old for it would publish
/// settings at their defaults, or pages its engine renders wrong, to a real
/// audience. One function so these doors agree.
///
/// A config READ failure (evicted, half-synced, permissions) is deliberately
/// not a refusal — only a confirmed [`Unmet`] is. Something upstream already
/// owns surfacing a genuine read error, and refusing a publish on a transient
/// I/O hiccup this check merely stumbled over would be a new failure mode.
pub fn ensure_config_current(project_path: &str) -> Result<(), String> {
    let Ok(cfg) = read_project_config(project_path) else { return Ok(()) };
    let plugins_dir = crate::moss_paths::MossPaths::new(Path::new(project_path)).plugins_dir();
    match moss_requirement(&cfg, &plugins_dir) {
        Some(unmet) => Err(unmet.to_string()),
        None => Ok(()),
    }
}

/// The config checks every publish route runs first: this moss is new enough
/// for the site ([`ensure_config_current`]), and a site that names plain or
/// guest folders, or whose generation being published restricted a page,
/// carries the first moss that reads them as its floor. Settings that cannot be
/// read and a floor that cannot be written refuse the publish.
pub fn publish_door(project_path: &Path, restricts_pages: bool) -> Result<(), String> {
    use crate::vault::config::{require_moss, MEMBERS_MOSS, PLAIN_MOSS};
    let site = project_path.to_string_lossy();
    ensure_config_current(&site)?;
    let floor = if !read_project_config(&site)?.plain_folders()?.is_empty() {
        PLAIN_MOSS
    } else if restricts_pages {
        MEMBERS_MOSS
    } else {
        return Ok(());
    };
    require_moss(project_path, floor).map_err(|e| format!("moss could not write .moss/config.toml. {e}"))
}

/// The most origins `[site] embeddable_on` may name; the host refuses more.
const MAX_EMBED_ORIGINS: usize = 10;

/// `[site] embeddable_on`: the other sites allowed to show this one in a frame.
/// moss sends the list with every publish to a moss host, `[]` when the key is
/// absent, and the host answers each page with a matching `frame-ancestors`
/// header (browsers ignore `frame-ancestors` in a `<meta>` tag).
///
/// The origins, lower-cased, each once. A value that
/// is not a list of origins stops the publish: sending `[]` in its place would
/// clear what the host has.
pub(crate) fn embeddable_on(project: &Path) -> Result<Vec<String>, String> {
    let config = read_project_config(&project.to_string_lossy())?;
    embed_origins(config.site_value("embeddable_on"))
}

fn embed_origins(value: Option<&toml::Value>) -> Result<Vec<String>, String> {
    let Some(value) = value else { return Ok(Vec::new()) };
    let Some(entries) = value.as_array() else {
        return Err("[site] embeddable_on must be a list of origins, such as [\"https://example.org\"].".into());
    };
    if entries.len() > MAX_EMBED_ORIGINS {
        return Err(format!("[site] embeddable_on names {} origins; at most {MAX_EMBED_ORIGINS}.", entries.len()));
    }
    let mut origins: Vec<String> = Vec::new();
    for entry in entries {
        let origin = entry.as_str().map(str::to_ascii_lowercase).filter(|o| is_embed_origin(o));
        let Some(origin) = origin else {
            return Err(format!("[site] embeddable_on: {entry} is not an origin. Write https:// and a host, with an optional port and nothing after it, such as \"https://example.org\"."));
        };
        if !origins.contains(&origin) {
            origins.push(origin);
        }
    }
    Ok(origins)
}

/// `https://` + a host of letters, digits, dots and hyphens + an optional port:
/// the host's own rule, since the value goes into its server config.
fn is_embed_origin(origin: &str) -> bool {
    let Some(rest) = origin.strip_prefix("https://") else { return false };
    let (host, port) = rest.split_once(':').unwrap_or((rest, ""));
    let port_ok = rest.len() == host.len() || (!port.is_empty() && port.len() <= 5 && port.bytes().all(|b| b.is_ascii_digit()));
    !host.is_empty() && host.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-') && port_ok
}

/// The `[services]` table of an already-read config, so a build that has parsed
/// `.moss/config.toml` once does not read it again.
pub(crate) fn parse_services(config: &crate::config::ConfigFile) -> Result<ServicesConfig, String> {
    match config.section(&["services"]) {
        Some(v) => v.clone().try_into().map_err(|e| format!("[services] in .moss/config.toml could not be read, so none of it is used: {}", e.to_string().trim().replace('\n', " "))),
        None => Ok(ServicesConfig::default()),
    }
}

/// Read `[services.<kind>]` sections from .moss/config.toml. Permissive —
/// unknown providers are preserved as-is in the `provider` field; wiring
/// errors are not checked here. Call `validate()` on the returned config
/// from the site-load boundary (once per folder open) to surface load errors.
///
/// Consumers that read services config on hot paths (e.g. per-page render)
/// should use this permissive reader so a misconfigured section doesn't
/// convert into a render-time panic.
pub fn get_services_config(project_path: &str) -> Result<ServicesConfig, String> {
    let config = read_project_config(project_path)?;
    let mut services = parse_services(&config)?;
    // A script set only in the home page's front matter still counts, read in
    // memory: reading a site never writes its config, and the next explicit
    // edit of the analytics setting saves it.
    if services.analytics.as_ref().and_then(|a| a.script.as_ref()).is_none() {
        if let Some(script) = frontmatter_analytics(project_path) {
            let analytics = services.analytics.get_or_insert_with(Default::default);
            analytics.script = Some(script);
            analytics.common.provider.get_or_insert_with(|| "goatcounter".to_string());
        }
    }
    Ok(services)
}

/// The `analytics:` script URL in the home page's front matter, if any. A
/// cloud-evicted home page reads as none for this call only.
fn frontmatter_analytics(project_path: &str) -> Option<String> {
    let root = crate::vault::paths::VaultRoot::resolve(project_path);
    let home = crate::build::quick_detect_homepage(&root)?;
    let content = crate::build::cloud_readiness::read_input_if_present(&root.path().join(home))
        .ok()
        .flatten()?;
    let value = moss_core::frontmatter::frontmatter_map(&content)
        .get("analytics")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().trim_matches('"').trim_matches('\'').to_string())?;
    (!value.is_empty()).then_some(value)
}

/// Read `[site].rss_footer`. None = not set (caller uses its own default).
pub fn get_site_rss_footer(project_path: &str) -> Result<Option<bool>, String> {
    get_site_bool_field(project_path, "rss_footer")
}

/// Read `[site].search` — full-text search index + nav entrance.
/// None = not set (caller uses its own default, which is off).
pub fn get_site_search(project_path: &str) -> Result<Option<bool>, String> {
    get_site_bool_field(project_path, "search")
}

/// Get the flat deployment view for a project.
///
/// Composed from two files, matching who owns what: `.moss/state.toml
/// [deployment]` holds moss's own records (project identity + one
/// [`crate::config::deployment::DeploymentRecord`] per target ever
/// published), while the selector — which target is in effect NOW — derives
/// from the user's `[hooks] deploy` in config.toml and the records
/// ([`crate::config::deployment::DeploymentState::deploy_method`]). The returned
/// view carries the ACTIVE target's record; the other targets' records stay
/// on disk untouched, which is what lets a user switch hosts freely.
pub fn get_domain_config(project_path: &str) -> Result<DomainDeploymentConfig, String> {
    domain_config_read_with(project_path, read_managed_toml)
}

/// [`get_domain_config`] with every file read through `read`, so a caller that
/// must answer at once passes [`read_managed_toml_no_wait`].
pub fn domain_config_read_with(project_path: &str, read: TomlReader) -> Result<DomainDeploymentConfig, String> {
    // ONE parse of config.toml for every authored input: the site id, the
    // target selector (`[hooks] deploy`) and the site's address (`[site].url`).
    // The raw key, deliberately NOT `plugins::discovery::get_hook_config`, which
    // injects the build-time `DEFAULT_DEPLOYER` fallback: an unconfigured
    // folder must read as "no selection" so the first publish opens the
    // choice, not a silent default.
    let config = project_config_read_with(project_path, read)?;
    let state = deployment_state_for(project_path, read, &config)?;
    let hooks_deploy = config
        .section(&["hooks", "deploy"])
        .and_then(|v| v.as_str())
        .map(str::to_string);
    // `domain` on the view is the address's host, which every reader of it
    // (the Host row, the DNS check, plugins) wants.
    let domain = config
        .site_address()?
        .and_then(|url| crate::build::site_url::SiteUrl::parse(&url).ok())
        .map(|url| url.host_name().to_string());
    let method = state.deploy_method(hooks_deploy.as_deref());
    Ok(state.flat_view(method, domain))
}

/// The deploy plugin Publish will dispatch to, or `None` for moss's own
/// hosting. Every "where is this site about to go" question — the Host row, the
/// setup gate, the dispatcher, the GitHub-Pages subpath guard, the video cap —
/// asks this one, so none of them can answer differently from the others.
///
/// It is the derived deploy method with moss's own name filtered out, and that
/// is the whole of it. The method is non-moss only when the user pinned
/// `[hooks] deploy`, and a pinned hook is exactly what
/// `plugins::discovery::resolve_deploy_plugin` returns before it ever looks at
/// the plugin list — so consulting discovery here could only ever hand back the
/// value already in hand, at the price of a directory walk and a manifest parse
/// on a path the serving watch hits every tick. No `deploy_method` at all means
/// moss too: a vault that has never published opens the moss wizard even with a
/// deploy plugin installed, matching `hasDeployConfig == false →
/// FirstPublishModal`.
///
/// Lives beside [`get_domain_config`] because it is a pure function of it —
/// app-side and build-side callers then share one answer instead of the four
/// divergent resolvers this replaced.
pub fn current_deploy_plugin(project_path: &str) -> Option<String> {
    get_domain_config(project_path)
        .unwrap_or_default()
        .deploy_method
        .filter(|m| m != crate::config::deployment::MOSS_TARGET_ID)
}

/// The version-ahead guard plus the typed parse, over a document a loader
/// already produced — the part [`read_deployment_state`] and the nested-site
/// scan's no-wait read share, so a `schema_version` newer than
/// this build's [`crate::config::migrations::STATE_CURRENT_VERSION`] is
/// refused the same way regardless of which door read the bytes, in the same
/// shape as `config.toml`'s `VersionAhead`. A file with no `schema_version`
/// key still reads as v0 (pre-existing sites, and any `state.toml` never
/// touched by a binary new enough to stamp it) and is not an error.
pub(crate) fn deployment_state_from_document(
    state_path: &Path,
    content: &str,
) -> Result<crate::config::deployment::DeploymentState, String> {
    let state: Value = toml::from_str(content)
        .map_err(|e| format!("Failed to parse state.toml: {}", e))?;
    if let Some(table) = state.as_table() {
        if let Some(found) = crate::config::migrations::version_ahead(
            table,
            crate::config::migrations::STATE_CURRENT_VERSION,
        ) {
            return Err(format!(
                "{} is at schema_version {found}, newer than this build of moss supports \
                 (up to {}). Refusing to read — update moss before deploying or checking \
                 this site's publish status.",
                state_path.display(),
                crate::config::migrations::STATE_CURRENT_VERSION,
            ));
        }
    }
    crate::config::deployment::DeploymentState::from_toml(state.get("deployment"))
}

/// Parse `.moss/state.toml [deployment]` into the persisted shape, lifting a
/// legacy flat block into `targets[<slot>]` in memory (persisted on the next
/// save by `save_domain_config`, which does the same lift on its own read).
///
/// The one guarded loader for `state.toml`: every reader in this crate that
/// can afford to wait on a cloud download (`get_domain_config` and
/// everything built on it) reaches the file through here.
pub fn read_deployment_state(
    project_path: &str,
) -> Result<crate::config::deployment::DeploymentState, String> {
    deployment_state_read_with(project_path, read_managed_toml)
}

fn deployment_state_read_with(
    project_path: &str,
    read: TomlReader,
) -> Result<crate::config::deployment::DeploymentState, String> {
    let config = project_config_read_with(project_path, read)?;
    deployment_state_for(project_path, read, &config)
}

/// The folder's deployment state, its site id taken from `config.toml`, which
/// travels with the folder: a copy synced or cloned without the `state.toml`
/// of the computer that published it still names its site.
fn deployment_state_for(
    project_path: &str,
    read: TomlReader,
    config: &ConfigFile,
) -> Result<crate::config::deployment::DeploymentState, String> {
    let state_path = Path::new(project_path).join(".moss").join("state.toml");
    let mut state = match read(&state_path)? {
        Some(content) => deployment_state_from_document(&state_path, &content)?,
        None => Default::default(),
    };
    if let Some(site) = moss_site(config) {
        state.site_id = Some(site);
    }
    Ok(state)
}

/// `[deploy.moss] site`: the folder's site on moss's hosting.
pub(crate) fn moss_site(config: &ConfigFile) -> Option<String> {
    let site = config.section(&["deploy", "moss", "site"])?.as_str()?.trim();
    (!site.is_empty()).then(|| site.to_string())
}

/// The folder's site id on moss's hosting.
///
/// The "have I deployed this folder yet?" question, which the domain verb, the
/// email commands and the newsletter sender each ask before they can name a
/// site. It sits beside the reader it wraps rather than in any one caller.
pub fn site_id_for_folder(folder: &Path) -> Result<String, String> {
    let config = get_domain_config(&folder.to_string_lossy())
        .map_err(|e| format!("failed to read the folder's site: {}", e))?;
    config
        .site_id
        .ok_or_else(|| "no site_id — publish this folder first (moss publish <folder>)".to_string())
}

/// The seta a build's forms post to, and the site's id there when it has one.
#[derive(Debug, Clone, PartialEq)]
pub struct SetaSite {
    pub url: &'static str,
    /// `None` with no site on moss's service: forms that post to seta render pending.
    pub site_id: Option<String>,
}

impl Default for SetaSite {
    fn default() -> Self {
        SetaSite { url: HostingEnvironment::Production.seta_url(), site_id: None }
    }
}

impl SetaSite {
    /// Read once per build, for the subscribe and request forms alike.
    pub fn read(project_path: &str) -> Self {
        let deploy = get_domain_config(project_path).unwrap_or_default();
        SetaSite {
            url: resolve_environment(project_path).seta_url(),
            site_id: deploy.seta_site_id().map(str::to_string),
        }
    }

    pub fn hosted(&self) -> Option<(&str, &str)> {
        self.site_id.as_deref().map(|id| (self.url, id))
    }
}

/// Resolve the hosting environment for a project.
///
/// Precedence (highest first):
/// 1. `MOSS_ENV` env var — a *named* environment (also selects the matching Stripe key).
/// 2. `MOSS_SETA_URL` raw-URL override — localhost/127.0.0.1 URLs resolve to `Local`
///    (badge shows LOCAL, test Stripe/Matters keys apply); any other URL resolves to
///    `Production` (the URL itself is used directly by `get_seta_url()` / the env
///    constructors regardless of this label).
/// 3. `.moss/config.toml` top-level `environment` field.
/// 4. Default: Production.
pub fn resolve_environment(project_path: &str) -> HostingEnvironment {
    resolve_environment_with(project_path, read_managed_toml).unwrap_or(HostingEnvironment::Production)
}

/// [`resolve_environment`] for a caller that must not wait on a download:
/// `None` when the answer lives in a config that is still in the cloud.
pub fn resolve_environment_no_wait(project_path: &str) -> Option<HostingEnvironment> {
    resolve_environment_with(project_path, read_managed_toml_no_wait)
}

/// `None` when the config could not be read and nothing above it decided.
fn resolve_environment_with(project_path: &str, read: TomlReader) -> Option<HostingEnvironment> {
    if let Some(name) = crate::build::inputs::env("MOSS_ENV") {
        if let Some(env) = parse_env_name(name.trim()) {
            return Some(env);
        }
        log::info!("MOSS_ENV='{}' is not one of staging|local|production; ignoring", name);
    }
    if let Some(url) = crate::build::inputs::env("MOSS_SETA_URL") {
        // A raw URL carries no environment name. A localhost URL is the local-dev
        // backend, so label it Local; a staging URL is Staging; any other URL is
        // Production (the client uses the raw URL directly via get_seta_url()/
        // for_environment()). String-contains matches the localhost style above.
        let is_localhost = url.contains("localhost") || url.contains("127.0.0.1");
        return Some(if is_localhost {
            HostingEnvironment::Local
        } else if url.contains("staging.mosspub.com") {
            HostingEnvironment::Staging
        } else {
            HostingEnvironment::Production
        });
    }
    match project_config_read_with(project_path, read) {
        Ok(config) => Some(config.environment().and_then(|name| parse_env_name(name.trim())).unwrap_or(HostingEnvironment::Production)),
        Err(_) => None,
    }
}

/// Get the persisted site language from .moss/config.toml [site] section
pub fn get_site_lang(project_path: &str) -> Result<Option<String>, String> {
    Ok(read_project_config(project_path)?.site_lang().map(str::to_string))
}

/// Read `[editor].attachment_folder` — where dropped/pasted images land.
/// None = not set (caller uses the default: next to the page). Semantics and
/// validation live in [`moss_core::attachment`].
pub fn get_editor_attachment_folder(project_path: &str) -> Result<Option<String>, String> {
    Ok(read_project_config(project_path)?
        .section(&["editor", "attachment_folder"])
        .and_then(|v| v.as_str())
        .map(|s| s.to_string()))
}

/// Read the raw `[editor].attachment_folder` value ("" when unset). Invalid
/// values (absolute / `..`) surface a config diagnostic in the log and fall
/// back to the default, so a hand-edited config degrades to current behavior
/// instead of scattering images somewhere surprising.
///
/// Two callers on opposite sides of the app read this: the editor, to place an
/// image it is about to write, and the scan, to decide which directories are
/// storage rather than sections of the site. Both get the same string, so a
/// user who changes the setting moves both answers at once.
pub fn load_attachment_folder(project_path: &str) -> String {
    let raw = get_editor_attachment_folder(project_path)
        .ok()
        .flatten()
        .unwrap_or_default();
    match moss_core::attachment::validate_attachment_folder(&raw) {
        Ok(()) => raw,
        Err(reason) => {
            log::warn!(
                "config.toml [editor].attachment_folder = {raw:?} is invalid ({reason}); \
                 falling back to the default (next to the page)"
            );
            String::new()
        }
    }
}

/// Read the top-level `environment` key from `.moss/config.toml`.
/// Returns `None` if the file or key is absent. Top-level (not under `[site]`)
/// so it never collides with `state.toml`'s `[deployment]` section.
pub fn get_environment_field(project_path: &str) -> Result<Option<String>, String> {
    Ok(read_project_config(project_path)?
        .environment()
        .map(|s| s.to_string()))
}

/// Read a boolean field from `.moss/config.toml` under the `[site]` section.
fn get_site_bool_field(project_path: &str, field: &str) -> Result<Option<bool>, String> {
    Ok(read_project_config(project_path)?.site_bool(field))
}

/// Get the site-wide LaTeX-math preference from `.moss/config.toml`
/// `[site]` section. Returns `None` when the key is absent —
/// which is every site today, since nothing writes it. The caller treats
/// absence as `true`: math is on by default, and authors whose prose
/// makes `$` pair up opt out with `[site].math = false`.
pub fn get_site_math(project_path: &str) -> Result<Option<bool>, String> {
    get_site_bool_field(project_path, "math")
}

/// `[site].hard_line_breaks` — Obsidian-parity soft-break rendering.
pub fn get_site_hard_line_breaks(project_path: &str) -> Result<Option<bool>, String> {
    get_site_bool_field(project_path, "hard_line_breaks")
}

/// Read `[build].passthrough` from `.moss/config.toml`.
///
/// Returns an ordered list of path strings. Entries without a prefix are
/// explicit passthrough roots; entries prefixed with `!` opt a directory
/// OUT of auto-detection. Returns an empty vec when the key or file is absent.
pub fn get_build_passthrough(project_path: &str) -> Result<Vec<String>, String> {
    Ok(read_project_config(project_path)?.build_passthrough())
}

/// Read `[build].keep_generations` from `.moss/config.toml`.
///
/// How many generation directories under `.moss/build.nosync/generations/` survive
/// retention. `None` when the key is absent or not an integer; the caller
/// applies `store_gc::KEEP_GENERATIONS_DEFAULT` and the floor.
///
/// Lives here, beside [`get_build_passthrough`], because `config.toml` has one
/// reader by charter (`vault/config.rs`, of which this module is the current
/// home). `store_gc` itself stays free of config access.
///
/// A malformed value must never fail a build, so every error path folds to
/// `None` rather than propagating — an unreadable knob means "use the default",
/// not "stop".
pub fn get_build_keep_generations(project_path: &str) -> Option<usize> {
    read_project_config(project_path).ok()?.build_keep_generations()
}

/// Read `[build].prune_orphaned_images` from `.moss/config.toml` — whether
/// ship-time orphan pruning runs.
///
/// `None` when unset; the caller supplies the default (on). This is an OFF
/// SWITCH, not a feature flag: pruning decides "referenced" by scanning
/// emitted text, so a reference moss cannot see in the output — the live case
/// is a plugin building a src by concatenation, where the literal path never
/// appears in the JS — reads as unreferenced and the image is deleted from a
/// published site, silently. Until the reference set comes from the emitter
/// rather than a regex, a user hitting that has no
/// other recourse and support has nothing to suggest.
pub fn get_build_prune_orphaned_images(project_path: &str) -> Option<bool> {
    read_project_config(project_path)
        .ok()?
        .build_prune_orphaned_images()
}

/// Read `[history].enabled` from `.moss/config.toml`. `None` when the key or
/// file is absent or unreadable; `deploy::history` applies the default (on).
pub fn get_history_enabled(project_path: &str) -> Option<bool> {
    read_project_config(project_path).ok()?.history_enabled()
}

#[cfg(test)]
mod attachment_folder_tests {
    use super::{load_attachment_folder, site_id_for_folder};

    // Placement and validation are pinned by the shared golden vectors in
    // `moss_core::attachment`. What is only testable here is the config I/O
    // around them: an unreadable or rejected value must degrade to the
    // default rather than propagate.

    fn project_with_config(body: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let moss = dir.path().join(".moss");
        std::fs::create_dir_all(&moss).unwrap();
        std::fs::write(moss.join("config.toml"), body).unwrap();
        dir
    }

    #[test]
    fn invalid_config_value_falls_back_to_default_at_load() {
        let dir = project_with_config("[editor]\nattachment_folder = \"../escape\"\n");
        assert_eq!(load_attachment_folder(&dir.path().to_string_lossy()), "");
    }

    #[test]
    fn configured_value_round_trips_through_load() {
        let dir = project_with_config("[editor]\nattachment_folder = \"./assets\"\n");
        assert_eq!(load_attachment_folder(&dir.path().to_string_lossy()), "./assets");
    }

    #[test]
    fn missing_config_means_default() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load_attachment_folder(&dir.path().to_string_lossy()), "");
    }

    /// A folder nobody has deployed has no `site_id`, and the error says what
    /// to run — the domain verb and the newsletter sender both stop here.
    #[test]
    fn site_id_for_folder_errors_without_a_site() {
        let tmp = tempfile::tempdir().unwrap();
        let err = site_id_for_folder(tmp.path()).unwrap_err();
        assert!(err.contains("no site_id"), "got: {}", err);
    }
}

#[cfg(test)]
mod version_ahead_guard_tests {
    use super::*;

    fn project_with_schema_version(v: u32) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let moss = dir.path().join(".moss");
        std::fs::create_dir_all(&moss).unwrap();
        std::fs::write(moss.join("config.toml"), format!("schema_version = {v}\n")).unwrap();
        dir
    }

    fn requirement(config: &str, plugins: &[(&str, &str)]) -> Option<Unmet> {
        let dir = tempfile::tempdir().unwrap();
        for (folder, manifest) in plugins {
            let plugin = dir.path().join(folder);
            std::fs::create_dir_all(&plugin).unwrap();
            std::fs::write(plugin.join("manifest.json"), manifest).unwrap();
        }
        moss_requirement(&ConfigFile::parse(config).unwrap(), dir.path())
    }

    #[test]
    fn the_requirement_is_whichever_of_site_and_plugins_asks_for_most() {
        let needs = |version: &str, by: NeededBy| Some(Unmet::Needs { version: version.into(), by });
        assert_eq!(requirement("min_moss_version = \"99.0.0\"\n", &[]), needs("99.0.0", NeededBy::Site));
        assert_eq!(requirement("min_moss_version = \"0.0.1\"\n", &[]), None);
        assert_eq!(requirement("min_moss_version = \"soon\"\n", &[]), None);
        assert_eq!(requirement("", &[]), None);

        let plugin = |floor: &str| format!(r#"{{"name":"research","version":"1.0.0","entry":"main.js","min_moss_version":"{floor}"}}"#);
        assert_eq!(requirement("", &[("research", &plugin("98.0.0"))]), needs("98.0.0", NeededBy::Plugin("research".into())));
        assert_eq!(
            requirement("min_moss_version = \"97.0.0\"\n", &[("research", &plugin("98.0.0"))]),
            needs("98.0.0", NeededBy::Plugin("research".into()))
        );
        assert_eq!(requirement("min_moss_version = \"98.0.0\"\n", &[("research", &plugin("98.0.0"))]), needs("98.0.0", NeededBy::Site));
        assert_eq!(requirement("", &[("broken", "{ not json")]), None);
    }

    #[test]
    fn a_manifest_from_a_newer_moss_still_names_its_floor() {
        let newer = r#"{"name":"social","version":"2.0.0","entry":"main.js","min_moss_version":"98.0.0",
            "contributes":{"site_settings":{"settings":[{"key":"account","type":"a-type-from-the-future"}]}}}"#;
        assert_eq!(
            requirement("", &[("social", newer)]),
            Some(Unmet::Needs { version: "98.0.0".into(), by: NeededBy::Plugin("social".into()) })
        );
    }

    #[test]
    fn a_settings_schema_ahead_is_its_own_requirement() {
        let ahead = format!("schema_version = {}\nmin_moss_version = \"99.0.0\"\n", crate::config::migrations::CURRENT_VERSION + 3);
        assert_eq!(requirement(&ahead, &[]), Some(Unmet::SchemaAhead { found: crate::config::migrations::CURRENT_VERSION + 3 }));
    }

    /// The one door guard every outward door (publish, syndicate, email
    /// send) shares. Ablated by reverting `ensure_config_current` to
    /// `Ok(())` unconditionally: goes red on `is_err()`.
    #[test]
    fn ensure_config_current_refuses_only_a_confirmed_version_ahead() {
        let ahead = project_with_schema_version(crate::config::migrations::CURRENT_VERSION + 1);
        let err = ensure_config_current(ahead.path().to_str().unwrap()).unwrap_err();
        assert!(err.contains("schema_version") && err.contains("newer"), "got: {err}");

        let current = project_with_schema_version(crate::config::migrations::CURRENT_VERSION);
        assert!(ensure_config_current(current.path().to_str().unwrap()).is_ok());

        // A read failure (no config at all here — genuinely absent) must not
        // refuse: absence is not version-ahead.
        let absent = tempfile::tempdir().unwrap();
        assert!(ensure_config_current(absent.path().to_str().unwrap()).is_ok());
    }

    /// The publish door names the members floor only for a generation that
    /// restricted a page, and refuses when it cannot write it.
    #[cfg(unix)]
    #[test]
    fn publish_door_refuses_a_members_generation_whose_floor_cannot_be_written() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let moss = dir.path().join(".moss");
        std::fs::create_dir_all(&moss).unwrap();
        std::fs::write(moss.join("config.toml"), "[site]\n").unwrap();
        let allow = |mode| std::fs::set_permissions(&moss, std::fs::Permissions::from_mode(mode)).unwrap();
        allow(0o555);
        let (open, members) = (publish_door(dir.path(), false), publish_door(dir.path(), true));
        allow(0o755);
        assert_eq!(open, Ok(()));
        let err = members.unwrap_err();
        assert!(err.starts_with("moss could not write .moss/config.toml."), "got: {err}");
    }

    /// They may name a guest folder.
    #[test]
    fn publish_door_refuses_settings_it_cannot_read() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".moss")).unwrap();
        assert_eq!(publish_door(dir.path(), false), Ok(()), "a site without settings has none to read");
        std::fs::write(dir.path().join(".moss/config.toml"), "[build]\nguest = [\"gifts\"\n").unwrap();
        assert!(publish_door(dir.path(), false).is_err());
    }

    #[test]
    fn ensure_config_current_refuses_a_site_that_needs_a_newer_moss() {
        let dir = tempfile::tempdir().unwrap();
        let moss = dir.path().join(".moss");
        std::fs::create_dir_all(moss.join("plugins")).unwrap();
        std::fs::write(moss.join("config.toml"), "min_moss_version = \"99.0.0\"\n").unwrap();
        let err = ensure_config_current(dir.path().to_str().unwrap()).unwrap_err();
        assert!(err.contains("needs moss 99.0.0"), "got: {err}");
    }

    /// The loader refuses a plugin whose floor it can't read, so the outward
    /// doors refuse the site that carries it, naming the plugin.
    #[test]
    fn ensure_config_current_refuses_a_plugin_floor_moss_cannot_read() {
        let dir = tempfile::tempdir().unwrap();
        let plugin = dir.path().join(".moss/plugins/research");
        std::fs::create_dir_all(&plugin).unwrap();
        std::fs::write(dir.path().join(".moss/config.toml"), "[site]\n").unwrap();
        std::fs::write(plugin.join("manifest.json"), r#"{"name":"research","version":"1.0.0","entry":"main.js","min_moss_version":"0.15"}"#).unwrap();
        let err = ensure_config_current(dir.path().to_str().unwrap()).unwrap_err();
        assert!(err.contains("research plugin") && err.contains("names a moss version moss can't read: 0.15"), "got: {err}");
    }
}

#[cfg(test)]
mod state_version_ahead_guard_tests {
    use super::*;

    fn project_with_state(body: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let moss = dir.path().join(".moss");
        std::fs::create_dir_all(&moss).unwrap();
        std::fs::write(moss.join("state.toml"), body).unwrap();
        dir
    }

    /// A `state.toml` with no `schema_version` key — every pre-existing site,
    /// and any file a pre-guard binary wrote — reads as v0, not an error.
    #[test]
    fn no_schema_version_key_reads_as_v0_not_an_error() {
        let dir = project_with_state("[deployment]\nsite_id = \"blog\"\n");
        let path = dir.path().to_str().unwrap();
        let state = read_deployment_state(path).unwrap();
        assert_eq!(state.site_id.as_deref(), Some("blog"));

        // Same for a state.toml that does not exist at all.
        let absent = tempfile::tempdir().unwrap();
        assert!(read_deployment_state(absent.path().to_str().unwrap()).is_ok());
    }

    /// The one guarded loader refuses a `state.toml` a newer moss already
    /// stamped, in the same shape `config.toml`'s `VersionAhead` does.
    /// Ablated by commenting out the `version_ahead` check this test targets
    /// in `read_deployment_state`: goes red (returns `Ok` with defaulted
    /// fields instead of refusing) without it.
    #[test]
    fn read_deployment_state_refuses_a_version_ahead_file() {
        let dir = project_with_state(&format!(
            "schema_version = {}\n\n[deployment]\nsite_id = \"from the future\"\n",
            crate::config::migrations::STATE_CURRENT_VERSION + 1
        ));
        let path = dir.path().to_str().unwrap();
        let err = read_deployment_state(path).unwrap_err();
        assert!(
            err.contains("schema_version") && err.contains("newer"),
            "got: {err}"
        );
    }

    /// `get_domain_config` — the composed view every deploy-status caller
    /// reads — refuses the same way, because it reaches state.toml only
    /// through `read_deployment_state`.
    #[test]
    fn get_domain_config_refuses_a_version_ahead_state_toml() {
        let dir = project_with_state(&format!(
            "schema_version = {}\n\n[deployment]\nsite_id = \"from the future\"\n",
            crate::config::migrations::STATE_CURRENT_VERSION + 1
        ));
        let path = dir.path().to_str().unwrap();
        let err = get_domain_config(path).unwrap_err();
        assert!(
            err.contains("schema_version") && err.contains("newer"),
            "got: {err}"
        );
    }
}

#[cfg(test)]
mod frontmatter_analytics_tests {
    use super::*;

    fn site(config: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".moss")).unwrap();
        std::fs::write(dir.path().join(".moss/config.toml"), config).unwrap();
        std::fs::write(
            dir.path().join("index.md"),
            "---\ntitle: Home\nanalytics: \"https://example.goatcounter.com/count\"\n---\n\nHi\n",
        )
        .unwrap();
        dir
    }

    /// Ablated by deleting the fallback in `get_services_config`.
    #[test]
    fn a_script_only_in_the_home_page_front_matter_is_read_without_writing() {
        let config = "schema_version = 6\n";
        let dir = site(config);
        let services = get_services_config(dir.path().to_str().unwrap()).unwrap();
        let analytics = services.analytics.expect("front matter counts");
        assert_eq!(analytics.script.as_deref(), Some("https://example.goatcounter.com/count"));
        assert_eq!(analytics.common.provider.as_deref(), Some("goatcounter"));
        assert_eq!(std::fs::read_to_string(dir.path().join(".moss/config.toml")).unwrap(), config);
    }

    #[test]
    fn a_configured_script_wins_over_the_front_matter() {
        let dir = site("[services.analytics]\nprovider = \"goatcounter\"\nscript = \"https://own.example/count\"\n");
        let services = get_services_config(dir.path().to_str().unwrap()).unwrap();
        assert_eq!(services.analytics.unwrap().script.as_deref(), Some("https://own.example/count"));
    }
}

#[cfg(test)]
mod embeddable_on_tests {
    use super::embed_origins as origins;

    fn read(toml: &str) -> Result<Vec<String>, String> {
        let table: toml::Table = toml.parse().unwrap();
        origins(table.get("embeddable_on"))
    }

    #[test]
    fn absent_is_an_empty_list() {
        assert_eq!(origins(None), Ok(vec![]));
        assert_eq!(read("embeddable_on = []"), Ok(vec![]));
    }

    #[test]
    fn origins_are_lower_cased_and_kept_once() {
        assert_eq!(
            read(r#"embeddable_on = ["https://Example.org", "https://www.example.org:8443", "https://example.org"]"#),
            Ok(vec!["https://example.org".to_string(), "https://www.example.org:8443".to_string()])
        );
    }

    // The same vectors the host refuses.
    #[test]
    fn refuses_anything_but_an_origin_naming_it() {
        for entry in [r#""https://a.de\"\n}""#, r#""http://a.de""#, r#""https://a.de/""#, r#""https://a.de/path""#,
            r#""https://*.a.de""#, r#""https://a.de https://b.de""#, r#""""#, "7", r#""https://a.de:""#, r#""https://a.de:123456""#] {
            let err = read(&format!("embeddable_on = [{entry}]")).unwrap_err();
            assert!(err.contains("is not an origin"), "{entry}: {err}");
        }
    }

    #[test]
    fn refuses_a_value_that_is_not_a_list_and_more_than_ten() {
        assert!(read(r#"embeddable_on = "https://a.de""#).is_err());
        let many: Vec<String> = (0..11).map(|i| format!("\"https://a{i}.de\"")).collect();
        assert!(read(&format!("embeddable_on = [{}]", many.join(", "))).unwrap_err().contains("at most 10"));
    }
}

#[cfg(test)]
mod environment_no_wait_tests {
    use super::*;

    #[test]
    fn a_config_still_in_the_cloud_is_not_waited_for_and_not_guessed() {
        if crate::build::inputs::env("MOSS_ENV").is_some() || crate::build::inputs::env("MOSS_SETA_URL").is_some() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".moss")).unwrap();
        let config = dir.path().join(".moss/config.toml");
        std::fs::write(&config, "environment = \"staging\"\n").unwrap();
        let path = dir.path().to_str().unwrap();
        assert_eq!(resolve_environment_no_wait(path), Some(HostingEnvironment::Staging));

        let _cloud = crate::build::icloud::pretend::evicted(&config);
        let started = std::time::Instant::now();
        assert_eq!(resolve_environment_no_wait(path), None);
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }
}
