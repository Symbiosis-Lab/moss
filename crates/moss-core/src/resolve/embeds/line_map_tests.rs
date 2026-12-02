use super::*;

#[test]
fn a_seeded_page_numbers_its_body_from_the_editors_first_line() {
    let map = LineMap::seed("---\ntitle: T\n---\nfirst\nsecond\n", None);
    assert_eq!(map.get(0).unwrap().line, 0);
    assert_eq!(map.get(3).unwrap().line, 1);
    assert_eq!(map.get(4).unwrap().line, 2);
}

#[test]
fn the_simplified_dialect_is_not_stripped_by_the_editor() {
    let map = LineMap::seed("title: T\n\nfirst\n", None);
    assert_eq!(map.get(2).unwrap().line, 3);
}

#[test]
fn rebuilt_text_remembers_each_lines_source() {
    let mut out = Rebuilt::new(0, true);
    out.push("a\nb\n", 0);
    out.push_replacement("x\ny\nz\n", 2, 1);
    out.push("c", 3);
    let (text, from) = out.finish();
    assert_eq!(text, "a\nb\nx\ny\nz\nc");
    assert_eq!(from.unwrap(), vec![0, 1, 2, 2, 2, 3]);
}

#[test]
fn untracked_text_keeps_no_bookkeeping() {
    let mut out = Rebuilt::new(0, false);
    out.push("a\nb\n", 0);
    assert!(!out.tracking());
    assert!(out.finish().1.is_none());
}
