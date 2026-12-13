//! The `[site]` keys the build reads, one entry each, the one set of every
//! checked config key, and the check that names the keys it does not read.
//! `moss describe` prints the `[site]` table too, and the drift test in
//! `cli::describe` fails when a key is read in code and missing here.

use moss_core::contract::describe::SiteSettingInfo;

use crate::infra::edit_distance::levenshtein;

/// Every config key the build checks, as `<table>.<key>`: the one set the
/// unknown-key reports read, and the one the released-contract name lock
/// records. Tables with no known-key check (`[channels.*]`, `[services]`, ...)
/// are not in it.
pub fn config_keys() -> impl Iterator<Item = String> {
    let site = SITE_SETTINGS.iter().map(|s| s.name);
    [("site", site.collect::<Vec<_>>()), ("fields.*", moss_core::fields::config::FIELD_KEYS.to_vec()), ("map.layers.*", super::map_layers::KEYS.to_vec()), ("forms.*", super::forms::KEYS.to_vec())]
        .into_iter()
        .flat_map(|(table, keys)| keys.into_iter().map(move |k| format!("{table}.{k}")))
}

/// `[site]` table in `.moss/config.toml` — one entry per key the build reads
/// through `site_bool` / `site_str`. The drift test in `cli::describe` fails when
/// a key is read in code and missing here.
pub const SITE_SETTINGS: &[SiteSettingInfo] = &[
    SiteSettingInfo {
        name: "ai_answers",
        r#type: "bool",
        default: None,
        description: "Whether AI assistants may read pages to answer a person's question. false asks them not to in robots.txt and stops publishing llms.txt. Unset follows `ai_policy`.",
    },
    SiteSettingInfo {
        name: "ai_policy",
        r#type: "string",
        default: Some("standard"),
        description: "A name for a state of the three switches: \"standard\" (search engines and AI answers allowed, AI training asked not to), \"unrestricted\" (all allowed) or \"restricted\" (all asked not to). A site that sets none of `search_engines`, `ai_answers` and `ai_training` keeps the robots.txt this name has always written; \"restricted\" also stops llms.txt.",
    },
    SiteSettingInfo {
        name: "ai_training",
        r#type: "bool",
        default: None,
        description: "Whether AI companies may train models on the site. false asks the known training crawlers not to in robots.txt, adds `noai, noimageai` to every page and reserves text-and-data mining in /.well-known/tdmrep.json. Unset follows `ai_policy`.",
    },
    SiteSettingInfo {
        name: "archival",
        r#type: "bool",
        default: Some("false"),
        description: "Publish a dated, citable copy: every page shows its edition line and a citation, and the source files travel with the site.",
    },
    SiteSettingInfo {
        name: "atproto_did",
        r#type: "string",
        default: None,
        description: "The account identifier (`did:plc:…` or `did:web:…`) that lets the site's domain serve as a Bluesky handle. The build writes it to `.well-known/atproto-did`.",
    },
    SiteSettingInfo {
        name: "author",
        r#type: "string",
        default: None,
        description: "The edition's maker, named in a page's citation when the page has no author of its own.",
    },
    SiteSettingInfo {
        name: "children_count",
        r#type: "string",
        default: None,
        description: "What every listing's folder cards, and term cards whose kind sets no `count`, say they count, as a listing page's own `children_count:` takes it: text with {n} for the number and an optional singular form first, split by |, a table of text per language, or false to hide the count. A page's own `children_count:` overrides it.",
    },
    SiteSettingInfo {
        name: "block_width",
        r#type: "string",
        default: None,
        description: "The width every top-level grid and fenced-div band takes when it has no width word of its own: \"body\", \"wide\", \"page\" or \"screen\". The text column and its margin notes stay as they are. A page's own `block_width:` overrides it.",
    },
    SiteSettingInfo {
        name: "colophon",
        r#type: "bool",
        default: Some("true"),
        description: "Show moss's one-line colophon as the footer's last line; false leaves it out of every page.",
    },
    SiteSettingInfo {
        name: "color_scheme",
        r#type: "string",
        default: Some("auto"),
        description: "Colour scheme: \"auto\" follows the reader's saved choice or OS preference; \"light\" and \"dark\" fix the palette and omit the theme toggle, keeping search and language controls.",
    },
    SiteSettingInfo {
        name: "comments",
        r#type: "bool",
        default: None,
        description: "false hides comments on every page; true shows them on pages that do not set `comments:` themselves. Unset follows each page's plugin default.",
    },
    SiteSettingInfo {
        name: "content_width",
        r#type: "string",
        default: None,
        description: "Width preset of the reading column, \"wide\", \"full\", or \"screen\" (the full column with `block_width = \"screen\"`). A page's own `content_width:` overrides it.",
    },
    SiteSettingInfo {
        name: "credit",
        r#type: "string",
        default: None,
        description: "The site's own one-line credit, inline Markdown, shown before moss's mark in the colophon: `Designed by [Example Studio](https://example.org) · (mark)`. Not shown when `colophon` is false.",
    },
    SiteSettingInfo {
        name: "date_style",
        r#type: "string",
        default: Some(moss_core::i18n::dates::DateStyle::VALUES[0]),
        description: "How cards and listing rows write a full date. \"written\" shows the month (Dec 2026); \"written-day\" keeps the day, as the page's own date line writes it (Dec 3, 2026). A month or a year date shows as written either way, and `datetime` attributes and feeds do not change.",
    },
    SiteSettingInfo {
        name: "embeddable_on",
        r#type: "string[]",
        default: None,
        description: "Other sites that may show this one in an `<iframe>`, as origins, e.g. `[\"https://example.org\"]`; at most 10. Sent with each publish to mosspub.com hosting, which otherwise lets only the site itself frame its pages. A value that is not a list of origins stops the publish.",
    },
    SiteSettingInfo {
        name: "floating_nav",
        r#type: "bool",
        default: Some("false"),
        description: "Let readers move around the site from a page's path (`breadcrumb: true` on the home page): pressing a folder's word opens the folder's pages, and the path comes back as a bar on scroll-up, on every page that has one. Where the page's sections are worth listing (at least two, each holding 80 words of paragraphs, quotes or list items) the bar also opens them, and on wide screens they stand in the left margin. `contents: pictures` brings both on its own page without this.",
    },
    SiteSettingInfo {
        name: "hard_line_breaks",
        r#type: "bool",
        default: Some("true"),
        description: "A single line break in Markdown renders as a line break, as in Obsidian. false restores CommonMark's soft wrap.",
    },
    SiteSettingInfo {
        name: "heading_anchors",
        r#type: "bool",
        default: Some("true"),
        description: "`false` leaves the permalink mark off every heading on every page. By default every section heading carries it; a `:::grid` cell's heading only when its id is named (`### Setup {#setup}`). Heading ids are written either way.",
    },
    SiteSettingInfo {
        name: "header",
        r#type: "string",
        default: Some("brand"),
        description: "Header layout: \"brand\" shows the site name first; \"nav\" shows the link list first, opening with a Home link.",
    },
    SiteSettingInfo {
        name: "header_scroll",
        r#type: "string",
        default: Some("static"),
        description: "Whether the whole header stays at the top while the reader scrolls: \"static\" scrolls away with the page; \"sticky\" stays. For a header that returns as a row on scroll up, set `floating_nav = true`. Ignored when `header` is \"none\".",
    },
    SiteSettingInfo {
        name: "implicit_figure",
        r#type: "bool",
        default: Some("true"),
        description: "A paragraph holding only an image becomes a figure, as in Pandoc. false keeps it a plain paragraph.",
    },
    SiteSettingInfo {
        name: "lang",
        r#type: "string",
        default: None,
        description: "Language of the default edition, published at `/`. Unset, it is detected from the pages.",
    },
    SiteSettingInfo {
        name: "license",
        r#type: "string",
        default: None,
        description: "The licence of the edition, stated on every page of an archival copy and in its source README.",
    },
    SiteSettingInfo {
        name: "selection_tools",
        r#type: "bool",
        default: Some("false"),
        description: "When a reader selects text, offer Share (a picture of the passage with the page's QR code) and Copy (the passage with its source). false ships neither, and no QR codes.",
    },
    SiteSettingInfo {
        name: "link_preview",
        r#type: "bool",
        default: Some("true"),
        description: "Show a preview popup when a reader hovers a link. false ships no preview script.",
    },
    SiteSettingInfo {
        name: "locator",
        r#type: "string",
        default: Some("none"),
        description: "Small locator map after each place line: \"align-right\", or \"none\" to leave it off.",
    },
    SiteSettingInfo {
        name: "markdown",
        r#type: "bool",
        default: None,
        description: "Whether each listed page is also published as plain markdown, `index.md` beside its `index.html`, named in the page's head. Unset, it is on when the site allows both search engines and AI answers. A page that is unlisted, a draft or out of search by itself never has one.",
    },
    SiteSettingInfo {
        name: "math",
        r#type: "bool",
        default: Some("true"),
        description: "Typeset math in pages. false turns math rendering off.",
    },
    SiteSettingInfo {
        name: "me",
        r#type: "string[]",
        default: None,
        description: "Profile addresses on other sites, e.g. `[\"https://social.example/@ana\"]`. Each is written as `<link rel=\"me\">` in the head of every page but media and notebook viewer pages, which is how Mastodon marks the site as verified on that profile. http and https only.",
    },
    SiteSettingInfo {
        name: "rss_footer",
        r#type: "bool",
        default: Some("false"),
        description: "Show a link to the RSS feed in the footer, when the site has a feed. Unset is off.",
    },
    SiteSettingInfo {
        name: "search",
        r#type: "bool",
        default: Some("false"),
        description: "Build the client-side search index and show the search button.",
    },
    SiteSettingInfo {
        name: "search_engines",
        r#type: "bool",
        default: None,
        description: "Whether search engines may list the site. false adds `noindex` to every page (search engines stay free to read pages, so they see it), asks AI search crawlers not to in robots.txt and drops its Sitemap line. Unset follows `ai_policy`.",
    },
    SiteSettingInfo {
        name: "sections",
        r#type: "bool",
        default: Some("false"),
        description: "true wraps each `##` heading of every page, and what follows it up to the next, in a `<section>` as wide as the window, its text in the column, for a theme to style with `article > section`. A page's own `sections:` overrides it.",
    },
    SiteSettingInfo {
        name: "series_position",
        r#type: "bool",
        default: Some("true"),
        description: "Show where a page sits in its series (\"2 of 4\") under previous and next. false leaves the arrows and the series link.",
    },
    SiteSettingInfo {
        name: "share_cover",
        r#type: "string",
        default: Some("auto"),
        description: "Which picture a page's link preview shows when its cover is not landscape. \"auto\" shares a landscape cover as it is and a portrait or square one inside moss's generated card. \"as-is\" shares a page's own cover, or its first usable body picture, whatever its shape; only a page with no picture gets the generated card. Any other value stops the build.",
    },
    SiteSettingInfo {
        name: "sharing_cards",
        r#type: "bool",
        default: Some("true"),
        description: "Draw a card for the link preview of a page with no picture, and of one whose cover is not landscape. false draws no card: a page with a picture shares it whatever its shape, a page with none shares no picture, and the next publish removes the cards already online.",
    },
    SiteSettingInfo {
        name: "typesetting",
        r#type: "string",
        default: None,
        description: "\"vertical\" sets the text in vertical columns, for CJK sites. Unset is horizontal.",
    },
    SiteSettingInfo {
        name: "url",
        r#type: "string",
        default: None,
        description: "The address the site is published at, path included when it is served under one: \"https://example.org/\" or \"https://example.edu/~alice/\". Canonical links, feeds and the sitemap start with it, and every link the site makes is put under its path. Replaces `domain`, which is still read when `url` is absent.",
    },
];

/// The known key `key` most likely meant: the closest one within a limit that
/// grows with the key's length, so a short key cannot match a different short key.
pub(crate) fn nearest_known_key<'a>(key: &str, known: &[&'a str]) -> Option<&'a str> {
    let limit = (key.len() / 3).max(1);
    known
        .iter()
        .map(|k| (levenshtein(key, k), *k))
        .min()
        .filter(|(d, _)| *d <= limit)
        .map(|(_, k)| k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_within_the_limit_names_its_known_key() {
        // Six bytes allow two edits; "langxx" is two from "lang".
        assert_eq!(nearest_known_key("langxx", &["lang"]), Some("lang"));
    }

    #[test]
    fn a_key_one_edit_past_the_limit_names_nothing() {
        // Seven bytes allow two edits; "langxxx" is three from "lang".
        assert_eq!(nearest_known_key("langxxx", &["lang"]), None);
    }

    #[test]
    fn a_short_key_needs_an_exact_or_one_edit_match() {
        assert_eq!(nearest_known_key("map", &["math", "lang"]), None);
        assert_eq!(nearest_known_key("mat", &["math", "lang"]), Some("math"));
    }

    #[test]
    fn date_style_describes_every_value_it_takes() {
        let entry = SITE_SETTINGS.iter().find(|s| s.name == "date_style").unwrap();
        for value in moss_core::i18n::dates::DateStyle::VALUES {
            assert!(entry.description.contains(&format!("\"{value}\"")), "describe omits {value}");
        }
    }
}
