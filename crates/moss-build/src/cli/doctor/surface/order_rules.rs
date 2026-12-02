//! Theme rules that style a block by where it sits among the page's blocks,
//! so that moving content changes how it looks (the predicate is the build's,
//! `build/theme_lint/order.rs`).
//!
//! The build warns only where the selector alone shows the block is a child
//! of the page body (`article.container`, `footer.container`).
//! Where a build exists this matches every rule against its pages instead:
//! a rule is a finding where the element whose position it reads is a child
//! of `article.container` or `footer.container`, or, for a `:has(> …)` that
//! reads its children, is one of them. So `ul > li:last-child`, order inside
//! one block, passes, and `article :is(p:first-of-type) + h2` is caught.

use std::path::Path;

use scraper::{ElementRef, Selector};

use super::theme_rules::{built_page, site_files, static_form, NOT_SELECTOR_BLOCKS};
use crate::build::theme_lint::order::{hits, is_page_body, Hit, Reach};
use crate::build::theme_lint::style_rules;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderRule {
    /// Site-relative path of the stylesheet.
    pub path: String,
    pub line: usize,
    /// The one selector of the rule that reads a position.
    pub selector: String,
    /// Built pages on which it reads a body block's position; `None` when
    /// the selector could not be matched.
    pub pages: Option<usize>,
    /// The selector alone shows it, as the build's warning does; kept only
    /// when there is no build to read or the selector could not be matched,
    /// since the pages decide otherwise.
    pub certain: bool,
}

impl OrderRule {
    pub fn is_finding(&self) -> bool {
        self.certain || self.pages.is_some_and(|n| n > 0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderRules {
    /// Built pages read; 0 when the site has no build, and only the certain
    /// rules are known.
    pub pages: usize,
    /// Findings and unmatched selectors, in sheet order.
    pub rules: Vec<OrderRule>,
}

/// A position-reading selector and its prefix, parsed for matching.
struct Pending {
    rule: OrderRule,
    reach: Reach,
    prefix: Option<Selector>,
}

pub fn check(sheets: &[(String, String)], site: &Path) -> OrderRules {
    let mut pending: Vec<Pending> = Vec::new();
    for (path, css) in sheets {
        for rule in style_rules(css) {
            if rule.conditions.iter().any(|c| NOT_SELECTOR_BLOCKS.iter().any(|b| c.to_ascii_lowercase().contains(b))) {
                continue;
            }
            let line = css[..rule.start].matches('\n').count() + 1;
            pending.extend(hits(&rule).into_iter().map(|hit: Hit| Pending {
                prefix: static_form(&hit.prefix()).and_then(|s| Selector::parse(&s).ok()),
                reach: hit.reach,
                rule: OrderRule { path: path.clone(), line, selector: hit.selector, pages: Some(0), certain: hit.certain },
            }));
        }
    }
    let mut pages = 0;
    for entry in site_files(site) {
        let Some(page) = built_page(&entry) else { continue };
        pages += 1;
        for p in &mut pending {
            if let (Some(prefix), Some(n)) = (&p.prefix, p.rule.pages.as_mut()) {
                *n += usize::from(page.select(prefix).any(|el| reaches_body(el, p.reach)));
            }
        }
    }
    for p in &mut pending {
        if p.prefix.is_none() {
            p.rule.pages = None;
        } else if pages > 0 {
            p.rule.certain = false;
        }
    }
    let rules = pending.into_iter().map(|p| p.rule).filter(|r| r.is_finding() || r.pages.is_none()).collect();
    OrderRules { pages, rules }
}

/// Whether the element whose position the rule reads is a body block.
fn reaches_body(el: ElementRef<'_>, reach: Reach) -> bool {
    match reach {
        Reach::Itself => el.parent().and_then(ElementRef::wrap).is_some_and(is_body),
        Reach::Children => is_body(el),
    }
}

/// `article.container` or `footer.container`, whose children are the page's blocks.
fn is_body(el: ElementRef<'_>) -> bool {
    let el = el.value();
    is_page_body(el.name(), el.classes().any(|c| c == "container"))
}

#[cfg(test)]
#[path = "order_rules_tests.rs"]
mod tests;
