//! Reading `.moss/config.toml` — the half of it that belongs to the open crate.
//!
//! # Who owns this file
//!
//! The **app** owns `.moss/config.toml`: every setting is written from a
//! settings modal, and every writer lives in the app crate.
//! What ships here is the **reader**, because the CLI reads config too and
//! `moss-cli` cannot depend on the app crate (`scripts/check-crate-dag.mjs`
//! rule 4).
//!
//! # What is here, and what deliberately is not
//!
//! Here: turning the *text* of a config file into values — parse, then look a
//! key up. Not here: opening the file. That read is eviction-aware on macOS
//! (an iCloud-evicted config must never read as "absent", or a default is
//! written over the user's settings), and the code that proves absence from an
//! error lives in the build tree's cloud modules (`build::cloud_readiness`),
//! not here. So a caller reads the bytes however its platform
//! requires and hands the string to [`ConfigFile::parse`]:
//!
//! - the app reads through `build::cloud_readiness` (see
//!   `domain::config::read_managed_toml`), which waits for a materializing
//!   file rather than mistaking it for a missing one;
//! - a future `moss-cli` reads with `std::fs::read_to_string` **only where
//!   that is the whole story**. It is not the whole story on macOS, which
//!   moss-cli ships on: an iCloud-evicted config returns `NotFound` there, and
//!   a CLI that believed it would build the user's site with every setting at
//!   its default. The CLI needs the eviction-aware read too.
//!
//! Splitting it this way is also what keeps this module honest about a core
//! rule: **advanced users hand-edit this file.** Nothing here can
//! write, so nothing here can disturb a comment, a key order or a quoting
//! style. A reader preserves them by construction; the one writer primitive
//! this crate holds, [`crate::vault::config`],
//! preserves them with `infra::toml_rewrite`, and the app's modal-driven
//! writers go through the same door.

pub mod deployment;
pub mod environment;
pub mod forms;
pub mod lists;
pub mod map_layers;
pub mod migrations;
pub mod plugin_view;
pub mod services;
pub mod site_identity;
pub mod site_settings;

use moss_core::page::site_config::{ConfigTable, ConfigValue, CoreConfig};
use toml::Value;
use crate::config::site_settings::{site_faults, SiteFault};

/// The parsed contents of one `.moss/config.toml`.
///
/// Parsed once per call today, and holdable — which is the point. The app used
/// to re-read and re-parse the file **per key**: "a dozen parses of one file",
/// and so in principle a dozen different versions of it within one build. That
/// is now expressible as one value, but nothing holds it across a build yet;
/// that arrives with `ProjectConfig` on `BuildInputs`. Do not read this doc as
/// a claim that the duplication is already gone.
///
/// There is deliberately no `Default` impl. `Self::empty()` is only ever valid
/// for a file **proven** absent (see its doc), and a `Default` would make
/// `read_project_config(path).unwrap_or_default()` compile — which reads as
/// idiomatic Rust and silently builds a user's site with every setting at its
/// default when their config is merely unreadable.
#[derive(Debug, Clone)]
pub struct ConfigFile {
    root: toml::Table,
    core: CoreConfig,
    warnings: Vec<String>,
    /// The migrated config in core's value shape, tables in the order the file
    /// writes them; `root` reads tables back sorted by key.
    written: ConfigValue,
}

fn newsletter_destination(value: &Value) -> Option<Result<String, String>> {
    match value.as_str().map(str::trim) {
        Some("") => None,
        Some(service) => Some(provider_name(service).map(str::to_string)),
        None => Some(Err(provider_name_refusal(&value.to_string()))),
    }
}

/// Bulk import requires an actual channel table and no other newsletter destination.
pub fn hosted_email_channel(root: &toml::Table) -> Result<bool, String> {
    let channel = root.get("channels").and_then(|c| c.get("email"));
    let legacy = root.get("services").and_then(|s| s.get("email"));
    if channel.and_then(|c| c.get("provider")).and_then(newsletter_destination).is_some()
        || legacy.and_then(|s| s.get("provider")).is_some() {
        return Err("This site already uses another newsletter service.".into());
    }
    match channel {
        Some(Value::Table(_)) => Ok(true),
        Some(_) => Err("Check [channels.email] in config.toml.".into()),
        None => Ok(false),
    }
}

impl ConfigFile {
    pub fn hosted_email_channel(&self) -> Result<bool, String> {
        hosted_email_channel(&self.root)
    }

    /// Parse config text. Returns the parse error verbatim; a malformed config
    /// is never silently treated as an empty one, because "empty" is what the
    /// caller would then act on.
    ///
    /// The parsed value is migrated to `CURRENT_VERSION` **in memory** before
    /// any key is read (open-CLI slice 3). Once
    /// moss-cli is a separate binary, "no single migration point both reach"
    /// exists, and a host that forgets to migrate renders a v4 config's absent
    /// keys as defaults with no error anywhere — migrating at the one parse
    /// funnel closes that class for every host, current and future. The
    /// transform is idempotent, so the app's persisted-at-entry file passes
    /// through unchanged; persistence itself stays a host concern (the app's
    /// `persist_migration`, run only when an author edits the file) and no
    /// writer of a migrated config ships in this crate.
    /// A transform error falls back to the raw value: a config moss cannot
    /// migrate still renders with the keys it can read, matching the app's
    /// "corrupt config renders with absent-key defaults" stance.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut table: toml::Table = toml::from_str(text).map_err(|error| {
            let tail = error.span().and_then(|span| text.get(span.start..)).unwrap_or_default();
            let token = tail.strip_prefix('.').map_or(tail, |rest| rest.trim_start_matches([' ', '\t']));
            let hint = if token.chars().next().is_some_and(|c| !c.is_ascii()) {
                "\nPut non-ASCII keys or text values in quotes, for example [fields.\"階段\"]."
            } else { "" };
            format!("Failed to parse config.toml: {error}{hint}")
        })?;
        if let Err(e) = crate::config::migrations::migrate_to_current(&mut table) {
            log::info!(target: "config", "in-memory config migration failed, reading raw values: {e}");
        }
        let doc = text.parse::<toml_edit::Document>().ok();
        let written = ConfigValue::Table(core_table(&table, doc.as_ref().map(|doc| doc.as_table() as &dyn toml_edit::TableLike)));
        let (core, mut warnings) = CoreConfig::from_value(&written);
        warnings.extend(Self::site_faults_in(&table).into_iter().filter(SiteFault::is_problem).map(|fault| fault.to_string()));
        Ok(Self { root: table, core, warnings, written })
    }

    /// The config of a project that has none — every lookup answers `None`.
    ///
    /// Only ever stand this in for a file **proven** absent. A file that could
    /// not be read (evicted, half-synced, permissions) is not an empty file,
    /// and treating it as one hands every caller the default instead of the
    /// user's setting.
    pub fn empty() -> Self {
        Self {
            root: toml::Table::new(),
            core: Default::default(),
            warnings: Vec::new(),
            written: ConfigValue::Table(Default::default()),
        }
    }

    /// `Some(v)` when this file declared a schema newer than this build
    /// supports. Free — [`Self::parse`]'s `VersionAhead` short-circuits
    /// before touching `root`, so the original `schema_version` survives
    /// into `self.root` untouched and this is just [`migrations::version_ahead`]
    /// over the table already in hand. Callers that already hold a
    /// `ConfigFile` (e.g. the pipeline's one-parse-per-build `cfg`) should
    /// call this instead of re-reading and re-parsing the file.
    pub fn schema_version_ahead(&self) -> Option<u32> {
        crate::config::migrations::version_ahead(&self.root, crate::config::migrations::CURRENT_VERSION)
    }

    /// The oldest moss release that renders this site's design correctly, as
    /// its designer wrote it. moss never writes or raises it.
    pub fn min_moss_version(&self) -> Option<&str> {
        self.root.get("min_moss_version").and_then(|v| v.as_str())
    }

    /// Values of the wrong type under `[site] lang` and `[terms]`, one sentence
    /// each; the build reports them once, at its report point.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// `[site] lang` as written, read by the same typed reader every host uses.
    pub fn site_lang(&self) -> Option<&str> {
        self.core.site_lang()
    }

    /// The installed channels, read by the same reader as `plugins::discovery::get_channels_config`.
    pub fn channels(&self) -> crate::plugins::discovery::ChannelsConfig {
        crate::plugins::discovery::ChannelsConfig::from_raw(&self.root)
    }

    /// A field under `[site]`, untyped. Read `[site]` keys through a `site_*`
    /// helper: describe's drift test finds an unlisted key only there.
    pub fn site_value(&self, field: &str) -> Option<&Value> {
        self.root.get("site").and_then(|site| site.get(field))
    }

    /// A string field under `[site]`, e.g. `typesetting`.
    pub fn site_str(&self, field: &str) -> Option<&str> {
        self.site_value(field).and_then(|v| v.as_str())
    }

    /// The site's one authored address: `[site].url`, path included, or, in a
    /// folder written before `url` existed, `[site].domain` read as
    /// `https://<domain>/`. When both are set, `url` wins, and
    /// [`site_address_conflict`](Self::site_address_conflict) names the pair.
    pub fn site_address(&self) -> Result<Option<String>, String> {
        let url = self.site_str("url").map(str::trim).filter(|s| !s.is_empty());
        let domain = self.site_str("domain").map(str::trim).filter(|s| !s.is_empty());
        let Some(url) = url else {
            return Ok(domain.map(|d| format!("https://{d}/")));
        };
        crate::build::site_url::SiteUrl::parse(url).map_err(|e| format!("[site] url in .moss/config.toml: {e}"))?;
        Ok(Some(url.to_string()))
    }

    /// The problem for `[site] url` and `[site] domain` naming different
    /// hosts, which refuses publish.
    pub fn site_address_conflict(&self) -> Option<String> {
        let url = self.site_str("url").map(str::trim)?;
        let domain = self.site_str("domain").map(str::trim).filter(|s| !s.is_empty())?;
        let parsed = crate::build::site_url::SiteUrl::parse(url).ok()?;
        (!parsed.host_name().eq_ignore_ascii_case(domain)).then(|| format!(
            "[site] url = \"{url}\" and [site] domain = \"{domain}\" in .moss/config.toml name different hosts. This build uses url. To publish, delete domain, which url replaces."
        ))
    }

    /// A list-of-strings field under `[site]`, e.g. `me`; one string is a
    /// list of one. Entries that are not strings are skipped.
    pub fn site_strings(&self, field: &str) -> Vec<String> {
        match self.site_value(field) {
            Some(toml::Value::String(one)) => vec![one.clone()],
            Some(toml::Value::Array(items)) => items.iter().filter_map(|v| v.as_str()).map(str::to_string).collect(),
            _ => Vec::new(),
        }
    }

    /// A boolean field under `[site]`, e.g. `comments`, `math`.
    ///
    /// `None` means the key is absent — which is not the same as `false`.
    /// Most of these knobs default to ON, so the caller supplies the default.
    pub fn site_bool(&self, field: &str) -> Option<bool> {
        self.site_value(field).and_then(|v| v.as_bool())
    }

    /// What the build says about this config without calling it a problem.
    pub fn notes(&self) -> Vec<String> {
        let analytics = crate::build::site_config::parse_services(self).ok().and_then(|s| s.analytics_note());
        let site_notes = Self::site_faults_in(&self.root).into_iter().filter(|fault| !fault.is_problem()).map(|fault| fault.to_string());
        site_notes.chain(forms::notes(self.root.get("forms"))).chain(analytics.map(String::from)).collect()
    }

    fn site_faults_in(root: &toml::Table) -> Vec<SiteFault> {
        root.get("site").and_then(Value::as_table).map(site_faults).unwrap_or_default()
    }

    /// Per-channel link-back choice, falling back to the global default (on).
    pub fn syndication_link_back(&self, channel: &str) -> bool {
        self.root.get("channels").and_then(|v| v.get(channel)).and_then(|v| v.get("link_back")).and_then(Value::as_bool)
            .or_else(|| self.root.get("syndication").and_then(|v| v.get("link_back")).and_then(Value::as_bool))
            .unwrap_or(true)
    }

    /// `[channels.email] provider`: the newsletter service the site's subscribers
    /// also go to. `None` when unset or empty, which keeps them with moss alone.
    /// A name is ASCII letters, digits, `-` and `_`, since it is also a plugin's folder.
    pub fn newsletter_service(&self) -> Option<Result<String, String>> {
        self.section(&["channels", "email", "provider"]).and_then(newsletter_destination)
    }

    /// The top-level `environment` key. Top-level rather than under `[site]`
    /// so it never collides with `state.toml`'s `[deployment]` section.
    pub fn environment(&self) -> Option<&str> {
        self.root.get("environment").and_then(|v| v.as_str())
    }

    /// `[build].passthrough` — an ordered list of path strings. Entries with
    /// no prefix are explicit passthrough directories or scanned HTML files; a
    /// `!` prefix removes a match. Empty when the key is absent.
    pub fn build_passthrough(&self) -> Vec<String> {
        self.root
            .get("build")
            .and_then(|b| b.get("passthrough"))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// [`CoreConfig::plain_folders`].
    pub fn plain_folders(&self) -> Result<moss_core::frontmatter::plain_folders::PlainFolders, String> {
        self.core.plain_folders().cloned().map_err(str::to_string)
    }

    /// `[build].keep_generations` — how many generation directories survive
    /// retention. `None` when absent or not an integer; a malformed knob means
    /// "use the default", never "stop the build".
    pub fn build_keep_generations(&self) -> Option<usize> {
        self.root
            .get("build")
            .and_then(|b| b.get("keep_generations"))
            .and_then(|v| v.as_integer())
            .map(|n| n.max(0) as usize)
    }

    /// `[build].prune_orphaned_images` — whether ship-time orphan pruning
    /// runs. `None` when unset; the caller supplies the default (on).
    pub fn build_prune_orphaned_images(&self) -> Option<bool> {
        self.root
            .get("build")
            .and_then(|b| b.get("prune_orphaned_images"))
            .and_then(|v| v.as_bool())
    }

    /// `[history].enabled` — whether a landed publish snapshots into the
    /// vault's own publish-history store, at `.moss/history/`.
    /// `None` when unset; the caller's default is on.
    pub fn history_enabled(&self) -> Option<bool> {
        self.root
            .get("history")
            .and_then(|h| h.get("enabled"))
            .and_then(|v| v.as_bool())
    }

    /// A section by dotted path, e.g. `["services"]` or
    /// `["channels", "email", "send_mode"]`.
    ///
    /// The escape hatch for values whose typed form still lives in the app —
    /// `[services]` and `[channels.email.send_mode]` deserialize into types
    /// that sit on the Tauri command boundary today. The caller does the
    /// `try_into`; this hands it the subtree.
    pub fn section(&self, path: &[&str]) -> Option<&Value> {
        let (first, rest) = path.split_first()?;
        let mut cursor = self.root.get(*first)?;
        for key in rest {
            cursor = cursor.get(key)?;
        }
        Some(cursor)
    }

    /// `[site] children_count` as language pairs.
    pub fn children_count(&self) -> &[(String, String)] {
        self.core.children_count()
    }

    /// Every declared term kind, plus the built-ins no table replaced.
    pub fn terms_kinds(&self) -> Vec<moss_core::terms::config::RawKind> {
        self.core.terms_kinds()
    }

    /// The `[fields.<name>] label`s core reads, and their problems.
    pub fn field_labels(&self, raw_kinds: &[moss_core::terms::config::RawKind]) -> (moss_core::fields::FieldLabels, moss_core::fields::FieldValues, Vec<String>) {
        self.core.field_labels(raw_kinds)
    }

    /// The kinds whose `[terms.<key>]` block says `nav = true`, in the order
    /// the file writes them, each with its `order` if it set one.
    /// Whether a kind has a root page to link is decided later, from the terms
    /// the site actually has (`TermIndex::nav_entries`).
    pub fn terms_nav(&self) -> Vec<(String, Option<i32>)> {
        self.core.terms_nav()
    }

    /// The `[map.layers.<name>]` tables in written order. An error names the
    /// table and key that is wrong; the build stops on it. `source` and a
    /// missing `bbox` are settled later by [`map_layers::resolve_layers`].
    pub fn map_layers(&self) -> Result<Vec<map_layers::MapLayer>, String> {
        let order: Vec<&String> = match self.written.table().and_then(|root| root.get("map")?.table()?.get("layers")?.table()) {
            Some(layers) => layers.keys().collect(),
            None => Vec::new(),
        };
        map_layers::parse_layers(self.root.get("map"), |name| order.iter().position(|key| *key == name).unwrap_or(usize::MAX))
    }

    /// The `[forms.<name>]` tables in written order. A table that is not a
    /// table, or a key of the wrong type, is skipped.
    pub fn forms(&self) -> Vec<forms::FormDecl> {
        forms::parse_forms(self.root.get("forms"))
    }

    /// The `[redirects]` table: old address, new address, as the author wrote
    /// them. Optional — a config without it is a config with no hand-declared
    /// redirects, and adding the table needs no schema bump. A value that is
    /// not a string, or a `redirects` that is not a table, is reported and
    /// skipped; the entries around it still read.
    pub fn declared_redirects(&self) -> Vec<(String, String)> {
        use crate::build::cli_output::log_warn_problem;
        let Some(value) = self.root.get("redirects") else { return Vec::new() };
        let Some(table) = value.as_table() else {
            log_warn_problem!("[redirects] must be a table of old address = new address; ignoring it");
            return Vec::new();
        };
        let mut pairs = Vec::new();
        for (from, to) in table {
            match to.as_str() {
                Some(to) => pairs.push((from.clone(), to.to_string())),
                None => log_warn_problem!("[redirects] \"{from}\" must be a string address; skipping it"),
            }
        }
        pairs
    }

    /// The `[fields.<name>]` declarations, and one problem string for each
    /// table or key the build cannot use, the `label` problems included. The
    /// caller reports the problems once per build; core's reader says which
    /// declarations are kept.
    pub fn field_decls(&self) -> (Vec<moss_core::fields::FieldDecl>, Vec<String>) {
        let kinds = self.core.terms_kinds();
        let (labels, _, mut problems) = self.core.field_labels(&kinds);
        let (decls, more) = self.core.field_decls(&kinds, &labels);
        problems.extend(more);
        (decls, problems)
    }
}

/// A parsed table in core's value shape, keys in the order `written` (the same
/// table as the file wrote it) gives them and any key it lacks after them.
/// Converted by hand, not through serde: `toml`'s `Value` hands a datetime to a
/// deserializer as a string, so `lang = 1979-05-27` would read as a language
/// instead of a value to warn about.
pub(crate) fn core_table(table: &toml::Table, written: Option<&dyn toml_edit::TableLike>) -> ConfigTable {
    let first = written.into_iter().flat_map(|w| w.iter().map(|(key, _)| key)).filter(|key| table.contains_key(*key));
    let rest = table.keys().map(String::as_str).filter(|key| !written.is_some_and(|w| w.contains_key(key)));
    first.chain(rest).map(|key| {
        let below = written.and_then(|w| w.get(key)).and_then(|item| item.as_table_like());
        (key.to_string(), core_value(&table[key], below))
    }).collect()
}

fn core_value(value: &Value, written: Option<&dyn toml_edit::TableLike>) -> ConfigValue {
    match value {
        Value::String(text) => ConfigValue::Text(text.clone()),
        Value::Integer(number) => ConfigValue::Integer(*number),
        Value::Float(number) => ConfigValue::Float(*number),
        Value::Boolean(on) => ConfigValue::Bool(*on),
        Value::Datetime(_) => ConfigValue::Datetime,
        Value::Array(items) => ConfigValue::Array(items.iter().map(|item| core_value(item, None)).collect()),
        Value::Table(table) => ConfigValue::Table(core_table(table, written)),
    }
}

/// A `[channels.email] provider` name: ASCII letters, digits, `-` and `_`,
/// since it is also a plugin's folder. The one check its reader and writer share.
pub fn provider_name(name: &str) -> Result<&str, String> {
    let plain = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if plain { Ok(name) } else { Err(provider_name_refusal(&format!("{name:?}"))) }
}

fn provider_name_refusal(shown: &str) -> String {
    format!("[channels.email] provider must be a name such as \"sendgrid\", not {shown}")
}

/// The site's `.moss/config.toml` parsed, or `None` when it is absent or unreadable.
pub(crate) fn read_config(site_root: &std::path::Path) -> Option<ConfigFile> {
    let config = crate::moss_paths::MossPaths::new(site_root).config();
    let Ok(Some(text)) = crate::build::site_config::read_managed_toml_no_wait(&config) else { return None };
    ConfigFile::parse(&text).ok()
}

/// A folder as written in the config, as the scan's logical path; `None` when it names no folder.
pub(crate) fn logical_folder(written: &str) -> Option<String> {
    let parts: Vec<_> = std::path::Path::new(written)
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(n) => Some(n.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    (!parts.is_empty()).then(|| crate::build::scan::path_collision::logical_path(parts.join("/")))
}

/// The folders the config keeps out of the published site, as logical paths:
/// each map layer's `source` and each form's `inbox`, as written and under
/// every capitalisation the disk holds, since on a Mac those are one folder. A
/// config that cannot be read or parsed declares none.
pub fn unpublished_folders(site_root: &std::path::Path) -> Vec<(String, moss_core::source_edit::policy::LeftOut)> {
    use moss_core::source_edit::policy::LeftOut;
    let Some(parsed) = read_config(site_root) else { return Vec::new() };
    let layers = map_layers::sources_in(&parsed).into_iter().map(|path| (path, LeftOut::LayerSource));
    let inboxes = parsed.forms().into_iter().filter_map(|form| logical_folder(&form.inbox?)).map(|path| (path, LeftOut::FormInbox));
    let mut folders = Vec::new();
    for (written, why) in layers.chain(inboxes) {
        let on_disk = crate::build::scan::path_collision::folders_in_any_case(site_root, &written);
        folders.extend(on_disk.into_iter().chain([written]).map(|folder| (folder, why)));
    }
    folders
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
