//! Pure link classification against an injected URL index.
//! The editor implements `UrlIndex` over the inverted ArticleMap; the build
//! may implement it over page_map for the parity test. moss-core does NO I/O.

/// Classification of one link target against the deployed URL space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkClass {
    /// Matches a canonical deployed URL exactly (case-sensitive).
    Resolved { url: String },
    /// A page exists, but this link won't hit its canonical URL (case/slug).
    Mismatch { canonical: String },
    /// No page at this URL any more; the page it named lives at `canonical`.
    /// Today: a generated term page (`/authors/<slug>/`) after a real page
    /// claimed the term. A certain 404, unlike `Mismatch`.
    Moved { canonical: String },
    /// Internal reference/absolute path with no deployed page (best-effort).
    Broken,
    /// Any URI scheme or protocol-relative (`is_external`): not checked.
    External,
    /// Same-page #fragment.
    Anchor,
}

/// Whether `target` begins with a URI scheme (RFC 3986: a letter, then
/// letters, digits, `+`, `-` or `.`, then `:`). One letter is a Windows
/// drive (`C:\`), not a scheme.
pub fn has_scheme(target: &str) -> bool {
    let Some((scheme, _)) = target.split_once(':') else { return false };
    scheme.len() >= 2
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

/// Whether `target` carries a scheme the resolver writes into a link it has
/// already settled (`moss-resolved:`, `moss-newtab:`, `wikilink:`): it names
/// a page of this site.
pub fn is_resolver_sentinel(target: &str) -> bool {
    ["moss-resolved:", "moss-newtab:", "wikilink:"].iter().any(|s| target.starts_with(s))
}

/// Whether `target` points off the site: any URI scheme, or `//host`.
/// `javascript:`, `vbscript:` and a `data:` that is not an image never are,
/// so an imported page cannot carry script out as an ordinary link.
pub fn is_external(target: &str) -> bool {
    if target.starts_with("//") {
        return true;
    }
    if !has_scheme(target) {
        return false;
    }
    let (scheme, rest) = target.split_once(':').unwrap_or_default();
    match scheme.to_ascii_lowercase().as_str() {
        "javascript" | "vbscript" => false,
        "data" => rest.trim_start().get(..6).is_some_and(|m| m.eq_ignore_ascii_case("image/")),
        _ => !is_resolver_sentinel(target),
    }
}

/// Whether a picture or media source names no file of the site: any address
/// `is_external` accepts, or a `data:` URI of any type, whose bytes are inline
/// and run no script as a source.
pub fn is_off_site_source(target: &str) -> bool {
    is_external(target) || target.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("data:"))
}

pub fn classify_link(target: &str, from_source: &str, index: &dyn UrlIndex) -> LinkClass {
    // 1. Author-facing short-circuits.
    if is_external(target) {
        return LinkClass::External;
    }
    if target.starts_with('#') {
        return LinkClass::Anchor;
    }

    // An href copied from the rendered site arrives percent-encoded
    // (`/authors/%E9%A6%AC.../`); the deployed URL space is keyed by the
    // decoded form. No-op when there is no `%`.
    let decoded = crate::resolve::fuzzy_path::percent_decode_path(target);
    let path = crate::resolve::fuzzy_path::split_url_path(&decoded).0;
    if path.is_empty() {
        return LinkClass::Anchor; // pure ?query/#frag on current page
    }

    // 2. Asset-shaped (has a file extension) and not a known page → stay silent.
    let last = path.rsplit('/').next().unwrap_or(path);
    let asset_shaped = last.contains('.') && !last.ends_with('.');

    // 3. Absolute path: look up against the deployed URL space directly.
    // Note: trailing-slash differences (/research vs /research/) both Resolve — they redirect on hosts, they don't 404.
    if path.starts_with('/') {
        if index.lookup_exact(path.trim_start_matches('/')) || index.lookup_exact(path) {
            return LinkClass::Resolved { url: path.to_string() };
        }
        if let Some(canonical) = index.lookup_normalized(path) {
            return LinkClass::Mismatch { canonical };
        }
        if let Some(canonical) = index.lookup_moved(path) {
            return LinkClass::Moved { canonical };
        }
        if asset_shaped {
            return LinkClass::External; // silent
        }
        return LinkClass::Broken;
    }

    // 4. Reference (relative/bare): resolve to a canonical URL.
    if let Some(url) = index.resolve_reference_to_url(path, from_source) {
        return LinkClass::Resolved { url };
    }
    if asset_shaped {
        return LinkClass::External; // silent (relative asset the map doesn't index)
    }
    LinkClass::Broken
}

/// Backing data for classification, injected by the caller (zero-I/O in core).
pub trait UrlIndex {
    /// Case-sensitive presence of a URL path in the deployed space (host-accurate).
    /// Implementors MUST normalize `url_path` by stripping leading and trailing slashes before comparison; callers MAY pass paths with either or both.
    fn lookup_exact(&self, url_path: &str) -> bool;
    /// Case/slug-normalized match → canonical URL. MUST return Some only when the
    /// normalized bucket has exactly one member (else None — ambiguous).
    fn lookup_normalized(&self, url_path: &str) -> Option<String>;
    /// Resolve a wikilink/relative reference to its canonical URL path.
    fn resolve_reference_to_url(&self, reference: &str, from_source: &str) -> Option<String>;
    /// A URL that no longer exists because its page moved → the canonical URL
    /// it lives at now (a claimed term's generated URL → the claiming page).
    /// Consulted only after exact and normalized both miss.
    fn lookup_moved(&self, _url_path: &str) -> Option<String> {
        None
    }
}

/// A URL index that knows no address, for a resolve with no deployed URL
/// space to consult (folder markers never reach it: their path ends in `/`).
pub struct NoUrlIndex;

impl UrlIndex for NoUrlIndex {
    fn lookup_exact(&self, _url_path: &str) -> bool { false }
    fn lookup_normalized(&self, _url_path: &str) -> Option<String> { None }
    fn resolve_reference_to_url(&self, _reference: &str, _from_source: &str) -> Option<String> { None }
}

/// Cross-module test fake for `UrlIndex`. `new()` returns the empty/negative
/// result for every method; `resolving(&[..])` makes `resolve_reference_to_url`
/// return mapped URLs for the listed references (the other methods stay
/// negative). Module-level so `reference.rs` tests can import it.
#[cfg(test)]
pub(crate) struct FakeUrlIndex {
    refs: std::collections::HashMap<String, String>,
}

#[cfg(test)]
impl FakeUrlIndex {
    pub fn new() -> Self { FakeUrlIndex { refs: std::collections::HashMap::new() } }
    /// Map `reference → url` so `classify_link` returns `Resolved { url }` for
    /// each listed reference. `lookup_exact`/`lookup_normalized` stay negative.
    pub fn resolving(pairs: &[(&str, &str)]) -> Self {
        FakeUrlIndex {
            refs: pairs.iter().map(|(r, u)| (r.to_string(), u.to_string())).collect(),
        }
    }
}

#[cfg(test)]
impl UrlIndex for FakeUrlIndex {
    fn lookup_exact(&self, _url_path: &str) -> bool { false }
    fn lookup_normalized(&self, _url_path: &str) -> Option<String> { None }
    fn resolve_reference_to_url(&self, reference: &str, _from_source: &str) -> Option<String> {
        self.refs.get(reference).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linkclass_constructs() {
        assert_eq!(LinkClass::Broken, LinkClass::Broken);
    }


    // A tiny in-memory UrlIndex fixture:
    struct FakeIndex {
        exact: std::collections::HashSet<String>,
        normalized: std::collections::HashMap<String, Option<String>>, // norm_key -> Some(canonical)|None(ambiguous)
        refs: std::collections::HashMap<String, String>,               // reference -> url
    }
    impl UrlIndex for FakeIndex {
        fn lookup_exact(&self, u: &str) -> bool { self.exact.contains(u.trim_matches('/')) }
        fn lookup_normalized(&self, u: &str) -> Option<String> {
            self.normalized.get(&norm(u)).cloned().flatten()
        }
        fn resolve_reference_to_url(&self, r: &str, _from: &str) -> Option<String> {
            self.refs.get(r).cloned()
        }
    }
    fn norm(u: &str) -> String { u.trim_matches('/').to_lowercase() }

    fn idx() -> FakeIndex {
        let mut exact = std::collections::HashSet::new();
        exact.insert("research".to_string());
        let mut normalized = std::collections::HashMap::new();
        normalized.insert("research".to_string(), Some("/research/".to_string()));
        let mut refs = std::collections::HashMap::new();
        refs.insert("Research".to_string(), "/research/".to_string());
        FakeIndex { exact, normalized, refs }
    }

    #[test] fn external_passthrough() {
        assert_eq!(classify_link("https://x.com", "a.md", &idx()), LinkClass::External);
        assert_eq!(classify_link("mailto:a@b.c", "a.md", &idx()), LinkClass::External);
    }
    #[test] fn anchor_only() {
        assert_eq!(classify_link("#sec", "a.md", &idx()), LinkClass::Anchor);
    }
    #[test] fn absolute_exact_resolved() {
        assert_eq!(classify_link("/research/", "a.md", &idx()),
                   LinkClass::Resolved { url: "/research/".into() });
    }
    #[test] fn absolute_case_mismatch() { // a real site's bug
        assert_eq!(classify_link("/Research/", "a.md", &idx()),
                   LinkClass::Mismatch { canonical: "/research/".into() });
    }
    #[test] fn absolute_mismatch_keeps_fragment_out_of_lookup() {
        assert_eq!(classify_link("/Research/#theme-1", "a.md", &idx()),
                   LinkClass::Mismatch { canonical: "/research/".into() });
    }
    /// `Moved` is consulted only after exact and normalized both miss, and a
    /// default index (no `lookup_moved`) never produces it.
    /// An href copied from the rendered site is percent-encoded; the URL
    /// space is keyed by the decoded form, so the two must classify alike.
    #[test] fn percent_encoded_absolute_matches_its_decoded_page() {
        assert_eq!(classify_link("/re%73earch/", "a.md", &idx()),
                   LinkClass::Resolved { url: "/research/".into() });
        assert_eq!(classify_link("/re%73earch/", "a.md", &idx()),
                   classify_link("/research/", "a.md", &idx()));
    }

    #[test] fn absolute_moved_after_exact_and_normalized_miss() {
        struct Moved;
        impl UrlIndex for Moved {
            fn lookup_exact(&self, u: &str) -> bool { u.trim_matches('/') == "research" }
            fn lookup_normalized(&self, _u: &str) -> Option<String> { None }
            fn resolve_reference_to_url(&self, _r: &str, _f: &str) -> Option<String> { None }
            fn lookup_moved(&self, u: &str) -> Option<String> {
                (u.trim_matches('/') == "authors/jo").then(|| "/about/jo/".to_string())
            }
        }
        assert_eq!(classify_link("/authors/jo/", "a.md", &Moved),
                   LinkClass::Moved { canonical: "/about/jo/".into() });
        assert_eq!(classify_link("/research/", "a.md", &Moved),
                   LinkClass::Resolved { url: "/research/".into() });
        assert_eq!(classify_link("/authors/jo/", "a.md", &idx()), LinkClass::Broken,
                   "an index without lookup_moved never reports Moved");
    }
    #[test] fn reference_resolved() {
        assert_eq!(classify_link("Research", "a.md", &idx()),
                   LinkClass::Resolved { url: "/research/".into() });
    }
    #[test] fn asset_shaped_unknown_is_silent_not_broken() {
        // has an extension, not in index → treat as External (silent), never Broken
        assert_eq!(classify_link("/img/Logo.PNG", "a.md", &idx()), LinkClass::External);
    }
    #[test] fn unknown_reference_is_broken() {
        assert_eq!(classify_link("nope-no-page", "a.md", &idx()), LinkClass::Broken);
    }
}
