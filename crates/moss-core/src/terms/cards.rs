//! What a term puts on a listing card: the card a term draws (how many
//! listable pages carry it, and the picture of the first of them in the order
//! the term page lists them), and the names a kind with `cards = true` credits
//! on each page's card.

use std::collections::HashMap;

use super::index::{TermIndex, TermKey};
use super::kinds::TermKind;
use crate::media::html_escape;
use crate::page::card::{TermCardFacts, EVENT_SEP};
use crate::page::site_page::SitePage;
use crate::resolve::output_url::to_pretty_url;

/// Each term's card and the index of the page that draws it: the
/// pseudo-folder for an unclaimed term, the claiming page for a claimed one.
/// `cover` is a page's listing cover; a claimed term's card takes no member's
/// picture when its page has one of its own or says `cover: false` (`opted_out`).
pub fn term_cards<P: SitePage>(
    pages: &[P],
    index: &TermIndex,
    cover: impl Fn(&P) -> Option<String>,
    opted_out: impl Fn(&P) -> bool,
) -> Vec<(usize, TermCardFacts)> {
    let mut by_path: HashMap<&str, usize> = HashMap::new();
    let mut by_pretty: HashMap<String, usize> = HashMap::new();
    for (i, page) in pages.iter().enumerate() {
        by_path.insert(page.url_path(), i);
        if page.is_listable_in("") {
            by_pretty.insert(to_pretty_url(page.url_path()), i);
        }
    }
    index
        .term_keys()
        .filter_map(|key| {
            let (target, claimed) = match index.claimed_by(key) {
                Some(url) => (*by_pretty.get(url)?, true),
                None => (*by_path.get(format!("{key}/index.html").as_str())?, false),
            };
            let mut card = term_card(key, index, pages, &by_pretty, &cover)?;
            let kind_key = TermKey::parse(key).map_or(key, |term| term.ns);
            let lang = pages[target].lang().as_bcp47_attr();
            card.count_setting = index.kinds().iter().find(|kind| kind.key == kind_key).and_then(|kind| kind.count_in(lang));
            if claimed && (cover(&pages[target]).is_some() || opted_out(&pages[target])) {
                card.cover = None;
            }
            Some((target, card))
        })
        .collect()
}

fn term_card<P: SitePage>(
    key: &str,
    index: &TermIndex,
    pages: &[P],
    by_pretty: &HashMap<String, usize>,
    cover: &impl Fn(&P) -> Option<String>,
) -> Option<TermCardFacts> {
    let mut members = std::collections::HashSet::new();
    let mut picture = None;
    for (_, urls) in index.sections(key)? {
        let mut listed: Vec<&P> = urls
            .iter()
            .filter_map(|url| by_pretty.get(url).copied())
            .map(|i| {
                members.insert(i);
                &pages[i]
            })
            .collect();
        if picture.is_none() {
            // The term page sorts each group by date whatever its axis.
            listed.sort_by(|a, b| crate::sort::cmp_date_axis(&date_key(*a), &date_key(*b), false));
            picture = listed.into_iter().find_map(cover);
        }
    }
    (!members.is_empty()).then(|| TermCardFacts { count: members.len(), cover: picture, ..Default::default() })
}

fn date_key<P: SitePage>(page: &P) -> crate::sort::DateSortKey<'_> {
    crate::sort::DateSortKey { date: page.date(), is_folder: false, label: page.label(), url_path: page.url_path(), weight: page.weight() }
}

/// The names the kinds with `cards = true` credit on the page's card, as one
/// `moss-card-credits` span; `None` when there are none.
pub fn card_credits<P: SitePage>(page: &P, kinds: &[TermKind]) -> Option<String> {
    let mut credits: Vec<String> = Vec::new();
    for kind in kinds.iter().filter(|k| k.cards) {
        for field in &kind.fields {
            let names = page.term_values(field);
            let names: Vec<&str> = names.iter().map(|n| n.trim()).filter(|n| !n.is_empty()).collect();
            if names.is_empty() {
                continue;
            }
            // A kind of one field has nothing to tell its names apart by. A
            // declared role is the site's own words, so its case is kept.
            let role = if kind.fields.len() > 1 {
                let label = super::lines::declared_role(kind, page.lang(), field)
                    .map_or_else(|| super::lines::term_role_label(kind, page.lang(), field).to_lowercase(), str::to_string);
                format!(r#"<span class="moss-credit-role">, {}</span>"#, html_escape(&label))
            } else {
                String::new()
            };
            for name in names {
                // The slug the term's own page uses, so `data-value` matches its address.
                let key = super::kinds::slugged_key(&kind.slugs, &kind.key, name);
                let slug = key.strip_prefix(kind.key.as_str()).unwrap_or(&key).trim_start_matches('/');
                credits.push(format!(
                    r#"<span class="moss-credit" data-term="{}" data-value="{}">{}{role}</span>"#,
                    html_escape(&kind.key),
                    html_escape(slug),
                    html_escape(name),
                ));
            }
        }
    }
    (!credits.is_empty()).then(|| format!(r#"<span class="moss-card-credits">{}</span>"#, credits.join(EVENT_SEP)))
}
