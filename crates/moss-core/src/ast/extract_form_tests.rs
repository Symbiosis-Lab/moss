use super::*;

const BOOKING: &str = "\
- Your name * {autocomplete=name}
- Email * {type=email}
- Phone {type=tel}
- Session * {type=radio}
  - Portrait
  - Family
  - Headshots
- Preferred day {type=date}
- Anything we should know {type=textarea}
  Who is coming, and any ideas for the session.
- Send me the studio's newsletter {type=checkbox}
";

fn booking() -> (FormShortcode, Vec<String>) {
    parse_form(false, "{#booking next=/booking/received/ button=\"Ask for a date\"}", BOOKING)
}

#[test]
fn the_form_is_named_by_its_id_and_carries_next_and_button() {
    let (form, problems) = booking();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(form.action, FormAction::Entry { name: Some("booking".into()), next: Some("/booking/received/".into()) });
    assert_eq!(form.button.as_deref(), Some("Ask for a date"));
    assert_eq!(form.fields.len(), 7);
}

#[test]
fn a_label_gives_the_name_and_a_trailing_star_the_required_flag_without_showing_the_star() {
    let (form, _) = booking();
    let f = &form.fields[0];
    assert_eq!((f.label.as_str(), f.name.as_str(), f.required), ("Your name", "your_name", true));
    assert_eq!(f.kind, FieldKind::Text);
    assert_eq!(f.autocomplete.as_deref(), Some("name"));
    let phone = &form.fields[2];
    assert_eq!((phone.label.as_str(), phone.required, phone.kind), ("Phone", false, FieldKind::Tel));
}

#[test]
fn a_label_keeps_its_umlauts_in_the_name_and_its_ascii_name_is_the_one_it_had() {
    let (form, problems) = parse_form(false, "{#a next=/a/}", "- E-Mail für Rückfragen {type=email}\n- Straße\n");
    assert!(problems.is_empty(), "{problems:?}");
    let names: Vec<&str> = form.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["e_mail_für_rückfragen", "straße"]);
    assert_eq!(ascii_field_name(names[0]), "e_mail_f_r_r_ckfragen");
    assert_eq!(ascii_field_name("your_name"), "your_name");
}

#[test]
fn email_and_tel_fields_carry_the_matching_autocomplete_token() {
    let (form, _) = booking();
    assert_eq!(form.fields[1].autocomplete.as_deref(), Some("email"));
    assert_eq!(form.fields[2].autocomplete.as_deref(), Some("tel"));
}

#[test]
fn a_nested_list_gives_the_choices() {
    let (form, _) = booking();
    let session = &form.fields[3];
    assert_eq!(session.kind, FieldKind::Radio);
    assert_eq!(session.choices, ["Portrait", "Family", "Headshots"]);
    assert!(session.required);
    assert_eq!(session.help, None, "a nested list is the choices, never help text");
}

#[test]
fn a_paragraph_continuing_the_item_is_its_help_text() {
    let (form, _) = booking();
    assert_eq!(form.fields[5].help.as_deref(), Some("Who is coming, and any ideas for the session."));
    assert_eq!(form.fields[5].kind, FieldKind::Textarea);
    let (loose, _) = parse_form(false, "{#a next=/a/}", "- Note {type=textarea}\n\n  First line.\n\n  Second line.\n");
    assert_eq!(loose.fields[0].help.as_deref(), Some("First line.\n\nSecond line."));
}

#[test]
fn a_checkbox_with_no_nested_list_is_one_box_and_with_one_is_a_group() {
    let (form, problems) = booking();
    assert!(problems.is_empty());
    assert_eq!(form.fields[6].kind, FieldKind::Checkbox);
    assert!(form.fields[6].choices.is_empty());
    assert_eq!(form.fields[6].label, "Send me the studio's newsletter");
    let (group, _) = parse_form(false, "{#a next=/a/}", "- Interests {type=checkbox}\n  - Print\n  - Web\n");
    assert_eq!(group.fields[0].choices, ["Print", "Web"]);
}

#[test]
fn name_sets_the_field_name_and_a_label_without_latin_letters_is_its_own_key() {
    let (form, problems) = parse_form(false, "{#a next=/a/}", "- 姓名 * {name=full_name}\n- 电话\n- 你 好\n");
    assert_eq!(form.fields[0].name, "full_name");
    assert_eq!(form.fields[1].name, "电话");
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("你 好") && problems[0].contains("name="), "{problems:?}");
}

#[test]
fn task_list_choices_make_a_pick_several_group() {
    let (form, problems) = parse_form(false, "{#a next=/a/}", "- 從何處得知 *\n  - [ ] 朋友\n  - [ ] 活動\n");
    assert!(problems.is_empty(), "{problems:?}");
    let f = &form.fields[0];
    assert_eq!((f.kind, f.name.as_str(), f.required), (FieldKind::Checkbox, "從何處得知", true));
    assert_eq!(f.choices, ["朋友", "活動"]);
}

#[test]
fn a_one_line_item_under_a_choice_is_its_box() {
    let (form, problems) = parse_form(false, "{#a next=/a/}", "- Where *\n  - [ ] A friend\n  - [ ] Other\n    - Where else\n");
    assert!(problems.is_empty(), "{problems:?}");
    let f = &form.fields[0];
    assert_eq!(f.choices, ["A friend", "Other"]);
    assert_eq!(f.other, Some(OtherBox { choice: 1, label: "Where else".into(), name: "where_other".into() }));
}

#[test]
fn a_second_box_in_one_group_is_a_problem_and_the_first_is_kept() {
    let body = "- Where\n  - [ ] A friend\n    - Who\n  - [ ] Other\n    - Where else\n";
    let (form, problems) = parse_form(false, "{#a next=/a/}", body);
    assert_eq!(form.fields[0].other.as_ref().map(|o| o.label.as_str()), Some("Who"));
    assert!(problems.len() == 1 && problems[0].contains("second box") && problems[0].contains("Other"), "{problems:?}");
}

#[test]
fn a_box_whose_name_another_field_has_is_a_problem() {
    let body = "- Where\n  - [ ] A friend\n  - [ ] Other\n    - Where else\n- Note {name=where_other}\n";
    let (form, problems) = parse_form(false, "{#a next=/a/}", body);
    assert_eq!(form.fields[0].other, None);
    assert!(problems.len() == 1 && problems[0].contains("`where_other`"), "{problems:?}");
}

#[test]
fn a_select_takes_no_box() {
    let (form, _) = parse_form(false, "{#a next=/a/}", "- Size {type=select}\n  - S\n  - M\n    - Note\n");
    assert_eq!(form.fields[0].other, None);
}

#[test]
fn chinese_help_paragraphs_and_choices_are_read_whole() {
    let body = "- 您的姓名 * {name=full_name}\n  请写全名。\n\n  我们只用它回信。\n- 课程 * {type=radio name=course}\n  - 肖像\n  - 家庭\n";
    let (form, problems) = parse_form(false, "{#a next=/a/}", body);
    assert!(problems.is_empty(), "{problems:?}");
    let name = &form.fields[0];
    assert_eq!((name.label.as_str(), name.name.as_str(), name.required), ("您的姓名", "full_name", true));
    assert_eq!(name.help.as_deref(), Some("请写全名。\n\n我们只用它回信。"));
    let course = &form.fields[1];
    assert_eq!((course.kind, course.choices.as_slice()), (FieldKind::Radio, ["肖像".to_string(), "家庭".to_string()].as_slice()));
}

#[test]
fn each_build_problem_is_named() {
    let cases: &[(&str, &str, &str)] = &[
        ("{next=/a/}", "- A\n", "#"),
        ("{#Bad_Name next=/a/}", "- A\n", "Bad_Name"),
        ("{#a next=/a/}", "- A\n- A\n", "twice"),
        ("{#a next=/a/}", "- A {type=banana}\n", "banana"),
        ("{#a next=/a/}", "- A {type=select}\n  - Only\n", "at least two"),
        ("{#a next=/a/}", "- A {type=radio}\n", "at least two"),
        ("{#a next=/a/}", "- A {type=text}\n  - x\n  - y\n", "choices"),
        ("{#a next=/a/}", "- A {name=_hp}\n", "reserved"),
        ("{#a next=/a/}", "- A {name=_next}\n", "reserved"),
        ("{#a next=/a/}", "- A {name=Big}\n", "Big"),
        ("{#a next=/a/}", "- 2nd guest\n", "2nd_guest"),
        ("{#a next=https://x.test/}", "- A\n", "next"),
        ("{#a next=//x.test/}", "- A\n", "next"),
        ("{#a next=thanks}", "- A\n", "next"),
        ("{#a}", "- A\n", "next"),
    ];
    for (args, body, needle) in cases {
        let (_, problems) = parse_form(false, args, body);
        assert!(problems.iter().any(|p| p.contains(needle)), "{args} {body:?} wanted {needle}: {problems:?}");
    }
}

#[test]
fn a_form_name_over_forty_characters_is_a_problem() {
    let args = format!("{{#{} next=/a/}}", "a".repeat(41));
    assert!(!parse_form(false, &args, "- A\n").1.is_empty());
}

#[test]
fn a_clean_form_has_no_problems() {
    assert!(parse_form(false, "{#a next=/a/}", "- Name *\n- Colour {type=select}\n  - Red\n  - Blue\n").1.is_empty());
}

#[test]
fn a_form_fence_parses_to_a_form_shortcode_and_its_id_is_not_ignored() {
    use crate::ast::{parse, Block, Shortcode};
    let doc = parse(&format!(":::form {{#booking next=/booking/received/}}\n{BOOKING}:::\n"));
    assert!(doc.warnings.is_empty(), "{:?}", doc.warnings);
    match &doc.blocks[..] {
        [Block::Shortcode(Shortcode::Form(f))] => {
            assert_eq!(f.entry_name(), Some("booking"));
            assert_eq!(f.fields.len(), 7);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_form_problem_is_a_build_warning() {
    use crate::ast::parse;
    let doc = parse(":::form {#booking next=/x/}\n- A {type=banana}\n:::\n");
    assert!(doc.warnings.iter().any(|w| w.contains("banana")), "{:?}", doc.warnings);
}

#[test]
fn forms_inside_a_grid_cell_are_found() {
    use crate::ast::{forms_recursive, parse};
    let doc = parse("::::grid 2\n:::form {#a next=/a/}\n- A\n:::\n+++\ntext\n::::\n");
    assert_eq!(forms_recursive(&doc).len(), 1);
    assert!(forms_recursive(&parse("plain")).is_empty());
}

#[test]
fn a_subscribe_with_questions_beside_a_form_keeps_both_kinds_apart() {
    use crate::ast::{forms_recursive, has_form_fields_recursive, has_shortcode_recursive, parse, question_subscribes_recursive, ShortcodeKind};
    let doc = parse(":::subscribe\n- Name *\n:::\n\n:::form {#meldung next=/danke/}\n- Hinweis\n:::\n\n:::subscribe\n:::\n");
    assert!(has_shortcode_recursive(&doc, ShortcodeKind::Subscribe) && has_shortcode_recursive(&doc, ShortcodeKind::Form));
    assert_eq!(forms_recursive(&doc).iter().map(|f| f.entry_name()).collect::<Vec<_>>(), [Some("meldung")]);
    assert_eq!(question_subscribes_recursive(&doc).len(), 1);
    assert!(has_form_fields_recursive(&doc));
    assert!(!has_form_fields_recursive(&parse(":::subscribe\n:::\n")));
}

#[test]
fn a_subscribe_reads_its_own_reserved_names_and_attributes() {
    let (form, problems) = parse_form(true, "{placeholder=\"a@b.c\" button=Go members=paid}", "- Next\n");
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!((form.placeholder(), form.button.as_deref()), (Some("a@b.c"), Some("Go")));
    assert_eq!(form.members(), Some(crate::frontmatter::members::Members::Paid));
    let (_, problems) = parse_form(true, "", "- Lang {name=lang}\n");
    assert_eq!(problems.len(), 1, "{problems:?}");
    let (_, problems) = parse_form(false, "{#a next=/a/}", "- Lang {name=lang}\n");
    assert!(problems.is_empty(), "`lang` is reserved only for a subscribe: {problems:?}");
}
