//! `moss doctor --surface` — a read-only report of markdown constructs that a
//! cleaner form could replace. Doctor exits 1 when it finds any, so a script or
//! a hook can hold a site to plain pages.
//!
//! ## Classed divs
//!
//! An authored `::: {.eyebrow}` div keeps a layout choice out of the page's
//! markdown, and one repeated across pages is usually a fact about each page
//! (a station number, a date, a series name) that a frontmatter field could
//! hold. The report lists every class, even on one page, with the folders it
//! appears in.
//!
//! The detector runs the real shortcode extractor over each page body rather
//! than matching fence lines itself, so a div inside a code fence or a typed
//! shortcode (`:::grid {.x}`) is never counted.
//!
//! ## Theme rules that style nothing
//!
//! A theme rule whose selectors match no element of the last build's pages;
//! see `theme_rules.rs`.
//!
//! ## Theme rules that style a block by its place
//!
//! A rule that reads where a block sits among the page's blocks, so moving
//! content changes how it looks; see `order_rules.rs`.
//!
//! ## Classes the theme invents
//!
//! Class names in the theme's stylesheets that moss does not write, each
//! with whether the pages use it; see `own_classes.rs`.
//!
//! ## Markup in pages
//!
//! `{.class}` text and raw HTML blocks a page writes; see `page_markup.rs`.
//!
//! ## Theme selectors keyed on a page address
//!
//! A selector such as `body[data-path^="/housing/"]` or
//! `body[data-section="housing"]` in a theme stylesheet stops matching when
//! the page or folder it names is renamed. A valueless `[data-section]` names
//! no folder and stays clean.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use moss_core::ast::shortcode_extract::{extract_shortcodes_with_config, CssRegionSpan};
use moss_core::ast::ParseConfig;

use moss_core::css::{split_top_level, style_rules};

mod order_rules;
mod own_classes;
mod page_markup;
mod theme_rules;
pub use order_rules::{OrderRule, OrderRules};
pub use own_classes::OwnClass;
pub use page_markup::{MarkupKind, PageMarkup};
pub use theme_rules::{ThemeRules, UnmatchedRule};

/// Folder label for pages at the site root.
const ROOT_FOLDER: &str = "(root)";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassedDiv {
    pub class: String,
    pub pages: usize,
    /// Folder and the number of this class's pages in it, most pages first.
    pub folders: Vec<(String, usize)>,
    /// Site-relative path of the first page, in sorted order, that uses the class.
    pub example_path: String,
    /// Line of that page's first opener for the class.
    pub example_line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddressSelector {
    /// Site-relative path of the stylesheet.
    pub path: String,
    pub line: usize,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurfaceReport {
    pub classed_divs: Vec<ClassedDiv>,
    pub theme_rules: ThemeRules,
    /// Theme rules that style a block by its place among the page's blocks.
    pub order_rules: OrderRules,
    pub address_selectors: Vec<AddressSelector>,
    /// Classes the theme names that moss does not write.
    pub own_classes: Vec<OwnClass>,
    /// `{.class}` text and raw HTML blocks in pages.
    pub page_markup: Vec<PageMarkup>,
}

impl SurfaceReport {
    /// How many of the report's checks found something.
    pub fn finding_kinds(&self) -> usize {
        let dead = matches!(&self.theme_rules, ThemeRules::Checked { unmatched, .. } if unmatched.iter().any(UnmatchedRule::is_dead));
        [
            !self.classed_divs.is_empty(),
            !self.own_classes.is_empty(),
            dead,
            self.order_rules.rules.iter().any(OrderRule::is_finding),
            !self.address_selectors.is_empty(),
            self.page_markup.iter().any(|m| m.kind == MarkupKind::ClassSpan),
            self.page_markup.iter().any(|m| m.kind == MarkupKind::RawHtml),
        ]
        .into_iter()
        .filter(|&found| found)
        .count()
    }
}

/// Per-class tally while the pages are walked in sorted order.
#[derive(Default)]
struct ClassTally {
    pages: usize,
    folders: BTreeMap<String, usize>,
    example: Option<(String, usize)>,
}

/// Empty-name fenced divs in one page, as the build's extractor sees them.
pub(crate) fn page_css_regions(content: &str) -> Vec<CssRegionSpan> {
    let (body, line_offset) = super::page_body(content);
    let config = ParseConfig {
        warning_line_offset: line_offset,
        ..ParseConfig::default()
    };
    extract_shortcodes_with_config(&body, &config).css_regions
}

/// Site-relative path with forward slashes, e.g. `Prints/Okabe.md`.
pub(super) fn site_relative(folder: &Path, file: &Path) -> String {
    moss_core::slug::slashed(file.strip_prefix(folder).unwrap_or(file))
}

fn folder_of(rel: &str) -> String {
    rel.rsplit_once('/')
        .map_or_else(|| ROOT_FOLDER.to_string(), |(dir, _)| dir.to_string())
}

/// Every page the build reads, with its classed divs tallied per class.
fn classed_divs(folder: &Path) -> Vec<ClassedDiv> {
    let mut tallies: BTreeMap<String, ClassTally> = BTreeMap::new();
    for page in super::markdown_files(folder) {
        let Ok(content) = std::fs::read_to_string(&page) else {
            continue;
        };
        let rel = site_relative(folder, &page);
        // Regions arrive in opener order, so `or_insert` keeps the first line.
        let mut first_line: BTreeMap<String, usize> = BTreeMap::new();
        for region in page_css_regions(&content) {
            for class in region.classes {
                first_line.entry(class).or_insert(region.line);
            }
        }
        for (class, line) in first_line {
            let tally = tallies.entry(class).or_default();
            tally.pages += 1;
            *tally.folders.entry(folder_of(&rel)).or_insert(0) += 1;
            if tally.example.is_none() {
                tally.example = Some((rel.clone(), line));
            }
        }
    }

    let mut out: Vec<ClassedDiv> = tallies
        .into_iter()
        .filter_map(|(class, t)| {
            let (example_path, example_line) = t.example?;
            let mut folders: Vec<(String, usize)> = t.folders.into_iter().collect();
            folders.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            Some(ClassedDiv {
                class,
                pages: t.pages,
                folders,
                example_path,
                example_line,
            })
        })
        .collect();
    out.sort_by(|a, b| b.pages.cmp(&a.pages).then_with(|| a.class.cmp(&b.class)));
    out
}

/// Every `.moss/theme/**/*.css` file, as its site-relative path and text, in path order.
fn theme_sheets(folder: &Path) -> Vec<(String, String)> {
    let theme = folder.join(".moss").join("theme");
    let mut sheets: Vec<PathBuf> = walkdir::WalkDir::new(&theme)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("css"))
        .collect();
    sheets.sort();
    sheets
        .into_iter()
        .filter_map(|sheet| Some((site_relative(folder, &sheet), std::fs::read_to_string(&sheet).ok()?)))
        .collect()
}

/// Selectors of the theme's rules that name `data-path`, or `data-section`
/// with a value (`=`, `^=`, `*=` and the rest).
fn address_selectors(sheets: &[(String, String)]) -> Vec<AddressSelector> {
    let mut out = Vec::new();
    for (rel, css) in sheets {
        for rule in style_rules(css) {
            let line = css[..rule.start].matches('\n').count() + 1;
            let named = split_top_level(&rule.prelude, ',').into_iter().filter(|s| s.contains("data-path") || names_a_section(s));
            out.extend(named.map(|s| AddressSelector { path: rel.clone(), line, text: s.to_string() }));
        }
    }
    out
}

fn names_a_section(selector: &str) -> bool {
    selector.split("data-section").skip(1).any(|rest| {
        let rest = rest.trim_start();
        rest.strip_prefix(['^', '$', '*', '~', '|']).unwrap_or(rest).starts_with('=')
    })
}

/// Run the detectors over the site at `folder`, matching theme rules against
/// the pages of its last build.
pub fn audit(folder: &Path) -> SurfaceReport {
    let sheets = theme_sheets(folder);
    let built = crate::moss_paths::MossPaths::new(folder).initial_serve_dir();
    SurfaceReport {
        classed_divs: classed_divs(folder),
        theme_rules: theme_rules::check(&sheets, &built),
        order_rules: order_rules::check(&sheets, &built),
        address_selectors: address_selectors(&sheets),
        own_classes: own_classes::check(folder, &sheets),
        page_markup: page_markup::check(folder),
    }
}

pub(super) fn to_json(report: &SurfaceReport) -> serde_json::Value {
    let classed: Vec<serde_json::Value> = report
        .classed_divs
        .iter()
        .map(|d| {
            let folders: Vec<serde_json::Value> = d
                .folders
                .iter()
                .map(|(f, n)| serde_json::json!({ "folder": f, "pages": n }))
                .collect();
            serde_json::json!({
                "class": d.class,
                "pages": d.pages,
                "folders": folders,
                "example": { "path": d.example_path, "line": d.example_line },
            })
        })
        .collect();
    let selectors: Vec<serde_json::Value> = report
        .address_selectors
        .iter()
        .map(|s| serde_json::json!({ "path": s.path, "line": s.line, "text": s.text }))
        .collect();
    let theme_rules = match &report.theme_rules {
        ThemeRules::NoBuild => serde_json::json!({ "checked": false }),
        ThemeRules::Checked { pages, unmatched, partial } => {
            let rules: Vec<serde_json::Value> = unmatched
                .iter()
                .map(|r| serde_json::json!({ "path": r.path, "line": r.line, "selector": r.selector, "scripted": r.scripted, "listing": r.listing }))
                .collect();
            let partial: Vec<serde_json::Value> = partial
                .iter()
                .map(|r| serde_json::json!({ "path": r.path, "line": r.line, "selector": r.selector, "reached": r.reached, "carried": r.carried, "first_missed": r.first_missed }))
                .collect();
            serde_json::json!({ "checked": true, "pages": pages, "unmatched": rules, "partial_reach": partial })
        }
    };
    let order_rules: Vec<serde_json::Value> = report
        .order_rules
        .rules
        .iter()
        .map(|r| serde_json::json!({ "path": r.path, "line": r.line, "selector": r.selector, "pages": r.pages, "certain": r.certain }))
        .collect();
    let own_classes: Vec<serde_json::Value> = report
        .own_classes
        .iter()
        .map(|c| {
            serde_json::json!({
                "class": c.class,
                "pages": c.pages,
                "example": c.example.as_ref().map(|(path, line)| serde_json::json!({ "path": path, "line": line })),
                "defined": { "path": c.defined.0, "line": c.defined.1 },
            })
        })
        .collect();
    let page_markup: Vec<serde_json::Value> = report
        .page_markup
        .iter()
        .map(|m| {
            let kind = match m.kind {
                MarkupKind::ClassSpan => "class_span",
                MarkupKind::RawHtml => "raw_html",
            };
            serde_json::json!({ "kind": kind, "path": m.path, "line": m.line, "text": m.text })
        })
        .collect();
    serde_json::json!({
        // Every class is reported now; the key stays for readers of earlier reports.
        "min_pages": 1,
        "classed_divs": classed,
        "theme_rules": theme_rules,
        "order_rules": { "pages": report.order_rules.pages, "rules": order_rules },
        "address_selectors": selectors,
        "theme_own_classes": own_classes,
        "page_markup": page_markup,
    })
}

/// The guide sections the findings enforce, as `moss guide` arguments.
const PAGES_STAY_PLAIN: &[&str] = &["Pages stay plain"];
const STYLE_BY_CONTENT: &[&str] = &["authoring", "Style by what the content is, before adding a class"];
const READABLE_STYLESHEET: &[&str] = &["authoring", "Keep the theme stylesheet readable"];
const BUILDING_BLOCK: &[&str] = &["authoring", "Style a building block once"];
#[cfg(test)]
pub(super) const GUIDE_SECTIONS: [&[&str]; 4] = [PAGES_STAY_PLAIN, STYLE_BY_CONTENT, READABLE_STYLESHEET, BUILDING_BLOCK];

pub(super) fn render_text(report: &SurfaceReport) -> String {
    let mut out = String::new();
    if report.classed_divs.is_empty() {
        out.push_str("No page has a classed div.\n");
    } else {
        out.push_str(&format!("Every classed div, by the pages it is on ({}):\n", super::guide_ref(PAGES_STAY_PLAIN)));
        let class_width = report
            .classed_divs
            .iter()
            .map(|d| d.class.chars().count() + 1)
            .max()
            .unwrap_or(0);
        let pages_width = report.classed_divs.iter().map(|d| format!("{} pages", d.pages).len()).max().unwrap_or(0);
        for d in &report.classed_divs {
            let folders: Vec<String> = d
                .folders
                .iter()
                .map(|(f, n)| {
                    let label = if f == ROOT_FOLDER { f.clone() } else { format!("{f}/") };
                    format!("{label} {n}")
                })
                .collect();
            let pages = pages_text(d.pages);
            out.push_str(&format!(
                "  {:<class_width$}  {:<pages_width$}  {}  e.g. {}:{}\n",
                format!(".{}", d.class),
                pages,
                folders.join(", "),
                d.example_path,
                d.example_line,
            ));
        }
    }
    out.push('\n');

    render_theme_rules(&report.theme_rules, &mut out);
    out.push('\n');

    render_order_rules(&report.order_rules, &mut out);
    out.push('\n');

    if report.address_selectors.is_empty() {
        out.push_str("No theme selector is keyed on a page address.\n");
    } else {
        out.push_str(&format!("Theme selectors keyed on a page address — they break when the page or folder is renamed ({}):\n", super::guide_ref(PAGES_STAY_PLAIN)));
        let loc_of = |s: &AddressSelector| format!("{}:{}", s.path, s.line);
        let loc_width = report.address_selectors.iter().map(|s| loc_of(s).chars().count()).max().unwrap_or(0);
        for s in &report.address_selectors {
            out.push_str(&format!("  {:<loc_width$}  {}\n", loc_of(s), s.text));
        }
    }
    out.push('\n');

    render_own_classes(&report.own_classes, &mut out);
    out.push('\n');

    render_page_markup(&report.page_markup, &mut out);
    out.push('\n');

    let kinds = report.finding_kinds();
    if kinds == 0 {
        out.push_str("Nothing found.\n");
    } else {
        let noun = if kinds == 1 { "kind" } else { "kinds" };
        out.push_str(&format!("{kinds} {noun} of finding. This is a report; nothing was changed.\n"));
    }
    out
}

fn pages_text(n: usize) -> String {
    if n == 1 { "1 page".to_string() } else { format!("{n} pages") }
}

/// The page-markup section: pages stay plain Markdown.
fn render_page_markup(found: &[PageMarkup], out: &mut String) {
    if found.is_empty() {
        out.push_str("Every page is plain Markdown.\n");
        return;
    }
    for (kind, heading) in [
        (MarkupKind::ClassSpan, "`{.class}` in pages — moss prints it as text; a frontmatter field or moss's own markup can carry it"),
        (MarkupKind::RawHtml, "Raw HTML blocks in pages — the theme and the editor cannot reach them; Markdown or a typed block can"),
    ] {
        let of_kind: Vec<&PageMarkup> = found.iter().filter(|m| m.kind == kind).collect();
        if of_kind.is_empty() {
            continue;
        }
        out.push_str(&format!("{heading} ({}):\n", super::guide_ref(PAGES_STAY_PLAIN)));
        let loc = |m: &PageMarkup| format!("{}:{}", m.path, m.line);
        let width = of_kind.iter().map(|m| loc(m).chars().count()).max().unwrap_or(0);
        for m in of_kind {
            out.push_str(&format!("  {:<width$}  {}\n", loc(m), m.text));
        }
    }
}

/// The class-names section.
fn render_own_classes(classes: &[OwnClass], out: &mut String) {
    if classes.is_empty() {
        out.push_str("The theme names no class of its own.\n");
        return;
    }
    out.push_str(&format!(
        "Classes the theme names that moss does not write ({}) — a theme can style by structure and by moss's own classes instead ({}):\n",
        classes.len(),
        super::guide_ref(STYLE_BY_CONTENT)
    ));
    let loc_of = |c: &OwnClass| format!("{}:{}", c.defined.0, c.defined.1);
    let name_width = classes.iter().map(|c| c.class.chars().count() + 1).max().unwrap_or(0);
    let loc_width = classes.iter().map(|c| loc_of(c).chars().count()).max().unwrap_or(0);
    for c in classes {
        let used = match &c.example {
            Some((path, line)) => format!("used in pages ({}, e.g. {path}:{line})", pages_text(c.pages)),
            None => "used nowhere".to_string(),
        };
        out.push_str(&format!("  {:<name_width$}  {:<loc_width$}  {used}\n", format!(".{}", c.class), loc_of(c)));
    }
}

/// The section on rules that style a block by its place.
fn render_order_rules(found: &OrderRules, out: &mut String) {
    let loc = |r: &OrderRule| format!("{}:{}", r.path, r.line);
    let width = found.rules.iter().map(|r| loc(r).chars().count()).max().unwrap_or(0);
    let (findings, unmatched): (Vec<&OrderRule>, Vec<&OrderRule>) = found.rules.iter().partition(|r| r.is_finding());
    if findings.is_empty() {
        out.push_str("No theme rule styles a block by its place on the page.\n");
    } else {
        out.push_str(&format!("Theme rules that style a block by its place among the page's blocks — moving content changes how it looks; key them on what the block is, or put the blocks in a :::grid ({}):\n", super::guide_ref(STYLE_BY_CONTENT)));
        for r in findings {
            let pages = r.pages.filter(|n| *n > 0).map_or_else(String::new, |n| format!("  ({})", pages_text(n)));
            out.push_str(&format!("  {:<width$}  {}{pages}\n", loc(r), r.selector));
        }
    }
    if !unmatched.is_empty() {
        out.push_str(&format!("Theme rules that read a position and could not be matched against the pages ({}):\n", super::guide_ref(STYLE_BY_CONTENT)));
        for r in unmatched {
            out.push_str(&format!("  {:<width$}  {}\n", loc(r), r.selector));
        }
    }
    if found.pages == 0 {
        out.push_str("Only the rules the selector settles were checked: the site has no build yet.\n");
    }
}

/// The theme-rules section.
fn render_theme_rules(rules: &ThemeRules, out: &mut String) {
    let (pages, unmatched, partial) = match rules {
        ThemeRules::NoBuild => {
            out.push_str("Theme rules were not checked: the site has no build yet. Run `moss build`, then this again.\n");
            return;
        }
        ThemeRules::Checked { pages, unmatched, partial } => (pages, unmatched, partial),
    };
    let dead: Vec<&UnmatchedRule> = unmatched.iter().filter(|r| r.is_dead()).collect();
    let scripted: Vec<&UnmatchedRule> = unmatched.iter().filter(|r| !r.scripted.is_empty()).collect();
    let listing: Vec<&UnmatchedRule> = unmatched.iter().filter(|r| r.scripted.is_empty() && !r.listing.is_empty()).collect();
    let loc = |r: &UnmatchedRule| format!("{}:{}", r.path, r.line);
    let width = unmatched.iter().map(|r| loc(r).chars().count()).max().unwrap_or(0);
    if dead.is_empty() {
        out.push_str(&format!("Every theme rule matches an element in the last build ({}).\n", pages_text(*pages)));
    } else {
        out.push_str(&format!("Theme rules that match nothing in the last build ({}) — they style no element on any page ({}):\n", pages_text(*pages), super::guide_ref(READABLE_STYLESHEET)));
        for r in &dead {
            out.push_str(&format!("  {:<width$}  {}\n", loc(r), r.selector));
        }
    }
    if !scripted.is_empty() {
        out.push_str(&format!("Theme rules that match nothing in the built HTML but name something a script mentions — they may apply once it runs ({}):\n", super::guide_ref(READABLE_STYLESHEET)));
        for r in &scripted {
            out.push_str(&format!("  {:<width$}  {}  (script mentions {})\n", loc(r), r.selector, r.scripted.join(", ")));
        }
    }
    if !listing.is_empty() {
        out.push_str(&format!("Theme rules that match nothing in the built HTML but name a folder listing's class, which a date or a draft can empty on the day of the build ({}):\n", super::guide_ref(READABLE_STYLESHEET)));
        for r in &listing {
            out.push_str(&format!("  {:<width$}  {}  (listing class {})\n", loc(r), r.selector, r.listing.join(", ")));
        }
    }
    if !partial.is_empty() {
        out.push_str(&format!("Card rules that miss some cards; select the card by its own attributes, as .moss-card[data-shape=list] ({}):\n", super::guide_ref(BUILDING_BLOCK)));
        let width = partial.iter().map(|r| format!("{}:{}", r.path, r.line).chars().count()).max().unwrap_or(0);
        for r in partial {
            out.push_str(&format!("  {:<width$}  {}  (reaches {} of {}; first missed on {})\n", format!("{}:{}", r.path, r.line), r.selector, r.reached, r.carried, r.first_missed));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::moss_paths::MossPaths;
    use super::*;

    /// `rel` may also be an absolute path, such as one `MossPaths` names.
    fn write(root: &Path, rel: impl AsRef<Path>, content: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    /// Three `Prints/` pages with an eyebrow after frontmatter (opener on line
    /// 5), one page with a one-off class, one page whose only eyebrow sits in
    /// a code fence, and a stylesheet with one address-keyed selector on line 4.
    fn fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for name in ["a", "b", "c"] {
            write(
                root,
                &format!("Prints/{name}.md"),
                &format!("---\ntitle: {name}\n---\n\n::: {{.eyebrow}}\nStation\n:::\n"),
            );
        }
        write(root, "once.md", "---\ntitle: o\n---\n\n::: {.once}\nx\n:::\n");
        write(root, "Prints/d.md", "```md\n::: {.eyebrow}\nx\n:::\n```\n");
        write(root, ".moss/theme/style.css", "/* theme */\nbody {}\n\nbody[data-path^=\"/housing/\"] { color: blue; }\n");
        dir
    }

    #[test]
    fn repeated_eyebrow_is_reported_with_its_real_example_line() {
        let dir = fixture();
        let report = audit(dir.path());
        let eyebrow = report.classed_divs.iter().find(|d| d.class == "eyebrow").expect("eyebrow reported");
        assert_eq!(eyebrow.pages, 3);
        assert_eq!(eyebrow.folders, vec![("Prints".to_string(), 3)]);
        assert_eq!(eyebrow.example_path, "Prints/a.md");
        assert_eq!(eyebrow.example_line, 5);
    }

    #[test]
    fn a_class_on_one_page_is_reported_and_code_fences_are_skipped() {
        let dir = fixture();
        let report = audit(dir.path());
        let once = report.classed_divs.iter().find(|d| d.class == "once").expect("one-page class reported");
        assert_eq!((once.pages, once.example_path.as_str()), (1, "once.md"));
        let eyebrow = report.classed_divs.iter().find(|d| d.class == "eyebrow").unwrap();
        assert_eq!(eyebrow.pages, 3, "the fenced eyebrow in Prints/d.md is not a div");
        let text = render_text(&report);
        assert!(text.starts_with("Every classed div"));
        assert!(text.contains(" 1 page  "), "{text}");
        assert_eq!(to_json(&report)["min_pages"], 1);
    }

    #[test]
    fn each_finding_names_the_guide_section_it_enforces() {
        let text = render_text(&audit(fixture().path()));
        let plain = super::super::guide_ref(PAGES_STAY_PLAIN);
        assert!(text.contains(&format!("Every classed div, by the pages it is on ({plain}):")), "{text}");
        assert!(text.contains(&format!("renamed ({plain}):")), "{text}");
    }

    #[test]
    fn a_site_without_divs_says_none_is_left() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "a.md", "plain\n");
        assert!(render_text(&audit(dir.path())).starts_with("No page has a classed div.\n"));
    }

    #[test]
    fn one_address_keyed_selector_is_reported_with_its_line() {
        let dir = fixture();
        let report = audit(dir.path());
        assert_eq!(report.address_selectors.len(), 1);
        let s = &report.address_selectors[0];
        assert_eq!(s.path, ".moss/theme/style.css");
        assert_eq!(s.line, 4);
        assert_eq!(s.text, "body[data-path^=\"/housing/\"]");
    }

    #[test]
    fn a_valued_section_selector_is_an_address_and_a_valueless_one_is_not() {
        let dir = fixture();
        write(
            dir.path(),
            ".moss/theme/style.css",
            "body[data-section] { --accent: red; }\nbody[data-section=\"work\"] main { display: grid; }\nbody[data-section ^= \"wo\"] h1 {}\n",
        );
        let report = audit(dir.path());
        assert_eq!(report.address_selectors.iter().map(|s| s.line).collect::<Vec<_>>(), [2, 3]);
    }

    #[test]
    fn json_output_parses_and_carries_the_findings() {
        let dir = fixture();
        let text = to_json(&audit(dir.path())).to_string();
        let value: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
        assert_eq!(value["classed_divs"][0]["class"], "eyebrow");
        assert_eq!(value["classed_divs"][0]["pages"], 3);
        assert_eq!(value["classed_divs"][0]["folders"][0]["folder"], "Prints");
        assert_eq!(value["classed_divs"][0]["example"]["path"], "Prints/a.md");
        assert_eq!(value["classed_divs"][0]["example"]["line"], 5);
        assert_eq!(value["address_selectors"][0]["path"], ".moss/theme/style.css");
        assert_eq!(value["address_selectors"][0]["line"], 4);
    }

    #[test]
    fn a_theme_rule_no_built_page_matches_is_a_finding() {
        let dir = fixture();
        write(dir.path(), MossPaths::new(dir.path()).staging_dir().join("index.html"), "<html><body><p>x</p></body></html>");
        let report = audit(dir.path());
        let ThemeRules::Checked { pages, unmatched, .. } = &report.theme_rules else { panic!("the staged build was read") };
        assert_eq!(*pages, 1);
        assert_eq!(unmatched.iter().map(|r| (r.line, r.selector.as_str())).collect::<Vec<_>>(), vec![(4, "body[data-path^=\"/housing/\"]")]);
        let text = render_text(&report);
        assert!(text.contains("Theme rules that match nothing in the last build (1 page)"), "{text}");
        assert!(text.ends_with("3 kinds of finding. This is a report; nothing was changed.\n"), "{text}");
        assert_eq!(to_json(&report)["theme_rules"]["unmatched"][0]["line"], 4);
    }

    #[test]
    fn a_rule_for_an_empty_listing_is_not_called_dead() {
        let dir = fixture();
        write(dir.path(), ".moss/theme/style.css", ".moss-cards-container .moss-card-title { x: 1 }\n");
        write(dir.path(), MossPaths::new(dir.path()).staging_dir().join("index.html"), "<html><body><p>x</p></body></html>");
        let report = audit(dir.path());
        let text = render_text(&report);
        assert!(text.contains("Every theme rule matches an element"), "{text}");
        assert!(text.contains("name a folder listing's class"), "{text}");
        assert!(text.contains("(listing class moss-card-title, moss-cards-container)"), "{text}");
        assert!(!text.contains("style no element"), "{text}");
        assert_eq!(to_json(&report)["theme_rules"]["unmatched"][0]["listing"][0], "moss-card-title");
    }

    #[test]
    fn without_a_build_the_theme_rules_are_not_checked() {
        let dir = fixture();
        let report = audit(dir.path());
        assert_eq!(report.theme_rules, ThemeRules::NoBuild);
        assert!(render_text(&report).contains("Theme rules were not checked"));
        assert_eq!(to_json(&report)["theme_rules"]["checked"], false);
    }

    #[test]
    fn empty_site_says_nothing_found() {
        let dir = tempfile::tempdir().unwrap();
        assert!(render_text(&audit(dir.path())).ends_with("Nothing found.\n"));
    }

    #[test]
    fn a_finding_counts_and_a_plain_site_has_none() {
        let plain = tempfile::tempdir().unwrap();
        write(plain.path(), "index.md", "---\ntitle: Home\n---\n\nWelcome.\n");
        assert_eq!(audit(plain.path()).finding_kinds(), 0);
        let marked = tempfile::tempdir().unwrap();
        write(marked.path(), "index.md", "---\ntitle: Home\n---\n\nA [word]{.hl} here.\n\n<div>raw</div>\n");
        let report = audit(marked.path());
        assert_eq!(report.finding_kinds(), 2, "{:?}", report.page_markup);
        assert!(render_text(&report).contains("index.md:5  A [word]{.hl} here."), "{}", render_text(&report));
        let classed = tempfile::tempdir().unwrap();
        write(classed.path(), "index.md", "---\ntitle: Home\n---\n\n::: {.note}\nHi.\n:::\n");
        assert_eq!(audit(classed.path()).finding_kinds(), 1, "one classed div on one page is a finding");
    }
}
