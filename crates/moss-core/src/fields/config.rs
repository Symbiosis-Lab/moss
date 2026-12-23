//! The `[fields.<name>]` tables of `.moss/config.toml` as declarations: the one
//! reader, shared by the build and every other host.


use super::{parse_place, place_names, CardSlot, Choice, FieldDecl, FieldKind, FieldLabels, Place, GROUP_BUILTIN_PARTS};
use crate::page::site_config::{ConfigTable, ConfigValue};

type Table = ConfigTable;

/// The keys a `[fields.<name>]` table may set.
pub const FIELD_KEYS: &[&str] = &["type", "of", "place", "label", "text", "in", "card", "until", "pictures"];

/// The declarations of the `[fields]` table, and one problem string for each table or key that cannot be used.
/// A declaration with a bad `place` or an unknown key is kept; one with a bad type or a built-in name is dropped.
/// Declarations come in the order the file writes them, which is the order a card draws them in.
/// `labels` are the `label`s [`crate::page::site_config::CoreConfig::field_labels`] read, and `name_lists` the
/// names a `[terms]` kind reads, which take no type.
pub fn read(fields: &Table, labels: &FieldLabels, name_lists: &[String]) -> (Vec<FieldDecl>, Vec<String>) {
    let mut decls = Vec::new();
    let mut problems = Vec::new();
    let label_of = |name: &str| labels.get(name).cloned().unwrap_or_default();
    for (name, value) in fields {
        let Some(sub) = value.table() else {
            problems.push(format!("[fields.{name}] must be a table; ignoring it"));
            continue;
        };
        if crate::schema_fields::builtin_field(name).is_some() {
            if !crate::schema_fields::PLACEABLE_BUILTINS.contains(&name.as_str()) {
                problems.push(format!(
                    "[fields.{name}] is a moss field and cannot be redeclared; of moss's fields only {} can take a place",
                    crate::schema_fields::PLACEABLE_BUILTINS.join(", ")
                ));
                continue;
            }
            for (key, value) in sub {
                if !matches!(key.as_str(), "place" | "label") && !(name == "tagline" && key == "type" && value.text().map(String::as_str) == Some("text")) {
                    problems.push(format!("[fields.{name}] has \"{key}\"; built-in fields take only place and label"));
                }
            }
            let place = declared_place(sub, name, FieldKind::Text, &mut problems);
            decls.push(FieldDecl { name: name.clone(), place, label: label_of(name), ..Default::default() });
            continue;
        }
        let Some(type_name) = sub.get("type").and_then(ConfigValue::text) else {
            // A name list's label is its role on the kind that reads it; the kind is its type.
            if name_lists.contains(name) {
                continue;
            }
            problems.push(format!("[fields.{name}] has no type; one of: {}", FieldKind::names().join(", ")));
            continue;
        };
        let Some(kind) = FieldKind::from_name(type_name) else {
            problems.push(format!("[fields.{name}] has an unknown type \"{type_name}\"; one of: {}", FieldKind::names().join(", ")));
            continue;
        };
        for key in sub.keys() {
            if !FIELD_KEYS.contains(&key.as_str()) {
                problems.push(format!("[fields.{name}] has an unknown key \"{key}\""));
            }
        }
        let of = if kind == FieldKind::Group { string_list(sub, "of", &format!("fields.{name}"), &mut problems) } else { Vec::new() };
        let choices = match (kind, sub.get("of")) {
            (FieldKind::Choice, None) => {
                problems.push(format!("[fields.{name}] is a choice and needs `of`, a list or a table of labels"));
                continue;
            }
            (FieldKind::Choice, Some(of)) => match choices_of(name, of, &mut problems) {
                Some(choices) => choices,
                None => continue,
            },
            (FieldKind::Group, _) => Vec::new(),
            (_, Some(_)) => {
                problems.push(format!("[fields.{name}] has `of`, which only a choice, a group or a name list takes; ignoring it"));
                Vec::new()
            }
            (_, None) => Vec::new(),
        };
        let place = declared_place(sub, name, kind, &mut problems);
        let label = label_of(name);
        let pictures = declared_pictures(sub, name, place, &mut problems);
        let text = if kind == FieldKind::Url {
            declared_labels(sub, "text", name, &mut problems)
        } else {
            if sub.contains_key("text") {
                problems.push(format!("[fields.{name}] has `text`, which only a url field takes; ignoring it"));
            }
            Vec::new()
        };
        let scope = string_list(sub, "in", &format!("fields.{name}"), &mut problems);
        let card = declared_card(sub, name, kind, !text.is_empty(), &mut problems);
        let until = declared_until(sub, name, kind == FieldKind::Url && card == Some(CardSlot::Meta) && !text.is_empty(), &mut problems);
        decls.push(FieldDecl { name: name.clone(), kind, choices, place, label, text, scope, of, card, until, pictures });
    }
    let dates: Vec<String> = decls.iter().filter(|d| d.kind == FieldKind::Date).map(|d| d.name.clone()).collect();
    for d in &mut decls {
        if let Some(until) = d.until.take_if(|u| !dates.contains(u)) {
            problems.push(format!("[fields.{}] `until` names \"{until}\", which is not a declared date field; ignoring it", d.name));
        }
    }
    let declared: Vec<String> = decls.iter().filter(|d| d.kind != FieldKind::Group).map(|d| d.name.clone()).collect();
    let groups: Vec<String> = decls.iter().filter(|d| d.kind == FieldKind::Group).map(|d| d.name.clone()).collect();
    decls.retain(|group| {
        if group.kind != FieldKind::Group {
            return true;
        }
        if group.place.is_none() {
            problems.push(format!("[fields.{}] is a group with no `place`, so it draws nowhere; skipping it", group.name));
            return false;
        }
        if group.of.is_empty() {
            problems.push(format!("[fields.{}] is a group with no `of`; name the fields it draws, in order; skipping it", group.name));
            return false;
        }
        for (at, part) in group.of.iter().enumerate() {
            if group.of[..at].contains(part) {
                problems.push(format!("[fields.{}] `of` names \"{part}\" twice; skipping the group", group.name));
                return false;
            }
        }
        for part in &group.of {
            let reason = if *part == group.name {
                "names itself"
            } else if groups.contains(part) {
                "names another group, and a group cannot draw a group"
            } else if !declared.contains(part) && !GROUP_BUILTIN_PARTS.contains(&part.as_str()) {
                "is neither a declared field, title nor date"
            } else {
                continue;
            };
            problems.push(format!("[fields.{}] `of` names \"{part}\", which {reason}; skipping the group", group.name));
            return false;
        }
        true
    });
    (decls, problems)
}

/// The values `of` publishes for a choice or a name list, in the order the file writes them: a list, each value its own
/// label, or a table of `value = label`, the label text or a table per language. `None` when `of` is neither.
pub(crate) fn choices_of(name: &str, of: &ConfigValue, problems: &mut Vec<String>) -> Option<Vec<Choice>> {
    let choices = match of {
        ConfigValue::Array(items) => items
            .iter()
            .filter_map(|item| match item.text() {
                Some(v) => Some(Choice { value: v.clone(), labels: vec![("en".to_string(), v.clone())] }),
                None => {
                    problems.push(format!("[fields.{name}] `of` must hold strings; skipping {item}"));
                    None
                }
            })
            .collect(),
        ConfigValue::Table(values) => values
            .into_iter()
            .filter_map(|(v, label)| match label.labels() {
                Some(labels) => Some(Choice { value: v.clone(), labels }),
                None => {
                    problems.push(format!("[fields.{name}] label for \"{v}\" must be a string or a table of language labels; skipping it"));
                    None
                }
            })
            .collect(),
        _ => {
            problems.push(format!("[fields.{name}] `of` must be a list or a table of labels"));
            return None;
        }
    };
    Some(choices)
}

/// `key` of `sub` as a list of strings; `table` names `sub` in a problem
/// (`fields.kind`). A non-list value is one problem and yields nothing; a
/// non-string item is one problem and is skipped.
fn string_list(sub: &Table, key: &str, table: &str, problems: &mut Vec<String>) -> Vec<String> {
    match sub.get(key) {
        None => Vec::new(),
        Some(ConfigValue::Array(items)) => items
            .iter()
            .filter_map(|item| match item.text() {
                Some(s) => Some(s.clone()),
                None => {
                    problems.push(format!("[{table}] `{key}` must hold strings; skipping {item}"));
                    None
                }
            })
            .collect(),
        Some(_) => {
            problems.push(format!("[{table}] `{key}` must be a list of strings; ignoring it"));
            Vec::new()
        }
    }
}

/// A declaration's `place`, when it names one. `none` and an absent key both mean no place.
fn declared_place(sub: &Table, name: &str, kind: FieldKind, problems: &mut Vec<String>) -> Option<Place> {
    match sub.get("place").and_then(ConfigValue::text).map(String::as_str) {
        Some("end") if !matches!(kind, FieldKind::Page | FieldKind::Pages) => {
            problems.push(format!("[fields.{name}] has place \"end\", which draws linked pages and so needs type \"page\" or \"pages\"; it draws nowhere"));
            None
        }
        None | Some("none") => None,
        Some(v) => match parse_place(v) {
            Some(place) => Some(place),
            None => {
                problems.push(format!("[fields.{name}] has an unknown place \"{v}\"; one of: {}, none", place_names().join(", ")));
                None
            }
        },
    }
}

/// A declaration's `pictures`: how many of each linked page's pictures an `end` card draws, 1 to 12. Absent means the cover alone (0).
fn declared_pictures(sub: &Table, name: &str, place: Option<Place>, problems: &mut Vec<String>) -> usize {
    let Some(v) = sub.get("pictures") else { return 0 };
    if place != Some(Place::End) {
        problems.push(format!("[fields.{name}] has `pictures`, which only a field placed at \"end\" takes; ignoring it"));
        return 0;
    }
    match v.integer() {
        Some(1) => 1,
        Some(n) => match crate::resolve::embed_renderer::folder_list::picture_count(&n.to_string()) {
            Ok(n) => n,
            Err(why) => {
                problems.push(format!("[fields.{name}] pictures: {why}; ignoring it"));
                0
            }
        },
        None => {
            problems.push(format!("[fields.{name}] `pictures` must be a whole number from 1 to 12; ignoring it"));
            0
        }
    }
}

/// A declaration's `card`: where listing cards draw its value. Absent means nowhere.
fn declared_card(sub: &Table, name: &str, kind: FieldKind, has_text: bool, problems: &mut Vec<String>) -> Option<CardSlot> {
    let slot = match sub.get("card")? {
        ConfigValue::Bool(true) => CardSlot::Meta,
        ConfigValue::Bool(false) => return None,
        ConfigValue::Text(s) if s == "kicker" => CardSlot::Kicker,
        _ => {
            problems.push(format!("[fields.{name}] `card` must be true, false or \"kicker\"; ignoring it"));
            return None;
        }
    };
    if kind == FieldKind::Group {
        problems.push(format!("[fields.{name}] is a group, which holds no value for a card to draw; ignoring `card`"));
        return None;
    }
    if slot == CardSlot::Kicker && kind == FieldKind::Url && has_text {
        problems.push(format!("[fields.{name}] is a url field with `text`, which is a card action link, not a kicker; ignoring `card`"));
        return None;
    }
    Some(slot)
}

/// A declaration's `until`: the date field whose day, once past, hides a card action. Only a url field with
/// `card = true` and `text` is drawn as one.
fn declared_until(sub: &Table, name: &str, is_action: bool, problems: &mut Vec<String>) -> Option<String> {
    match sub.get("until") {
        None => None,
        Some(_) if !is_action => {
            problems.push(format!("[fields.{name}] has `until`, which only a url field with `card = true` and `text` takes; ignoring it"));
            None
        }
        Some(ConfigValue::Text(s)) => Some(s.clone()),
        Some(_) => {
            problems.push(format!("[fields.{name}] `until` must name a date field; ignoring it"));
            None
        }
    }
}

/// A declaration's `label` or `text` key, as `(language tag, string)` pairs; empty when absent or malformed.
fn declared_labels(sub: &Table, key: &str, name: &str, problems: &mut Vec<String>) -> Vec<(String, String)> {
    match sub.get(key) {
        None => Vec::new(),
        Some(v) => v.labels().unwrap_or_else(|| {
            problems.push(format!("[fields.{name}] `{key}` must be a string or a table of language labels; ignoring it"));
            Vec::new()
        }),
    }
}
