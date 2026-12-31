//! Email newsletter renderer and send commands.
//!
//! Converts article markdown to email-safe HTML with inline styles.
//! No external CSS — all styles are inlined for maximum email client compatibility.
//! Absolute image URLs, unsubscribe footer, and optional preview text.

use regex::Regex;
use std::sync::LazyLock;
use crate::build::markdown::html_post::accept_criticmarkup;
use moss_core::ast::{parse_with_config, render_plain_text, Document, ParseConfig};

mod blocks;
pub(crate) mod publish_guard;
use blocks::{render_email_body_html, resolve_document_urls, UrlBase};
pub use blocks::ArticleVault;

/// Render markdown to email-safe HTML and plain text.
///
/// Returns `(html, plain_text)`.
///
/// `posts`/`page_scope` route `:::recent` blocks through the typed-AST
/// renderer. Other shortcodes (`:::subscribe`, `:::grid`, `:::callout`) are
/// stripped — they are not text-bearing in an email context. Callers that don't care about `:::recent` (e.g. the
/// welcome / confirmation email path) pass `None, ""`.
///
/// `math` is the site's `[site].math` (absent key => true, as on the web).
/// Email must honor it for the same reason the website does — see
/// `email_parser_options`.
///
/// `hard_line_breaks` is the site's `[site].hard_line_breaks` (absent key
/// => true, as on the web). On the web it is a post-parse AST transform —
/// not a pulldown `Options` bit — so `email_parser_options` cannot carry
/// it; it is threaded explicitly to the HTML walker's `SoftBreak` arm.
/// The plain-text walker needs no flag: `\n` is already a visible break
/// in plain text under either setting.
///
/// `article_url` is the article's OWN published URL (the send path passes
/// the address the last publish serves it at). Both walkers hand it to `resolve_url` so a
/// same-page `#fragment` destination resolves to this article rather than
/// to the site homepage. When it is not empty both parts open with a
/// "Read on the web" link to it, inside the card.
///
/// `vault` is the article's vault. With it, images resolve through the
/// content graph the site build uses; without it (welcome / confirmation
/// mail, which have no vault) a relative image keeps the old
/// `{site}/{path as typed}` shape.
#[allow(clippy::too_many_arguments)]
pub fn render_email_html(
    markdown: &str,
    site_url: &str,
    site_name: &str,
    preview_text: &str,
    unsubscribe_url: &str,
    posts: Option<&[crate::build::types::ParsedDocument]>,
    page_scope: &str,
    math: bool,
    hard_line_breaks: bool,
    article_url: &str,
    vault: Option<&ArticleVault>,
) -> (String, String) {
    // An email body carries no frontmatter, so any leading fenced block is
    // residue (drafts saved by older builds carry the article's, sometimes
    // twice) and would render as a rule plus a heading. Only YAML mapping
    // blocks are dropped: this is prose, not an article file, and the
    // simplified dialect would swallow a real opening line.
    let markdown = strip_leading_yaml_blocks(markdown);

    // Single expansion pass: the HTML and plain-text walkers both receive
    // the same markdown source (with :::recent expanded and other :::name
    // blocks stripped). The HTML walker renders the markdown bullet list
    // into <ul><li>; the plain-text walker renders it into dashed bullets.
    // No duplicate regex + string-building work.
    let expanded = expand_recent_then_strip(markdown, posts, page_scope);
    // Strip CriticMarkup before converting to HTML — defense-in-depth so
    // authoring annotations (comments, deletions) never leak into sent emails.
    // Mirrors the "accept all" mode the website build applies in pipeline.rs.
    let accepted = accept_criticmarkup(&expanded);
    let body = markdown_to_email_body(
        accepted.as_ref(),
        site_url,
        math,
        hard_line_breaks,
        article_url,
        vault,
    );
    let plain = markdown_to_plain_text(
        accepted.as_ref(),
        site_url,
        unsubscribe_url,
        site_name,
        math,
        article_url,
        vault,
    );

    let accepted_preview = accept_criticmarkup(preview_text);
    let preview_span = if accepted_preview.trim().is_empty() {
        String::new()
    } else {
        format!(
            r#"<span style="display:none;max-height:0;overflow:hidden;mso-hide:all;">{}</span>"#,
            moss_core::media::html_escape(accepted_preview.as_ref())
        )
    };

    let footer = if unsubscribe_url.is_empty() {
        format!(
            r#"<div style="max-width: 560px; margin: 16px auto 0; text-align: center; color: #999; font-size: 12px;">
<p>You received this because you subscribed to {site_name}.</p>
<p><a href="{{{{UNSUBSCRIBE_URL}}}}" style="color: #999;">Unsubscribe</a></p>
</div>"#,
            site_name = moss_core::media::html_escape(site_name),
        )
    } else {
        format!(
            r#"<div style="max-width: 560px; margin: 16px auto 0; text-align: center; color: #999; font-size: 12px;">
<p>You received this because you subscribed to {site_name}.</p>
<p><a href="{unsubscribe_url}" style="color: #999;">Unsubscribe</a></p>
</div>"#,
            site_name = moss_core::media::html_escape(site_name),
            unsubscribe_url = moss_core::media::html_escape(unsubscribe_url),
        )
    };

    let read_on_web = if article_url.is_empty() {
        String::new()
    } else {
        format!(
            r#"<p style="text-align:right;margin:0 0 1em;"><a href="{}" style="color:#888;font-size:.9em;">Read on the web</a></p>
"#,
            moss_core::media::html_escape(article_url)
        )
    };

    let html = format!(
        r#"<!DOCTYPE html>
<html>
<head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1.0"></head>
<body style="font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif; margin: 0; padding: 40px 20px; background: #f5f5f5;">
{preview_span}
<div style="max-width: 560px; margin: 0 auto; background: #ffffff; border-radius: 4px; padding: 40px;">
{read_on_web}{body}
</div>
{footer}
</body>
</html>"#,
        preview_span = preview_span,
        read_on_web = read_on_web,
        body = body,
        footer = footer,
    );
    let plain = if article_url.is_empty() { plain } else { format!("Read on the web: {article_url}\n\n{plain}") };

    (html, plain)
}

static SHORTCODE_BLOCK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?ms)^:::[\w-]+.*?^:::[\s]*$\n?").unwrap()
});

// Captures the leading `:::recent` line (with optional args) AND the body
// up to the closing fence. Used to identify which `:::name` block is the
// one we expand, then locate the same span in the original text via the
// match offsets.
static RECENT_BLOCK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?ms)^:::recent\b([^\n]*)\n(.*?)^:::[\s]*$\n?").unwrap()
});

/// Expand `:::recent` blocks to a markdown bullet list inline; strip every
/// other `:::name` block. Returns the rewritten markdown ready for both
/// the HTML and plain-text email walkers.
///
/// The HTML email walker strips `Event::Html` for client-safety (see
/// `markdown_to_email_body`), so we cannot inject raw `<ul class="moss-recent">`.
/// A markdown bullet list is rendered correctly by both walkers and matches
/// the visual intent (title link + date + description) used by
/// `recent::render_html` on the web side.
fn expand_recent_then_strip(
    markdown: &str,
    posts: Option<&[crate::build::types::ParsedDocument]>,
    page_scope: &str,
) -> String {
    use crate::build::markdown::recent;
    use moss_core::ast::shortcode_extract::parse_recent_args;

    let mut out = String::new();
    let mut cursor = 0usize;
    for cap in RECENT_BLOCK_RE.captures_iter(markdown) {
        let whole = cap.get(0).unwrap();
        out.push_str(markdown.get(cursor..whole.start()).unwrap_or_default());
        cursor = whole.end();
        let args_line = cap.get(1).map(|m| m.as_str()).unwrap_or("");
        let fallback = cap.get(2).map(|m| m.as_str()).unwrap_or("").trim();

        // No posts available (e.g., welcome email) — emit fallback (or
        // nothing) and move on. We still consume the span so the second
        // strip pass below doesn't see it.
        let Some(posts) = posts else {
            if !fallback.is_empty() {
                out.push_str(fallback);
                out.push_str("\n\n");
            }
            continue;
        };
        // `parse_recent_args(args, body)` returns `RecentShortcode` directly
        // (no Result/Option). Body is unused here — the fallback span is
        // already captured in the surrounding `fallback` local.
        let args = parse_recent_args(args_line, "");
        let now = chrono::Utc::now();
        let query = recent::resolve_query(&args, now);
        let matched = recent::query_posts(posts, &query, page_scope);
        if matched.is_empty() {
            if !fallback.is_empty() {
                out.push_str(fallback);
                out.push_str("\n\n");
            }
            continue;
        }
        emit_recent_as_markdown_list(&matched, &mut out);
    }
    out.push_str(markdown.get(cursor..).unwrap_or_default());

    // Now strip any remaining `:::name ... :::` blocks. `:::recent` is
    // already gone (we consumed its span above).
    SHORTCODE_BLOCK_RE.replace_all(&out, "").to_string()
}

/// Emit the recent-posts list as a markdown bullet list so the email
/// walker renders proper `<ul><li>` + linked titles.
///
/// We don't inject the moss-recent <ul> directly: the body walker strips
/// raw HTML events (line 308 in this file) for client-safety, and the
/// plain-text walker can't render HTML at all. A markdown list is
/// rendered correctly by both walkers and matches the visual intent
/// (title link + date + description) used by `recent::render_html` on
/// the web side.
fn emit_recent_as_markdown_list(
    matched: &[&crate::build::types::ParsedDocument],
    out: &mut String,
) {
    for p in matched {
        let title = p.title.replace('[', "\\[").replace(']', "\\]");
        let href = p.url_path.trim_start_matches('/');
        out.push_str(&format!("- [{title}](/{href})"));
        if let Some(date) = p.date.as_deref() {
            if !date.is_empty() {
                out.push_str(&format!(" ({date})"));
            }
        }
        if let Some(desc) = p.description.as_deref() {
            if !desc.is_empty() {
                out.push_str(&format!(" — {desc}"));
            }
        }
        out.push('\n');
    }
    out.push('\n');
}

/// `ParseConfig` shared by both email lowerings: `implicit_figure:
/// false` keeps an image-only paragraph a plain `Block::Paragraph` instead of
/// promoting to `Block::Figure` — email has never had `<figure>`/
/// `<figcaption>` chrome (every paragraph, image-only or not, got the same
/// `<p>`/inline-image treatment), and turning figures on would be a new,
/// untested shape nobody asked for.
fn email_parse_config(math: bool, hard_line_breaks: bool) -> ParseConfig<'static> {
    ParseConfig {
        math,
        hard_line_breaks,
        implicit_figure: false,
        ..Default::default()
    }
}

/// Convert markdown to email-safe HTML body with inline styles.
///
/// **Note:** Caller (i.e. `render_email_html`) is expected to pre-process
/// `:::shortcode` blocks via `expand_recent_then_strip` before passing
/// markdown here. `:::recent` blocks are expanded to a markdown list and
/// all other `:::name ... :::` blocks are stripped.
fn markdown_to_email_body(
    markdown: &str,
    site_url: &str,
    math: bool,
    hard_line_breaks: bool,
    article_url: &str,
    vault: Option<&ArticleVault>,
) -> String {
    let config = email_parse_config(math, hard_line_breaks);
    let doc = parse_resolved(markdown, &config, &UrlBase { site_url, article_url, vault });
    let lang = moss_build::i18n::detect::detect_language(markdown).unwrap_or_default();
    render_email_body_html(&doc, site_url, lang)
}

/// Parse `markdown` and resolve its URLs: the one step both walkers share.
///
/// With a vault, wikilink embeds are dispatched first, exactly as the site
/// build does before `resolve_urls`, so `![[photo.jpg|a caption]]` reaches the
/// resolver as the file `photo.jpg` rather than as the literal text
/// `photo.jpg|a caption`.
fn parse_resolved(markdown: &str, config: &ParseConfig, base: &UrlBase) -> Document {
    let mut doc = parse_with_config(markdown, config);
    if let Some(vault) = base.vault {
        moss_core::ast::dispatch_wikilink_embeds(
            &mut doc,
            &moss_core::asset_snapshot::AssetSnapshot::new(),
            vault.graph(),
            vault.source_path(),
        );
    }
    resolve_document_urls(&mut doc, base);
    doc
}

/// Produce a plain-text version of the email.
fn markdown_to_plain_text(
    markdown: &str,
    site_url: &str,
    unsubscribe_url: &str,
    site_name: &str,
    math: bool,
    article_url: &str,
    vault: Option<&ArticleVault>,
) -> String {
    // `hard_line_breaks` has no plain-text-visible effect either way: a
    // `SoftBreak` folds to `Inline::Text("\n")` and a `HardBreak` to
    // `Inline::LineBreak`, and `render_plain_text` emits a literal `\n` for
    // both — so this parses with the flag off.
    let config = email_parse_config(math, false);
    let doc = parse_resolved(markdown, &config, &UrlBase { site_url, article_url, vault });
    let mut out = render_plain_text(&doc);
    let unsubscribe_url = if unsubscribe_url.is_empty() { "{{UNSUBSCRIBE_URL}}" } else { unsubscribe_url };
    out.push_str(&format!(
        "\n--\nYou received this because you subscribed to {}.\nUnsubscribe: {}\n",
        site_name, unsubscribe_url
    ));
    out
}

// ============================================================================
// Frontmatter parsing helpers
// ============================================================================

/// Strip a leading frontmatter block from `content`, in either dialect.
///
/// The boundary is `moss_core::frontmatter::frontmatter_span`'s call — the one
/// splitter. Simplified frontmatter must be split too, or its field lines reach
/// subscribers' inboxes as prose. Returns `None` when there is no frontmatter, so callers can use
/// the original `&str` without allocation.
///
/// CRLF is normalized first so the body comes back with `\n` line endings, as
/// the email builders expect.
pub(crate) fn strip_frontmatter(content: &str) -> Option<String> {
    let owned;
    let content: &str = if content.contains("\r\n") {
        owned = content.replace("\r\n", "\n");
        &owned
    } else {
        content
    };
    moss_core::frontmatter::frontmatter_span(content)?;
    Some(moss_core::frontmatter::body(content).to_string())
}

/// Strip every leading fenced `---` YAML mapping block from email prose.
///
/// Email bodies never carry frontmatter, so a block here is residue of an
/// earlier seed or save, and left in it renders as a rule plus a setext heading
/// in the sent mail. This is deliberately narrower than [`strip_frontmatter`],
/// which splits an ARTICLE FILE: that one also accepts the simplified dialect
/// (a run of `key: value` lines closed by `---`), and on prose such as
/// `note: the event moved.` followed by a rule it would delete a real opening
/// line. Only a fenced block whose text parses as a YAML mapping counts, so a
/// body that opens with rule / paragraph / rule is left alone. Repeats because
/// accumulated drafts carry several blocks. CRLF and a BOM are tolerated; the
/// remainder is returned byte-for-byte.
pub(crate) fn strip_leading_yaml_blocks(content: &str) -> &str {
    use moss_core::frontmatter::{frontmatter_span, FrontmatterKind};
    let mut rest = content;
    while let Some(span) = frontmatter_span(rest) {
        if span.kind != FrontmatterKind::Yaml {
            break;
        }
        // Char-aligned: offsets come from the splitter on line boundaries.
        #[allow(clippy::string_slice)]
        let (fields, after) = (&rest[span.fields.clone()], &rest[span.body..]);
        if serde_yaml::from_str::<serde_yaml::Mapping>(fields).is_err() {
            break;
        }
        rest = after;
    }
    rest
}

/// Parsed fields extracted from an article's frontmatter and body, used by the
/// email-defaults builder. `description` is `None` when the frontmatter has no
/// `description:` key.
pub(crate) struct ParsedArticle {
    pub title: String,
    pub description: Option<String>,
    pub body: String,
}

/// Whether a page's own text says `draft: true` (the word does not cascade
/// from a folder). A hint for what to offer and how to word a refusal: the
/// build, not this read, decides what a publish holds back.
pub(crate) fn says_draft(page_text: &str) -> bool {
    moss_core::frontmatter::frontmatter_map(page_text).get("draft").and_then(|v| v.as_bool()) == Some(true)
}

/// The article as the site's last publish built it, or `None` before its first
/// publish; an error, naming the publish, when its text cannot be read, so a
/// draft is never seeded empty. A newsletter follows its publish, so it mails what the site shows:
/// an edit made while the publish uploaded waits for the next one.
pub(crate) fn published_for_email(folder_path: &str, source_path: &str) -> Result<Option<ParsedArticle>, String> {
    let Some(article) = moss_build::build::manifest::published_article(std::path::Path::new(folder_path), source_path)? else { return Ok(None) };
    let str_field = |k: &str| article.frontmatter.get(k).and_then(|v| v.as_str()).map(str::to_string);
    Ok(Some(ParsedArticle { title: str_field("title").unwrap_or_default(), description: str_field("description"), body: article.content.clone() }))
}

/// `[site].math`, read from the same `.moss/config.toml` the web build reads;
/// an absent key is true, matching the site's default. Email is the one
/// surface an author cannot correct after the fact, so its preview text and
/// body follow the page here.
pub(crate) fn site_math(folder_path: &str) -> bool {
    crate::domain::config::get_site_math(folder_path).ok().flatten().unwrap_or(true)
}

/// The preview text an email of `article` starts with: its `description:`,
/// else the opening of its body.
pub(crate) fn email_preview(folder_path: &str, article: &ParsedArticle) -> String {
    article.description.clone().unwrap_or_else(|| crate::build::page::meta::extract_description(&article.body, site_math(folder_path)))
}

/// The article in its file, as everyone may read it. A letter goes to free
/// readers too, so it never starts from the text below the members line.
pub(crate) fn public_article(folder_path: &str, article_path: &str, content: &str) -> ParsedArticle {
    parse_article_for_email(&crate::build::scan::public_page(std::path::Path::new(folder_path), article_path, content).source)
}

/// Whether a letter has text that only members may read in the article's file:
/// one of its lines, or the default preview. A reworded line is not found.
pub(crate) fn holds_members_text(folder_path: &str, article_path: &str, content: &str, letter: &crate::email::drafts::Draft) -> bool {
    use moss_core::frontmatter::members::MARKER;
    let page = crate::build::scan::public_page(std::path::Path::new(folder_path), article_path, content);
    if !page.access.is_restricted() { return false; }
    // The site's record of an article has its comments and suggested edits resolved.
    let resolved = |text: &str| moss_core::resolve::source::prepare_markdown_source(&text.replace(MARKER, "\n"), 0).0;
    let article = |source: &str| {
        let article = parse_article_for_email(source);
        ParsedArticle { body: resolved(&article.body), ..article }
    };
    let (whole, public, letter_body) = (article(content), article(&page.source), resolved(&letter.body));
    let preview = email_preview(folder_path, &whole);
    if !preview.is_empty() && letter.preview == preview && preview != email_preview(folder_path, &public) { return true; }
    let lines = |text| str::lines(text).map(str::trim).filter(|line| line.contains(char::is_alphanumeric)).collect::<std::collections::HashSet<_>>();
    let (public, letter) = (lines(&public.body), lines(&letter_body));
    lines(&whole.body).difference(&public).any(|line| letter.contains(line))
}

/// Parse an article file, extracting the title and optional description from
/// frontmatter and the markdown body.
///
/// Fields come from `moss_core::frontmatter::frontmatter_map`, which reads both
/// dialects off the one span; the body is [`strip_frontmatter`]'s, so the two
/// halves cannot disagree about where the block ended.
fn parse_article_for_email(content: &str) -> ParsedArticle {
    let Some(body) = strip_frontmatter(content) else {
        return ParsedArticle {
            title: String::new(),
            description: None,
            body: content.to_string(),
        };
    };

    let fm = moss_core::frontmatter::frontmatter_map(content);
    let str_field = |k: &str| {
        fm.get(k)
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
    };

    ParsedArticle {
        title: str_field("title").unwrap_or_default(),
        description: str_field("description"),
        body,
    }
}


// ============================================================================
// Return types
// ============================================================================

/// Default subject and preview text for an article email.
#[derive(serde::Serialize, specta::Type)]
pub struct ArticleEmailDefaults {
    pub title: String,
    pub preview: String,
    pub article_path: String,
    /// The local-part of the From address: `{site_email_local_part}@mosspub.com`.
    ///
    /// Derived from the site id via [`crate::email::from_address::email_local_part`].
    /// Falls back to `"newsletter"` when no deployment exists yet (no `.moss/state.toml`
    /// `[deployment]` section) so the defaults call never fails for unpublished sites.
    ///
    /// **Display-only:** shown in the composer UI. The actual From address is
    /// constructed by the server from the site's sending identity, not from this
    /// field.
    pub site_email_local_part: String,
    /// The page says `draft: true`, so a publish builds it for preview only
    /// and the site does not show it: there is no page for an email to link to.
    pub draft: bool,
}

// ============================================================================
// Tauri commands
// ============================================================================

// Subscriber wire format matches the server. Subscribers are read and
// written through `email::commands`; the old `.moss/data/subscribers.csv` is
// read only by `infra::email_paths_migration`.

/// Get default subject and preview text for an article from its SOURCE file.
///
/// The preview-URL → source resolution happens ONCE, at the navigation boundary
/// (`resolve_page_source`, broadcast on `PREVIEW_URL_CHANGED.sourcePath`); the
/// email path **consumes that already-resolved source** rather than re-deriving
/// it from the URL. The old url→filesystem heuristic broke whenever the URL
/// diverged from the on-disk path — translated directory names (`dir_overrides`,
/// e.g. `文字/旅行 → writings/travel`) and the live preview origin
/// (`http://localhost:PORT/...`) being passed verbatim both produced
/// "Could not find article file", silently skipping the email.
///
/// `source_path` is the article's source file as resolved by navigation
/// (absolute) or project-relative. Returns the parsed title/preview plus the
/// project-relative `article_path` that identifies the article for the
/// send-record, draft store, and scope derivation.
#[tauri::command]
#[specta::specta]
pub async fn get_article_email_defaults(
    folder_path: String,
    source_path: String,
) -> Result<ArticleEmailDefaults, String> {
    article_email_defaults_from_source(&folder_path, &source_path)
}

/// Sync core of [`get_article_email_defaults`] (the command is async only for
/// signature uniformity; the work is pure fs + parsing). Factored out so it is
/// unit-testable without an async runtime.
///
/// The `site_email_local_part` field in the returned [`ArticleEmailDefaults`]
/// is **display-only** — shown in the composer UI. The actual From address is
/// constructed by the server from the site's sending identity, not from this
/// field.
fn article_email_defaults_from_source(
    folder_path: &str,
    source_path: &str,
) -> Result<ArticleEmailDefaults, String> {
    let folder = std::path::Path::new(folder_path);
    let src = std::path::Path::new(source_path);
    let abs = if src.is_absolute() {
        src.to_path_buf()
    } else {
        folder.join(src)
    };

    // The article source is a vault file the provider is free to evict, and
    // this runs when the user opens the send sheet — so ask for it and wait the
    // interactive deadline rather than failing with EDEADLK.
    let content = crate::build::cloud_readiness::read_to_string_with_materialize_wait(
        &abs,
        crate::build::cloud_readiness::INTERACTIVE_DEADLINE,
    )
    .map_err(|e| format!("Failed to read article source {}: {}", abs.display(), e))?;

    // `article_path` is the project-relative source path — the stable identity
    // keyed on by the email send-record, the draft store, and scope derivation.
    // Normalize to forward slashes so the identity is platform-stable (the
    // send-record/draft/scope consumers split on '/'); a source resolved by
    // navigation always lives under the project, so anything outside is a bug
    // (reject it rather than silently emitting an absolute-path identity).
    let article_path = moss_core::slug::slashed(abs
        .strip_prefix(folder)
        .map_err(|_| {
            format!(
                "Article source {} is not under project folder {}",
                abs.display(),
                folder.display()
            )
        })?);

    let parsed = public_article(folder_path, &article_path, &content);
    let draft = says_draft(&content);
    let preview = email_preview(folder_path, &parsed);
    let title = parsed.title;

    // Derive the From-address local-part from the site id. Fall back to
    // "newsletter" when no deployment exists yet (site_id_for_folder errors
    // when `.moss/state.toml` [deployment].site_id is absent) so the defaults
    // call never fails for sites that haven't been published yet.
    let site_id = moss_build::build::site_config::site_id_for_folder(folder).unwrap_or_default();
    let site_email_local_part =
        crate::email::from_address::email_local_part(&site_id);

    Ok(ArticleEmailDefaults {
        title,
        preview,
        article_path,
        site_email_local_part,
        draft,
    })
}

#[cfg(test)]
#[path = "newsletter_tests.rs"]
mod tests;
