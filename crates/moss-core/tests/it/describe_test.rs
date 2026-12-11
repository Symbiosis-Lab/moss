use moss_core::contract::components::COMPONENTS;
use moss_core::contract::describe::{
    CliCommandInfo, DescribePayload, ManifestFieldInfo, PluginHookInfo, SlotInfo,
    DESCRIBE_SCHEMA_VERSION, MOSS_HTML_VERSION,
};
use moss_core::contract::tokens::{load_tokens, parse_tokens};

#[test]
fn describe_payload_serializes_with_versions() {
    let tokens = load_tokens().expect("tokens");
    let payload = DescribePayload::new(&tokens);
    let json = serde_json::to_value(&payload).expect("serialize");

    assert_eq!(json["describe_schema_version"], DESCRIBE_SCHEMA_VERSION);
    assert_eq!(json["moss_html_version"], MOSS_HTML_VERSION);
    assert!(json["tokens"].is_object());
    assert!(json["components"].is_array());
    assert_eq!(
        json["components"].as_array().unwrap().len(),
        COMPONENTS.len(),
        "payload must contain every component"
    );
}

#[test]
fn describe_schema_version_is_6() {
    // Guard against accidental version rollback. Any future bump must be
    // intentional and accompanied by a CHANGELOG entry.
    // v6 added `custom_properties` and `scope_attributes` — the escape-hatch
    // theming API and the structural attributes on classless elements.
    assert_eq!(DESCRIBE_SCHEMA_VERSION, 6);
}

#[test]
fn describe_payload_includes_token_groups() {
    let tokens = load_tokens().expect("tokens");
    let payload = DescribePayload::new(&tokens);
    let json = serde_json::to_value(&payload).expect("serialize");

    let tokens_obj = json["tokens"].as_object().expect("tokens object");
    assert!(tokens_obj.contains_key("typography"));
    assert!(tokens_obj.contains_key("color"));
}

#[test]
fn describe_payload_authorable_flag_is_set_correctly() {
    let tokens = load_tokens().expect("tokens");
    let payload = DescribePayload::new(&tokens);
    let json = serde_json::to_value(&payload).expect("serialize");

    let components = json["components"].as_array().expect("components array");

    // At least one component must have authorable == true.
    assert!(
        components.iter().any(|c| c["authorable"] == true),
        "at least one component must have authorable == true"
    );

    // moss-grid must be authorable (it is a ShortcodeKind::Grid root class).
    let moss_grid = components
        .iter()
        .find(|c| c["class"] == "moss-grid")
        .expect("moss-grid must be in payload");
    assert_eq!(
        moss_grid["authorable"], true,
        "moss-grid must have authorable == true"
    );

    // moss-card is NOT authorable (it is not a shortcode root class).
    let moss_card = components
        .iter()
        .find(|c| c["class"] == "moss-card")
        .expect("moss-card must be in payload");
    assert_eq!(
        moss_card["authorable"], false,
        "moss-card must have authorable == false"
    );
}

#[test]
fn describe_token_json_includes_dark_value() {
    let json = r##"{
        "$order": ["color"],
        "color": { "moss-color-bg": {"$type":"color",
            "$value":{"light":"#faf8f5","dark":"#1c1914"}} }
    }"##;
    let tokens = parse_tokens(json).unwrap();
    let payload = DescribePayload::new(&tokens);
    let bg = payload.tokens.get("color").unwrap().iter()
        .find(|t| t.name == "moss-color-bg").unwrap();
    assert_eq!(bg.dark_value.as_deref(), Some("#1c1914"));

    // Light-only token must omit dark_value entirely at the JSON layer
    // (skip_serializing_if = "Option::is_none" must produce no key, not null).
    let light_only = r##"{"$order":["color"],"color":{"moss-color-accent":{"$type":"color","$value":"#2d5a2d"}}}"##;
    let tokens2 = parse_tokens(light_only).unwrap();
    let payload2 = DescribePayload::new(&tokens2);
    let v = serde_json::to_value(&payload2).unwrap();
    assert!(
        v["tokens"]["color"][0].get("dark_value").is_none(),
        "light-only token must have no dark_value key in JSON output (not null)"
    );
}

/// `DescribePayload::new()` in moss-core produces empty plugin-contract vecs
/// (those are filled by the Tauri layer which has access to the plugin types).
/// The serialized JSON must include the keys with empty arrays — not absent keys.
#[test]
fn describe_payload_plugin_contract_keys_present_as_empty_arrays() {
    let tokens = load_tokens().expect("tokens");
    let payload = DescribePayload::new(&tokens);
    let json = serde_json::to_value(&payload).expect("serialize");

    assert!(json["plugin_hooks"].is_array(), "plugin_hooks must serialize as array");
    assert!(json["manifest_fields"].is_array(), "manifest_fields must serialize as array");
    assert!(json["slots"].is_array(), "slots must serialize as array");
    assert!(json["cli_commands"].is_array(), "cli_commands must serialize as array");
}

/// The plugin contract structs must round-trip through serde correctly.
/// This tests that field names, types, and required flags serialize as expected.
#[test]
fn describe_plugin_contract_structs_serialize_correctly() {
    let tokens = load_tokens().expect("tokens");
    let payload = DescribePayload::new(&tokens).with_plugin_contract(
        vec![PluginHookInfo {
            name: "process",
            description: "Pre-process files before generation.",
            arity: "multiple",
            context: "ProcessContext",
            capability: "contributes.processor",
        }],
        vec![ManifestFieldInfo {
            name: "name",
            r#type: "string",
            required: true,
            description: "Plugin identifier.",
        }],
        vec![SlotInfo {
            name: "head-end",
            position: "Before </head>.",
            authorable: false,
        }],
        vec![CliCommandInfo {
            name: "build",
            args: "<folder> [--serve]",
            description: "Build the site.",
        }],
    );

    let json = serde_json::to_value(&payload).expect("serialize");

    // plugin_hooks
    let hooks = json["plugin_hooks"].as_array().unwrap();
    assert_eq!(hooks.len(), 1);
    assert_eq!(hooks[0]["name"], "process");
    assert_eq!(hooks[0]["arity"], "multiple");
    assert_eq!(hooks[0]["context"], "ProcessContext");
    assert_eq!(hooks[0]["capability"], "contributes.processor");

    // manifest_fields
    let fields = json["manifest_fields"].as_array().unwrap();
    assert_eq!(fields.len(), 1);
    assert_eq!(fields[0]["name"], "name");
    assert_eq!(fields[0]["type"], "string");
    assert_eq!(fields[0]["required"], true);

    // slots
    let slots = json["slots"].as_array().unwrap();
    assert_eq!(slots.len(), 1);
    assert_eq!(slots[0]["name"], "head-end");
    assert_eq!(slots[0]["authorable"], false);

    // cli_commands
    let cmds = json["cli_commands"].as_array().unwrap();
    assert_eq!(cmds.len(), 1);
    assert_eq!(cmds[0]["name"], "build");
    assert!(cmds[0]["args"].as_str().unwrap().contains("--serve"));
}

/// The hooks two heavily customized themes rely on. An agent given only
/// moss's own contract must be able to find every one of them.
#[test]
fn the_hooks_customized_themes_rely_on_are_discoverable() {
    let tokens = load_tokens().expect("tokens");
    let payload = DescribePayload::new(&tokens);
    let json = serde_json::to_value(&payload).expect("serialize");
    let blob = json.to_string();

    for hook in [
        // set by a theme with tall hero images
        "--moss-hero-object-position",
        // set by a theme with sized covers
        "--moss-grid-image-ratio",
        "--moss-grid-image-radius",
        "--moss-grid-image-fit",
        "--moss-card-cover-ratio",
        "--moss-card-cover-fit",
        // the ground behind contained pictures, which two themes defined themselves
        "--moss-picture-ground",
        // the cap on a hero's height
        "--moss-hero-max-height",
        // structural attributes both themes scoped to
        "data-page",
        "data-mobile",
        "data-columns",
    ] {
        assert!(
            blob.contains(hook),
            "{hook} must be discoverable from `moss describe --json` — it was \
             load-bearing in a shipped moss theme and reported nowhere"
        );
    }
}

/// Every custom property must carry the fallback moss's CSS actually uses.
/// A declared hook with an invented default is worse than an undeclared one:
/// an agent reasons about the wrong starting point and cannot tell.
#[test]
fn custom_properties_declare_a_default_and_an_owner() {
    let tokens = load_tokens().expect("tokens");
    let payload = DescribePayload::new(&tokens);
    let json = serde_json::to_value(&payload).expect("serialize");

    let props = json["custom_properties"].as_array().expect("custom_properties array");
    assert!(props.len() >= 15, "expected the full escape-hatch set, got {}", props.len());
    for p in props {
        let name = p["name"].as_str().unwrap_or_default();
        assert!(name.starts_with("--moss-"), "{name} must be a --moss-* property");
        for field in ["owner", "default", "description"] {
            assert!(
                !p[field].as_str().unwrap_or_default().is_empty(),
                "{name} must declare a non-empty {field}"
            );
        }
    }
}

/// The shipped skill tells an agent to get the language allowlist from
/// `moss describe --json`. That instruction is only safe while the field is
/// actually there, so pin it.
///
/// The failure this guards is silent in both directions: an unrecognized
/// language directory is not a build error (the tree becomes ordinary
/// content), and a doc pointing at a field that does not exist costs the
/// agent a turn and teaches it to distrust the rest of the file. moss's own
/// styling reference shipped three dead paths for exactly that reason.
#[test]
fn describe_publishes_the_language_allowlist() {
    let tokens = load_tokens().expect("tokens");
    let payload = DescribePayload::new(&tokens);
    let json = serde_json::to_value(&payload).expect("serialize");

    let langs = json["languages"]
        .as_array()
        .expect("describe --json must carry a `languages` array");

    // The two the nav switcher can actually resolve, plus a long-tail code
    // and a region variant — enough to prove this is the real allowlist and
    // not a placeholder.
    for expected in ["en", "zh-hant", "zh-hans", "ja", "en-gb"] {
        assert!(
            langs.iter().any(|l| l.as_str() == Some(expected)),
            "`{expected}` must appear in describe --json languages, got {langs:?}"
        );
    }

    assert!(
        langs.len() >= 40,
        "expected the full allowlist (~51 codes), got {}",
        langs.len()
    );

    // `english` is the name an agent invents when it cannot read the list.
    assert!(
        !langs.iter().any(|l| l.as_str() == Some("english")),
        "the allowlist must not contain invented long names"
    );
}

#[test]
fn describe_lists_each_retired_name_with_its_migration_or_null_when_gone() {
    let tokens = load_tokens().expect("tokens");
    let json = serde_json::to_value(DescribePayload::new(&tokens)).expect("serialize");
    let retired = json["retired"].as_array().expect("retired");
    assert_eq!(retired.len(), moss_core::contract::retired::RETIRED.len());
    let row = |name: &str| retired.iter().find(|r| r["name"] == name).unwrap_or_else(|| panic!("{name}"));
    assert_eq!(row("moss-cards-grid")["replaced_by"], ".moss-cards[data-layout=grid]");
    assert_eq!(row("moss-cards-grid")["migration"], serde_json::json!({ "id": "class:moss-cards-grid", "keeps_look": false }));
    assert_eq!(row("--moss-font-size")["migration"]["id"], "property:--moss-font-size");
    assert_eq!(row("moss-visual")["migration"], serde_json::Value::Null);
    assert_eq!(row("deploy")["replaced_by"], "publish");
    assert_eq!(row("deploy")["migration"], serde_json::Value::Null, "no file in a folder holds a command");
}

#[test]
fn describe_lists_every_shortcode_an_author_can_write_with_its_attributes() {
    let tokens = load_tokens().expect("tokens");
    let json = serde_json::to_value(DescribePayload::new(&tokens)).expect("serialize");
    let shortcodes = json["shortcodes"].as_array().expect("shortcodes");
    let names: Vec<&str> = shortcodes.iter().filter_map(|b| b["name"].as_str()).collect();
    let kinds: Vec<&str> = moss_core::ast::shortcode::ShortcodeKind::all().map(|k| k.name()).collect();
    assert_eq!(names, kinds);
    assert_eq!(json["blocks"], json["shortcodes"], "the same list under both names");
    for shortcode in shortcodes {
        assert!(!shortcode["summary"].as_str().unwrap().is_empty(), "{shortcode}");
        assert!(shortcode["template"].as_str().unwrap().starts_with(shortcode["name"].as_str().unwrap()), "{shortcode}");
    }
    let attrs = |name: &str| shortcodes.iter().find(|b| b["name"] == name).unwrap()["attrs"].as_array().unwrap().clone();
    let image = attrs("hero").into_iter().find(|a| a["name"] == "image").expect("hero takes an image");
    assert_eq!(image, serde_json::json!({"name": "image", "asset_kinds": ["Image", "Video"], "flag": false}));
    assert!(attrs("gallery").contains(&serde_json::json!({"name": "wide", "asset_kinds": [], "flag": true, "group": "width"})), "a bare keyword says it is one");
}

/// These descriptions are a published reference: none may send its reader to
/// moss's source files or tell its history.
#[test]
fn descriptions_are_written_for_a_reader() {
    let note = regex::Regex::new(r"\.(css|ts|rs)\b|crates/|\bBEM\b|\(v1\)|@font-face|used to").unwrap();
    let payload = DescribePayload::new(&load_tokens().expect("tokens"));
    let json = serde_json::to_value(&payload).expect("serialize");

    fn collect(value: &serde_json::Value, out: &mut Vec<String>) {
        match value {
            serde_json::Value::Object(map) => {
                if let Some(text) = map.get("description").and_then(|d| d.as_str()) {
                    out.push(text.to_string());
                }
                map.values().for_each(|v| collect(v, out));
            }
            serde_json::Value::Array(list) => list.iter().for_each(|v| collect(v, out)),
            _ => {}
        }
    }
    for section in ["tokens", "components", "custom_properties", "scope_attributes"] {
        let mut descriptions = Vec::new();
        collect(&json[section], &mut descriptions);
        assert!(!descriptions.is_empty(), "{section} has no descriptions");
        let notes: Vec<&String> =
            descriptions.iter().filter(|d| note.is_match(&d.replace(".moss/theme/style.css", ""))).collect();
        assert!(notes.is_empty(), "{section}: {notes:#?}");
    }
}
