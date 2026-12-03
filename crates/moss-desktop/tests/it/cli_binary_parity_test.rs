//! Two binaries, one command surface.
//!
//! `moss` (the app binary) and `moss-cli` (the open one, no window system in
//! its dependency graph) answer an overlapping set of subcommands. Every
//! command in that overlap reaches the same `moss_build` body through a
//! different arg parser, so the only thing that can drift is the parser — and a
//! parser drift is invisible to every other test, because each binary's own
//! suite is internally consistent while the two disagree.
//!
//! The thesis is that the open binary is the product. That is a claim
//! about behaviour, not about the dependency graph, and this is where the
//! behaviour half is checked. It grows by one line per crossed command.
//!
//! Deliberately NOT a second copy of `cli_tests.rs`: for a crossed verb it
//! asserts nothing about what the output says, only that the two binaries say
//! the same thing. What the output should *be* is `cli_tests.rs`'s and
//! `describe_cli_test.rs`'s job. The one exception is the two verbs that
//! cannot cross — `preview` and `edit` open a window — whose refusal text is
//! the open binary's alone and has no other home.

use std::path::PathBuf;
use std::process::Command;

use crate::moss_cli_bin;
use moss_cli_bin::{app_binary, cli_binary};
use crate::copy_dir;
use copy_dir::copy_dir_recursive;
use crate::desktop_search_env;
use desktop_search_env::NoDesktopFound;

struct Output {
    stdout: String,
    stderr: String,
    status: Option<i32>,
}

fn run(bin: &PathBuf, args: &[&str]) -> Output {
    run_env(bin, args, &[])
}

fn run_env(bin: &PathBuf, args: &[&str], env: &[(&str, &str)]) -> Output {
    let out = Command::new(bin)
        .args(args)
        .envs(env.iter().copied())
        .output()
        .unwrap_or_else(|e| panic!("failed to run {} {:?}: {e}", bin.display(), args));
    Output {
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        status: out.status.code(),
    }
}

/// Both binaries, same argv, same stdout, same stderr and same exit code.
/// Usage and refusal text goes to stderr, so a refusal case proves nothing
/// without it; it comes from moss-build in both binaries, so it is identical
/// unless a program name leaks in — exactly the drift this file exists to see.
fn assert_parity(args: &[&str]) {
    assert_parity_env(args, &[]);
}

/// `assert_parity` with environment. `moss domain` reaches a real HTTP server,
/// so its parity cases point both binaries at one `mockito` server through
/// `MOSS_SETA_URL` — one server, so a difference in what the two send shows up
/// as a different response and therefore different output.
fn assert_parity_env(args: &[&str], env: &[(&str, &str)]) -> Output {
    let app = run_env(&app_binary(), args, env);
    let cli = run_env(&cli_binary(), args, env);
    assert_eq!(
        app.status,
        cli.status,
        "`moss {0}` exited {1:?} but `moss-cli {0}` exited {2:?}",
        args.join(" "),
        app.status,
        cli.status
    );
    assert_eq!(
        app.stdout,
        cli.stdout,
        "`moss {}` and `moss-cli` printed different stdout",
        args.join(" ")
    );
    assert_eq!(
        app.stderr,
        cli.stderr,
        "`moss {}` and `moss-cli` printed different stderr",
        args.join(" ")
    );
    app
}

/// The guidance an agent reads to orient itself. It is compiled into each
/// binary, so a divergence here means one of them is shipping stale prose —
/// and the whole point of `guide` (rather than files written into a project) is
/// that it cannot describe a different moss than the one running it.
#[test]
fn guide_is_identical_across_binaries() {
    assert_parity(&["guide"]);
    assert_parity(&["guide", "--list"]);
    assert_parity(&["guide", "all"]);
    for topic in ["authoring", "plugins", "debugging", "importing", "example"] {
        assert_parity(&["guide", topic]);
    }
}

/// An unknown topic must fail the same way in both. The error names the
/// available topics, so a divergence means the two binaries believe they ship
/// different guidance sets.
#[test]
fn an_unknown_guide_topic_fails_identically() {
    assert_parity(&["guide", "no-such-topic"]);
}

/// `guide --help` reaches `guide`, not the top-level usage table. moss-cli's
/// `main` swallows `--help` only when it is the entire request; getting that
/// wrong prints a command list to someone who asked for a topic list.
#[test]
fn a_subcommand_help_flag_reaches_the_subcommand() {
    assert_parity(&["guide", "--help"]);
}

/// Both binaries ship as `moss`, and must report their declared package
/// version rather than the shared engine's version.
fn binary_versions() -> (String, String) {
    let app_version = env!("CARGO_PKG_VERSION").to_string();
    let cli_version = moss_cli_bin::open_crate::open_crate_version("moss-cli");
    for (bin, version) in [(app_binary(), &app_version), (cli_binary(), &cli_version)] {
        let out = run(&bin, &["--version"]);
        assert_eq!(out.status, Some(0), "{} --version did not exit 0", bin.display());
        assert_eq!(out.stdout.trim(), format!("moss {version}"), "{} reports another package version", bin.display());
        assert!(out.stderr.is_empty(), "{} --version wrote stderr", bin.display());
    }
    (app_version, cli_version)
}

#[test]
fn both_binaries_report_their_own_package_version() {
    binary_versions();
}

/// Each binary's own path appears in the agent footer (`--help` prints where
/// the running binary lives, because nothing else on a fresh machine says).
/// Replaced so the two texts can be compared for everything else.
fn without_own_path(text: &str, bin: &PathBuf) -> String {
    // Canonicalized as well as literal: on a remote build host a worktree's `target` is a
    // symlink onto the build volume, and `current_exe` reports the resolved
    // path while the test holds the symlinked one.
    let mut out = text.replace(&bin.display().to_string(), "<moss>");
    if let Ok(real) = bin.canonicalize() {
        out = out.replace(&real.display().to_string(), "<moss>");
    }
    out
}

/// `moss --help` is one screen rendered from the shared command table. The
/// open binary hands `preview` off to moss desktop and serves `edit` to a
/// browser itself, so the two screens differ by nothing but the closing note
/// naming what the open binary still cannot do on its own.
///
/// Every line of the open binary's help must appear in the app's, in order —
/// which pins the sections, the per-command text and the agent footer at once.
/// The exception is the closing line that names what this binary cannot do,
/// which the app has no reason to print. Before this the two screens were
/// unrelated texts: the app's was 100 lines of hand-kept prose that had drifted
/// from the table on `deploy`'s flags, and the open binary's was a bare list
/// with no options and no examples — a regression the moment it ships as `moss`.
#[test]
fn the_help_screens_are_one_text() {
    let app = run(&app_binary(), &["--help"]);
    let cli = run(&cli_binary(), &["--help"]);
    assert_eq!(app.status, Some(0));
    assert_eq!(cli.status, Some(0));
    let (app_version, cli_version) = binary_versions();
    let normalize = |text: &str, bin: &PathBuf, version: &str| {
        let text = without_own_path(text, bin);
        let header = format!("moss {version} —");
        format!("moss <version> —{}", text.strip_prefix(&header).expect("help names its own version"))
    };
    let app_text = normalize(&app.stdout, &app_binary(), &app_version);
    let cli_text = normalize(&cli.stdout, &cli_binary(), &cli_version);

    let app_only_note = "Commands that need the moss app: preview.";
    assert!(
        cli_text.contains(app_only_note),
        "the open binary does not say what it cannot do:\n{cli_text}"
    );
    assert!(
        !app_text.contains(app_only_note),
        "the app binary claims it needs the moss app"
    );

    // Blank lines are not compared: the closing note adds one the app has no
    // reason to print, and a blank matches any blank.
    let mut app_lines = app_text.lines().filter(|l| !l.trim().is_empty());
    for line in cli_text
        .lines()
        .filter(|l| !l.trim().is_empty() && *l != app_only_note)
    {
        assert!(
            app_lines.any(|a| a == line),
            "the open binary's help says something the app's does not, or says \
             it in a different order: {line:?}"
        );
    }

    // `preview` is a window, so only the app advertises it; both answer `edit`.
    assert!(app_text.contains("    preview "), "app help drops preview");
    assert!(!cli_text.contains("    preview "), "the open binary advertises preview, which it refuses");
    assert!(app_text.contains("    edit ") && cli_text.contains("    edit "), "both binaries answer edit");
}

/// `moss compile` was renamed to `moss build`; an old script or a shell history
/// finds the open binary first now, so both have to answer it the same way.
#[test]
fn the_renamed_compile_verb_is_answered_identically() {
    assert_parity(&["compile"]);
    assert_parity(&["compile", "some-folder"]);
}

/// `moss <path>` hands off to moss desktop (test 8 covers the "no app found"
/// wording); what this test alone still covers is the `--serve` suggestion's
/// shape, which depends on whether the path is a folder or a file — `build`
/// takes a folder, so offering the folder's way out for a file would send the
/// reader to a second error.
///
/// `MOSS_DESKTOP_SEARCH_ROOT` (with `HOME` also redirected) points the
/// handoff at an empty directory instead of the real `/Applications` — same
/// seam `desktop_handoff_test.rs` uses. Without it, a Mac with moss desktop
/// actually installed gets a real handoff (exit 0, the installed app spawned)
/// instead of the refusal this test asserts.
#[test]
fn a_bare_path_is_refused_by_name_not_by_usage() {
    let dir = tempfile::tempdir().expect("tempdir");
    let no_desktop = NoDesktopFound::new();
    let env = no_desktop.env_pairs();

    let path = dir.path().to_string_lossy().to_string();
    let out = run_env(&cli_binary(), &[&path], &env);
    assert_eq!(out.status, Some(2), "stderr: {}", out.stderr);
    assert!(out.stderr.contains("--serve"), "a folder was not offered the --serve way out: {}", out.stderr);

    // A file gets no `--serve` suggestion.
    let file = dir.path().join("notes.md");
    std::fs::write(&file, "# notes\n").expect("write");
    let out = run_env(&cli_binary(), &[&file.to_string_lossy()], &env);
    assert_eq!(out.status, Some(2), "stderr: {}", out.stderr);
    assert!(!out.stderr.contains("--serve"), "a file was offered a folder's way out: {}", out.stderr);
}

/// A vault the crossed read-only verbs can be asked about: the basic-site
/// fixture copied out and built once with the app binary (`list` reads a file
/// the build wrote). Both binaries are then asked about the SAME tree, so the
/// comparison is of the verb, not of two builds.
fn built_fixture_vault() -> tempfile::TempDir {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent().and_then(std::path::Path::parent)
        .unwrap()
        .join("apps/desktop/tests/fixtures/basic-site/input");
    let dir = tempfile::tempdir().expect("temp vault");
    copy_dir_recursive(&src, dir.path()).expect("stage the fixture");
    let out = run(&app_binary(), &["build", dir.path().to_str().unwrap(), "--no-plugins"]);
    assert_eq!(out.status, Some(0), "fixture build failed");
    dir
}

/// `list` and `doctor` are the read-only inventory an agent asks for before it
/// acts on a site it did not write. Both bodies live in moss-build; this pins
/// that the open binary dispatches them at all, with the same rows.
#[test]
fn list_and_doctor_answer_identically() {
    let vault = built_fixture_vault();
    let path = vault.path().to_str().unwrap();
    assert_parity(&["list", path]);
    assert_parity(&["list", path, "--json"]);
    assert_parity(&["doctor", "--math", path]);
    assert_parity(&["doctor", path]);
    assert_parity(&["doctor", "--no-such-check"]);
}

/// `agents init` writes the project's agent guidance; each binary writes into
/// its own empty folder and the two files must be the same bytes.
#[test]
fn agents_init_writes_the_same_file_from_both_binaries() {
    let written = |bin: PathBuf| {
        let dir = tempfile::tempdir().expect("temp project");
        // `agents init` refuses a folder with no `.moss/`: it seeds a project's
        // own conventions, not a stranger's.
        std::fs::create_dir(dir.path().join(".moss")).expect("mark the project");
        let out = Command::new(&bin)
            .current_dir(dir.path())
            .args(["agents", "init"])
            .output()
            .expect("run agents init");
        assert!(out.status.success(), "{} agents init failed", bin.display());
        std::fs::read(dir.path().join(".moss/AGENTS.md")).expect("AGENTS.md written")
    };
    assert_eq!(written(app_binary()), written(cli_binary()), "the two binaries wrote different guidance");
}

/// `moss build`'s argv handling, the same shape `deploy`'s is checked in.
///
/// Both binaries read `ops::BuildArgs::parse`, so a usage line either one
/// spelled itself is a divergence. The two cases that are not about spelling:
/// an unknown option must not be SILENTLY IGNORED by either, as it once was, so `moss build site
/// --allow-plugin` (singular) built with plugin consent denied and said
/// nothing; and `build` with a flag and no folder resolved the flag itself as
/// the folder in the app binary while the open one printed usage.
#[test]
fn build_argv_handling_is_identical() {
    // A bare `build` builds the folder it runs in, here this crate's source,
    // so every case names a folder that does not exist: same argument handling,
    // no build.
    assert_parity(&["build", "no-such-folder-here"]);
    assert_parity(&["build", "no-such-folder-here", "--allow-plugins"]);
    assert_parity(&["build", "no-such-folder-here", "--allow-plugin"]);
}

/// `describe` is the contract an agent reads before it writes anything for
/// moss; the body is shared whole, and the one input that is not
/// shared — which binary is answering — is passed in by each caller. Its
/// independently released package version — is checked against each manifest
/// before that one field is removed from the shared contract comparison.
#[test]
fn describe_answers_identically() {
    let (app_version, cli_version) = binary_versions();
    let app = run(&app_binary(), &["describe"]);
    let cli = run(&cli_binary(), &["describe"]);
    assert_eq!(app.status, Some(0));
    assert_eq!(cli.status, Some(0));
    assert_eq!(app.stderr, cli.stderr);
    let normalize = |text: &str, version: &str| {
        let field = format!("  moss_binary_version: {version}\n");
        assert!(text.contains(&field), "describe must name its own version");
        text.replacen(&field, "  moss_binary_version: <version>\n", 1)
    };
    assert_eq!(normalize(&app.stdout, &app_version), normalize(&cli.stdout, &cli_version));
    let app = run(&app_binary(), &["describe", "--json"]);
    let cli = run(&cli_binary(), &["describe", "--json"]);
    assert_eq!(app.status, Some(0));
    assert_eq!(cli.status, Some(0));
    assert_eq!(app.stderr, cli.stderr);
    let normalize_json = |text: &str, version: &str| {
        let mut value: serde_json::Value = serde_json::from_str(text).expect("describe JSON");
        assert_eq!(value["moss_binary_version"], version, "describe JSON must name its own version");
        value.as_object_mut().expect("describe object").remove("moss_binary_version");
        value
    };
    let app_json = normalize_json(&app.stdout, &app_version);
    assert_eq!(app_json, normalize_json(&cli.stdout, &cli_version));
    // Equal-and-empty would pass too: the newest frontmatter key must be in what both agree on.
    let frontmatter = app_json["frontmatter"].as_array().expect("describe JSON has frontmatter");
    assert!(frontmatter.iter().any(|f| f["name"] == "country_map"), "describe --json must list country_map");
    assert_parity(&["describe", "--css", ".moss-hero"]);
    assert_parity(&["describe", "--css"]);
}

/// `moss versions` is shared whole: both binaries
/// dispatch to `deploy::history::cli::run`. Two argument-parse failures are
/// enough to prove the routing without touching a site.
#[test]
fn history_answers_identically() {
    assert_parity(&["versions", "--no-such-flag"]);
    assert_parity(&["versions", "--restore"]); // `--at` missing
}

/// `moss comments` lives in `moss_build::build::features::comment::cli`; both
/// binaries dispatch to it. The usage screen, an unknown subcommand and a
/// folder that does not exist prove the routing without touching a site.
#[test]
fn comments_answers_identically() {
    assert_parity(&["comments"]);
    assert_parity(&["comments", "--help"]);
    assert_parity(&["comments", "no-such-subcommand"]);
    assert_parity(&["comments", "list", "/tmp/moss-parity-nonexistent-comments"]);
}

/// `moss plugin hash` prints the code hash consent is keyed on, so a registry
/// script gets the same answer from either binary.
#[test]
fn plugin_hash_answers_identically() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().join("fixture-plugin");
    std::fs::create_dir_all(&dir).expect("plugin dir");
    std::fs::write(dir.join("manifest.json"), r#"{"name":"fixture-plugin","version":"1.0.0","entry":"main.js"}"#)
        .expect("manifest");
    std::fs::write(dir.join("main.js"), "export default {};\n").expect("entry");
    let dir = dir.to_str().expect("utf-8 path");
    let out = assert_parity_env(&["plugin", "hash", dir], &[]);
    assert_eq!(out.status, Some(0), "stderr: {}", out.stderr);
    assert_parity(&["plugin", "hash", "--json", dir]);
    assert_parity(&["plugin", "hash", "/tmp/moss-parity-nonexistent-plugin"]);
}

/// `env` reads the project's hosting environment: the read, the help, a name
/// with no folder, and a bad name — rejected before anything is written.
#[test]
fn env_reads_and_refuses_bad_input_identically() {
    let vault = built_fixture_vault();
    let path = vault.path().to_str().unwrap();
    assert_parity(&["env", path]);
    assert_parity(&["env"]);
    assert_parity(&["env", "staging"]);
    assert_parity(&["env", "bogus", path]);
}

/// `env` writes through the same door in both binaries:
/// each sets its own copy, the file bytes must agree, and either binary reads
/// back what the other wrote.
#[test]
fn env_write_produces_the_same_config_from_both_binaries() {
    let written = |bin: PathBuf| {
        let dir = tempfile::tempdir().expect("temp project");
        let path = dir.path().to_str().unwrap();
        let out = run(&bin, &["env", "staging", path]);
        assert_eq!(out.status, Some(0), "{}", out.stderr);
        let bytes = std::fs::read_to_string(dir.path().join(".moss/config.toml")).expect("config written");
        (dir, bytes)
    };
    let (app_dir, app_bytes) = written(app_binary());
    let (_cli_dir, cli_bytes) = written(cli_binary());
    assert_eq!(app_bytes, cli_bytes);
    let path = app_dir.path().to_str().unwrap();
    assert_eq!(run(&cli_binary(), &["env", path]).stdout.trim(), "staging");
    assert_parity(&["env", path]);
}

/// `rename` moves an entry and rewrites every reference to it; each binary
/// renames in its own copy of the same small vault, and the two resulting
/// trees must be the same bytes — the rewrite is what is being compared.
#[test]
fn rename_rewrites_the_same_tree_from_both_binaries() {
    let renamed = |bin: PathBuf| {
        let dir = tempfile::tempdir().expect("temp project");
        std::fs::create_dir(dir.path().join(".moss")).expect("mark the project");
        std::fs::write(dir.path().join("target.md"), "# Target\n").unwrap();
        std::fs::write(dir.path().join("other.md"), "See [[target]] and [text](target.md).\n").unwrap();
        let old = dir.path().join("target.md");
        let new = dir.path().join("moved.md");
        let out = Command::new(&bin).args(["rename", old.to_str().unwrap(), new.to_str().unwrap()]).output().expect("run");
        assert!(out.status.success(), "{} rename failed: {}", bin.display(), String::from_utf8_lossy(&out.stderr));
        let mut tree: Vec<(String, String)> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().is_file())
            .map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::read_to_string(e.path()).unwrap()))
            .collect();
        tree.sort();
        tree
    };
    let tree = renamed(app_binary());
    assert!(tree.iter().any(|(name, _)| name == "moved.md"), "{tree:?}");
    assert!(tree.iter().any(|(_, body)| body.contains("[[moved]]")), "{tree:?}");
    assert_eq!(tree, renamed(cli_binary()));
    assert_parity(&["rename"]);
}

/// The verb that IS a window. With no moss desktop installed, the open binary
/// names it rather than printing its usage, and `preview`'s `--serve` way out
/// survives the handoff. (`edit` without the app serves the editor to a
/// browser instead.)
///
/// `HOME`/`MOSS_DESKTOP_SEARCH_ROOT` redirected to empty temp dirs for the
/// same reason as `a_bare_path_is_refused_by_name_not_by_usage`: a Mac with
/// moss desktop actually installed at `/Applications/moss.app` would
/// otherwise hand off for real instead of refusing.
///
/// The verb's own path argument is a temp dir rather than `.`: `hand_off`
/// checks `locate()` before it ever reads that argument, so today it is
/// inert, but a literal `.` is this crate's own directory (a cargo
/// integration test's cwd is the package root) and would stop being inert
/// the moment that check's order changed.
#[test]
fn windowed_verbs_hand_off_or_name_moss_desktop() {
    let no_desktop = NoDesktopFound::new();
    let target = tempfile::tempdir().expect("tempdir");
    let target_path = target.path().to_string_lossy().into_owned();
    let mut cmd = Command::new(cli_binary());
    cmd.args(["preview", &target_path]);
    let out = no_desktop.apply(&mut cmd).output().expect("run");
    assert_eq!(out.status.code(), Some(2), "`moss-cli preview` must refuse");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("moss desktop"), "{stderr}");
    assert!(stderr.contains("build <folder_path> --serve"), "{stderr}");
}

/// The app binary IS moss desktop, so `moss desktop install` is a one-line
/// no-op rather than the open binary's platform/terminal-gated flow — this is
/// NOT `the_help_screens_are_one_text`, which cannot see this arm at all: the
/// app's help renders every table entry whether the app answers it or not
/// (`run_mode.rs::print_help`'s `&|_| true`).
#[test]
fn the_app_binary_answers_desktop() {
    let out = Command::new(app_binary()).args(["desktop", "install"]).output().expect("run");
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("this is moss desktop"), "{stdout}");
    assert!(!stdout.contains("Usage"), "{stdout}");
    assert!(!stdout.contains("Unknown command"), "{stdout}");
}

/// The hosting service's answers for a domain registered elsewhere: listed as
/// external, with the edge records it wants the owner to type at the registrar.
const SPARE_OWNED: &str = r#"{"domains":[{"host":"spare.example","source":"external","assigned_to":{"id":"parity-site"}}]}"#;
const SPARE_CDN: &str = r#"{"cdn_status":"pending_dcv","records":[
 {"type":"CNAME","subdomain":"www","value":"sites.mosspub.com"},
 {"type":"CNAME","subdomain":"_acme-challenge.www","value":"www.spare.example.dcv.example.net"},
 {"type":"TXT","subdomain":"_cf-custom-hostname.www","value":"owner-token-123"}]}"#;

/// A vault the domain verb can authenticate from: an identity to sign with and
/// a `site_id` to name. Both are read straight off disk by the crossed code, so
/// neither binary needs the app to have run.
fn vault_with_identity(site_id: &str) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().expect("tempdir");
    let identity = moss_build::identity::keypair::Identity::generate().expect("generate identity");
    identity.save(tmp.path()).expect("save identity");
    std::fs::write(
        tmp.path().join(".moss").join("state.toml"),
        format!("[deployment]\nsite_id = \"{site_id}\"\n"),
    )
    .expect("write state.toml");
    tmp
}

/// `moss domain`'s argv handling: help, usage and the precondition failures.
/// None of these reach the network, so they pin the parser alone — which is
/// the thing that can drift between two binaries calling one body.
#[test]
fn domain_argv_handling_is_identical() {
    assert_parity(&["domain"]);
    assert_parity(&["domain", "--help"]);
    assert_parity(&["domain", "help"]);
    assert_parity(&["domain", "bogus"]);
    assert_parity(&["domain", "list"]);
    assert_parity(&["domain", "link"]);
    assert_parity(&["domain", "link", "/tmp/moss-parity-nonexistent-xyz"]);
    assert_parity(&[
        "domain",
        "list",
        "/tmp/moss-parity-nonexistent-xyz",
    ]);
}

/// The two HTTP calls, against one `mockito` server both binaries are pointed
/// at. The mocks pin the path, the body and the `Authorization` header, so a
/// client that signs with the wrong key or posts the wrong shape gets no
/// response rather than a green test. `get_assignable_domains` had no test
/// anywhere before this one.
#[test]
fn domain_list_and_link_answer_identically_over_http() {
    let vault = vault_with_identity("parity-site");
    let path = vault.path().to_str().expect("utf-8 path");

    let mut server = mockito::Server::new();
    let url = server.url();

    // The header is `Nostr <base64 of {pubkey,timestamp,signature}>`, minted
    // per call over the request path, so it cannot be pinned literally. Pinning
    // its shape is enough here: an unsigned request fails to match, which is
    // what proves the crossed client still reaches `.moss/identity/`. That the
    // signature is over the right key is `seta::signing`'s own unit tests.
    let signed = mockito::Matcher::Regex("^Nostr [A-Za-z0-9+/]+=*$".to_string());

    let listed = server
        .mock("GET", "/api/domains/owned")
        .match_header("authorization", signed.clone())
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(
            r#"{"domains":[
                 {"host":"example.com","source":"purchased","assigned_to":{"id":"parity-site"}},
                 {"host":"spare.example","source":"external","assigned_to":null}
               ]}"#,
        )
        .expect(2)
        .create();

    let out = assert_parity_env(&["domain", "list", path], &[("MOSS_SETA_URL", url.as_str())]);
    listed.assert();
    assert_eq!(out.status, Some(0), "a served list exits 0: {}", out.stderr);
    // The one piece of logic in `cmd_list`: the row whose assignment matches
    // this vault's own site_id is flagged, the other is not.
    assert!(
        out.stdout.contains("example.com\tpurchased\tparity-site\t*"),
        "the row assigned to this site must be flagged:\n{}",
        out.stdout
    );
    assert!(
        out.stdout.contains("spare.example\texternal\t-\t\n"),
        "an unassigned row shows `-` and no flag:\n{}",
        out.stdout
    );

    // Linking a domain registered elsewhere is four calls per binary: the apex,
    // the account listing that says who runs its DNS, the edge records (already
    // there, so no second start), then www, which the apex redirects to.
    let apex = server
        .mock("POST", "/api/sites/parity-site/domains")
        .match_header("authorization", signed.clone())
        .match_body(mockito::Matcher::JsonString(r#"{"domain":"spare.example"}"#.to_string()))
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body("{}")
        .expect(2)
        .create();
    let owned = server
        .mock("GET", "/api/domains/owned")
        .match_header("authorization", signed.clone())
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(SPARE_OWNED)
        .expect(2)
        .create();
    let cdn = server
        .mock("GET", "/api/domains/spare.example/cdn")
        .match_header("authorization", signed.clone())
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(SPARE_CDN)
        .expect(2)
        .create();
    let restart = server.mock("POST", "/api/domains/spare.example/cdn").expect(0).create();
    let www = server
        .mock("POST", "/api/sites/parity-site/domains")
        .match_header("authorization", signed)
        .match_body(mockito::Matcher::JsonString(r#"{"domain":"www.spare.example"}"#.to_string()))
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body("{}")
        .expect(2)
        .create();

    let out = assert_parity_env(
        &["domain", "link", path, "spare.example"],
        &[("MOSS_SETA_URL", url.as_str())],
    );
    apex.assert();
    owned.assert();
    cdn.assert();
    restart.assert();
    www.assert();
    assert_eq!(out.status, Some(0), "a served link exits 0: {}", out.stderr);
    for expected in ["Linked spare.example and www.spare.example", "sites.mosspub.com", "owner-token-123"] {
        assert!(out.stdout.contains(expected), "stdout lacks {expected:?}:\n{}", out.stdout);
    }
}

/// A domain linked from the CLI must be recorded as `[site].url` — the
/// bug this whole file exists to fix. Both binaries write it, through the
/// same door (`set_domain_in_config`) `save_domain_selection` uses.
#[test]
fn domain_link_records_the_domain_in_config_toml() {
    let write_and_read_back = |bin: PathBuf| {
        let vault = vault_with_identity("parity-site");
        let path = vault.path().to_str().expect("utf-8 path").to_string();

        let mut server = mockito::Server::new();
        let url = server.url();
        server
            .mock("POST", "/api/sites/parity-site/domains")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body("{}")
            .create();
        server
            .mock("GET", "/api/domains/owned")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(SPARE_OWNED)
            .create();
        server
            .mock("GET", "/api/domains/spare.example/cdn")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(SPARE_CDN)
            .create();

        let out = run_env(&bin, &["domain", "link", path.as_str(), "spare.example"], &[("MOSS_SETA_URL", url.as_str())]);
        assert_eq!(out.status, Some(0), "{}", out.stderr);

        let config = std::fs::read_to_string(vault.path().join(".moss/config.toml"))
            .expect("config.toml written by cmd_link");
        (vault, config)
    };

    let (_app_vault, app_config) = write_and_read_back(app_binary());
    let (_cli_vault, cli_config) = write_and_read_back(cli_binary());

    for (bin_name, config) in [("moss", &app_config), ("moss-cli", &cli_config)] {
        let parsed: toml::Value = config.parse().expect("config.toml is valid TOML");
        assert_eq!(
            parsed
                .get("site")
                .and_then(|s| s.get("url"))
                .and_then(|d| d.as_str()),
            Some("https://spare.example/"),
            "{bin_name} must record the linked domain as [site].url:\n{config}"
        );
    }
}

/// A link whose follow-up calls fail after the apex was linked keeps what it
/// did: the domain stays recorded as `[site].url`, the exit is the service
/// error (2), and the message says a re-run is safe because every step reuses
/// what already exists.
#[test]
fn domain_link_keeps_the_domain_when_a_follow_up_call_fails() {
    let run_link = |bin: PathBuf| {
        let vault = vault_with_identity("parity-site");
        let path = vault.path().to_str().expect("utf-8 path").to_string();

        let mut server = mockito::Server::new();
        let url = server.url();
        // Only the link endpoint is mocked; the account listing that follows
        // it gets mockito's default not-found response.
        server
            .mock("POST", "/api/sites/parity-site/domains")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body("{}")
            .create();

        let out = run_env(&bin, &["domain", "link", path.as_str(), "spare.example"], &[("MOSS_SETA_URL", url.as_str())]);
        assert_eq!(out.status, Some(2), "a failed follow-up is a service error: {}", out.stderr);
        assert!(out.stderr.contains("Re-running the same command is safe"), "{}", out.stderr);

        let config = std::fs::read_to_string(vault.path().join(".moss/config.toml"))
            .expect("config.toml written by cmd_link");
        assert!(
            config.contains("url = \"https://spare.example/\""),
            "the domain must still be recorded:\n{config}"
        );
    };

    run_link(app_binary());
    run_link(cli_binary());
}

/// A seta that refuses must refuse the same way in both binaries: exit 2, and
/// the server's own sentence rather than either binary's paraphrase.
#[test]
fn a_seta_error_surfaces_identically() {
    let vault = vault_with_identity("parity-site");
    let path = vault.path().to_str().expect("utf-8 path");

    let mut server = mockito::Server::new();
    let url = server.url();
    let refused = server
        .mock("GET", "/api/domains/owned")
        .with_status(403)
        .with_header("content-type", "application/json")
        .with_body(r#"{"error":"not your account"}"#)
        .expect(2)
        .create();

    let out = assert_parity_env(&["domain", "list", path], &[("MOSS_SETA_URL", url.as_str())]);
    refused.assert();
    assert_eq!(out.status, Some(2), "a seta refusal is exit 2: {}", out.stderr);
    assert!(
        out.stderr.contains("not your account"),
        "the server's own sentence must reach the terminal, not a paraphrase:\n{}",
        out.stderr
    );
}

/// Every file `moss import` wrote into `dir`, as `(relative path, bytes)`,
/// sorted — the whole tree, so a file one binary writes and the other does
/// not is a difference rather than an unread extra.
fn tree_snapshot(dir: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &std::path::Path, at: &std::path::Path, out: &mut Vec<(String, Vec<u8>)>) {
        let mut entries: Vec<_> = std::fs::read_dir(at)
            .unwrap_or_else(|e| panic!("read_dir {}: {e}", at.display()))
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                let rel = p.strip_prefix(root).expect("under root").to_string_lossy().into_owned();
                out.push((rel, std::fs::read(&p).expect("read imported file")));
            }
        }
    }
    let mut out = vec![];
    walk(dir, dir, &mut out);
    out
}

/// Import `source` with each binary into its own empty folder, and require the
/// two folders to be byte-identical.
///
/// The output path is per-binary because a second import into one folder takes
/// the collision suffix and would compare a ` 2` file
/// against a plain one. That path appears in the "Done: … imported into <dir>"
/// line, so stderr is compared with each binary's own directory masked out.
fn assert_import_parity(source: &str, extra_args: &[&str]) -> Vec<(String, Vec<u8>)> {
    let app_out = tempfile::tempdir().expect("tempdir");
    let cli_out = tempfile::tempdir().expect("tempdir");

    let run_one = |bin: &PathBuf, out_dir: &std::path::Path| {
        let mut args: Vec<&str> = vec!["import"];
        args.extend_from_slice(extra_args);
        let out_str = out_dir.to_str().expect("utf-8 path");
        args.push(source);
        args.push(out_str);
        // The fixtures serve from 127.0.0.1, which an import refuses; the
        // debug-only switch lets these test binaries reach it.
        let o = run_env(bin, &args, &[("MOSS_IMPORT_ALLOW_LOOPBACK", "1")]);
        let stderr = o.stderr.replace(out_str, "<OUT>");
        (o.status, o.stdout, stderr)
    };

    let (app_status, app_stdout, app_stderr) = run_one(&app_binary(), app_out.path());
    let (cli_status, cli_stdout, cli_stderr) = run_one(&cli_binary(), cli_out.path());

    assert_eq!(app_status, cli_status, "exit codes differ importing {source}");
    assert_eq!(app_stdout, cli_stdout, "stdout differs importing {source}");
    assert_eq!(app_stderr, cli_stderr, "stderr differs importing {source}");
    assert_eq!(
        tree_snapshot(app_out.path()),
        tree_snapshot(cli_out.path()),
        "the two binaries wrote different bytes importing {source}"
    );
    let written = tree_snapshot(app_out.path());
    assert!(
        !written.is_empty(),
        "the import wrote nothing, so the comparison proved nothing"
    );
    written
}

#[test]
fn import_argv_handling_is_identical() {
    assert_parity(&["import"]);
    assert_parity(&["import", "--help"]);
    assert_parity(&["import", "--bogus-flag", "https://example.com/"]);
    assert_parity(&["import", "--list", "/tmp/moss-parity-nonexistent-list.txt"]);
    assert_parity(&["import", "/tmp/moss-parity-nonexistent-page.html"]);
}

/// The local-file arm: no network, so this is the arm that can compare bytes.
/// A saved `.html` page and a `.mhtml` web archive take different branches of
/// `import_local_file` — the archive carries an embedded image and a source
/// URL, the plain page carries neither.
#[test]
fn a_local_page_imports_to_identical_bytes() {
    let src = tempfile::tempdir().expect("tempdir");

    let html = src.path().join("page.html");
    std::fs::write(
        &html,
        "<html><head><title>A Saved Page</title></head><body>\
         <article><h1>A Saved Page</h1><p>Two sentences of body text, so the \
         extractor has something to keep. And a second one.</p></article>\
         </body></html>",
    )
    .expect("write fixture");
    assert_import_parity(html.to_str().expect("utf-8 path"), &[]);

    let mhtml = src.path().join("archive.mhtml");
    std::fs::write(&mhtml, MHTML_FIXTURE).expect("write fixture");
    assert_import_parity(mhtml.to_str().expect("utf-8 path"), &[]);
}

/// The remote arm, against one `mockito` server both binaries fetch from. The
/// pipeline had no test at this altitude in either binary before this one.
#[test]
fn a_fetched_page_imports_to_identical_bytes() {
    let mut server = mockito::Server::new();
    let url = server.url();
    let (app_version, cli_version) = binary_versions();
    let mut versions = vec![app_version, cli_version];
    versions.sort();
    versions.dedup();
    let pages: Vec<_> = versions.iter().map(|version| server
        .mock("GET", "/post/")
        // The whole User-Agent must carry the running binary's declared
        // package version, not
        // moss-build's — the importer's UA was a compile-time `concat!` until
        // it crossed, and moss-build is on a different version line. A
        // moss-build unit test cannot see this: `app_version()`'s debug
        // fallback returns moss-build's own number, so the assertion would
        // pass vacuously. Here both binaries are real and seeded.
        .match_header(
            "user-agent",
            format!("moss-import/{version} (+https://moss.pub)").as_str(),
        )
        .with_status(200)
        .with_header("content-type", "text/html; charset=utf-8")
        .with_body(
            "<html><head><title>A Fetched Page</title>\
             <meta name=\"author\" content=\"Someone\"></head><body>\
             <article><h1>A Fetched Page</h1><p>Two sentences of body text, so \
             the extractor has something to keep. And a second one.</p></article>\
             </body></html>",
        )
        .expect(if versions.len() == 1 { 2 } else { 1 })
        .create()).collect();

    let written = assert_import_parity(&format!("{url}/post/"), &[]);
    for page in pages { page.assert(); }
    // Equality alone would stay green if extraction regressed: both binaries
    // would write the same `render_error_markdown` placeholder.
    assert!(
        written.iter().any(|(name, bytes)| name.ends_with(".md")
            && String::from_utf8_lossy(bytes).contains("Two sentences of body text")),
        "no imported note carried the page's body: {:?}",
        written.iter().map(|(n, _)| n).collect::<Vec<_>>()
    );
}

/// An MHTML web archive: one HTML part plus one 1×1 PNG the note references,
/// with a `Snapshot-Content-Location` the importer reads as the source URL.
const MHTML_FIXTURE: &str = "From: <Saved by moss>\r
Snapshot-Content-Location: https://example.com/archived/\r
Subject: An Archived Page\r
MIME-Version: 1.0\r
Content-Type: multipart/related; boundary=\"----BOUNDARY\"; type=\"text/html\"\r
\r
------BOUNDARY\r
Content-Type: text/html\r
Content-Transfer-Encoding: quoted-printable\r
Content-Location: https://example.com/archived/\r
\r
<html><head><title>An Archived Page</title></head><body><article><h1>An Arch=\r
ived Page</h1><p>Two sentences of body text, so the extractor has something =\r
to keep. And a second one.</p><img src=3D\"https://example.com/pixel.png\"></a=\r
rticle></body></html>\r
------BOUNDARY\r
Content-Type: image/png\r
Content-Transfer-Encoding: base64\r
Content-Location: https://example.com/pixel.png\r
\r
iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmM\r
IQAAAABJRU5ErkJggg==\r
------BOUNDARY--\r
";

/// `moss publish`'s argv handling. Both binaries render the usage line from
/// `cli::commands::help_for("publish")`, and before that both spelled their own
/// copy — the app's named `--site-id`, the open binary's did not, and nothing
/// would have noticed.
///
/// The three cases below the help line are the parser itself, which both
/// binaries now read from `cli::deploy::DeployArgs::parse`: a flag with no
/// folder, an option neither accepts, and a second folder. Before that the app
/// scanned argv for the two `--name=` prefixes and ignored everything else, so
/// `moss publish site --allow-plugin` (singular) published without the consent
/// the user meant to give while the open binary refused the typo.
#[test]
fn deploy_argv_handling_is_identical() {
    for word in ["publish", "deploy"] {
        assert_parity(&[word]);
        assert_parity(&[word, "--help"]);
        assert_parity(&[word, "--allow-plugins"]);
        assert_parity(&[word, "no-such-folder-here", "--allow-plugin"]);
        assert_parity(&[word, "no-such-folder-here", "another-folder"]);
    }
}

/// A refusal produced by the publish path rather than by the parser.
///
/// The app's publish does not run inside `tauri::Builder`: `startup::headless::
/// intercept` takes EVERY deploy route before the builder — the moss-hosted,
/// prebuilt and plugin ones — through the
/// same `cli::deploy::publish` the open binary calls, so a real refusal,
/// produced by the publish path rather than by the parser, is byte-comparable.
///
/// This one stops at the `site_id` read with no network and no window, which is
/// what keeps it runnable in CI. `--site-id` is on it deliberately: the app
/// used to silently ignore the flag unless `moss env` had been run, and
/// the open binary refused it outright. Both now mean the same thing, and this
/// is where that stays true.
#[test]
fn a_publish_that_needs_setup_refuses_identically() {
    let tmp = tempfile::tempdir().expect("tempdir");
    std::fs::write(tmp.path().join("index.md"), "---\ntitle: Home\n---\n\nHi.\n")
        .expect("write index.md");
    let folder = tmp.path().to_str().expect("utf-8");
    // Pointed at a closed port, and that is a safety property rather than a
    // detail. The refusal both binaries print is produced by the gate on
    // registration — no top-level `environment` in `.moss/config.toml`, so no
    // site is minted — and a site
    // ID at seta cannot be un-minted. If that gate ever regresses, this test
    // must fail with a connection error rather than register a real production
    // site named after a temp directory, twice, on every CI run.
    let offline: &[(&str, &str)] = &[("MOSS_SETA_URL", "http://127.0.0.1:1")];
    assert_parity_env(&["publish", folder], offline);
    assert_parity_env(&["publish", folder, "--site-id=whatever"], offline);
    // `--allow-plugins` is accepted by both and changes only the admission
    // verdict installed before the build; this folder carries no
    // plugin, so what it must not change is anything else about the refusal.
    assert_parity_env(&["publish", folder, "--allow-plugins"], offline);
}

/// The refusal a typo gets, which is the one a user hits most and the one the
/// app resolves before printing. `RunMode` absolutizes the folder at parse
/// time, so without `folder_arg` the app would name a path the user never
/// wrote while the open binary echoed the typo back.
#[test]
fn a_folder_that_does_not_exist_is_named_the_way_it_was_typed() {
    assert_parity(&["publish", "no-such-folder-here"]);
}

/// A folder that never said where it should live.
///
/// The open binary builds then publishes (`deploy::push::run_hosted_deploy`),
/// and registration happens from the terminal, so `moss env` then `moss publish`
/// publishes a brand-new site. A folder with no environment is
/// told how to name one rather than told to go and use a different program —
/// and moss will not mint an irreversible production site for a folder that
/// never asked for one.
///
/// This case stops before the build, at the `site_id` read, which is what
/// keeps it offline. The route past it is proved where it can be: the
/// capture-the-manifest seam has its own unit test in `deploy/one_shot.rs`,
/// and the publish body's own suite is unchanged by which binary calls it.
#[test]
fn a_hosted_folder_with_no_site_is_told_to_register_it() {
    let tmp = tempfile::tempdir().expect("tempdir");
    std::fs::write(tmp.path().join("index.md"), "---\ntitle: Home\n---\n\nHi.\n")
        .expect("write index.md");
    let out = Command::new(cli_binary())
        .args(["publish", tmp.path().to_str().expect("utf-8")])
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("no site yet") && stderr.contains("moss env"), "{stderr}");
    assert!(
        !stderr.contains("needs the moss app"),
        "the open binary builds this folder now; only registering a site needs the app: {stderr}"
    );
}

/// A folder that names a prebuilt directory but has no `site_id` cannot
/// publish, and must say which of the two is missing. Sharing `run_prebuilt_deploy`
/// with the app is what makes that ordering one decision rather than two: the
/// driver resolves the directory first, so "no site yet" can only be reached by
/// a folder whose directory is real.
#[test]
fn a_prebuilt_folder_with_no_site_is_told_to_register_it() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let site = tmp.path().join("_site");
    std::fs::create_dir_all(&site).expect("mkdir");
    std::fs::write(site.join("index.html"), "<h1>hi</h1>").expect("write");
    let out = Command::new(cli_binary())
        .args(["publish", tmp.path().to_str().expect("utf-8"), "--prebuilt=_site"])
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("no site yet") && stderr.contains("moss env"), "{stderr}");
}
