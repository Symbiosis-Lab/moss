//! Boundary regression: marker-handler embed → crates/moss-desktop post-processor.
//!
//! Marker handlers (currently: notebook) emit HTML directly from the resolve
//! pipeline — `<iframe src="…?path=NB.ipynb">` for notebook embeds. That HTML
//! flows through crates/moss-desktop's `adjust_relative_paths_for_pretty_urls`, which
//! rewrites the relative URL for pretty-URL nesting and re-encodes the path.
//!
//! Bugs hide at this seam: a path encoder that corrupts query strings
//! (`?` → `%3F`) silently 404s typed HTML embeds carrying parameters. The
//! notebook test pins the round-trip so a change to either side flips a test,
//! not a production page.
//!
//! **Why no audio/video/iframe/pdf/model-viewer tests here:** those renderers
//! emit CommonMark links (`[name](moss-resolved:path)`), not HTML, so they do
//! not cross this boundary; the markdown→HTML pass converts them later.
//!
//! Lives as a Cargo integration test (`crates/moss-desktop/tests/`) rather than as
//! inline unit tests because the seam crosses two crates (moss-core
//! and this one).

use moss::build::markdown::adjust_relative_paths_for_pretty_urls;
use moss_core::content_graph::ContentGraphBuilder;

use crate::open_crate;
use open_crate::open_crate_dir;

/// Resolve a notebook embed through the marker handler and run the result
/// through the crates/moss-desktop post-processor exactly as `process_markdown_file`
/// would for a non-index page. The in-repo fixture lives in moss-build's own
/// `tests/fixtures/embed_handlers/`.
fn resolve_then_post_process_with_notebook_handler(md: &str, graph_files: &[&str]) -> String {
    let mut builder = ContentGraphBuilder::new();
    for f in graph_files {
        builder.add_file(f, "fixture");
    }
    let graph = builder.build();
    let root = open_crate_dir("moss-build").join("tests/fixtures/embed_handlers");
    let handlers = moss::build::embed_handlers::builtin_marker_handlers(root.clone(), moss::i18n::Language::En);
    let file_reader = |path: &str| std::fs::read_to_string(root.join(path)).ok();
    let result = moss_core::resolve::resolve_content_with_handlers(
        "post.md",
        md,
        &graph,
        &file_reader,
        &handlers,
    );
    adjust_relative_paths_for_pretty_urls(&result.content_markdown)
}

#[test]
fn notebook_embed_preserves_path_query() {
    // The notebook handler always emits `<iframe src="…?path=NB.ipynb">`.
    // The `?path=` is a query string — exactly the shape that the path
    // encoder used to mangle. Boundary test pins the round-trip.
    let html = resolve_then_post_process_with_notebook_handler(
        "![[minimal.ipynb]]",
        &["minimal.ipynb"],
    );
    assert!(
        html.contains("?path=minimal.ipynb"),
        "notebook query string mangled at boundary — got:\n{}",
        html
    );
    assert!(
        !html.contains("%3Fpath="),
        "`?path=` was encoded — got:\n{}",
        html
    );
}

// Audio, video, model-viewer, pdf-object, html-iframe boundary tests removed
// in the markdown emission migration — see file-level comment.
