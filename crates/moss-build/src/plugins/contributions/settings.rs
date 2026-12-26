//! The setup contract's field vocabulary: what one declared setting *is*
//! ([`Field`]), the closed [`Need`] vocabulary, and the parse-time closure
//! over a declared list ([`validate_declared_fields`]).
//!
//! Split from `contributions.rs`, which keeps the contribution kinds and the
//! legacy folds: this file is the vocabulary a plugin author reads, that one
//! is how moss normalizes a manifest into it.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// One precondition the host can evaluate with no plugin code running.
///
/// A closed vocabulary that grows only when moss can evaluate the new
/// predicate itself. A need is not a grant: `binary:git` says the publish
/// cannot proceed without git, while `execute_binary:git` in `requires` says
/// the sandbox may run it — the IPFS plugin is granted Kubo for its local path
/// and needs no binary at all with `provider = pinata`, which is why the two
/// are never derived from each other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Need {
    /// moss's Docker stack is running. The host remedy is moss's own stack
    /// start, which a plugin-reported error never could wire to.
    Stack,
    /// A resolvable executable with this basename.
    Binary(String),
}

impl Serialize for Need {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Need::Stack => s.serialize_str("stack"),
            Need::Binary(name) => s.serialize_str(&format!("binary:{name}")),
        }
    }
}

impl<'de> Deserialize<'de> for Need {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(d)?;
        if raw == "stack" {
            return Ok(Need::Stack);
        }
        if let Some(name) = raw.strip_prefix("binary:") {
            if !name.is_empty() {
                return Ok(Need::Binary(name.to_string()));
            }
        }
        Err(serde::de::Error::custom(format!(
            "unknown need `{raw}` — the closed vocabulary is `stack` and `binary:<name>`"
        )))
    }
}

/// The closed set of field types. Four, not five: there is no `login` type —
/// a sign-in is a `check_setup` blocker with a zero-field form, because auth
/// is a flow, not a settings entry.
// specta renames: the generated bindings share one namespace with the
// frontmatter schema's `Field`/`FieldType` (moss-core), so these export
// under a `Setting` prefix there while the Rust names stay the contract's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
#[specta(rename = "SettingFieldType")]
pub enum FieldType {
    /// Free text, or a closed select when `options` is present.
    String,
    Number,
    Boolean,
    /// Lives in moss's keystore, drawn as a password field, filtered out of
    /// every serialized config. `secret` rather than `password`, deliberately:
    /// `password` names a widget, this names custody.
    Secret,
    /// An account address, `@name@host` (the shape of an `acct:` URI), drawn
    /// as text. An identity proof may read its `.user` and `.host`.
    Acct,
    /// A table of named sub-`fields`. Site settings only, like the two below:
    /// the plugin's own `config.toml` and a blocker's form are written flat.
    /// The names match moss-core's schema `Object` and `Array`.
    Object,
    /// A table of entries under ids the person names; `items` is each entry.
    Map,
    /// A list of scalars; `items` is each value.
    Array,
}

impl FieldType {
    fn is_scalar(self) -> bool {
        matches!(self, Self::String | Self::Number | Self::Boolean | Self::Acct)
    }
}

/// One choice of a closed select. Per-choice `label` and `description` sit
/// beside the value — never in parallel maps keyed `"<field>.<value>"`, which
/// is the shape this replaced.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[specta(rename = "SettingFieldOption")]
pub struct FieldOption {
    /// The stored value.
    pub value: String,
    /// What the choice is called in the select.
    pub label: String,
    /// One sentence about the choice, when the label alone is not enough.
    #[serde(default)]
    pub description: Option<String>,
}

/// One value a `number` offers: the number, or the number and its words.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[specta(rename = "SettingSuggestion")]
pub struct Suggestion {
    pub value: f64,
    /// Drawn in place of the number and its `unit`.
    #[serde(default)]
    pub label: Option<String>,
}

fn suggestions<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Suggestion>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Form {
        Bare(f64),
        Labelled(Suggestion),
    }
    let raw: Vec<Form> = Deserialize::deserialize(d)?;
    Ok(raw
        .into_iter()
        .map(|form| match form {
            Form::Bare(value) => Suggestion { value, label: None },
            Form::Labelled(suggestion) => suggestion,
        })
        .collect())
}

/// What fills a setting without the person typing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "lowercase")]
#[specta(rename = "SettingFieldSource")]
pub enum FieldSource {
    /// The account the folder is signed in to on this plugin's channel.
    Account,
}

/// One field moss draws — in the settings form, and in a blocker's form. The
/// vocabulary is Home Assistant's and JSON Schema's almost verbatim, so a
/// plugin author arrives already knowing it.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[specta(rename = "SettingField")]
pub struct Field {
    /// The storage and read-back name (`moss.getSecret(key)`, the config key).
    pub key: String,

    /// Which of the closed set of four this is.
    #[serde(rename = "type")]
    pub field_type: FieldType,

    /// What moss's form calls it. Filled from the title-cased key when the
    /// manifest says nothing, so every drawn field has a name.
    #[serde(default)]
    pub label: String,

    /// One sentence under the field.
    #[serde(default)]
    pub description: Option<String>,

    /// A heading the settings form draws above the first field of each run
    /// of consecutive fields sharing this value — manifest order carries the
    /// grouping.
    #[serde(default)]
    pub group: Option<String>,

    /// What applies while the key is absent; the form shows it without
    /// writing it. moss applies it to a plugin's own `settings`; nothing fills
    /// it into `site_settings`, so whatever reads that table must.
    /// Refused on a `secret` (a default credential is a
    /// placeholder nobody replaces or a token a registry serves to everyone)
    /// and refused beside `required` (a defaulted field can never be missing).
    #[serde(default)]
    pub default: Option<serde_json::Value>,

    /// Present on a `string` field, it closes the value set: moss draws a
    /// select, and a `when` clause may reference this field.
    // No `skip_serializing_if`: the renderer receives this struct over the
    // bindings seam, where an omitted key and the type saying `options:
    // SettingFieldOption[]` would disagree.
    #[serde(default)]
    pub options: Vec<FieldOption>,

    /// Publish blocks while the value is blank, and moss draws the ask.
    /// Secrets do not take it — an applicable secret is required by
    /// definition.
    #[serde(default)]
    pub required: bool,

    /// Declared but never drawn in the settings form. Still a real config
    /// key: stepped flows write it, and `when` may reference it if it carries
    /// `options`. A hidden `secret` is how a plugin declares custody of a
    /// credential it never asks for — the token a sign-in flow earned.
    #[serde(default)]
    pub hidden: bool,

    /// Ghost text in the empty input.
    #[serde(default)]
    pub placeholder: Option<String>,

    /// Where the user gets one. Rendered as a link beside the field; a
    /// credential prompt with no way to obtain the credential is a dead end.
    #[serde(default)]
    pub help_url: Option<String>,

    /// Local validation, string fields only — checked per keystroke, blocking
    /// save. Requires `pattern_message`, because a bare regex is a hostile
    /// error message.
    #[serde(default)]
    pub pattern: Option<String>,

    /// What to say when `pattern` does not match.
    #[serde(default)]
    pub pattern_message: Option<String>,

    /// An AND over `{ key: value }` pairs, values strings only. Closed at
    /// parse time rather than defended at runtime: it may reference only
    /// fields declared earlier in the list, the referenced field must carry
    /// `options`, and every value must be one of them — see
    /// [`validate_declared_fields`]. There is no negation (options are closed,
    /// so write the complement) and no any-of list (write two fields, or the
    /// complement).
    #[serde(default, deserialize_with = "when_strings")]
    pub when: HashMap<String, String>,

    /// An `object`'s members, in display order. Typed as JSON across the
    /// bindings seam, which cannot export a type that holds itself; the form
    /// reads them through its own structural `SettingField`.
    #[serde(default)]
    #[specta(type = Vec<serde_json::Value>)]
    pub fields: Vec<Field>,

    /// What one entry of a `map` or one value of an `array` is.
    #[serde(default, deserialize_with = "keyless_item")]
    #[specta(type = Option<serde_json::Value>)]
    pub items: Option<Box<Field>>,

    /// On an `object`: the table may be absent, and moss draws a switch that
    /// adds it (with its members' defaults) or removes it.
    #[serde(default)]
    pub optional: bool,

    /// On a `map`: the ids a person may give a new entry.
    #[serde(default)]
    pub key_pattern: Option<String>,

    /// On a `map`: the words on the button that adds an entry.
    #[serde(default)]
    pub add_label: Option<String>,

    /// On a `number`: the stored integer is the shown value times this, a
    /// power of ten (`100` for an amount kept in cents).
    #[serde(default)]
    pub scale: Option<u32>,

    /// On a `number`: the word drawn after the input.
    #[serde(default)]
    pub unit: Option<String>,

    /// How moss draws a `string` or `number` it knows: `timezone`, `currency`
    /// and `time-range` (an array's items) on a string, `money` on a number.
    /// Open, so a name a later moss adds is drawn here as plain text.
    #[serde(default)]
    pub format: Option<String>,

    /// On a `number`: values offered as choices, the last of which is always
    /// another number the person types.
    #[serde(default, deserialize_with = "suggestions")]
    pub suggest: Vec<Suggestion>,

    /// On a `map` of objects: the members its closed line prints, as dotted
    /// paths.
    #[serde(default)]
    pub summary: Vec<String>,

    /// On a `map` of objects: the member a new entry is named by. moss makes
    /// the entry's id from it ([`super::entry_id`]) and asks for no id.
    #[serde(default)]
    pub key_from: Option<String>,

    /// On a `map`: the sibling key that holds its entries' ids in order.
    #[serde(default)]
    pub order_in: Option<String>,

    /// On a `map` of strings: the sibling map of strings that holds each
    /// entry's name, drawn and kept with it as one row.
    #[serde(default)]
    pub names_in: Option<String>,

    /// Rests as its label and a count, after everything that is not folded.
    #[serde(default)]
    pub fold: bool,

    /// On an `acct` or a `string`: sign-in fills it, so the form does not draw
    /// it, and an identity proof reads the signed-in account (its address, or
    /// its id) while the table has no value.
    #[serde(default)]
    pub from: Option<FieldSource>,

    /// On a `string`: moss's own sign-in row asks for it before the plugin's
    /// `login` runs and writes the answer to the plugin's `config.toml`, so
    /// the plugin reads it as any setting and never collects it itself. The
    /// settings page does not draw it again.
    #[serde(default)]
    pub at_sign_in: bool,
}

/// An entry of a `map` or a value of an `array` has no key of its own, so a
/// manifest leaves `key` out of `items`.
fn keyless_item<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Box<Field>>, D::Error> {
    let raw: Option<serde_json::Value> = Deserialize::deserialize(d)?;
    raw.map(|mut v| {
        if let Some(object) = v.as_object_mut() {
            object.entry("key").or_insert_with(|| serde_json::Value::String(String::new()));
        }
        serde_json::from_value(v).map(Box::new).map_err(serde::de::Error::custom)
    })
    .transpose()
}

/// Refuse a non-string `when` value with the reason, not a serde type dump.
///
/// The list form ("any of these") is deliberately unrepresentable: the
/// scalar-only comparison before it had Ansible's `required_if` bug, where a
/// list on the declared side compares unequal to every scalar and the rule is
/// quietly inert. Making the value a string at parse means that silent-false
/// cannot exist at all.
fn when_strings<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<HashMap<String, String>, D::Error> {
    let raw: HashMap<String, serde_json::Value> = Deserialize::deserialize(d)?;
    raw.into_iter()
        .map(|(k, v)| match v {
            serde_json::Value::String(s) => Ok((k, s)),
            other => Err(serde::de::Error::custom(format!(
                "`when.{k}` must be a single string, got {other} — there is no any-of \
                 list; options are closed, so write the complement instead"
            ))),
        })
        .collect()
}

impl Field {
    /// Does this field apply, given the plugin's resolved settings?
    ///
    /// A pair matches when the resolved value renders to the declared string
    /// (`"true"` matches a boolean `true`). A key the config has no value for
    /// **counts as matching**, so the field stays applicable — the fail-closed
    /// direction: an extra prompt is recoverable, a publish that quietly
    /// skipped a token is not. Parse closure means this branch is only
    /// reachable for a folded legacy manifest whose `when` predates the rules.
    pub fn when_matches(&self, config: &HashMap<String, serde_json::Value>) -> bool {
        self.when.iter().all(|(k, want)| {
            config.get(k).is_none_or(|got| match got.as_str() {
                Some(text) => text == want,
                None => got.to_string() == *want,
            })
        })
    }

    /// A `secret` field synthesized from a legacy declaration surface.
    pub(crate) fn legacy_secret(
        key: String,
        label: String,
        help_url: Option<String>,
        when: HashMap<String, String>,
    ) -> Self {
        Field {
            key,
            field_type: FieldType::Secret,
            label,
            description: None,
            group: None,
            default: None,
            options: Vec::new(),
            required: false,
            hidden: false,
            placeholder: None,
            help_url,
            pattern: None,
            pattern_message: None,
            when,
            fields: Vec::new(),
            items: None,
            optional: false,
            key_pattern: None,
            add_label: None,
            scale: None,
            unit: None,
            format: None,
            suggest: Vec::new(),
            summary: Vec::new(),
            key_from: None,
            order_in: None,
            names_in: None,
            fold: false,
            from: None,
            at_sign_in: false,
        }
    }
}

/// One credential under the pre-contract `setup.credentials` list. Parse-only:
/// [`crate::plugins::types::PluginManifest::parse`] folds each entry into a
/// `secret` [`Field`].
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct CredentialNeed {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub help_url: Option<String>,
    /// String values only — the list form this once accepted is refused with
    /// the same named error the `settings` surface gives (see [`when_strings`]).
    #[serde(default, deserialize_with = "when_strings")]
    pub when: HashMap<String, String>,

    /// A credential may not carry a `default`, and saying so costs a parse
    /// error rather than a shipped secret. Raycast's schema refuses it on a
    /// `password` preference for the same reason: a default credential is
    /// either a placeholder the user never replaces or a real token baked
    /// into a manifest that a registry serves to everyone.
    ///
    /// Only this one key is refused. `deny_unknown_fields` would refuse it
    /// too, and would also make every future key a parse failure on the moss
    /// that predates it.
    /// Never read — it exists only so serde has a field to refuse the key on.
    #[allow(dead_code)]
    #[serde(default, rename = "default", deserialize_with = "refuse_a_default")]
    no_default: (),
}

/// Fails whenever the key is present at all — see `CredentialNeed`'s `default` guard.
fn refuse_a_default<'de, D: serde::Deserializer<'de>>(_: D) -> Result<(), D::Error> {
    Err(serde::de::Error::custom(
        "a credential must not declare a `default` — moss's modal collects it, \
         and a default is either a placeholder or a token shipped to everyone",
    ))
}

/// The parse-time closure over a declared `settings` list. Every rule here is
/// a named error a plugin author reads at parse, instead of a runtime
/// fail-open a user pays for — the two live fail-opens the old
/// `required_credentials` carried (an absent `when` key silently un-requiring
/// a credential, and a scalar comparison that never matched a list) cannot
/// exist under it.
///
/// Bound and strip every string on a field that the PLUGIN AUTHOR wrote.
///
/// These land in moss's own form — a label beside moss's asterisk, a sentence
/// under moss's input, an error where moss's validation speaks. A direction
/// override inside any of them reverses the sentence moss built around it, and
/// an unbounded one lays out a form that has no column to push back. `key` is
/// deliberately absent: it is a config identifier, never drawn as prose, and
/// [`validate_declared_fields`] already closes the set it may belong to.
///
/// Applied to the folded legacy fields too, unlike the validation above. That
/// asymmetry is the point — leniency there is about not unloading a rule an
/// installed manifest never had, and no manifest ever had permission to
/// reverse moss's sentences.
fn bound_author_text(field: &mut Field) {
    use moss_core::untrusted_text::{bounded, MAX_NAME, MAX_SENTENCE};
    field.label = bounded(&field.label, MAX_NAME);
    for text in [&mut field.description, &mut field.pattern_message]
        .into_iter()
        .flatten()
    {
        *text = bounded(text, MAX_SENTENCE);
    }
    if let Some(v) = &mut field.placeholder {
        *v = bounded(v, MAX_NAME);
    }
    for option in &mut field.options {
        option.label = bounded(&option.label, MAX_NAME);
        if let Some(v) = &mut option.description {
            *v = bounded(v, MAX_SENTENCE);
        }
    }
    for text in [&mut field.add_label, &mut field.unit].into_iter().flatten() {
        *text = bounded(text, MAX_NAME);
    }
    for label in field.suggest.iter_mut().filter_map(|s| s.label.as_mut()) {
        *label = bounded(label, MAX_NAME);
    }
    field.fields.iter_mut().for_each(bound_author_text);
    if let Some(item) = field.items.as_deref_mut() {
        bound_author_text(item);
    }
}

/// Every author-authored string on a setup's fields, bounded in one pass.
pub(crate) fn bound_author_text_in(fields: &mut [Field]) {
    for field in fields {
        bound_author_text(field);
    }
}

/// Runs on the natively-declared list only. Fields folded from the legacy
/// surfaces stay lenient — a rule an installed manifest never had must not
/// unload it — and their `when` falls back to [`Field::when_matches`]'s
/// fail-closed runtime answer.
pub(crate) fn validate_declared_fields(fields: &[Field]) -> Result<(), String> {
    for index in 0..fields.len() {
        shared_rules(fields, index, "`settings`")?;
        let field = &fields[index];
        let key = &field.key;
        if field.field_type == FieldType::Secret && field.default.is_some() {
            return Err(format!(
                "field `{key}`: a `secret` must not declare a `default` — a default \
                 credential is a placeholder nobody replaces or a token shipped to everyone"
            ));
        }
        if field.field_type == FieldType::Secret && field.required {
            return Err(format!(
                "field `{key}`: a `secret` does not take `required` — an applicable \
                 secret is required by definition"
            ));
        }
        if !matches!(field.field_type, FieldType::String | FieldType::Number | FieldType::Boolean | FieldType::Secret)
            || field.has_site_only_modifiers()
        {
            return Err(format!(
                "field `{key}`: `object`, `map`, `array` and their modifiers are \
                 drawn only in `site_settings`, which writes the site's own table"
            ));
        }
    }
    Ok(())
}

/// The rules a field list obeys wherever it is declared: one field per key,
/// a `pattern` that says what it wants, `options` only on a string, and a
/// `when` that looks back, at a closed select, for one of its values.
fn shared_rules(fields: &[Field], index: usize, list: &str) -> Result<(), String> {
    let field = &fields[index];
    let key = &field.key;
    if key.is_empty() {
        return Err(format!("a field in {list} has no `key`"));
    }
    if field.from.is_some() && !matches!(field.field_type, FieldType::Acct | FieldType::String) {
        return Err(format!("field `{key}`: `from` fills an `acct` or `string` setting only"));
    }
    if field.at_sign_in && (field.field_type != FieldType::String || field.hidden || !field.options.is_empty()) {
        return Err(format!("field `{key}`: `at_sign_in` asks for a plain, drawn `string` setting"));
    }
    if fields[..index].iter().any(|earlier| earlier.key == *key) {
        return Err(format!(
            "field `{key}` is declared twice in {list} — two drawn fields \
             would write one config key"
        ));
    }
    if field.required && field.default.is_some() {
        return Err(format!(
            "field `{key}` declares both `required` and `default` — a defaulted \
             field can never be missing, so declare one or the other"
        ));
    }
    if field.pattern.is_some() && field.pattern_message.is_none() {
        return Err(format!(
            "field `{key}` has a `pattern` without a `pattern_message` — a bare \
             regex is a hostile error message"
        ));
    }
    if !field.options.is_empty() && field.field_type != FieldType::String {
        return Err(format!(
            "field `{key}`: `options` close the value set of a `string` field, \
             not a `{:?}`",
            field.field_type
        ));
    }
    if (field.unit.is_some() || !field.suggest.is_empty()) && field.field_type != FieldType::Number {
        return Err(format!("field `{key}`: `unit` and `suggest` belong to a `number`"));
    }
    for (target, want) in &field.when {
        let Some(referenced) = fields[..index].iter().find(|earlier| &earlier.key == target) else {
            return Err(format!(
                "field `{key}`: `when` references `{target}`, which is not declared \
                 earlier in {list} — a `when` may only look back, which is what \
                 makes cycles unrepresentable"
            ));
        };
        if referenced.options.is_empty() {
            return Err(format!(
                "field `{key}`: `when` references `{target}`, which has no `options` \
                 — a `when` target must be a closed select"
            ));
        }
        if !referenced.options.iter().any(|o| &o.value == want) {
            return Err(format!(
                "field `{key}`: `when.{target}` is `{want}`, which is not one of \
                 `{target}`'s options"
            ));
        }
    }
    Ok(())
}

impl Field {
    fn has_site_only_modifiers(&self) -> bool {
        !self.fields.is_empty()
            || self.items.is_some()
            || self.optional
            || self.key_pattern.is_some()
            || self.add_label.is_some()
            || self.scale.is_some()
            || !self.summary.is_empty()
            || self.key_from.is_some()
            || self.order_in.is_some()
            || self.names_in.is_some()
            || self.fold
    }
}

/// The ids a new `map` entry may take when the manifest names no pattern.
pub const DEFAULT_KEY_PATTERN: &str = "^[a-z0-9][a-z0-9_-]{0,39}$";

/// The closure over a `site_settings` list, at every level: the shared rules,
/// then a key that is a TOML bare key and each modifier on the one type it
/// belongs to. A `secret` is refused, since the site table syncs and is
/// tracked, and so is `hidden`: a key the form does not draw is simply not
/// declared, and stays as written.
pub(crate) fn validate_site_fields(fields: &[Field]) -> Result<(), String> {
    for index in 0..fields.len() {
        shared_rules(fields, index, "a site settings table")?;
        let field = &fields[index];
        if !key_ok(&field.key) {
            return Err(format!("site setting `{}`: a key is lowercase letters, digits and underscores, starting with a letter", field.key));
        }
        site_field_rules(field).and_then(|()| map_rules(field, fields)).map_err(|why| format!("site setting `{}`: {why}", field.key))?;
    }
    Ok(())
}

/// What one site field is allowed to carry, without its key: also what a
/// `map` entry or an `array` value (`items`, which has no key) is held to.
fn site_field_rules(field: &Field) -> Result<(), String> {
    let kind = field.field_type;
    if kind == FieldType::Secret {
        return Err("a `secret` cannot live in `.moss/config.toml`, which syncs with the folder; declare it in `setup.settings`".into());
    }
    if field.hidden {
        return Err("`hidden` is not for site settings: leave an undrawn key out of the manifest".into());
    }
    for pattern in [&field.pattern, &field.key_pattern].into_iter().flatten() {
        if regex::Regex::new(pattern).is_err() {
            return Err(format!("`{pattern}` is not a regular expression"));
        }
    }
    if field.scale.is_some() && kind != FieldType::Number {
        return Err("`scale` belongs to a `number`".into());
    }
    if field.scale.is_some_and(|s| s < 10 || !s.to_string().trim_start_matches('1').bytes().all(|b| b == b'0')) {
        return Err("`scale` is a power of ten, such as 100".into());
    }
    if field.optional && kind != FieldType::Object {
        return Err("`optional` belongs to an `object`".into());
    }
    if (field.key_pattern.is_some() || field.add_label.is_some()) && kind != FieldType::Map {
        return Err("`key_pattern` and `add_label` belong to a `map`".into());
    }
    match kind {
        FieldType::Object if field.fields.is_empty() => Err("an `object` lists its `fields`".into()),
        FieldType::Object => validate_site_fields(&field.fields),
        FieldType::Map | FieldType::Array => {
            let Some(item) = field.items.as_deref() else {
                return Err("a `map` or `array` says what its `items` are".into());
            };
            let allowed = item.field_type.is_scalar() || (kind == FieldType::Map && item.field_type == FieldType::Object);
            if !allowed {
                return Err("`items` of a `map` is a scalar or an `object`; of an `array`, a scalar".into());
            }
            site_field_rules(item)
        }
        _ if !field.fields.is_empty() || field.items.is_some() => {
            Err("only an `object` has `fields`, and only a `map` or `array` has `items`".into())
        }
        _ => Ok(()),
    }
}

/// The keys that tie a `map` to its entries' names and to its siblings.
fn map_rules(field: &Field, siblings: &[Field]) -> Result<(), String> {
    let entries = (field.field_type == FieldType::Map).then_some(field.items.as_deref()).flatten();
    let members = entries.filter(|i| i.field_type == FieldType::Object).map(|i| i.fields.as_slice());
    let strings = |f: &Field, kind| f.field_type == kind && f.items.as_deref().is_some_and(|i| i.field_type == FieldType::String);
    let sibling = |key: &str| siblings.iter().find(|f| f.key == key);

    if entries.is_none() && field.order_in.is_some() {
        return Err("`order_in` belongs to a `map`".into());
    }
    if members.is_none() && (field.key_from.is_some() || !field.summary.is_empty()) {
        return Err("`key_from` and `summary` belong to a `map` of objects".into());
    }
    if let Some(from) = &field.key_from {
        if !members.unwrap_or_default().iter().any(|m| m.key == *from && m.field_type == FieldType::String && m.options.is_empty()) {
            return Err(format!("`key_from` names `{from}`, which is not a plain `string` of its items"));
        }
    }
    if let Some(path) = field.summary.iter().find(|path| !printable(members.unwrap_or_default(), path)) {
        return Err(format!("`summary` names `{path}`, which is not a scalar of its items, or an object of scalars"));
    }
    if let Some(order) = &field.order_in {
        if !key_ok(order) || sibling(order).is_some_and(|f| !strings(f, FieldType::Array)) {
            return Err(format!("`order_in` names `{order}`, which must be an undeclared key beside it or an `array` of strings"));
        }
    }
    if let Some(names) = &field.names_in {
        if !strings(field, FieldType::Map) || *names == field.key || !sibling(names).is_some_and(|f| strings(f, FieldType::Map)) {
            return Err(format!("`names_in` ties a `map` of strings to another beside it, and `{names}` is not one"));
        }
    }
    if field.key_from.is_some() || field.names_in.is_some() {
        let names = field.names_in.as_deref().and_then(sibling);
        for map in [Some(field), names].into_iter().flatten() {
            let pattern = regex::Regex::new(map.key_pattern.as_deref().unwrap_or(DEFAULT_KEY_PATTERN)).map_err(|e| e.to_string())?;
            if !super::entry_id::pattern_can_hold(&field.key, &pattern) {
                return Err(format!("moss makes this map's ids, and `{pattern}` accepts none it can make, such as `{}-0a1b2c3`", field.key));
            }
        }
    }
    Ok(())
}

/// Is `path` a member a summary line can print.
fn printable(fields: &[Field], path: &str) -> bool {
    let (first, rest) = path.split_once('.').map_or((path, None), |(first, rest)| (first, Some(rest)));
    fields.iter().find(|f| f.key == first).is_some_and(|f| match rest {
        Some(rest) => f.field_type == FieldType::Object && printable(&f.fields, rest),
        None => f.field_type.is_scalar() || (f.field_type == FieldType::Object && f.fields.iter().all(|m| m.field_type.is_scalar())),
    })
}

/// Give every `map` its `key_pattern`, so the form and the writer check one rule.
pub(crate) fn fill_site_defaults(fields: &mut [Field]) {
    for field in fields {
        if field.field_type == FieldType::Map && field.key_pattern.is_none() {
            field.key_pattern = Some(DEFAULT_KEY_PATTERN.to_string());
        }
        fill_site_defaults(&mut field.fields);
        if let Some(item) = field.items.as_deref_mut() {
            fill_site_defaults(std::slice::from_mut(item));
        }
    }
}

/// Does a declared `pattern` refuse `value`? A pattern that does not compile
/// refuses nothing: the manifest check has already rejected it.
pub(super) fn pattern_refuses(pattern: Option<&str>, value: &str) -> bool {
    pattern.and_then(|p| regex::Regex::new(p).ok()).is_some_and(|re| !re.is_match(value))
}

fn key_ok(key: &str) -> bool {
    let mut bytes = key.bytes();
    key.len() <= 40
        && bytes.next().is_some_and(|b| b.is_ascii_lowercase())
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// `snake_case` → `Title Case`, for a field the manifest gave no label.
pub(crate) fn title_case(key: &str) -> String {
    key.split('_')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect::<String>(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
