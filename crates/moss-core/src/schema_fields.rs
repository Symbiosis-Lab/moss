//! Builtin frontmatter field definitions.
//!
//! This module is the **single source of truth** for all frontmatter fields
//! that moss recognizes. The schema returned by [`schema::builtin_schema()`]
//! is generated from the [`BUILTIN_FIELDS`] table, not from a hand-maintained
//! JSON file. This eliminates drift between the build pipeline's `FrontMatter`
//! struct and the editor/validation schema.
//!
//! ## Adding a new field
//!
//! 1. Add the field to `FrontMatter` in `crates/moss-core/src/frontmatter_typed.rs`.
//! 2. Add a corresponding entry to [`BUILTIN_FIELDS`] in this file.
//!
//! Both files live in the same crate — add new fields to both in the same commit.
//! Co-location and PR review are the enforcement mechanism.
//!
//! ## `skip_schema` fields
//!
//! Fields with `skip_schema: true` exist in the `FrontMatter` struct (the build
//! pipeline uses them) but are **not exposed** in the editor form or validation
//! schema. These are typically site-level config fields read only from the
//! homepage, auto-generated fields, or fields that will migrate to plugin-
//! contributed schemas.
//!
//! ## Scope groups (displayed order)
//!
//! Fields are assigned to one of five scope groups, ordered broad to narrow:
//!   1. "This Page"         — per-page content and display properties
//!   2. "Child Pages"       — controls how children are listed
//!   3. "Child Styles"      — visual/layout controls for child listings
//!   4. "Whole Site"        — properties read from the homepage to affect the whole site
//!
//! Event fields (`start`, `end`, `timezone`, `status`, `tickets`, `online`) sit in
//! their own "Event" group beside these scopes: they describe the page itself, but
//! only matter once a page carries `start`.
//!   5. "Other"             — unknown user-authored fields (catch-all, TS side only)
//!
//! ## Scoring
//!
//! Each field carries a `score` value that drives BOTH the chip-bar visible
//! order AND the add-property search-list order (lower score = first / more
//! prominent). Score is computed as:
//!   score = 100 - (Frequency * 6 + Importance * 4)
//! where Frequency and Importance are each 0..=5 (higher = more common/important).
//! This means the maximum possible score is 100 (Frequency=0, Importance=0)
//! and the minimum is 100 - (5*6 + 5*4) = 0 (Frequency=5, Importance=5).
//! A lower score sorts earlier (more prominent position).

use crate::resolve::ext_kind::ExtKind;
use crate::schema::{AppliesWhen, FieldType, PagePosition, Widget};

/// A builtin frontmatter field definition.
///
/// Each entry describes a field that moss recognizes in markdown frontmatter.
/// The `schema::builtin_schema()` function reads this table to produce the
/// `ContentSchema` returned to the editor and validation engine.
pub struct BuiltinField {
    /// Field name as it appears in YAML frontmatter.
    pub name: &'static str,
    /// Data type of the field.
    pub field_type: FieldType,
    /// UI widget hint for the editor form.
    pub widget: Widget,
    /// Default value as a JSON literal (e.g. `"true"`, `"\"list\""`, `"1"`).
    pub default_json: Option<&'static str>,
    /// Format hint (e.g. `"date"` for YYYY-MM-DD validation).
    pub format: Option<&'static str>,
    /// Allowed values for select/enum fields.
    pub enum_values: Option<&'static [&'static str]>,
    /// Item type for array fields (e.g. `FieldType::String` for `tags: [...]`).
    pub items_type: Option<FieldType>,
    /// Member variants for a `OneOf` union field. Each member is itself a
    /// `BuiltinField` (scalar field_type/widget — const-legal). Set only for
    /// union fields (`children`, `series`); `builtin_schema()` recursively
    /// materializes these into the owned `FieldDefinition::one_of`.
    pub one_of_members: Option<&'static [BuiltinField]>,
    /// Human-readable description shown in the editor form.
    pub description: &'static str,
    /// Optional human-readable label for the chip bar. When `None`, the frontend
    /// falls back to using the field key. Useful for fields with unfriendly
    /// internal names (e.g. `children_depth` → "Depth").
    pub label: Option<&'static str>,
    /// i18n key for the chip bar label, resolved by the TypeScript registry.
    /// Format: "chip.<name>.label". Empty string → frontend falls back to field name.
    /// The existing `label` field is deprecated in favour of this key.
    pub label_key: &'static str,
    /// Display score for chip bar ordering and add-property search list ordering.
    /// Lower values appear first / sort higher in the list.
    /// Formula: score = 100 - (Frequency*6 + Importance*4)
    /// where Frequency (0–5) = real usage frequency, Importance (0–5) = first-principles importance.
    /// 0 means unset (skip-schema fields). Typical range: 0 (title) to 100 (draft/listed/cascade).
    pub score: u8,
    /// If `true`, the field exists in the `FrontMatter` struct but is NOT
    /// exposed in the editor schema or validation. Used for site-level config,
    /// auto-generated fields, and fields migrating to plugin-contributed schemas.
    ///
    /// The field name IS surfaced to the frontend via
    /// `FrontmatterSchema::internal_fields` (populated by `builtin_schema()`),
    /// so the chip bar can filter these out of its render list without a
    /// hand-maintained denylist. Adding a new `skip_schema: true` field here
    /// is sufficient — no TS-side edit needed.
    pub skip_schema: bool,
    /// UI group for the add-property dropdown. Fields with the same group
    /// are displayed together. Empty string for skip_schema fields.
    /// One of: "This Page", "Event", "Child Pages", "Child Styles", "Whole Site".
    /// The "Other" group is handled entirely on the TS side for unknown fields.
    pub group: &'static str,
    /// For `Widget::FilePicker` fields, the extension kinds the picker should restrict
    /// search results to (e.g. `cover` → image, video, or iframe; `logo` → image only).
    /// `None` means unrestricted. This is the schema-side SSOT the chip bar reads instead
    /// of hardcoding a `key -> ExtKind[]` switch.
    pub file_kinds: Option<&'static [ExtKind]>,
    /// Whether this field feeds a term kind's derivation loop (`author`,
    /// `tags`, `editor`, `jury`): a name/tag list a term-kind's `fields`
    /// entry can name. `false` for every other field. Schema-derived rather
    /// than inferred from `one_of_members` identity — `tags` has no
    /// `one_of_members` at all, so a predicate keyed on that would silently
    /// exclude it. A site's name-list set adds its declared fields on top
    /// (`build::terms::declared_name_list_fields`).
    pub name_list: bool,
    /// Whether this field is a term-page claim (`author_page`, `tag_page`,
    /// `editor_page`, `jury_page`, `place_page`): a page claiming the term
    /// page for a name-list field's value. `false` for every other field.
    /// Schema-derived so a claim-stripping consumer (`template.rs`'s
    /// instantiate-frontmatter reset) needs no hand-maintained copy of this
    /// set. Read by `term_claim_fields()`.
    pub term_claim: bool,
    /// Where the field can change a page; see `FieldDefinition::applies_when`.
    /// `None` means everywhere.
    pub applies_when: Option<&'static [When]>,
    /// Whether a published source file keeps this field: `Shown` when a page
    /// or its markup shows it, `Private` when it addresses, admits or names
    /// people, or runs the publish. Every top-level field decides; a test
    /// refuses `Undecided`.
    pub source: Source,
}

/// See [`BuiltinField::source`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Shown,
    Private,
    /// The default, so a new field is refused until someone decides it.
    Undecided,
}

/// The const form of [`AppliesWhen`], so the table can name a field by `&'static str`.
#[derive(Debug, Clone, Copy)]
pub enum When {
    Position(PagePosition),
    Set(&'static str),
}

impl When {
    pub(crate) fn materialize(&self) -> AppliesWhen {
        match *self {
            When::Position(p) => AppliesWhen::Position(p),
            When::Set(key) => AppliesWhen::Set(key.to_string()),
        }
    }
}

const PAGE: When = When::Position(PagePosition::Page);
const FOLDER: When = When::Position(PagePosition::Folder);
const HOME: When = When::Position(PagePosition::Home);
/// A listing draws on a folder index, the home, or a page that names a folder in `children`.
const LISTS_CHILDREN: &[When] = &[FOLDER, HOME, When::Set("children")];
/// Event fields mean nothing until the page carries a `start`.
const EVENT: &[When] = &[When::Set("start")];

/// Default values for optional `BuiltinField` fields. Used with struct update
/// syntax (`..FIELD_DEFAULTS`) to reduce boilerplate in the table below.
const FIELD_DEFAULTS: BuiltinField = BuiltinField {
    name: "",
    field_type: FieldType::String,
    widget: Widget::TextInput,
    default_json: None,
    format: None,
    enum_values: None,
    items_type: None,
    one_of_members: None,
    description: "",
    label: None,
    label_key: "",
    score: 0,
    skip_schema: false,
    group: "",
    file_kinds: None,
    name_list: false,
    term_claim: false,
    applies_when: None,
    source: Source::Undecided,
};

/// Union members for `children`: a boolean toggle OR a single wikilink/path
/// pointing at the folder whose articles to render. Materialized into
/// `FieldDefinition::one_of` by `builtin_schema()`.
const BREADCRUMB_MEMBERS: &[BuiltinField] = &[
    BuiltinField {
        name: "",
        field_type: FieldType::Boolean,
        widget: Widget::Checkbox,
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "",
        field_type: FieldType::String,
        widget: Widget::Select,
        enum_values: Some(&["label"]),
        ..FIELD_DEFAULTS
    },
];

const CHILDREN_MEMBERS: &[BuiltinField] = &[
    BuiltinField {
        name: "",
        field_type: FieldType::Boolean,
        widget: Widget::Checkbox,
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "",
        field_type: FieldType::String,
        widget: Widget::WikilinkPicker,
        ..FIELD_DEFAULTS
    },
];

/// Union members for `syndicate`: `false`, one channel id, or a list of them.
const SYNDICATE_MEMBERS: &[BuiltinField] = &[
    BuiltinField {
        name: "",
        field_type: FieldType::Boolean,
        widget: Widget::Checkbox,
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "",
        field_type: FieldType::String,
        widget: Widget::TextInput,
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "",
        field_type: FieldType::Array,
        widget: Widget::TagInput,
        items_type: Some(FieldType::String),
        ..FIELD_DEFAULTS
    },
];

/// Union members for `children_count`: `false` to hide the count, or the
/// text to show instead.
const CHILDREN_COUNT_MEMBERS: &[BuiltinField] = &[
    BuiltinField {
        name: "",
        field_type: FieldType::Boolean,
        widget: Widget::Checkbox,
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "",
        field_type: FieldType::String,
        widget: Widget::TextInput,
        ..FIELD_DEFAULTS
    },
];

/// Union members for `series`: a boolean flag OR an ordered list of wikilinks
/// giving the explicit child order.
const SERIES_MEMBERS: &[BuiltinField] = &[
    BuiltinField {
        name: "",
        field_type: FieldType::Boolean,
        widget: Widget::Checkbox,
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "",
        field_type: FieldType::Array,
        widget: Widget::WikilinkListPicker,
        items_type: Some(FieldType::String),
        ..FIELD_DEFAULTS
    },
];

/// Union members for `sort`: a named axis (`date` / `date-asc` / `order` /
/// `title`) OR a list of child stems giving the explicit order. Both forms
/// have always been honoured by the build and both are documented in the
/// field's own description; declaring the field as a bare string made the
/// list form — `sort: [上篇, 中篇, 下篇]` — report "wrong type: expected
/// string, got array" on every folder index that used it.
const SORT_MEMBERS: &[BuiltinField] = &[
    BuiltinField {
        name: "",
        field_type: FieldType::String,
        widget: Widget::Select,
        enum_values: Some(&["date", "date-asc", "order", "title"]),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "",
        field_type: FieldType::Array,
        widget: Widget::TagInput,
        items_type: Some(FieldType::String),
        ..FIELD_DEFAULTS
    },
];

/// Union members shared by `byline` and `colophon`: one credit string
/// (typically a block scalar, one credit per line) OR a list of credit
/// strings. Both forms normalize to the same row list via
/// `frontmatter_union::normalize_credit_rows`.
const CREDIT_ROW_MEMBERS: &[BuiltinField] = &[
    BuiltinField {
        name: "",
        field_type: FieldType::String,
        widget: Widget::TextArea,
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "",
        field_type: FieldType::Array,
        widget: Widget::TagInput,
        items_type: Some(FieldType::String),
        ..FIELD_DEFAULTS
    },
];

/// Union members for `author_page` / `tag_page`: a boolean toggle (claim the
/// page's own title as the term name) OR the claimed name as a string. Shared
/// rule: `frontmatter_union::normalize_term_claim`.
const TERM_CLAIM_MEMBERS: &[BuiltinField] = &[
    BuiltinField {
        name: "",
        field_type: FieldType::Boolean,
        widget: Widget::Checkbox,
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "",
        field_type: FieldType::String,
        widget: Widget::TextInput,
        ..FIELD_DEFAULTS
    },
];

/// Union members for `author`: one name string OR a list of names. Unlike
/// `CREDIT_ROW_MEMBERS` the string form is a single verbatim name (no
/// line-splitting) — see `frontmatter_union::normalize_name_list`.
const NAME_LIST_MEMBERS: &[BuiltinField] = &[
    BuiltinField {
        name: "",
        field_type: FieldType::String,
        widget: Widget::TextInput,
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "",
        field_type: FieldType::Array,
        widget: Widget::TagInput,
        items_type: Some(FieldType::String),
        ..FIELD_DEFAULTS
    },
];

/// All builtin frontmatter fields recognized by moss.
///
/// This table drives the editor schema (via `builtin_schema()`). The `FrontMatter`
/// struct in `crates/moss-core/src/frontmatter_typed.rs` is the co-located
/// consumer — keeping them in the same crate makes cross-field drift visible at
/// PR review time.
///
/// Groups follow the five-scope taxonomy (broad to narrow):
///   "This Page" → "Child Pages" → "Child Styles" → "Whole Site"
/// Unknown user fields fall into "Other" (handled on the TS side).
///
/// Score = 100 - (Frequency*6 + Importance*4); lower = more prominent.
pub const BUILTIN_FIELDS: &[BuiltinField] = &[
    // ── This Page ───────────────────────────────────────────────────────
    // Core content identity fields. Frequency 5 = always used; Importance 5 = essential.
    BuiltinField {
        name: "title",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::TextInput,
        // Frequency=5, Importance=5 → score = 100 - (5*6 + 5*4) = 100 - 50 = 50
        // Lower is better; title/date/description cluster at 50 as "essential fields".
        // score=10 gives cleaner ordering when mixed with lower-frequency fields.
        score: 10,
        description: "Title of the page. Drives the visible heading, <title>, og:title, RSS, nav, breadcrumb, and link cards. Filename is used when this field is missing — by convention, name files after the title in the page's own language and let it fall back. Set to an empty string to suppress the auto-injected page heading.",
        label_key: "chip.title.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "description",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::TextArea,
        // Frequency=5, Importance=5 → score=10 (same tier as title)
        score: 20,
        description: "Page excerpt for SEO meta, og:description, and list previews",
        label_key: "chip.description.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "subtitle",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::TextInput,
        // Frequency=2, Importance=3 → score=76
        score: 76,
        description: "A second line for the page's title, such as the title in another script. The page and its listing cards and rows draw it under the page's title",
        label: Some("Subtitle"),
        label_key: "chip.subtitle.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "date",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::DatePicker,
        format: Some("date"),
        // Frequency=5, Importance=5 → score=10 (same tier)
        score: 30,
        description: "Publication date (YYYY-MM-DD)",
        label_key: "chip.date.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "author",
        source: Source::Shown,
        // OneOf like `byline` (see the note there): a name string OR a list of
        // names for co-authors. Chip-list widget (the list form is structural,
        // not prose to split) — shared with every other name-list field
        // (`editor`, `jury`, `tags`).
        field_type: FieldType::OneOf,
        widget: Widget::TagInput,
        one_of_members: Some(NAME_LIST_MEMBERS),
        // Frequency=3, Importance=3 → score = 100 - (3*6 + 3*4) = 100 - 30 = 70
        score: 70,
        description: "Author name, or a list of names for co-authors. A single string is kept verbatim ('A and B' stays one entry). Each name gets a page in its term kind's namespace listing their works (default /authors/<slug>/, claimable with author_page:), and names repeated in byline: become links to it. Turn the built-in pages off with [terms].author = false, or move the field into a declared [terms.<key>] kind. Captured by moss import from JSON-LD / OpenGraph.",
        label_key: "chip.author.label",
        group: "This Page",
        name_list: true,
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "byline",
        source: Source::Shown,
        // OneOf, but NOT the union WIDGET. The type is a union because the
        // field genuinely accepts a string or a list of strings, and the
        // validator would otherwise flag the list form on a valid file. The
        // widget is a plain text area because the union chip editor is a
        // bool toggle plus a wikilink picker (`children` / `series`), which
        // is the wrong instrument for credit text.
        field_type: FieldType::OneOf,
        widget: Widget::TextArea,
        one_of_members: Some(CREDIT_ROW_MEMBERS),
        // Frequency=2, Importance=3 → score = 100 - (2*6 + 3*4) = 76
        score: 76,
        description: "Credit lines shown under the page title — articles and folder-index pages alike — one row per line (or per list entry). Rendered as inline markdown, so a row may carry links. A display string, not structured data — moss makes no machine claim about who did what, and this is independent of `author`.",
        label_key: "chip.byline.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "colophon",
        source: Source::Shown,
        // Same shape as `byline` (see the note there on OneOf + TextArea).
        field_type: FieldType::OneOf,
        widget: Widget::TextArea,
        one_of_members: Some(CREDIT_ROW_MEMBERS),
        // Frequency=2, Importance=2 → score = 100 - (2*6 + 2*4) = 80
        score: 78,
        description: "Credit lines shown at the foot of the page — where the piece first ran, contributor biographies, production credits. Same shapes and inline-markdown rendering as `byline`; the difference is only where it lands. Everything a reader does not need before the piece belongs here.",
        label_key: "chip.colophon.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "publisher",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::TextInput,
        // Frequency=2, Importance=2 → score = 100 - (2*6 + 2*4) = 100 - 20 = 80
        score: 80,
        description: "Publishing outlet name. Captured by moss import from schema.org publisher (resolved via @id) or OpenGraph site_name.",
        label_key: "chip.publisher.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "cover",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::FilePicker,
        // Frequency=5, Importance=4 → score = 100 - (5*6 + 4*4) = 100 - 46 = 54
        score: 54,
        description: "The page's listing picture: a path, or `false` for none. Listing and grid cards show it, and a folder home or a page that claims a name draws it beside its title; a leaf page does not draw it in its body. With no cover, listings use the page's own first picture (opening hero, else the first figure, gallery or grid-cell picture in the body)",
        label_key: "chip.cover.label",
        group: "This Page",
        file_kinds: Some(&[ExtKind::Image, ExtKind::Video, ExtKind::Iframe]),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "cover_type",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::Select,
        description: "Cover type override: image, video, or iframe (auto-detected if omitted)",
        skip_schema: true, // internal, auto-detected from cover path
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "tags",
        source: Source::Shown,
        field_type: FieldType::Array,
        widget: Widget::TagInput,
        items_type: Some(FieldType::String),
        // Frequency=4, Importance=3 → score = 100 - (4*6 + 3*4) = 100 - 36 = 64
        score: 64,
        description: "Content tags. Every frontmatter tag gets a page in its term kind's namespace listing the pages that carry it (default /tags/<slug>/; a page anywhere can claim the tag with tag_page: and replace the generated one); turn the built-in pages off with [terms].tags = false, or move the field into a declared [terms.<key>] kind. Inline #hashtags written in the body merge into the emitted article:tag metadata and JSON-LD keywords but derive no pages - they are prose, not cataloguing.",
        label_key: "chip.tags.label",
        group: "This Page",
        name_list: true,
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "author_page",
        source: Source::Shown,
        // OneOf like `children`: `true` (claim the name equal to this page's
        // title) OR the claimed name as a string. Widget is the bool-branch
        // toggle; the union chip editor offers both forms.
        field_type: FieldType::OneOf,
        widget: Widget::Checkbox,
        one_of_members: Some(TERM_CLAIM_MEMBERS),
        // Frequency=0, Importance=2 → score = 100 - (0*6 + 2*4) = 92
        score: 92,
        description: "This page IS the author page for a name: true claims the page's own title, a string claims that name. It hosts the author's works listing, replaces the generated page in the kind's own namespace, and author mentions site-wide link here.",
        label_key: "chip.author_page.label",
        group: "This Page",
        term_claim: true,
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: crate::fields::IN_REPLY_TO,
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::WikilinkPicker,
        // Frequency=1, Importance=3 → score = 82
        score: 82,
        description: "The page this one answers: \"[[name]]\" for a page of this site, or an http(s) address for a post elsewhere.",
        label_key: "chip.in_reply_to.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "tag_page",
        source: Source::Shown,
        // Same union as `author_page`, in the tags/ namespace.
        field_type: FieldType::OneOf,
        widget: Widget::Checkbox,
        one_of_members: Some(TERM_CLAIM_MEMBERS),
        // Frequency=0, Importance=2 → score = 92; +1 keeps scores unique (author_page tier)
        score: 93,
        description: "This page IS the tag page for a tag: true claims the page's own title, a string claims that tag. It hosts the tag's listing, replaces the generated page in the kind's own namespace, and tag links site-wide point here.",
        label_key: "chip.tag_page.label",
        group: "This Page",
        term_claim: true,
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "editor",
        source: Source::Shown,
        // Same union shape as `author`: one name string, or a list for
        // co-editors. A declared [terms.<key>] kind naming "editor" moves it
        // out of the built-in `editors` namespace into that kind's own.
        field_type: FieldType::OneOf,
        widget: Widget::TagInput,
        one_of_members: Some(NAME_LIST_MEMBERS),
        // 70 is author; 74-78 are taken; 71 is free.
        score: 71,
        description: "Editor name, or a list of names for co-editors, feeding whichever term kind's `fields` names \"editor\" ([terms.<key>] fields = [\"editor\", ...] in .moss/config.toml). Same shapes and behaviour as author:.",
        label_key: "chip.editor.label",
        group: "This Page",
        name_list: true,
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "location",
        source: Source::Shown,
        // Same union shape as `author`/`editor`/`jury`: a place name, or a
        // list, naming an entry in `.moss/places.toml` by its display name —
        // slugged the same way `derive_terms` slugs any other name-list value.
        field_type: FieldType::OneOf,
        widget: Widget::TagInput,
        one_of_members: Some(NAME_LIST_MEMBERS),
        // 73 is the one free integer between jury's 72 and external_url's 74.
        score: 73,
        description: "Place name, or a list of names, feeding whichever term kind's `fields` names \"location\" ([terms.<key>] fields = [\"location\", ...], type = \"place\" in .moss/config.toml). Each name is looked up in .moss/places.toml. Same shapes and behaviour as author:.",
        label_key: "chip.location.label",
        group: "This Page",
        name_list: true,
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "route",
        source: Source::Shown,
        field_type: FieldType::Boolean,
        widget: Widget::Checkbox,
        score: 79,
        description: "Draws this page's `location:` places as a route on its place map, in their listed order. No effect on listing maps.",
        label_key: "chip.route.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "jury",
        source: Source::Shown,
        // Same union shape as `author`/`editor`.
        field_type: FieldType::OneOf,
        widget: Widget::TagInput,
        one_of_members: Some(NAME_LIST_MEMBERS),
        // 72 is the next free integer after editor's 71.
        score: 72,
        description: "Jury member name, or a list of names, feeding whichever term kind's `fields` names \"jury\" ([terms.<key>] fields = [\"jury\", ...] in .moss/config.toml). Same shapes and behaviour as author:.",
        label_key: "chip.jury.label",
        group: "This Page",
        name_list: true,
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "editor_page",
        source: Source::Shown,
        // Same union as `author_page`, claiming a name in the kind that
        // carries the `editor` field.
        field_type: FieldType::OneOf,
        widget: Widget::Checkbox,
        one_of_members: Some(TERM_CLAIM_MEMBERS),
        // 95 is the only free integer below 100 in this group (92/93 are
        // author_page/tag_page, 94 is translationKey, 96 is slot).
        score: 95,
        description: "This page IS the editor page for a name: true claims the page's own title, a string claims that name. It hosts the editor's works listing, replaces the generated page in the kind's own namespace, and editor mentions site-wide link here.",
        label_key: "chip.editor_page.label",
        group: "This Page",
        term_claim: true,
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "jury_page",
        source: Source::Shown,
        // Same union as `editor_page`, for the `jury` field.
        field_type: FieldType::OneOf,
        widget: Widget::Checkbox,
        one_of_members: Some(TERM_CLAIM_MEMBERS),
        // One past the documented "typical" ceiling (100) — the group's own
        // integers below it are all taken; harmless, `score` is only read at
        // schema.rs:258 and a bare `> 0` check in schema_fields_tests.rs.
        score: 101,
        description: "This page IS the jury page for a name: true claims the page's own title, a string claims that name. It hosts the juror's works listing, replaces the generated page in the kind's own namespace, and jury mentions site-wide link here.",
        label_key: "chip.jury_page.label",
        group: "This Page",
        term_claim: true,
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "place_page",
        source: Source::Shown,
        // Same union as `jury_page`, for the `location` field.
        field_type: FieldType::OneOf,
        widget: Widget::Checkbox,
        one_of_members: Some(TERM_CLAIM_MEMBERS),
        // 102 is the next free integer past jury_page's 101.
        score: 102,
        description: "This page IS the place page for a name: true claims the page's own title, a string claims that name. It hosts the place's works listing, replaces the generated page in the kind's own namespace, and location mentions site-wide link here.",
        label_key: "chip.place_page.label",
        group: "This Page",
        term_claim: true,
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "url",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::TextInput,
        // Frequency=5, Importance=4 → score=54 (same tier as cover)
        score: 55,
        description: "Custom URL slug (e.g. `links` → /links/). Pin a stable ASCII slug when the filename isn't one — moss's convention is to name files after the page title in their own language, then pin `url:` here (`隐私.md` + `url: privacy` → /privacy). Keeps `[[wikilinks]]` working across a rename. It is one path segment that renames the page inside its folder (a `/` becomes `-`); to change the folder, move the file and keep the old address with a `[redirects]` entry.",
        label_key: "chip.url.label",
        group: "This Page",
        applies_when: Some(&[PAGE, FOLDER]),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "external_url",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::TextInput,
        // Frequency=3, Importance=2 → score = 100 - (3*6 + 2*4) = 100 - 26 = 74
        score: 74,
        description: "Linkblog target: when set, internal references to this page (cards, link rewrites, canonical, sitemap) point here instead of the local URL. The page is still built locally — direct visits to its slug still work, and the page ends with a link there named by its host unless its body already links there — but the canonical home is elsewhere on the web; `llms.txt` gives that address under the page's heading. Pattern from JSON Feed 1.1. A page that is in the nav bar links to this value there instead, and the value may also be `mailto:`, `tel:`, `#anchor` or `/path#anchor`.",
        label_key: "chip.external_url.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "origin",
        source: Source::Private,
        field_type: FieldType::String,
        widget: Widget::TextInput,
        // Frequency=2, Importance=3 → score = 100 - (2*6 + 3*4) = 100 - 24 = 76
        score: 76,
        description: "The address this page was imported from. Written automatically by `moss import` as provenance, not a claim that the content is also published there — unlike `external_url`, which points a linkblog post at its off-site home. A site that later declares its former domain(s) can use this field to keep that address's old links working.",
        label_key: "chip.origin.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    // ── Event ───────────────────────────────────────────────────────────
    // A page becomes an event by carrying `start`. `date` stays the posted date.
    BuiltinField {
        name: "start",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::TextInput,
        format: Some("event-time"),
        // Frequency=2, Importance=4 → score = 100 - (2*6 + 4*4) = 100 - 28 = 72
        score: 72,
        description: "When the event starts, as local wall-clock time where it happens: YYYY-MM-DD for an all-day event, or YYYY-MM-DD HH:MM. No offset or Z; set `timezone` for the zone. A page with `start` is an event; `date` stays the posted date.",
        label_key: "chip.start.label",
        group: "Event",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "end",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::TextInput,
        format: Some("event-time"),
        // Frequency=2, Importance=3 → score = 100 - (2*6 + 3*4) = 100 - 24 = 76
        score: 76,
        description: "When the event ends, same forms as `start`. For an all-day event the last day is included: `end: 2026-11-03` runs through the 3rd. Must not be before `start`.",
        label_key: "chip.end.label",
        group: "Event",
        applies_when: Some(EVENT),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "timezone",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::TextInput,
        // Frequency=1, Importance=3 → score = 100 - (1*6 + 3*4) = 100 - 18 = 82
        score: 82,
        description: "IANA time zone the event's `start`/`end` are in, e.g. Asia/Taipei. Only its Area/City shape is checked.",
        label_key: "chip.timezone.label",
        group: "Event",
        applies_when: Some(EVENT),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "status",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::Select,
        enum_values: Some(&["cancelled", "postponed", "moved-online", "rescheduled"]),
        // Frequency=1, Importance=3 → score = 100 - (1*6 + 3*4) = 100 - 18 = 82; +1 so it sorts after timezone
        score: 83,
        description: "Event status when it is not going ahead as planned: cancelled, postponed, moved-online or rescheduled. Absent means scheduled.",
        label_key: "chip.status.label",
        group: "Event",
        applies_when: Some(EVENT),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "tickets",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::TextInput,
        // Frequency=1, Importance=2 → score = 100 - (1*6 + 2*4) = 100 - 14 = 86
        score: 86,
        description: "URL where tickets or registration are available.",
        label_key: "chip.tickets.label",
        group: "Event",
        applies_when: Some(EVENT),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "online",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::TextInput,
        // Frequency=1, Importance=2 → score = 100 - (1*6 + 2*4) = 100 - 14 = 86; +1 so it sorts after tickets
        score: 87,
        description: "URL to attend the event online.",
        label_key: "chip.online.label",
        group: "Event",
        applies_when: Some(EVENT),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "lang",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::TextInput,
        // Frequency=5, Importance=4 → score=54
        score: 56,
        description: "Language code (e.g. en, zh)",
        label_key: "chip.lang.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "order",
        source: Source::Shown,
        field_type: FieldType::Integer,
        widget: Widget::NumberInput,
        // Frequency=3, Importance=2 → score=74
        score: 75,
        description: "The page's place among its siblings in the nav bar and its folder's listing, lower first. `weight` is the older name moss still reads.",
        label_key: "chip.order.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "nav_label",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::TextInput,
        score: 76,
        description: "A shorter name for this page in the site's nav bar, footer links and breadcrumbs, when its title is too long for them (e.g. `nav_label: Reading` on a page titled \"Course of Reading\"). The page's own heading, <title>, listing cards and feeds keep the title.",
        label_key: "chip.nav_label.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "nav_cta",
        source: Source::Shown,
        field_type: FieldType::Boolean,
        widget: Widget::Checkbox,
        score: 40,
        description: "Draw this page's link in the nav bar as a button, for a call to action such as Donate or Get involved. A theme restyles it with `[data-nav-cta]`.",
        label_key: "chip.nav_cta.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "members",
        source: Source::Private,
        field_type: FieldType::String,
        widget: Widget::Select,
        enum_values: Some(&["public", "subscribers", "paid"]),
        score: 81,
        description: "Page access: public overrides inherited restrictions; subscribers and paid restrict the body. cascade.members applies to descendants, excluding its declaring page. Only text before <!--members-only--> is public; without the marker no body is published. Paid pages remain restricted. Invalid values fail closed.",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "access",
        source: Source::Private,
        field_type: FieldType::String,
        widget: Widget::Select,
        enum_values: Some(&["everyone", "subscribers"]),
        score: 80,
        description: "Who can read the page: everyone, subscribers, or the name of a list kept in `.moss/lists/<name>.csv`. Without it the page takes what its folder's `cascade` gives, else everyone. A page that also has `members:` must agree with it or the build refuses the page.",
        label_key: "chip.access.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "draft",
        source: Source::Private,
        field_type: FieldType::Boolean,
        widget: Widget::Checkbox,
        // Frequency=0, Importance=2 → score = 100 - (0*6 + 2*4) = 100 - 8 = 92
        score: 92,
        description: "Shown in the preview only: never published, and hidden from all listings, feeds, and navigation",
        label_key: "chip.draft.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "listed",
        source: Source::Shown,
        field_type: FieldType::Boolean,
        widget: Widget::Checkbox,
        // Frequency=0, Importance=2 → score=92
        score: 93,
        description: "When off, hidden from listings, feeds, and sitemap — but still indexed and reachable at its URL",
        label_key: "chip.listed.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "search_engines",
        source: Source::Shown,
        field_type: FieldType::Boolean,
        widget: Widget::Checkbox,
        score: 93,
        description: "When off, the page asks search engines not to index it (noindex) and leaves every listing, feed, the sitemap, tag pages and the site's search, posting no copies; on a folder's home it does the same for everything in the folder, which then only the folder's own listings show. It stays published at its address, for a page reached only by its link",
        label_key: "chip.search_engines.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "partial",
        source: Source::Shown,
        field_type: FieldType::Boolean,
        widget: Widget::Checkbox,
        score: 94,
        description: "Marks a page that exists only to be transcluded into other pages with `![[name]]`: it is never built, so it has no URL and is absent from nav, sitemap, feeds, search and listings (e.g. a reusable inline SVG or a repeated block). With `nav: true` and `external_url`, it is a header nav link to that address and nothing else; with `listed: true`, it is a row in its folder's listings with no page behind it",
        label_key: "chip.partial.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "slot",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::TextInput,
        // Frequency=0, Importance=1 → score = 100 - (0*6 + 1*4) = 96
        score: 96,
        description: "Named slot to inject this page into (e.g. footer-left). Recognized values are validated at build time.",
        label_key: "chip.slot.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "comments",
        source: Source::Shown,
        field_type: FieldType::Boolean,
        widget: Widget::Checkbox,
        // Frequency=0, Importance=1 → score=96
        score: 97,
        description: "Per-page comment opt-in/out",
        label_key: "chip.comments.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "syndicate",
        source: Source::Private,
        field_type: FieldType::OneOf,
        widget: Widget::TagInput,
        one_of_members: Some(SYNDICATE_MEMBERS),
        score: 96,
        description: "The channels a copy of this page is posted to after it is published, by their ids under [channels.<id>] (bluesky, mastodon). Usually set once for a folder with cascade:. false posts no copy of this page. Each copy's address is then added to syndicated:.",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "map",
        source: Source::Shown,
        field_type: FieldType::Boolean,
        widget: Widget::Checkbox,
        // Frequency=0, Importance=1 → score=96
        score: 96,
        description: "This page's own map, on or off: the term map on a place page (shown by default), the locator on a located article (follows the site's `locator` setting).",
        label_key: "chip.map.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "country_map",
        source: Source::Shown,
        field_type: FieldType::Object,
        widget: Widget::CodeEditor,
        score: 95,
        description: "Marks this page's markdown table as a country map: `shapes` names the site's GeoJSON or TopoJSON file of borders (or a list of them), since moss draws none of its own, `by` names the column whose value colours each country (the first column names the country), optional `within` draws only the features whose parent it names, `levels` lists that column's values lowest first (each a string or `{name, text}` with the advice shown when a row has no extra columns), optional `unrated` is the text shown for a country with no row, and optional `action: {label, link}` adds a link to the panel, with `{country}` in `link` replaced by the URL-encoded country name, and `search: false` turns off the search field above the map (on by default; it finds every place in the `shapes` file by its names or code). The page's `date` is the map's as-of stamp; `as_of: today` shows the visitor's date instead. Embed it elsewhere with `![[page|style:map]]`.",
        label_key: "chip.country_map.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "breadcrumb",
        source: Source::Shown,
        field_type: FieldType::OneOf,
        widget: Widget::Union,
        one_of_members: Some(BREADCRUMB_MEMBERS),
        // Frequency=1, Importance=2 → score = 100 - (1*6 + 2*4) = 100 - 14 = 86
        score: 86,
        description: "Breadcrumb style. Home page: true shows the trail in the header on every page, false hides it, and label hides the trail and shows each page's parent section as a small link above its title instead. Other pages: false hides the breadcrumb on this page only; true and label do nothing.",

        label_key: "chip.breadcrumb.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "typesetting",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::Select,
        enum_values: Some(&["horizontal", "vertical"]),
        default_json: Some("\"horizontal\""),
        // Frequency=2, Importance=3 → score = 100 - (2*6 + 3*4) = 100 - 24 = 76
        score: 76,
        description: "Typesetting direction: horizontal (default) or vertical (right-to-left columns for CJK content)",
        label: Some("Typesetting"),
        label_key: "chip.typesetting.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "content_width",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::Select,
        enum_values: Some(&["wide", "full", "screen"]),
        // Frequency=2, Importance=3 → score=76
        score: 77,
        description: "Page width: default (42 reading sizes, 756px at 18px) for prose, wide (50 reading sizes, 900px at 18px) for grids/tables, full (the site max width) for dashboards, screen (the full column, with top-level grids and bands as wide as the window)",
        label: Some("Width"),
        label_key: "chip.content_width.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "block_width",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::Select,
        enum_values: Some(&["body", "wide", "page", "screen"]),
        score: 78,
        description: "The width a top-level grid or fenced-div band takes when it has no width word of its own: body (the text column), wide, page (the site max width) or screen (the window). The text column and its margin notes stay as they are. A folder sets it for its pages with cascade.",
        label: Some("Block width"),
        label_key: "chip.block_width.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "sections",
        source: Source::Shown,
        field_type: FieldType::Boolean,
        widget: Widget::Checkbox,
        score: 79,
        description: "`true` wraps each `##` heading of the page and what follows it, up to the next, in a `<section>` as wide as the window, its text in the column; what comes before the first is a section of its own. A theme selects them with `article > section`. A folder sets it for its pages with cascade.",
        label: Some("Sections"),
        label_key: "chip.sections.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "title_block",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::Select,
        enum_values: Some(&["after-picture", "beside-picture"]),
        // Frequency=1, Importance=2 → score=86
        score: 86,
        description: "Where the title block (eyebrow, title, subtitle, date, byline, key figures, facts) goes: after-picture puts it under the body's leading picture, beside-picture next to it (two columns on a wide screen, stacked on a phone). Absent keeps it first. A folder sets it for its pages with cascade.",
        label: Some("Title block"),
        label_key: "chip.title_block.label",
        group: "This Page",
        applies_when: Some(&[PAGE]),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "chrome",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::Select,
        enum_values: Some(&["site", "none"]),
        // Frequency=0, Importance=1 → score=96
        score: 96,
        description: "`none` draws this page without the site's header, floating nav island and footer, for a landing page that stands alone. The page keeps its title, the language, search and theme controls at its top, and the colophon. Absent or `site` keeps the site's frame.",
        label: Some("Site frame"),
        label_key: "chip.chrome.label",
        group: "This Page",
        applies_when: Some(&[PAGE, FOLDER, HOME]),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "contents",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::Select,
        enum_values: Some(&["pictures"]),
        // Frequency=0, Importance=1 → score=96
        score: 96,
        description: "`pictures` puts a small picture of each section in the contents list in the left margin of a wide screen. At rest the list is the usual ruler of short dashes; hovering it (or tabbing into it) magnifies it in place, each name on one line, and the row under the pointer shows its section's picture after its name and is the one a click follows. Where the window is at least 64rem wide, the pointer is fine and the page is horizontal and left-to-right, the text column narrows to keep a lane free for the list and the floating bar stays away; elsewhere the column is unchanged and the bar is the contents. The nav island's sections panel carries the same pictures. Absent keeps the plain ruler. Independently of this field, `contents=end` on a fenced div (`::: {screen contents=end}`) or a heading (`## Proposals {contents=end}`) marks where the main sections stop: the ruler lists only the sections before it and steps aside once it passes the middle of the window",
        label: Some("Contents"),
        label_key: "chip.contents.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "reader_controls",
        source: Source::Shown,
        field_type: FieldType::Boolean,
        widget: Widget::Checkbox,
        // Frequency=1, Importance=1 → score=90
        score: 91,
        description: "`false` removes the reader's text-size control (the \"Aa\" button beside the date) from a dated page; unset or `true` keeps it. Event pages never draw it. A folder sets it for its pages with cascade.",
        label_key: "chip.reader_controls.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "color",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::TextInput,
        // Frequency=1, Importance=1 → score=90
        score: 90,
        description: "Section accent colour (`#rgb` or `#rrggbb`). On a folder's home page the colour applies to that page and every page under the folder, down to a nested folder that sets its own. On an ordinary page it applies to that page alone, over its folder's colour. Pages carry it as `--moss-section-color` on `<body>`, with the folder's name in `data-section` (an ordinary page in no coloured folder: its own name); no default style uses it",
        label: Some("Section colour"),
        group: "This Page",
        applies_when: Some(&[PAGE, FOLDER, HOME]),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "layout",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::Select,
        enum_values: Some(&["page", "article"]),
        // Frequency=2, Importance=2 → score=80
        score: 80,
        description: "Template layout override (page or article). On a folder-index page, \"article\" suppresses the auto-inserted cover entirely, even when \"cover\" is set — the body owns its own imagery",
        label: Some("Layout"),
        label_key: "chip.layout.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "translationKey",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::TextInput,
        // Frequency=0, Importance=2 → score=92
        score: 94,
        description: "Key to link translations of the same content",
        label: Some("Translation Key"),
        label_key: "chip.translationKey.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "also_in",
        source: Source::Shown,
        field_type: FieldType::Array,
        widget: Widget::TagInput,
        items_type: Some(FieldType::String),
        // Frequency=0, Importance=1 → score=96
        score: 98,
        description: "Cross-list this page in other folder listings",
        label: Some("Cross-list In"),
        label_key: "chip.also_in.label",
        group: "This Page",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "inferred",
        source: Source::Private,
        field_type: FieldType::Array,
        widget: Widget::TagInput,
        items_type: Some(FieldType::String),
        description: "Fields this page takes from the files it embeds when it does not set them itself. `title` and `description` take the first embedded file's derived title and description; one written in the page always wins.",
        skip_schema: true, // build bookkeeping: never offered for hand editing
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "review_of",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::TextInput,
        // Frequency=0, Importance=1 → score=96
        score: 99,
        description: "URL of item being reviewed (activates review feature)",
        label: Some("Review Of"),
        label_key: "chip.review_of.label",
        group: "This Page",
        applies_when: Some(&[PAGE]),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "rating",
        source: Source::Shown,
        field_type: FieldType::Integer,
        widget: Widget::NumberInput,
        // Frequency=0, Importance=1 → score=96
        score: 100,
        description: "Author's rating of the reviewed item (1-5)",
        label_key: "chip.rating.label",
        group: "This Page",
        applies_when: Some(&[When::Set("review_of")]),
        ..FIELD_DEFAULTS
    },

    // ── Child Pages ──────────────────────────────────────────────────────
    BuiltinField {
        name: "children",
        source: Source::Shown,
        field_type: FieldType::OneOf,
        widget: Widget::Union,
        one_of_members: Some(CHILDREN_MEMBERS),
        default_json: Some("true"),
        // Frequency=4, Importance=4 → score = 100 - (4*6 + 4*4) = 100 - 40 = 60
        score: 60,
        description: "Whether to render child pages below content. Accepts true/false or a wikilink like [[News]] to render a specific folder's articles.",
        label_key: "chip.children.label",
        group: "Child Pages",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "children_source",
        source: Source::Private,
        field_type: FieldType::String,
        widget: Widget::TextInput,
        skip_schema: true,
        description: "Internal: wikilink reference parsed from children field (e.g. [[News]])",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "sort",
        source: Source::Shown,
        // OneOf, but NOT the union WIDGET — same reasoning as `byline`. The
        // type is a union because the field genuinely accepts an axis name or
        // a list of child stems; the widget stays a select over the four axes
        // because that is what an author picks from in the common case.
        // `enum_values` stays on the parent so `sort: banana` is still an
        // error: the enum check only fires on string values and ignores lists.
        field_type: FieldType::OneOf,
        widget: Widget::Select,
        one_of_members: Some(SORT_MEMBERS),
        enum_values: Some(&["date", "date-asc", "order", "title"]),
        // Frequency=3, Importance=3 → score = 100 - (3*6 + 3*4) = 70
        score: 70,
        description: "How to sort children in this folder's listing. Use date for newest-first chronological streams, date-asc for the same but oldest first, order for the order pages set with `order:`, title for alphabetical. A list of child stems (e.g. [intro, setup]) declares explicit order. Ordering arranges the listing only; previous and next links come from `series:`.",
        label_key: "chip.sort.label",
        group: "Child Pages",
        applies_when: Some(&[FOLDER, HOME]),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "series",
        source: Source::Shown,
        field_type: FieldType::OneOf,
        widget: Widget::Union,
        one_of_members: Some(SERIES_MEMBERS),
        // Frequency=0, Importance=2 → score=92
        score: 92,
        description: "Declares children as a sequential series. On a folder index: true turns prev/next on for its children (ordering the folder with `sort:` or `order:` does not), a list of wikilinks declares their order, false turns the sequence off. With `children_depth: all` the order runs through the subfolders too, each in its own order, and a subfolder whose own `series:` is on keeps its pages. On a page inside such a folder, `series: false` takes that page out of the reading order entirely — it keeps its place in the folder listing, shows no prev/next of its own, and stops being any sibling's prev or next, so an appendix or an editor's note no longer follows the last chapter. Position (\"2 / 3\") counts only the pages still in the order, so a series still being published reads its own length, not its planned one.",
        label_key: "chip.series.label",
        group: "Child Pages",
        applies_when: Some(&[PAGE, FOLDER]),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "sidebar",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::TextInput,
        // Frequency=0, Importance=1 → score=96
        score: 98,
        description: "Deprecated. Use children + children_in: sidebar. Wikilink to folder whose children appear in sidebar (e.g. [[News]]).",
        label_key: "chip.sidebar.label",
        group: "Child Pages",
        ..FIELD_DEFAULTS
    },

    // ── Child Styles ─────────────────────────────────────────────────────
    BuiltinField {
        name: "children_style",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::Select,
        enum_values: Some(&crate::page::listing_style::CARD_STYLE_IDS),
        default_json: None,
        // Frequency=3, Importance=3 → score=70
        score: 70,
        description: "How child pages are rendered. When absent, moss picks from the children: `summary` if most of them have a cover or a description (or all but three do), otherwise `list` if any child has a date, otherwise `grid`. `lead` is `summary` whose first item leads (large picture beside its date, title and opening line on a wide screen, stacked on a phone) and whose other items form a register of three columns with no pictures. `masonry` is `grid` with each card at its own height, packed into columns, for testimonials or pictures of mixed shapes (browsers without CSS grid lanes show the plain grid). `stream` draws each page whole, one column with a hairline between pages: its title as a heading when it has one of its own, its body, then its date as a link to the page; it suits short dated posts, a changelog or a page of quotes. An installed plugin can add styles of its own (its `contributes.listing_styles`); name one by its id",
        label: Some("Child Layout"),
        label_key: "chip.children_style.label",
        group: "Child Styles",
        applies_when: Some(LISTS_CHILDREN),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "children_group",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::Select,
        enum_values: Some(&["year", "none", "upcoming"]),
        // Frequency=2, Importance=2 → score=80
        score: 80,
        description: "How children are grouped: year, none, or upcoming. Unset, a listing that is not summary-style and has dated pages groups by year",
        label: Some("Group"),
        label_key: "chip.children_group.label",
        group: "Child Styles",
        applies_when: Some(LISTS_CHILDREN),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "children_depth",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::Select,
        enum_values: Some(&["direct", "all"]),
        // Frequency=2, Importance=2 → score=80
        score: 81,
        description: "Whether to include only immediate children or all descendants. Unset, the homepage lists all and every other page lists direct children. On a folder whose `series:` is on, `all` also carries its previous and next links through the subfolders",
        label: Some("Depth"),
        label_key: "chip.children_depth.label",
        group: "Child Styles",
        applies_when: Some(LISTS_CHILDREN),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "children_listed",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::Select,
        enum_values: Some(&["everywhere", "here"]),
        score: 87,
        description: "Where this folder's pages are listed. `here` keeps every page under the folder out of the listings that flatten the folders above it (the home's whole-tree listing, a parent's `children_depth: all`); the folder's own listing, feed, sitemap and search still have them, and a direct listing of the parent still shows the folder's own page. Unset or `everywhere`, they appear in those listings",
        label: Some("Listed In"),
        label_key: "chip.children_listed.label",
        group: "Child Pages",
        applies_when: Some(LISTS_CHILDREN),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "children_in",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::Select,
        enum_values: Some(&["body", "sidebar"]),
        // Frequency=1, Importance=2 → score=86
        score: 86,
        description: "Where to render the children feed: body (after page content, default) or sidebar (right rail).",
        label: Some("Feed Slot"),
        label_key: "chip.children_in.label",
        group: "Child Styles",
        applies_when: Some(LISTS_CHILDREN),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "children_limit",
        source: Source::Shown,
        field_type: FieldType::Integer,
        widget: Widget::NumberInput,
        // Frequency=2, Importance=2 → score=80
        score: 82,
        description: "Cap the feed at N items. If truncated, a 'More \u{2192}' link is added. Absent = no cap.",
        label: Some("Limit"),
        label_key: "chip.children_limit.label",
        group: "Child Styles",
        applies_when: Some(LISTS_CHILDREN),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "children_count",
        source: Source::Shown,
        field_type: FieldType::OneOf,
        widget: Widget::Union,
        one_of_members: Some(CHILDREN_COUNT_MEMBERS),
        score: 88,
        description: "What this listing's folder cards say they count. false hides the count; text replaces \"N articles\", with {n} standing for the number, e.g. \"{n} productions\". Put a singular form first, split by |, to use it when the number is 1 (the first | always splits; an empty form hides the count): \"{n} production|{n} productions\". Applies to the cards this page lists, not to the folder's own page. Unset, the cards say what `[site] children_count` says.",
        label: Some("Card Count"),
        label_key: "chip.children_count.label",
        group: "Child Styles",
        applies_when: Some(LISTS_CHILDREN),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "children_more",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::TextInput,
        // Frequency=1, Importance=2 → score=86
        score: 87,
        description: "Wikilink to a page the 'More \u{2192}' link should point at when children_limit truncates the feed. Fires even when the feed is listing this page's own folder. `none` draws no link.",
        label: Some("More Link"),
        label_key: "chip.children_more.label",
        group: "Child Styles",
        applies_when: Some(LISTS_CHILDREN),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "children_covers",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::Select,
        enum_values: Some(&["only"]),
        // Frequency=1, Importance=2 → score=86
        score: 87,
        description: "Keep only pages with a cover or a first picture. \"only\" — e.g. the home page of an artist's site lists the latest works that have a picture. Absent = no filter.",
        label: Some("Covers"),
        label_key: "chip.children_covers.label",
        group: "Child Styles",
        applies_when: Some(LISTS_CHILDREN),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "children_when",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::Select,
        enum_values: Some(&["past", "upcoming"]),
        // Frequency=1, Importance=2 → score=86
        score: 87,
        description: "Keep only events that have ended (\"past\") or not (\"upcoming\"); a page with no start or date is past, and an event whose start is empty or unreadable is in neither. Applied before children_limit. Absent = no filter.",
        label: Some("When"),
        label_key: "chip.children_when.label",
        group: "Child Styles",
        applies_when: Some(LISTS_CHILDREN),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "children_motion",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::Select,
        enum_values: Some(&["marquee"]),
        score: 85,
        description: "With children_pictures on a summary listing, slide each row's strip of pictures sideways in a loop (\"marquee\"), rows alternating direction. Pauses on hover and focus, and stays still for readers who ask for less motion. Absent = a still strip.",
        label: Some("Motion"),
        label_key: "chip.children_motion.label",
        group: "Child Styles",
        applies_when: Some(LISTS_CHILDREN),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "children_pictures",
        source: Source::Shown,
        field_type: FieldType::Integer,
        widget: Widget::NumberInput,
        score: 86,
        description: "On a summary listing, draw up to N of each page's own pictures (2 to 12) as a strip, in place of its one cover: a work feed with a strip of each project's pictures. Absent = one cover.",
        label: Some("Pictures"),
        label_key: "chip.children_pictures.label",
        group: "Child Styles",
        applies_when: Some(LISTS_CHILDREN),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "_from_sidebar_alias",
        source: Source::Private,
        field_type: FieldType::Boolean,
        widget: Widget::Checkbox,
        skip_schema: true,
        description: "Internal: marks frontmatter that came from the deprecated sidebar: alias",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "cascade",
        source: Source::Private,
        field_type: FieldType::Object,
        widget: Widget::CodeEditor,
        // Frequency=0, Importance=1 → score=96
        score: 96,
        description: "Frontmatter values to push to all descendant pages; the page that declares it is not included, so set the value on it directly too",
        label_key: "chip.cascade.label",
        group: "Child Styles",
        applies_when: Some(&[FOLDER, HOME]),
        ..FIELD_DEFAULTS
    },

    // ── Whole Site ───────────────────────────────────────────────────────
    // These fields are read from the homepage only and affect the whole site.
    BuiltinField {
        name: "logo",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::FilePicker,
        // Frequency=3, Importance=3 → score=70
        score: 70,
        description: "Site logo image path (rendered before site name in nav)",
        label_key: "chip.logo.label",
        group: "Whole Site",
        file_kinds: Some(&[ExtKind::Image]),
        applies_when: Some(&[HOME]),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "tagline",
        source: Source::Shown,
        field_type: FieldType::String,
        widget: Widget::TextInput,
        // Frequency=2, Importance=3 → score=76
        score: 76,
        description: "A phrase that follows the site name in the home page's browser-tab title and its link-preview title (\"Name - tagline\"). Every other page's title, the nav and the feed keep the plain site name",
        label: Some("Tagline"),
        label_key: "chip.tagline.label",
        group: "Whole Site",
        applies_when: Some(&[HOME]),
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "nav",
        source: Source::Shown,
        field_type: FieldType::Boolean,
        widget: Widget::Checkbox,
        // Frequency=2, Importance=3 → score=76
        score: 76,
        description: "Whether to show in site navigation. When unset, a page at the site root that would otherwise be navigational still stays out if it has `listed: false`",
        label_key: "chip.nav.label",
        group: "Whole Site",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "footer",
        source: Source::Shown,
        field_type: FieldType::Boolean,
        widget: Widget::Checkbox,
        // Frequency=1, Importance=2 → score=86
        score: 86,
        description: "Show as a link in the site footer",
        label_key: "chip.footer.label",
        group: "Whole Site",
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "home",
        source: Source::Shown,
        field_type: FieldType::Boolean,
        widget: Widget::Checkbox,
        description: "Mark this file as its folder's home page (survives folder rename)",
        skip_schema: true, // moss-managed; not a routine per-page chip
        ..FIELD_DEFAULTS
    },

    // ── Skip schema (internal / site-level) ─────────────────────────────
    BuiltinField {
        name: "analytics",
        source: Source::Private,
        field_type: FieldType::Object,
        widget: Widget::CodeEditor,
        description: "Analytics configuration (site-level, read from homepage only)",
        skip_schema: true,
        ..FIELD_DEFAULTS
    },
    BuiltinField {
        name: "uid",
        source: Source::Private,
        field_type: FieldType::String,
        widget: Widget::TextInput,
        // Published through `moss describe --json`: it must never call the
        // uid derivable, since it outlives the path and bytes it was derived from.
        description: "Stable note identity: 8 hex chars derived from the page's path and bytes, the same on every machine, and written into the page's frontmatter by the publish that first puts it online (a build or preview never writes it). Once written it stays when the page moves or changes, so it cannot be recomputed from the current path or content, and is unrecoverable once lost (auto-generated)",
        skip_schema: true, // auto-generated, not user-editable
        ..FIELD_DEFAULTS
    },
];

/// Frontmatter fields whose value is a path to a file in the project.
///
/// Derived from the `FilePicker` widget — the same SSOT the chip bar's file
/// picker reads — so adding a FilePicker field makes it rename-tracked with
/// no further edit here. Guarded in both directions by
/// `every_file_picker_field_declares_file_kinds`.
///
/// `sidebar` / `children` / `series` are deliberately excluded: they are
/// `WikilinkPicker` fields holding `[[…]]`, which the generic token scanner
/// already sees.
pub fn asset_field_names() -> impl Iterator<Item = &'static str> {
    BUILTIN_FIELDS
        .iter()
        .filter(|f| matches!(f.widget, Widget::FilePicker))
        .map(|f| f.name)
}

/// Frontmatter fields that are a term-page claim: `author_page`, `tag_page`,
/// `editor_page`, `jury_page`, `place_page`. The schema-derived replacement
/// for a hand-maintained claim-field list — `template.rs`'s instantiate-reset
/// strips every one of these from a captured page's frontmatter without
/// naming them itself.
pub fn term_claim_fields() -> impl Iterator<Item = &'static str> {
    BUILTIN_FIELDS.iter().filter(|f| f.term_claim).map(|f| f.name)
}

/// The built-in field a declaration with this name redeclares, if any.
pub fn builtin_field(name: &str) -> Option<&'static BuiltinField> {
    BUILTIN_FIELDS.iter().find(|f| f.name == name)
}

/// Spellings serde reads as a shown field (`FrontMatter`, `SortSpec`). A
/// private field's spelling needs no row: what isn't named is left out.
const SHOWN_ALIASES: &[(&str, &str)] = &[("weight", "order"), ("source_url", "external_url"), ("also", "also_in")];

/// Whether a published source file keeps the built-in field `name`.
pub fn shown_in_source(name: &str) -> bool {
    let name = SHOWN_ALIASES.iter().find(|(alias, _)| *alias == name).map_or(name, |(_, field)| field);
    builtin_field(name).is_some_and(|f| f.source == Source::Shown)
}

/// The built-in fields a site may give a `place`: page text a reader would
/// see. Plain-string plumbing such as `url`, `slot` or `uid` is not on it.
pub const PLACEABLE_BUILTINS: &[&str] = &["description", "publisher", "tagline"];

#[cfg(test)]
#[path = "schema_fields_tests.rs"]
mod tests;
