use std::process::Command;

#[test]
fn moss_describe_json_outputs_valid_json() {
    let exe = env!("CARGO_BIN_EXE_moss");
    let output = Command::new(exe)
        .args(["describe", "--json"])
        .output()
        .expect("run moss");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8(output.stdout).expect("utf8");
    let json: serde_json::Value = serde_json::from_str(&stdout).expect("valid json");

    assert_eq!(json["describe_schema_version"], 6);
    assert_eq!(json["moss_html_version"], 1);
    assert!(json["tokens"].is_object());
    assert!(json["components"].is_array());
    assert!(json["custom_properties"].is_array());
    assert!(json["scope_attributes"].is_array());
    assert!(json["frontmatter"].is_array());
    let fm = json["frontmatter"].as_array().unwrap();
    assert!(fm.len() >= 30, "expected >= 30 frontmatter fields, got {}", fm.len());
    let cs = fm.iter().find(|f| f["name"] == "children_style").expect("children_style in frontmatter");
    assert_eq!(cs["type"], "string");
    assert!(cs["enum_values"].is_array());
}

#[test]
fn moss_describe_json_includes_plugin_hooks() {
    let exe = env!("CARGO_BIN_EXE_moss");
    let output = Command::new(exe)
        .args(["describe", "--json"])
        .output()
        .expect("run moss");
    assert!(output.status.success());

    let stdout = String::from_utf8(output.stdout).expect("utf8");
    let json: serde_json::Value = serde_json::from_str(&stdout).expect("valid json");

    let hooks = json["plugin_hooks"].as_array().expect("plugin_hooks must be an array");
    // `import` is deliberately absent: Capability::Import exists for
    // onboarding-catalog filtering and legacy-manifest migration, but a plugin
    // that declares it still implements `process(ctx)`; there is no
    // separately-dispatched `import` export.
    let mut names: Vec<&str> = hooks.iter().filter_map(|h| h["name"].as_str()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        ["copy_account", "deploy", "find_copy", "listing", "login", "process", "publish_copy", "update_copy"],
    );

    // Verify shape of each hook entry
    for hook in hooks {
        assert!(hook["name"].is_string(), "hook.name must be a string");
        assert!(hook["description"].is_string(), "hook.description must be a string");
        assert!(hook["arity"].is_string(), "hook.arity must be a string");
        assert!(hook["context"].is_string(), "hook.context must be a string");
        let arity = hook["arity"].as_str().unwrap();
        assert!(
            arity == "single" || arity == "multiple",
            "hook.arity must be 'single' or 'multiple', got '{}'", arity
        );
    }

    // Specific hook checks
    let process = hooks.iter().find(|h| h["name"] == "process").expect("process hook missing");
    assert_eq!(process["arity"], "multiple");
    assert_eq!(process["context"], "ProcessContext");

    let deploy = hooks.iter().find(|h| h["name"] == "deploy").expect("deploy hook missing");
    assert_eq!(deploy["arity"], "single");
    assert_eq!(deploy["context"], "DeployContext");

    let login = hooks.iter().find(|h| h["name"] == "login").expect("login hook missing");
    assert_eq!(login["arity"], "multiple");
    assert_eq!(login["context"], "BaseContext");
}

#[test]
fn moss_describe_json_includes_manifest_fields() {
    let exe = env!("CARGO_BIN_EXE_moss");
    let output = Command::new(exe)
        .args(["describe", "--json"])
        .output()
        .expect("run moss");
    assert!(output.status.success());

    let stdout = String::from_utf8(output.stdout).expect("utf8");
    let json: serde_json::Value = serde_json::from_str(&stdout).expect("valid json");

    let fields = json["manifest_fields"].as_array().expect("manifest_fields must be an array");
    assert!(!fields.is_empty(), "manifest_fields must not be empty");

    // Verify shape of each field entry
    for field in fields.iter() {
        assert!(field["name"].is_string(), "field.name must be a string");
        assert!(field["type"].is_string(), "field.type must be a string");
        assert!(field["required"].is_boolean(), "field.required must be a boolean");
        assert!(field["description"].is_string(), "field.description must be a string");
    }

    // Required fields: name, version. `entry` is optional: a plugin that only
    // derives text from a folder's files ships no script.
    for required_name in &["name", "version"] {
        let f = fields
            .iter()
            .find(|f| f["name"] == *required_name)
            .unwrap_or_else(|| panic!("manifest field '{}' missing", required_name));
        assert_eq!(
            f["required"], true,
            "manifest field '{}' must have required=true", required_name
        );
    }

    let entry = fields.iter().find(|f| f["name"] == "entry").expect("manifest field 'entry' missing");
    assert_eq!(entry["required"], false, "manifest field 'entry' is optional");

    // capabilities is optional (#[serde(default)]) — omitted/empty is valid
    let caps = fields
        .iter()
        .find(|f| f["name"] == "capabilities")
        .expect("manifest field 'capabilities' missing");
    assert_eq!(
        caps["required"], false,
        "manifest field 'capabilities' must have required=false (it is #[serde(default)])"
    );

    // Optional fields: description, author, icon
    for optional_name in &["description", "author", "icon"] {
        let f = fields
            .iter()
            .find(|f| f["name"] == *optional_name)
            .unwrap_or_else(|| panic!("manifest field '{}' missing", optional_name));
        assert_eq!(
            f["required"], false,
            "manifest field '{}' must have required=false", optional_name
        );
    }
}

#[test]
fn moss_describe_json_includes_slots() {
    let exe = env!("CARGO_BIN_EXE_moss");
    let output = Command::new(exe)
        .args(["describe", "--json"])
        .output()
        .expect("run moss");
    assert!(output.status.success());

    let stdout = String::from_utf8(output.stdout).expect("utf8");
    let json: serde_json::Value = serde_json::from_str(&stdout).expect("valid json");

    let slots = json["slots"].as_array().expect("slots must be an array");
    // 7 slots from SLOT_NAMES
    assert_eq!(slots.len(), 7, "expected 7 slots, got {}", slots.len());

    // Verify shape of each slot entry
    for slot in slots.iter() {
        assert!(slot["name"].is_string(), "slot.name must be a string");
        assert!(slot["position"].is_string(), "slot.position must be a string");
        assert!(slot["authorable"].is_boolean(), "slot.authorable must be a boolean");
    }

    // footer-left and before-article-end are the authorable slots
    for name in ["footer-left", "before-article-end"] {
        let slot = slots.iter().find(|s| s["name"] == name).unwrap_or_else(|| panic!("{name} slot missing"));
        assert_eq!(slot["authorable"], true, "{name} must be authorable");
    }

    // head-end is not authorable
    let head_end = slots.iter().find(|s| s["name"] == "head-end").expect("head-end slot missing");
    assert_eq!(head_end["authorable"], false, "head-end must not be authorable");

    let authorable_count = slots.iter().filter(|s| s["authorable"] == true).count();
    assert_eq!(
        authorable_count, 2,
        "exactly 2 slots must be authorable (footer-left, before-article-end), got {}",
        authorable_count
    );

    // Verify all 7 slot names from SLOT_NAMES are present
    for expected_name in &[
        "head-end",
        "after-title",
        "before-article-end",
        "after-article",
        "footer-left",
        "footer-end",
        "body-end",
    ] {
        assert!(
            slots.iter().any(|s| s["name"] == *expected_name),
            "slot '{}' missing from describe output",
            expected_name
        );
    }
}

#[test]
fn moss_describe_json_includes_cli_commands() {
    let exe = env!("CARGO_BIN_EXE_moss");
    let output = Command::new(exe)
        .args(["describe", "--json"])
        .output()
        .expect("run moss");
    assert!(output.status.success());

    let stdout = String::from_utf8(output.stdout).expect("utf8");
    let json: serde_json::Value = serde_json::from_str(&stdout).expect("valid json");

    let cmds = json["cli_commands"].as_array().expect("cli_commands must be an array");
    assert!(!cmds.is_empty(), "cli_commands must not be empty");

    // Verify shape of each command entry
    for cmd in cmds.iter() {
        assert!(cmd["name"].is_string(), "cmd.name must be a string");
        assert!(cmd["args"].is_string(), "cmd.args must be a string");
        assert!(cmd["description"].is_string(), "cmd.description must be a string");
    }

    // Core commands must be present
    for expected_name in &["build", "publish", "preview", "edit", "describe", "import"] {
        assert!(
            cmds.iter().any(|c| c["name"] == *expected_name),
            "CLI command '{}' missing from describe output",
            expected_name
        );
    }

    // build command must mention --serve and --no-plugins
    let build = cmds.iter().find(|c| c["name"] == "build").expect("build command missing");
    let build_args = build["args"].as_str().unwrap();
    assert!(build_args.contains("--serve"), "build args must mention --serve");
    assert!(build_args.contains("--no-plugins"), "build args must mention --no-plugins");
}

#[test]
fn moss_describe_human_prints_summary() {
    let exe = env!("CARGO_BIN_EXE_moss");
    let output = Command::new(exe).args(["describe"]).output().expect("run moss");
    assert!(output.status.success());

    let stdout = String::from_utf8(output.stdout).expect("utf8");
    assert!(stdout.contains("Tokens:"));
    assert!(stdout.contains("Components"));
    // The two theming tables an agent cannot find any other way. They were
    // absent from this summary for as long as it existed, which is how the
    // most-customized moss sites hand-fought hooks that already existed.
    assert!(stdout.contains("Custom properties"));
    assert!(stdout.contains("Scope attributes"));
    assert!(stdout.contains("Plugin hooks"));
    assert!(stdout.contains("Template slots"));
    assert!(stdout.contains("CLI commands"));
    // The footer points at commands, not at a URL. It must not name
    // a URL such as landing.mosspub.com/contract/v1/reference.md, which 404s; any URL
    // is a second source of truth that goes stale between releases, which is
    // the whole reason this command exists.
    assert!(stdout.contains("moss describe --json"));
    assert!(stdout.contains("moss describe --css"));
    assert!(
        !stdout.contains("mosspub.com"),
        "the summary must not send an agent to a URL for the contract"
    );
}

/// `--css` is wired through argument parsing, not just unit-tested. The
/// scanner's own behaviour is covered in `cli::describe::css_query::tests`.
#[test]
fn describe_css_prints_a_component_slice() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_moss"))
        .args(["describe", "--css", ".moss-hero"])
        .output()
        .expect("run moss describe --css");
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));

    let stdout = String::from_utf8(output.stdout).expect("utf8");
    assert!(stdout.contains("--moss-hero-max-height"), "must surface the escape hatch");
    assert!(!stdout.contains(".moss-search"), "must not dump unrelated components");
}

/// An unknown selector is a probe, not a failure. A nonzero exit here invites
/// an agent into a retry loop over a question that was simply answered "none".
#[test]
fn describe_css_unknown_selector_exits_zero() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_moss"))
        .args(["describe", "--css", ".nope-not-real"])
        .output()
        .expect("run moss describe --css");
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("no rules match"));
}

/// A bare `--css` is a usage error, and must not silently fall through to the
/// full contract dump.
#[test]
fn describe_css_without_a_selector_is_an_error() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_moss"))
        .args(["describe", "--css"])
        .output()
        .expect("run moss describe --css");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("requires a selector"));
}

// ---------------------------------------------------------------------------
// Agent discovery surface.
//
// A coding agent's first move against an unfamiliar binary is `--help`, and its
// documented second move is `describe --json`. Both shipped incomplete: `--help`
// listed neither `describe`, `agents` nor `rename`, so the command every piece
// of moss's own guidance says to run first was invisible at the exact moment an
// agent goes looking; and `rename` — whose whole reason to exist is that it is
// scriptable — appeared in no machine-readable surface at all.
//
// The defect underneath both is drift between two hand-maintained lists, so the
// test pins the agreement rather than either list's contents.
// ---------------------------------------------------------------------------

fn help_text() -> String {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_moss"))
        .arg("--help")
        .output()
        .expect("run moss --help");
    assert!(output.status.success());
    String::from_utf8(output.stdout).expect("utf8")
}

fn describe_json() -> serde_json::Value {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_moss"))
        .args(["describe", "--json"])
        .output()
        .expect("run moss describe --json");
    assert!(output.status.success());
    serde_json::from_slice(&output.stdout).expect("valid json")
}

/// Every command `describe --json` advertises must appear in `--help`.
///
/// `--help`'s prose in `run_mode.rs` is hand-written; the table it must agree
/// with is `moss_build::cli::commands`. Nothing but this test connects them.
#[test]
fn every_described_command_appears_in_help() {
    let help = help_text();
    let json = describe_json();
    let missing: Vec<String> = json["cli_commands"]
        .as_array()
        .expect("cli_commands array")
        .iter()
        .map(|c| c["name"].as_str().expect("name").to_string())
        .filter(|name| !help.contains(&format!("    {name}")))
        .collect();
    assert!(
        missing.is_empty(),
        "commands in `describe --json` but absent from `moss --help`: {missing:?}"
    );
}

/// The three commands that exist for agents specifically. Named individually
/// because the agreement test above passes just as well if BOTH lists lose a
/// command, which is the regression that actually shipped.
#[test]
fn help_and_contract_both_name_the_agent_commands() {
    let help = help_text();
    let json = describe_json();
    let described: Vec<&str> = json["cli_commands"]
        .as_array()
        .expect("cli_commands array")
        .iter()
        .map(|c| c["name"].as_str().expect("name"))
        .collect();
    for name in ["describe", "agents", "rename"] {
        assert!(help.contains(name), "`moss --help` never mentions `{name}`");
        assert!(
            described.contains(&name),
            "`describe --json` cli_commands omits `{name}`"
        );
    }
}

/// `--help` must carry the absolute path to the running binary.
///
/// moss is deliberately not on `PATH`, so this path is the only reliable way to
/// invoke it — and without it the cold start is circular: the guidance that
/// explains moss is written only into folders moss has already built.
#[test]
fn help_carries_the_absolute_binary_path_for_agents() {
    let help = help_text();
    // Canonicalized, because the path is produced by `current_exe()`, which
    // resolves symlinks. A dev box whose `target/` is a symlink onto another
    // volume would otherwise fail this on the link rather than on the feature.
    let expected = std::fs::canonicalize(env!("CARGO_BIN_EXE_moss"))
        .expect("canonicalize test binary path");
    // Compare canonicalized paths, not substrings: `current_exe()` (what
    // --help prints) keeps the symlinked spelling (a dev box's `target/` on
    // another volume, Wine's `Z:` drive), which canonicalize resolves away.
    let printed = help
        .lines()
        .find_map(|l| l.split_once(": run ").map(|(_, r)| r.trim().trim_end_matches("build .").trim()))
        .expect("`moss --help` carries the agent bootstrap line");
    let printed = std::fs::canonicalize(printed)
        .unwrap_or_else(|e| panic!("help prints '{printed}', which does not resolve: {e}"));
    assert_eq!(
        printed, expected,
        "`moss --help` does not print its own absolute path"
    );
    assert!(
        help.contains("build ."),
        "`moss --help` does not carry the paste-able agent instruction"
    );
}

/// `moss_binary_version` used to expand against moss-core, so `describe --json`
/// reported that crate's version while `moss --version` reported the app's.
#[test]
fn describe_binary_version_matches_moss_version() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_moss"))
        .arg("--version")
        .output()
        .expect("run moss --version");
    assert!(output.status.success());
    let reported = String::from_utf8(output.stdout).expect("utf8");
    let version = reported.trim().trim_start_matches("moss ").to_string();

    assert_eq!(
        describe_json()["moss_binary_version"].as_str().expect("string"),
        version,
        "`describe --json` disagrees with `moss --version`"
    );
}
