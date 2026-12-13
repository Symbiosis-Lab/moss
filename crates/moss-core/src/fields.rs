//! Declared frontmatter fields: the type a site gives a field name, and the
//! typed value a page's raw frontmatter value parses to.
//!
//! Pure: no I/O. The declarations are read from `.moss/config.toml` one layer
//! up; this module only says what a value must look like and what it becomes.

use crate::date::{parse_edtf, Edtf, EdtfDate};
use crate::media::{split_pipe, wikilink_inner};
use serde::{Deserialize, Serialize};

pub mod card;
pub mod cascade;
pub mod config;
pub mod text;
use serde_json::Value;

/// The type a declared field holds. Names match the `type` key in config.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FieldKind {
    #[default]
    Text,
    Number,
    Date,
    Url,
    Choice,
    Period,
    Count,
    Page,
    Pages,
    /// Holds no value: names other fields, which its placement draws as one.
    Group,
}

/// The built-in fields a group may name in `of` without declaring them: the page's title and its date.
pub const GROUP_BUILTIN_PARTS: &[&str] = &["title", "date"];

const KIND_NAMES: &[(&str, FieldKind)] = &[
    ("text", FieldKind::Text),
    ("number", FieldKind::Number),
    ("date", FieldKind::Date),
    ("url", FieldKind::Url),
    ("choice", FieldKind::Choice),
    ("period", FieldKind::Period),
    ("count", FieldKind::Count),
    ("page", FieldKind::Page),
    ("pages", FieldKind::Pages),
    ("group", FieldKind::Group),
];

impl FieldKind {
    /// Every accepted `type` name, in the order a diagnostic lists them.
    pub fn names() -> Vec<&'static str> {
        KIND_NAMES.iter().map(|(name, _)| *name).collect()
    }

    pub fn from_name(name: &str) -> Option<FieldKind> {
        KIND_NAMES.iter().find(|(n, _)| *n == name).map(|(_, kind)| *kind)
    }

    /// The `type` name this kind is declared with.
    pub fn name(self) -> &'static str {
        KIND_NAMES.iter().find(|(_, kind)| *kind == self).map_or("", |(name, _)| *name)
    }
}

/// Where a card draws a declared field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardSlot {
    /// In the meta, after the date and the term credits (`card = true`).
    Meta,
    /// First in the card's title, as an overline a theme can run in (`card = "kicker"`).
    Kicker,
}

/// One `[fields.<name>]` declaration.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FieldDecl {
    pub name: String,
    pub kind: FieldKind,
    /// For Choice: allowed values in declaration order, each with its label.
    pub choices: Vec<Choice>,
    /// Where the field is placed on the page, if anywhere.
    pub place: Option<Place>,
    /// `(language tag, label)` pairs for the row a facts-placed field draws; empty = the capitalised name.
    pub label: Vec<(String, String)>,
    /// `(language tag, text)` pairs: the link text a url field draws for every value; empty = the address itself.
    pub text: Vec<(String, String)>,
    /// Folder prefixes (site-relative, no leading slash) this field applies to; empty = whole site.
    pub scope: Vec<String>,
    /// For a group: the fields it draws, in order.
    pub of: Vec<String>,
    /// Where every listing card draws this field's value for a page that has one; see [`Self::card_action`].
    pub card: Option<CardSlot>,
    /// For a url card action: the declared `date` field whose day, once past, hides the action.
    pub until: Option<String>,
    /// For a page field placed at `end`: how many of each linked page's pictures its card draws; 0 or 1 = the cover alone.
    pub pictures: usize,
}

impl FieldDecl {
    /// The row label for a page in `lang`: its own, else the `en` one, else [`name_label`].
    pub fn label_for(&self, lang: &str) -> String {
        label_in(&self.label, lang).map_or_else(|| name_label(&self.name), str::to_string)
    }

    /// The link text a url field draws in `lang`, when the declaration names one.
    pub fn text_for(&self, lang: &str) -> Option<&str> {
        label_in(&self.text, lang)
    }

    /// The address a card draws as its own action link: a `card = true` url field with `text`, holding a web address.
    /// Any other card field is drawn as plain text.
    pub fn card_action<'v>(&self, value: &'v TypedValue) -> Option<&'v str> {
        match value {
            TypedValue::Url(u) if self.card == Some(CardSlot::Meta) && !self.text.is_empty() && crate::event::when::is_web_url(u.trim()) => Some(u),
            _ => None,
        }
    }
}

/// Field name → its declared `label` as `(language tag, label)` pairs.
pub type FieldLabels = std::collections::BTreeMap<String, Vec<(String, String)>>;

/// Name list → the values its `[fields.<name>] of` publishes, in the order the file writes them.
pub type FieldValues = std::collections::BTreeMap<String, Vec<Choice>>;

/// The declared fields a reader sees: placed on the page, drawn on cards, or drawn by a placed group.
pub fn shown(decls: &[FieldDecl]) -> std::collections::BTreeSet<&str> {
    let placed = decls.iter().filter(|decl| decl.place.is_some() || decl.card.is_some());
    placed.flat_map(|decl| std::iter::once(decl.name.as_str()).chain(decl.of.iter().map(String::as_str))).collect()
}

/// A declared name drawn as a label when it has none: `_` read as a space, first letter capitalised (`angabe_ort` → "Angabe ort").
pub fn name_label(name: &str) -> String {
    let spaced = name.replace('_', " ");
    let mut chars = spaced.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// The field name a person's typed words declare: lower case, each run of anything but letters and digits one `_`
/// (`Catalogue Number` → `catalogue_number`); empty when nothing is left. [`name_label`] reads it back.
pub fn field_key(typed: &str) -> String {
    let lower = typed.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    words.join("_")
}

/// The label for `lang` (matched ignoring case), else the `en` one.
pub fn label_in<'a>(labels: &'a [(String, String)], lang: &str) -> Option<&'a str> {
    let find = |tag: &str| labels.iter().find(|(t, _)| t.eq_ignore_ascii_case(tag)).map(|(_, l)| l.as_str());
    find(lang).or_else(|| find("en"))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub value: String,
    /// `(language tag, label)` pairs. A plain string in config is stored as the
    /// `en` label, which every language falls back to.
    pub labels: Vec<(String, String)>,
}

impl Choice {
    /// The label for a page in `lang` (a BCP-47 tag, matched ignoring case):
    /// its own, else the `en` one, else the value itself.
    pub fn label_for(&self, lang: &str) -> &str {
        label_in(&self.labels, lang).unwrap_or(&self.value)
    }
}

/// The decimal mark a language writes. The other mark separates digit groups.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecimalMark {
    Point,
    Comma,
}

/// The page a value is read on: its language tag, and the decimal mark it writes numbers with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageFormat<'a> {
    pub lang: &'a str,
    pub decimal: DecimalMark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Place {
    Eyebrow,
    Subtitle,
    Facts,
    KeyFigure,
    /// Page links only: the linked pages as cards after the page's body.
    End,
}

const PLACE_NAMES: &[(&str, Place)] = &[
    ("eyebrow", Place::Eyebrow),
    ("subtitle", Place::Subtitle),
    ("facts", Place::Facts),
    ("key-figure", Place::KeyFigure),
    ("end", Place::End),
];

/// The `place` names a declaration may use. `none` is also accepted in config
/// and means no place; it is not in this table because it has no `Place`.
pub fn place_names() -> Vec<&'static str> {
    PLACE_NAMES.iter().map(|(name, _)| *name).collect()
}

pub fn parse_place(s: &str) -> Option<Place> {
    PLACE_NAMES.iter().find(|(n, _)| *n == s).map(|(_, place)| *place)
}

impl Place {
    /// The name this place is declared with.
    pub fn name(self) -> &'static str {
        PLACE_NAMES.iter().find(|(_, place)| *place == self).map_or("", |(name, _)| *name)
    }
}

/// A declaration with a `place`, and what it draws on one page.
#[derive(Debug, Clone, PartialEq)]
pub enum Placed {
    Value(FieldDecl, TypedValue),
    /// A group, with the parts that have a value on this page, in `of` order.
    Group(FieldDecl, Vec<(FieldDecl, TypedValue)>),
}

impl Placed {
    pub fn decl(&self) -> &FieldDecl {
        match self {
            Placed::Value(d, _) | Placed::Group(d, _) => d,
        }
    }
}

/// A parsed field value, shaped the way plugins receive it. Serialized
/// untagged, so the JSON is each variant's own fields.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum TypedValue {
    Text(String),
    Number(serde_json::Number),
    Date(EdtfDate),
    Url(String),
    Choice { value: String, label: String },
    /// `open` is true only for an interval written with no end (`1923/..`).
    /// A one-point period is a date, so `end` is `None` and `open` is false.
    Period { start: EdtfDate, end: Option<EdtfDate>, open: bool, text: String },
    Count {
        #[serde(skip_serializing_if = "Option::is_none")]
        number: Option<serde_json::Number>,
        #[serde(skip_serializing_if = "Option::is_none")]
        noun: Option<String>,
        text: String,
    },
    Page(PageLink),
    Pages(Vec<PageLink>),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PageLink {
    /// Serialized as `target` (a page of the site) or `url` (an outside address).
    #[serde(flatten)]
    pub target: LinkTarget,
    /// The text after `|` in `[[target|alias]]`, when the author wrote one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
}

/// What a page field names: a page of this site by its wiki-link name, or a
/// page elsewhere by its http(s) address, which never reaches the content graph.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub enum LinkTarget {
    #[serde(rename = "target")]
    Page(String),
    #[serde(rename = "url")]
    Outside(String),
}

impl LinkTarget {
    /// The name or the address, as written.
    pub fn as_str(&self) -> &str {
        match self {
            LinkTarget::Page(s) | LinkTarget::Outside(s) => s,
        }
    }

    /// The site page's name, `None` for an outside address.
    pub fn page(&self) -> Option<&str> {
        match self {
            LinkTarget::Page(name) => Some(name),
            LinkTarget::Outside(_) => None,
        }
    }
}

/// A scalar as the text an author wrote: YAML reads `2` and `true` as a
/// number and a boolean, but a text or choice field compares them as written.
fn scalar_text(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// Checks one raw frontmatter value against its declaration and returns the
/// typed value plugins receive. `Err` carries a reason a person can act on;
/// the caller adds the file and field name.
pub fn parse_value(decl: &FieldDecl, value: &Value, page: PageFormat) -> Result<TypedValue, String> {
    if value.is_null() {
        return Err("has no value; give it one or remove the line".to_string());
    }
    match decl.kind {
        FieldKind::Group => Err("a group holds no value; write the fields it draws instead".to_string()),
        FieldKind::Text => scalar_text(value).map(TypedValue::Text).ok_or_else(|| "expected text".to_string()),
        FieldKind::Number => match value {
            Value::Number(n) => Ok(TypedValue::Number(n.clone())),
            Value::String(s) => s
                .trim()
                .parse::<f64>()
                .ok()
                .and_then(serde_json::Number::from_f64)
                .map(TypedValue::Number)
                .ok_or_else(|| format!("\"{s}\" is not a number")),
            _ => Err("expected a number".to_string()),
        },
        FieldKind::Date => {
            let s = date_text(value).ok_or_else(|| "expected a date like 1930-10-12, 1930-10 or 1930".to_string())?;
            match parse_edtf(&s) {
                Some(Edtf::Date(date)) => Ok(TypedValue::Date(date)),
                Some(Edtf::Interval { .. }) => {
                    Err(format!("\"{s}\" is an interval; a date field takes one date, such as 1930-10"))
                }
                None => Err(format!("\"{s}\" is not a date; write YYYY, YYYY-MM or YYYY-MM-DD")),
            }
        }
        FieldKind::Url => match value {
            Value::String(s) if is_outside_address(s) || s.starts_with('/') => {
                Ok(TypedValue::Url(s.clone()))
            }
            _ => Err("expected an address starting with http://, https:// or /".to_string()),
        },
        FieldKind::Choice => {
            let Some(raw) = scalar_text(value) else {
                return Err(format!("{value} is not one of: {}", allowed(decl)));
            };
            match decl.choices.iter().find(|c| c.value == raw) {
                Some(choice) => {
                    Ok(TypedValue::Choice { value: choice.value.clone(), label: choice.label_for(page.lang).to_string() })
                }
                None => Err(format!("\"{raw}\" is not one of: {}", allowed(decl))),
            }
        }
        FieldKind::Period => {
            let s = date_text(value).ok_or_else(|| "expected a period like 1927/1933".to_string())?;
            match parse_edtf(&s) {
                Some(Edtf::Date(start)) => Ok(TypedValue::Period { start, end: None, open: false, text: s }),
                Some(Edtf::Interval { start, end }) => {
                    Ok(TypedValue::Period { open: end.is_none(), start, end, text: s })
                }
                None => Err(format!(
                    "\"{s}\" is not a period; write 1927/1933, 1927–1933, 1927/.. for an open end, or one date"
                )),
            }
        }
        FieldKind::Count => match value {
            Value::Number(n) => Ok(TypedValue::Count { number: Some(n.clone()), noun: None, text: n.to_string() }),
            Value::String(s) => Ok(parse_count(s, page.decimal).unwrap_or_else(|| TypedValue::Count {
                number: None,
                noun: None,
                text: s.clone(),
            })),
            _ => Err("expected text like \"1,250 flats\" or a number".to_string()),
        },
        FieldKind::Page => match value {
            Value::String(s) => page_target(s)
                .map(|link| TypedValue::Page(link))
                .ok_or_else(|| "write it as \"[[name]]\" so moss rename keeps it pointing at the page, or as an http(s) address for a page elsewhere".to_string()),
            Value::Array(_) => Err("write the link in quotes, as \"[[name]]\"".to_string()),
            _ => Err("expected a page link written as \"[[name]]\"".to_string()),
        },
        FieldKind::Pages => {
            let items: Vec<&Value> = match value {
                Value::Array(items) => items.iter().collect(),
                single => vec![single],
            };
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                let Some(link) = item.as_str().and_then(page_target) else {
                    return Err(format!(
                        "{} is not a page link; write each one in quotes, as \"[[name]]\"",
                        item_text(item)
                    ));
                };
                out.push(link);
            }
            Ok(TypedValue::Pages(out))
        }
    }
}

/// The page this one answers: a page of the site (a continuation) or an
/// outside address (a reply to someone). Drawn by the thread, never placed.
pub const IN_REPLY_TO: &str = "in_reply_to";

/// The page fields moss declares on every site, read through the same
/// resolver as a site's own `type = "page"` declarations.
pub fn moss_decls() -> Vec<FieldDecl> {
    vec![FieldDecl { name: IN_REPLY_TO.to_string(), kind: FieldKind::Page, ..Default::default() }]
}

/// One declared field as a page states it, by its own frontmatter or by a folder's
/// cascade. `None` when the field does not apply: the page is outside its `in`
/// scope, the value is absent or blank, or it is a built-in whose bad value the
/// schema check reports. Otherwise the typed value, or the reason it does not fit.
pub fn declare_one(
    decl: &FieldDecl,
    file_path: &str,
    raw: Option<&serde_yaml::Value>,
    page: PageFormat,
) -> Option<Result<TypedValue, String>> {
    if !in_folders(&decl.scope, file_path) {
        return None;
    }
    let raw = raw.filter(|v| !crate::frontmatter::is_blank(v))?;
    let json = serde_json::to_value(raw).ok()?;
    match parse_value(decl, &json, page) {
        Ok(value) => Some(Ok(value)),
        // No schema check reads the value of a page field moss declares itself.
        Err(_) if crate::schema_fields::builtin_field(&decl.name).is_some() && !moss_decls().contains(decl) => None,
        Err(reason) => Some(Err(reason)),
    }
}

/// Whether a page, by its site-relative source path, sits in one of the
/// folders of an `in` list. An empty list holds every page, and a page in a
/// language tree (`de/Housing/x.md`) is also inside `Housing`.
pub fn in_folders(scope: &[String], source_path: &str) -> bool {
    let Some(folders) = scope_folders(scope) else { return true };
    let within = folders_of(source_path);
    folders.iter().any(|folder| within.contains(folder))
}

/// The folders an `in` list names, as [`folders_of`] spells them; `None` for the whole site.
pub fn scope_folders(scope: &[String]) -> Option<Vec<&str>> {
    let folders: Vec<_> = scope.iter().map(|entry| strip_leading(entry).trim_end_matches('/')).collect();
    (!folders.is_empty() && !folders.contains(&"")).then_some(folders)
}

/// Every entry of an `in` list that holds the page: each folder above it, then
/// its own path, and for a page in a language tree the same without the tree.
pub fn folders_of(source_path: &str) -> Vec<&str> {
    let path = strip_leading(source_path);
    let within_tree = crate::home::lang_tree_prefix(path).and_then(|_| path.split_once('/')).map(|(_, rest)| rest);
    [Some(path), within_tree]
        .into_iter()
        .flatten()
        .flat_map(|p| p.match_indices('/').map(|(at, _)| at).chain([p.len()]).filter_map(move |end| p.get(..end)))
        .collect()
}

fn strip_leading(s: &str) -> &str {
    let mut s = s;
    loop {
        if let Some(rest) = s.strip_prefix("./") {
            s = rest;
        } else if let Some(rest) = s.strip_prefix('/') {
            s = rest;
        } else {
            return s;
        }
    }
}

fn allowed(decl: &FieldDecl) -> String {
    if decl.choices.is_empty() {
        return "(no values are declared)".to_string();
    }
    decl.choices.iter().map(|c| c.value.as_str()).collect::<Vec<_>>().join(", ")
}

fn item_text(value: &Value) -> String {
    match value {
        Value::String(s) => format!("\"{s}\""),
        other => other.to_string(),
    }
}

/// A date as the author wrote it: a string, or a bare YAML year (`1930`).
fn date_text(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) if n.is_i64() || n.is_u64() => Some(n.to_string()),
        _ => None,
    }
}

/// `1,250 flats` → `{number: 1250, noun: "flats", text}`. A leading number with
/// no noun, or prose such as `about 65 million`, is `None`: the caller keeps the text.
/// With `Comma`, `.` and spaces group digits and `,` is the decimal; with `Point`, it is the reverse.
fn parse_count(s: &str, decimal: DecimalMark) -> Option<TypedValue> {
    let is_grouping = |c: char| c.is_ascii_digit() || matches!(c, ',' | '.' | '\u{202F}' | '\u{00A0}' | ' ');
    if !s.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let run_end = s.char_indices().find(|(_, c)| !is_grouping(*c)).map_or(s.len(), |(i, _)| i);
    let (run, _) = s.split_at(run_end);
    // The number ends at its last digit; anything after that is separator or noun.
    let number_end = run.char_indices().rfind(|(_, c)| c.is_ascii_digit()).map(|(i, c)| i + c.len_utf8())?;
    let (number_text, tail) = s.split_at(number_end);
    let noun = tail.trim_start();
    if tail.len() == noun.len() || !noun.starts_with(char::is_alphabetic) {
        return None;
    }
    let clean: String = match decimal {
        DecimalMark::Point => number_text.chars().filter(|c| !matches!(c, ',' | '\u{202F}' | '\u{00A0}' | ' ')).collect(),
        DecimalMark::Comma => number_text
            .chars()
            .filter(|c| !matches!(c, '.' | '\u{202F}' | '\u{00A0}' | ' '))
            .map(|c| if c == ',' { '.' } else { c })
            .collect(),
    };
    let number = match clean.parse::<i64>() {
        Ok(i) => serde_json::Number::from(i),
        Err(_) => serde_json::Number::from_f64(clean.parse::<f64>().ok()?)?,
    };
    Some(TypedValue::Count { number: Some(number), noun: Some(noun.to_string()), text: s.to_string() })
}

/// A `[[target]]` or `[[target|alias]]` link, or an http(s) address. No other
/// scheme: a page field's value becomes an `href`.
fn page_target(s: &str) -> Option<PageLink> {
    let s = s.trim();
    if is_outside_address(s) {
        return Some(PageLink { target: LinkTarget::Outside(s.to_string()), alias: None });
    }
    let (target, alias) = split_pipe(wikilink_inner(s)?);
    let (target, alias) = (target.trim(), alias.trim());
    (!target.is_empty())
        .then(|| PageLink { target: LinkTarget::Page(target.to_string()), alias: (!alias.is_empty()).then(|| alias.to_string()) })
}

/// An http(s) address with something after the scheme and no whitespace.
fn is_outside_address(s: &str) -> bool {
    let rest = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://"));
    rest.is_some_and(|rest| !rest.is_empty() && !s.contains(char::is_whitespace))
}

#[cfg(test)]
#[path = "fields_tests.rs"]
mod tests;
