//! Enforced shortcode-structure parity gate — BUILD side.
//!
//! Runs the shared corpus (`tests/fixtures/shortcode_structure_corpus.json`)
//! through the authoritative build parser (`moss_core::ast::parse`) and asserts
//! the extracted block structure — names + nesting + grid cell counts — matches
//! the corpus.
//!
//! Its TS twin, in the frontend editor's `cm-shortcode-corpus.test.ts`,
//! asserts the EDITOR parser (`collectShortcodeBlocks`) matches the SAME corpus.
//! Two gates, one source of truth: the editor live-view parse cannot silently
//! drift from the build (the `+++` divider / nested `::::buttons` rendering bugs)
//! without turning one of these red.

use moss_core::ast::{parse, Block, FormAction, Shortcode};
use serde::Deserialize;

#[derive(Debug, Deserialize, PartialEq, Eq)]
struct ExpectedBlock {
    name: String,
    /// Cell count — asserted for `grid` only (buttons store items, not cells, on
    /// the build side); `null` for every other block.
    #[serde(rename = "gridCells")]
    grid_cells: Option<usize>,
    children: Vec<ExpectedBlock>,
}

#[derive(Debug, Deserialize)]
struct Case {
    name: String,
    input: String,
    blocks: Vec<ExpectedBlock>,
}

#[derive(Debug, Deserialize)]
struct Corpus {
    cases: Vec<Case>,
}

fn simple(name: &str) -> ExpectedBlock {
    ExpectedBlock { name: name.into(), grid_cells: None, children: vec![] }
}

/// Structural summary (name + grid cell count + nested blocks) of a parsed block
/// list, in the SAME shape as the corpus. Nested shortcodes inside a grid cell
/// (`::::buttons` in `:::grid`) surface as `children` (the build extracts them
/// recursively into `GridShortcode.cells`).
fn summarize(blocks: &[Block]) -> Vec<ExpectedBlock> {
    let mut out = Vec::new();
    for b in blocks {
        let Block::Shortcode(sc) = b else { continue };
        let node = match sc {
            Shortcode::Grid(g) => ExpectedBlock {
                name: "grid".into(),
                grid_cells: Some(g.cells.len()),
                children: g.cells.iter().flat_map(|cell| summarize(cell)).collect(),
            },
            Shortcode::Buttons(_) => simple("buttons"),
            Shortcode::Hero(_) => simple("hero"),
            Shortcode::Gallery(_) => simple("gallery"),
            Shortcode::Recent(_) => simple("recent"),
            Shortcode::Form(f) => match f.action {
                FormAction::Subscribe { .. } => simple("subscribe"),
                FormAction::Entry { .. } => simple("form"),
            },
            Shortcode::Block(_) => simple("block"),
        };
        out.push(node);
    }
    out
}

#[test]
fn build_parse_matches_shortcode_structure_corpus() {
    let corpus: Corpus =
        serde_json::from_str(include_str!("../fixtures/shortcode_structure_corpus.json"))
            .expect("corpus JSON parses");
    assert!(!corpus.cases.is_empty(), "corpus must not be empty");
    for case in &corpus.cases {
        let doc = parse(&case.input);
        let got = summarize(&doc.blocks);
        assert_eq!(
            got, case.blocks,
            "BUILD parse structure diverged from corpus for case '{}'\ninput:\n{}",
            case.name, case.input
        );
    }
}

/// One fence line and the column count the parser reads from it (`null`: none).
#[derive(Deserialize)]
struct FenceCount {
    line: String,
    count: Option<u32>,
}

/// The count half of the editor's block options: `fenceCount` in moss-syntax reads the
/// same file, so the count the editor shows as chosen is the one the build lays out.
#[test]
fn fence_counts_are_the_counts_the_parser_reads() {
    use moss_core::ast::shortcode_extract::extract_shortcodes;
    let cases: Vec<FenceCount> =
        serde_json::from_str(include_str!("../fixtures/fence-counts.vectors.json")).expect("fence-counts vectors");
    for case in &cases {
        let source = format!("{}\na.jpg\n+++\nb.jpg\n:::\n", case.line);
        let result = extract_shortcodes(&source);
        let read = match &result.extracted.first().map(|e| &e.shortcode) {
            Some(Shortcode::Grid(g)) => Some(g.columns),
            Some(Shortcode::Gallery(g)) => g.columns,
            _ => panic!("{}: not a grid or gallery", case.line),
        };
        assert_eq!(read, case.count, "{}", case.line);
    }
    let copy = concat!(env!("CARGO_MANIFEST_DIR"), "/../../packages/moss-syntax/fixtures/fence-counts.vectors.json");
    if let Ok(text) = std::fs::read_to_string(copy) {
        assert!(
            text == include_str!("../fixtures/fence-counts.vectors.json"),
            "packages/moss-syntax/fixtures/fence-counts.vectors.json differs from the crate fixture; copy it over"
        );
    }
}
