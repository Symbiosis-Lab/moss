//! Article heading rule — single source of truth for the auto-injected
//! `<h1 class="moss-article-title">` and the editor's pinned heading element.
//!
//! Both consumers — the build pipeline (moss-build's markdown pipeline)
//! and the editor command `compute_heading_state`
//! (moss-build's `editor::content::compute_heading_state_inner`, called by
//! both the desktop app's Tauri command and the preview server) — feed the
//! same inputs into [`compute`]
//! and act on the same answer. Without this module the two paths silently
//! desync the next time the rule changes.
//!
//! The rule:
//!   - Markdown files only.
//!   - Index/folder pages never get the auto-injected H1.
//!   - Frontmatter `title:` drives the heading text and source:
//!     - missing → filename-mode (text from filename, source = Filename)
//!     - non-empty → title-mode (text from title:, source = Title, visible)
//!     - empty `""` or whitespace-only → title-mode + invisible (explicit no-heading)
//!   - A `:::hero` block at the top of the body owns the title slot — no
//!     auto-injection regardless of title — but only if the block has
//!     something in it. An image-only hero renders no title of its own, so
//!     letting it claim the slot loses the title outright.

use crate::home;

/// Resolved heading state for a single page.
///
/// `visible` is the gate the build pipeline checks before injecting an
/// `<h1 class="moss-article-title">` and the editor checks before rendering
/// its pinned heading element. `source` tells the editor where `text` came
/// from so it can route heading-element commits between rename (Filename)
/// and title-update (Title).
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HeadingState {
    /// Whether the article heading should render.
    pub visible: bool,
    /// The visible heading text (resolved through title or filename).
    pub text: String,
    /// Where `text` was sourced from.
    pub source: HeadingSource,
}

/// Where the resolved heading text came from. New variants are added when a
/// new origin is introduced; consumers handle them exhaustively.
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum HeadingSource {
    /// Text derived from filename (or parent folder for index notes).
    Filename,
    /// Text from frontmatter `title:`. `Some("")` and `Some("   ")` count as
    /// Title source with empty text — `visible` will be false in that case.
    Title,
}

/// Inputs to the heading rule.
#[derive(Debug, Clone, Copy)]
pub struct HeadingInputs<'a> {
    pub file_path: &'a str,
    /// Frontmatter `title:` value verbatim. `None` is "field missing"
    /// (filename-mode); `Some("")`, `Some("   ")` is "explicitly empty"
    /// (Title source, invisible).
    pub frontmatter_title: Option<&'a str>,
    /// Raw markdown body (post-frontmatter). Used to detect a leading
    /// `:::hero` block — when present, the hero owns the heading slot and
    /// the auto-injected H1 is suppressed regardless of title.
    pub body_markdown: &'a str,
    /// The project's root folder name (the user's vault directory basename).
    /// Used as a fallback for self-named-folder-note detection when the
    /// file is at the project root: `<root>/<root>.md` and `<root>/index.md`
    /// both render the project's homepage, but `Path::parent()` returns
    /// the empty path for root-level files, so the path-based check can't
    /// see the folder name. Editor and pipeline both pass the basename of
    /// the open project folder. Pass `None` if unknown (filename
    /// detection still catches index.md / README.md / language-suffixed
    /// indexes).
    pub root_folder_name: Option<&'a str>,
    /// `true` iff the file is promoted to its folder's home via the
    /// `home: true` frontmatter marker. Pipeline-only input;
    /// editor passes `false`.
    pub is_home_override: bool,
    /// `true` iff the file is a layout-slot source (e.g. root `footer.md`)
    /// rather than an article. Slot files are embedded as fragments into a
    /// surrounding layout; the auto-injected `<h1 class="moss-article-title">`
    /// would render as an unwanted heading inside that fragment; this input
    /// suppresses it directly, with no `title: ""` frontmatter needed.
    /// Editor passes `false`.
    pub slot_only: bool,
    /// The frontmatter names the page's own date (`date:` or `start:`). A
    /// file named by a bare date stamp is an untitled post only without one,
    /// so an event or post that already dates itself keeps its heading.
    pub dated: bool,
}

/// Compute just the visible heading text for a file path. Used by callers
/// that need the text before the full state.
///
/// Not root-aware: a root-level index-stem (`index.md` with no path parent)
/// resolves to the stem itself ("index"). Use [`filename_text_with_root`]
/// when the project's root folder name is available so the site root's home
/// page reads the folder name instead.
pub fn filename_text(file_path: &str) -> String {
    filename_text_with_root(file_path, None)
}

/// Like [`filename_text`], but root-aware: for an index stem at the project
/// root (where `Path::parent()` has no `file_name`), the resolved text is
/// `root_folder_name` rather than the bare stem. This is the fix —
/// a root `index.md` home page must read the folder name in `<title>`/chrome,
/// not "index".
///
/// Shares [`compute`]'s root fallback for the parent name, but deliberately
/// not its folder-note predicate: `compute` asks [`home::is_home_file`]
/// because a self-named note IS the folder's home and its H1 should be
/// suppressed, while this function asks only whether the stem is boilerplate,
/// because that same note's stem is the title worth keeping. The two answers
/// diverge on exactly one input and are meant to.
///
/// No title-casing: hyphens/underscores become spaces, everything else is
/// verbatim (same rule as the nested case).
pub fn filename_text_with_root(file_path: &str, root_folder_name: Option<&str>) -> String {
    let path = std::path::Path::new(file_path);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .unwrap_or("Untitled");
    // Parent folder name from the path, falling back to the project root
    // folder name for root-level files (whose `Path::parent()` yields the
    // empty path with no `file_name`). This is what lets a root `index.md`
    // or self-named `<root>/<root>.md` resolve to the folder name.
    let parent_name = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .or(root_folder_name);
    // Deliberately the index-stem test, not `is_home_file`: substituting the
    // parent name is right for an `index.md`, whose stem carries no text worth
    // keeping, and wrong for a self-named note (`Garden Path.md` in
    // `garden-path/`), whose stem already IS the title, properly cased.
    // `is_home_file` says yes to both, so using it here title-cased the
    // parent's raw disk name and lost the casing of a real site's name
    // (2026-09-14).
    let is_folder_note = home::is_index_stem_any_lang(stem);
    // A date stamp is the page's date, not part of its title: the words after it are.
    let stamp_words = crate::date::parse_filename_stamp(stem).and_then(|s| s.words);
    let source_name = if is_folder_note {
        parent_name.unwrap_or(stem)
    } else {
        stamp_words.as_deref().unwrap_or(stem)
    };
    source_name.replace('-', " ").replace('_', " ")
}

/// The page's title: a folder index's `title:`, else its folder or file name;
/// an article's chrome label. Never the body's heading.
pub fn page_title(is_folder_index: bool, frontmatter_title: Option<&str>, filename_title: &str, label: &str) -> String {
    if !is_folder_index {
        return label.to_string();
    }
    frontmatter_title.map(str::trim).filter(|t| !t.is_empty()).unwrap_or(filename_title).to_string()
}

/// Whether the page is untitled: no `title:`, no `date:` or `start:` of its
/// own (`dated`), and a file stem that is nothing but a date stamp. Its
/// heading is hidden and its label comes from the body.
pub fn is_untitled_stamp(file_path: &str, frontmatter_title: Option<&str>, dated: bool) -> bool {
    frontmatter_title.is_none()
        && !dated
        && std::path::Path::new(file_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(crate::date::parse_filename_stamp)
            .is_some_and(|s| s.words.is_none())
}

/// Whether a `:::hero` at the top of the body takes over the page's title
/// slot — meaning moss must NOT inject its own `<h1>` above it.
///
/// Two conditions, and the second one is the whole point:
///
/// 1. the first non-blank line opens a hero (`:::hero`, optionally followed by
///    attributes), and
/// 2. **the block has overlay text of its own, once its image is accounted
///    for.**
///
/// Without (2), an image-only cover — the commonest hero, in either syntax:
/// `:::hero {image=cover.jpg}` / `:::`, or the body-image form
/// `:::hero {.plate}` / `![cover](cover.jpg)` / `:::` — would suppress the
/// title, and the hero renderer draws only the image, the overlay and the
/// caption; it never consults `doc.title`. The title would vanish from the
/// page silently, because `<title>`, the OG tags and RSS resolve the same
/// text by other paths.
///
/// "Has overlay text" rather than "has a heading" is deliberate: any overlay
/// content means the author put *something* in the title slot, and widening
/// the test to look for `#` would change what already-shipped sites render.
/// This is the narrowest rule that fixes the image-only case, so no hero
/// that renders text today changes behaviour. Delegates the image-vs-overlay
/// split to [`crate::ast::extract_hero::hero_body_has_overlay_content`], the
/// same logic `parse_hero` uses to decide what the renderer actually draws,
/// so this can't disagree with it about which body lines are the image.
///
/// Attributes on the opening line do not count as content — `caption=` and
/// `image=` live there, and neither is a title.
pub fn hero_at_top_owns_title(body_markdown: &str) -> bool {
    let mut lines = skip_leading_comments(body_markdown)
        .lines()
        .skip_while(|line| line.trim().is_empty());

    let Some(args) = lines.next().and_then(hero_fence_args) else {
        return false;
    };

    // Stop at the block's own fence. An unterminated hero runs to the end of
    // the body, which is what the renderer does with it too.
    let body_lines: Vec<&str> = lines.take_while(|line| line.trim() != ":::").collect();
    let body = body_lines.join("\n");

    crate::ast::extract_hero::hero_body_has_overlay_content(args, &body)
}

/// The arguments of a `:::hero` opening line, or `None` for any other line.
fn hero_fence_args(line: &str) -> Option<&str> {
    let rest = line.trim_start().strip_prefix(":::hero")?;
    (rest.is_empty() || rest.starts_with([' ', '\t'])).then(|| rest.trim_start())
}

/// `body` after the HTML comment blocks it opens with, which a reader never
/// sees. A block is what the parser reads as one: it starts at a line that
/// opens `<!--` (indented under four spaces) and runs through the first line
/// that holds `-->`. A block with anything but comments in it stops the skip.
pub(crate) fn skip_leading_comments(body: &str) -> &str {
    let mut rest = body;
    loop {
        let mut block = rest;
        while let Some((_, next)) = block.split_once('\n').filter(|(line, _)| line.trim().is_empty()) {
            block = next;
        }
        let Some((head, tail)) = block.split_once("-->").filter(|_| opens_comment(block)) else {
            return rest;
        };
        let end = head.len() + 3 + tail.find('\n').map_or(tail.len(), |i| i + 1);
        let (block, next) = block.split_at(end);
        if !comment_only(block) {
            return rest;
        }
        rest = next;
    }
}

/// True for a line that opens an HTML comment block to the parser: `<!--`
/// indented under four spaces. The block runs through the first line that
/// holds `-->`.
fn opens_comment(line: &str) -> bool {
    let opening = line.trim_start_matches(' ');
    line.len() - opening.len() < 4 && opening.starts_with("<!--")
}

/// True for text that holds only HTML comments.
pub(crate) fn comment_only(html: &str) -> bool {
    let mut rest = html.trim();
    while let Some(after) = rest.strip_prefix("<!--") {
        let Some((_, tail)) = after.split_once("-->") else { return false };
        rest = tail.trim_start();
    }
    rest.is_empty()
}

/// Where the picture line sits in a body that may open with a banner: one
/// picture alone in its paragraph, with no words or options of its own,
/// directly above a level-1 heading, after any leading comments. Whether it
/// becomes the banner depends on its size and on that heading being the
/// page's only one, which [`crate::ast::promote_wide_banner`] checks. A width
/// word, a caption or prose before the heading keeps it a figure.
pub(crate) fn banner_line(body: &str) -> Option<std::ops::Range<usize>> {
    let after_comments = skip_leading_comments(body);
    let mut at = body.len() - after_comments.len();
    let mut lines = after_comments.split_inclusive('\n').map(|raw| {
        let start = at;
        at += raw.len();
        (start, raw.trim_end_matches(['\n', '\r']))
    }).filter(|(_, line)| !line.trim().is_empty());
    let (start, picture) = lines.next().filter(|(_, line)| !line.starts_with([' ', '\t']))?;
    h1_text(lines.next()?.1)?;
    let media = crate::ast::extract_hero::hero_media_line_span(picture)?;
    // Rejected because the parser would not read one bare picture: a pipe,
    // bracket or backslash in the alt; a space, parenthesis or quote in a
    // markdown address; a bracket in a wikilink target (a second embed).
    let wikilink = picture.starts_with("![[");
    let bare = !media.path.contains(|c: char| matches!(c, '[' | ']') || !wikilink && (c.is_whitespace() || matches!(c, '(' | ')' | '"')));
    let wordless = media.is_token && media.attrs.is_empty() && !media.alt.contains(['|', '[', ']', '\\']) && bare;
    let ext = crate::path_ext::path_extension_lower(&media.path);
    let is_image = crate::resolve::ext_kind::reference_kind_for_ext(&ext) == crate::resolve::ext_kind::ExtKind::Image;
    (wordless && is_image).then(|| start..start + picture.len())
}

/// `body` without the banner's picture line at `line` (from
/// [`crate::ast::promote_wide_banner`]): the body the article holds, which the
/// title rules read so the heading under the banner opens it.
pub fn body_without_banner(body: &str, line: std::ops::Range<usize>) -> String {
    format!("{}{}", body.get(..line.start).unwrap_or_default(), body.get(line.end..).unwrap_or_default())
}

/// True when the body supplies a real heading: an ATX level-1 heading
/// (`# Title`, not `##` or `#tag`) anywhere outside a code fence, including
/// one inside a `:::hero` block. "Anywhere", not "first line": a page that
/// opens with an image and then `# Title` has its title already. Prose in a
/// hero is not a heading, so this is false for a hero of only an image and a
/// link. Callers that also treat an opening hero as filling the title slot
/// combine this with [`hero_at_top_owns_title`] through [`title_outcome`]
/// rather than themselves.
pub fn body_supplies_title(body_markdown: &str) -> bool {
    body_h1s(body_markdown).next().is_some()
}

/// The text of each ATX level-1 heading outside a code fence.
fn body_h1s(body_markdown: &str) -> impl Iterator<Item = &str> {
    unfenced_lines(body_markdown).flatten().filter_map(h1_text)
}

/// Each line of the body with its indent trimmed, or `None` for a line the
/// parser reads as code or as an HTML comment block: a code fence line, a
/// line inside a fence, and each line of a comment block.
fn unfenced_lines(body_markdown: &str) -> impl Iterator<Item = Option<&str>> {
    let mut fence: Option<&str> = None;
    let mut in_comment = false;
    body_markdown.lines().map(move |raw| {
        let line = raw.trim_start();
        if fence.is_none() && (in_comment || opens_comment(raw)) {
            in_comment = !line.contains("-->");
            return None;
        }
        let marker = if line.starts_with("```") { Some("```") } else if line.starts_with("~~~") { Some("~~~") } else { None };
        if let Some(m) = marker {
            fence = match fence {
                None => Some(m),
                Some(open) if open == m => None,
                other => other,
            };
            return None;
        }
        fence.is_none().then_some(line)
    })
}

/// Compute the full heading state for a page.
pub fn compute(input: HeadingInputs<'_>) -> HeadingState {
    let mut state = resolve(input);
    state.visible &= !hero_at_top_owns_title(input.body_markdown);
    state
}

/// The editor's pinned heading. A folder home takes no article title, but the
/// build draws its folder title in that place (`folder_heading`, pointed at
/// `title:`), so the editor shows that one and routes edits to `title:`:
/// renaming `X/X.md` would stop it being the folder's home.
pub fn editor_heading(input: HeadingInputs<'_>) -> HeadingState {
    let state = compute(input);
    if state.visible || !draws_folder_title(input) {
        return state;
    }
    let visible = !state.text.is_empty() && title_outcome(input.body_markdown, true) == TitleOutcome::Visible;
    HeadingState { visible, text: state.text, source: HeadingSource::Title }
}

/// A nested folder home: not the site home, a `home: true` page or a language
/// root, which take no folder title.
fn draws_folder_title(input: HeadingInputs<'_>) -> bool {
    if !is_markdown(std::path::Path::new(input.file_path)) {
        return false;
    }
    let Some((folder, file)) = input.file_path.rsplit_once('/') else { return false };
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    let folder_name = folder.rsplit('/').next().unwrap_or(folder);
    let language_root = !folder.contains('/') && home::lang_tree_prefix(input.file_path).is_some();
    !input.is_home_override && !input.slot_only && !language_root && home::is_home_file(&stem.to_lowercase(), folder_name)
}

/// What a page does about its title: the single answer every renderer reads,
/// so no call site combines [`body_supplies_title`] and
/// [`hero_at_top_owns_title`] on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleOutcome {
    /// Inject the title as a visible `<h1>`.
    Visible,
    /// Inject it visually hidden: the page needs one top-level heading, but
    /// an opening hero already stands in for the visible title.
    Hidden,
    /// Inject nothing: the body already supplies the page's heading.
    None,
}

/// Decide the title outcome for a page that gets a title at all.
///
/// - `body_heading_replaces_title`: a real body `# Heading` replaces the
///   injected one. False for plain article pages, which keep the injected
///   title above an authored heading (Obsidian-style inline title); an opening
///   hero that draws a heading always replaces it.
pub fn title_outcome(body_markdown: &str, body_heading_replaces_title: bool) -> TitleOutcome {
    let hero = hero_at_top_owns_title(body_markdown);
    if body_supplies_title(body_markdown) && (body_heading_replaces_title || hero) {
        TitleOutcome::None
    } else if hero {
        TitleOutcome::Hidden
    } else {
        TitleOutcome::Visible
    }
}

/// True when the body's first block is a level-1 ATX heading (`# Text`) whose
/// text is the same as `title` under [`same_heading_text`], or a `:::grid`
/// whose first `# Text` line, up to the grid's first bare `:::` line, has that
/// text (a heading moved into a cell is still the page's title). Leading blank
/// lines are skipped, and so is an opening `:::hero` that draws no words: it
/// is lifted out of the article, so the block after it opens the body.
/// Anything else first, including a `##` heading or a different `# Text`,
/// makes this false.
pub fn body_opens_with_title(body_markdown: &str, title: &str) -> bool {
    let title = same_heading_text_key(title);
    !title.is_empty() && opening_h1(body_markdown).is_some_and(|text| same_heading_text_key(text) == title)
}

/// The text of the `# Text` heading a body opens with, in the sense of [`body_opens_with_title`]: its first block, or the first heading of an opening `:::grid`.
pub fn opening_h1(body_markdown: &str) -> Option<&str> {
    let body_markdown = skip_leading_comments(body_markdown);
    let mut lines = body_markdown.lines().filter(|line| !line.trim().is_empty()).peekable();
    if lines.peek().copied().and_then(hero_fence_args).is_some() && !hero_at_top_owns_title(body_markdown) {
        lines.find(|l| l.trim() == ":::");
    }
    let first = lines.next();
    if first.is_some_and(|l| l.starts_with(":::grid")) {
        lines.take_while(|l| l.trim() != ":::").find_map(h1_text)
    } else {
        first.and_then(h1_text)
    }
}

/// The heading a body opens with when its text is not `title`: a case study's question over its name. `None` when the body opens with no heading, or with the title itself.
pub fn opening_heading_beyond_title(body_markdown: &str, title: &str) -> Option<String> {
    let heading = opening_h1(body_markdown)?;
    (!body_opens_with_title(body_markdown, title)).then(|| heading.to_string())
}

/// The text of an ATX level-1 heading line (`# Text`, not `##` or `#tag`),
/// trimmed, or `None` for any other line or an empty heading.
fn h1_text(line: &str) -> Option<&str> {
    let text = line.strip_prefix('#')?;
    text.starts_with([' ', '\t']).then(|| text.trim()).filter(|t| !t.is_empty())
}

/// The comparison key for "same heading text": case folded, `-` and `_`
/// read as spaces, whitespace runs collapsed, trimmed. The injected title is
/// often a filename (`hello-world.md`), so a body `# Hello World` is the same
/// heading. Inline markup is not stripped, so `# *Title*` is a different text.
fn same_heading_text_key(text: &str) -> String {
    text.to_lowercase()
        .replace(['-', '_'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// [`title_outcome`] for an article page: [`TitleOutcome::None`] when the file
/// gets no injected title at all (index/folder, slot file, empty `title:`),
/// or when the body opens with a `# Heading` whose text equals the resolved
/// title, which then stands as the page's one h1.
///
/// A body that opens with a different `# Heading` keeps the injected title
/// above it.
///
/// On a nav page (`is_nav_item`) a `#` heading in the body replaces the
/// injected title, so only the body heading shows. On any other page both show.
pub fn article_title_outcome(input: HeadingInputs<'_>, is_nav_item: bool) -> TitleOutcome {
    if title_to_inject(input).is_none() {
        return TitleOutcome::None;
    }
    title_outcome(input.body_markdown, is_nav_item)
}

/// The resolved title when the page would inject one: it is visible and the
/// body does not open with its text.
fn title_to_inject(input: HeadingInputs<'_>) -> Option<HeadingState> {
    let resolved = resolve(input);
    (resolved.visible && !body_opens_with_title(input.body_markdown, &resolved.text)).then_some(resolved)
}

/// The body `# Heading` that takes the place of the injected title of a nav
/// page, if there is one. Only a nav page: elsewhere the title stays above an
/// authored heading, and the hero case is not advice about the body's opening.
pub fn body_heading_replacing_title(input: HeadingInputs<'_>, is_nav_item: bool) -> Option<&str> {
    title_to_inject(input)?;
    if is_nav_item && title_outcome(input.body_markdown, is_nav_item) == TitleOutcome::None {
        body_h1s(input.body_markdown).next()
    } else {
        None
    }
}

fn is_markdown(path: &std::path::Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref(),
        Some("md" | "mdx" | "markdown")
    )
}

fn resolve(input: HeadingInputs<'_>) -> HeadingState {
    let path = std::path::Path::new(input.file_path);

    // Resolve text + source from frontmatter.title before all other rules.
    // Some(_) → Title source (empty allowed); None → Filename source.
    // Filename mode is root-aware: a root index-stem / self-named home
    // resolves to the project's folder name, not the bare "index" stem.
    let (text, source) = match input.frontmatter_title {
        Some(t) => (t.trim().to_string(), HeadingSource::Title),
        None if is_untitled_stamp(input.file_path, None, input.dated) => (String::new(), HeadingSource::Title),
        None => (
            filename_text_with_root(input.file_path, input.root_folder_name),
            HeadingSource::Filename,
        ),
    };

    let is_markdown = is_markdown(path);

    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    // Resolve parent folder name. For nested files (`recipes/recipes.md`)
    // we pull from the path. For ROOT-level files (`山居.md` in a vault
    // named `山居`) Path::parent() returns the empty path with no
    // file_name, so we fall back to `root_folder_name` — letting
    // self-named-home detection work at the project root.
    let parent_from_path = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let parent_name = if parent_from_path.is_empty() {
        input.root_folder_name.unwrap_or("")
    } else {
        parent_from_path
    };
    let filename_lower = stem.to_lowercase();
    let is_index_file =
        home::is_home_file(&filename_lower, parent_name) || input.is_home_override;

    let empty_title = source == HeadingSource::Title && text.is_empty();
    let visible = is_markdown && !is_index_file && !empty_title && !input.slot_only;

    HeadingState { visible, text, source }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs<'a>(file_path: &'a str, frontmatter_title: Option<&'a str>) -> HeadingInputs<'a> {
        HeadingInputs {
            file_path,
            frontmatter_title,
            body_markdown: "",
            root_folder_name: None,
            is_home_override: false,
            slot_only: false,
            dated: false,
        }
    }

    #[test]
    fn title_outcome_cases() {
        use TitleOutcome::*;
        let link_hero = ":::hero {image=x.jpg}\n[Go](/a/)\n:::\n";
        assert_eq!(title_outcome("text", false), Visible);
        assert_eq!(title_outcome("text", true), Visible);
        assert_eq!(title_outcome(link_hero, false), Hidden);
        assert_eq!(title_outcome(":::hero\n# T\n:::\n", false), None);
        assert_eq!(title_outcome("# T\n", true), None);
        assert_eq!(title_outcome("# T\n", false), Visible);
    }

    #[test]
    fn body_opens_with_title_looks_into_a_leading_grid() {
        let grid = ":::grid 2 1:2\n![P](p.jpg)\n+++\n# Contact\n\nText.\n:::\n";
        assert!(body_opens_with_title(grid, "Contact"));
        assert!(!body_opens_with_title(grid, "Other"));
        assert!(!body_opens_with_title(&format!("Intro.\n\n{grid}"), "Contact"));
        assert!(!body_opens_with_title(":::grid 2\nText.\n:::\n\n# Contact\n", "Contact"));
        assert!(body_opens_with_title("# Contact\n", "Contact"));
        assert!(body_opens_with_title(":::grid 2\n+++\n#\tContact\n:::\n", "Contact"));
        assert!(body_opens_with_title("#\tContact\n", "Contact"));
    }

    #[test]
    fn body_supplies_title_cases() {
        assert!(body_supplies_title("# Title\n\ntext"));
        assert!(body_supplies_title("\n<!-- note -->\n\n# Title"));
        assert!(body_supplies_title("![cover](c.jpg)\n\n# Title\n\ntext"));
        assert!(body_supplies_title(":::hero\n# Overlay\n:::\n\ntext"));
        assert!(!body_supplies_title(":::hero {image=cover.jpg}\nA link to read\n:::\n\ntext"));
        assert!(!body_supplies_title(":::hero {.plate}\n![cover](cover.jpg)\n\n[Read the posts](/posts/)\n:::\n"));
        assert!(!body_supplies_title("## Title\n\ntext"));
        assert!(!body_supplies_title("## Title\n\n### Sub"));
        assert!(!body_supplies_title("#hashtag"));
        assert!(!body_supplies_title("```\n# comment in code\n```\n"));
        assert!(!body_supplies_title("~~~sh\n# comment\n~~~\ntext"));
        assert!(!body_supplies_title("<!--\n# Draft\n-->\ntext"));
        assert!(body_supplies_title("<!-- a -->\n# Title\n"));
        // Code to the parser, so the fence it holds does not open.
        assert!(body_supplies_title("```\n<!--\n```\n# Title\n"));
        assert!(body_supplies_title("    <!--\n\n# Title\n"));
        assert!(!body_supplies_title(""));
    }

    // ── filename_text ────────────────────────────────────────────────

    #[test]
    fn text_article_uses_filename() {
        assert_eq!(filename_text("posts/my-first-post.md"), "my first post");
    }

    #[test]
    fn text_underscore_normalizes_to_space() {
        assert_eq!(filename_text("posts/my_first_post.md"), "my first post");
    }

    #[test]
    fn text_index_uses_parent_folder() {
        assert_eq!(filename_text("site/index.md"), "site");
    }

    #[test]
    fn text_readme_uses_parent_folder() {
        assert_eq!(filename_text("docs/README.md"), "docs");
    }

    #[test]
    fn text_self_named_folder_note_uses_parent() {
        assert_eq!(filename_text("recipes/recipes.md"), "recipes");
    }

    #[test]
    fn text_root_level_no_parent() {
        assert_eq!(filename_text("about.md"), "about");
    }

    #[test]
    fn text_cjk_filename_preserved() {
        assert_eq!(filename_text("文字/民歌.md"), "民歌");
    }

    #[test]
    fn text_cjk_index_uses_parent() {
        assert_eq!(filename_text("文字/index.md"), "文字");
    }

    #[test]
    fn a_language_suffixed_index_is_titled_by_its_folder() {
        assert_eq!(filename_text_with_root("essays/index.zh-hans.md", None), "essays");
        assert_eq!(filename_text_with_root("index.zh-hans.md", Some("My Site")), "My Site");
    }

    #[test]
    fn a_date_stamp_is_not_part_of_the_filename_title() {
        assert_eq!(filename_text("notes/2026-11-06 Autumn hotpot.md"), "Autumn hotpot");
        assert_eq!(filename_text("notes/2026-11-06-autumn-hotpot.md"), "autumn hotpot");
        assert_eq!(filename_text("notes/2026-11-06 1432 Autumn hotpot.md"), "Autumn hotpot");
    }

    #[test]
    fn only_a_bare_stamp_without_title_is_untitled() {
        assert!(is_untitled_stamp("notes/2026-11-06.md", None, false));
        assert!(is_untitled_stamp("notes/202611061432.md", None, false));
        assert!(!is_untitled_stamp("notes/2026-11-06.md", Some("Kept"), false));
        assert!(!is_untitled_stamp("notes/2026-11-06 Autumn.md", None, false));
        assert!(!is_untitled_stamp("notes/about.md", None, false));
        // A page that dates itself (`date:` or `start:`) keeps its heading.
        assert!(!is_untitled_stamp("events/2026-11-06.md", None, true));
    }

    // ── filename_text_with_root: root-aware home title ─────────

    #[test]
    fn text_root_index_uses_root_folder_name() {
        // A root `index.md` has no path parent, so the bare
        // `filename_text` resolves it to the stem "index". With the root
        // folder name threaded in, the resolved text must be the folder
        // name (no title-casing — matches filename_text's hyphen/underscore
        // → space rule and otherwise-verbatim behavior).
        assert_eq!(
            filename_text_with_root("index.md", Some("My Site")),
            "My Site"
        );
    }

    #[test]
    fn text_root_index_no_root_name_falls_back_to_stem() {
        // Without a root folder name, behavior is unchanged: the stem.
        assert_eq!(filename_text_with_root("index.md", None), "index");
    }

    #[test]
    fn text_root_self_named_uses_root_folder_name() {
        // `山居.md` at the root of a vault named `山居`.
        assert_eq!(
            filename_text_with_root("山居.md", Some("山居")),
            "山居"
        );
    }

    #[test]
    fn text_with_root_nested_index_unaffected_by_root_name() {
        // A nested index still resolves to its path parent, ignoring the
        // root folder name entirely.
        assert_eq!(
            filename_text_with_root("site/index.md", Some("My Site")),
            "site"
        );
    }

    #[test]
    fn text_with_root_article_unaffected() {
        // A root-level article is not a home file — stem wins regardless of
        // the root folder name.
        assert_eq!(
            filename_text_with_root("about.md", Some("My Site")),
            "about"
        );
    }

    /// A site's root folder-note (moss's 2026-09-14 fix): a
    /// self-named note whose stem case doesn't match the disk folder's
    /// kebab-case name must keep its OWN casing, not the folder's. Before
    /// the fix this went through `is_home_file`'s self-named branch and
    /// substituted the raw disk name ("garden-path" → "garden path"),
    /// throwing away the file's properly-cased stem.
    #[test]
    fn text_root_self_named_mismatched_case_keeps_own_stem() {
        assert_eq!(
            filename_text_with_root("Garden Path.md", Some("garden-path")),
            "Garden Path"
        );
    }

    #[test]
    fn compute_root_index_text_is_root_folder_name() {
        // The full state path: a root `index.md` with a known root folder
        // name resolves its chrome text to the folder name, NOT "index".
        let s = compute(HeadingInputs {
            file_path: "index.md",
            frontmatter_title: None,
            body_markdown: "",
            root_folder_name: Some("My Site"),
            is_home_override: false,
            slot_only: false,
            dated: false,
        });
        assert!(!s.visible, "root index still suppresses the auto H1");
        assert_eq!(s.text, "My Site");
    }

    // ── compute: visibility + filename mode ──────────────────────────

    #[test]
    fn visible_for_article_md() {
        let s = compute(inputs("posts/my-first-post.md", None));
        assert!(s.visible);
        assert_eq!(s.text, "my first post");
        assert!(matches!(s.source, HeadingSource::Filename));
    }

    #[test]
    fn hidden_for_index_file() {
        let s = compute(inputs("site/index.md", None));
        assert!(!s.visible);
        assert_eq!(s.text, "site");
    }

    #[test]
    fn hidden_for_readme() {
        let s = compute(inputs("docs/README.md", None));
        assert!(!s.visible);
        assert_eq!(s.text, "docs");
    }

    #[test]
    fn hidden_for_self_named_folder_note() {
        let s = compute(inputs("recipes/recipes.md", None));
        assert!(!s.visible);
        assert_eq!(s.text, "recipes");
    }

    #[test]
    fn hidden_for_root_self_named_home_with_root_folder_name() {
        // Regression: a vault opened at `山居/`, with `山居.md` at the project
        // root, must be detected as the home file. Path::parent() returns
        // the empty path (no file_name), so without `root_folder_name` the
        // path-based check misses the self-named case.
        let s = compute(HeadingInputs {
            file_path: "山居.md",
            frontmatter_title: None,
            body_markdown: "",
            root_folder_name: Some("山居"),
            is_home_override: false,
            slot_only: false,
            dated: false,
        });
        assert!(!s.visible, "root-level self-named home file must hide H1");
    }

    #[test]
    fn root_index_md_still_hidden_without_root_folder_name() {
        // Compatibility: even when the caller passes None for
        // root_folder_name, recognized index stems (index.md / README.md)
        // at the root are still detected via is_index_stem.
        let s = compute(HeadingInputs {
            file_path: "index.md",
            frontmatter_title: None,
            body_markdown: "",
            root_folder_name: None,
            is_home_override: false,
            slot_only: false,
            dated: false,
        });
        assert!(!s.visible);
    }

    #[test]
    fn hidden_for_non_markdown() {
        let s = compute(inputs("assets/style.css", None));
        assert!(!s.visible);
    }

    #[test]
    fn visible_for_mdx() {
        let s = compute(inputs("posts/article.mdx", None));
        assert!(s.visible);
        assert_eq!(s.text, "article");
    }

    #[test]
    fn visible_for_root_level_article() {
        let s = compute(inputs("about.md", None));
        assert!(s.visible);
        assert_eq!(s.text, "about");
    }

    #[test]
    fn visible_for_cjk_article() {
        let s = compute(inputs("文字/民歌.md", None));
        assert!(s.visible);
        assert_eq!(s.text, "民歌");
    }

    #[test]
    fn hidden_for_cjk_index() {
        let s = compute(inputs("文字/index.md", None));
        assert!(!s.visible);
        assert_eq!(s.text, "文字");
    }

    // ── compute: source enum / title mode ────────────────────────────

    #[test]
    fn source_is_title_when_frontmatter_title_set() {
        let s = compute(inputs("posts/article.md", Some("Custom")));
        assert_eq!(s.text, "Custom");
        assert!(matches!(s.source, HeadingSource::Title));
        assert!(s.visible);
    }

    #[test]
    fn source_is_filename_when_title_absent() {
        let s = compute(inputs("posts/article.md", None));
        assert!(matches!(s.source, HeadingSource::Filename));
        assert_eq!(s.text, "article");
        assert!(s.visible);
    }

    #[test]
    fn empty_title_produces_invisible_state() {
        let s = compute(inputs("posts/article.md", Some("")));
        assert!(matches!(s.source, HeadingSource::Title));
        assert_eq!(s.text, "");
        assert!(!s.visible, "title: \"\" suppresses the auto-injected H1");
    }

    #[test]
    fn whitespace_title_produces_invisible_state() {
        let s = compute(inputs("posts/article.md", Some("   ")));
        assert!(matches!(s.source, HeadingSource::Title));
        assert_eq!(s.text, "");
        assert!(!s.visible);
    }

    #[test]
    fn title_overrides_index_visibility_unchanged() {
        let s = compute(inputs("site/index.md", Some("Welcome")));
        assert!(!s.visible, "index pages still don't auto-inject");
        assert!(matches!(s.source, HeadingSource::Title));
        assert_eq!(s.text, "Welcome");
    }

    #[test]
    fn title_text_is_trimmed() {
        let s = compute(inputs("posts/article.md", Some("  Custom  ")));
        assert_eq!(s.text, "Custom");
        assert!(s.visible);
    }

    // ── compute: hero-from-body ──────────────────────────────────────

    #[test]
    fn hero_at_top_hides_heading_when_title_absent() {
        // Real overlay text (not a bare media reference) — the hero has
        // something of its own to put in the title slot.
        let s = compute(HeadingInputs {
            file_path: "posts/article.md",
            frontmatter_title: None,
            body_markdown: ":::hero\n# Overlay heading\n:::\n\nBody.",
            root_folder_name: None,
            is_home_override: false,
            slot_only: false,
            dated: false,
        });
        assert!(!s.visible);
        assert_eq!(s.text, "article");
    }

    #[test]
    fn hero_at_top_hides_heading_when_title_set() {
        let s = compute(HeadingInputs {
            file_path: "posts/article.md",
            frontmatter_title: Some("Custom"),
            body_markdown: ":::hero\n# Custom\n:::\n\nBody.",
            root_folder_name: None,
            is_home_override: false,
            slot_only: false,
            dated: false,
        });
        assert!(!s.visible, "hero ownership trumps title presence");
        assert_eq!(s.text, "Custom");
    }

    #[test]
    fn an_image_only_hero_does_not_take_the_title_with_it() {
        // The 87-page regression: a full-bleed cover is written as a hero with
        // nothing inside, the hero renderer draws only the image, and moss used
        // to suppress the title anyway — so the page rendered with no visible
        // heading at all while `<title>`, OG and RSS all still had one.
        let s = compute(HeadingInputs {
            file_path: "annals/walking/s4/part-one.md",
            frontmatter_title: Some("港邊的一間小書店"),
            body_markdown: ":::hero {image=assets/cover.jpg}\n:::\n\n正文。",
            root_folder_name: None,
            is_home_override: false,
            slot_only: false,
            dated: false,
        });
        assert!(s.visible, "an empty hero renders no title, so the page keeps its own");
        assert_eq!(s.text, "港邊的一間小書店");
    }

    #[test]
    fn an_image_only_hero_via_body_media_fallback_does_not_take_the_title_with_it() {
        // A hero written as a plain body-image line rather than an `image=` attribute —
        // `:::hero {.plate}` / `![cover](cover.jpg)` / `:::`. The image line
        // is non-blank, so a bare "any non-empty line" check wrongly counts
        // it as overlay content and suppresses the title exactly like the
        // `image=` case above.
        let s = compute(HeadingInputs {
            file_path: "畫/安晚冊.md",
            frontmatter_title: Some("安晚冊"),
            body_markdown: ":::hero {.plate}\n![安晚冊](安晚冊.jpg)\n:::\n\n正文。",
            root_folder_name: None,
            is_home_override: false,
            slot_only: false,
            dated: false,
        });
        assert!(s.visible, "a body-image-only hero renders no title, so the page keeps its own");
        assert_eq!(s.text, "安晚冊");
    }

    #[test]
    fn hero_only_detected_at_top_not_mid_body() {
        let s = compute(HeadingInputs {
            file_path: "posts/article.md",
            frontmatter_title: None,
            body_markdown: "Some intro paragraph.\n\n:::hero\n:::",
            root_folder_name: None,
            is_home_override: false,
            slot_only: false,
            dated: false,
        });
        assert!(s.visible, "hero anywhere but at top does not own heading");
    }

    #[test]
    fn hero_detection_skips_leading_blank_lines() {
        let s = compute(HeadingInputs {
            file_path: "posts/article.md",
            frontmatter_title: None,
            body_markdown: "\n\n\n:::hero\n# Overlay\n:::",
            root_folder_name: None,
            is_home_override: false,
            slot_only: false,
            dated: false,
        });
        assert!(!s.visible, "leading blanks before :::hero still count as 'at top'");
    }

    // ── compute: translation-home override ───────────────────────────

    #[test]
    fn hidden_when_translation_home() {
        let s = compute(HeadingInputs {
            file_path: "posts/article.md",
            frontmatter_title: None,
            body_markdown: "",
            root_folder_name: None,
            is_home_override: true,
            slot_only: false,
            dated: false,
        });
        assert!(!s.visible);
    }

    // ── compute: slot_only override ──────────────────────────────────

    #[test]
    fn slot_only_hides_heading_regardless_of_title() {
        // `footer.md` flows through the normal pipeline with `slot_only = true`. The auto-injected H1 must be suppressed
        // even when the author writes `title: "Custom"` in the
        // frontmatter — the rendered HTML lands inside a `<footer>` slot,
        // and an article-level heading there is structurally wrong.
        let s = compute(HeadingInputs {
            file_path: "footer.md",
            frontmatter_title: Some("Custom"),
            body_markdown: "[link](https://example.com)",
            root_folder_name: None,
            is_home_override: false,
            slot_only: true,
            dated: false,
        });
        assert!(
            !s.visible,
            "slot_only must suppress the auto-injected H1 even when title: is set"
        );
        // The text is preserved (chrome label / RSS still reads it).
        assert_eq!(s.text, "Custom");
    }

    #[test]
    fn slot_only_hides_heading_when_title_absent() {
        let s = compute(HeadingInputs {
            file_path: "footer.md",
            frontmatter_title: None,
            body_markdown: "Studio · 2026",
            root_folder_name: None,
            is_home_override: false,
            slot_only: true,
            dated: false,
        });
        assert!(!s.visible);
    }

    // ── hero_at_top_owns_title helper ─────────────────────────────────

    #[test]
    fn a_hero_owns_the_title_slot_only_when_it_has_content_to_put_in_it() {
        // Has content → owns the slot, so moss injects nothing.
        assert!(hero_at_top_owns_title("\n\n:::hero\nimage: x\n:::"));
        assert!(hero_at_top_owns_title(":::hero {image=c.jpg}\n# Overlay title\n:::"));
        // Unterminated: the renderer treats the rest of the body as inside, so
        // this does too.
        assert!(hero_at_top_owns_title(":::hero\n# Overlay title"));

        // Empty → renders an image and nothing else, so the page keeps its own
        // title. This is the 87-page regression; see the doc on the function.
        assert!(!hero_at_top_owns_title(":::hero\n:::"));
        assert!(!hero_at_top_owns_title(":::hero {image=cover.jpg}\n:::"));
        assert!(!hero_at_top_owns_title(":::hero attr=value\n\n\n:::"));
        // Attributes on the opening line are not content — `caption=` and
        // `image=` live there and neither is a title.
        assert!(!hero_at_top_owns_title(":::hero {image=c.jpg caption=\"A street\"}\n:::"));

        // Body-image fallback (no `image=` attr, no positional path): a
        // leading run of media lines is the image, not overlay content —
        // the 62-page regression this change fixes.
        assert!(!hero_at_top_owns_title(":::hero {.plate}\n![cover](cover.jpg)\n:::"));
        assert!(!hero_at_top_owns_title(":::hero\ncover.jpg\n:::"));
        // But real overlay text AFTER the image run still claims the slot.
        assert!(hero_at_top_owns_title(":::hero {.plate}\n![cover](cover.jpg)\n\n# A caption\n:::"));

        // Not at the top → the hero is a body block like any other.
        assert!(!hero_at_top_owns_title("# Heading\n:::hero\n# Overlay\n:::"));
        assert!(!hero_at_top_owns_title("Some prose first.\n\n:::hero\n# Overlay\n:::"));
        assert!(!hero_at_top_owns_title(""));
        assert!(!hero_at_top_owns_title("\n\n"));
    }

    fn article_inputs<'a>(body_markdown: &'a str, frontmatter_title: Option<&'a str>) -> HeadingInputs<'a> {
        HeadingInputs {
            file_path: "Page.md",
            frontmatter_title,
            body_markdown,
            root_folder_name: None,
            is_home_override: false,
            slot_only: false,
            dated: false,
        }
    }

    /// Rule: a body whose first block is a `# Heading` with the same text as
    /// the resolved title shows that heading once, with no injected copy.
    #[test]
    fn body_heading_equal_to_title_has_no_injected_title() {
        assert_eq!(article_title_outcome(article_inputs("# Custom\n\ntext", Some("Custom")), false), TitleOutcome::None);
        assert_eq!(article_title_outcome(article_inputs("\n\n#  Custom  \n", Some("Custom")), false), TitleOutcome::None);
        assert_eq!(article_title_outcome(article_inputs("# Page\n", None), false), TitleOutcome::None);
    }

    /// A filename-derived title matches a body heading written with capitals
    /// and spaces: `hello-world.md` with `# Hello World` shows one heading.
    #[test]
    fn filename_title_matches_body_heading_loosely() {
        let hello = HeadingInputs {
            file_path: "hello-world.md",
            frontmatter_title: None,
            body_markdown: "# Hello World\n\ntext",
            root_folder_name: None,
            is_home_override: false,
            slot_only: false,
            dated: false,
        };
        assert_eq!(article_title_outcome(hello, false), TitleOutcome::None);
        assert_eq!(article_title_outcome(article_inputs("# custom\n", Some("Custom")), false), TitleOutcome::None);
        assert_eq!(article_title_outcome(article_inputs("#   Spaced   Out  \n", Some("spaced_out")), false), TitleOutcome::None);
    }

    /// Rule: a body whose first block is a `# Heading` with different text
    /// keeps the injected title above it, as before.
    #[test]
    fn body_heading_different_from_title_keeps_injected_title() {
        assert_eq!(article_title_outcome(article_inputs("\n\n# Something Else\n", Some("Custom")), false), TitleOutcome::Visible);
        assert_eq!(article_title_outcome(article_inputs("# 1.\n\nIntro.\n", Some("Automate")), false), TitleOutcome::Visible);
        assert_eq!(article_title_outcome(article_inputs("# Custom Two\n", Some("Custom")), false), TitleOutcome::Visible);
    }

    /// A hero of only a picture is lifted out of the article, so the title
    /// under it is the page's one heading. A heading of another text keeps the
    /// injected title above it.
    #[test]
    fn title_under_a_wordless_opening_hero_has_no_injected_title() {
        for hero in [":::hero\n![Hall](hall.jpg)\n:::", ":::hero {image=hall.jpg}\n:::", "\n:::hero hall.jpg\n:::\n", "<!-- note -->\n<!--\nTwo lines.\n-->\n:::hero\n![Hall](hall.jpg)\n:::", "<!-- a --> <!-- b -->\r\n:::hero\n![Hall](hall.jpg)\n:::"] {
            let body = format!("{hero}\n\n# Custom\n\ntext");
            assert_eq!(article_title_outcome(article_inputs(&body, Some("Custom")), false), TitleOutcome::None, "{hero}");
        }
        assert_eq!(article_title_outcome(article_inputs(":::hero\n![Hall](hall.jpg)\n:::\n\n# Other\n", Some("Custom")), false), TitleOutcome::Visible);
        assert_eq!(article_title_outcome(article_inputs(":::heroic\n:::\n\n# Custom\n", Some("Custom")), false), TitleOutcome::Visible);
        // Text after the comment on its line makes the line a block a reader sees.
        assert_eq!(article_title_outcome(article_inputs("<!-- note --> Intro.\n\n# Custom\n", Some("Custom")), false), TitleOutcome::Visible);
        assert_eq!(article_title_outcome(article_inputs("<!-- a --> <!-- b --> Intro.\n\n# Custom\n", Some("Custom")), false), TitleOutcome::Visible);
    }

    #[test]
    fn a_heading_inside_a_comment_is_not_the_pages_heading() {
        let draft_then_title = article_inputs("<!--\n# Draft\n-->\n# Title\n\ntext", Some("Custom"));
        assert_eq!(body_heading_replacing_title(draft_then_title, true), Some("Title"));
        let draft_only = article_inputs("<!--\n# Draft\n-->\ntext", Some("Custom"));
        assert_eq!(article_title_outcome(draft_only, true), TitleOutcome::Visible);
    }

    #[test]
    fn title_inside_an_opening_hero_under_a_comment_has_no_injected_title() {
        let body = "<!-- note -->\n:::hero {image=hall.jpg}\n# Custom\n:::\n\ntext";
        assert_eq!(article_title_outcome(article_inputs(body, Some("Custom")), false), TitleOutcome::None);
    }

    fn under_banner(body: &str) -> String {
        banner_line(body).map_or_else(|| body.to_string(), |line| body_without_banner(body, line))
    }

    /// Under a banner the title rules read the body without the picture, so
    /// the heading under it is the page's one title; a picture left in the
    /// column keeps the title above it, and a body of any other shape is read
    /// as written.
    #[test]
    fn title_under_a_banner_has_no_injected_title() {
        for picture in ["![Hall](hall.jpg)", "![[hall.jpg]]", "\n![](hall.jpg)\n", "<!-- note -->\n![Hall](hall.jpg)"] {
            let body = format!("{picture}\n\n# Custom\n\ntext\n\n## Part\n\n```\nCode\n===\n```\n\nA rule under a blank line:\n\n===\n");
            assert_eq!(article_title_outcome(article_inputs(&under_banner(&body), Some("Custom")), false), TitleOutcome::None, "{picture}");
            assert_eq!(article_title_outcome(article_inputs(&body, Some("Custom")), false), TitleOutcome::Visible, "{picture}");
        }
        for body in [
            "![Hall](hall.jpg)\n*The hall in 1884*\n\n# Custom\n",
            "![Hall|body](hall.jpg)\n\n# Custom\n",
            "![[hall.jpg|The hall]]\n\n# Custom\n",
            "![Hall](hall.jpg)\n\nA line.\n\n# Custom\n",
            "![[notes.pdf]]\n\n# Custom\n",
            // Not a picture to the parser: the address holds a space, the
            // alt a link or a stray bracket, the line a second embed.
            "![Hall](my hall.jpg)\n\n# Custom\n",
            "![a [b](hall.jpg)\n\n# Custom\n",
            "![a]b](hall.jpg)\n\n# Custom\n",
            "![a\\](hall.jpg)\n\n# Custom\n",
            // A visible line or a code block to the parser, not a comment.
            "<!-- a --> <!-- b\nc -->\n![Hall](hall.jpg)\n\n# Custom\n",
            "    <!-- a -->\n![Hall](hall.jpg)\n\n# Custom\n",
            "![[hall.jpg]] ![[lake.jpg]]\n\n# Custom\n",
        ] {
            assert_eq!(banner_line(body), None, "{body}");
        }
    }

    #[test]
    fn article_with_h1_later_or_a_lower_heading_first_keeps_injected_title() {
        assert_eq!(article_title_outcome(article_inputs("Intro.\n\n# Custom\n\ntext", Some("Custom")), false), TitleOutcome::Visible);
        assert_eq!(article_title_outcome(article_inputs("## Section\n\n# Custom\n", Some("Custom")), false), TitleOutcome::Visible);
        assert_eq!(article_title_outcome(article_inputs("## Section\n\ntext", Some("Custom")), false), TitleOutcome::Visible);
    }
}
