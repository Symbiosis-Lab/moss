use super::*;
use moss_core::ast::extract_form::parse_form;

fn booking() -> FormShortcode {
    parse_form(
        false,
        "{#booking next=/booking/received/}",
        "- Your name *\n- Session * {type=radio}\n  - Portrait\n  - Family\n- Notes {type=textarea}\n  Help words.\n",
    )
    .0
}

#[test]
fn commerce_lists_fields_options_next_and_a_false_turnstile_and_every_label() {
    let v: serde_json::Value = serde_json::from_str(&json(&[booking()], serde_json::json!({}), None, None, None, &Default::default(), false)).unwrap();
    let b = &v["forms"]["booking"];
    assert_eq!(b["next"], "/booking/received/");
    assert_eq!(b["turnstile"], serde_json::Value::Bool(false));
    assert_eq!(b["fields"][0], serde_json::json!({"name": "your_name", "label": "Your name", "type": "text", "required": true}));
    assert_eq!(b["fields"][1]["label"], "Session");
    assert_eq!(b["fields"][2]["label"], "Notes");
    assert_eq!(b["fields"][1]["options"], serde_json::json!(["Portrait", "Family"]));
    assert_eq!(b["fields"][1]["type"], "radio");
    assert!(!json(&[booking()], serde_json::json!({}), None, None, None, &Default::default(), false).contains("Help words"));
    assert_eq!(json(&[], serde_json::json!({}), None, None, None, &Default::default(), false), r#"{"forms":{}}"#);
}

#[test]
fn a_site_on_moss_names_its_id_and_asks_for_the_subscribe_bot_check() {
    let v: serde_json::Value = serde_json::from_str(&json(&[], serde_json::json!({}), None, None, Some("notes"), &Default::default(), false)).unwrap();
    assert_eq!(v["site_id"], "notes");
    assert_eq!(v["subscribe"], serde_json::json!({"turnstile": true}));
    assert!(!json(&[booking()], serde_json::json!({}), None, None, None, &Default::default(), false).contains("subscribe"));
}

#[test]
fn a_repeated_form_name_is_a_problem() {
    assert!(problems(&[booking()], &HashSet::new(), None, None).is_empty());
    let dup = problems(&[booking(), booking()], &HashSet::new(), None, None);
    assert_eq!(dup.len(), 1, "{dup:?}");
    assert!(dup[0].contains("more than one") && dup[0].contains("booking"));
}

#[test]
fn forms_with_nowhere_to_post_are_a_note() {
    assert!(forms_note(&[booking()], Err(FormsOff::NoEndpoint)).unwrap().contains("[services.forms] endpoint"));
    assert!(forms_note(&[booking()], Err(FormsOff::SwitchedOff)).unwrap().contains("switched off"));
    assert_eq!(forms_note(&[booking()], Ok("https://f.example")), None);
    assert_eq!(forms_note(&[], Err(FormsOff::NoEndpoint)), None);
}

#[test]
fn a_subscribe_with_questions_is_not_a_request_form_without_an_endpoint() {
    let doc = moss_core::ast::parse(":::subscribe\n- Name *\n:::\n");
    let forms = moss_core::ast::forms_recursive(&doc);
    assert_eq!(forms_note(&forms, Err(FormsOff::NoEndpoint)), None, "{forms:?}");
}

#[test]
fn a_form_named_like_a_subscribe_edition_is_a_problem_once() {
    let scopes = HashSet::from(["booking"]);
    let shared = problems(&[booking(), booking()], &scopes, None, None);
    assert_eq!(shared.iter().filter(|p| p.contains("forms/booking.csv")).count(), 1, "{shared:?}");
    assert!(problems(&[booking()], &HashSet::from(["de"]), None, None).is_empty());
}

#[test]
fn a_booking_offer_sits_beside_the_forms() {
    let offer: BookingService = toml::from_str(
        "timezone = \"Europe/Berlin\"\ncurrency = \"eur\"\nstart_every = 30\nnotice_hours = 48\nhorizon_days = 90\n\
         open = { mon = [\"09:00-17:00\"] }\ncancel = { full_before_hours = 72, late_percent = 20 }\n\
         pages = { book = \"/reserve/\", done = \"/reserve/thanks/\", manage = \"/reserve/change/\" }\n\
         [services.intro]\nname = \"Intro call\"\nminutes = 30\nprice = 0\n",
    )
    .unwrap();
    assert!(problems(&[], &HashSet::new(), Some(&Ok(offer.clone())), None).is_empty(), "a valid offer is no problem");
    assert!(problems(&[], &HashSet::new(), Some(&Err("[services.booking]: unknown field `pagez`".into())), None)[0].contains("pagez"));
    let v: serde_json::Value = serde_json::from_str(&json(&[booking()], serde_json::json!({}), None, Some(&offer), None, &Default::default(), false)).unwrap();
    assert_eq!(v["booking"]["services"]["intro"]["minutes"], 30);
    assert_eq!(v["booking"]["open"]["mon"][0], "09:00-17:00");
    assert!(v["forms"]["booking"].is_object(), "the forms stay as they were");
    let none: serde_json::Value = serde_json::from_str(&json(&[], serde_json::json!({}), None, None, None, &Default::default(), false)).unwrap();
    assert!(none.get("booking").is_none(), "no offer, no booking key");
}

fn subscribe(scope: &str, page: &str, body: &str) -> (String, String, FormShortcode) {
    let doc = moss_core::ast::parse(&format!(":::subscribe\n{body}:::\n"));
    let sub = moss_core::ast::question_subscribes_recursive(&doc).remove(0);
    (scope.to_string(), page.to_string(), sub)
}

#[test]
fn subscribe_fields_are_keyed_by_scope_without_the_address_and_carry_other_boxes() {
    let zh = subscribe("", "subscribe", "- 電郵 * {type=email}\n- 如何稱呼您 *\n- 從何處得知 *\n  - [ ] Facebook\n  - [ ] 其他\n    - 其他來源\n");
    let en = subscribe("en", "en/subscribe", "- Name *\n");
    let (fields, problems) = subscribe_fields(&[zh, en]);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(fields["en"], serde_json::json!([{"name": "name", "label": "Name", "type": "text", "required": true}]));
    let names: Vec<_> = fields[""].as_array().unwrap().iter().map(|f| f["name"].as_str().unwrap().to_string()).collect();
    assert_eq!(names, ["如何稱呼您", "從何處得知", "從何處得知_other"]);
    assert_eq!(fields[""][1]["type"], "checkbox");
    assert_eq!(fields[""][2], serde_json::json!({"name": "從何處得知_other", "label": "其他來源", "type": "text", "required": false, "other_of": "從何處得知"}));
    let v: serde_json::Value = serde_json::from_str(&json(&[], fields.clone(), None, None, Some("notes"), &Default::default(), false)).unwrap();
    assert_eq!(v["subscribe"]["fields"], fields);
    assert_eq!(v["subscribe"]["turnstile"], true);
}

#[test]
fn two_subscribe_forms_in_one_scope_union_choices_require_only_what_both_require_and_report_a_disagreement() {
    let a = subscribe("", "a", "- Name *\n- City * {type=radio}\n  - Paris\n  - Rome\n");
    let b = subscribe("", "b", "- Name\n- City * {type=radio}\n  - Paris\n  - Oslo\n");
    let (fields, problems) = subscribe_fields(&[a, b]);
    assert_eq!(fields[""][0]["required"], false);
    assert_eq!(fields[""][1]["required"], true);
    assert_eq!(fields[""][1]["options"], serde_json::json!(["Paris", "Rome", "Oslo"]));
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("`a`") && problems[0].contains("`b`") && problems[0].contains("city"), "{problems:?}");
}

#[test]
fn a_hosted_site_publishes_its_newsletter_service_and_a_refused_one_is_a_problem() {
    let dest = destination(&Ok("sendgrid".into()), true).unwrap();
    assert_eq!(dest, serde_json::json!({"provider": "sendgrid"}));
    let v: serde_json::Value = serde_json::from_str(&json(&[], serde_json::json!({}), Some(dest), None, Some("notes"), &Default::default(), false)).unwrap();
    assert_eq!(v["subscribe"]["newsletter"], serde_json::json!({"provider": "sendgrid"}));
    assert!(destination(&Ok("sendgrid".into()), false).unwrap_err().contains("no site on moss's service"));
    let refused = problems(&[], &HashSet::new(), None, Some(&Err("[channels.email] provider \"x\" is not known".into())));
    assert!(refused[0].contains("newsletter service is left out"), "{refused:?}");
}

#[test]
fn a_form_on_a_page_with_a_rule_declares_that_rule_and_the_rest_declare_none() {
    let gates = Gates::from([("booking".to_string(), "list:applicants".to_string())]);
    let v: serde_json::Value = serde_json::from_str(&json(&[booking()], serde_json::json!({}), None, None, None, &gates, false)).unwrap();
    assert_eq!(v["forms"]["booking"]["access"], "list:applicants");
    let v: serde_json::Value = serde_json::from_str(&json(&[booking()], serde_json::json!({}), None, None, None, &Default::default(), false)).unwrap();
    assert!(v["forms"]["booking"].get("access").is_none());
}

#[test]
fn imported_channel_describes_only_an_unambiguous_hosted_audience() {
    let markup = |site, fields, audience| serde_json::from_str::<serde_json::Value>(
        &json(&[], fields, None, None, site, &Default::default(), audience)
    ).unwrap();
    let hosted = Some("notes");
    let present = default_audience(true, None, &[], &HashSet::new());
    let v = markup(hosted, serde_json::json!({}), present);
    assert_eq!(v["subscribe"]["audience"], serde_json::json!({"scope": "", "channel": "email"}));
    assert!(v["subscribe"].get("fields").is_none());
    assert!(markup(None, serde_json::json!({}), present).get("subscribe").is_none());
    let manual = serde_json::json!({"": []});
    assert_eq!(markup(hosted, manual.clone(), present)["subscribe"]["fields"], manual);
    for off in [
        default_audience(false, None, &[], &HashSet::new()),
        default_audience(true, Some(&Ok("service".to_owned())), &[], &HashSet::new()),
        default_audience(true, Some(&Err("missing".to_owned())), &[], &HashSet::new()),
        default_audience(true, None, &["en".to_owned()], &HashSet::new()),
        default_audience(true, None, &[], &HashSet::from(["fr"])),
    ] {
        assert!(markup(hosted, serde_json::json!({}), off)["subscribe"].get("audience").is_none());
    }
}
