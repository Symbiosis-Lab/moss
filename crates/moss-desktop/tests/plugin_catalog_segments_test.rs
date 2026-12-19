//! The catalog's segment table (`views.ts`) names every contribution moss
//! reads, so a contribution added in Rust cannot leave plugins unfiled.

use std::collections::BTreeSet;

use moss_build::plugins::contributions::PluginContributes;

const VIEWS_TS: &str = include_str!("../../../apps/desktop/app/settings/sections/plugin-catalog/views.ts");

/// The text between `start` and the first `end` after it.
fn between<'a>(start: &str, end: char) -> &'a str {
    let at = VIEWS_TS.find(start).unwrap_or_else(|| panic!("views.ts has no `{start}`")) + start.len();
    let len = VIEWS_TS[at..].find(end).expect("an unclosed table");
    &VIEWS_TS[at..at + len]
}

#[test]
fn the_segment_table_names_every_contribution() {
    let filed = between("const SEGMENT_OF: Record<string, CatalogView> = {", '}')
        .lines()
        .filter_map(|line| line.split_once(':'))
        .map(|(key, _)| key.trim().to_string());
    let unfiled = between("export const NO_SEGMENT = [", ']')
        .split(',')
        .map(|name| name.trim().trim_matches('\'').to_string())
        .filter(|name| !name.is_empty());
    let named: BTreeSet<String> = filed.chain(unfiled).collect();
    let read: BTreeSet<String> = PluginContributes::every_name().into_iter().collect();
    assert_eq!(named, read, "views.ts's SEGMENT_OF and NO_SEGMENT must name exactly the contributions moss reads");
}
