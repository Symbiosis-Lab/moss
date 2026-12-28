//! Check and render a page from host-supplied site values, without a build.

pub mod site_sources;
pub mod block_names;
pub mod plugin_source;
pub mod site_config;
pub mod listing_style;
pub mod listing;
pub mod series;
pub mod site_page;
pub mod nav;
pub mod page_map;
pub mod inherit;
pub mod excerpt;
pub mod card;
pub mod card_pictures;
mod preview_cards;
pub use site_sources::{site_bundle, site_text_paths, home_file, SiteSources, PluginSource, Admission};

use crate::ast::{self, DefaultHooks, ParseConfig};
use crate::content_graph::ContentGraph;
use crate::frontmatter;
use crate::heading::{self, HeadingInputs, TitleOutcome};
use std::collections::HashMap;
use crate::resolve::md_extract::{extract_md_references, RefSyntax};
use crate::validation::{self, Diagnostic, Severity};

/// The site-context bundle a host receives (from the engine, or assembled
/// from the folder) and passes to every page check and render. One JSON
/// shape for every host: unknown fields are ignored, so it can grow.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct SiteBundle {
    /// Set by a host that versions the bundles it hands out; `site_bundle` leaves it unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub files: Vec<String>,
    pub lang: String,
    /// Whether the author declared `lang` (`[site] lang` or the home page's
    /// `lang:`). A declared language holds over every folder's vote.
    #[serde(default)]
    pub lang_declared: bool,
    /// The composed schema. When absent it is composed from the declarations, plugins and listing styles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<crate::schema::ContentSchema>,
    #[serde(default)]
    pub declared_name_lists: Vec<String>,
    /// The site's `[fields.<name>]` declarations, in declaration order.
    #[serde(default)]
    pub declared_fields: Vec<crate::fields::FieldDecl>,
    /// The term kinds, resolved from `[terms]` in the site language.
    #[serde(default)]
    pub terms: Vec<crate::terms::kinds::TermKind>,
    #[serde(default)]
    pub plugins: Vec<BundlePlugin>,
    #[serde(default)]
    pub listing_styles: Vec<String>,
    /// The site's own stylesheets, applied after moss's.
    #[serde(default)]
    pub theme_css: String,
    #[serde(default)]
    pub notes: HashMap<String, String>,
    /// The language a host's detector found in each page, by site-relative
    /// path, with the prose it read: the folder vote's input. A host fills it
    /// at call time from each page's current text; one with no detector
    /// leaves it empty, and folders then take only declared languages. This
    /// is the one intended difference between hosts.
    #[serde(default)]
    pub detected: std::collections::BTreeMap<String, crate::i18n::vote::Detected>,
    /// The derive cache's record for each embedded file whose current content
    /// has been derived, keyed by its site-relative path. A host fills it at
    /// call time: it hashes each embedded file's current bytes and reads the
    /// synced derive cache by that hash and `derive:<plugin>/<derivation>`, so an
    /// edited file reads as pending. Never persisted.
    #[serde(default)]
    pub derived: std::collections::BTreeMap<String, crate::resolve::embeds::derived::DerivedRecord>,
    /// Each file extension a plugin derives text from, with the fragments
    /// its derivation may produce: the first plugin by name, then the first
    /// derivation by id, to accept the extension owns it.
    #[serde(default)]
    pub derivable: std::collections::BTreeMap<String, Vec<String>>,
    /// `[site].math`; unset means on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub math: Option<bool>,
    /// `[site].series_position`; unset means on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub series_position: Option<bool>,
    /// `[site].children_count` as language pairs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children_count: Vec<(String, String)>,
    /// `[build].passthrough`, in order.
    #[serde(default)]
    pub passthrough: Vec<String>,
    /// `[build].plain` and `[build].guest`.
    #[serde(default)]
    pub plain: crate::frontmatter::plain_folders::PlainFolders,
}

/// One installed plugin's frontmatter fields, as a bundle carries them.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct BundlePlugin {
    pub name: String,
    pub fields: HashMap<String, crate::schema::FieldDefinition>,
    /// Short names of the blocks this plugin declares.
    #[serde(default)]
    pub blocks: Vec<String>,
}

impl SiteBundle {
    /// The declarations as the schema takes them.
    pub fn field_definitions(&self) -> Vec<(String, crate::schema::FieldDefinition)> {
        self.declared_fields.iter().filter_map(|d| Some((d.name.clone(), d.definition()?))).collect()
    }

    /// The inputs a check or render takes, composing the schema if the bundle has none.
    pub fn inputs(self) -> SiteInputs {
        let definitions = self.field_definitions();
        let schema = self.schema.unwrap_or_else(|| {
            let plugins: Vec<_> = self.plugins.iter()
                .map(|p| crate::schema::PluginSchema { name: &p.name, fields: Some(&p.fields) })
                .collect();
            crate::schema::compose_schema(&self.declared_name_lists, &crate::terms::kinds::published_values(&self.terms), &definitions, &plugins, &self.listing_styles).0
        });
        let blocks = block_names::BlockNames::from_contributions(self.plugins.iter().flat_map(|p| {
            p.blocks.iter().map(|short| (p.name.as_str(), short.as_str()))
        }));
        SiteInputs { files: self.files, notes: self.notes, schema, lang: self.lang, blocks, terms: self.terms, field_decls: self.declared_fields, children_count: self.children_count, root_name: None, now: String::new() }
    }
}

/// What a host knows about the site, as values.
pub struct SiteInputs {
    /// Site-relative paths of every file, for link resolution.
    pub files: Vec<String>,
    /// Site-relative paths to the source text of notes this page embeds.
    pub notes: HashMap<String, String>,
    /// The composed schema: built-in, site and plugin fields.
    pub schema: crate::schema::ContentSchema,
    /// BCP-47-ish language tag from the site configuration.
    pub lang: String,
    /// Fence names the installed plugins own.
    pub blocks: block_names::BlockNames,
    /// The site's term kinds.
    pub terms: Vec<crate::terms::kinds::TermKind>,
    /// The site's `[fields.<name>]` declarations, which a listing's cards draw by their `card`.
    pub field_decls: Vec<crate::fields::FieldDecl>,
    /// `[site].children_count` as language pairs: what a listing's cards
    /// count in when its page sets no `children_count:`.
    pub children_count: Vec<(String, String)>,
    /// The site folder's name, for its home page's title.
    pub root_name: Option<String>,
    /// The host's clock as `YYYY-MM-DDTHH:MM`, which decides whether an event
    /// has ended; empty reads every event as not yet ended.
    pub now: String,
}

/// Check frontmatter, moss syntax and page links. Lines count from the file's start.
pub fn check_page(source_path: &str, text: &str, site: &SiteInputs) -> Vec<Diagnostic> {
    let mut diagnostics = check_frontmatter(text, site);
    let body = frontmatter::body(text);
    let offset = line_at(text, text.len() - body.len()) - 1;
    diagnostics.extend(check_syntax(body, offset, site));

    let graph = graph(site);
    for reference in extract_md_references(body) {
        let (target, _) = split_suffix(&reference.text);
        if !is_local_target(target) {
            continue;
        }
        let mut doubt = None;
        let missing = match reference.syntax {
            RefSyntax::MarkdownLink { .. } | RefSyntax::Definition { .. } =>
                crate::source_edit::policy::is_page_path(std::path::Path::new(target)) && graph.resolve_path(target, source_path).is_none(),
            RefSyntax::MarkdownImage { .. } | RefSyntax::StructuralAsset => false,
            _ => {
                let (found, warning) = crate::resolve::fuzzy_path::resolve_wikilink_warned(target, &graph, source_path);
                doubt = warning;
                found == crate::resolve::fuzzy_path::ResolvedRef::Unresolved
            }
        };
        if let Some(message) = missing.then(|| format!("unresolved link `{}`", reference.text)).or(doubt) {
            diagnostics.push(diagnostic(Severity::Warning, message, Some(offset + line_at(body, reference.byte_from))));
        }
    }
    diagnostics
}

fn check_frontmatter(text: &str, site: &SiteInputs) -> Vec<Diagnostic> {
    let span = frontmatter::frontmatter_span(text);
    let parsed = frontmatter::parse(text);
    if let Some(message) = parsed.frontmatter_error {
        let offset = span.as_ref().map_or(0, |s| line_at(text, s.fields.start) - 1);
        let line = message.rsplit_once(" at line ")
            .and_then(|(_, tail)| leading_number(tail))
            .map(|line| offset + line);
        return vec![diagnostic(Severity::Error, message, line)];
    }
    let fields = if span.as_ref().is_some_and(|s| s.kind == frontmatter::FrontmatterKind::Simplified) {
        frontmatter::frontmatter_map(text)
    } else {
        parsed.frontmatter
    };
    let mut diagnostics = validation::validate_frontmatter(&fields, &site.schema);
    let spans = field_spans(text);
    for item in &mut diagnostics {
        if let Some(field) = spans.iter().find(|field| Some(field.key.as_str()) == item.path.as_deref()) {
            item.line = Some(field.line);
        }
    }
    diagnostics
}

/// A top-level frontmatter key, with one-based line and UTF-8 byte offsets.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct FieldSpan {
    pub key: String,
    pub line: usize,
    pub from: usize,
    pub to: usize,
}

/// A one-page preview as hosts receive it: a full document, its title and the
/// renderer's diagnostics. Page checks come from [`check_page`].
#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PagePreview {
    /// [`content_hash`] of the text this render came from.
    pub revision: String,
    pub html: String,
    pub title: String,
    pub diagnostics: Vec<crate::validation::EditorDiagnostic>,
}

/// The top-level frontmatter keys the parser read, where they are written.
pub fn field_spans(text: &str) -> Vec<FieldSpan> {
    let fields = frontmatter::frontmatter_map(text);
    frontmatter::key_spans(text).into_iter()
        .filter(|(key, _)| fields.contains_key(key))
        .map(|(key, range)| FieldSpan { key, line: line_at(text, range.start), from: range.start, to: range.end })
        .collect()
}

/// Each top-level shortcode block is parsed on its own, so the parser's
/// line-less warnings belong to that block's opening line.
fn check_syntax(body: &str, offset: usize, site: &SiteInputs) -> Vec<Diagnostic> {
    // Built-in definitions are empty, so these are the plugin shortcodes: the
    // parser does not know them, and their bodies are the plugin's to judge.
    let plugin = |name: &str| site.schema.shortcodes.as_ref().is_some_and(|s| s.definitions.contains_key(name));
    let mut diagnostics = Vec::new();
    let mut rest = body.as_bytes().to_vec();
    for block in &ast::editor_scan::editor_scan(body).blocks {
        let range = block.open.from as usize..block.close.to as usize;
        let open_line = offset + line_at(body, range.start);
        for divider in block.dividers.iter().filter(|d| d.legacy) {
            diagnostics.push(legacy_divider(offset + line_at(body, divider.range.from as usize)));
        }
        if let Some(bytes) = rest.get_mut(range.clone()) {
            bytes.iter_mut().filter(|b| **b != b'\n').for_each(|b| *b = b' ');
        }
        if plugin(&block.name) {
            continue;
        }
        let source = body.get(range).unwrap_or_default();
        let mut quoted_lines = HashMap::new();
        for message in parse_warnings(source, open_line - 1, site) {
            // The scan already placed a hint on each legacy divider.
            if !message.starts_with("`---` on line ") {
                let line = message_line(&message).or_else(|| quoted_opener_line(source, &message, open_line, &mut quoted_lines)).unwrap_or(open_line);
                diagnostics.push(diagnostic(Severity::Warning, message, Some(line)));
            }
        }
    }
    // Blanking whole fence lines with ASCII keeps the bytes valid UTF-8.
    let rest = String::from_utf8(rest).unwrap_or_default();
    for message in parse_warnings(&rest, offset, site) {
        let line = message_line(&message);
        diagnostics.push(diagnostic(Severity::Warning, message, line));
    }
    diagnostics
}

/// The line inside `source` (which starts at `first_line`) that opens with a
/// `:::` fence the message quotes, so a nested block's warning is not pinned
/// to its outer block.
fn quoted_opener_line(source: &str, message: &str, first_line: usize, used: &mut HashMap<String, usize>) -> Option<usize> {
    message.split('`').skip(1).step_by(2).filter(|quote| quote.starts_with(":::")).find_map(|quote| {
        let count = used.entry(quote.to_string()).or_default();
        let line = source.lines().enumerate()
            .filter(|(_, line)| line.trim_start().starts_with(quote))
            .nth(*count).map(|(index, _)| first_line + index);
        *count += usize::from(line.is_some());
        line
    })
}

fn parse_warnings(source: &str, line_offset: usize, site: &SiteInputs) -> Vec<String> {
    ast::parse_with_config(source, &ParseConfig { warning_line_offset: line_offset, blocks: Some(&site.blocks), ..parse_config() }).warnings
}

fn legacy_divider(line: usize) -> Diagnostic {
    diagnostic(Severity::Hint, "use `+++` instead of `---` between grid cells".into(), Some(line))
}

fn diagnostic(severity: Severity, message: String, line: Option<usize>) -> Diagnostic {
    Diagnostic { severity, message, path: None, line, column: None }
}

fn message_line(message: &str) -> Option<usize> {
    let tail = message.strip_prefix("line ")
        .or_else(|| message.split_once(" on line ").map(|(_, tail)| tail))?;
    leading_number(tail)
}

fn leading_number(tail: &str) -> Option<usize> {
    tail.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

fn line_at(text: &str, byte: usize) -> usize {
    text.bytes().take(byte).filter(|b| *b == b'\n').count() + 1
}

fn graph(site: &SiteInputs) -> ContentGraph {
    ContentGraph::from_paths(&site.files.iter().map(String::as_str).collect::<Vec<_>>())
}

fn parse_config() -> ParseConfig<'static> {
    ParseConfig { math: true, hard_line_breaks: true, ..Default::default() }
}

/// The identity of a page's exact bytes: lowercase hex SHA-256. The engine's
/// save names its base revision with it and a preview carries it, so a host
/// can tell which text a render came from. mtimes are not used, because a
/// sync client can restore an older one and two writes can share a millisecond.
pub fn content_hash(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}

/// A page's resolved title and rendered body, without site chrome.
pub struct RenderedPage {
    pub title: String,
    pub title_outcome: TitleOutcome,
    pub body_html: String,
    pub diagnostics: Vec<Diagnostic>,
}

impl RenderedPage {
    /// The body with the article title the build draws above it, if any.
    pub fn article_html(&self) -> String {
        match self.title_outcome {
            TitleOutcome::None => self.body_html.clone(),
            outcome => heading::inject_article_title_h1(&self.body_html, &self.title, false, outcome == TitleOutcome::Hidden),
        }
    }
}

/// Site-relative note paths needed to expand this page's transclusions.
/// A host can read these paths into `SiteInputs::notes` before rendering.
/// Paths are unique and in first-use order; links and media are excluded.
pub fn embedded_notes(source_path: &str, text: &str, site: &SiteInputs) -> Vec<String> {
    // Resolved before source preparation, as render_page and the build do, so
    // discovery names exactly the notes rendering will ask for.
    let resolved = crate::resolve::resolve_content(source_path, frontmatter::body(text), &graph(site), &|_| None);
    let mut paths = Vec::new();
    for (path, _) in resolved.embed_deps {
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    paths
}

/// Render one page using the default math and diagram hooks.
///
/// It knows no picture sizes, so a wide opening picture the build makes the
/// page's banner stays in the body here, with the title above it.
pub fn render_page(source_path: &str, text: &str, site: &SiteInputs) -> RenderedPage {
    render(source_path, text, site, false, false)
}

/// [`render_page`] for a preview beside the editor: each block carries
/// `data-source-line`, the editor's line it was written on, which the preview
/// scrolls to as the editor scrolls.
pub fn render_page_for_editor(source_path: &str, text: &str, site: &SiteInputs) -> RenderedPage {
    render(source_path, text, site, false, true)
}

/// Render the body a slot's source draws into the slot: a page that is also a
/// page gives the same fill a slot-only file does, without its title.
pub(crate) fn render_fill(source_path: &str, text: &str, site: &SiteInputs) -> RenderedPage {
    render(source_path, text, site, true, false)
}

fn render(source_path: &str, text: &str, site: &SiteInputs, as_fill: bool, source_lines: bool) -> RenderedPage {
    let fields = frontmatter::frontmatter_map(text);
    let ParsedPage { mut doc, markdown, diagnostics } = parse_page(source_path, text, site, &graph(site), source_lines);
    let role = nav::slot::SourceRole::of(source_path, fields.get("partial").and_then(|v| v.as_bool()) == Some(true), fields.get("slot").and_then(|v| v.as_str()));
    let role = if as_fill { role.fill_of_page().unwrap_or(role) } else { role };
    let closes_page = role.closes_page(&doc);
    role.prepare_fill(&mut doc, closes_page);
    let inputs = HeadingInputs {
        file_path: source_path,
        frontmatter_title: fields.get("title").and_then(|v| v.as_str()),
        body_markdown: &markdown,
        root_folder_name: site.root_name.as_deref(),
        is_home_override: fields.get("home").and_then(|v| v.as_bool()) == Some(true),
        slot_only: role.slot_only,
        dated: fields.contains_key("date") || fields.contains_key("start"),
    };
    let title = heading::compute(inputs).text;
    let title_outcome = heading::article_title_outcome(inputs, fields.get("nav").and_then(|v| v.as_bool()) == Some(true));
    RenderedPage { title, title_outcome, diagnostics, body_html: ast::render_document(&doc, &DefaultHooks::new()) }
}

/// A page's body parsed and resolved as the preview draws it, with what the
/// parse and the resolver warned about.
struct ParsedPage {
    doc: ast::Document,
    markdown: String,
    diagnostics: Vec<Diagnostic>,
}

fn parse_page(source_path: &str, text: &str, site: &SiteInputs, graph: &ContentGraph, source_lines: bool) -> ParsedPage {
    let body = frontmatter::body(text);
    let offset = line_at(text, text.len() - body.len()) - 1;
    let resolved = crate::resolve::resolve_content_mapped(
        source_path, body, graph, &|path| site.notes.get(path).cloned(),
        &crate::resolve::embeds::MarkerHandlers::new(), &crate::asset_snapshot::AssetSnapshot::new(), None, source_lines,
    );
    let (markdown, warnings, map) = crate::resolve::prepare_markdown_source_mapped(&resolved.content_markdown, offset, resolved.line_map.as_ref());
    let mut diagnostics: Vec<_> = warnings.into_iter().map(|message| {
        let line = message_line(&message);
        diagnostic(Severity::Warning, message, line)
    }).collect();
    let mut doc = ast::parse_with_config(&markdown, &ParseConfig {
        warning_line_offset: offset,
        blocks: Some(&site.blocks),
        emit_source_lines: source_lines,
        source_lines: map.as_ref().map(|map| crate::resolve::embeds::line_map::SourceLines { map, skip: 0 }),
        ..parse_config()
    });
    diagnostics.extend(doc.warnings.iter().map(|message| diagnostic(Severity::Warning, message.clone(), message_line(message))));
    let resolution = ast::resolve_document(
        &mut doc, &crate::asset_snapshot::AssetSnapshot::new(), Some(graph), source_path,
        parse_config().implicit_figure, &|target| page_url(target, source_path, graph),
    );
    // Graph resolution pins assets and rooted links before the host mapper runs.
    // A preview's base is the site root, so those URLs must also use that base.
    ast::visit_urls_mut(&mut doc, |url| {
        if let ast::Url::Resolved(url) = url {
            if url.href.starts_with('/') && !url.href.starts_with("//") {
                url.href = url.href.trim_start_matches('/').to_string();
                if url.href.is_empty() { url.href = "./".into(); }
            }
        }
    });
    diagnostics.extend(resolved.diagnostics.into_iter().chain(resolution.diagnostics).map(|d| {
        // `path` names a frontmatter field in every diagnostic; the message names the reference.
        Diagnostic { severity: Severity::Warning, message: d.message, path: None, line: None, column: None }
    }));
    ParsedPage { doc, markdown, diagnostics }
}

/// The pictures a page's body gives its listing card, read from its text as
/// the preview draws it, with the opening hero lifted out first.
pub(crate) fn page_pictures(source_path: &str, text: &str, site: &SiteInputs, graph: &ContentGraph) -> card_pictures::PagePictures {
    let mut doc = parse_page(source_path, text, site, graph, false).doc;
    let hero = ast::extract_hero(&mut doc, &DefaultHooks::new()).and_then(|h| h.image_url);
    card_pictures::PagePictures::of(&doc, hero)
}

fn split_suffix(target: &str) -> (&str, &str) {
    let split = target.find(['#', '?']).unwrap_or(target.len());
    (target.get(..split).unwrap_or(target), target.get(split..).unwrap_or_default())
}

fn is_local_target(target: &str) -> bool {
    !target.is_empty() && !target.starts_with("//") && !target.contains(':')
}

fn page_url(raw: &str, source_path: &str, graph: &ContentGraph) -> String {
    let (target, suffix) = split_suffix(raw.strip_prefix("moss-resolved:").unwrap_or(raw));
    if !is_local_target(target) {
        return raw.to_string();
    }
    let from = if raw.starts_with("moss-resolved:") { "" } else { source_path };
    let Some(path) = graph.resolve_path(target, from) else {
        return raw.to_string();
    };
    format!("{}{suffix}", ast::transform_markdown_link(path.trim_start_matches('/')))
}

/// Wrap rendered content in the published article shell for a host preview pane, below
/// `masthead` (empty for none). It carries no stylesheet: the host adds the site's once, since
/// it is the same for every page, before the document's only `</head>`.
pub fn preview_document(page: &RenderedPage, masthead: &str, footer: &str, lang: &str, base_href: &str) -> String {
    let title = &page.title;
    let body = page.article_html();
    format!(
        "<!doctype html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><base href=\"{}\"><title>{}</title></head><body>{masthead}<main id=\"main-content\" tabindex=\"-1\"><article class=\"container\">{}</article></main>{footer}</body></html>",
        crate::media::html_escape_attr(lang), crate::media::html_escape_attr(base_href),
        crate::media::html_escape_text(title), body,
    )
}

#[cfg(test)]
#[path = "page_tests.rs"]
mod tests;
