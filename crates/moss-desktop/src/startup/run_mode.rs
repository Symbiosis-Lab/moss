//! CLI run-mode dispatch.
//!
//! Parses `std::env::args()` and resolves which [`RunMode`] the binary should run in.
//! Called from `main()` before any Tauri runtime is started.

/// Execution mode for the Tauri application.
///
/// Both GUI and CLI modes go through the unified `run()` function,
/// maximizing code sharing and ensuring CLI tests cover GUI code paths.
#[derive(Debug)]
pub enum RunMode {
    /// Full GUI with tray, windows, deep-links
    GUI,
    /// Headless CLI — Tauri runtime for plugins, but no GUI elements.
    /// Exits after build completes.
    CLI {
        folder_path: String,
        /// Everything after the folder, parsed once for both binaries in
        /// `moss_build::ops::BuildArgs` — this parser holds no build policy of
        /// its own.
        flags: moss_build::ops::BuildFlags,
    },
    /// Deploy mode — build and then run deploy hook.
    Deploy {
        folder_path: String,
        /// The folder exactly as the user typed it, kept for error messages.
        /// A "folder does not exist" that names a resolved absolute path names
        /// something the user never wrote — and the open binary, which never
        /// resolves before printing, would then say something different for the
        /// same typo. `deploy_argv_handling_is_identical` is the gate.
        folder_arg: String,
        /// Everything after the folder, parsed once for both binaries in
        /// `moss_build::cli::deploy` — this parser holds no deploy policy of
        /// its own, exactly as [`RunMode::CLI`] holds no build policy.
        flags: moss_build::cli::deploy::DeployFlags,
    },
    /// Preview mode — opens a GUI window for preview (useful for MCP-assisted development).
    /// Accepts both folder paths and file paths (.md/.markdown).
    /// For files, resolves to project root and navigates to the file's page.
    Preview {
        folder_path: String,
        target_file: Option<String>,
    },
    /// Edit mode — opens the GUI like Preview, then opens the target file
    /// directly in the editor (action panel), bypassing launcher + native
    /// picker. The scriptable entrypoint for agent-driven editor automation
    /// `target_file` is project-root-relative.
    Edit {
        folder_path: String,
        target_file: Option<String>,
    },
    /// Document mode — a `.md` file opened directly by the operating system,
    /// or a loose file passed to `moss edit`. Opens the editor and
    /// nothing else: no preview, no build, no server, no file watcher, and
    /// nothing written into the file's folder.
    ///
    /// Distinct from [`RunMode::Edit`], which is the explicit preview-backed
    /// editor workflow for a file that belongs to a site.
    Document {
        /// Absolute path to the file itself. There is no folder_path because
        /// there is no project, and the containing folder must
        /// not be promoted to one.
        file_path: String,
    },
}

/// Parse CLI arguments and return the appropriate [`RunMode`].
///
/// Returns `None` for `--help`/`-h` (help was already printed) or an
/// unrecognised argument that should fall through to printing help and
/// exiting with code 1.
///
/// # CLI grammar
///
/// ```text
/// moss                                      → GUI
/// moss build <folder> [flags…]              → CLI
/// moss publish <folder> [--prebuilt=<dir>] [--site-id=<name>] [--allow-plugins] → Deploy
/// moss preview <path>                       → Preview
/// moss edit <path>                          → Edit
/// moss <verb> …                            → moss_build::cli::commands::verb (exits directly)
/// moss --help | -h                          → prints help, exits 0
/// moss <subcommand> --help | -h             → prints that command's usage, exits 0
/// moss moss://…                             → GUI (deep-link handled inside run())
/// moss compile …                            → exits 2 with migration hint
/// moss <unknown>                            → exits 1 with help
/// ```
pub fn dispatch(args: &[String]) -> Option<RunMode> {
    if args.len() <= 1 {
        return Some(RunMode::GUI);
    }

    let typed = args[1].as_str();
    moss_build::cli::commands::note_retired_name(typed);

    // `moss <subcommand> --help` before anything reads a positional argument.
    // Without this, the flag lands in the folder/path slot and comes back as
    // `Folder does not exist: …/--help` — which sends the reader to check their
    // path instead of their flag. `commands::help_for` declines for the
    // subcommands that already answer `--help` better than a table can.
    if asks_help(args) {
        if let Some(text) = moss_build::cli::commands::help_for(&args[1]) {
            println!("{}", text);
            std::process::exit(0);
        }
    }

    match moss_build::cli::commands::canonical(typed) {
        "build" => {
            // Folder, flags and every refusal from the one parser both
            // binaries read — including the usage: positional argv checks
            // would take `moss build --allow-plugins`'s flag for the folder slot
            // and build a directory named `--allow-plugins`.
            let parsed = match moss_build::ops::BuildArgs::parse(&args[2..]) {
                Ok(parsed) => parsed,
                Err(message) => {
                    eprintln!("{}", message);
                    std::process::exit(1);
                }
            };
            // Resolve `.`/relative args to an absolute path: the root's NAME drives
            // self-named home detection and the site name, and
            // `Path::new(".").file_name()` is None. `vault::paths` owns that decision.
            let folder_path =
                crate::vault::paths::VaultRoot::resolve(&parsed.folder).into_path_string();
            Some(RunMode::CLI { folder_path, flags: parsed.flags })
        }

        "publish" => {
            // Folder, flags and every refusal from the one parser both
            // binaries read: a usage error the app spelled itself is a
            // divergence `deploy_argv_handling_is_identical` would report as a
            // deploy problem.
            let parsed = match moss_build::cli::deploy::DeployArgs::parse(&args[2..]) {
                Ok(parsed) => parsed,
                Err(message) => {
                    eprintln!("{}", message);
                    std::process::exit(1);
                }
            };
            // Same resolution as `build` — deploy reads the built site and site
            // identity from this root, so `.` must name the real directory.
            let folder_path =
                crate::vault::paths::VaultRoot::resolve(&parsed.folder).into_path_string();
            Some(RunMode::Deploy {
                folder_path,
                folder_arg: parsed.folder,
                flags: parsed.flags,
            })
        }

        "preview" => {
            if args.len() < 3 {
                eprintln!("Usage: moss preview <path>");
                eprintln!("  <path> can be a folder or a .md/.markdown file");
                std::process::exit(1);
            }
            // Warn instead of silently ignoring --watch.
            // The preview window starts file watching automatically — --watch
            // is not needed and has no additional effect.
            if args.contains(&"--watch".to_string()) {
                eprintln!("Warning: --watch has no effect for moss preview (preview rebuilds automatically on file change)");
            }
            // `vault::paths` absolutizes AND resolves: a bare `cwd.join()` left
            // `/x/blog/..` intact, whose `file_name()` is None and whose `.moss/` walk
            // re-descends into the folder the user asked to leave.
            let path = std::path::PathBuf::from(&args[2]);
            match crate::vault::paths::VaultTarget::resolve(&path) {
                Ok(t) => Some(RunMode::Preview {
                    folder_path: t.root.into_path_string(),
                    target_file: t.target_file,
                }),
                Err(e) => {
                    eprintln!("Error: {}", e);
                    std::process::exit(1);
                }
            }
        }

        "edit" => {
            // Same path resolution as `preview`, but resolves to Edit mode so
            // run() opens the target directly in the editor after the preview
            // mounts. The scriptable entrypoint for agent-driven automation.
            if args.len() < 3 {
                eprintln!("Usage: moss edit <path>");
                eprintln!("  <path> can be a folder or a .md/.markdown file");
                std::process::exit(1);
            }
            // `vault::paths` absolutizes AND resolves: a bare `cwd.join()` left
            // `/x/blog/..` intact, whose `file_name()` is None and whose `.moss/` walk
            // re-descends into the folder the user asked to leave.
            let path = std::path::PathBuf::from(&args[2]);
            match crate::vault::paths::VaultTarget::resolve(&path) {
                Ok(t) => Some(edit_or_document(t)),
                Err(e) => {
                    eprintln!("Error: {}", e);
                    std::process::exit(1);
                }
            }
        }

        // This binary IS moss desktop, so there is nothing to install — one
        // line satisfies `the_app_binary_answers_desktop` and keeps the help
        // screens one text (`the_help_screens_are_one_text` requires every
        // verb the CLI advertises to appear in the app's help, which
        // `top_level_help`'s `answers` closure only does for a verb the app
        // answers).
        "desktop" => {
            println!("this is moss desktop");
            std::process::exit(0);
        }

        cmd if moss_build::cli::commands::verb(cmd).is_some() => {
            let run = moss_build::cli::commands::verb(cmd).expect("guarded by is_some");
            // The app's log sink never starts for a verb that exits here.
            crate::build::cli_output::install_headless_logger();
            std::process::exit(run(&args[2..]));
        }

        "--help" | "-h" => {
            print_help();
            std::process::exit(0);
        }

        "--version" | "-V" => {
            // Every other CLI has this, and scripts reach for it before
            // anything else — including CI's own "did the exec bit survive the
            // artifact round trip" smoke check. Without it the arg fell to the
            // Unknown-command arm, printing the whole help screen and exiting 1.
            println!("moss {}", env!("CARGO_PKG_VERSION"));
            std::process::exit(0);
        }

        other => {
            if other.starts_with("moss://") {
                // Let GUI mode handle deep links
                Some(RunMode::GUI)
            } else if other == "compile" {
                // Soft hint for users with shell history / docs still saying
                // `moss compile`; shared so the open binary says it too.
                eprintln!(
                    "{}",
                    moss_build::cli::commands::renamed_compile_hint(
                        args.get(2).map(|s| s.as_str())
                    )
                );
                std::process::exit(2);
            } else if let Some(mode) = bare_path_mode(other) {
                // A bare path, not a subcommand: `moss notes.md`. This is the
                // entry point every file association funnels into — Windows
                // registry verbs and Linux `.desktop` %f pass the path as argv,
                // and the macOS AppleEvent handler resolves to the same modes.
                // Keeping it here means the routing is exercised by `moss
                // <file>` on any platform rather than only through Finder.
                Some(mode)
            } else {
                eprintln!("Unknown command: {}", other);
                print_help();
                std::process::exit(1);
            }
        }
    }
}

/// Route a resolved target to the mode that matches what it IS.
///
/// A loose file — one with no `.moss/` ancestor — gets [`RunMode::Document`]
/// when the explicit `moss edit` workflow resolves it: editor only, no build.
/// Anything else keeps [`RunMode::Edit`], which mounts the site's preview
/// alongside.
///
/// The explicit `moss edit <path>` decision lives here rather than at each
/// call site, so cold and forwarded `edit` commands cannot drift apart. Bare
/// file associations intentionally use editor-only [`RunMode::Document`] for
/// every vault, while bare folders remain preview opens.
pub fn edit_or_document(t: crate::vault::paths::VaultTarget) -> RunMode {
    if t.is_loose_document() {
        // `target_file` is Some for a loose document by construction — that is
        // half of what `is_loose_document` asserts — so this join is total.
        let file =
            std::path::Path::new(t.root.path()).join(t.target_file.as_deref().unwrap_or_default());
        RunMode::Document {
            file_path: file.to_string_lossy().into_owned(),
        }
    } else {
        RunMode::Edit {
            folder_path: t.root.into_path_string(),
            target_file: t.target_file,
        }
    }
}

/// Interpret a bare argument as a path, for file associations and
/// `moss <path>`. Returns `None` when it does not name something on disk, so
/// the caller can still report it as an unknown command.
///
/// A bare file always routes to [`RunMode::Document`]; a FOLDER routes to
/// [`RunMode::Preview`]. Choosing a folder is a statement of intent about a
/// site, so it builds; opening a file through the operating system's default
/// app is not, so it opens the editor only. The explicit `moss edit` command
/// still uses [`edit_or_document`] because it is the preview-backed workflow.
/// Shared by cold start (below) and the already-running instance
/// (`startup::deep_link::handle_single_instance_args`), so a file association
/// cannot mean one thing on the first double-click and something else on the
/// second. `path` must already be absolute — the forwarded case resolves
/// against the *originating* shell's cwd, not this process's.
///
/// `Ok(None)` — not something on disk. `Err` — it exists but moss cannot open
/// it (a `.txt`, a binary).
pub fn bare_path_target(path: &std::path::Path) -> Result<Option<RunMode>, String> {
    if !path.exists() {
        return Ok(None);
    }
    if path.is_dir() {
        let folder = crate::vault::paths::VaultRoot::resolve(path).into_path_string();
        return Ok(Some(RunMode::Preview {
            folder_path: folder,
            target_file: None,
        }));
    }
    crate::vault::paths::VaultTarget::resolve(path)
        .map(|_| {
            Some(RunMode::Document {
                file_path: path.to_string_lossy().into_owned(),
            })
        })
        .map_err(|e| e.to_string())
}

/// What dropping `paths` on the launcher would do, as the launcher says it
/// before the drop lands. The drop itself acts on the same answer
/// (`launcher_commands::launcher_open_drop`), so the two cannot disagree.
#[derive(serde::Serialize, serde::Deserialize, specta::Type, Clone, Debug, PartialEq)]
#[serde(tag = "kind")]
pub enum DropVerdict {
    /// A folder that is a site.
    Site { name: String, location: String },
    /// A folder inside a site: the site opens.
    InsideSite { site: String, folder: String },
    /// A folder that is not a site yet: opening it makes it one.
    NewSite { name: String },
    /// A Markdown file, opened on its own in the editor.
    Document { name: String },
    /// A Markdown file belonging to the site that is open: opened in it.
    DocumentInOpenSite { name: String, site: String },
    Unsupported { name: String },
    Several { count: u32 },
}

/// The site `path` belongs to: itself when it holds `.moss/`, else the nearest
/// ancestor that does. Never the home folder, whose `.moss/` is moss's own
/// cache. A path that does not exist yet is looked up from its parent.
pub fn site_root_of(path: &std::path::Path, home: &std::path::Path) -> Option<std::path::PathBuf> {
    let cwd = std::env::current_dir().unwrap_or_default();
    crate::vault::paths::VaultRoot::find_containing_below(path, &cwd, Some(home))
        .map(|root| root.path().to_path_buf())
}

fn display_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// Whether a Markdown file belongs to the open site, so it opens in that
/// site's editor rather than on its own. The drop overlay and the open itself
/// both ask this.
pub fn in_site(path: &std::path::Path, site: &std::path::Path) -> bool {
    path.starts_with(site)
}

/// Classify a drop with [`bare_path_target`], the meaning Finder and argv
/// already give a path. It only looks at names on disk (a walk upward for
/// `.moss/`), so it never reads a file or downloads from a cloud folder.
/// `home` is never a site: its `.moss/` is moss's own cache.
pub fn classify_drop(
    paths: &[std::path::PathBuf],
    open_site: Option<&std::path::Path>,
    home: &std::path::Path,
) -> DropVerdict {
    let [path] = paths else {
        return DropVerdict::Several { count: paths.len() as u32 };
    };
    let name = display_name(path);
    match bare_path_target(path) {
        Ok(Some(RunMode::Preview { folder_path, .. })) => {
            let folder = std::path::Path::new(&folder_path);
            match site_root_of(folder, home) {
                Some(root) if root == folder => DropVerdict::Site {
                    name,
                    location: crate::startup::recent_folders::location_label(folder, home),
                },
                Some(root) => DropVerdict::InsideSite { site: display_name(&root), folder: name },
                None => DropVerdict::NewSite { name },
            }
        }
        Ok(Some(RunMode::Document { .. })) => match open_site {
            Some(site) if in_site(path, site) => DropVerdict::DocumentInOpenSite {
                name,
                site: display_name(site),
            },
            _ => DropVerdict::Document { name },
        },
        _ => DropVerdict::Unsupported { name },
    }
}

fn bare_path_mode(arg: &str) -> Option<RunMode> {
    match bare_path_mode_in(arg, &std::env::current_dir().unwrap_or_default()) {
        Ok(mode) => mode,
        // An existing file moss cannot open. Report it as such rather than
        // falling through to "Unknown command", which would print the whole
        // help screen for a mistyped extension.
        Err(e) => {
            eprintln!("Error: {}", e);
            std::process::exit(1);
        }
    }
}

/// `moss <path>` typed in a shell whose working directory is `cwd`. Made
/// absolute first, as [`bare_path_target`] requires: a document opened under
/// a relative path was read by the editor against the file's own folder.
fn bare_path_mode_in(arg: &str, cwd: &std::path::Path) -> Result<Option<RunMode>, String> {
    bare_path_target(&crate::vault::paths::resolve_input_in(std::path::Path::new(arg), cwd))
}

/// The commands [`dispatch`] answers with an arm of its own; every other one
/// is moss-build's shared verb table (`cli::commands::verb`), which the open
/// binary reads too. `publish` is in both: this arm is matched first.
const APP_ARMS: &[&str] = &["build", "publish", "preview", "edit", "desktop"];

/// Whether this command line prints and exits, as opposed to opening a window.
/// A Windows release build has no console of its own, so these attach to the
/// terminal they were typed into (`platform::attach_parent_console`).
pub fn wants_console(args: &[String]) -> bool {
    match args.get(1).map(String::as_str) {
        None => false,
        Some(url) if url.starts_with("moss://") => false,
        // A window only when the path resolves; otherwise usage or an error.
        Some("preview" | "edit") => {
            asks_help(args)
                || args.get(2).is_none_or(|p| {
                    crate::vault::paths::VaultTarget::resolve(&std::path::PathBuf::from(p)).is_err()
                })
        }
        Some(cmd) if answers(cmd) => true,
        Some(other) => !matches!(
            std::env::current_dir()
                .map_err(|e| e.to_string())
                .and_then(|cwd| bare_path_mode_in(other, &cwd)),
            Ok(Some(_))
        ),
    }
}

/// `moss <subcommand> … --help`: a flag after the subcommand asks for its usage.
fn asks_help(args: &[String]) -> bool {
    args.len() > 2 && args[2..].iter().any(|a| a == "--help" || a == "-h")
}

fn answers(cmd: &str) -> bool {
    APP_ARMS.contains(&cmd) || moss_build::cli::commands::verb(cmd).is_some()
}

/// Print CLI help to stdout.
///
/// Rendered from the shared command table, which is also what the open binary
/// prints and what `moss describe` publishes. The hand-written screen this
/// replaced was the sixth copy of the command list and had drifted from the
/// table on `deploy`'s flags.
pub fn print_help() {
    println!(
        "{}",
        moss_build::cli::commands::top_level_help(env!("CARGO_PKG_VERSION"), &answers)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_that_print_want_the_console_and_window_launches_do_not() {
        let argv = |rest: &[&str]| -> Vec<String> {
            std::iter::once("moss").chain(rest.iter().copied()).map(String::from).collect()
        };
        let site = tempfile::tempdir().unwrap();
        std::fs::create_dir(site.path().join(".moss")).unwrap();
        let site = site.path().to_string_lossy().into_owned();
        let unsupported = tempfile::NamedTempFile::with_suffix(".toml").unwrap();
        let unsupported = unsupported.path().to_string_lossy().into_owned();

        for name in moss_build::cli::commands::verb_names() {
            assert!(wants_console(&argv(&[name])), "{name} prints and exits");
        }
        for printing in [
            &["build", "site"][..], &["publish", "site"], &["deploy", "site"], &["desktop"], &["--help"], &["--version"],
            &["preview"], &["edit"], &["preview", "/no/such/folder"], &["preview", &site, "--help"],
            &["no-such-command"], &[&unsupported],
        ] {
            assert!(wants_console(&argv(printing)), "{printing:?} prints and exits");
        }
        for windowed in [&[][..], &["moss://deploy?path=/x"], &["preview", &site], &["edit", &site], &[&site]] {
            assert!(!wants_console(&argv(windowed)), "{windowed:?} opens a window");
        }
    }

    /// The shared table has a `publish` of its own, which runs plugins with
    /// the terminal program's host, not the app's. Reaching it ends the
    /// process, so the dispatch runs in a child.
    #[test]
    fn either_word_for_publishing_reaches_the_apps_own_publish() {
        const WORD: &str = "MOSS_TEST_DISPATCH_WORD";
        if let Ok(word) = std::env::var(WORD) {
            let argv = ["moss", &word, "no-such-folder", "--allow-plugins"].map(String::from);
            assert!(matches!(dispatch(&argv), Some(RunMode::Deploy { .. })));
            return;
        }
        let name = std::thread::current().name().expect("a test thread is named").to_string();
        for word in ["publish", "deploy"] {
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &name])
                .env(WORD, word)
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&child.stdout);
            assert!(stdout.contains("1 passed"), "`moss {word}` did not reach the app's own publish");
        }
    }

    /// `moss --help` and `moss describe` list every command in the public
    /// table; one this binary does not answer fails as "Unknown command".
    #[test]
    fn every_public_command_is_answered() {
        let unanswered: Vec<&str> = moss_build::cli::commands::cli_commands()
            .iter()
            .map(|c| c.name)
            .filter(|name| !answers(name))
            .collect();
        assert!(unanswered.is_empty(), "advertised but not dispatched: {unanswered:?}");
    }

    /// `moss notes/today.md` from a shell: the editor joins a relative path to
    /// the file's own folder, so the file it opened was
    /// `notes/notes/today.md` and nothing loaded.
    #[test]
    fn a_relative_file_path_opens_the_file_it_names() {
        let cwd = std::env::temp_dir().join(format!("moss_bare_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(cwd.join("notes")).unwrap();
        std::fs::write(cwd.join("notes/today.md"), "# Today\n").unwrap();

        let mode = bare_path_mode_in("notes/today.md", &cwd);

        let Ok(Some(RunMode::Document { file_path })) = mode else {
            panic!("a document, got {mode:?}");
        };
        assert_eq!(std::path::Path::new(&file_path), cwd.join("notes/today.md"));
        std::fs::remove_dir_all(&cwd).unwrap();
    }

    /// A folder was already resolved before it was opened; it stays that way.
    #[test]
    fn a_relative_folder_path_previews_the_folder_it_names() {
        let cwd = std::env::temp_dir().join(format!("moss_bare_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(cwd.join("site/.moss")).unwrap();

        let mode = bare_path_mode_in("site", &cwd);

        let Ok(Some(RunMode::Preview { folder_path, target_file: None })) = mode else {
            panic!("a preview, got {mode:?}");
        };
        assert_eq!(std::path::Path::new(&folder_path), cwd.join("site"));
        std::fs::remove_dir_all(&cwd).unwrap();
    }

    // ---- the launcher drop classifier ----

    struct DropFixture {
        _tmp: tempfile::TempDir,
        site: std::path::PathBuf,
        plain: std::path::PathBuf,
        loose_md: std::path::PathBuf,
        home: std::path::PathBuf,
    }

    fn drop_fixture() -> DropFixture {
        let base = std::env::current_dir().unwrap().join("target/test-tmp/drop");
        std::fs::create_dir_all(&base).unwrap();
        let tmp = tempfile::TempDir::new_in(&base).unwrap();
        let site = tmp.path().join("Garden");
        std::fs::create_dir_all(site.join(".moss")).unwrap();
        std::fs::create_dir_all(site.join("posts")).unwrap();
        std::fs::write(site.join("posts/hello.md"), "# Hello").unwrap();
        let plain = tmp.path().join("Zine photos");
        std::fs::create_dir_all(&plain).unwrap();
        let loose_md = tmp.path().join("about.md");
        std::fs::write(&loose_md, "# About").unwrap();
        std::fs::write(tmp.path().join("poster.pdf"), b"%PDF").unwrap();
        // `home` bounds the walk, so nothing above the fixture can be found.
        DropFixture { home: tmp.path().to_path_buf(), _tmp: tmp, site, plain, loose_md }
    }

    fn one(p: &std::path::Path) -> Vec<std::path::PathBuf> {
        vec![p.to_path_buf()]
    }

    #[test]
    fn a_site_folder() {
        let f = drop_fixture();
        assert!(matches!(
            classify_drop(&one(&f.site), None, &f.home),
            DropVerdict::Site { ref name, .. } if name == "Garden"
        ));
    }

    #[test]
    fn a_folder_inside_a_site_names_the_site() {
        let f = drop_fixture();
        assert_eq!(
            classify_drop(&one(&f.site.join("posts")), None, &f.home),
            DropVerdict::InsideSite { site: "Garden".into(), folder: "posts".into() }
        );
    }

    #[test]
    fn a_plain_folder_is_new() {
        let f = drop_fixture();
        assert_eq!(
            classify_drop(&one(&f.plain), None, &f.home),
            DropVerdict::NewSite { name: "Zine photos".into() }
        );
    }

    #[test]
    fn the_home_folder_is_never_a_site() {
        let f = drop_fixture();
        // Home holds moss's own `~/.moss` cache, which is not a site marker.
        assert_eq!(
            classify_drop(&one(&f.site), None, &f.site),
            DropVerdict::NewSite { name: "Garden".into() }
        );
    }

    #[test]
    fn a_markdown_file_is_a_document() {
        let f = drop_fixture();
        assert_eq!(
            classify_drop(&one(&f.loose_md), None, &f.home),
            DropVerdict::Document { name: "about.md".into() }
        );
    }

    #[test]
    fn a_markdown_file_in_the_open_site() {
        let f = drop_fixture();
        assert_eq!(
            classify_drop(&one(&f.site.join("posts/hello.md")), Some(&f.site), &f.home),
            DropVerdict::DocumentInOpenSite { name: "hello.md".into(), site: "Garden".into() }
        );
    }

    #[test]
    fn a_markdown_file_in_another_site_is_still_a_document() {
        let f = drop_fixture();
        assert_eq!(
            classify_drop(&one(&f.site.join("posts/hello.md")), Some(&f.plain), &f.home),
            DropVerdict::Document { name: "hello.md".into() }
        );
    }

    #[test]
    fn a_pdf_is_unsupported() {
        let f = drop_fixture();
        let pdf = f.plain.parent().unwrap().join("poster.pdf");
        assert_eq!(
            classify_drop(&one(&pdf), None, &f.home),
            DropVerdict::Unsupported { name: "poster.pdf".into() }
        );
    }

    #[test]
    fn two_items_are_several() {
        let f = drop_fixture();
        assert_eq!(
            classify_drop(&[f.site.clone(), f.loose_md.clone()], None, &f.home),
            DropVerdict::Several { count: 2 }
        );
    }

    #[test]
    fn site_root_of_names_a_site_or_the_site_around_a_folder() {
        let f = drop_fixture();
        assert_eq!(site_root_of(&f.site, &f.home), Some(f.site.clone()));
        assert_eq!(site_root_of(&f.site.join("posts"), &f.home), Some(f.site.clone()));
        assert_eq!(site_root_of(&f.site.join("not-yet"), &f.home), Some(f.site.clone()));
        assert_eq!(site_root_of(&f.plain, &f.home), None);
    }
}
