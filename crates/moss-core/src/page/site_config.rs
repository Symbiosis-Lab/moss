//! The config.toml keys shared by page bundles and builds. Unknown keys belong
//! to the host; malformed values must not erase their valid neighbours.
use std::collections::BTreeMap;
use serde::Deserialize;
use crate::frontmatter::plain_folders::PlainFolders;
use crate::terms::config::RawKind;

/// One deserialization shape for config.toml, independent of the typed contract.
#[derive(Debug, Clone, PartialEq)]
pub enum ConfigValue {
    Bool(bool),
    Text(String),
    Integer(i64),
    Float(f64),
    /// From a host whose own TOML parser reads datetimes (basic-toml refuses
    /// them), so that no typed read mistakes one for text or a table.
    Datetime,
    Array(Vec<ConfigValue>),
    Table(BTreeMap<String, ConfigValue>),
}

impl<'de> Deserialize<'de> for ConfigValue {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = ConfigValue;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a config value")
            }
            fn visit_bool<E: serde::de::Error>(self, value: bool) -> Result<Self::Value, E> {
                Ok(ConfigValue::Bool(value))
            }
            fn visit_i64<E: serde::de::Error>(self, value: i64) -> Result<Self::Value, E> {
                Ok(ConfigValue::Integer(value))
            }
            fn visit_u64<E: serde::de::Error>(self, value: u64) -> Result<Self::Value, E> {
                i64::try_from(value).map(ConfigValue::Integer).map_err(E::custom)
            }
            fn visit_f64<E: serde::de::Error>(self, value: f64) -> Result<Self::Value, E> {
                Ok(ConfigValue::Float(value))
            }
            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
                Ok(ConfigValue::Text(value.to_string()))
            }
            fn visit_string<E: serde::de::Error>(self, value: String) -> Result<Self::Value, E> {
                Ok(ConfigValue::Text(value))
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut values = Vec::new();
                while let Some(value) = seq.next_element()? { values.push(value); }
                Ok(ConfigValue::Array(values))
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut values = BTreeMap::new();
                while let Some((key, value)) = map.next_entry()? { values.insert(key, value); }
                Ok(ConfigValue::Table(values))
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

impl ConfigValue {
    pub(crate) fn text(&self) -> Option<&String> {
        match self { Self::Text(value) => Some(value), _ => None }
    }
    pub(crate) fn boolean(&self) -> Option<bool> {
        match self { Self::Bool(value) => Some(*value), _ => None }
    }
    pub(crate) fn integer(&self) -> Option<i64> {
        match self { Self::Integer(value) => Some(*value), _ => None }
    }
    pub(crate) fn table(&self) -> Option<&BTreeMap<String, Self>> {
        match self { Self::Table(value) => Some(value), _ => None }
    }
    pub(crate) fn array(&self) -> Option<&Vec<Self>> {
        match self { Self::Array(value) => Some(value), _ => None }
    }
    /// A label as `(language tag, text)` pairs: plain text is the `en` label
    /// every language falls back to; a table gives one per tag, sorted.
    pub fn labels(&self) -> Option<Vec<(String, String)>> {
        match self {
            Self::Text(text) => Some(vec![("en".into(), text.clone())]),
            Self::Table(table) => table.iter().map(|(tag, label)| Some((tag.clone(), label.text()?.clone()))).collect(),
            _ => None,
        }
    }
}

/// A present value `convert` refuses is a warning, and reads as absent.
pub(crate) fn read<'a, T>(value: Option<&'a ConfigValue>, convert: impl FnOnce(&'a ConfigValue) -> Option<T>,
    key: &str, expected: &str, warnings: &mut Vec<String>) -> Option<T> {
    let value = value?;
    let result = convert(value);
    if result.is_none() { warnings.push(format!("{key} must be {expected}; ignoring it")); }
    result
}

/// A card count's wording as language pairs (`[site] children_count`,
/// `[terms.<kind>] count`): text, a table of text per language, or `false`,
/// which reads as empty text and hides the count.
pub(crate) fn read_count(value: Option<&ConfigValue>, key: &str, warnings: &mut Vec<String>) -> Vec<(String, String)> {
    read(value, |value| match value {
        ConfigValue::Bool(false) => Some(vec![("en".to_string(), String::new())]),
        other => other.labels(),
    }, key, "text, a table of text per language, or false", warnings).unwrap_or_default()
}

fn plain_folders(build: Option<&BTreeMap<String, ConfigValue>>) -> Result<PlainFolders, String> {
    let names = |key: &str| -> Result<Vec<String>, String> {
        let Some(value) = build.and_then(|b| b.get(key)) else { return Ok(Vec::new()) };
        value.array().and_then(|names| names.iter().map(|n| n.text().cloned()).collect())
            .ok_or_else(|| format!("[build] {key} must be a list of folders, such as [\"Gifts\"]."))
    };
    PlainFolders::new(&names("plain")?, &names("guest")?)
        .map_err(|name| format!("[build] plain and guest name folders inside the site, such as \"Gifts\"; \"{name}\" is not one."))
}

/// Narrow typed config shared across hosts. Plugin contributions come from the
/// separately supplied manifests, through `plugin_source::read_manifest`; the
/// config's `[plugins]` settings (including arrays of tables) are host-owned.
#[derive(Debug, Clone, Default)]
pub struct CoreConfig {
    lang: Option<String>,
    kinds: Vec<RawKind>,
    /// The legacy `[terms] author = false` / `tags = false` switches.
    disabled: Vec<String>,
    nav: Vec<(String, Option<i32>)>,
    math: Option<bool>,
    series_position: Option<bool>,
    children_count: Vec<(String, String)>,
    passthrough: Vec<String>,
    plain: PlainFolders,
    plain_problem: Option<String>,
    /// The `[fields.<name>]` tables, read for their `label` and what the editor's schema takes.
    fields: BTreeMap<String, ConfigValue>,
}

impl CoreConfig {
    /// Read the typed keys of a parsed config, with one warning per value of
    /// the wrong type; a malformed value never erases its valid neighbours.
    pub fn from_value(value: &ConfigValue) -> (Self, Vec<String>) {
        let mut warnings = Vec::new();
        let mut config = Self::default();
        let Some(table) = value.table() else { return (config, warnings) };
        let site = read(table.get("site"), ConfigValue::table, "[site]", "a table", &mut warnings);
        config.lang = site.and_then(|site| read(site.get("lang"), |v| v.text().cloned(),
            "[site] lang", "text", &mut warnings));
        config.math = site.and_then(|site| read(site.get("math"), ConfigValue::boolean,
            "[site] math", "true or false", &mut warnings));
        config.series_position = site.and_then(|site| read(site.get("series_position"), ConfigValue::boolean,
            "[site] series_position", "true or false", &mut warnings));
        config.children_count = read_count(site.and_then(|site| site.get("children_count")), "[site] children_count", &mut warnings);
        let build = read(table.get("build"), ConfigValue::table, "[build]", "a table", &mut warnings);
        config.passthrough = build.and_then(|b| read(b.get("passthrough"), ConfigValue::array,
            "[build] passthrough", "a list", &mut warnings))
            .into_iter().flatten().filter_map(|v| v.text().cloned()).collect();
        match plain_folders(build) {
            Ok(plain) => config.plain = plain,
            Err(problem) => { warnings.push(problem.clone()); config.plain_problem = Some(problem); }
        }
        config.fields = table.get("fields").and_then(ConfigValue::table).cloned().unwrap_or_default();
        let terms = read(table.get("terms"), ConfigValue::table, "[terms]", "a table", &mut warnings);
        for (key, value) in terms.into_iter().flatten() {
            match value {
                ConfigValue::Table(kind) => {
                    // A nav entry needs no `fields`: `[terms.authors] nav = true` lists the built-in.
                    let nav = read(kind.get("nav"), ConfigValue::boolean,
                        &format!("[terms.{key}] nav"), "true or false", &mut warnings);
                    // `weight` is the older name of `order`.
                    let order = read(kind.get("order").or_else(|| kind.get("weight")), ConfigValue::integer,
                        &format!("[terms.{key}] order"), "an integer", &mut warnings);
                    if nav == Some(true) {
                        config.nav.push((key.clone(), order.and_then(|w| i32::try_from(w).ok())));
                    }
                    config.kinds.extend(RawKind::read(key, kind, &mut warnings));
                }
                ConfigValue::Bool(false) => config.disabled.push(key.clone()),
                _ => {}
            }
        }
        (config, warnings)
    }

    pub fn site_lang(&self) -> Option<&str> {
        self.lang.as_deref()
    }

    /// `[site].math`, on unless set to false.
    pub fn math(&self) -> bool {
        self.math.unwrap_or(true)
    }

    /// `[site].series_position`, on unless set to false.
    pub fn series_position(&self) -> bool {
        self.series_position.unwrap_or(true)
    }

    /// `[site].children_count` as language pairs: the count wording of every
    /// listing whose page sets none.
    pub fn children_count(&self) -> &[(String, String)] {
        &self.children_count
    }

    /// `[build].passthrough` in order; entries that are not text are dropped.
    pub fn passthrough(&self) -> &[String] {
        &self.passthrough
    }

    /// `[build].plain` and `[build].guest`. A value that names no folder is an error,
    /// never an empty list: read as absent it would publish what strangers wrote whole.
    pub fn plain_folders(&self) -> Result<&PlainFolders, &str> {
        self.plain_problem.as_deref().map_or(Ok(&self.plain), Err)
    }

    pub fn terms_kinds(&self) -> Vec<RawKind> {
        crate::terms::config::with_builtins(&self.kinds, &self.disabled)
    }

    /// Each `[fields.<name>] label` that may be read, as language pairs, with
    /// the problems found. A typed field and a placeable built-in may set one;
    /// so may a name list a `[terms]` kind reads, which has no type and takes
    /// only `label`. Any other table is the build's to refuse, and its label
    /// is never read.
    pub fn field_labels(&self, raw_kinds: &[RawKind]) -> (crate::fields::FieldLabels, Vec<String>) {
        let (listed, _) = crate::terms::config::declared_name_list_fields(raw_kinds);
        let mut labels = BTreeMap::new();
        let mut problems = Vec::new();
        for (name, value) in &self.fields {
            let Some(sub) = value.table() else { continue };
            let accepted = if crate::schema_fields::builtin_field(name).is_some() {
                crate::schema_fields::PLACEABLE_BUILTINS.contains(&name.as_str())
            } else if sub.get("type").and_then(ConfigValue::text).is_some() {
                true
            } else if listed.contains(name) {
                for key in sub.keys().filter(|key| *key != "label") {
                    problems.push(format!("[fields.{name}] is a name list a [terms] kind reads and takes only label; ignoring \"{key}\""));
                }
                true
            } else {
                false
            };
            let Some(label) = sub.get("label").filter(|_| accepted) else { continue };
            match label.labels() {
                Some(pairs) => {
                    labels.insert(name.clone(), pairs);
                }
                None => problems.push(format!("[fields.{name}] `label` must be a string or a table of language labels; ignoring it")),
            }
        }
        (labels, problems)
    }

    /// Each typed `[fields.<name>]` table as the editor's schema takes it: its
    /// kind, its choices with their labels, its label and its folders. The build
    /// reads the rest of the table and reports what is wrong with it. This parser
    /// keeps no key order, so a choice written as a table of labels lists its
    /// values by name.
    pub fn declared_definitions(&self, raw_kinds: &[RawKind]) -> Vec<(String, crate::schema::FieldDefinition)> {
        use crate::fields::{Choice, FieldDecl, FieldKind};
        let (labels, _) = self.field_labels(raw_kinds);
        self.fields.iter().filter_map(|(name, value)| {
            let sub = value.table().filter(|_| crate::schema_fields::builtin_field(name).is_none())?;
            let kind = FieldKind::from_name(sub.get("type")?.text()?)?;
            let choices = match (kind, sub.get("of")) {
                (FieldKind::Choice, Some(ConfigValue::Array(items))) => items.iter().filter_map(ConfigValue::text)
                    .map(|v| Choice { value: v.clone(), labels: vec![("en".to_string(), v.clone())] }).collect(),
                (FieldKind::Choice, Some(ConfigValue::Table(items))) => items.iter()
                    .filter_map(|(v, label)| Some(Choice { value: v.clone(), labels: label.labels()? })).collect(),
                (FieldKind::Choice, _) => return None,
                _ => Vec::new(),
            };
            let scope = match sub.get("in") {
                Some(ConfigValue::Array(items)) => items.iter().filter_map(ConfigValue::text).cloned().collect(),
                _ => Vec::new(),
            };
            let decl = FieldDecl { name: name.clone(), kind, choices, scope, label: labels.get(name).cloned().unwrap_or_default(), ..Default::default() };
            Some((decl.name.clone(), decl.definition()?))
        }).collect()
    }

    /// The kinds with `nav = true` and their `order`, by key; hosts apply
    /// their recorded written order.
    pub fn terms_nav(&self) -> Vec<(String, Option<i32>)> {
        self.nav.clone()
    }
}

/// Parse config text for a host with no TOML parser of its own; a host with one
/// hands [`CoreConfig::from_value`] its parsed table. A syntax unsupported by
/// basic-toml produces a named warning rather than quietly reading different defaults.
pub fn parse_config(text: &str) -> (CoreConfig, Vec<String>) {
    match basic_toml::from_str::<ConfigValue>(text) {
        Ok(value) => CoreConfig::from_value(&value),
        Err(error) => (CoreConfig::default(), vec![format!("Failed to parse config.toml with basic-toml: {error}")]),
    }
}

#[cfg(test)]
#[path = "site_config_tests.rs"]
mod tests;
