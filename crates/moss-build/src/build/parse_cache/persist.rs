//! The parse cache kept in a file, so the first edit after an open replays
//! pages instead of parsing every one of them again.
//!
//! A document is saved as its own serde shape plus [`Rest`], every field that
//! shape leaves out and capture supports. [`SavedDoc::split`] names every field of
//! `ParsedDocument` with no `..`, so a field added later does not compile
//! until capture explicitly saves it, rejects it, or uses the own shape.
//!
//! The index names the sealed generation it was written for and is read only
//! for a build proved against that same seal (see `ParseSession::begin`): an
//! image a parse baked in can change between two processes without any page
//! changing, and only the seal's proof says it did not.
//!
//! Entries live in one data file that a save only appends to, so an edit writes
//! the entries that changed and a small index, not every page again. The index
//! names the data file and how many of its bytes it vouches for; bytes past
//! that are a cut-short append and are never read. When dead entries outweigh
//! live ones, the save writes a new data file with only the live ones.

use super::{ParseCache, ParseCacheEntry, Read};
use crate::build::types::ParsedDocument;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::io::{Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const FILE: crate::build::cache::MemoFile = crate::build::cache::MemoFile::new("parse-cache", 13);

/// Which bytes of which data file hold each page's entry.
#[derive(Serialize, Deserialize)]
struct Index {
    generation: String,
    inputs_fingerprint: String,
    data_id: u64,
    data_len: u64,
    entries: Vec<(String, u64, u32)>,
}

/// Where a data file holds one entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Kept {
    data_id: u64,
    offset: u64,
    len: u32,
}

fn data_path(dir: &Path, data_id: u64) -> PathBuf {
    dir.join(format!("parse-cache.{data_id:016x}.data"))
}

#[derive(Serialize, Deserialize)]
struct SavedEntry {
    content_hash: String,
    reads: Vec<Read>,
    doc: SavedDoc,
    problems: Vec<crate::build::cli_output::Problem>,
}

#[derive(Serialize, Deserialize)]
struct SavedDoc {
    doc: ParsedDocument,
    rest: Rest,
}

/// Supported fields that `ParsedDocument`'s own serde shape skips.
#[derive(Serialize, Deserialize)]
struct Rest {
    logo: Option<String>,
    card_cover: Option<String>,
    opening: Option<moss_core::page::excerpt::Opening>,
    cover_opted_out: bool,
    byline: Vec<String>,
    colophon: Vec<String>,
    fm_tags: Option<Vec<String>>,
    author: Vec<String>,
    syndicate: Option<Vec<String>>,
    untitled: bool,
    editor: Vec<String>,
    jury: Vec<String>,
    location: Vec<String>,
    event: Option<crate::build::types::EventFields>,
    author_page: Option<moss_core::terms::TermClaim>,
    tag_page: Option<moss_core::terms::TermClaim>,
    editor_page: Option<moss_core::terms::TermClaim>,
    jury_page: Option<moss_core::terms::TermClaim>,
    place_page: Option<moss_core::terms::TermClaim>,
    term_listing: Option<String>,
    term_sections: Option<Vec<moss_core::terms::lines::TermSection>>,
    place_children: Option<Vec<(String, String, usize)>>,
    place_names: Option<String>,
    card_extras: Option<String>,
    explorer_places_hash: Option<String>,
    passthrough_root: Option<String>,
    from_sidebar_alias: Option<bool>,
    cascade: Option<std::collections::BTreeMap<String, serde_yaml::Value>>,
    lang: crate::i18n::Language,
    lang_tag: Option<String>,
    clean_stem: String,
    translation_key: Option<String>,
    hero_html: Option<String>,
    header_over: Option<crate::build::markdown::hero_ink::HeaderOver>,
    body_claims_eager: bool,
    lists_folders: bool,
    hero_image_url: Option<String>,
    body_cover_path: Option<String>,
    body_cover_candidates: Vec<crate::build::page::cover::BodyPicture>,
    opening_heading: Option<String>,
    hero_overlay_text: Option<String>,
    picture_places: crate::build::types::PicturePlaces,
    citations: Vec<moss_core::ast::quote_source::QuoteSource>,
    features: crate::build::types::PageFeatures,
    kind: moss_core::PageKind,
    typesetting: Option<String>,
    content_width: Option<String>,
    block_width: Option<String>,
    sections: Option<bool>,
    layout: Option<String>,
    color: Option<String>,
    source_path: Option<String>,
    url_override: Option<String>,
    raw_frontmatter: std::collections::BTreeMap<String, serde_json::Value>,
    import_feed_id: Option<String>,
    declared_written: std::collections::BTreeSet<String>,
    field_errors: std::collections::BTreeMap<String, String>,
    title_block: Option<String>,
    members_gate: Option<moss_core::frontmatter::members::Gate>,
    members_uses: Option<crate::build::scan::members::MembersUses>,
    drawn_files: Vec<String>,
    markdown_copy: Option<crate::build::markdown::copy::PageMarkdown>,
    bare: bool,
    uid_derived: bool,
    contents_list: bool,
    reader_controls: Option<bool>,
    body_plan: Option<SavedPlan>,
    outgoing_links: Vec<moss_core::resolve::OutgoingLink>,
    embed_deps: Vec<(String, String)>,
    missing_reference_occurrences: Vec<crate::build::types::ReferenceOccurrence>,
    remote_picture_occurrences: Vec<crate::build::types::ReferenceOccurrence>,
    #[serde(default)]
    plain: bool,
}

/// A body plan of HTML, folder-embed sections and inline subscribe forms. A plan
/// with a grid keeps typed AST blocks for the render phase, and the file never
/// reads the AST back: that page is parsed again instead.
#[derive(Serialize, Deserialize)]
struct SavedPlan {
    segments: Vec<SavedSegment>,
    lede_segments: usize,
    first_text_segments: usize,
    after_first_text_segments: usize,
    has_text: bool,
    heading_names: Vec<crate::build::markdown::body_plan::HeadingName>,
}

#[derive(Serialize, Deserialize)]
enum SavedSegment {
    Html(String),
    Section(crate::build::markdown::body_plan::SectionEmission),
    Subscribe(crate::build::markdown::body_plan::SubscribeEmission),
}

impl SavedPlan {
    fn of(plan: &crate::build::markdown::body_plan::BodyPlan) -> Option<Self> {
        use crate::build::markdown::body_plan::{BodyPlan, BodySegment};
        let BodyPlan { segments, lede_segments, first_text_segments, after_first_text_segments, has_text, heading_names } = plan;
        let segments = segments
            .iter()
            .map(|segment| match segment {
                BodySegment::Html(html) => Some(SavedSegment::Html(html.clone())),
                BodySegment::Section(section) => Some(SavedSegment::Section(section.clone())),
                BodySegment::Subscribe(form) => Some(SavedSegment::Subscribe(form.clone())),
                BodySegment::Grid(_) => None,
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            segments,
            lede_segments: *lede_segments,
            first_text_segments: *first_text_segments,
            after_first_text_segments: *after_first_text_segments,
            has_text: *has_text,
            heading_names: heading_names.clone(),
        })
    }

    fn into_plan(self) -> crate::build::markdown::body_plan::BodyPlan {
        use crate::build::markdown::body_plan::{BodyPlan, BodySegment};
        let Self { segments, lede_segments, first_text_segments, after_first_text_segments, has_text, heading_names } = self;
        let segments = segments
            .into_iter()
            .map(|segment| match segment {
                SavedSegment::Html(html) => BodySegment::Html(html),
                SavedSegment::Section(section) => BodySegment::Section(section),
                SavedSegment::Subscribe(form) => BodySegment::Subscribe(form),
            })
            .collect();
        BodyPlan { segments, lede_segments, first_text_segments, after_first_text_segments, has_text, heading_names }
    }
}

impl SavedDoc {
    /// `None` for a document holding something this file does not keep: its
    /// translation links, which the passes after the parse set, and typed
    /// field values, whose serde shape cannot be read back, a hero drawn from
    /// another page or a grid, which hold typed AST blocks.
    /// Term cards, term lines and section accents belong to later passes and
    /// are also refused if present, as is a members page's second parse. The
    /// page is parsed again instead.
    fn split(doc: &ParsedDocument) -> Option<Self> {
        let ParsedDocument {
            title: _,
            content: _,
            html_content: _,
            fill_html: _,
            url_path: _,
            date: _,
            article_text_count: _,
            slug: _,
            permalink: _,
            label: _,
            nav_label: _,
            nav_cta: _,
            order: _,
            analytics: _,
            logo,
            cover: _,
            card_cover,
            opening,
            cover_opted_out,
            term_card,
            cover_type: _,
            media_items: _,
            nav: _,
            is_root_level: _,
            edition: _,
            is_home_override: _,
            draft: _,
            empty_source: _,
            listed: _,
            search_engines: _,
            hidden_home: _,
            guest: _,
            slot: _,
            slot_only: _,
            description: _,
            byline,
            colophon,
            tags: _,
            fm_tags,
            author,
            syndicate,
            untitled,
            editor,
            jury,
            location,
            event,
            author_page,
            tag_page,
            editor_page,
            jury_page,
            place_page,
            term_listing,
            term_sections,
            place_children,
            term_lines,
            author_urls: _,
            place_names,
            card_extras,
            // Drawn only from declared fields, and a page with any is not cached.
            card_actions: _,
            card_kicker: _,
            is_place_namespace_root: _,
            explorer_places_hash,
            passthrough_root,
            map: _,
            has_own_map_embed: _,
            country_lists: _,
            embedded_listing_urls: _,
            country_map: _,
            route: _,
            children: _,
            children_source: _,
            sidebar: _,
            children_style: _,
            children_group: _,
            children_depth: _,
            children_listed: _,
            children_in: _,
            children_limit: _,
            children_more: _,
            children_covers: _,
            children_when: _,
            children_pictures: _,
            children_motion: _,
            children_count: _,
            from_sidebar_alias,
            series: _,
            breadcrumb: _,
            footer: _,
            cascade,
            inherited: _,
            also_in: _,
            comments: _,
            thread: _,
            lang,
            lang_tag,
            clean_stem,
            translation_key,
            translations,
            hero_html,
            header_over,
            hero_from,
            body_claims_eager,
            lists_folders,
            hero_image_url,
            body_cover_path,
            body_cover_candidates,
            opening_heading,
            hero_overlay_text,
            picture_places,
            citations,
            features,
            kind,
            uid: _,
            uid_derived,
            typesetting,
            content_width,
            block_width,
            sections,
            layout,
            color,
            section,
            source_path,
            url_override,
            raw_frontmatter,
            import_feed_id,
            declared,
            declared_written,
            field_errors,
            placed_fields,
            title_block,
            members_full,
            members_gate,
            members_uses,
            drawn_files,
            markdown_copy,
            bare,
            contents_list,
            reader_controls,
            direct_children_sort: _,
            sort: _,
            body_plan,
            outgoing_links,
            embed_deps,
            missing_reference_occurrences,
            remote_picture_occurrences,
            plain,
        } = doc;
        if !translations.is_empty() || !placed_fields.is_empty() || !declared.is_empty() || hero_from.is_some() {
            return None;
        }
        if term_card.is_some() || !term_lines.is_empty() || section.is_some() {
            return None;
        }
        if members_full.is_some() {
            return None;
        }
        let body_plan = match body_plan {
            Some(plan) => Some(SavedPlan::of(plan)?),
            None => None,
        };
        Some(Self {
            doc: doc.clone(),
            rest: Rest {
                logo: logo.clone(),
                card_cover: card_cover.clone(),
                opening: opening.clone(),
                cover_opted_out: cover_opted_out.clone(),
                byline: byline.clone(),
                colophon: colophon.clone(),
                fm_tags: fm_tags.clone(),
                author: author.clone(),
                syndicate: syndicate.clone(),
                untitled: untitled.clone(),
                editor: editor.clone(),
                jury: jury.clone(),
                location: location.clone(),
                event: event.clone(),
                author_page: author_page.clone(),
                tag_page: tag_page.clone(),
                editor_page: editor_page.clone(),
                jury_page: jury_page.clone(),
                place_page: place_page.clone(),
                term_listing: term_listing.clone(),
                term_sections: term_sections.clone(),
                place_children: place_children.clone(),
                place_names: place_names.clone(),
                card_extras: card_extras.clone(),
                explorer_places_hash: explorer_places_hash.clone(),
                passthrough_root: passthrough_root.clone(),
                from_sidebar_alias: from_sidebar_alias.clone(),
                cascade: cascade.clone(),
                lang: lang.clone(),
                lang_tag: lang_tag.clone(),
                clean_stem: clean_stem.clone(),
                translation_key: translation_key.clone(),
                hero_html: hero_html.clone(),
                header_over: header_over.clone(),
                body_claims_eager: body_claims_eager.clone(),
                lists_folders: lists_folders.clone(),
                hero_image_url: hero_image_url.clone(),
                body_cover_path: body_cover_path.clone(),
                body_cover_candidates: body_cover_candidates.clone(),
                opening_heading: opening_heading.clone(),
                hero_overlay_text: hero_overlay_text.clone(),
                picture_places: picture_places.clone(),
                citations: citations.clone(),
                features: features.clone(),
                kind: kind.clone(),
                typesetting: typesetting.clone(),
                content_width: content_width.clone(),
                block_width: block_width.clone(),
                sections: *sections,
                layout: layout.clone(),
                color: color.clone(),
                source_path: source_path.clone(),
                url_override: url_override.clone(),
                raw_frontmatter: raw_frontmatter.clone(),
                import_feed_id: import_feed_id.clone(),
                declared_written: declared_written.clone(),
                field_errors: field_errors.clone(),
                title_block: title_block.clone(),
                members_gate: *members_gate,
                members_uses: members_uses.clone(),
                drawn_files: drawn_files.clone(),
                markdown_copy: markdown_copy.clone(),
                bare: bare.clone(),
                uid_derived: *uid_derived,
                contents_list: contents_list.clone(),
                reader_controls: reader_controls.clone(),
                body_plan,
                outgoing_links: outgoing_links.clone(),
                embed_deps: embed_deps.clone(),
                missing_reference_occurrences: missing_reference_occurrences.clone(),
                remote_picture_occurrences: remote_picture_occurrences.clone(),
                plain: *plain,
            },
        })
    }

    fn join(self) -> ParsedDocument {
        let Self { mut doc, rest } = self;
        let Rest {
            logo,
            card_cover,
            opening,
            cover_opted_out,
            byline,
            colophon,
            fm_tags,
            author,
            syndicate,
            untitled,
            editor,
            jury,
            location,
            event,
            author_page,
            tag_page,
            editor_page,
            jury_page,
            place_page,
            term_listing,
            term_sections,
            place_children,
            place_names,
            card_extras,
            explorer_places_hash,
            passthrough_root,
            from_sidebar_alias,
            cascade,
            lang,
            lang_tag,
            clean_stem,
            translation_key,
            hero_html,
            header_over,
            body_claims_eager,
            lists_folders,
            hero_image_url,
            body_cover_path,
            body_cover_candidates,
            opening_heading,
            hero_overlay_text,
            picture_places,
            citations,
            features,
            kind,
            typesetting,
            content_width,
            block_width,
            sections,
            layout,
            color,
            source_path,
            url_override,
            raw_frontmatter,
            import_feed_id,
            declared_written,
            field_errors,
            title_block,
            members_gate,
            members_uses,
            drawn_files,
            markdown_copy,
            bare,
            uid_derived,
            contents_list,
            reader_controls,
            body_plan,
            outgoing_links,
            embed_deps,
            missing_reference_occurrences,
            remote_picture_occurrences,
            plain,
        } = rest;
        doc.logo = logo;
        doc.card_cover = card_cover;
        doc.opening = opening;
        doc.cover_opted_out = cover_opted_out;
        doc.byline = byline;
        doc.colophon = colophon;
        doc.fm_tags = fm_tags;
        doc.author = author;
        doc.syndicate = syndicate;
        doc.untitled = untitled;
        doc.editor = editor;
        doc.jury = jury;
        doc.location = location;
        doc.event = event;
        doc.author_page = author_page;
        doc.tag_page = tag_page;
        doc.editor_page = editor_page;
        doc.jury_page = jury_page;
        doc.place_page = place_page;
        doc.term_listing = term_listing;
        doc.term_sections = term_sections;
        doc.place_children = place_children;
        doc.place_names = place_names;
        doc.card_extras = card_extras;
        doc.explorer_places_hash = explorer_places_hash;
        doc.passthrough_root = passthrough_root;
        doc.from_sidebar_alias = from_sidebar_alias;
        doc.cascade = cascade;
        doc.lang = lang;
        doc.lang_tag = lang_tag;
        doc.clean_stem = clean_stem;
        doc.translation_key = translation_key;
        doc.hero_html = hero_html;
        doc.header_over = header_over;
        doc.body_claims_eager = body_claims_eager;
        doc.lists_folders = lists_folders;
        doc.hero_image_url = hero_image_url;
        doc.body_cover_path = body_cover_path;
        doc.body_cover_candidates = body_cover_candidates;
        doc.opening_heading = opening_heading;
        doc.hero_overlay_text = hero_overlay_text;
        doc.picture_places = picture_places;
        doc.citations = citations;
        doc.features = features;
        doc.kind = kind;
        doc.typesetting = typesetting;
        doc.content_width = content_width;
        doc.block_width = block_width;
        doc.sections = sections;
        doc.layout = layout;
        doc.color = color;
        doc.source_path = source_path;
        doc.url_override = url_override;
        doc.raw_frontmatter = raw_frontmatter;
        doc.import_feed_id = import_feed_id;
        doc.declared_written = declared_written;
        doc.field_errors = field_errors;
        doc.title_block = title_block;
        doc.members_gate = members_gate;
        doc.members_uses = members_uses;
        doc.drawn_files = drawn_files;
        doc.markdown_copy = markdown_copy;
        doc.bare = bare;
        doc.uid_derived = uid_derived;
        doc.contents_list = contents_list;
        doc.reader_controls = reader_controls;
        doc.body_plan = body_plan.map(SavedPlan::into_plan);
        doc.outgoing_links = outgoing_links;
        doc.embed_deps = embed_deps;
        doc.missing_reference_occurrences = missing_reference_occurrences;
        doc.remote_picture_occurrences = remote_picture_occurrences;
        doc.plain = plain;
        doc
    }
}

/// Keep `cache` for the next process, as the parse of the generation sealed as
/// `generation`. Appends only the entries the data file does not already hold,
/// and records where each went, so the next save in this process skips it too.
pub(super) fn write(dir: &Path, generation: &str, cache: &ParseCache) {
    let started = std::time::Instant::now();
    match write_locked(dir, generation, cache) {
        Ok(Written { appended, pages, fresh }) => log::info!(
            target: "incremental",
            "parse cache: kept {pages} pages, {appended} written{} in {:?}",
            if fresh { " to a new data file" } else { "" },
            started.elapsed()
        ),
        Err(e) => log::debug!("parse cache not kept in {}: {e}", dir.display()),
    }
}

struct Written {
    appended: usize,
    pages: usize,
    fresh: bool,
}

fn write_locked(dir: &Path, generation: &str, cache: &ParseCache) -> std::io::Result<Written> {
    // allow:raw_write the parse-cache memo's own directory, never staging
    std::fs::create_dir_all(dir)?;
    // Append, index and removal under one lock: two writers' appends must not
    // interleave, nor one remove the data file the other's index names.
    // allow:raw_write an empty lock file, held open for the save
    let lock = std::fs::File::create(dir.join("parse-cache.lock"))?;
    lock.lock()?;
    let current = FILE.read::<Index>(dir).filter(|i| std::fs::metadata(data_path(dir, i.data_id)).is_ok_and(|m| m.len() >= i.data_len));
    let on_file = |entry: &ParseCacheEntry| {
        let i = current.as_ref()?;
        entry.kept().filter(|k| k.data_id == i.data_id && k.offset + u64::from(k.len) <= i.data_len)
    };
    let (kept, unkept): (Vec<_>, Vec<_>) = cache.entries.iter().partition(|(_, entry)| on_file(entry).is_some());
    let mut to_write = encode(&unkept);
    let live: u64 = kept.iter().filter_map(|(_, entry)| on_file(entry)).map(|k| u64::from(k.len)).sum();
    let added: u64 = to_write.iter().map(|(_, _, bytes)| bytes.len() as u64).sum();
    let fresh = match &current {
        None => true,
        Some(i) => live == 0 || i.data_len - live > live + added,
    };
    let mut index_entries = Vec::with_capacity(cache.entries.len());
    let (data_id, mut data_len, mut file) = match &current {
        Some(i) if !fresh => {
            index_entries.extend(kept.iter().filter_map(|(path, entry)| on_file(entry).map(|k| ((*path).clone(), k.offset, k.len))));
            // allow:raw_write appended in place; the index names only bytes written before it
            let mut file = std::fs::OpenOptions::new().write(true).open(data_path(dir, i.data_id))?;
            file.set_len(i.data_len)?;
            file.seek(std::io::SeekFrom::End(0))?;
            (i.data_id, i.data_len, file)
        }
        _ => {
            to_write.extend(encode(&kept));
            let data_id = uuid::Uuid::new_v4().as_u64_pair().0;
            // allow:raw_write a data file under a new id; no index names it until written
            (data_id, 0, std::fs::File::create(data_path(dir, data_id))?)
        }
    };
    let mut placed = Vec::with_capacity(to_write.len());
    let mut out = std::io::BufWriter::new(&mut file);
    for (path, entry, bytes) in &to_write {
        let len = u32::try_from(bytes.len()).map_err(std::io::Error::other)?;
        out.write_all(bytes)?;
        let at = Kept { data_id, offset: data_len, len };
        data_len += u64::from(len);
        index_entries.push(((*path).clone(), at.offset, at.len));
        placed.push((*entry, at));
    }
    out.flush()?;
    drop(out);
    let pages = index_entries.len();
    let index = Index { generation: generation.to_owned(), inputs_fingerprint: cache.inputs_fingerprint.clone(), data_id, data_len, entries: index_entries };
    if !FILE.write(dir, &index) {
        return Err(std::io::Error::other("index not written"));
    }
    // Only now: a place the index does not vouch for would be overwritten by the next append.
    for (entry, at) in placed {
        *entry.kept.lock().unwrap_or_else(|e| e.into_inner()) = Some(at);
    }
    let ours = data_path(dir, data_id);
    // Best effort: the save already holds; a stray file is removed by the next one.
    for stale in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
        let name = stale.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        if name.starts_with("parse-cache.") && name.ends_with(".data") && stale != ours {
            // allow:unlink a parse-cache data file the index no longer names, never staging
            let _ = std::fs::remove_file(&stale);
        }
    }
    Ok(Written { appended: to_write.len(), pages, fresh })
}

/// Each entry's saved bytes. An entry whose document capture refuses is not kept.
fn encode<'a>(entries: &[(&'a String, &'a Arc<ParseCacheEntry>)]) -> Vec<(&'a String, &'a ParseCacheEntry, Vec<u8>)> {
    entries
        .par_iter()
        .filter_map(|&(path, entry)| {
            let saved = SavedEntry { content_hash: entry.content_hash.clone(), reads: super::lasting(&entry.reads).cloned().collect(), doc: SavedDoc::split(&entry.doc)?, problems: entry.problems.clone() };
            Some((path, &**entry, serde_json::to_vec(&saved).ok()?))
        })
        .collect()
}

/// The cache kept for the generation sealed as `generation`, if that is the
/// one the index was written for. An entry that does not decode parses again.
pub(super) fn read(dir: &Path, generation: &str) -> Option<ParseCache> {
    let index: Index = FILE.read(dir)?;
    if index.generation != generation {
        return None;
    }
    let data = std::fs::read(data_path(dir, index.data_id)).ok()?;
    if (data.len() as u64) < index.data_len {
        return None;
    }
    let data_id = index.data_id;
    let entries = index
        .entries
        .into_par_iter()
        .filter_map(|(path, offset, len)| {
            let bytes = data.get(usize::try_from(offset).ok()?..)?.get(..usize::try_from(len).ok()?)?;
            let saved: SavedEntry = serde_json::from_slice(bytes).ok()?;
            let kept = Mutex::new(Some(Kept { data_id, offset, len }));
            let entry = ParseCacheEntry { content_hash: saved.content_hash, reads: saved.reads, doc: Arc::new(saved.doc.join()), problems: saved.problems, kept };
            Some((path, Arc::new(entry)))
        })
        .collect();
    Some(ParseCache { inputs_fingerprint: index.inputs_fingerprint, entries })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::terms::TermLine;
    use crate::build::types::{SectionAccent, TermCardFacts};

    #[test]
    fn saved_shape_omits_later_pass_fields() {
        let doc = ParsedDocument { title: "Kept title".into(), logo: Some("logo.svg".into()), ..Default::default() };
        let saved = SavedDoc::split(&doc).expect("a parse without later-pass values is kept");
        let value = serde_json::to_value(saved).unwrap();
        for shape in ["doc", "rest"] {
            for field in ["term_card", "term_lines", "section"] {
                assert!(!value[shape].as_object().unwrap().contains_key(field), "{shape} must omit {field}");
            }
        }
        let restored = serde_json::from_value::<SavedDoc>(value).unwrap().join();
        assert_eq!(restored.title, doc.title);
        assert_eq!(restored.logo, doc.logo);
        assert!(restored.term_card.is_none());
        assert!(restored.term_lines.is_empty());
        assert!(restored.section.is_none());
    }

    fn entry(hash: &str, doc: ParsedDocument) -> Arc<ParseCacheEntry> {
        Arc::new(ParseCacheEntry { content_hash: hash.into(), reads: vec![Read::GraphIdentity(7)], doc: Arc::new(doc), problems: Vec::new(), kept: Mutex::new(None) })
    }

    fn cache(pages: &[(&str, &str)]) -> ParseCache {
        let entries = pages.iter().map(|(path, hash)| ((*path).to_owned(), entry(hash, ParsedDocument { title: format!("{path} {hash}"), ..Default::default() }))).collect();
        ParseCache { inputs_fingerprint: "f".into(), entries }
    }

    fn data_files(dir: &Path) -> Vec<PathBuf> {
        let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "data")).collect();
        files.sort();
        files
    }

    fn titles(cache: &ParseCache) -> Vec<(String, String)> {
        let mut titles: Vec<_> = cache.entries.iter().map(|(path, entry)| (path.clone(), entry.doc.title.clone())).collect();
        titles.sort();
        titles
    }

    /// A cache without the article count cannot supply the article header.
    #[test]
    fn a_cache_from_before_article_counts_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let doc = ParsedDocument { article_text_count: 1234, opening: Some(moss_core::page::excerpt::Opening { text: "The opening.".into(), cut: false }), ..Default::default() };
        let kept = ParseCache { inputs_fingerprint: String::new(), entries: [("a.md".to_owned(), entry("h", doc))].into() };
        write_locked(dir.path(), "g", &kept).unwrap();
        let index = std::fs::read(dir.path().join("parse-cache.json")).unwrap();
        let body = index.splitn(2, |b| *b == b'\n').nth(1).unwrap();
        let old: Index = serde_json::from_slice(body).unwrap();
        crate::build::cache::MemoFile::new("parse-cache", 9).write(dir.path(), &old);
        assert!(read(dir.path(), "g").is_none(), "an old-format cache is a full pass");
        write_locked(dir.path(), "g", &kept).unwrap();
        let kept = read(dir.path(), "g").expect("the current format is read");
        assert_eq!(kept.entries["a.md"].doc.article_text_count, 1234);
        assert_eq!(kept.entries["a.md"].doc.opening.as_ref().map(|o| o.text.as_str()), Some("The opening."));
    }

    /// The app never reloads its cache, so a second save in one process must
    /// find the first save's entries already on file.
    #[test]
    fn a_second_save_in_one_process_appends_only_the_edited_page() {
        let dir = tempfile::tempdir().unwrap();
        let first = cache(&[("a.md", "1"), ("b.md", "1"), ("c.md", "1")]);
        let written = write_locked(dir.path(), "g1", &first).unwrap();
        assert!(written.fresh);
        assert_eq!(written.appended, 3);
        let before = std::fs::metadata(&data_files(dir.path())[0]).unwrap().len();

        let mut second = ParseCache { inputs_fingerprint: "f".into(), entries: first.entries.clone() };
        second.entries.insert("b.md".into(), entry("2", ParsedDocument { title: "b.md 2".into(), ..Default::default() }));
        let written = write_locked(dir.path(), "g2", &second).unwrap();
        assert!(!written.fresh, "one edit appends to the data file it shares");
        assert_eq!(written.appended, 1, "only the edited page is written");
        let files = data_files(dir.path());
        assert_eq!(files.len(), 1);
        let grown = std::fs::metadata(&files[0]).unwrap().len() - before;
        assert!(grown < before, "appended {grown} bytes after {before}");
        assert_eq!(titles(&read(dir.path(), "g2").unwrap()), titles(&second));
        assert!(read(dir.path(), "g1").is_none(), "the index names only its own generation");
    }

    #[test]
    fn a_cut_short_append_is_never_read_and_the_next_save_writes_over_it() {
        let dir = tempfile::tempdir().unwrap();
        let first = cache(&[("a.md", "1"), ("b.md", "1")]);
        write_locked(dir.path(), "g1", &first).unwrap();
        let data = data_files(dir.path()).remove(0);
        let len = std::fs::metadata(&data).unwrap().len();
        std::fs::OpenOptions::new().append(true).open(&data).unwrap().write_all(b"{\"torn").unwrap();
        assert_eq!(titles(&read(dir.path(), "g1").unwrap()), titles(&first));

        let mut second = ParseCache { inputs_fingerprint: "f".into(), entries: first.entries.clone() };
        second.entries.insert("a.md".into(), entry("2", ParsedDocument { title: "a.md 2".into(), ..Default::default() }));
        write_locked(dir.path(), "g2", &second).unwrap();
        let after = std::fs::read(&data).unwrap();
        assert!(!after.windows(6).any(|w| w == b"{\"torn"), "the torn tail is cut before the append");
        assert!(after.len() as u64 > len);
        assert_eq!(titles(&read(dir.path(), "g2").unwrap()), titles(&second));
    }

    #[test]
    fn dead_entries_outweighing_live_ones_move_the_cache_to_a_new_data_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut current = cache(&[("a.md", "0"), ("b.md", "0"), ("c.md", "0"), ("d.md", "0")]);
        write_locked(dir.path(), "g", &current).unwrap();
        let first = data_files(dir.path());
        let mut compacted = false;
        for round in 1..12 {
            for path in ["a.md", "b.md", "c.md"] {
                current.entries.insert(path.into(), entry(&round.to_string(), ParsedDocument { title: format!("{path} {round}"), ..Default::default() }));
            }
            let written = write_locked(dir.path(), "g", &current).unwrap();
            compacted |= written.fresh;
            let files = data_files(dir.path());
            assert_eq!(files.len(), 1, "a save leaves only the data file its index names");
            assert_eq!(titles(&read(dir.path(), "g").unwrap()), titles(&current), "round {round}");
        }
        assert!(compacted, "rewrites accumulate dead bytes until a new data file is written");
        assert_ne!(data_files(dir.path()), first);
    }

    /// A full reparse keeps nothing on file, so it writes a new data file
    /// rather than appending everything and compacting.
    #[test]
    fn a_save_with_nothing_on_file_writes_a_new_data_file_and_removes_the_old() {
        let dir = tempfile::tempdir().unwrap();
        write_locked(dir.path(), "g1", &cache(&[("a.md", "1"), ("b.md", "1")])).unwrap();
        let old = data_files(dir.path());
        let reparsed = cache(&[("a.md", "1"), ("b.md", "1")]);
        let written = write_locked(dir.path(), "g2", &reparsed).unwrap();
        assert!(written.fresh);
        let new = data_files(dir.path());
        assert_eq!(new.len(), 1);
        assert_ne!(new, old);
    }

    /// Another binary's index reads as none (the header names its builder), so
    /// its data file is not this one's and the next save replaces it.
    #[test]
    fn a_foreign_index_is_discarded_with_its_data_file() {
        let dir = tempfile::tempdir().unwrap();
        let first = cache(&[("a.md", "1")]);
        write_locked(dir.path(), "g", &first).unwrap();
        let theirs = data_files(dir.path());
        let index = dir.path().join("parse-cache.json");
        let text = std::fs::read(&index).unwrap();
        let (header, body) = text.split_at(text.iter().position(|b| *b == b'\n').unwrap() + 1);
        let ours = std::str::from_utf8(header).unwrap().trim_end().rsplit_once(' ').unwrap().0;
        std::fs::write(&index, [format!("{ours} another-builder\n").into_bytes(), body.to_vec()].concat()).unwrap();
        assert!(read(dir.path(), "g").is_none());
        let written = write_locked(dir.path(), "g", &first).unwrap();
        assert!(written.fresh, "entries on another builder's file are not on ours");
        assert_ne!(data_files(dir.path()), theirs);
        assert_eq!(titles(&read(dir.path(), "g").unwrap()), titles(&first));
    }

    #[test]
    fn an_entry_that_does_not_decode_parses_again_alone() {
        let dir = tempfile::tempdir().unwrap();
        let first = cache(&[("a.md", "1"), ("b.md", "1")]);
        write_locked(dir.path(), "g", &first).unwrap();
        let at = first.entries["a.md"].kept().unwrap();
        let data = data_files(dir.path()).remove(0);
        let mut bytes = std::fs::read(&data).unwrap();
        bytes[usize::try_from(at.offset).unwrap()] = b'#';
        std::fs::write(&data, bytes).unwrap();
        let kept = read(dir.path(), "g").unwrap();
        assert!(!kept.entries.contains_key("a.md"));
        assert_eq!(kept.entries["b.md"].doc.title, "b.md 1");
    }

    #[test]
    fn capture_refuses_each_later_pass_value_including_members() {
        let cases = [
            ParsedDocument { term_card: Some(TermCardFacts::default()), ..Default::default() },
            ParsedDocument { term_lines: vec![TermLine {
                term: "tags".into(), field: "tags".into(), label: "Tags".into(),
                separator: ": ".into(), links: "[Notes](/tags/notes/)".into(), is_place: false,
            }], ..Default::default() },
            ParsedDocument { section: Some(SectionAccent {
                color: "#123".into(), text_light: "#112233".into(), text_dark: "#aabbcc".into(), segment: "notes".into(),
            }), ..Default::default() },
        ];
        for doc in cases {
            assert!(SavedDoc::split(&doc).is_none(), "later-pass content must be reparsed");
            let members = ParsedDocument { members_full: Some(Box::new(doc)), ..Default::default() };
            assert!(SavedDoc::split(&members).is_none(), "nested content must also be reparsed");
        }
    }
}
