//! Opt-in rewrite of site declarations. The existing reader still accepts old folders.
use moss_core::fields::FieldKind;
use toml_edit::{value, Document, Item, Key, Table};

pub(super) fn kinds(table: &mut toml::Table) -> impl Iterator<Item = &mut toml::Value> {
    table.iter_mut().filter(|(name, _)| matches!(name.as_str(), "terms" | "types"))
        .filter_map(|(_, section)| section.as_table_mut())
        .flat_map(|kinds| kinds.iter_mut().map(|(_, kind)| kind))
}

/// Renaming an item via a value tree would lose its comments and the order of its keys.
fn rename(table: &mut Table, from: &str, to: &str) -> Result<(), String> {
    if !table.contains_key(from) {
        return Ok(());
    }
    if table.contains_key(to) {
        return Err(format!("both {from} and {to} are present"));
    }
    let tail: Vec<_> = table.iter().skip_while(|(name, _)| *name != from).skip(1).map(|(name, _)| name.to_string()).collect();
    let (old, item) = table.remove_entry(from).unwrap();
    let mut key = Key::new(to);
    *key.decor_mut() = old.decor().clone();
    table.insert_formatted(&key, item);
    for name in tail {
        let (key, item) = table.remove_entry(&name).unwrap();
        table.insert_formatted(&key, item);
    }
    Ok(())
}

fn roles(types: &mut Table) -> Result<Vec<(String, String)>, String> {
    let mut roles = Vec::new();
    for (key, item) in types.iter_mut() {
        let name = key.get();
        if item.is_bool() {
            continue;
        }
        if FieldKind::from_name(name).is_some() {
            return Err(format!("[terms.{name}] conflicts with a built-in type"));
        }
        let kind = item.as_table_mut().ok_or_else(|| format!("[terms.{name}] needs a table"))?;
        if !kind.contains_key("fields") {
            continue;
        }
        rename(kind, "fields", "properties")?;
        let names = kind["properties"].as_array().ok_or_else(|| format!("[terms.{name}] fields needs an array"))?;
        for field in names {
            let field = field.as_str().ok_or_else(|| format!("[terms.{name}] fields must be names"))?;
            if let Some((_, other)) = roles.iter().find(|(role, _)| role == field) {
                return Err(format!("{field} is listed twice ({other}, {name})"));
            }
            roles.push((field.to_string(), name.to_string()));
        }
    }
    Ok(roles)
}

pub(super) fn plan(text: &str) -> Result<Option<String>, String> {
    let mut document = text.parse::<Document>().map_err(|e| e.to_string())?;
    let root = document.as_table_mut();
    if !root.contains_key("fields") && !root.contains_key("terms") {
        return Ok(None);
    }
    if root.contains_key("properties") || root.contains_key("types") {
        return Err("the site mixes old and new declarations".into());
    }
    if root.get("fields").is_some_and(|fields| !fields.is_table()) {
        return Err("[fields] needs a table".into());
    }
    rename(root, "fields", "properties")?;
    rename(root, "terms", "types")?;
    if let Some(types) = root.get_mut("types") {
        for (name, kind) in roles(types.as_table_mut().ok_or("[terms] needs a table")?)? {
            let property = root.get("properties").and_then(|p| p.get(&name));
            if property.is_some_and(|p| !p.is_table() || p.get("type").is_some()) {
                return Err(format!("[fields.{name}] has a type and is also listed in [terms.{kind}]"));
            }
        }
    }
    let floor = semver::Version::new(0, 15, 35);
    if let Some(item) = root.get_mut("min_moss_version") {
        let old = item.as_value_mut().ok_or("invalid min_moss_version")?;
        let version = semver::Version::parse(old.as_str().ok_or("invalid min_moss_version")?).map_err(|e| e.to_string())?;
        if version < floor {
            let decor = old.decor().clone();
            *old = toml_edit::Value::from(floor.to_string());
            *old.decor_mut() = decor;
        }
    } else {
        root.insert("min_moss_version", value(floor.to_string()));
    }
    let after = document.to_string();
    toml::from_str::<toml::Table>(&after).map_err(|e| e.to_string())?;
    Ok(Some(after))
}
