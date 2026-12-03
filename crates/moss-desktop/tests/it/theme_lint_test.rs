use moss::build::theme_lint::lint_theme_css;

#[test]
fn warns_on_pre_v1_class_reference() {
    // moss-card-grid is a known-Retired class.
    let css = r#"
        .moss-card-grid { background: red; }
        .moss-cards[data-layout="grid"] { background: blue; }
    "#;
    let warnings = lint_theme_css(css, Default::default());
    assert!(!warnings.is_empty(), "expected warning for retired class");
    assert!(
        warnings.iter().any(|w| w.contains("moss-card-grid")),
        "warning should mention moss-card-grid: {:?}",
        warnings
    );
}

#[test]
fn does_not_warn_on_pre_v1_class_inside_comment() {
    let css = r#"
        /* migrated from .moss-card-grid */
        .moss-cards[data-layout="grid"] { background: blue; }
    "#;
    let warnings = lint_theme_css(css, Default::default());
    assert!(warnings.is_empty(), "comments should not trigger warnings, got: {:?}", warnings);
}

/// The retired-class scan matches whole class names only: `.moss-card-grid-overlay`
/// is a different class, not a use of the retired `.moss-card-grid`.
///
/// This asserts the absence of the *pre-v1* warning specifically, not the absence
/// of all warnings. Since the lint also checks class names against the component
/// contract, this fixture does now warn — as an unknown class, which it genuinely
/// is (the real ones are `-cover`, `-content`, `-kicker`, `-title`, `-meta`).
/// That is a separate, correct check; asserting `warnings.is_empty()` here would
/// silently couple this boundary test to the unrelated question of which classes
/// happen to exist, and would break again the next time one is added.
#[test]
fn retired_scan_does_not_match_a_longer_class_by_substring() {
    let css = r#".moss-card-grid-overlay { background: blue; }"#;
    let warnings = lint_theme_css(css, Default::default());
    assert!(
        !warnings.iter().any(|w| w.contains("pre-v1")),
        "a longer class must not trip the retired-class scan: {:?}",
        warnings
    );
}

#[test]
fn clean_v1_theme_produces_no_warnings() {
    let css = r#"
        .moss-cards[data-layout="grid"] { padding: 1rem; }
        .moss-card { background: white; }
        .callout[data-type="note"] { color: blue; }
    "#;
    let warnings = lint_theme_css(css, Default::default());
    assert!(warnings.is_empty(), "v1 theme should produce no warnings, got: {:?}", warnings);
}
