//! Content model types driven by the schema.
//!
//! The schema defines frontmatter fields, types, and UI widget hints.
//! The built-in schema is generated from [`crate::schema_fields::BUILTIN_FIELDS`],
//! the single source of truth for all frontmatter fields moss recognizes.
//! Plugin-contributed schemas are still parsed from JSON via [`parse_schema()`].
//!
//! All types derive `Serialize` + `Deserialize` so they can cross the
//! Tauri command boundary.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

use crate::schema_fields::{BuiltinField, When, BUILTIN_FIELDS};

/// The top-level content schema.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ContentSchema {
    /// Generator that produced this schema (e.g. "moss").
    pub generator: String,
    /// Schema format version.
    pub version: String,
    /// Frontmatter field definitions.
    pub frontmatter: FrontmatterSchema,
    /// Optional shortcode definitions.
    pub shortcodes: Option<ShortcodeSchema>,
}

/// Frontmatter schema: a map of field name to definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct FrontmatterSchema {
    /// Field definitions keyed by field name.
    pub fields: HashMap<String, FieldDefinition>,
    /// Field names that exist in the build pipeline's `FrontMatter` struct
    /// but are not surfaced in the editor form (the `skip_schema: true`
    /// entries from `BUILTIN_FIELDS`). The editor uses this list to filter
    /// unknown values it shouldn't render as chips — auto-generated fields,
    /// build-only fields, and site-level config.
    ///
    /// Empty for plugin-contributed schemas loaded from JSON (they have no
    /// notion of internal fields). `#[serde(default)]` keeps backward
    /// compatibility with externally-loaded schema JSON that predates this
    /// field.
    #[serde(default)]
    pub internal_fields: Vec<String>,
}

/// A single field definition in the frontmatter schema.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct FieldDefinition {
    /// The data type of the field.
    #[serde(rename = "type")]
    pub field_type: FieldType,
    /// Which UI widget to render for this field.
    /// `None` for sub-definitions (e.g. array item types) that have
    /// no direct UI representation.
    #[serde(default)]
    pub widget: Option<Widget>,
    /// Whether this field is required.
    #[serde(default)]
    pub required: bool,
    /// Default value for the field.
    #[serde(default)]
    pub default: Option<serde_json::Value>,
    /// Format hint (e.g. "date" for YYYY-MM-DD).
    #[serde(default)]
    pub format: Option<String>,
    /// Allowed values for select/enum fields.
    #[serde(default)]
    pub enum_values: Option<Vec<String>>,
    /// What an editor shows for a value in `enum_values`: value → language tag
    /// → label. A value without an entry is shown as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enum_labels: Option<BTreeMap<String, BTreeMap<String, String>>>,
    /// Item definition for array fields.
    #[serde(default)]
    #[cfg_attr(feature = "specta", specta(type = Option<serde_json::Value>))]
    pub items: Option<Box<FieldDefinition>>,
    /// Member variants for a `OneOf` union field. Each member is a full
    /// `FieldDefinition` carrying its own `field_type` + `widget`. Only set
    /// when `field_type == OneOf`. The specta override mirrors `items` to dodge
    /// the self-referential type (the chip bar reads members structurally from
    /// JSON; it needs no nominal TS type).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "specta", specta(type = Option<Vec<serde_json::Value>>))]
    pub one_of: Option<Vec<FieldDefinition>>,
    /// Human-readable description of the field.
    #[serde(default)]
    pub description: Option<String>,
    /// Optional human-readable label for the chip bar. When `None`, the frontend
    /// falls back to using the field key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The site's own label for a field it declares: language tag → label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub labels: Option<BTreeMap<String, String>>,
    /// i18n key for the chip bar label, resolved by the TypeScript registry.
    /// `None` when no key is registered (frontend falls back to field name).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_key: Option<String>,
    /// Display score for chip bar ordering and add-property search list ordering.
    /// Lower values appear first / sort higher in the list.
    /// Formula: score = 100 - (Frequency*6 + Importance*4); see schema_fields.rs.
    /// 0 means unset (skip-schema or plugin-contributed fields, sort to end).
    /// Serialized as "priority" for backwards compatibility with the frontend.
    #[serde(default, rename = "priority")]
    pub score: u8,
    /// Source of this field definition.
    /// `None` for builtin fields, `Some("review")` for plugin-contributed fields.
    /// Used by the frontend to group fields by source in the editor form.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// UI group name for the add-property dropdown (e.g. "Common", "Children").
    /// `None` for plugin-contributed fields (shown in "Other" group).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// For `Widget::FilePicker` fields, the extension kinds the picker should
    /// restrict search results to (e.g. `cover` -> image/video, `logo` ->
    /// image only). `None` means unrestricted. Mirrors
    /// `schema_fields::BuiltinField::file_kinds` — see that field's doc comment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_kinds: Option<Vec<crate::resolve::ext_kind::ExtKind>>,
    /// Where this field can change a page: it applies when any condition holds.
    /// `None` means everywhere, an empty list nowhere. An editor reads it to
    /// leave out of its add list a field that would do nothing on the open page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applies_when: Option<Vec<AppliesWhen>>,
}

/// Where a page sits in its site: an ordinary page, a folder's index, or a
/// home (the site root's index, or the root index of a language tree such as
/// `en/`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "lowercase")]
pub enum PagePosition {
    Page,
    Folder,
    Home,
}

/// One condition under which a field takes effect.
/// Serialized as `{"position": "folder"}`, `{"set": "start"}` or `{"in": "Housing"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "lowercase")]
pub enum AppliesWhen {
    /// The page sits in this position.
    Position(PagePosition),
    /// The page's frontmatter sets this other field to a non-empty value.
    Set(String),
    /// The page is in this folder, one of [`crate::fields::folders_of`] its path.
    In(String),
}

impl AppliesWhen {
    /// Whether the condition holds on a page at `position` in `folders`
    /// ([`crate::fields::folders_of`] its path) whose own frontmatter is
    /// `values`. A field set to `false`, null or empty text is not set:
    /// `children: false` lists nothing. Folders not known yet rule nothing out.
    pub fn holds(&self, position: PagePosition, folders: &[&str], values: &std::collections::BTreeMap<String, serde_json::Value>) -> bool {
        match self {
            Self::Position(p) => *p == position,
            Self::In(folder) => folders.is_empty() || folders.contains(&folder.as_str()),
            Self::Set(field) => match values.get(field) {
                None | Some(serde_json::Value::Null | serde_json::Value::Bool(false)) => false,
                Some(serde_json::Value::String(text)) => !text.is_empty(),
                Some(_) => true,
            },
        }
    }

    /// Whether a field with these conditions takes effect there: any holds,
    /// and a field with none applies everywhere.
    pub fn any_holds(when: Option<&[Self]>, position: PagePosition, folders: &[&str], values: &std::collections::BTreeMap<String, serde_json::Value>) -> bool {
        when.is_none_or(|when| when.iter().any(|c| c.holds(position, folders, values)))
    }
}

/// Supported field types.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "lowercase")]
pub enum FieldType {
    String,
    Boolean,
    Integer,
    Number,
    Array,
    Object,
    /// A union of member variants (see `FieldDefinition::one_of`). The authored
    /// value matches exactly one member. Used for fields like `children`
    /// (bool | wikilink) and `series` (bool | wikilink-list) whose real value
    /// space the older scalar types could not express.
    OneOf,
}

/// UI widget types.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "kebab-case")]
pub enum Widget {
    TextInput,
    TextArea,
    DatePicker,
    NumberInput,
    Checkbox,
    Select,
    TagInput,
    FilePicker,
    CodeEditor,
    /// Parent dispatcher for a `OneOf` field: reads `one_of` and renders the
    /// active branch's UI. Never falls through to value-type inference.
    Union,
    /// Single wikilink/path picker with folder autocomplete (e.g. `children`).
    WikilinkPicker,
    /// Ordered list of wikilinks (e.g. `series` explicit order).
    WikilinkListPicker,
}

/// Shortcode schema: delimiters and named definitions.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ShortcodeSchema {
    /// (open_delimiter, close_delimiter) pair.
    pub delimiters: (String, String),
    /// Named shortcode definitions.
    pub definitions: HashMap<String, ShortcodeDefinition>,
}

/// A single shortcode definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ShortcodeDefinition {
    /// Display name.
    pub name: String,
    /// Whether the shortcode wraps content.
    #[serde(default)]
    pub has_content: bool,
    /// Parameter definitions.
    #[serde(default)]
    pub params: Vec<ShortcodeParam>,
}

/// A shortcode parameter.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ShortcodeParam {
    /// Parameter name.
    pub name: String,
    /// Whether the parameter is required.
    #[serde(default)]
    pub required: bool,
    /// Default value.
    #[serde(default)]
    pub default: Option<String>,
}

/// Materialize one owned [`FieldDefinition`] from a const [`BuiltinField`].
///
/// Recurses for union fields: a `BuiltinField` carrying `one_of_members`
/// becomes a `OneOf` definition whose `one_of` is each member materialized the
/// same way. This is what lets the const table (scalars only) describe a union
/// whose owned representation is a `Vec<FieldDefinition>` built here, not in
/// const context — exactly the pattern `items` already uses.
fn materialize_field(bf: &BuiltinField) -> FieldDefinition {
    let items = bf.items_type.as_ref().map(|it| {
        Box::new(FieldDefinition {
            field_type: it.clone(),
            widget: None,
            required: false,
            default: None,
            format: None,
            enum_values: None,
            enum_labels: None,
            items: None,
            one_of: None,
            description: None,
            label: None,
            labels: None,
            label_key: None,
            score: 0,
            source: None,
            group: None,
            file_kinds: None,
            applies_when: None,
        })
    });

    let one_of = bf
        .one_of_members
        .map(|members| members.iter().map(materialize_field).collect());

    let default = bf.default_json.map(|s| {
        serde_json::from_str(s)
            .unwrap_or_else(|e| panic!("invalid default_json for '{}': {}", bf.name, e))
    });

    let enum_values = bf
        .enum_values
        .map(|vals| vals.iter().map(|s| s.to_string()).collect());

    FieldDefinition {
        field_type: bf.field_type.clone(),
        widget: Some(bf.widget.clone()),
        required: false,
        default,
        format: bf.format.map(|s| s.to_string()),
        enum_values,
        enum_labels: None,
        items,
        one_of,
        description: if bf.description.is_empty() {
            None
        } else {
            Some(bf.description.to_string())
        },
        label: bf.label.map(|s| s.to_string()),
        labels: None,
        label_key: if bf.label_key.is_empty() { None } else { Some(bf.label_key.to_string()) },
        score: bf.score,
        source: None,
        group: if bf.group.is_empty() { None } else { Some(bf.group.to_string()) },
        file_kinds: bf.file_kinds.map(|kinds| kinds.to_vec()),
        applies_when: bf.applies_when.map(|when| when.iter().map(When::materialize).collect()),
    }
}

/// Return the built-in content schema.
///
/// Builds the schema programmatically from [`BUILTIN_FIELDS`] — the const
/// table in `schema_fields.rs`. Fields with `skip_schema: true` are excluded.
/// This replaces the previous `include_str!("builtin-schema.json")` approach,
/// ensuring the schema and the `FrontMatter` struct can never drift apart.
pub fn builtin_schema() -> ContentSchema {
    let mut fields = HashMap::new();
    let mut internal_fields = Vec::new();

    for bf in BUILTIN_FIELDS {
        if bf.skip_schema {
            internal_fields.push(bf.name.to_string());
            continue;
        }

        fields.insert(bf.name.to_string(), materialize_field(bf));
    }

    ContentSchema {
        generator: "moss".to_string(),
        version: "1.0".to_string(),
        frontmatter: FrontmatterSchema { fields, internal_fields },
        shortcodes: Some(ShortcodeSchema {
            delimiters: (":::".to_string(), ":::".to_string()),
            definitions: HashMap::new(),
        }),
    }
}

/// One plugin's schema contribution, as values.
pub struct PluginSchema<'a> {
    pub name: &'a str,
    pub fields: Option<&'a HashMap<String, FieldDefinition>>,
}

/// The effective schema for a site: the built-in fields; each site-declared
/// name-list field typed like `author`; its `[fields.<name>]` declarations
/// ([`crate::fields::FieldDecl::definition`]); plugin fields, additive only (a
/// built-in or an earlier plugin keeps a name it already has); and the
/// listing-style ids plugins contribute as `children_style` values.
/// Returns the schema and one message per ignored redefinition.
pub fn compose_schema(
    declared_name_lists: &[String],
    name_values: &crate::fields::FieldValues,
    declared_fields: &[(String, FieldDefinition)],
    plugins: &[PluginSchema<'_>],
    listing_styles: &[String],
) -> (ContentSchema, Vec<String>) {
    let mut schema = builtin_schema();
    let mut ignored = Vec::new();
    let fields = &mut schema.frontmatter.fields;
    if let Some(author) = fields.get("author").cloned() {
        for name in declared_name_lists {
            let mut list = author.clone();
            if let Some(values) = name_values.get(name) {
                (list.enum_values, list.enum_labels) = choice_enums(values);
            }
            fields.entry(name.clone()).or_insert(list);
        }
    }
    // A site's own declaration comes before any plugin's, and never replaces a built-in redeclared only for its place.
    for (name, def) in declared_fields {
        fields.entry(name.clone()).or_insert_with(|| def.clone());
    }
    let mut plugins: Vec<_> = plugins.iter().collect();
    plugins.sort_by(|a, b| a.name.cmp(b.name));
    for plugin in plugins {
        let mut contributed: Vec<_> = plugin.fields.into_iter().flatten().collect();
        contributed.sort_by(|a, b| a.0.cmp(b.0));
        for (name, def) in contributed {
            if fields.contains_key(name) {
                ignored.push(format!("Plugin '{}' tried to redefine field '{}', ignoring", plugin.name, name));
                continue;
            }
            let mut def = def.clone();
            def.source = Some(plugin.name.to_string());
            fields.insert(name.clone(), def);
        }
    }
    if let Some(field) = fields.get_mut("access") {
        field.enum_labels = Some(ACCESS_LABELS.iter().map(|(value, labels)| {
            (value.to_string(), ["en", "de", "zh-hans", "zh-hant"].into_iter().zip(labels).map(|(lang, text)| (lang.to_string(), text.to_string())).collect())
        }).collect());
    }
    if let Some(field) = fields.get_mut("children_style") {
        field.enum_values.get_or_insert_with(Vec::new).extend(listing_styles.iter().cloned());
    }
    (schema, ignored)
}

/// What the editor calls the built-in `access` values, as en, de, zh-hans, zh-hant.
const ACCESS_LABELS: [(&str, [&str; 4]); 2] = [
    ("everyone", ["Everyone", "Alle", "所有人", "所有人"]),
    ("subscribers", ["Subscribers", "Abonnenten", "订阅者", "訂閱者"]),
];

/// Whether `key` (a list name in NFC and lower case) reads as the label of a
/// built-in `access` value in any language, which a list may not take.
pub fn is_access_label(key: &str) -> bool {
    ACCESS_LABELS.iter().flat_map(|(_, labels)| labels).any(|label| label.to_lowercase() == key)
}

/// The values an editor offers as a menu, and each one's labels by language.
type ChoiceEnums = (Option<Vec<String>>, Option<BTreeMap<String, BTreeMap<String, String>>>);

fn choice_enums(choices: &[crate::fields::Choice]) -> ChoiceEnums {
    (
        Some(choices.iter().map(|c| c.value.clone()).collect()),
        Some(choices.iter().map(|c| (c.value.clone(), c.labels.iter().cloned().collect())).collect()),
    )
}

impl crate::fields::FieldDecl {
    /// What an editor offers for this declaration, on the widgets moss already has; `None` for a group, which holds no value.
    pub fn definition(&self) -> Option<FieldDefinition> {
        use crate::fields::FieldKind;
        let (field_type, widget, format) = match self.kind {
            FieldKind::Group => return None,
            FieldKind::Number => (FieldType::Number, Widget::NumberInput, None),
            FieldKind::Date => (FieldType::String, Widget::DatePicker, Some("date".to_string())),
            FieldKind::Choice => (FieldType::String, Widget::Select, None),
            FieldKind::Page => (FieldType::String, Widget::WikilinkPicker, None),
            FieldKind::Pages => (FieldType::Array, Widget::WikilinkListPicker, None),
            FieldKind::Url => (FieldType::String, Widget::TextInput, Some("url".to_string())),
            FieldKind::Text | FieldKind::Period | FieldKind::Count => (FieldType::String, Widget::TextInput, None),
        };
        let (enum_values, enum_labels) = if self.kind == FieldKind::Choice { choice_enums(&self.choices) } else { (None, None) };
        Some(FieldDefinition {
            field_type,
            widget: Some(widget),
            required: false,
            default: None,
            format,
            enum_values,
            enum_labels,
            items: None,
            one_of: None,
            description: None,
            label: Some(self.label_for("en")),
            labels: (!self.label.is_empty()).then(|| self.label.iter().cloned().collect()),
            label_key: None,
            score: 0,
            source: None,
            group: None,
            file_kinds: None,
            applies_when: crate::fields::scope_folders(&self.scope).map(|folders| folders.into_iter().map(|f| AppliesWhen::In(f.to_string())).collect()),
        })
    }
}

/// Parse a content schema from a JSON string.
pub fn parse_schema(json: &str) -> Result<ContentSchema, String> {
    serde_json::from_str(json).map_err(|e| format!("schema parse error: {}", e))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugin_adds_fields_but_never_replaces_one() {
        let mut title = builtin_schema().frontmatter.fields["title"].clone();
        title.description = Some("plugin title".into());
        let fields = HashMap::from([("stars_given".to_string(), title.clone()), ("title".to_string(), title)]);
        let plugins = [PluginSchema { name: "stars", fields: Some(&fields) }];
        let (schema, ignored) = compose_schema(&["conductor".into()], &Default::default(), &[], &plugins, &["board".into()]);
        let fm = &schema.frontmatter.fields;
        assert_eq!(fm["stars_given"].source.as_deref(), Some("stars"));
        assert_ne!(fm["title"].description.as_deref(), Some("plugin title"));
        assert_eq!(ignored.len(), 1, "{ignored:?}");
        assert_eq!(fm["conductor"].field_type, fm["author"].field_type);
        assert!(fm["children_style"].enum_values.as_ref().unwrap().contains(&"board".to_string()));
    }

    #[test]
    fn a_declared_field_joins_the_schema_but_never_replaces_a_name_it_has() {
        use crate::fields::{FieldDecl, FieldKind};
        let title_widget = builtin_schema().frontmatter.fields["title"].widget.clone();
        let decls = [
            FieldDecl { name: "venue".into(), kind: FieldKind::Page, ..Default::default() },
            FieldDecl { name: "isbn".into(), label: vec![("en".into(), "ISBN".into()), ("zh-hant".into(), "書號".into())], ..Default::default() },
            FieldDecl { name: "title".into(), kind: FieldKind::Number, ..Default::default() },
            FieldDecl { name: "credits".into(), kind: FieldKind::Group, ..Default::default() },
        ];
        let decls: Vec<_> = decls.iter().filter_map(|d| Some((d.name.clone(), d.definition()?))).collect();
        let (schema, _) = compose_schema(&[], &Default::default(), &decls, &[], &[]);
        let fm = &schema.frontmatter.fields;
        assert_eq!(fm["venue"].widget, Some(Widget::WikilinkPicker));
        assert_eq!(fm["venue"].label.as_deref(), Some("Venue"));
        assert_eq!(fm["isbn"].label.as_deref(), Some("ISBN"));
        assert_eq!(serde_json::to_value(&fm["isbn"].labels).unwrap(), serde_json::json!({ "en": "ISBN", "zh-hant": "書號" }));
        assert_eq!(fm["venue"].labels, None, "a field with no label of its own is called by its key");
        assert_eq!(fm["title"].widget, title_widget);
        assert!(!fm.contains_key("credits"), "a group holds no value");
    }

    #[test]
    fn a_field_limited_to_folders_applies_only_there() {
        use crate::fields::FieldDecl;
        let applies = |scope: &[&str]| {
            let decl = FieldDecl { name: "kind".into(), scope: scope.iter().map(|s| s.to_string()).collect(), ..Default::default() };
            serde_json::to_value(decl.definition().unwrap()).unwrap()["applies_when"].take()
        };
        assert_eq!(applies(&["/Articles/", "Notes/Long"]), serde_json::json!([{ "in": "Articles" }, { "in": "Notes/Long" }]));
        assert!(applies(&[]).is_null());
        assert!(applies(&["Articles", "/"]).is_null(), "the root holds every page");
    }

    #[test]
    fn a_choice_carries_its_labels_beside_the_values_a_page_writes() {
        use crate::fields::{Choice, FieldDecl, FieldKind};
        let choice = |value: &str, labels: &[(&str, &str)]| Choice {
            value: value.into(),
            labels: labels.iter().map(|(tag, label)| (tag.to_string(), label.to_string())).collect(),
        };
        let decl = FieldDecl {
            name: "kind".into(),
            kind: FieldKind::Choice,
            choices: vec![choice("report", &[("en", "Field report"), ("de", "Reportage")]), choice("note", &[("en", "note")])],
            ..Default::default()
        };
        let json = serde_json::to_value(decl.definition().unwrap()).unwrap();
        assert_eq!(json["enum_values"], serde_json::json!(["report", "note"]));
        assert_eq!(json["enum_labels"], serde_json::json!({ "note": { "en": "note" }, "report": { "de": "Reportage", "en": "Field report" } }));
    }

    #[test]
    fn test_builtin_schema_parses() {
        let schema = builtin_schema();
        assert_eq!(schema.generator, "moss");
        assert_eq!(schema.version, "1.0");
    }

    #[test]
    fn test_builtin_title_is_optional() {
        let schema = builtin_schema();
        let title = schema.frontmatter.fields.get("title").expect("title field");
        assert!(!title.required, "a page without one takes its title from the file name");
        assert_eq!(title.field_type, FieldType::String);
        assert_eq!(title.widget, Some(Widget::TextInput));
    }

    #[test]
    fn test_builtin_schema_field_count() {
        let schema = builtin_schema();
        // 34 non-skip fields: 32 prior baseline + `author`, `publisher`,
        // `external_url` (added by moss-import / linkblog work, 2026-05).
        // (`email_subject`/`email_preview` were removed with the send-modal
        // redesign — the composer's editable fields superseded them.)
        // (`unlisted` removed 2026-06 — redundant with `draft`.)
        // (`listed` added 2026-06 — off-feed-but-indexable axis, orthogonal to `draft`.)
        // (`layout` un-hidden 2026-07-31 — it was mismarked skip_schema, which
        // hid it from the editor chip bar despite being a real per-page control.)
        // (`byline`/`colophon` added 2026-08 — authored credit rows rendered at
        // the head and the foot of an article.)
        // (`author_page`/`tag_page` added 2026-09 — term-page claims; see
        // moss_core::terms.)
        // (`children_more` added 2026-09 — names the More link's target when
        // `children_limit` truncates a listing, even on a self-listing.)
        // (`children_covers` added 2026-09 — "only" keeps pages with a cover.)
        // (`editor`/`jury`/`editor_page`/`jury_page` added 2026-09 — the
        // term-kinds generalization of `author`/`author_page` beyond the two
        // built-in namespaces; see moss_core::terms and build::terms.)
        // (`location`/`place_page` added 2026-09 — the geography term kind;
        // see moss_core::terms and build::terms::places.)
        // (`origin` added 2026-09 — provenance for an imported page's source
        // URL, replacing `moss import`'s prior POSSE-flavored `syndicated:`.)
        // (`map` added 2026-09 — opt out of the term map a claimed term page
        // or a real folder index at a place namespace root hosts.)
        // (`start`/`end`/`timezone`/`status`/`tickets`/`online` added 2026-10 — the
        // event fields; see moss_core::event.)
        // (`nav_label` added 2026-10 — a shorter nav-bar name than `title`.)
        // (`nav_cta` — the nav bar draws the page's link as a button.)
        // (`inferred` is internal: skip_schema, so absent from `fields`.)
        // (`color` added 2026-10 — a folder home's section accent.)
        // (`partial` added 2026-10 — a transclusion source that is never built.)
        // (`search_engines` — a page's own noindex.)
        // (`chrome` — a page without the site's frame.)
        // (`members` — who may read a page's body.)
        // (`access` — the same, naming a list too.)
        // (`in_reply_to` — the page this one answers.)
        // (`block_width`, `sections` — the frame around a page's blocks.)
        assert_eq!(schema.frontmatter.fields.len(), 80);
    }

    #[test]
    fn test_all_non_skip_fields_have_group() {
        let schema = builtin_schema();
        for (name, field) in &schema.frontmatter.fields {
            assert!(
                field.group.is_some(),
                "field '{}' is exposed in schema but has no group",
                name
            );
        }
    }

    #[test]
    fn test_builtin_schema_date_field() {
        let schema = builtin_schema();
        let date = schema.frontmatter.fields.get("date").expect("date field");
        assert_eq!(date.field_type, FieldType::String);
        assert_eq!(date.widget, Some(Widget::DatePicker));
        assert_eq!(date.format.as_deref(), Some("date"));
    }

    #[test]
    fn a_declared_url_field_tells_the_editor_it_takes_an_address() {
        use crate::fields::{FieldDecl, FieldKind};
        let format = |kind| FieldDecl { kind, ..Default::default() }.definition().unwrap().format;
        assert_eq!(format(FieldKind::Url).as_deref(), Some("url"));
        assert_eq!(format(FieldKind::Text), None);
    }

    #[test]
    fn test_builtin_schema_children_union() {
        // `children` is a OneOf union: bool toggle OR a wikilink/path picker.
        let schema = builtin_schema();
        let children = schema.frontmatter.fields.get("children").expect("children field");
        assert_eq!(children.field_type, FieldType::OneOf, "children should be a union");
        assert_eq!(children.widget, Some(Widget::Union), "children should use the union widget");
        let members = children.one_of.as_ref().expect("children should have one_of members");
        assert_eq!(members.len(), 2, "children union has two members");
        assert_eq!(members[0].field_type, FieldType::Boolean);
        assert_eq!(members[0].widget, Some(Widget::Checkbox));
        assert_eq!(members[1].field_type, FieldType::String);
        assert_eq!(members[1].widget, Some(Widget::WikilinkPicker));
    }

    #[test]
    fn test_builtin_schema_series_union() {
        // `series` is a OneOf union: bool flag OR an ordered wikilink list.
        let schema = builtin_schema();
        let series = schema.frontmatter.fields.get("series").expect("series field");
        assert_eq!(series.field_type, FieldType::OneOf, "series should be a union");
        assert_eq!(series.widget, Some(Widget::Union));
        let members = series.one_of.as_ref().expect("series one_of members");
        assert_eq!(members.len(), 2);
        assert_eq!(members[0].field_type, FieldType::Boolean);
        assert_eq!(members[1].field_type, FieldType::Array);
        assert_eq!(members[1].widget, Some(Widget::WikilinkListPicker));
        // The array member carries an items definition (string).
        let items = members[1].items.as_ref().expect("series list items");
        assert_eq!(items.field_type, FieldType::String);
    }

    /// Type-aware sync guard (the forcing function against schema↔compiler drift):
    /// every declared member form of each `OneOf` field must round-trip through
    /// the shared normalizer to its canonical form. If a member is declared that
    /// the normalizer doesn't honor (or vice versa), this fails.
    #[test]
    fn union_members_round_trip() {
        use crate::frontmatter_union::{normalize_children, normalize_series};
        use serde_yaml::Value;

        // children: Boolean member ⇒ bool passes through; String member ⇒ source.
        assert!(normalize_children(&Value::Bool(true)).children);
        let n = normalize_children(&Value::String("[[News]]".into()));
        assert!(n.children && n.source.as_deref() == Some("[[News]]"));

        // series: Boolean member ⇒ flag; Array member ⇒ order list.
        assert!(normalize_series(&Value::Bool(true)).series);
        let s = normalize_series(&Value::Sequence(vec![Value::String("[[A]]".into())]));
        assert!(s.series && s.order.as_deref() == Some(&["[[A]]".to_string()][..]));

        // Both union fields must actually be OneOf with exactly their declared members.
        let schema = builtin_schema();
        for name in ["children", "series"] {
            let f = schema.frontmatter.fields.get(name).unwrap();
            assert_eq!(f.field_type, FieldType::OneOf, "{name} must be OneOf");
            let m = f.one_of.as_ref().unwrap_or_else(|| panic!("{name} needs one_of"));
            assert_eq!(m.len(), 2, "{name} has 2 members");
            assert_eq!(m[0].field_type, FieldType::Boolean, "{name} member 0 is the bool branch");
        }
    }

    #[test]
    fn test_builtin_schema_sidebar_field() {
        // sidebar: wikilink string for folder whose children appear in sidebar
        let schema = builtin_schema();
        let sidebar = schema.frontmatter.fields.get("sidebar").expect("sidebar field");
        assert_eq!(sidebar.field_type, FieldType::String, "sidebar should be string");
        assert_eq!(sidebar.widget, Some(Widget::TextInput), "sidebar should use text-input widget");
    }

    #[test]
    fn test_builtin_schema_also_in_array() {
        let schema = builtin_schema();
        let ai = schema.frontmatter.fields.get("also_in").expect("also_in field");
        assert_eq!(ai.field_type, FieldType::Array);
        assert_eq!(ai.widget, Some(Widget::TagInput));
        let items = ai.items.as_ref().expect("items");
        assert_eq!(items.field_type, FieldType::String);
    }

    #[test]
    fn test_builtin_schema_boolean_fields() {
        let schema = builtin_schema();
        for name in &["draft", "listed"] {
            let field = schema.frontmatter.fields.get(*name)
                .unwrap_or_else(|| panic!("{} field missing", name));
            assert_eq!(field.field_type, FieldType::Boolean, "{} should be boolean", name);
            assert_eq!(field.widget, Some(Widget::Checkbox), "{} should be checkbox", name);
        }
        // `label` is a third value, so breadcrumb is a union of bool and string.
        let breadcrumb = schema.frontmatter.fields.get("breadcrumb").expect("breadcrumb field missing");
        assert_eq!(breadcrumb.field_type, FieldType::OneOf);
    }

    #[test]
    fn test_builtin_schema_integer_fields() {
        let schema = builtin_schema();
        let field = schema.frontmatter.fields.get("order").expect("order field missing");
        assert_eq!(field.field_type, FieldType::Integer);
        assert_eq!(field.widget, Some(Widget::NumberInput));
    }

    #[test]
    fn test_builtin_schema_shortcodes() {
        let schema = builtin_schema();
        let sc = schema.shortcodes.as_ref().expect("shortcodes");
        assert_eq!(sc.delimiters, (":::".to_string(), ":::".to_string()));
    }

    #[test]
    fn test_parse_schema_invalid_json() {
        let result = parse_schema("not json");
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("schema parse error"));
    }

    #[test]
    fn test_parse_schema_missing_fields() {
        let json = r#"{"generator":"test","version":"1.0"}"#;
        let result = parse_schema(json);
        assert!(result.is_err());
    }

    #[test]
    fn test_roundtrip_serialization() {
        let schema = builtin_schema();
        let json = serde_json::to_string(&schema).expect("serialize");
        let parsed = parse_schema(&json).expect("re-parse");
        assert_eq!(schema.generator, parsed.generator);
        assert_eq!(schema.frontmatter.fields.len(), parsed.frontmatter.fields.len());
    }

    #[test]
    fn test_field_type_serde() {
        // Verify the lowercase rename works
        let json = r#""string""#;
        let ft: FieldType = serde_json::from_str(json).expect("parse field type");
        assert_eq!(ft, FieldType::String);

        let json = r#""boolean""#;
        let ft: FieldType = serde_json::from_str(json).expect("parse boolean");
        assert_eq!(ft, FieldType::Boolean);
    }

    #[test]
    fn test_widget_serde() {
        // Verify the kebab-case rename works
        let json = r#""text-input""#;
        let w: Widget = serde_json::from_str(json).expect("parse widget");
        assert_eq!(w, Widget::TextInput);

        let json = r#""date-picker""#;
        let w: Widget = serde_json::from_str(json).expect("parse date-picker");
        assert_eq!(w, Widget::DatePicker);
    }

    #[test]
    fn test_builtin_fields_have_no_source() {
        let schema = builtin_schema();
        for (name, field) in &schema.frontmatter.fields {
            assert!(field.source.is_none(), "builtin field '{}' should have no source", name);
        }
    }

    #[test]
    fn test_field_definition_with_source_roundtrips() {
        let json = r#"{"type":"string","widget":"text-input","source":"review"}"#;
        let fd: FieldDefinition = serde_json::from_str(json).expect("parse");
        assert_eq!(fd.source, Some("review".to_string()));
        let serialized = serde_json::to_string(&fd).expect("serialize");
        assert!(serialized.contains(r#""source":"review""#));
    }

    #[test]
    fn test_field_definition_without_source_omits_it() {
        let json = r#"{"type":"string","widget":"text-input"}"#;
        let fd: FieldDefinition = serde_json::from_str(json).expect("parse");
        assert!(fd.source.is_none());
        let serialized = serde_json::to_string(&fd).expect("serialize");
        assert!(!serialized.contains("source"));
    }

    fn applies_when_json(key: &str) -> serde_json::Value {
        let schema = builtin_schema();
        let fd = schema.frontmatter.fields.get(key).expect(key);
        serde_json::to_value(fd).unwrap()["applies_when"].clone()
    }

    #[test]
    fn applies_when_names_the_position_or_the_field_a_field_needs() {
        assert_eq!(applies_when_json("sort"), serde_json::json!([{ "position": "folder" }, { "position": "home" }]));
        assert_eq!(applies_when_json("logo"), serde_json::json!([{ "position": "home" }]));
        assert_eq!(applies_when_json("end"), serde_json::json!([{ "set": "start" }]));
        assert_eq!(applies_when_json("rating"), serde_json::json!([{ "set": "review_of" }]));
        assert_eq!(
            applies_when_json("children_style"),
            serde_json::json!([{ "position": "folder" }, { "position": "home" }, { "set": "children" }]),
        );
    }

    #[test]
    fn a_field_that_applies_everywhere_carries_no_applies_when() {
        assert_eq!(applies_when_json("title"), serde_json::Value::Null);
        assert_eq!(applies_when_json("children"), serde_json::Value::Null);
    }

    #[test]
    fn a_plugin_schema_without_applies_when_still_parses() {
        let schema = parse_schema(r#"{"generator":"p","version":"1","frontmatter":{"fields":{"x":{"type":"string"}}},"shortcodes":null}"#).unwrap();
        assert!(schema.frontmatter.fields["x"].applies_when.is_none());
        let back: FieldDefinition = serde_json::from_value(serde_json::json!({
            "type": "string", "applies_when": [{ "set": "start" }]
        })).unwrap();
        assert_eq!(back.applies_when, Some(vec![AppliesWhen::Set("start".into())]));
    }

    #[test]
    fn listed_and_children_depth_name_no_default_the_build_does_not_use() {
        let schema = builtin_schema();
        assert!(schema.frontmatter.fields["listed"].default.is_none());
        assert!(schema.frontmatter.fields["children_depth"].default.is_none());
    }

    /// The cases the editor's `appliesHere` is held to as well.
    #[test]
    fn applies_when_holds_as_the_shared_cases_say() {
        #[derive(Deserialize)]
        struct Case { when: Option<Vec<AppliesWhen>>, position: PagePosition, #[serde(default)] folders: Vec<String>, values: std::collections::BTreeMap<String, serde_json::Value>, holds: bool }
        let cases: Vec<Case> = serde_json::from_str(include_str!("../tests/fixtures/applies-when.vectors.json")).unwrap();
        for (i, case) in cases.iter().enumerate() {
            let folders: Vec<&str> = case.folders.iter().map(String::as_str).collect();
            assert_eq!(AppliesWhen::any_holds(case.when.as_deref(), case.position, &folders, &case.values), case.holds, "case {i}");
        }
    }

    #[test]
    fn every_set_condition_names_a_schema_field() {
        let schema = builtin_schema();
        for (key, fd) in &schema.frontmatter.fields {
            for cond in fd.applies_when.iter().flatten() {
                if let AppliesWhen::Set(other) = cond {
                    assert!(schema.frontmatter.fields.contains_key(other), "{key} depends on unknown field {other}");
                }
            }
        }
    }
}
