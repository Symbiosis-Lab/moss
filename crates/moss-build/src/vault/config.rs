//! Writing a managed `.moss` TOML file — the one primitive every writer goes
//! through, and the writers that have an open-binary caller. `config.toml` is
//! the file the rules below are written about; `state.toml`'s writers use the
//! same primitive, from `super::deployment_state`. The `[site]` writer family
//! joined them 2026-09-08 (track C4c): `moss domain` writes `[site].domain`
//! from the terminal, so that door cannot be app-only either. `set_domain_in_config`
//! joined 2026-09-15 for the same reason — `moss domain link` needed the exact
//! write `save_domain_selection` (desktop) already makes, dns-observation reset
//! included, rather than a second hand-rolled one.
//!
//! A design decision keeps the app the owner of this file: its settings modals write it, the CLI
//! reads it, advanced users hand-edit it. The 2026-09-07 amendment moved the
//! *primitive* here — a load that substitutes an empty table only for a file
//! proven absent, a render that edits the original bytes instead of
//! re-emitting them, and a byte-identity guard so a no-op save is no write —
//! because `moss env <name> <folder>` is a terminal verb both binaries answer
//! and it has to write through the same door the app does. The compiler's one
//! pre-existing rewrite (plugin uninstall) now goes through it too, which is
//! what closed the breach the amendment names. Everything else the app's
//! settings modals write alone stays in `domain/config.rs`.

use crate::build::site_config::read_managed_toml;
use crate::config::environment::HostingEnvironment;
use std::path::Path;
use toml::{Table, Value};

/// A managed TOML file the caller is about to rewrite: the value tree to edit,
/// and the exact bytes it was parsed from.
///
/// Keeping the bytes is what lets the save be an **edit**. `config.toml` is
/// hand-written; re-emitting it from `root` alone deletes the user's comments,
/// blank lines, key order and quoting — on 2026-08-07 that silently cost a
/// real site four lines of comment.
///
/// So every caller saves through [`write_managed_toml`] (which renders with
/// `infra::toml_rewrite::apply_changes`), never with `toml::to_string_pretty`.
///
/// `root` is a [`Table`], not a `Value`: a TOML *document* is a table by
/// definition, so `toml::from_str` on one cannot yield anything else. Typing
/// it that way deleted the writers' top-level "is it a table?" guards, which
/// asked a question the parser had already answered. A *section* inside the
/// document is a different matter — `services = 5` is a document the user can
/// hand-write — and that check survives, once, in [`subtable`].
pub struct ManagedToml {
    pub original: String,
    pub root: Table,
}

/// Loads a TOML file the caller is about to rewrite, or an empty document when
/// the file is genuinely absent.
///
/// An empty table is only ever substituted for a file proven not to exist.
/// Every caller writes the result straight back, so standing in an empty table
/// for a file that merely could not be read or parsed — evicted, half-synced,
/// permissions — replaces every setting the user has with the one field being
/// saved.
pub fn load_managed_toml(path: &Path) -> Result<ManagedToml, String> {
    let Some(original) = read_managed_toml(path)? else {
        return Ok(ManagedToml {
            original: String::new(),
            root: Table::new(),
        });
    };
    let root = toml::from_str(&original).map_err(|e| {
        format!("{} is malformed and was left untouched: {}", path.display(), e)
    })?;
    Ok(ManagedToml { original, root })
}

/// Render the edited value tree back over the bytes it was read from, then
/// write it — **unless the render is byte-identical to what was read**.
///
/// `.moss/config.toml` is deliberately watched, so every byte written to it
/// triggers a rebuild. Some writers run on paths that re-save a value the
/// file already holds — a migration at build entry, a modal that saves the
/// state it just loaded — and for those an unconditional write turns "save"
/// into "rebuild", and a save at build entry into a rebuild that saves again.
///
/// The guard is byte identity of the rendered file, not equality of the one
/// field being saved, because `toml_rewrite::apply_changes` is surgical: an
/// edit that changes nothing renders the original bytes back exactly. One
/// check therefore covers every writer, including those that rewrite a whole
/// section, so "does not thrash the watcher" is a property of writing config,
/// not of one writer.
///
/// The write commits through [`crate::infra::atomic_write::write_atomic`], so
/// a reader — the watcher rebuilding on the change, or the other binary —
/// never observes a half-written config, and two writers racing cannot rename
/// each other's bytes into place.
/// A document a newer moss already stamped is refused, not patched. Every
/// writer above reaches `.moss/config.toml` through `load_managed_toml` +
/// this function, and none of them checks `schema_version` before mutating —
/// they diff-patch whatever keys the caller touched using THIS app's idea of
/// their shape. On a v6 file with a v5 app, that writes a v5-shaped
/// `[services.analytics]` (say) into a document a v6 app expects a different
/// shape from, silently, with `schema_version` left at 6 so nothing downstream
/// notices. Checking here, once, is what makes "no writer can corrupt a
/// version-ahead config" true of all of them rather than of whichever ones
/// remembered to ask. `state.toml`'s writer (`vault::deployment_state`) shares
/// this same door and guards against its own, separate
/// [`crate::config::migrations::STATE_CURRENT_VERSION`] — `supported` is
/// which of the two applies to the document `path` names. A nested
/// `schema_version` inside a section such as `[deployment_setup]` is still
/// invisible to this check either way: `version_ahead` only ever inspects the
/// top-level key.
pub fn write_managed_toml(path: &Path, original: &str, root: &Table, supported: u32) -> Result<(), String> {
    if let Some(found) = crate::config::migrations::version_ahead(root, supported) {
        return Err(format!(
            "{} is at schema_version {found}, newer than this build of moss supports (up to {}). \
             Refusing to write — update moss before changing settings on this site.",
            path.display(),
            supported,
        ));
    }
    use crate::build::site_config::{NeededBy, Unmet};
    let floor = root.get("min_moss_version").and_then(|v| v.as_str());
    if let Some(unmet) = floor.and_then(|floor| Unmet::needs(floor, NeededBy::Site)) {
        return Err(format!("Refusing to write {}. {unmet}", path.display()));
    }
    // Naming a floor is the intentional act that locks out installs from before
    // the key existed, so the save that carries it records version 7. A file
    // still in an older shape is left to the migrate-and-save step, so shape
    // and number move together.
    let declared = crate::config::migrations::declared_version(root);
    let stamp = crate::config::migrations::stamp_for_save(declared, root);
    let mut stamped;
    let root = if supported == crate::config::migrations::CURRENT_VERSION
        && declared >= crate::config::migrations::BASE_VERSION
        && stamp > declared
    {
        stamped = root.clone();
        stamped.insert("schema_version".to_string(), Value::Integer(stamp as i64));
        &stamped
    } else {
        root
    };
    let out = crate::infra::toml_rewrite::apply_changes(original, root)?;
    if out == original {
        return Ok(());
    }
    crate::infra::atomic_write::write_atomic(path, &out)
}

/// The nested table at `key`, created empty if it is missing.
///
/// Every writer of a managed TOML file reaches one or two levels into the
/// document to set a field. Written out, that is an
/// `entry().or_insert_with(Value::Table)` followed by an `as_table_mut()`, and
/// the `None` arm was handled at three different strengths across the writers
/// — an error in some, an `if let` with no `else` in others, which is a save
/// that silently did nothing.
///
/// The arm is reachable, so it is an error rather than a panic: a user may
/// hand-write `services = 5` in a config, and the honest answer to
/// saving a field under it is to say which key is in the way, not to
/// overwrite what they typed and not to report success having done nothing.
pub fn subtable<'a>(table: &'a mut Table, key: &str) -> Result<&'a mut Table, String> {
    table
        .entry(key.to_string())
        .or_insert_with(|| Value::Table(Table::new()))
        .as_table_mut()
        .ok_or_else(|| format!("`{key}` is not a table; moss left the file alone"))
}

/// The first moss that keeps a members page's body out of what it publishes.
/// An older one publishes the page whole.
pub const MEMBERS_MOSS: &str = "0.15.23";

/// The first moss that reads `[build] plain` and `guest`. An older one publishes
/// what those folders hold whole, scripts too.
pub const PLAIN_MOSS: &str = "0.15.35";

/// Name `needed` as the folder's `min_moss_version`, unless a higher floor is
/// there, so an older moss refuses to publish it. Called wherever moss learns
/// that a folder needs one: an import that writes a members page, and a publish
/// whose build restricted one or whose settings name plain folders.
pub fn require_moss(folder: &Path, needed: &'static str) -> Result<(), String> {
    use crate::config::migrations::CURRENT_VERSION;
    use crate::system::version_core;
    let path = folder.join(".moss/config.toml");
    let _held = hold_config();
    let mut config = load_managed_toml(&path)?;
    let floor = config.root.get("min_moss_version").and_then(Value::as_str).and_then(version_core);
    if floor >= version_core(needed) { return Ok(()); }
    config.root.insert("min_moss_version".into(), needed.into());
    // A file created here has the current shape. Its version stamp is what
    // makes a moss from before `min_moss_version` refuse it too.
    if config.original.trim().is_empty() {
        config.root.insert("schema_version".into(), Value::Integer(CURRENT_VERSION.into()));
    }
    std::fs::create_dir_all(folder.join(".moss")).map_err(|e| e.to_string())?;
    write_managed_toml(&path, &config.original, &config.root, CURRENT_VERSION)
}

/// Held from a writer's read of a managed file to its write, so two saves in
/// one process cannot each start from the bytes the other is replacing. One
/// lock serves every folder. Not re-entrant: an edit never starts another.
pub(crate) fn hold_config() -> std::sync::MutexGuard<'static, ()> {
    static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    WRITING.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Let `edit` change the folder's `.moss/config.toml`, then write back only
/// what it changed.
pub fn edit_config(folder: &Path, edit: impl FnOnce(&mut Table) -> Result<(), String>) -> Result<(), String> {
    let _held = hold_config();
    let path = folder.join(".moss").join("config.toml");
    let ManagedToml { original, mut root } = load_managed_toml(&path)?;
    edit(&mut root)?;
    write_managed_toml(&path, &original, &root, crate::config::migrations::CURRENT_VERSION)
}

/// Declare a field of the site's own from the words a person typed: `[fields.<key>]` with its `type` and
/// `place = "facts"`, so a value shows on the page. `label` keeps the typed words where the key would read
/// differently. Answers the key. Refused: a name moss owns, one the site already declares or a `[terms]` kind
/// lists (each compared after the same slugging), and a kind that needs more than a type (`of`).
pub fn declare_field(project_path: &str, typed: &str, kind: &str) -> Result<String, String> {
    use moss_core::fields::{field_key, name_label, FieldKind};
    let key = field_key(typed);
    if key.is_empty() {
        return Err(format!("\"{typed}\" has no letters or digits to name a setting by"));
    }
    let kind = FieldKind::from_name(kind).ok_or_else(|| format!("\"{kind}\" is not a kind; one of: {}", FieldKind::names().join(", ")))?;
    if matches!(kind, FieldKind::Choice | FieldKind::Group) {
        return Err(format!("a {} needs `of`, which only the config file can say", kind.name()));
    }
    if moss_core::schema_fields::builtin_field(&key).is_some() {
        return Err(format!("\"{key}\" is a moss field"));
    }
    edit_config(Path::new(project_path), |root| {
        let entries = |section: &str| root.get(section).and_then(Value::as_table).into_iter().flatten();
        let declared = entries("properties").chain(entries("fields")).map(|(name, _)| name.as_str());
        let listed = entries("types").chain(entries("terms")).filter_map(|(_, kind)| {
            kind.get("properties").or_else(|| kind.get("fields"))?.as_array()
        }).flatten().filter_map(Value::as_str);
        if let Some(taken) = declared.chain(listed).find(|name| field_key(name) == key) {
            return Err(format!("\"{taken}\" is already one of this site's fields"));
        }
        let mut decl = Table::new();
        decl.insert("type".into(), kind.name().into());
        decl.insert("place".into(), "facts".into());
        let label = name_label(typed.trim());
        if label != name_label(&key) {
            decl.insert("label".into(), label.into());
        }
        // An unconverted folder may still be opened with an older editor.
        let section = if root.contains_key("properties") || root.contains_key("types") { "properties" } else { "fields" };
        subtable(root, section)?.insert(key.clone(), Value::Table(decl));
        Ok(())
    })?;
    Ok(key)
}

/// Write the top-level `environment` key into `.moss/config.toml`.
pub fn save_environment(project_path: &str, env: HostingEnvironment) -> Result<(), String> {
    edit_config(Path::new(project_path), |root| {
        root.insert("environment".to_string(), Value::String(env.name().to_string()));
        Ok(())
    })
}

/// Write one `[site]` field — the shared frame behind the typed wrappers
/// [`save_site_str`] and [`save_site_bool`], which were byte-level twins of
/// each other until 2026-08-31.
fn save_site_value(project_path: &str, field: &str, value: Value) -> Result<(), String> {
    edit_config(Path::new(project_path), |root| {
        let site = subtable(root, "site")?;
        site.insert(field.to_string(), value);
        // `url` replaces the older `domain`: every write of it drops
        // `domain`, so a folder never holds two addresses that could disagree.
        if field == "url" {
            site.remove("domain");
        }
        Ok(())
    })
}

/// Write a string field into `[site]`.
pub fn save_site_str(project_path: &str, field: &str, value: &str) -> Result<(), String> {
    save_site_value(project_path, field, Value::String(value.to_string()))
}

/// Write a boolean field into `[site]`.
pub fn save_site_bool(project_path: &str, field: &str, value: bool) -> Result<(), String> {
    save_site_value(project_path, field, Value::Boolean(value))
}

/// Keep `old` working by sending it to `new`: the `[redirects]` line a refused
/// publish proposes (`deploy::proposed_redirects`). A line already there for
/// `old` is replaced.
pub fn add_redirect(folder: &Path, old: &str, new: &str) -> Result<(), String> {
    edit_config(folder, |root| {
        subtable(root, "redirects")?.insert(old.to_string(), Value::String(new.to_string()));
        Ok(())
    })
}

/// Write `[channels.email] provider`, or remove it for `None`; the channel's
/// other keys stay.
pub fn save_newsletter_provider(project_path: &str, provider: Option<&str>) -> Result<(), String> {
    if let Some(name) = provider {
        crate::config::provider_name(name)?;
    }
    edit_config(Path::new(project_path), |root| {
        let email = subtable(subtable(root, "channels")?, "email")?;
        match provider {
            Some(provider) => email.insert("provider".to_string(), Value::String(provider.to_string())),
            None => email.remove("provider"),
        };
        Ok(())
    })
}

/// Name `provider` as the site's analytics service, with the site's id there:
/// `[services.analytics] provider` and `site_id`.
pub fn save_analytics_service(project_path: &str, provider: &str, site_id: &str) -> Result<(), String> {
    crate::config::provider_name(provider)?;
    edit_config(Path::new(project_path), |root| {
        let analytics = subtable(subtable(root, "services")?, "analytics")?;
        analytics.insert("provider".to_string(), Value::String(provider.to_string()));
        analytics.insert("site_id".to_string(), Value::String(site_id.to_string()));
        Ok(())
    })
}

/// Set the site's address to a custom domain: `[site].url = "https://<domain>/"`
/// in config.toml (dropping an older `[site].domain`), the one place the build
/// reads it from. When the domain actually changed, resets the
/// observation: what was verified was verified about the OLD domain. The
/// deployer's `dns_target` survives the reset — it describes where to point
/// a domain (the deploy target's endpoints), not which domain points there,
/// and the deploy-first flow sets the domain AFTER the deploy that supplied
/// it. This is the single code path used by `save_domain_selection`,
/// `complete_domain_purchase` (both desktop) and `moss domain link` (CLI) —
/// moved here from the app's `domain/config.rs` (2026-09-15) so the terminal
/// verb doesn't have to reimplement the observation reset inline.
pub fn set_domain_in_config(folder_path: &str, domain: &str) -> Result<(), String> {
    let domain_changed = crate::build::site_config::get_domain_config(folder_path)?
        .domain
        .as_deref()
        != Some(domain);
    save_site_str(folder_path, "url", &format!("https://{domain}/"))?;
    if domain_changed {
        crate::vault::deployment_state::update_domain_observation(folder_path, |o| {
            o.dns_target.map(|target| crate::config::deployment::DomainObservation {
                dns_target: Some(target),
                ..Default::default()
            })
        })?;
    }
    Ok(())
}

/// A plugin's own table, `[services.<plugin>]`, as JSON: what its settings
/// tab draws. An absent table is an empty object.
pub fn plugin_settings(project_path: &str, plugin: &str) -> Result<serde_json::Value, String> {
    moss_core::page::block_names::validate_plugin_id(plugin)?;
    let config = crate::build::site_config::read_project_config(project_path)?;
    let table = config.section(&["services", plugin]).cloned().unwrap_or(Value::Table(Table::new()));
    serde_json::to_value(table).map_err(|e| e.to_string())
}

/// One change to a plugin's table: the key path below `[services.<plugin>]`,
/// and its new value, or `None` to remove the key.
pub type SettingChange = (Vec<String>, Option<serde_json::Value>);

/// Apply `changes` to the plugin's own `[services.<plugin>]` table, each
/// checked first against what `site` declares, at every depth of its value:
/// the one way into the table, so no caller can skip the check.
pub fn save_plugin_settings(
    project_path: &str,
    plugin: &str,
    site: &crate::plugins::contributions::site_settings::SiteSettingsContribution,
    changes: &[SettingChange],
) -> Result<(), String> {
    for (path, value) in changes {
        site.check_change(path, value.as_ref())?;
    }
    edit_plugin_settings(project_path, plugin, |table| Ok(with_followers(site, changes, table)))
}

/// Put a service's copy of the plugin's `live` keys back into its table, after
/// the person chose it. The manifest declares the keys; one it also draws must
/// have the shape it draws, and any other must be a plain value.
pub(crate) fn adopt_live_settings(
    project_path: &str,
    plugin: &str,
    site: &crate::plugins::contributions::site_settings::SiteSettingsContribution,
    keys: &[String],
    theirs: &serde_json::Value,
) -> Result<(), String> {
    let mut changes: Vec<SettingChange> = Vec::new();
    for key in keys {
        let (path, value) = (vec![key.clone()], theirs.get(key).cloned());
        if site.check_change(&path, None).is_ok() {
            site.check_change(&path, value.as_ref())?;
        } else if value.as_ref().is_some_and(|v| v.is_object() || v.is_array() || v.is_null()) {
            return Err(format!("`{key}` is not a plain value"));
        }
        changes.push((path, value));
    }
    edit_plugin_settings(project_path, plugin, |_| Ok(changes))
}

/// `changes`, and what a removed entry takes with it: its name and its place in the order.
fn with_followers(
    site: &crate::plugins::contributions::site_settings::SiteSettingsContribution,
    changes: &[SettingChange],
    table: &serde_json::Value,
) -> Vec<SettingChange> {
    let mut all = changes.to_vec();
    let gone: Vec<_> = changes.iter().filter(|(_, value)| value.is_none()).filter_map(|(path, _)| Some((path, site.followed_map(path)?))).collect();
    for (path, map) in gone {
        let (Some((id, map_path)), Some(beside)) = (path.split_last(), path.len().checked_sub(2)) else { continue };
        let sibling = |key: &str| [&map_path[..beside], &[key.to_string()]].concat();
        if let Some(names) = &map.names_in {
            all.push(([sibling(names), vec![id.clone()]].concat(), None));
        }
        if let Some(order) = &map.order_in {
            let at = sibling(order);
            if let Some((_, sent)) = all.iter_mut().rfind(|(path, _)| *path == at) {
                if let Some(serde_json::Value::Array(ids)) = sent {
                    ids.retain(|v| v.as_str() != Some(id));
                }
            } else if let Some(serde_json::Value::Array(ids)) = value_at(table, &at) {
                let kept = ids.iter().filter(|v| v.as_str() != Some(id)).cloned().collect();
                all.push((at, Some(serde_json::Value::Array(kept))));
            }
        }
    }
    all
}

/// The value at `path`. A map's id may hold `/` or `~`, which a JSON pointer reads as its own.
fn value_at<'a>(table: &'a serde_json::Value, path: &[String]) -> Option<&'a serde_json::Value> {
    path.iter().try_fold(table, |value, key| value.get(key))
}

/// Add an entry to the map at `map_path` under an id made from `name`, and
/// answer the id. The name is kept where the map declares it, and the id
/// joins an order the file already holds, all in one save.
pub fn add_plugin_entry(
    project_path: &str,
    plugin: &str,
    site: &crate::plugins::contributions::site_settings::SiteSettingsContribution,
    map_path: &[String],
    name: &str,
    entry: serde_json::Value,
) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("a new entry needs a name".into());
    }
    let map = site.map_at(map_path)?;
    let (key, parent) = map_path.split_last().ok_or("a map has a key")?;
    let at = |key: &str| [parent, &[key.to_string()]].concat();
    let mut id = String::new();
    edit_plugin_settings(project_path, plugin, |table| {
        let stored = |path: &[String]| value_at(table, path);
        let names = map.names_in.as_ref().map(|names| at(names));
        let held = |path: &[String], id: &str| stored(path).is_some_and(|entries| entries.get(id).is_some());

        let pattern = map.key_pattern.as_deref().unwrap_or(crate::plugins::contributions::settings::DEFAULT_KEY_PATTERN);
        let pattern = regex::Regex::new(pattern).map_err(|e| e.to_string())?;
        let made = crate::plugins::contributions::entry_id::entry_id(name, key, &pattern, |id| {
            held(map_path, id) || names.as_deref().is_some_and(|names| held(names, id))
        })
        .ok_or_else(|| format!("no id can be made from `{name}`"))?;

        let mut entry = entry;
        if let (Some(from), Some(members)) = (&map.key_from, entry.as_object_mut()) {
            members.insert(from.clone(), name.into());
        }
        let mut changes: Vec<SettingChange> = vec![([map_path, &[made.clone()]].concat(), Some(entry))];
        if let Some(names) = names {
            changes.push(([names, vec![made.clone()]].concat(), Some(name.into())));
        }
        if let Some(order) = map.order_in.as_ref().map(|order| at(order)) {
            if let Some(serde_json::Value::Array(ids)) = stored(&order) {
                let mut ids = ids.clone();
                ids.push(made.clone().into());
                changes.push((order, Some(ids.into())));
            }
        }
        for (path, value) in &changes {
            site.check_change(path, value.as_ref())?;
        }
        id = made;
        Ok(changes)
    })?;
    Ok(id)
}

/// Write the changes `edit` makes of the plugin's table in one read and one
/// write, so a change made of several keys (a kind replacing another's keys)
/// never reaches the file half done. The file is read again on every call and
/// only the changed lines are rewritten, so another writer's edit between two
/// saves is kept, and so are comments and key order. No path can leave the
/// plugin's table: it is relative to it, and a step that is not a table is
/// refused rather than replaced.
fn edit_plugin_settings(
    project_path: &str,
    plugin: &str,
    edit: impl FnOnce(&serde_json::Value) -> Result<Vec<SettingChange>, String>,
) -> Result<(), String> {
    moss_core::page::block_names::validate_plugin_id(plugin)?;
    edit_config(Path::new(project_path), |root| {
        let table = match root.get("services").and_then(|s| s.get(plugin)) {
            Some(table) => serde_json::to_value(table).map_err(|e| e.to_string())?,
            None => serde_json::Value::Null,
        };
        for (path, value) in edit(&table)? {
            let value = value
                .map(|v| Value::try_from(v).map_err(|e| format!("{plugin}.{}: {e}", path.join("."))))
                .transpose()?;
            apply_plugin_change(root, plugin, &path, value)?;
        }
        Ok(())
    })
}

fn apply_plugin_change(root: &mut Table, plugin: &str, path: &[String], value: Option<Value>) -> Result<(), String> {
    let Some((last, parents)) = path.split_last() else {
        return Err(format!("a setting of plugin `{plugin}` needs a key"));
    };
    if path.iter().any(String::is_empty) {
        return Err(format!("a setting of plugin `{plugin}` has an empty key in {path:?}"));
    }
    let Some(value) = value else {
        // A removal walks what is there and creates nothing.
        let mut table = match root.get_mut("services").and_then(Value::as_table_mut).and_then(|s| s.get_mut(plugin)).and_then(Value::as_table_mut) {
            Some(table) => table,
            None => return Ok(()),
        };
        for step in parents {
            table = match table.get_mut(step).and_then(Value::as_table_mut) {
                Some(next) => next,
                None => return Ok(()),
            };
        }
        table.remove(last);
        return Ok(());
    };
    let mut table = subtable(subtable(root, "services")?, plugin)?;
    for step in parents {
        table = subtable(table, step)?;
    }
    table.insert(last.clone(), value);
    Ok(())
}

#[cfg(test)]
#[path = "config_plugin_settings_tests.rs"]
mod plugin_settings_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::site_config::{get_environment_field, get_site_lang};
    use std::fs;

    fn site_with(config: &str) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join(".moss")).unwrap();
        fs::write(tmp.path().join(".moss/config.toml"), config).unwrap();
        tmp
    }

    #[test]
    fn declare_field_writes_a_placed_table_and_keeps_the_rest_of_the_file() {
        let tmp = site_with("# my notes\n[site]\nlang = \"en\"\n");
        let path = tmp.path().to_str().unwrap();
        assert_eq!(declare_field(path, "Catalogue Number", "text").unwrap(), "catalogue_number");
        assert_eq!(declare_field(path, "venue", "page").unwrap(), "venue");
        let text = fs::read_to_string(tmp.path().join(".moss/config.toml")).unwrap();
        assert!(text.starts_with("# my notes\n[site]\nlang = \"en\"\n"), "{text}");
        let (decls, problems) = crate::build::site_config::read_project_config(path).unwrap().field_decls();
        assert!(problems.is_empty(), "{problems:?}");
        let catalogue = decls.iter().find(|d| d.name == "catalogue_number").unwrap();
        assert_eq!(catalogue.label_for("en"), "Catalogue Number");
        assert_eq!(catalogue.place, Some(moss_core::fields::Place::Facts));
        let venue = decls.iter().find(|d| d.name == "venue").unwrap();
        assert_eq!(venue.kind, moss_core::fields::FieldKind::Page);
        assert!(text.contains("[fields.venue]"), "{text}");
        assert!(!text.contains("label = \"Venue\""), "no label where the key reads the same: {text}");
    }

    #[test]
    fn declare_field_respects_properties_and_named_roles() {
        let tmp = site_with("[properties.Venue]\ntype='text'\n[types.people]\nproperties=['conductor']\n");
        let path = tmp.path().to_str().unwrap();
        for name in ["venue", "Conductor"] {
            assert!(declare_field(path, name, "text").unwrap_err().contains("already"));
        }
        declare_field(path, "Instrument", "text").unwrap();
        let text = fs::read_to_string(tmp.path().join(".moss/config.toml")).unwrap();
        assert!(text.contains("[properties.instrument]"), "{text}");
    }

    #[test]
    fn declare_field_refuses_a_name_moss_or_the_site_already_has() {
        let config = "[fields.Venue]\ntype = \"text\"\n[terms.people]\nfields = [\"conductor\"]\n";
        let tmp = site_with(config);
        let path = tmp.path().to_str().unwrap();
        for (typed, kind, why) in [
            ("Title", "text", "is a moss field"),
            ("venue", "text", "\"Venue\" is already"),
            ("Conductor", "text", "\"conductor\" is already"),
            ("?!", "text", "no letters or digits"),
            ("rating", "choice", "needs `of`"),
            ("rating", "colour", "is not a kind"),
        ] {
            let refused = declare_field(path, typed, kind).unwrap_err();
            assert!(refused.contains(why), "{typed} as {kind}: {refused}");
        }
        assert_eq!(fs::read_to_string(tmp.path().join(".moss/config.toml")).unwrap(), config);
    }

    #[test]
    fn writing_url_drops_the_older_domain() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().to_str().unwrap();
        save_site_str(path, "domain", "old.example").unwrap();
        set_domain_in_config(path, "example.org").unwrap();
        let config = crate::build::site_config::read_project_config(path).unwrap();
        assert_eq!(config.site_str("url"), Some("https://example.org/"));
        assert_eq!(config.site_str("domain"), None);
    }

    #[test]
    fn save_environment_round_trips() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().to_str().unwrap();
        save_environment(path, HostingEnvironment::Staging).unwrap();
        assert_eq!(get_environment_field(path).unwrap(), Some("staging".to_string()));
    }

    #[test]
    fn save_environment_preserves_pre_existing_keys_and_bytes() {
        let tmp = tempfile::tempdir().unwrap();
        let moss = tmp.path().join(".moss");
        fs::create_dir_all(&moss).unwrap();
        fs::write(moss.join("config.toml"), "# kept\n[site]\nlang = \"en\"\n").unwrap();
        let path = tmp.path().to_str().unwrap();
        save_environment(path, HostingEnvironment::Staging).unwrap();
        assert_eq!(get_environment_field(path).unwrap(), Some("staging".to_string()));
        assert_eq!(get_site_lang(path).unwrap(), Some("en".to_string()));
        let bytes = fs::read_to_string(moss.join("config.toml")).unwrap();
        assert!(bytes.contains("# kept"), "the hand-written comment must survive: {bytes}");
    }

    #[test]
    fn add_redirect_keeps_the_file_and_replaces_a_line_for_the_same_address() {
        let tmp = tempfile::tempdir().unwrap();
        let moss = tmp.path().join(".moss");
        fs::create_dir_all(&moss).unwrap();
        fs::write(moss.join("config.toml"), "# kept\n[redirects]\n# old talks\n\"/a/\" = \"/b/\"\n").unwrap();
        add_redirect(tmp.path(), "/x.html", "/y.html").unwrap();
        add_redirect(tmp.path(), "/a/", "/c/").unwrap();
        let bytes = fs::read_to_string(moss.join("config.toml")).unwrap();
        assert!(bytes.contains("# kept") && bytes.contains("# old talks"), "{bytes}");
        let redirects = toml::from_str::<Table>(&bytes).unwrap()["redirects"].as_table().unwrap().clone();
        assert_eq!(redirects.len(), 2, "{bytes}");
        assert_eq!(redirects["/a/"].as_str(), Some("/c/"));
        assert_eq!(redirects["/x.html"].as_str(), Some("/y.html"));
    }

    #[test]
    fn a_no_op_save_writes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().to_str().unwrap();
        save_environment(path, HostingEnvironment::Local).unwrap();
        let config = tmp.path().join(".moss/config.toml");
        let before = fs::metadata(&config).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        save_environment(path, HostingEnvironment::Local).unwrap();
        assert_eq!(fs::metadata(&config).unwrap().modified().unwrap(), before, "a re-save of the same value must not touch the file");
        let strays: Vec<_> = fs::read_dir(tmp.path().join(".moss"))
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".tmp"))
            .collect();
        assert!(strays.is_empty(), "no temp file may linger: {strays:?}");
    }

    /// A config a newer moss already stamped must come back from a write
    /// attempt refused and byte-for-byte untouched — not patched with this
    /// app's idea of a v5-shaped key inside a document it doesn't otherwise
    /// understand. Ablated by commenting out the `version_ahead` guard in
    /// `write_managed_toml`: this goes red (the write succeeds and
    /// `save_site_str` mutates the file) without it.
    #[test]
    fn write_managed_toml_refuses_a_version_ahead_config() {
        let tmp = tempfile::tempdir().unwrap();
        let moss = tmp.path().join(".moss");
        fs::create_dir_all(&moss).unwrap();
        let original = format!(
            "schema_version = {}\n\n[site]\ntitle = \"from the future\"\n",
            crate::config::migrations::CURRENT_VERSION + 1
        );
        fs::write(moss.join("config.toml"), &original).unwrap();
        let path = tmp.path().to_str().unwrap();

        let err = save_site_str(path, "lang", "en").expect_err(
            "a write into a version-ahead config must be refused, not silently patched",
        );
        assert!(
            err.contains("schema_version") && err.contains("newer"),
            "error should name the condition: {err}"
        );

        let after = fs::read_to_string(moss.join("config.toml")).unwrap();
        assert_eq!(after, original, "the file must be untouched byte-for-byte");
    }

    #[test]
    fn write_managed_toml_refuses_a_site_that_needs_a_newer_moss() {
        let tmp = tempfile::tempdir().unwrap();
        let moss = tmp.path().join(".moss");
        fs::create_dir_all(&moss).unwrap();
        let original = "min_moss_version = \"99.0.0\"\n\n[site]\ntitle = \"from the future\"\n";
        fs::write(moss.join("config.toml"), original).unwrap();

        let err = save_site_str(tmp.path().to_str().unwrap(), "lang", "en").unwrap_err();
        assert!(err.contains("needs moss 99.0.0"), "got: {err}");
        assert_eq!(fs::read_to_string(moss.join("config.toml")).unwrap(), original);
    }

    fn saved_config(original: &str) -> String {
        let tmp = tempfile::tempdir().unwrap();
        let moss = tmp.path().join(".moss");
        fs::create_dir_all(&moss).unwrap();
        fs::write(moss.join("config.toml"), original).unwrap();
        save_site_str(tmp.path().to_str().unwrap(), "lang", "en").unwrap();
        fs::read_to_string(moss.join("config.toml")).unwrap()
    }

    /// Naming a floor is the act that locks out installs from before the key;
    /// the save that carries it records version 7. Ablated by deleting the
    /// raise in `write_managed_toml`.
    #[test]
    fn a_save_of_a_config_that_names_a_floor_records_version_seven() {
        let after = saved_config("schema_version = 6\nmin_moss_version = \"0.1.0\"\n");
        assert!(after.contains("schema_version = 7"), "got: {after}");
    }

    #[test]
    fn a_save_of_a_config_with_no_floor_leaves_the_version_alone() {
        let after = saved_config("schema_version = 6\n");
        assert!(after.contains("schema_version = 6"), "got: {after}");
        let sevens = saved_config("schema_version = 7\n");
        assert!(sevens.contains("schema_version = 7"), "a stamped site is not lowered: {sevens}");
    }

    #[test]
    fn a_provider_line_is_written_only_as_a_name_the_build_reads() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().to_str().unwrap();
        assert!(save_newsletter_provider(path, Some("Send Grid")).is_err());
        assert!(save_newsletter_provider(path, Some("")).is_err());
        save_newsletter_provider(path, Some("sendgrid")).unwrap();
        let config = crate::build::site_config::read_project_config(path).unwrap();
        assert_eq!(config.newsletter_service(), Some(Ok("sendgrid".to_string())));
    }
}
