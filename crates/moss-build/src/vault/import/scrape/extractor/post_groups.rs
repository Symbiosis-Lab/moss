//! The groups of post cards on a home page, and which of them is the site's
//! feed: the newest posts in date order, which moss can list itself. Every
//! other group is someone's choice of posts, and stays.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::LazyLock;

use ego_tree::NodeId;
use scraper::node::Text;
use scraper::{ElementRef, Html, Node, Selector};
use url::Url;

use super::{link_around, page_on_site, CONTENT_WITHOUT_TEXT, HEADING, LINK};
use crate::vault::import::douban::escape_link_text;
use crate::vault::import::scrape::design::norm_url;

/// A post in a list: the class `post` is printed on it by Ghost and WordPress.
pub(in crate::vault::import::scrape) static POST_CARD: LazyLock<Selector> = LazyLock::new(|| Selector::parse("article.post, figure.post").expect("static selector"));

#[derive(Debug)]
pub(in crate::vault::import::scrape) struct PostCard {
    node: NodeId,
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
            let title = card_title(card);
            if let Some(group) = groups.last_mut() {
                group.cards.push(PostCard { node: card.id(), title, links: card_links(card, base) });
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

/// Where a card leads: the link on its heading, else every link it has into
/// the site, since nothing says which of those is the post.
pub(in crate::vault::import::scrape) fn card_links(card: ElementRef, base: &Url) -> Vec<String> {
    let around_or_in_heading = |a: &ElementRef| {
        a.ancestors().filter_map(ElementRef::wrap).any(|el| HEADING.matches(&el)) || a.select(&HEADING).next().is_some()
    };
    let target = |a: &ElementRef| page_on_site(*a, base).map(|url| url.to_string());
    card.select(&LINK).filter(around_or_in_heading).find_map(|a| target(&a)).map_or_else(
        || card.select(&LINK).filter_map(|a| target(&a)).collect(),
        |url| vec![url],
    )
}

/// A card's heading, else the name its link or its picture has for a reader who cannot see it.
fn card_title(card: ElementRef) -> String {
    static NAMED: LazyLock<Selector> = LazyLock::new(|| Selector::parse("a[href][aria-label], img[alt]").expect("static selector"));
    let heading = card.select(&HEADING).next().map(|h| h.text().collect::<String>());
    let named = card.select(&NAMED).map(|el| el.value().attr("aria-label").or_else(|| el.value().attr("alt")).unwrap_or_default().to_string());
    let one_line = |text: String| text.split_whitespace().collect::<Vec<_>>().join(" ");
    heading.into_iter().chain(named).map(one_line).find(|text| !text.is_empty()).unwrap_or_default()
}

/// Two runs of private-use characters that icon fonts leave alone: one marks
/// where each group's cards stood, the other each of its headings.
const MARKS: u32 = 0x800;
const PLACE: u32 = 0x10F000;
const OVER: u32 = PLACE + MARKS;

fn mark(run: u32, group: usize) -> char {
    char::from_u32(run + group as u32).expect("a private-use character")
}

/// Whether `c` stands for a part of a group of posts, and is no text.
pub(in crate::vault::import::scrape) fn is_mark(c: char) -> bool {
    (PLACE..OVER + MARKS).contains(&u32::from(c))
}

/// Extracted content without its post cards, and the groups they stood in,
/// with a mark for each group where its first card was and one in each of its
/// headings. `None` with fewer than two cards, or when a card links nowhere on
/// the site at `base`, so removing it would lose it.
pub(in crate::vault::import::scrape) fn without_feed(html: &str, base: &Url) -> Option<(String, Vec<PostGroup>)> {
    if html.contains(is_mark) { return None; }
    let mut doc = Html::parse_fragment(html);
    let groups = read(&doc, base);
    let mut cards = groups.iter().flat_map(|group| &group.cards);
    if groups.len() > MARKS as usize || cards.clone().count() < 2 || cards.any(|card| card.links.is_empty()) { return None; }
    for (at, group) in groups.iter().enumerate() {
        let text = |run| Node::Text(Text { text: mark(run, at).to_string().into() });
        let place = outside_its_list(&doc, group);
        if let Some(mut node) = doc.tree.get_mut(place) { node.insert_before(text(PLACE)); }
        for &heading in &group.headings {
            if let Some(mut node) = doc.tree.get_mut(heading) { node.prepend(text(OVER)); }
        }
    }
    detach_cards(&mut doc);
    let mut html = doc.root_element().inner_html();
    for at in 0..groups.len() {
        let place = mark(PLACE, at);
        html = html.replace(place, &format!("<p>{place}</p>"));
    }
    Some((html, groups))
}

/// The group's first card, or the outermost list around it without the
/// group's headings: a mark in the list would read as one of its items.
fn outside_its_list(doc: &Html, group: &PostGroup) -> NodeId {
    let first = group.cards[0].node;
    let holds_heading = |el: &ElementRef| el.descendants().any(|node| group.headings.contains(&node.id()));
    doc.tree.get(first).into_iter().flat_map(|node| node.ancestors()).filter_map(ElementRef::wrap)
        .filter(|el| matches!(el.value().name(), "ul" | "ol"))
        .take_while(|el| !holds_heading(el))
        .last().map_or(first, |list| list.id())
}

/// What became of a home page's groups of posts.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::vault::import::scrape) enum HomePosts {
    /// The page keeps the cards it had.
    AsItWas,
    /// Every group was a choice, and is written out as one.
    Picked,
    /// Its feed is written out too: a page in the menu is as new as those
    /// posts, and would stand in a list of them.
    Kept,
    /// The page lists its feed where that stood.
    Embedded,
    /// The page ended with its feed, so the folder's own list follows it.
    Listed(HashSet<String>),
}

pub(in crate::vault::import::scrape) fn selected(groups: &[PostGroup], posts: &HashMap<String, String>, archives: &HashSet<String>) -> Option<(Range<usize>, HashSet<String>)> {
    let run = feed(groups, posts, archives)?;
    let shown = groups[run.clone()].iter().flat_map(|group| &group.cards).map(|card| address(card, posts)).collect();
    Some((run, shown))
}

/// `note` with each group put back where its mark stands: the feed as a list
/// moss keeps up, any other group as a row of cards. `None` when a mark has no
/// line to itself, where neither could stand. `posts` and `archives` as [`feed`]
/// reads them; `in_menu` is the day of the newest page in the menu that is no post.
pub(in crate::vault::import::scrape) fn put_back(note: &str, groups: &[PostGroup], posts: &HashMap<String, String>, archives: &HashSet<String>, in_menu: Option<&str>) -> Option<(String, HomePosts)> {
    let (mut run, shown) = selected(groups, posts, archives).unwrap_or_default();
    let count = shown.len();
    let mut outcome = match groups.get(..run.end).and_then(|upto| upto.last()) {
        None => HomePosts::Picked,
        Some(last) if last.followed => HomePosts::Embedded,
        Some(_) => HomePosts::Listed(shown),
    };
    let oldest = groups[run.clone()].iter().flat_map(|group| &group.cards).filter_map(|card| posts.get(&norm_url(&address(card, posts))?)).min();
    if outcome == HomePosts::Embedded && in_menu.zip(oldest).is_some_and(|(page, post)| page >= post.as_str()) {
        (run, outcome) = (0..0, HomePosts::Kept);
    }
    let listed_at = run.clone().rev().max_by_key(|&at| groups[at].cards.len()).filter(|_| outcome == HomePosts::Embedded);
    let in_place_of = |at: usize| if Some(at) == listed_at {
        format!("![[/|depth:all,limit:{count},sort:date,style:grid]]")
    } else if run.contains(&at) {
        String::new()
    } else {
        row(&groups[at], posts)
    };
    let joined = |c: char| run.clone().skip(1).any(|at| c == mark(OVER, at));
    let mut out = String::with_capacity(note.len());
    let (mut placed, mut skip_blank) = (0, false);
    for line in note.lines() {
        if std::mem::take(&mut skip_blank) && line.trim().is_empty() {
            skip_blank = true;
            continue;
        }
        if let Some(at) = (0..groups.len()).find(|&at| line.contains(mark(PLACE, at))) {
            if line.trim_end().chars().ne([mark(PLACE, at)]) { return None; }
            placed += 1;
            let text = in_place_of(at);
            skip_blank = text.is_empty();
            if skip_blank { continue; }
            out.push_str(&text);
        } else if line.contains(joined) {
            skip_blank = true;
            continue;
        } else {
            out.extend(line.chars().filter(|c| !is_mark(*c)));
        }
        out.push('\n');
    }
    (placed == groups.len()).then_some((out, outcome))
}

/// `note` without its marks, and without the lines that held only one.
pub(in crate::vault::import::scrape) fn without_marks(note: &str) -> String {
    let is_place = |line: &&str| line.contains(is_mark) && line.chars().all(|c| is_mark(c) || c.is_whitespace());
    note.split_inclusive('\n').filter(|line| !is_place(line)).flat_map(|line| line.chars().filter(|c| !is_mark(*c))).collect()
}

/// The post a card leads to: the link that is a known post, else its first.
fn address(card: &PostCard, posts: &HashMap<String, String>) -> String {
    let known = |link: &&String| norm_url(link).is_some_and(|key| posts.contains_key(&key));
    card.links.iter().find(known).or_else(|| card.links.first()).cloned().unwrap_or_default()
}

/// A group's posts as a row of cards, which moss draws from a link alone in a cell.
fn row(group: &PostGroup, posts: &HashMap<String, String>) -> String {
    let cells: Vec<String> = group.cards.iter().map(|card| {
        let address = address(card, posts);
        let title = if card.title.is_empty() { &address } else { &card.title };
        format!("[{}]({address})", escape_link_text(title))
    }).collect();
    format!(":::grid {}\n{}\n:::", cells.len().min(3), cells.join("\n+++\n"))
}

/// The whole page without any post card, in the feed or outside it.
pub(in crate::vault::import::scrape) fn without_cards(html: &str) -> String {
    let mut doc = Html::parse_document(html);
    detach_cards(&mut doc);
    doc.html()
}

fn detach_cards(doc: &mut Html) {
    let ids: Vec<NodeId> = doc.select(&POST_CARD).map(|el| el.id()).collect();
    for id in ids {
        if let Some(mut node) = doc.tree.get_mut(id) { node.detach(); }
    }
}

#[cfg(test)]
#[path = "post_groups_tests.rs"]
mod tests;
