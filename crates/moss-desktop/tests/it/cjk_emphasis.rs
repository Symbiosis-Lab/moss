//! Regression: CJK-friendly strong emphasis through moss's shared parser.
//!
//! Reported on a published page: three
//! `**…**` spans rendered as literal `**`. Cause is CommonMark's emphasis
//! *flanking* rule — a closing `**` that sits between a CJK punctuation mark
//! (`。`/`：`/`”`) and a following CJK ideograph is not "right-flanking" (CJK
//! prose has no ASCII space there), so the span never closes.
//!
//! moss opts into pulldown-cmark's `ENABLE_CJK_FRIENDLY_EMPHASIS`
//! (pulldown-cmark#1059, implementing the `tats-u/markdown-cjk-friendly`
//! amendment to CommonMark 0.31.2) from the single [`moss_core::ast::parser_options`]
//! constructor. The extension is backward-compatible: it changes output only
//! for CJK-adjacent delimiters and is identical on every existing CommonMark
//! example, which the ASCII control below pins.
//!
//! These vectors are CJK emphasis cases, asserted at the event level so
//! the test pins `parser_options`'s behavior directly. It lives in crates/moss-desktop
//! because that is where the `cjk-friendly-emphasis` feature (hence the flag) is
//! enabled — moss-core keeps it off by default so the published crate builds
//! against crates.io pulldown.

use pulldown_cmark::{Event, Parser, Tag};

/// True when moss's shared parser recognizes a strong-emphasis span in `md`.
fn has_strong(md: &str) -> bool {
    Parser::new_ext(md, moss_core::ast::parser_options(false))
        .any(|ev| matches!(ev, Event::Start(Tag::Strong)))
}

/// True when moss's shared parser recognizes an (italic) emphasis span in `md`.
fn has_emphasis(md: &str) -> bool {
    Parser::new_ext(md, moss_core::ast::parser_options(false))
        .any(|ev| matches!(ev, Event::Start(Tag::Emphasis)))
}

#[test]
fn cjk_bold_closes_between_punctuation_and_ideograph() {
    // Closing `**` flanked by `。` (CJK full stop) then `中`.
    assert!(
        has_strong("**退潮以后露出了一片沙洲。**中间地带"),
        "full-stop → ideograph must close bold"
    );
    // Curly-quote span, `。` close then a CJK ideograph.
    assert!(
        has_strong("**\u{201c}潮汐高度\u{201d}每天都在变化之中不停。**后面"),
        "curly-quoted span must close bold"
    );
    // Colon close then ideograph.
    assert!(
        has_strong("原本一次涨潮**记录：**把它写下来"),
        "colon → ideograph must close bold"
    );
    // Single-`*` italic obeys the same flanking rule (the CHANGELOG claims it too).
    assert!(
        has_emphasis("这里*斜体。*继续"),
        "full-stop → ideograph must close italic"
    );
}

#[test]
fn ascii_bold_unaffected() {
    // Backward-compatibility guard: ordinary CommonMark strong emphasis,
    // where the CJK extension must not change anything.
    assert!(has_strong("**A sentence.** next"), "ascii sentence bold");
    assert!(has_strong("prefix **bold** suffix"), "ascii inline bold");
}
