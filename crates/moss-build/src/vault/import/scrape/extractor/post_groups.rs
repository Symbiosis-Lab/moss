//! The groups of post cards on a home page, and which of them is the site's
//! feed: the newest posts in date order, which moss can list itself. Every
//! other group is someone's choice of posts, and stays.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use ego_tree::NodeId;
use scraper::{ElementRef, Html};
use url::Url;

use super::{card_links, link_around, page_on_site, CONTENT_WITHOUT_TEXT, HEADING, LINK, POST_CARD};
use crate::vault::import::scrape::design::norm_url;

#[derive(Debug, Default)]
pub(in crate::vault::import::scrape) struct PostCard {
    pub node: Option<NodeId>,
    pub title: String,
    /// Where the card may lead, as [`card_links`] reads it.
    pub links: Vec<String>,
}

/// Cards with nothing between them.
#[derive(Debug, Default)]
pub(in crate::vault::import::scrape) struct PostGroup {
    pub cards: Vec<PostCard>,
    /// The headings right above the cards; the page's own title is none.
    pub headings: Vec<NodeId>,
    /// Where its headings and the links beside it lead ("View all").
    pub leads_to: Vec<String>,
    /// Whether the page goes on after the cards.
    pub followed: bool,
}

/// Every group of cards in the page's content, in order. A heading or any
/// other content ends a group; a link right after it is the group's own.
pub(in crate::vault::import::scrape) fn read(doc: &Html, base: &Url) -> Vec<PostGroup> {
    let target = |a: ElementRef| page_on_site(a, base).map(|url| url.to_string());
    let mut groups: Vec<PostGroup> = Vec::new();
    // What stands above the cards to come, and whether the last group is still open.
    let mut above = PostGroup::default();
    let (mut open, mut beside) = (false, false);
    for node in doc.root_element().descendants() {
        let inside = |sel: &scraper::Selector| node.ancestors().filter_map(ElementRef::wrap).any(|el| sel.matches(&el));
        if inside(&POST_CARD) || inside(&HEADING) { continue; }
        let element = ElementRef::wrap(node);
        if let Some(card) = element.filter(|el| POST_CARD.matches(el)) {
            if !open { groups.push(std::mem::take(&mut above)); }
            (open, beside) = (true, true);
            let title = card.select(&HEADING).next().map(|h| h.text().collect::<String>()).unwrap_or_default();
            let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
            if let Some(group) = groups.last_mut() {
                group.cards.push(PostCard { node: Some(card.id()), title, links: card_links(card, base) });
            }
            continue;
        }
        let heading = element.filter(|el| HEADING.matches(el));
        let text = node.value().as_text().is_some_and(|t| !t.trim().is_empty());
        if heading.is_none() && !text && !element.is_some_and(|el| CONTENT_WITHOUT_TEXT.matches(&el)) { continue; }
        if let Some(group) = groups.last_mut() { group.followed = true; }
        open = false;
        let link = link_around(node).and_then(target);
        if let Some(heading) = heading {
            beside = false;
            if heading.value().name() == "h1" { above = PostGroup::default(); continue; }
            above.headings.push(heading.id());
            above.leads_to.extend(link.into_iter().chain(heading.select(&LINK).filter_map(target)));
        } else if let Some(link) = link {
            match groups.last_mut().filter(|_| beside) {
                Some(group) => group.leads_to.push(link),
                None => above.leads_to.push(link),
            }
        } else {
            beside = false;
            above = PostGroup::default();
        }
    }
    groups
}

/// The groups that together are the feed: the longest run of two or more
/// posts whose dates never rise and that leaves out no post newer than its
/// last. A group that leads to one of `archives` is a topic. A group with
/// cards over it joins them when those have no heading of their own, as a lead
/// post has none. `posts` holds each post's day; both are keyed by [`norm_url`].
pub(in crate::vault::import::scrape) fn feed(groups: &[PostGroup], posts: &HashMap<String, String>, archives: &HashSet<String>) -> Option<Range<usize>> {
    let post_of = |card: &PostCard| card.links.iter().filter_map(|link| norm_url(link)).find(|key| posts.contains_key(key));
    let topic = |group: &PostGroup| group.leads_to.iter().filter_map(|link| norm_url(link)).any(|key| archives.contains(&key));
    let mut best: Option<(usize, Range<usize>)> = None;
    for first in 0..groups.len() {
        let mut shown: HashSet<String> = HashSet::new();
        let mut last: Option<&String> = None;
        'run: for (at, group) in groups.iter().enumerate().skip(first) {
            if topic(group) || (at > first && !groups[first].headings.is_empty()) { break; }
            for card in &group.cards {
                let Some(key) = post_of(card) else { break 'run };
                let day = &posts[&key];
                if last.is_some_and(|last| day > last) { break 'run; }
                last = Some(day);
                shown.insert(key);
            }
            let Some(last) = last else { break };
            let newer_left_out = posts.iter().any(|(key, day)| day > last && !shown.contains(key));
            if shown.len() > 1 && !newer_left_out && best.as_ref().is_none_or(|(most, _)| shown.len() > *most) {
                best = Some((shown.len(), first..at + 1));
            }
        }
    }
    best.map(|(_, run)| run)
}

#[cfg(test)]
#[path = "post_groups_tests.rs"]
mod tests;
