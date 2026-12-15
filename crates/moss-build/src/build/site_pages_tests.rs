//! Core's `site_pages`, read from a folder's texts and bundle, must give every
//! page the facts the build gave it, on every snapshot fixture.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use moss_core::page::site_page::PageFacts;

/// What one build run knew once every page was read, keyed by site folder.
pub(crate) struct Captured {
    pub root_name: String,
    pub pages: BTreeMap<String, PageFacts>,
    /// Each listing host's own listing, by source path: what it asks the
    /// selector, and the addresses the build's selection gave.
    pub listings: BTreeMap<String, (Listing, Vec<String>)>,
    /// Each page's richness and listing cover by address, which core reads
    /// from the cards it draws rather than from its facts.
    pub cards: HashMap<String, (bool, bool)>,
    pub has_language_trees: bool,
    /// The kinds the build derived its terms from.
    pub kinds: Vec<crate::build::terms::TermKind>,
    /// Each page's term lines and place names, by source path.
    pub lines: BTreeMap<String, (Vec<moss_core::terms::lines::TermLine>, Option<String>)>,
    pub term_cards: TermCards,
    /// Each page's card extras, kicker and field actions by source path.
    pub card_fields: BTreeMap<String, CardFields>,
    /// Each page's declared fields by source path, after the folders' cascades.
    pub declared: BTreeMap<String, BTreeMap<String, moss_core::fields::TypedValue>>,
}

pub(crate) type CardFields = (Option<String>, Option<String>, Vec<(moss_core::page::card::CardAction, Option<String>)>);

/// What terms put on the build's cards, by address.
#[derive(Default)]
pub(crate) struct TermCards {
    pub cards: BTreeMap<String, moss_core::page::card::TermCardFacts>,
    pub credits: BTreeMap<String, String>,
    /// Each page's listing cover, and whether it says `cover: false`.
    pub covers: HashMap<String, (Option<String>, bool)>,
}

pub(crate) struct Listing {
    pub folder: String,
    pub flatten: bool,
    pub scoped: bool,
    pub edition: String,
    /// The build's own listing as shown: its addresses, style and group.
    pub shown: Option<(Vec<String>, moss_core::Resolved<String>, String)>,
}

/// The minute both sides order upcoming events against.
const NOW: &str = "2026-06-15T12:00";

fn now() -> chrono::NaiveDateTime {
    chrono::NaiveDateTime::parse_from_str(NOW, "%Y-%m-%dT%H:%M").unwrap()
}

static CAPTURED: Mutex<Vec<(PathBuf, Captured)>> = Mutex::new(Vec::new());

pub(crate) fn record(
    root: &crate::vault::paths::VaultRoot,
    docs: &[crate::build::types::ParsedDocument],
    terms: &crate::build::terms::TermIndex,
    project: &crate::types::content::ProjectStructure,
) {
    let pages = docs.iter().filter_map(|d| Some((d.source_path.clone()?, PageFacts::from_page(d)))).collect();
    // Core draws no term page's listing yet.
    let term_folders: std::collections::HashSet<&str> = terms.term_keys().chain(terms.roots_in_use()).collect();
    use crate::build::render::incremental::listing::{own_listing_key, Depth};
    let listings = docs.iter()
        .filter_map(|d| Some((d.source_path.clone()?, own_listing_key(d, docs)?)))
        .filter(|(_, key)| !term_folders.contains(key.folder_slug.as_str()))
        .map(|(path, key)| {
            let flatten = key.depth == Depth::All;
            let picked = crate::build::folder_embed::select_children_by_slug(&key.folder_slug, flatten, key.scope_default_tree, key.exclude_nav, &key.edition, docs, project);
            let shown = docs.iter().find(|d| d.source_path.as_deref() == Some(path.as_str()))
                .and_then(|host| crate::build::folder_embed::members::host_listing(host, docs, project, now()))
                .map(|o| (o.limited.iter().map(|d| d.url_path.clone()).collect(), o.style, o.group));
            let listing = Listing { folder: key.folder_slug, flatten, scoped: key.scope_default_tree, edition: key.edition, shown };
            (path, (listing, picked.iter().map(|d| d.url_path.clone()).collect()))
        })
        .collect();
    let cards = docs.iter()
        .map(|d| (d.url_path.clone(), (crate::build::folder_embed::is_rich_child(d), d.listing_cover().is_some())))
        .collect();
    let lines = docs.iter().filter_map(|d| Some((d.source_path.clone()?, (d.term_lines.clone(), d.place_names.clone())))).collect();
    let covers: HashMap<String, (Option<String>, bool)> = docs.iter()
        .map(|d| (d.url_path.clone(), (d.listing_cover().map(str::to_string), d.cover_opted_out)))
        .collect();
    let term_cards = TermCards {
        cards: moss_core::terms::cards::term_cards(docs, terms, |d| covers[&d.url_path].0.clone(), |d| covers[&d.url_path].1)
            .into_iter().map(|(i, card)| (docs[i].url_path.clone(), card)).collect(),
        credits: docs.iter().filter_map(|d| Some((d.url_path.clone(), d.card_extras.clone()?))).collect(),
        covers,
    };
    let card_fields = docs.iter().filter_map(|d| Some((d.source_path.clone()?, (d.card_extras.clone(), d.card_kicker.clone(), d.card_actions.clone())))).collect();
    let declared = docs.iter().filter_map(|d| Some((d.source_path.clone()?, d.declared.clone()))).collect();
    let captured = Captured { root_name: root.name().to_string(), pages, listings, cards, has_language_trees: project.has_language_trees, kinds: terms.kinds().to_vec(), lines, term_cards, card_fields, declared };
    if let Ok(mut all) = CAPTURED.lock() {
        all.push((root.path().to_path_buf(), captured));
    }
}

fn take(root: &Path) -> Option<Captured> {
    let mut all = CAPTURED.lock().ok()?;
    let i = all.iter().position(|(p, _)| p == root)?;
    Some(all.swap_remove(i).1)
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let dest = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &dest);
        } else {
            std::fs::copy(entry.path(), dest).unwrap();
        }
    }
}

fn site_files(root: &Path, dir: &Path, out: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            site_files(root, &path, out);
        } else if let Ok(rel) = path.strip_prefix(root) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

fn build(folder: &Path) {
    use crate::build::{run_pipeline, BuildTrigger, PipelineConfig, PluginMode};
    let path = folder.to_string_lossy().to_string();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let _ = rt.block_on(run_pipeline(PipelineConfig {
        root: crate::vault_root::VaultRoot::resolve(folder),
        progress: crate::build::stdout_sink(),
        plugins: PluginMode::Skip,
        watch: false,
        start_server: false,
        host: crate::cli::host::cli_host_ports(&crate::system::folder_session::FolderSession::new(std::path::PathBuf::from(&path))),
        trigger: BuildTrigger::Full,
        reason: None,
        exits_after_build: true,
        site_url_override: None,
        server_port: None,
        admission_epoch: None,
        live_port: None,
        rename_pairs: Vec::new(),
    }));
}

/// The trail or site name and the nav bar's page items, without the toggles
/// and the whitespace between tags.
fn masthead_of(html: &str) -> Option<String> {
    let start = html.find(r#"<div class="nav-left""#)?;
    let end = start + html[start..].find("</nav>")?;
    let mut out = html[start..end].to_string();
    if let Some(at) = out.find(r#"<button class="mobile-menu-button""#) {
        let close = at + out[at..].find("</button>")? + "</button>".len();
        out.replace_range(at..close, "");
    }
    Some(regex::Regex::new(r">\s+<").unwrap().replace_all(out.trim(), "><").into_owned())
}

/// The footer element without moss's colophon, links written from the site
/// root as the preview writes them, without the source marks only the preview
/// carries, and without the whitespace between tags.
fn footer_of(html: &str) -> String {
    let Some(start) = html.find(r#"<footer class="container">"#) else { return String::new() };
    let Some(end) = html[start..].find("</footer>") else { return String::new() };
    let out = &html[start..start + end + "</footer>".len()];
    let out = regex::Regex::new(r#"<div class="moss-colophon"[\s\S]*?</div>"#).unwrap().replace(out, "");
    let out = out.replace(r#"href="/"#, r#"href=""#);
    let out = regex::Regex::new(r#" data-source-file="[^"]*""#).unwrap().replace_all(&out, "");
    regex::Regex::new(r">\s+<").unwrap().replace_all(out.trim(), "><").into_owned()
}

/// A page's folder title, or nothing when it draws none.
fn folder_title_of(html: &str) -> String {
    let Some(start) = html.find(r#"<h1 class="moss-folder-title"#) else { return String::new() };
    html[start..].find("</h1>").map_or_else(String::new, |end| html[start..start + end + "</h1>".len()].to_string())
}

/// Where core's term cards and card credits over the preview's pages differ
/// from the build's; empty when they agree.
fn term_cards_report(name: &str, built: &TermCards, site: &moss_core::page::site_page::SitePages) -> String {
    let cover = |p: &PageFacts| built.covers.get(&p.url_path).cloned().unwrap_or_default();
    let cards: BTreeMap<String, _> = moss_core::terms::cards::term_cards(&site.pages, &site.terms, |p| cover(p).0, |p| cover(p).1)
        .into_iter().map(|(i, card)| (site.pages[i].url_path.clone(), card)).collect();
    let credits: BTreeMap<String, String> = site.pages.iter()
        .filter_map(|p| Some((p.url_path.clone(), moss_core::terms::cards::card_credits(p, site.terms.kinds())?)))
        .collect();
    let mut report = String::new();
    if cards != built.cards {
        report.push_str(&format!("{name} term cards\n  build {:?}\n  core  {cards:?}\n", built.cards));
    }
    if credits != built.credits {
        report.push_str(&format!("{name} credits\n  build {:?}\n  core  {credits:?}\n", built.credits));
    }
    report
}

/// The page texts and the bundle core reads from a built folder.
fn core_bundle(folder: &Path) -> (HashMap<String, String>, moss_core::page::SiteBundle) {
    let mut files = Vec::new();
    site_files(folder, folder, &mut files);
    let texts: HashMap<String, String> = files.iter()
        .filter(|f| moss_core::source_edit::policy::is_page_path(Path::new(f)))
        .filter_map(|f| Some((f.clone(), std::fs::read_to_string(folder.join(f)).ok()?)))
        .collect();
    let config_toml = std::fs::read_to_string(folder.join(".moss/config.toml")).ok();
    let places_toml = std::fs::read_to_string(folder.join(".moss/places.toml")).ok();
    let markdown: Vec<crate::types::content::FileInfo> = files.iter().filter(|f| f.ends_with(".md"))
        .map(|f| crate::types::content::FileInfo { path: f.clone(), file_type: "md".into(), size: 0, modified: None })
        .collect();
    let detected_lang = Some(crate::i18n::detect::resolve_site_lang(None, None, &markdown, &folder.to_string_lossy()).code);
    let (bundle, _) = moss_core::page::site_bundle(moss_core::page::SiteSources {
        files, texts: texts.clone(), config_toml, places_toml, detected_lang,
        detected: texts.iter().map(|(p, t)| (p.clone(), crate::i18n::detect::detected(t))).collect(),
        ..Default::default()
    });
    (texts, bundle)
}

/// Fixture × field mismatch counts, and the first few differing pages.
#[test]
fn core_site_pages_match_the_builds_pages_on_every_fixture() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/snapshot-sites");
    let mut names: Vec<String> = std::fs::read_dir(&fixtures).unwrap().flatten()
        .filter(|e| e.path().join("input").is_dir())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    let scratch = std::env::temp_dir().join(format!("moss_site_pages_{}", std::process::id()));
    let mut report = String::new();
    let mut failures = 0;
    let mut compared = 0;
    let mut mastheads = 0;
    let (mut no_expected_file, mut forced_trails, mut one_sided) = (0, 0, 0);
    let mut masthead_report = String::new();
    let (mut headings, mut explorer_roots, mut heading_report) = (0, 0, String::new());
    let (mut listings, mut listing_report) = (0, String::new());
    let (mut shown_rows, mut styles) = (0, std::collections::BTreeSet::new());
    let (mut term_lines, mut place_names, mut lines_report) = (0, 0, String::new());
    let (mut term_cards, mut credits, mut cards_report) = (0, 0, String::new());
    let (mut footers, mut footer_fills, mut footer_links, mut footer_report) = (0, 0, 0, String::new());
    for name in &names {
        let folder = scratch.join(name).join("site");
        copy_dir(&fixtures.join(name).join("input"), &folder);
        build(&folder);
        let root = crate::vault_root::VaultRoot::resolve(&folder);
        let Some(captured) = take(root.path()) else {
            report.push_str(&format!("{name}: no capture\n"));
            failures += 1;
            continue;
        };
        let (texts, bundle) = core_bundle(&folder);
        if bundle.terms != captured.kinds {
            report.push_str(&format!("{name}: term kinds\n  build {:?}\n  core  {:?}\n", captured.kinds, bundle.terms));
            failures += 1;
        }
        let site = moss_core::page::site_page::site_pages(&texts, &bundle, &captured.root_name);
        let inputs = bundle.clone().inputs();
        for (path, page) in site.paths.iter().zip(&site.pages) {
            let pretty = moss_core::resolve::output_url::to_pretty_url(&page.url_path);
            let Ok(html) = std::fs::read_to_string(fixtures.join(name).join("expected").join(pretty.trim_matches('/')).join("index.html")) else {
                no_expected_file += 1;
                continue;
            };
            // A places explorer root hides its title for the map, which the preview does not draw.
            let explorer_root = html.contains(r#"class="moss-place-map""#) && html.contains(r#"<h1 class="moss-folder-title visually-hidden""#);
            explorer_roots += usize::from(explorer_root);
            if page.is_folder_index && !explorer_root && !html.contains("moss-collection-cover") {
                let built = folder_title_of(&html).replace("[TEST_DIR]", &captured.root_name);
                let core = site.folder_heading(path, moss_core::frontmatter::body(&texts[path])).unwrap_or_default();
                headings += 1;
                if built != core {
                    heading_report.push_str(&format!("{name} {path}\n  build {built}\n  core  {core}\n"));
                }
            }
            let built = footer_of(&html);
            let core = footer_of(&site.footer(path, &texts, &inputs).unwrap_or_default());
            footers += 1;
            footer_fills += usize::from(!built.is_empty() && !built.starts_with(r#"<footer class="container"><p class="footer-default">"#));
            footer_links += usize::from(built.contains("footer-link"));
            if built != core {
                footer_report.push_str(&format!("{name} {path}\n  build {built}\n  core  {core}\n"));
            }
            // A page the build draws without a masthead (`header: none`, a bare page).
            let (Some(built), Some(core)) = (masthead_of(&html), site.masthead(path).as_deref().and_then(masthead_of)) else {
                one_sided += 1;
                continue;
            };
            // The fixtures spell the folder's name `[TEST_DIR]`; a trail forced
            // onto a places root, the one trail that shows the current page, is
            // not the preview's.
            let built = built.replace("[TEST_DIR]", &captured.root_name);
            if built.contains("breadcrumb-current") {
                forced_trails += 1;
                continue;
            }
            // The published page drops the editor's source annotations.
            let core = regex::Regex::new(r#" data-source-(file|fm)="[^"]*""#).unwrap().replace_all(&core, "").into_owned();
            mastheads += 1;
            if built != core {
                masthead_report.push_str(&format!("{name} {path}\n  build {built}\n  core  {core}\n"));
            }
        }
        assert_eq!(site.has_language_trees, captured.has_language_trees, "{name}: has_language_trees");
        for (path, (listing, built)) in &captured.listings {
            let Some(page) = site.paths.iter().position(|p| p == path).map(|i| &site.pages[i]) else { continue };
            let own = moss_core::page::listing::own_listing(page, &site.pages);
            let expected = moss_core::page::listing::OwnListing { folder: listing.folder.clone(), flatten: listing.flatten, scoped: listing.scoped };
            if own.as_ref() != Some(&expected) {
                listing_report.push_str(&format!("{name} {path}\n  build {expected:?}\n  core  {own:?}\n"));
                continue;
            }
            let core: Vec<String> = moss_core::page::listing::select(&expected.scope(&listing.edition), &site.pages, site.listing_site()).iter().map(|p| p.url_path.clone()).collect();
            listings += 1;
            if &core != built {
                listing_report.push_str(&format!("{name} {path}\n  build {built:?}\n  core  {core:?}\n"));
                continue;
            }
            let card = |p: &PageFacts| captured.cards.get(&p.url_path).copied().unwrap_or_default();
            let shown = moss_core::page::listing::host_listing(page, &site.pages, site.listing_site(), NOW, |p| card(p).0, |p| card(p).1)
                .map(|o| (o.limited.iter().map(|p| p.url_path.clone()).collect::<Vec<_>>(), o.style, o.group));
            if let Some((rows, style, group)) = &shown {
                shown_rows += rows.len();
                styles.insert(format!("{}/{group}", style.value));
            }
            if shown != listing.shown {
                listing_report.push_str(&format!("{name} {path} shown\n  build {:?}\n  core  {shown:?}\n", listing.shown));
            }
        }
        for (path, page) in site.paths.iter().zip(&site.pages) {
            let Some((built_lines, built_places)) = captured.lines.get(path) else { continue };
            let core = (moss_core::terms::lines::term_lines(page, &site.terms, site.site_lang), moss_core::terms::lines::place_names(page, &site.terms));
            term_lines += built_lines.len();
            place_names += usize::from(built_places.is_some());
            if (&core.0, &core.1) != (built_lines, built_places) {
                lines_report.push_str(&format!("{name} {path}\n  build {built_lines:?} {built_places:?}\n  core  {:?} {:?}\n", core.0, core.1));
            }
        }
        term_cards += captured.term_cards.cards.len();
        credits += captured.term_cards.credits.len();
        cards_report.push_str(&term_cards_report(name, &captured.term_cards, &site));
        let core: BTreeMap<String, PageFacts> = site.paths.into_iter().zip(site.pages).collect();
        assert!(!captured.pages.is_empty() || texts.is_empty(), "{name}: the build captured no pages");
        compared += captured.pages.len();
        let mut fields: BTreeMap<String, usize> = BTreeMap::new();
        let mut examples = Vec::new();
        for (path, built) in &captured.pages {
            let built_json = serde_json::to_value(built).unwrap();
            let core_json = core.get(path).map(|c| serde_json::to_value(c).unwrap());
            let Some(core_json) = core_json else {
                *fields.entry("<missing>".into()).or_default() += 1;
                examples.push(format!("  {path}: not in core's pages"));
                continue;
            };
            for (key, value) in built_json.as_object().unwrap() {
                if core_json.get(key) != Some(value) {
                    *fields.entry(key.clone()).or_default() += 1;
                    if examples.len() < 6 {
                        examples.push(format!("  {path} {key}: build {value} core {}", core_json.get(key).unwrap_or(&serde_json::Value::Null)));
                    }
                }
            }
        }
        for path in core.keys().filter(|p| !captured.pages.contains_key(*p)) {
            *fields.entry("<extra>".into()).or_default() += 1;
            if examples.len() < 6 {
                examples.push(format!("  {path}: only in core's pages"));
            }
        }
        if !fields.is_empty() {
            failures += 1;
            report.push_str(&format!("{name}: {fields:?}\n{}\n", examples.join("\n")));
        }
    }
    let _ = std::fs::remove_dir_all(&scratch);
    if let Ok(out) = std::env::var("SITE_PAGES_REPORT") {
        let _ = std::fs::write(out, &report);
    }
    if let Ok(out) = std::env::var("MASTHEAD_REPORT") {
        let _ = std::fs::write(out, &masthead_report);
    }
    eprintln!("folder headings compared {headings}, skipped: {explorer_roots} places explorer roots");
    eprintln!("mastheads compared {mastheads}, skipped: {forced_trails} forced places-root trails, {one_sided} without a masthead, {no_expected_file} pages without an expected file");
    assert!(compared > 0, "no page was compared");
    assert!(mastheads > 0, "no masthead was compared");
    assert!(headings > 0, "no folder heading was compared");
    eprintln!("listings compared {listings}, {shown_rows} rows shown, styles/groups {styles:?}");
    assert!(listings > 0, "no listing was compared");
    eprintln!("term lines compared {term_lines}, place names {place_names}");
    assert!(term_lines > 0 && place_names > 0, "no term line or place name was compared");
    assert!(lines_report.is_empty(), "core's term lines differ from the build's:\n{lines_report}");
    eprintln!("term cards compared {term_cards}, pages with credits {credits}");
    assert!(term_cards > 0 && credits > 0, "no term card or card credit was compared");
    assert!(cards_report.is_empty(), "core's term cards or credits differ from the build's:\n{cards_report}");
    assert!(listing_report.is_empty(), "core's listing selection differs from the build's:\n{listing_report}");
    assert!(heading_report.is_empty(), "the preview's folder heading differs from the build's:\n{heading_report}");
    assert!(masthead_report.is_empty(), "the preview's masthead differs from the build's:\n{masthead_report}");
    eprintln!("footers compared {footers}, {footer_fills} with a footer file, {footer_links} with page links");
    assert!(footer_fills > 0 && footer_links > 0, "no footer file or footer link list was compared");
    assert!(footer_report.is_empty(), "the preview's footer differs from the build's:\n{footer_report}");
    assert_eq!(failures, 0, "core's pages differ from the build's in {failures} of {} fixtures:\n{report}", names.len());
}

/// The kicker, meta fields and action links the build draws on a card are the ones the preview draws.
#[test]
fn core_draws_a_pages_card_fields_as_the_build_does() {
    let folder = std::env::temp_dir().join(format!("moss_site_pages_card_fields_{}", std::process::id()));
    let write = |rel: &str, text: &str| {
        let path = folder.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(".moss/config.toml", "schema_version = 6\n\n[site]\nlang = \"en\"\n\n[fields.kind]\ntype = \"choice\"\ncard = \"kicker\"\nof = { Study = \"A study\" }\n\n[fields.holder]\ntype = \"text\"\ncard = true\n\n[fields.ticket]\ntype = \"url\"\ntext = \"Tickets\"\ncard = true\nuntil = \"closes\"\n\n[fields.closes]\ntype = \"date\"\n");
    write("index.md", "---\ntitle: Home\n---\n");
    write("projects/index.md", "---\ntitle: Projects\n---\n");
    write("projects/a.md", "---\ntitle: Bridge\ndate: 2026-01-02\nkind: Study\nholder: Example *Archive*\nticket: https://example.com/t\ncloses: 2026-12-01\n---\nBody.\n");
    write("projects/b.md", "---\ntitle: Plain\ndate: 2026-01-01\n---\nBody.\n");
    build(&folder);
    let root = crate::vault_root::VaultRoot::resolve(&folder);
    let captured = take(root.path()).expect("the build captured the site");
    let (texts, bundle) = core_bundle(&folder);
    let site = moss_core::page::site_page::site_pages(&texts, &bundle, &captured.root_name);
    let mut inputs = bundle.inputs();
    inputs.now = NOW.to_string();
    let html = site.own_listing("projects/index.md", &texts, &inputs, None).expect("the folder's own listing");
    let (extras, kicker, actions) = &captured.card_fields["projects/a.md"];
    let (extras, kicker) = (extras.as_deref().expect("meta fields"), kicker.as_deref().expect("a kicker"));
    assert!(html.contains(extras) && html.contains(kicker), "the preview's card differs from the build's\n  build {extras} {kicker}\n  core  {html}");
    let [(action, until)] = actions.as_slice() else { panic!("one action: {actions:?}") };
    assert!(html.contains(&format!("href=\"{}\"", action.href)) && html.contains("Tickets"), "no action link: {html}");
    assert_eq!(until.as_deref(), Some("2026-12-01"));
    assert_eq!(captured.card_fields["projects/b.md"].1, None);
    let _ = std::fs::remove_dir_all(&folder);
}

/// A page's declared fields, with every folder's cascade applied, are the same in the build and in the preview.
#[test]
fn core_gives_a_page_the_declared_fields_the_build_does_through_nested_cascades() {
    let folder = std::env::temp_dir().join(format!("moss_site_pages_declared_cascade_{}", std::process::id()));
    let write = |rel: &str, text: &str| {
        let path = folder.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(".moss/config.toml", "schema_version = 6\n\n[site]\nlang = \"en\"\n\n[fields.kind]\ntype = \"choice\"\nof = { Study = \"A study\", Essay = \"An essay\" }\n\n[fields.holder]\ntype = \"text\"\n\n[fields.size]\ntype = \"number\"\n");
    write("index.md", "---\ntitle: Home\ncascade:\n  holder: Root Archive\n---\n");
    write("projects/index.md", "---\ntitle: Projects\ncascade:\n  kind: Study\n  size: wide\n---\n");
    write("projects/deep/index.md", "---\ntitle: Deep\ncascade:\n  kind: Essay\n  size: 4\n---\n");
    write("projects/a.md", "---\ntitle: A\ndate: 2026-01-05\n---\nBody.\n");
    write("projects/e.md", "---\ntitle: E\ndate: 2026-01-04\nholder:\n---\nBody.\n");
    write("projects/deep/b.md", "---\ntitle: B\ndate: 2026-01-03\n---\nBody.\n");
    write("projects/deep/c.md", "---\ntitle: C\ndate: 2026-01-02\nkind: Study\n---\nBody.\n");
    write("projects/deep/d.md", "---\ntitle: D\ndate: 2026-01-01\nkind:\n---\nBody.\n");
    build(&folder);
    let root = crate::vault_root::VaultRoot::resolve(&folder);
    let captured = take(root.path()).expect("the build captured the site");
    let (texts, bundle) = core_bundle(&folder);
    let site = moss_core::page::site_page::site_pages(&texts, &bundle, &captured.root_name);
    let decls = bundle.inputs().field_decls;
    for (path, built) in &captured.declared {
        let previewed = site.declared_fields(path, &texts, &decls).expect("a page the preview knows");
        assert_eq!(&previewed, built, "{path}: the preview's declared fields differ from the build's");
    }
    let kind = |path: &str| captured.declared[path].get("kind").map(|v| format!("{v:?}"));
    assert!(kind("projects/a.md").is_some_and(|k| k.contains("Study")) && kind("projects/deep/b.md").is_some_and(|k| k.contains("Essay")), "the fixture must cascade: {:?}", captured.declared);
    assert!(kind("projects/deep/c.md").is_some_and(|k| k.contains("Study")) && kind("projects/deep/d.md").is_none(), "own value and written blank win");
    assert!(!captured.declared["projects/a.md"].contains_key("size") && !captured.declared["projects/e.md"].contains_key("holder"), "a bad cascaded value and a blank are not declared");
    let _ = std::fs::remove_dir_all(&folder);
}
