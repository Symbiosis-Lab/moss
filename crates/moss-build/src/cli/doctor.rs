//! `moss doctor` — read-only audits of a vault, reported never enforced.
//!
//! Four checks, all run by bare `moss doctor`: `--math` (below), `--surface`,
//! which lists markdown constructs a cleaner form could replace and theme rules
//! that style nothing (see `surface.rs`), `--simplify`, which lists settings
//! that change nothing, repeat one value or restate a default (see
//! `simplify.rs`), and `--templates`, which names folders of dated pages with
//! no template (see `templates.rs`). Surface and simplify read the build, so
//! doctor builds the site first.
//! `moss migrate` (`migrate.rs`) is the command that rewrites what `--surface`
//! finds; it lives here beside it.
//!
//! ## Why `--math` exists
//!
//! `[site].math` defaults ON, which means pulldown-cmark's `ENABLE_MATH` is
//! live for every vault that never mentions math in its config. That is safe
//! for a vault with no `$` outside fenced code, but pulldown's open/close rule
//! is an ASCII byte test:
//! **any non-whitespace byte before the closing `$` closes the span.** So
//! prose that merely quotes two prices becomes an equation:
//!
//! ```text
//! (cost: $5) and ($10)     →  one inline-math span
//! 一个$5，两个$10            →  one inline-math span (no spaces in CJK prose)
//! ```
//!
//! An author importing a shop's price list or a translated finance post has no
//! way to know this before publishing. This command is that way: it reports every `$`-span that the real parser would
//! turn into math, with `path:line:` locations, so the author can audit the
//! vault and choose a remedy: escape as `\$` (renders as a plain `$`, so the
//! prose is untouched — the recommended fix), add a space after the `$`
//! (changes what readers see), or set `math = false` for the whole site.
//!
//! Note the report says "parsed as math", not "typeset": a span the engine
//! refuses renders as its LaTeX source.
//!
//! ## Why it runs the real parser
//!
//! A hand-rolled `$` regex would be a *second* implementation of the
//! delimiter rules, and it would disagree with the build in exactly the
//! confusing cases (CJK, escaped `$`, code spans, fenced blocks) — the ones
//! the author most needs a straight answer about. So the scan builds
//! `moss_core::ast::parser_options(true)` (the same constructor the build
//! renderer uses) and reads pulldown's own `InlineMath`/`DisplayMath` events.
//! When pulldown's rules change, this report changes with them for free.
//!
//! Math spans and template notes are information, never a problem: they leave
//! the exit code at 0.
//! `--surface` and `--simplify` findings exit 1, so a hook can hold a site to
//! plain pages; a usage error exits 2.

use pulldown_cmark::{Event, Parser};
use std::path::{Path, PathBuf};

pub mod migrate;
pub mod simplify;
mod surface;
mod templates;
pub(crate) use surface::page_css_regions;

/// One `$`-span that the real parser would turn into math.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MathSpan {
    /// 1-indexed line in the file, counted from byte 0 of the whole file
    /// (frontmatter included) so the number matches what an editor shows.
    pub line: usize,
    /// `$$…$$` rather than `$…$`.
    pub display: bool,
    /// The source span as written, delimiters included, newlines collapsed
    /// so one finding stays one line of report.
    pub source: String,
}

/// Longest span echoed in the report before an ellipsis. A price-list false
/// positive is short; a real equation can be a screenful and would bury the
/// findings around it.
const MAX_SOURCE_ECHO: usize = 120;

/// Find every span in `content` that the build's parser would parse as math.
///
/// The pure core of `--math`: no I/O, so the delimiter behavior is testable
/// without a vault on disk.
///
/// Frontmatter is excluded — the build never renders it as markdown, so a `$`
/// in a `price:` field is not a finding. Line numbers still count from the top
/// of the file.
pub fn scan_markdown(content: &str) -> Vec<MathSpan> {
    let (body, offset) = page_body(content);

    let options = moss_core::ast::parser_options(true);

    let mut spans = Vec::new();
    for (event, range) in Parser::new_ext(&body, options).into_offset_iter() {
        // The two math events are the whole point of this scan; every other
        // event is someone else's concern.
        let display = match event {
            Event::InlineMath(_) => false,
            Event::DisplayMath(_) => true,
            _ => continue,
        };

        let Some(source) = body.get(range.clone()) else {
            continue;
        };

        spans.push(MathSpan {
            line: offset + line_of(&body, range.start),
            display,
            source: condense(source),
        });
    }
    spans
}

/// A page's body as the build parses it, and the lines in front of it: a body
/// line `n` is file line `offset + n`. Reads through the build's own split, so
/// the report's lines are the file's lines.
fn page_body(content: &str) -> (String, usize) {
    use crate::build::markdown::frontmatter::{
        frontmatter_block_lines, frontmatter_body, raw_body_line_offset,
    };
    // CRLF becomes LF first, as `frontmatter::parse` does, so line counts
    // and byte offsets agree.
    let normalized = content.replace("\r\n", "\n");
    let body = frontmatter_body(&normalized);
    let fm_lines = frontmatter_block_lines(&normalized, &body);
    let offset = raw_body_line_offset(&normalized, &body, fm_lines);
    (body, offset)
}

/// 1-indexed line number of `offset` within `content`.
fn line_of(content: &str, offset: usize) -> usize {
    content
        .get(..offset)
        .map_or(1, |prefix| prefix.bytes().filter(|b| *b == b'\n').count() + 1)
}

/// Collapse a source span to one readable line: whitespace runs become single
/// spaces, and anything past `MAX_SOURCE_ECHO` chars becomes an ellipsis.
fn condense(source: &str) -> String {
    let flattened: String = source.split_whitespace().collect::<Vec<_>>().join(" ");
    if flattened.chars().count() <= MAX_SOURCE_ECHO {
        return flattened;
    }
    let head: String = flattened.chars().take(MAX_SOURCE_ECHO).collect();
    format!("{head}…")
}

/// Entry point for `moss doctor`. Returns an exit code.
pub fn run(args: &[String]) -> i32 {
    // `--all` once listed every classed div; surface reports them all now, and
    // the flag stays accepted so scripts that pass it keep running.
    const FLAGS: [&str; 6] = ["--math", "--surface", "--simplify", "--templates", "--json", "--all"];
    if let Some(unknown) = args.iter().find(|a| a.starts_with('-') && !FLAGS.contains(&a.as_str())) {
        eprintln!("Error: unknown option {unknown}");
        print_usage();
        return 2;
    }
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let all = !(has("--math") || has("--surface") || has("--simplify") || has("--templates"));
    let (math, surface, simplify, json) = (all || has("--math"), all || has("--surface"), all || has("--simplify"), has("--json"));
    let templates = all || has("--templates");

    let folder = args
        .iter()
        .find(|a| !a.starts_with('-'))
        .map_or_else(
            || std::env::current_dir().unwrap_or_default(),
            crate::vault_root::resolve_input,
        );

    if !folder.is_dir() {
        eprintln!("Error: not a folder: {}", folder.display());
        return 1;
    }

    // One build for every check that reads one. A preview already serving
    // this folder owns its build, so doctor reads that build instead of
    // being refused by it.
    let built = if !(surface || simplify) {
        Ok(())
    } else if let Some(url) = live_preview(&folder) {
        read_served_build(&folder, &url)
    } else {
        migrate::headless_build_sealed(&crate::vault_root::VaultRoot::resolve(&folder)).map(drop)
    };
    if let Err(e) = &built {
        eprintln!("Error: the build failed, so surface and simplify were not checked: {e}");
    }
    let (text, problem) = report(&folder, Checks { math, surface: surface && built.is_ok(), simplify: simplify && built.is_ok(), templates }, json);
    print!("{text}");
    i32::from(problem || built.is_err())
}

/// Accept the preview's last sealed build for the checks. Its output is
/// readable only once a generation is sealed, so a preview that has not
/// finished its first build is reported rather than read half-written.
fn read_served_build(folder: &Path, url: &str) -> Result<(), String> {
    if !crate::moss_paths::MossPaths::new(folder).has_servable_generation() {
        return Err(format!("the preview at {url} has not finished its first build; run doctor again once it shows the site"));
    }
    eprintln!("Reading the last finished build of the preview at {url}. It may be older than the files if that preview does not watch; stop it to check a fresh build.");
    Ok(())
}

/// The URL of the preview another moss process is serving this folder at.
fn live_preview(folder: &Path) -> Option<String> {
    let root = crate::vault_root::VaultRoot::resolve(folder);
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().ok()?;
    runtime
        .block_on(crate::ops::serve::ownership::find_live_owner(Path::new(root.as_str())))
        .map(|owner| owner.url)
}

pub struct Checks {
    pub math: bool,
    pub surface: bool,
    pub simplify: bool,
    pub templates: bool,
}

/// The report of the chosen checks over the site's last build, and whether any
/// of them found a problem. Math spans and template notes are information,
/// never a problem.
pub fn report(folder: &Path, checks: Checks, json: bool) -> (String, bool) {
    let mut problem = false;
    let mut sections: Vec<(&str, serde_json::Value, String)> = Vec::new();
    if checks.math {
        let spans = math_spans(folder);
        sections.push(("math", math_json(&spans), math_text(&spans)));
    }
    if checks.surface {
        let report = surface::audit(folder);
        problem |= report.finding_kinds() > 0;
        sections.push(("surface", surface::to_json(&report), surface::render_text(&report)));
    }
    if checks.simplify {
        let findings = simplify::audit(folder);
        problem |= !findings.is_empty();
        sections.push(("simplify", simplify::to_json(&findings), simplify::render_text(&findings)));
    }
    if checks.templates {
        let notes = templates::audit(folder);
        sections.push(("templates", templates::to_json(&notes), templates::render_text(&notes)));
    }
    if !json {
        let text: Vec<String> = sections.into_iter().map(|(_, _, text)| text).collect();
        return (text.join("\n"), problem);
    }
    // The surface report's keys stay at the top level, as they were before it shared a report.
    let mut out = serde_json::Map::new();
    for (name, value, _) in sections {
        match (name, value) {
            ("surface", serde_json::Value::Object(keys)) => out.extend(keys),
            (name, value) => {
                out.insert(name.to_string(), value);
            }
        }
    }
    (format!("{}\n", serde_json::Value::Object(out)), problem)
}

/// The `moss guide` command that prints the section a finding enforces, so
/// the report teaches the rule it holds a site to.
fn guide_ref(args: &[&str]) -> String {
    let args: Vec<String> = args.iter().map(|a| if a.contains(' ') { format!("\"{a}\"") } else { (*a).to_string() }).collect();
    format!("moss guide {}", args.join(" "))
}

/// Every `$`-span in the site's pages, with the page it is in.
fn math_spans(folder: &Path) -> Vec<(String, MathSpan)> {
    let mut found = Vec::new();
    for path in markdown_files(folder) {
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        let shown = path.strip_prefix(folder).unwrap_or(&path).display().to_string();
        found.extend(scan_markdown(&content).into_iter().map(|span| (shown.clone(), span)));
    }
    found
}

fn math_json(spans: &[(String, MathSpan)]) -> serde_json::Value {
    let rows: Vec<_> = spans.iter().map(|(path, s)| serde_json::json!({ "path": path, "line": s.line, "display": s.display, "source": s.source })).collect();
    serde_json::json!({ "spans": rows })
}

fn math_text(spans: &[(String, MathSpan)]) -> String {
    let mut out: String = spans.iter().map(|(path, s)| format!("{}:{}: {}\n", path, s.line, s.source)).collect();
    let files = spans.iter().map(|(path, _)| path).collect::<std::collections::BTreeSet<_>>().len();
    out.push_str(&math_summary(spans.len(), files));
    out
}

/// The closing summary, one text for either outcome.
fn math_summary(total_spans: usize, files_with_math: usize) -> String {
    if total_spans == 0 {
        return "No math spans found — `$` in this vault is safe to leave as-is.\n".to_string();
    }
    format!(
        "\n{total_spans} math span(s) in {files_with_math} file(s) would be parsed as math.

If any of these is ordinary prose (prices, currency, shell variables),
escape the dollar signs — this is the only fix that leaves your
prose exactly as written, since `\\$` renders as a plain `$`:

    一个\\$5，两个\\$10

Putting a space after the `$` also works, but it changes the text your
readers see. Or turn math off for the whole site:

    # .moss/config.toml
    [site]
    math = false
"
    )
}

/// Every page the build would read, by the build's own rules for what
/// belongs to the site (`left_out_of_site`) and what becomes a page
/// (`is_page_source`), so the report covers exactly the files that get
/// published.
pub(crate) fn markdown_files(folder: &Path) -> Vec<PathBuf> {
    let mut files: Vec<_> = markdown_paths(folder).filter_map(Result::ok).collect();
    // WalkDir order is filesystem order; sort so two runs over the same vault
    // produce diffable output.
    files.sort();
    files
}

/// Filing cannot skip a failed subtree: it could contain a conflicting form.
pub(crate) fn markdown_paths(folder: &Path) -> impl Iterator<Item = Result<PathBuf, walkdir::Error>> {
    use crate::build::scan::classify::{is_page_path, left_out_of_site};
    walkdir::WalkDir::new(folder).into_iter()
        .filter_entry(|e| left_out_of_site(e).is_none())
        .filter_map(|entry| match entry {
            Ok(e) if e.file_type().is_file() && is_page_path(e.path()) => Some(Ok(e.into_path())),
            Ok(_) => None,
            Err(e) => Some(Err(e)),
        })
}

fn print_usage() {
    eprintln!("Usage: moss doctor [<folder>] [--math] [--surface] [--simplify] [--templates] [--json]");
    eprintln!();
    eprintln!("With no check named, all four run. --surface and --simplify read a build,");
    eprintln!("so doctor builds the site first, or reads the last finished build of a");
    eprintln!("preview already serving the folder. It exits 1 when --surface or --simplify");
    eprintln!("finds anything, and 0 otherwise: --math and --templates only report.");
    eprintln!();
    eprintln!("--surface reports every classed div in a page (a fact a frontmatter field");
    eprintln!("could hold), theme rules that match nothing in the build, theme");
    eprintln!("selectors keyed on a page address, and the class names the theme invents");
    eprintln!("(not ones moss writes), each marked as used in pages or nowhere, and the");
    eprintln!("`{{.class}}` text and raw HTML blocks pages write. A class moss's stylesheets");
    eprintln!("style but moss never emits counts as moss's; one moss builds with format!()");
    eprintln!("and does not register may be listed.");
    eprintln!();
    eprintln!("--simplify reports settings that change nothing in the build, a value");
    eprintln!("written on every page of a folder or in several places that one setting");
    eprintln!("could hold, and settings equal to their default.");
    eprintln!();
    eprintln!("--templates names a folder of dated pages that no template starts the");
    eprintln!("next page in, and a template that names no folder and may be the one.");
    eprintln!();
    eprintln!("--math reports every `$`-span in the vault that moss would parse as math.");
    eprintln!("Run it before publishing an imported corpus: pulldown's delimiter rule");
    eprintln!("closes a span at any non-whitespace byte, so `一个$5，两个$10` and");
    eprintln!("`(cost: $5) and ($10)` both become equations.");
    eprintln!();
    eprintln!("Fix false positives by escaping (`\\$`, which renders as a plain `$` and");
    eprintln!("leaves your prose unchanged), by adding a space after the `$`, or with");
    eprintln!("`math = false`.");
    eprintln!();
    eprintln!("--json prints one JSON object: the surface report's keys, `math`,");
    eprintln!("`simplify` and `templates`. <folder> defaults to the current directory. --all is accepted");
    eprintln!("and ignored.");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_prose_has_no_math() {
        assert!(scan_markdown("Just some prose with no dollar signs.\n").is_empty());
    }

    #[test]
    fn inline_math_is_found_with_its_line() {
        let spans = scan_markdown("# Title\n\nEnergy $E = mc^2$ is famous.\n");
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].line, 3);
        assert!(!spans[0].display);
        assert_eq!(spans[0].source, "$E = mc^2$");
    }

    #[test]
    fn display_math_is_flagged_as_display() {
        let spans = scan_markdown("intro\n\n$$\na + b\n$$\n");
        assert_eq!(spans.len(), 1);
        assert!(spans[0].display);
        assert_eq!(spans[0].line, 3);
        // Newlines collapsed so the report stays one line per finding.
        assert_eq!(spans[0].source, "$$ a + b $$");
    }

    /// Unspaced CJK prose quoting two prices stays prose because a closing `$`
    /// immediately followed by an ASCII digit cannot close inline math.
    #[test]
    fn unspaced_cjk_prices_are_not_math() {
        let spans = scan_markdown("一个$5，两个$10\n");
        assert!(spans.is_empty(), "expected CJK prices to stay prose, got {spans:?}");
    }

    /// The ASCII sibling of the CJK case above. Same rule, same result.
    #[test]
    fn parenthesized_prices_are_not_math() {
        let spans = scan_markdown("(cost: $5) and ($10)\n");
        assert!(spans.is_empty(), "expected parenthesized prices to stay prose, got {spans:?}");
    }

    /// Fenced code is why every published vault measured clean. If this ever
    /// regresses, the report floods with shell snippets and authors stop
    /// reading it.
    #[test]
    fn fenced_code_is_never_math() {
        let md = "```sh\nexport A=$HOME\necho $PATH and $USER\n```\n";
        assert!(scan_markdown(md).is_empty());
    }

    #[test]
    fn code_spans_are_never_math() {
        assert!(scan_markdown("Set `$HOME` and `$PATH` first.\n").is_empty());
    }

    /// Frontmatter is not markdown — the build never renders it, so a `$` in a
    /// YAML value is not a finding. Line numbers still count from byte 0.
    #[test]
    fn frontmatter_is_excluded_but_lines_stay_absolute() {
        let md = "---\ntitle: Costs $5 to $10\n---\n\nBody $x$ here.\n";
        let spans = scan_markdown(md);
        assert_eq!(spans.len(), 1, "the frontmatter `$…$` must not be reported");
        assert_eq!(spans[0].source, "$x$");
        assert_eq!(spans[0].line, 5, "line must count the frontmatter lines");
    }

    #[test]
    fn crlf_files_report_the_same_lines_as_lf() {
        let lf = scan_markdown("a\n\nEnergy $E$ here.\n");
        let crlf = scan_markdown("a\r\n\r\nEnergy $E$ here.\r\n");
        assert_eq!(lf, crlf);
    }

    #[test]
    fn long_equations_are_truncated_in_the_report() {
        let long = "x".repeat(400);
        let spans = scan_markdown(&format!("${long}$\n"));
        assert_eq!(spans.len(), 1);
        assert!(spans[0].source.ends_with('…'));
        assert_eq!(spans[0].source.chars().count(), MAX_SOURCE_ECHO + 1);
    }

    /// Every finding must be a distinct location, not a repeated one — a
    /// per-file report is only auditable if the lines are right.
    #[test]
    fn multiple_findings_carry_distinct_lines() {
        let spans = scan_markdown("$a$\n\n$b$\n\n$c$\n");
        let lines: Vec<usize> = spans.iter().map(|s| s.line).collect();
        assert_eq!(lines, vec![1, 3, 5]);
    }

    #[test]
    fn an_unknown_option_is_a_usage_error() {
        assert_eq!(run(&["--links".to_string()]), 2);
    }

    #[test]
    fn math_alone_reports_and_exits_0() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.md"), "Costs $5 and ($10)\n").unwrap();
        assert_eq!(run(&[dir.path().to_string_lossy().into_owned(), "--math".to_string()]), 0);
    }

    fn all() -> Checks {
        Checks { math: true, surface: true, simplify: true, templates: true }
    }

    fn site(page: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("index.md"), page).unwrap();
        dir
    }

    #[test]
    fn math_spans_alone_are_not_a_problem_and_a_surface_finding_is() {
        let (_, problem) = report(site("Costs $5 and ($10)\n").path(), all(), false);
        assert!(!problem);
        let (_, problem) = report(site("::: {.note}\nHi.\n:::\n").path(), all(), false);
        assert!(problem);
    }

    #[test]
    fn a_folder_without_a_template_is_noted_but_not_a_problem() {
        let dir = site("Plain.\n");
        for i in 1..=3 {
            std::fs::create_dir_all(dir.path().join("posts")).unwrap();
            std::fs::write(dir.path().join(format!("posts/p{i}.md")), format!("---\ndate: 2026-01-0{i}\n---\n\nText.\n")).unwrap();
        }
        let only = Checks { math: false, surface: false, simplify: false, templates: true };
        let (text, problem) = report(dir.path(), only, false);
        assert!(text.contains("posts/"), "{text}");
        assert!(!problem);
    }

    #[test]
    fn every_guide_section_a_finding_names_is_in_the_guide() {
        for args in surface::GUIDE_SECTIONS.iter().chain([&templates::GUIDE]) {
            let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
            assert_eq!(crate::cli::guide::run(&args), 0, "moss guide {args:?} prints no one section");
        }
    }

    #[test]
    fn one_json_object_holds_the_surface_keys_math_and_simplify() {
        let (text, _) = report(site("Plain.\n").path(), all(), true);
        let json: serde_json::Value = serde_json::from_str(&text).unwrap();
        for key in ["classed_divs", "theme_rules", "math", "simplify", "templates"] {
            assert!(json.get(key).is_some(), "{key} in {text}");
        }
    }

    #[test]
    fn a_dot_named_folder_is_listed_but_dot_folders_inside_it_are_not() {
        let parent = tempfile::tempdir().unwrap();
        let root = parent.path().join(".dotsite");
        std::fs::create_dir_all(root.join(".hidden")).unwrap();
        std::fs::write(root.join("a.md"), "x").unwrap();
        std::fs::write(root.join(".hidden/b.md"), "x").unwrap();
        assert_eq!(markdown_files(&root), vec![root.join("a.md")]);
    }

    #[test]
    fn the_report_covers_exactly_the_pages_the_build_reads() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        for f in ["a.md", "B.MD", "c.mdown", "AGENTS.md", "shop/.moss/x", "shop/d.md"] {
            std::fs::create_dir_all(root.join(f).parent().unwrap()).unwrap();
            std::fs::write(root.join(f), "x").unwrap();
        }
        assert_eq!(markdown_files(root), vec![root.join("B.MD"), root.join("a.md"), root.join("c.mdown")]);
    }
}
