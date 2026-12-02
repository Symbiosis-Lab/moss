use super::{add_plugin_entry, edit_plugin_settings, plugin_settings, save_plugin_settings, SettingChange};
use serde_json::json;
use std::fs;

fn save_plugin_setting(dir: &str, plugin: &str, path: &[String], value: Option<serde_json::Value>) -> Result<(), String> {
    write(dir, plugin, &[(path.to_vec(), value)])
}

/// A save with no manifest to check it against.
fn write(dir: &str, plugin: &str, changes: &[SettingChange]) -> Result<(), String> {
    edit_plugin_settings(dir, plugin, |_| Ok(changes.to_vec()))
}

const CONFIG: &str = r#"schema_version = 6

# What the page offers.
[services.catalog]
currency = "usd"   # lowercase
open = { mon = ["09:00-17:00"], tue = ["09:00-17:00"] }

[services.catalog.items.walk]
name = "Guided walk"
per_hour = 4000
hours = { min = 2, max = 6 }

[services.other]
token_hint = "untouched"
"#;

fn folder() -> (tempfile::TempDir, String) {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir_all(tmp.path().join(".moss")).unwrap();
    fs::write(tmp.path().join(".moss/config.toml"), CONFIG).unwrap();
    let path = tmp.path().to_str().unwrap().to_string();
    (tmp, path)
}

fn path(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|k| k.to_string()).collect()
}

fn text(folder: &str) -> String {
    fs::read_to_string(std::path::Path::new(folder).join(".moss/config.toml")).unwrap()
}

/// The lines of `after` that are not in `before`, and the reverse.
fn changed(before: &str, after: &str) -> (Vec<String>, Vec<String>) {
    let b: Vec<&str> = before.lines().collect();
    let a: Vec<&str> = after.lines().collect();
    let added = a.iter().filter(|l| !b.contains(l)).map(|l| l.to_string()).collect();
    let removed = b.iter().filter(|l| !a.contains(l)).map(|l| l.to_string()).collect();
    (added, removed)
}

#[test]
fn one_changed_price_rewrites_one_line_and_keeps_every_comment() {
    let (_tmp, dir) = folder();
    save_plugin_setting(&dir, "catalog", &path(&["items", "walk", "per_hour"]), Some(json!(4500))).unwrap();
    let (added, removed) = changed(CONFIG, &text(&dir));
    assert_eq!(added, vec!["per_hour = 4500"]);
    assert_eq!(removed, vec!["per_hour = 4000"]);
}

#[test]
fn a_value_inside_an_inline_table_changes_only_that_table() {
    let (_tmp, dir) = folder();
    save_plugin_setting(&dir, "catalog", &path(&["open", "mon"]), Some(json!(["10:00-12:00", "13:00-18:00"]))).unwrap();
    save_plugin_setting(&dir, "catalog", &path(&["items", "walk", "hours", "max"]), Some(json!(8))).unwrap();
    let after = text(&dir);
    let (added, removed) = changed(CONFIG, &after);
    assert_eq!(removed.len(), 2, "{after}");
    assert!(added.iter().any(|l| l.starts_with("open = {") && l.contains("13:00-18:00") && l.contains("tue")), "{added:?}");
    assert!(added.iter().any(|l| l.starts_with("hours = {") && l.contains("max = 8")), "{added:?}");
    assert!(after.contains("# What the page offers.") && after.contains("# lowercase"));
}

#[test]
fn a_new_entry_and_a_removed_key_leave_the_rest_alone() {
    let (_tmp, dir) = folder();
    save_plugin_setting(&dir, "catalog", &path(&["items", "intro"]), Some(json!({"name": "Intro call", "minutes": 30, "price": 0}))).unwrap();
    save_plugin_setting(&dir, "catalog", &path(&["currency"]), None).unwrap();
    let values = plugin_settings(&dir, "catalog").unwrap();
    assert_eq!(values["items"]["intro"]["minutes"], 30);
    assert_eq!(values["items"]["walk"]["per_hour"], 4000);
    assert!(values.get("currency").is_none());
    assert!(text(&dir).contains("token_hint = \"untouched\""));
    // Removing under a table that is not there is a no-op, not a new table.
    save_plugin_setting(&dir, "catalog", &path(&["deposit", "percent"]), None).unwrap();
    assert!(plugin_settings(&dir, "catalog").unwrap().get("deposit").is_none());
    save_plugin_setting(&dir, "absent", &path(&["x"]), None).unwrap();
    assert!(!text(&dir).contains("[services.absent]"));
}

#[test]
fn no_path_reaches_outside_the_plugins_own_table() {
    let (_tmp, dir) = folder();
    for plugin in ["../site", "catalog.other", ""] {
        assert!(save_plugin_setting(&dir, plugin, &path(&["x"]), Some(json!(1))).is_err(), "{plugin}");
    }
    // A key named like a dotted path is one key, never a path into another table.
    save_plugin_setting(&dir, "catalog", &path(&["other.token_hint"]), Some(json!("x"))).unwrap();
    assert_eq!(plugin_settings(&dir, "other").unwrap()["token_hint"], "untouched");
    // A step that is a value, not a table, is refused rather than replaced.
    let err = save_plugin_setting(&dir, "catalog", &path(&["currency", "code"]), Some(json!("eur"))).unwrap_err();
    assert!(err.contains("not a table"), "{err}");
    assert!(save_plugin_setting(&dir, "catalog", &[], Some(json!(1))).is_err());
}

#[test]
fn a_change_of_several_keys_lands_in_one_write() {
    let (_tmp, dir) = folder();
    let item = |k: &str| path(&["items", "walk", k]);
    write(&dir, "catalog", &[
        (item("charge"), Some(json!("fixed"))),
        (item("per_hour"), None),
        (item("hours"), None),
        (item("minutes"), Some(json!(60))),
        (item("price"), Some(json!(0))),
    ])
    .unwrap();
    let walk = &plugin_settings(&dir, "catalog").unwrap()["items"]["walk"];
    assert_eq!(walk, &json!({"name": "Guided walk", "charge": "fixed", "minutes": 60, "price": 0}));
    // A batch with one bad change writes nothing.
    let before = text(&dir);
    assert!(write(&dir, "catalog", &[(item("name"), Some(json!("Walk"))), (path(&["currency", "code"]), Some(json!("x")))]).is_err());
    assert_eq!(text(&dir), before);
}

#[test]
fn a_save_writes_nothing_the_manifest_does_not_draw() {
    let (_tmp, dir) = folder();
    let manifest = crate::plugins::types::PluginManifest::parse(&json!({"name":"catalog","version":"1.0.0","contributes":{"site_settings":{"settings":[
        {"key":"currency","type":"string"},
        {"key":"open","type":"object","fields":[{"key":"mon","type":"array","items":{"type":"string"}}]}]}}}).to_string()).unwrap();
    let site = manifest.contributes.unwrap().site_settings.unwrap();
    save_plugin_settings(&dir, "catalog", &site, &[(path(&["currency"]), Some(json!("eur")))]).unwrap();
    let before = text(&dir);
    let private = json!({"mon": ["09:00-12:00"], "calendar": "https://cal.example/private.ics"});
    assert!(save_plugin_settings(&dir, "catalog", &site, &[(path(&["open"]), Some(private))]).is_err());
    assert_eq!(text(&dir), before, "a refused change writes nothing");
}

const TRIPS: &str = r#"schema_version = 6

[services.trips]
order = ["walk", "intro"]

[services.trips.services.intro]
name = "Intro call"

[services.trips.services.walk]
name = "Guided walk"
fields = { guests = "optional" }
labels = { guests = "How many guests" }
"#;

fn trips() -> (tempfile::TempDir, String, crate::plugins::contributions::site_settings::SiteSettingsContribution) {
    let (tmp, dir) = folder();
    fs::write(tmp.path().join(".moss/config.toml"), TRIPS).unwrap();
    let manifest = crate::plugins::types::PluginManifest::parse(&json!({"name":"trips","version":"1.0.0","contributes":{"site_settings":{"settings":[
        {"key":"services","type":"map","key_pattern":"^[a-z0-9-]{1,40}$","key_from":"name","order_in":"order","summary":["name"],
         "items":{"type":"object","fields":[
            {"key":"name","type":"string"},
            {"key":"fields","type":"map","names_in":"labels","key_pattern":"^[a-z][a-z0-9_]{0,39}$","items":{"type":"string"}},
            {"key":"labels","type":"map","key_pattern":"^[a-z][a-z0-9_]{0,39}$","items":{"type":"string"}}]}}]}}}).to_string()).unwrap();
    (tmp, dir, manifest.contributes.unwrap().site_settings.unwrap())
}

#[test]
fn an_entry_is_added_by_name_with_its_siblings_in_one_save() {
    let (_tmp, dir, site) = trips();
    let id = add_plugin_entry(&dir, "trips", &site, &path(&["services"]), " Guided walk ", json!({})).unwrap();
    assert_eq!(id, "guided-walk");
    let fields = path(&["services", "guided-walk", "fields"]);
    assert_eq!(add_plugin_entry(&dir, "trips", &site, &fields, "Where to meet", json!("required")).unwrap(), "where_to_meet");
    let table = plugin_settings(&dir, "trips").unwrap();
    assert_eq!(table["order"], json!(["walk", "intro", "guided-walk"]));
    assert_eq!(
        table["services"]["guided-walk"],
        json!({"name": "Guided walk", "fields": {"where_to_meet": "required"}, "labels": {"where_to_meet": "Where to meet"}})
    );
    assert!(add_plugin_entry(&dir, "trips", &site, &path(&["services"]), "  ", json!({})).is_err());
    assert!(add_plugin_entry(&dir, "trips", &site, &path(&["order"]), "x", json!({})).is_err());
}

#[test]
fn an_order_the_file_does_not_hold_is_not_started_by_an_addition() {
    let (tmp, dir, site) = trips();
    fs::write(tmp.path().join(".moss/config.toml"), TRIPS.replace("order = [\"walk\", \"intro\"]\n", "")).unwrap();
    add_plugin_entry(&dir, "trips", &site, &path(&["services"]), "Group tour", json!({})).unwrap();
    assert!(plugin_settings(&dir, "trips").unwrap().get("order").is_none());
}

/// Run `save` on eight threads that start together.
fn at_once(save: impl Fn(usize) + Sync) {
    let start = std::sync::Barrier::new(8);
    std::thread::scope(|scope| {
        for n in 0..8 {
            let (start, save) = (&start, &save);
            scope.spawn(move || {
                start.wait();
                save(n);
            });
        }
    });
}

#[test]
fn entries_of_one_name_added_at_once_are_all_kept() {
    let (_tmp, dir, site) = trips();
    let services = path(&["services"]);
    at_once(|_| drop(add_plugin_entry(&dir, "trips", &site, &services, "Night watch", json!({})).unwrap()));
    let table = plugin_settings(&dir, "trips").unwrap();
    assert_eq!(table["services"].as_object().unwrap().keys().filter(|id| id.starts_with("night-watch")).count(), 8);
    assert_eq!(table["order"].as_array().unwrap().len(), 2 + 8);
}

#[test]
fn settings_saved_at_once_are_all_kept() {
    let (_tmp, dir) = folder();
    at_once(|n| save_plugin_setting(&dir, "catalog", &path(&[&format!("key{n}")]), Some(json!(n))).unwrap());
    let table = plugin_settings(&dir, "catalog").unwrap();
    assert!((0..8).all(|n| table[format!("key{n}")] == json!(n)), "{table}");
}

#[test]
fn a_removed_entry_leaves_its_order_and_its_name() {
    let (_tmp, dir, site) = trips();
    save_plugin_settings(&dir, "trips", &site, &[(path(&["services", "walk", "fields", "guests"]), None)]).unwrap();
    assert_eq!(plugin_settings(&dir, "trips").unwrap()["services"]["walk"]["labels"], json!({}));
    save_plugin_settings(&dir, "trips", &site, &[(path(&["services", "walk"]), None)]).unwrap();
    assert_eq!(plugin_settings(&dir, "trips").unwrap()["order"], json!(["intro"]));
}

#[test]
fn the_order_a_save_sends_stands_less_the_entry_it_removes() {
    let (_tmp, dir, site) = trips();
    let sent = [(path(&["order"]), Some(json!(["intro", "walk", "tour"]))), (path(&["services", "walk"]), None)];
    save_plugin_settings(&dir, "trips", &site, &sent).unwrap();
    assert_eq!(plugin_settings(&dir, "trips").unwrap()["order"], json!(["intro", "tour"]));
}

#[test]
fn an_id_may_hold_what_a_json_pointer_reads_as_its_own() {
    let (tmp, dir, _) = trips();
    fs::write(tmp.path().join(".moss/config.toml"), "[services.trips.rooms.\"a/b~c\"]\nname = \"Attic\"\n").unwrap();
    let manifest = crate::plugins::types::PluginManifest::parse(&json!({"name":"trips","version":"1.0.0","contributes":{"site_settings":{"settings":[
        {"key":"rooms","type":"map","key_pattern":"^[a-z/~-]{1,40}$","items":{"type":"object","fields":[
            {"key":"name","type":"string"},
            {"key":"fields","type":"map","key_from":"name","order_in":"order","key_pattern":"^[a-z0-9-]{1,40}$",
             "items":{"type":"object","fields":[{"key":"name","type":"string"}]}}]}}]}}}).to_string()).unwrap();
    let site = manifest.contributes.unwrap().site_settings.unwrap();
    let fields = path(&["rooms", "a/b~c", "fields"]);
    assert_eq!(add_plugin_entry(&dir, "trips", &site, &fields, "Bed", json!({})).unwrap(), "bed");
    assert_eq!(add_plugin_entry(&dir, "trips", &site, &fields, "Bed", json!({})).unwrap(), "bed-2");
}

#[test]
fn an_order_is_written_undeclared_and_any_other_undeclared_key_is_refused() {
    let (_tmp, dir, site) = trips();
    save_plugin_settings(&dir, "trips", &site, &[(path(&["order"]), Some(json!(["intro", "walk"])))]).unwrap();
    for (bad, value) in [(path(&["orders"]), json!(["a"])), (path(&["order"]), json!("a")), (path(&["services", "walk", "order"]), json!(["a"]))] {
        assert!(save_plugin_settings(&dir, "trips", &site, &[(bad.clone(), Some(value))]).is_err(), "{bad:?}");
    }
}
