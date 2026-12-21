//! Request forms: the `:::form` markup, the site's public description of its
//! forms (`_moss/commerce.json`), and the checks that need the whole site.
//!
//! The markup is a plain HTML form that works with no script and posts to
//! `<endpoint>/<form name>`; `forms.js` upgrades it to a post that stays on
//! the page. Wire contract: the body is `application/x-www-form-urlencoded`,
//! and `_next` is where the service sends the reader.

use super::{html_escape, CHECK_SVG};
use crate::i18n::{t, Language};
use moss_core::ast::{FieldKind, FormAction, FormField, FormShortcode};

fn input_type(kind: FieldKind) -> &'static str {
    match kind {
        FieldKind::Email => "email",
        FieldKind::Tel => "tel",
        FieldKind::Date => "date",
        _ => "text",
    }
}

/// `aria-describedby` for a control: its help text, when it has any.
fn described_by(help_id: &Option<String>) -> String {
    help_id.as_ref().map(|id| format!(r#" aria-describedby="{id}""#)).unwrap_or_default()
}

pub(crate) fn render_field(form: &str, f: &FormField, lang: Language) -> String {
    let id = format!("{form}-{}", f.name);
    let help_id = f.help.as_ref().map(|_| format!("{id}-help"));
    let name = html_escape(&f.name);
    let label = html_escape(&f.label);
    let optional = if f.required {
        String::new()
    } else {
        format!(r#" <span class="moss-form__optional">{}</span>"#, t(lang, "form_optional"))
    };
    let help = f
        .help
        .as_ref()
        .zip(help_id.as_ref())
        .map(|(h, hid)| {
            let text = h.split("\n\n").map(html_escape).collect::<Vec<_>>().join("<br><br>");
            format!("\n    <p class=\"moss-form__help\" id=\"{hid}\">{text}</p>")
        })
        .unwrap_or_default();
    let error = format!("\n    <p class=\"moss-form__error\" id=\"{id}-error\" hidden></p>");
    let required = if f.required { " required" } else { "" };
    let auto = f.autocomplete.as_ref().map(|a| format!(r#" autocomplete="{}""#, html_escape(a))).unwrap_or_default();
    let describe = described_by(&help_id);
    let attr = format!(r#" id="{id}" name="{name}"{required}{auto}{describe}"#);
    let choice_inputs = |kind: &str, req: &str| {
        f.choices
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let v = html_escape(c);
                let choice = format!(
                    r#"      <div class="moss-form__choice"><input type="{kind}" id="{id}-{i}" name="{name}" value="{v}"{req}><label for="{id}-{i}">{v}</label></div>"#
                );
                match f.other.as_ref().filter(|o| o.choice == i) {
                    // Hidden by CSS until its choice is picked, so it works with no script.
                    Some(o) => format!(
                        "{choice}\n      <div class=\"moss-form__other\"><label class=\"moss-form__label\" for=\"{id}-{i}-other\">{l}</label><input class=\"moss-input\" type=\"text\" id=\"{id}-{i}-other\" name=\"{n}\"></div>",
                        l = html_escape(&o.label),
                        n = html_escape(&o.name)
                    ),
                    None => choice,
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    match f.kind {
        FieldKind::Radio | FieldKind::Checkbox if !f.choices.is_empty() => {
            let kind = if f.kind == FieldKind::Radio { "radio" } else { "checkbox" };
            let req = if f.kind == FieldKind::Radio { required } else { "" };
            // The browser cannot require one of several boxes; the script reads this.
            let group_req = if f.required { r#" data-required="true""# } else { "" };
            // A pick-several group says so, under its question.
            let hint = if f.kind == FieldKind::Checkbox && f.help.is_none() {
                format!("\n    <p class=\"moss-form__help\">{}</p>", t(lang, "form_pick_several"))
            } else {
                String::new()
            };
            format!(
                "  <fieldset class=\"moss-form__field moss-form__group\" data-field=\"{name}\"{group_req}{describe}>\n    <legend>{label}{optional}</legend>{hint}\n{}{help}{error}\n  </fieldset>",
                choice_inputs(kind, req)
            )
        }
        FieldKind::Checkbox => format!(
            "  <div class=\"moss-form__field\" data-field=\"{name}\">\n    <div class=\"moss-form__choice\"><input type=\"checkbox\" value=\"yes\"{attr}><label for=\"{id}\">{label}{optional}</label></div>{help}{error}\n  </div>"
        ),
        kind => {
            let control = match kind {
                FieldKind::Textarea => format!(r#"<textarea class="moss-input moss-input--boxed" rows="5"{attr}></textarea>"#),
                FieldKind::Select => {
                    let options = f
                        .choices
                        .iter()
                        .map(|c| format!(r#"<option value="{v}">{v}</option>"#, v = html_escape(c)))
                        .collect::<String>();
                    format!(r#"<select class="moss-input"{attr}><option value=""></option>{options}</select>"#)
                }
                other => format!(r#"<input class="moss-input" type="{}"{attr}>"#, input_type(other)),
            };
            format!(
                "  <div class=\"moss-form__field\" data-field=\"{name}\">\n    <label class=\"moss-form__label\" for=\"{id}\">{label}{optional}</label>{help}\n    {control}{error}\n  </div>"
            )
        }
    }
}

/// Where a form on a page with a rule posts: the site's own host, which checks the rule.
pub const SAME_ORIGIN_ENDPOINT: &str = "/_moss/forms";

/// The form's HTML. With no `endpoint` the form is marked pending: a published
/// page hides it, and moss's preview shows it with sending simulated.
pub fn render_form(form: &FormShortcode, lang: Language, endpoint: Option<&str>) -> String {
    let FormAction::Entry { name: Some(name), next } = &form.action else { return String::new() };
    let (action, pending) = super::hosted_action(endpoint.map(|e| format!("{e}/{name}")));
    let next = html_escape(next.as_deref().unwrap_or(""));
    let label = form.button.as_deref().filter(|b| !b.is_empty()).map(html_escape).unwrap_or_else(|| t(lang, "form_send").to_string());
    let fields = form.fields.iter().map(|f| render_field(name, f, lang)).collect::<Vec<_>>().join("\n");
    let keys: Vec<(&str, &str)> = REFUSAL_COPY
        .iter()
        .copied()
        .chain([("invalid", "form_invalid"), ("rate_limited", "form_rate_limited"), ("unknown_form", "form_unknown"), ("network", "form_network")])
        .collect();
    let copy = copy_block(lang, &keys);
    format!(
        r#"<div class="moss-form" data-state="idle"{pending}>
<form method="post" action="{action}" data-moss-form="{name}" data-next="{next}">
{fields}
  <input type="hidden" name="_next" value="{next}">
{button}
  <p class="moss-form__status" id="{name}-status" aria-live="polite"></p>
{copy}
</form>
</div>"#,
        action = html_escape(&action),
        button = button_slot(&label),
    )
}

/// The submit button every form ends with: its label, the spinner while the
/// post waits and the check once it is sent.
pub(super) fn button_slot(label: &str) -> String {
    format!(
        r#"  <span class="moss-btn-slot">
    <button type="submit" class="moss-btn">
      <span class="moss-btn__label">{label}</span>
      <span class="moss-btn__spinner" aria-hidden="true"></span>
      <span class="moss-btn__check" aria-hidden="true">{CHECK_SVG}</span>
    </button>
  </span>"#
    )
}

/// The words every form's refused press can show: a field's reason and the "still to fill in" line.
const REFUSAL_COPY: &[(&str, &str)] = &[
    ("required", "form_required"),
    ("format", "form_format"),
    ("email", "form_email"),
    ("pick_one", "form_pick_one"),
    ("left", "form_left"),
    ("sep", "name_separator"),
];

/// [`REFUSAL_COPY`] as a form's hidden words.
pub(crate) fn refusal_copy(lang: Language) -> String {
    copy_block(lang, REFUSAL_COPY)
}

/// The hidden words the form script shows, one `data-copy` span per `(key, i18n key)`.
pub(crate) fn copy_block(lang: Language, keys: &[(&str, &str)]) -> String {
    let spans = keys.iter().map(|(k, key)| format!(r#"<span data-copy="{k}">{}</span>"#, t(lang, key))).collect::<String>();
    format!("  <div hidden>{spans}</div>")
}

#[cfg(test)]
#[path = "forms_tests.rs"]
mod tests;
