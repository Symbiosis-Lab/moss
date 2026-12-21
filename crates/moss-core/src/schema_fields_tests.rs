use super::*;

#[test]
fn test_no_duplicate_field_names() {
    let mut seen = std::collections::HashSet::new();
    for field in BUILTIN_FIELDS {
        assert!(
            seen.insert(field.name),
            "duplicate field name '{}' in BUILTIN_FIELDS",
            field.name
        );
    }
}

#[test]
fn test_array_fields_have_items_type() {
    for field in BUILTIN_FIELDS {
        if field.field_type == FieldType::Array {
            assert!(
                field.items_type.is_some(),
                "array field '{}' must have items_type set",
                field.name
            );
        }
    }
}

#[test]
fn test_labels_propagate_to_schema() {
    let schema = crate::schema::builtin_schema();
    let depth = schema
        .frontmatter
        .fields
        .get("children_depth")
        .expect("children_depth");
    assert_eq!(depth.label.as_deref(), Some("Depth"));
}

#[test]
fn test_no_label_means_none() {
    let schema = crate::schema::builtin_schema();
    let title = schema.frontmatter.fields.get("title").expect("title");
    assert!(title.label.is_none());
}

#[test]
fn test_select_fields_have_enum_values() {
    for field in BUILTIN_FIELDS {
        if field.widget == Widget::Select && !field.skip_schema {
            assert!(
                field.enum_values.is_some(),
                "select widget field '{}' should have enum_values",
                field.name
            );
        }
    }
}

#[test]
fn test_all_non_skip_fields_have_a_group() {
    for field in BUILTIN_FIELDS {
        if !field.skip_schema {
            assert!(
                !field.group.is_empty(),
                "field '{}' has skip_schema=false but no group",
                field.name
            );
        }
    }
}

#[test]
fn test_groups_are_valid_scope_groups() {
    const VALID: &[&str] = &["This Page", "Event", "Child Pages", "Child Styles", "Whole Site"];
    for field in BUILTIN_FIELDS {
        if !field.skip_schema {
            assert!(
                VALID.contains(&field.group),
                "field '{}' has unexpected group '{}'; expected one of {:?}",
                field.name,
                field.group,
                VALID
            );
        }
    }
}

#[test]
fn test_score_in_valid_range() {
    for field in BUILTIN_FIELDS {
        if !field.skip_schema {
            // score=0 is reserved for skip_schema fields; non-skip fields need a score
            assert!(
                field.score > 0,
                "non-skip field '{}' has score=0; set a score >= 1",
                field.name
            );
        }
    }
}

/// `skip_schema: true` hides a field from the editor chip bar entirely (see
/// module docs). A field with `enum_values`/a form widget looks like a
/// user-facing control, so marking one `skip_schema` is very likely a
/// miscategorization (this happened to `layout`: it shipped skip_schema
/// and was invisible in the chip bar for its whole life, caught only when
/// a user asked why it didn't show up). Fields that are genuinely
/// build-only/auto-generated/site-level must be named here explicitly, so
/// adding a new one to that set is a deliberate, reviewable change instead
/// of just placing an entry under a comment header.
const INTENTIONALLY_SKIP_SCHEMA: &[&str] = &[
    "home",
    "analytics",
    "uid",
    "cover_type",
    "children_source",
    "_from_sidebar_alias",
    "inferred",
];

#[test]
fn test_skip_schema_fields_are_on_the_allowlist() {
    for field in BUILTIN_FIELDS {
        if field.skip_schema {
            assert!(
                INTENTIONALLY_SKIP_SCHEMA.contains(&field.name),
                "field '{}' is skip_schema=true but not in INTENTIONALLY_SKIP_SCHEMA — \
                     if it's a real per-page/site control (has enum_values, a widget, a \
                     user-facing description) it should be skip_schema=false with a group \
                     instead; if it's genuinely internal, add its name to the allowlist",
                field.name
            );
        }
    }
}

#[test]
fn every_file_picker_field_declares_file_kinds() {
    // Both directions of the SSOT `asset_field_names` reads: a FilePicker
    // field must declare the extension filter its picker needs, and nothing
    // else may claim to be a file picker without one.
    for f in BUILTIN_FIELDS {
        if matches!(f.widget, Widget::FilePicker) {
            assert!(
                f.file_kinds.is_some(),
                "FilePicker field `{}` declares no file_kinds",
                f.name
            );
        }
        if f.name == "cover" {
            assert!(
                f.file_kinds.unwrap().contains(&ExtKind::Iframe),
                "cover's file_kinds must include Iframe — moss-build has rendered \
                 .html/.htm covers as CoverType::Iframe since 2026-03-09 \
                 (crates/moss-build/src/build/media/cover.rs, detect_cover_type)"
            );
        }
    }
}

#[test]
fn asset_field_names_is_exactly_cover_and_logo() {
    let names: Vec<&str> = asset_field_names().collect();
    assert_eq!(names, vec!["cover", "logo"]);
}

/// Per round-2 review R3: set equality against the exact four, not merely
/// non-empty — a wildcard match arm elsewhere (`_ => &[]`) would otherwise
/// pass as a real accessor for a name the set silently dropped.
#[test]
fn name_list_flag_is_exactly_the_five_builtin_name_list_fields() {
    let names: std::collections::HashSet<&str> =
        BUILTIN_FIELDS.iter().filter(|f| f.name_list).map(|f| f.name).collect();
    assert_eq!(names, std::collections::HashSet::from(["author", "tags", "editor", "jury", "location"]));
}

/// Same discipline as `name_list_flag_is_exactly_the_five_builtin_name_list_fields`:
/// set equality against the exact five term-claim fields, not merely
/// non-empty.
#[test]
fn term_claim_fields_is_exactly_the_five_term_claim_fields() {
    let names: std::collections::HashSet<&str> = term_claim_fields().collect();
    assert_eq!(
        names,
        std::collections::HashSet::from(["author_page", "tag_page", "editor_page", "jury_page", "place_page"])
    );
}

#[test]
fn test_event_fields_are_registered() {
    let field = |n: &str| BUILTIN_FIELDS.iter().find(|f| f.name == n).unwrap_or_else(|| panic!("{n} missing"));
    for name in ["start", "end", "timezone", "status", "tickets", "online"] {
        assert_eq!(field(name).group, "Event", "{name}");
    }
    assert_eq!(field("start").format, Some("event-time"));
    assert_eq!(field("end").format, Some("event-time"));
    assert_eq!(
        field("status").enum_values,
        Some(&["cancelled", "postponed", "moved-online", "rescheduled"][..])
    );
    assert!(field("children_group").enum_values.unwrap().contains(&"upcoming"));
}

#[test]
fn country_map_is_a_described_object_field() {
    let field = BUILTIN_FIELDS.iter().find(|f| f.name == "country_map").expect("country_map is a builtin field");
    assert_eq!(field.field_type, FieldType::Object);
    assert!(field.description.contains("levels"), "the description names the keys an author sets");
    let schema = crate::schema::builtin_schema();
    assert!(schema.frontmatter.fields.contains_key("country_map"), "moss describe lists it");
}

#[test]
fn every_typed_frontmatter_key_has_a_schema_row() {
    let schema = crate::schema::builtin_schema();
    let typed = serde_yaml::to_value(crate::frontmatter_typed::FrontMatter::default()).unwrap();
    let missing: Vec<&str> = typed
        .as_mapping()
        .unwrap()
        .keys()
        .filter_map(|k| k.as_str())
        .filter(|k| {
            !schema.frontmatter.fields.contains_key(*k)
                && !schema.frontmatter.internal_fields.iter().any(|f| f == k)
        })
        .collect();
    assert!(missing.is_empty(), "typed frontmatter keys without a BUILTIN_FIELDS row: {missing:?}");
}

#[test]
fn every_field_says_whether_a_published_source_file_keeps_it() {
    let undecided: Vec<_> = BUILTIN_FIELDS.iter().filter(|f| f.source == Source::Undecided).map(|f| f.name).collect();
    assert!(undecided.is_empty(), "decide `source` for: {undecided:?}");
}

#[test]
fn a_source_file_keeps_what_a_reader_sees_and_not_who_it_goes_to() {
    for shown in ["title", "author", "weight", "source_url", "also", "sections", "listed"] {
        assert!(shown_in_source(shown), "{shown}");
    }
    for private in ["members", "access", "syndicate", "syndicated", "cascade", "uid", "origin", "fee"] {
        assert!(!shown_in_source(private), "{private}");
    }
}
