//! The passes that build a [`TermIndex`] from a site's pages.
use std::collections::{BTreeMap, HashSet};

use super::{TermIndex, TermKey, TermRoot, TermSite};
use crate::page::site_page::SitePage;
use crate::resolve::output_url::to_pretty_url;
use crate::terms::kinds::{scope, TermKind};

/// What the index adds to one page, in the host's page order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageTerms {
    /// Term and namespace-root keys the page joins, after its own `also_in:`.
    pub also_in: Vec<String>,
    /// The term whose member listing this page hosts, as its claimer.
    pub term_listing: Option<String>,
}

/// An index, what it adds to each page, and the problems found building it.
pub struct Derived {
    pub index: TermIndex,
    pub pages: Vec<PageTerms>,
    pub problems: Vec<String>,
}

pub fn derive_index<P: SitePage>(pages: &[P], kinds: Vec<TermKind>) -> Derived {
    let mut problems = Vec::new();
    let mut index = TermIndex::default();
    let mut also_in: Vec<Vec<String>> = pages.iter().map(|p| p.also_in().to_vec()).collect();
    let authored: Vec<usize> = also_in.iter().map(Vec::len).collect();
    let mut term_listing: Vec<Option<String>> = vec![None; pages.len()];

    // Every term each page joins, once: pass 1 reads which names anyone
    // gives, pass 2 records the memberships.
    let joined: Vec<Vec<Joined>> = pages.iter()
        .map(|doc| if joins_terms(doc) { joined_terms(doc, &kinds, &mut problems) } else { Vec::new() })
        .collect();

    // Pass 1: claims. Resolve every claim to its term key so pass 2 can
    // exclude the claiming page from its own listing.
    let named: HashSet<&str> = joined.iter().flatten().map(|j| j.key.as_str()).collect();
    resolve_claims(pages, &kinds, &named, &mut index, &mut problems);

    // The winning claimer hosts the term's member listing. Deliberately NOT
    // lowered onto `children_source`: that field is a wikilink reference that
    // resolves through stem extraction (`frontmatter_ref_to_stem` keeps only
    // the last path segment), which would mangle a pseudo-folder key like
    // `authors/林小滿`. A dedicated resolved field keeps the render layer and
    // the listing-group digest reading one unambiguous value.
    for (i, doc) in pages.iter().enumerate() {
        let claim_key = claimed_key(doc, &kinds, &index, &mut problems);
        let Some(key) = claim_key else { continue };
        // The claim page takes the generated page's place in the NAMESPACE
        // ROOT listing too (`/authors/`, `/tags/`): membership in the root is
        // declared the same way term membership is, via `also_in`.
        if let Some(term) = TermKey::parse(&key) {
            also_in[i].push(term.root());
        }
        if doc.children_source().is_some() {
            continue; // author routed children explicitly; their routing wins
        }
        if doc.children_off() {
            continue; // author suppressed the listing; the claim still resolves links
        }
        term_listing[i] = Some(key);
    }

    // Pass 2: memberships, beside any authored `also_in`, each recorded with
    // the field it came through in `members_by_field`.
    for (i, doc) in pages.iter().enumerate() {
        if !joins_terms(doc) {
            continue;
        }
        let own_claim = claimed_key(doc, &kinds, &index, &mut problems);
        let doc_url = to_pretty_url(doc.url_path());
        // A page naming one term through two fields, or directly and as an
        // ancestor, joins it once but is recorded under each field once.
        let mut also_in_pushed: HashSet<&str> = HashSet::new();
        let mut members_pushed: HashSet<(&str, &str)> = HashSet::new();
        for Joined { key, display, field } in &joined[i] {
            // First-seen original case is the display form; later case
            // variants merge into the same key by construction.
            index.sites.entry(key.clone()).or_insert_with(|| TermSite {
                display: display.clone(),
                claimed_by: None,
                parent: None,
            });
            if own_claim.as_deref() == Some(key.as_str()) {
                continue; // a term page never lists itself
            }
            if also_in_pushed.insert(key) {
                also_in[i].push(key.clone());
            }
            if members_pushed.insert((key, field)) {
                index.members_by_field.entry((key.clone(), field.clone())).or_default().push(doc_url.clone());
            }
        }
    }

    // `TermSite.parent` and children-with-counts — resolved
    // once, in the sibling `rollup` module, now that pass 2's memberships
    // are final. See its own doc comment for why this is a separate sweep
    // rather than set inline during the ancestor walk above.
    resolve_hierarchy(&mut index, &kinds);

    // Second small pass: resolve `term_sections` for every claiming page,
    // now that `members_by_field` is complete. A reverse scan of every
    // document's now-final `also_in` finds hand-authored cross-listing
    // (`also_in: [...]`) that names a term directly — membership no field
    // record claims — so it can still appear, in a trailing unlabelled
    // group, rather than being silently dropped.
    let mut all_members_by_term: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (i, doc) in pages.iter().enumerate() {
        for key in &also_in[i] {
            if key.contains('/') {
                all_members_by_term.entry(key.clone()).or_default().push(to_pretty_url(doc.url_path()));
            }
        }
    }
    // Resolved for EVERY term, not only the claimed ones: a term no page
    // claims still gets a listing, rendered from a synthetic folder document
    // the render layer builds after this pass. Both readers take the same
    // value — the claiming page through its own `term_sections` below, the
    // generated page through `TermIndex::sections`.
    let mut sections_by_term: BTreeMap<String, Vec<crate::terms::lines::TermSection>> = BTreeMap::new();
    for term_key in index.sites.keys() {
        let Some(term) = TermKey::parse(term_key) else { continue };
        let Some(kind) = kinds.iter().find(|k| k.key == term.ns) else { continue };
        let mut claimed_urls: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut sections: Vec<crate::terms::lines::TermSection> = kind
            .fields
            .iter()
            .map(|field| {
                let urls = index
                    .members_by_field
                    .get(&(term_key.clone(), field.clone()))
                    .cloned()
                    .unwrap_or_default();
                claimed_urls.extend(urls.iter().cloned());
                let labels = kind.roles.get(field).cloned().unwrap_or_default();
                (Some(crate::terms::lines::TermRole { field: field.clone(), labels }), urls)
            })
            .collect();
        let trailing: Vec<String> = all_members_by_term
            .get(term_key)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|u| !claimed_urls.contains(u))
            .collect();
        sections.push((None, trailing));
        sections_by_term.insert(term_key.clone(), sections);
    }
    index.sections_by_term = sections_by_term;

    // A claimed term
    // with no member pages is either an author with no published works yet
    // (valid) or a misspelled claim name; warn so the author can tell which.
    for (key, site) in &index.sites {
        if let Some(claimer) = &site.claimed_by {
            let has_member = also_in.iter().any(|a| a.contains(key));
            if !has_member {
                problems.push(format!(
                    "term page '{}' ({}) has no member pages — if that is unexpected, check the claimed name for typos",
                    site.display, claimer
                ));
            }
        }
    }

    index.kinds = kinds;
    let mut tiers: Vec<&str> = vec![""];
    tiers.extend(index.sites.keys().filter_map(|key| TermKey::parse(key)).map(|term| term.edition));
    tiers.sort_unstable();
    tiers.dedup();
    let roots: Vec<TermRoot> = index
        .kinds
        .iter()
        .enumerate()
        .flat_map(|(i, kind)| {
            tiers
                .iter()
                .filter(move |edition| edition.is_empty() || !kind.is_place)
                .map(move |edition| TermRoot { key: scope(edition, &kind.key), kind: i, edition: edition.to_string() })
        })
        .filter(|root| index.namespace_in_use(&root.key))
        .collect();
    index.roots = roots;
    let pages = also_in.into_iter().zip(authored).zip(term_listing)
        .map(|((mut also_in, authored), term_listing)| PageTerms { also_in: also_in.split_off(authored), term_listing })
        .collect();
    Derived { index, pages, problems }
}

/// A draft, or a page reached only by its link, joins no term: the term's page
/// would name the page, or the term, to the whole site.
fn joins_terms<P: SitePage>(doc: &P) -> bool {
    doc.draft() != Some(true) && doc.search_engines() != Some(false) && doc.hidden_home().is_none()
}

/// Whether a name can have a term page: punctuation alone has no slug.
pub fn sluggable(name: &str) -> bool {
    name.chars().any(char::is_alphanumeric)
}

fn resolved_key(kind: &TermKind, edition: &str, name: &str, problems: &mut Vec<String>) -> Option<String> {
    if !sluggable(name) {
        if !name.is_empty() {
            problems.push(format!(
                "term name '{}' has no sluggable characters; skipping", name
            ));
        }
        return None;
    }
    Some(kind.key_in(edition, name))
}

/// A term a page joins through `field`.
struct Joined {
    key: String,
    display: String,
    field: String,
}

/// Every term `doc` joins: each value's own term, then the places above it
/// (`kind.parents`, empty for every non-place kind).
fn joined_terms<P: SitePage>(doc: &P, kinds: &[TermKind], problems: &mut Vec<String>) -> Vec<Joined> {
    let mut joined = Vec::new();
    for kind in kinds {
        for field in &kind.fields {
            for name in doc.term_values(field) {
                let name = name.trim();
                let Some(key) = resolved_key(kind, doc.edition(), name, problems) else { continue };
                let display = match kind.published(field, doc.edition(), name) {
                    Some(Ok(label)) => label.to_string(),
                    Some(Err(allowed)) => {
                        let file = doc.source_path().unwrap_or(doc.url_path());
                        problems.push(format!("[{file}] frontmatter: field '{field}': \"{name}\" is not one of: {allowed}"));
                        name.to_string()
                    }
                    None => name.to_string(),
                };
                joined.push(Joined { key: key.clone(), display, field: field.clone() });
                // `seen` guards a hand-built kind whose parents form a cycle.
                let mut seen = HashSet::from([key.clone()]);
                let mut current = key;
                while let Some(parent) = kind.parents.get(&current) {
                    let anc = kind.key_in("", parent);
                    joined.push(Joined { key: anc.clone(), display: parent.clone(), field: field.clone() });
                    if !seen.insert(anc.clone()) {
                        break;
                    }
                    current = anc;
                }
            }
        }
    }
    joined
}

/// A name a page stands for, and whether its author wrote the claim or the
/// page's place in the kind's folder implies it.
struct Claim {
    name: String,
    key: String,
    written: bool,
}

/// Who stands for each claimed term. A page in a kind's folder stands only
/// for a name some listed page gives, so a folder of people nobody credits
/// keeps its plain pages.
fn resolve_claims<P: SitePage>(pages: &[P], kinds: &[TermKind], named: &HashSet<&str>, index: &mut TermIndex, problems: &mut Vec<String>) {
    let mut claims: Vec<(Claim, String, String)> = Vec::new();
    // A draft stands for no name: links to the term would lead to a page that
    // is not on the site.
    for doc in pages.iter().filter(|doc| doc.draft() != Some(true)) {
        let url = to_pretty_url(doc.url_path());
        for kind in kinds {
            for claim in claims_in(doc, kind, kinds, problems) {
                if claim.written || named.contains(claim.key.as_str()) {
                    claims.push((claim, url.clone(), kind.folder_in(doc.edition())));
                }
            }
        }
    }
    // What somebody wrote beats what the folder implies; between equals the
    // first URL wins.
    claims.sort_by(|(a, a_url, _), (b, b_url, _)| (&a.key, !a.written, a_url).cmp(&(&b.key, !b.written, b_url)));
    let mut winner: Option<(&Claim, &String)> = None;
    for (claim, url, folder) in &claims {
        let Claim { name, key, written } = claim;
        match winner {
            Some((first, first_url)) if first.key == *key => problems.push(if *written == first.written {
                format!("duplicate term claim: '{name}' is already claimed by /{first_url}; ignoring the claim on /{url}")
            } else {
                format!("/{first_url} claims '{name}', so /{url} in the folder /{folder}/ is not its page: remove the claim to use the folder's page")
            }),
            _ => {
                index.sites.insert(key.clone(), TermSite { display: name.clone(), claimed_by: Some(url.clone()), parent: None });
                winner = Some((claim, url));
            }
        }
    }
}

/// The names `doc` claims in `kind`. A page with no written claim of any kind
/// that is served directly from the kind's folder claims its title.
fn claims_in<P: SitePage>(doc: &P, kind: &TermKind, kinds: &[TermKind], problems: &mut Vec<String>) -> Vec<Claim> {
    if kinds.iter().any(|k| k.fields.iter().any(|field| doc.term_claim(field).is_some())) {
        return kind.fields.iter().filter_map(|field| doc.term_claim(field)).filter_map(|name| {
            let name = name.trim().to_string();
            resolved_key(kind, doc.edition(), &name, problems).map(|key| Claim { name, key, written: true })
        }).collect();
    }
    let url = to_pretty_url(doc.url_path());
    let folder = url.trim_end_matches('/').rsplit_once('/').map(|(dir, _)| dir);
    let name = doc.title().trim();
    if folder == Some(kind.folder_in(doc.edition()).as_str()) && sluggable(name) {
        vec![Claim { name: name.to_string(), key: kind.key_in(doc.edition(), name), written: false }]
    } else {
        Vec::new()
    }
}

fn claimed_key<P: SitePage>(doc: &P, kinds: &[TermKind], index: &TermIndex, problems: &mut Vec<String>) -> Option<String> {
    let mut found: Option<String> = None;
    for kind in kinds {
        for Claim { key, .. } in claims_in(doc, kind, kinds, problems) {
            // Only the winning claimer acts as the term page.
            if index.sites.get(&key).and_then(|s| s.claimed_by.as_deref())
                != Some(to_pretty_url(doc.url_path()).as_str())
            {
                continue;
            }
            match found {
                None => found = Some(key),
                Some(ref first) => {
                    problems.push(format!(
                        "page {} claims more than one term page; keeping {}",
                        doc.url_path(), first
                    ));
                }
            }
        }
    }
    found
}

/// `TermSite.parent`, and children-with-counts, once memberships are final.
pub fn resolve_hierarchy(index: &mut TermIndex, kinds: &[TermKind]) {
    // `TermSite.parent`, in a separate sweep after pass 2 finishes — not set
    // inline during the ancestor walk above, which only runs for a
    // document's actual MEMBERS and would miss a place only a `place_page:
    // true` CLAIM created (a page naming a place nothing's `location:` ever
    // points at). This sweep visits every site in `index.sites` regardless
    // of how it got there, so a claimed-only place gets `parent` set
    // exactly like a member-reached one.
    //
    // Walks each starting key's FULL chain, not just the immediate parent,
    // and creates a missing ancestor's `TermSite` along the way (`display:
    // parent_display, claimed_by: None`) — a claimed leaf place's ancestor
    // may appear nowhere else (no page's `location:` names it), and without
    // a site it would get no page. `seen` guards a cyclic `parents` map.
    let sweep_keys: Vec<String> = index.sites.keys().cloned().collect();
    for start in sweep_keys {
        let Some((ns, _)) = start.split_once('/') else { continue };
        let Some(kind) = kinds.iter().find(|k| k.key == ns) else { continue };
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        seen.insert(start.clone());
        let mut current = start;
        while let Some(parent_display) = kind.parents.get(&current) {
            let anc_key = kind.key_in("", parent_display);
            index.sites.entry(anc_key.clone()).or_insert_with(|| TermSite {
                display: parent_display.clone(),
                claimed_by: None,
                parent: None,
            });
            if let Some(site) = index.sites.get_mut(&current) {
                site.parent = Some(anc_key.clone());
            }
            if !seen.insert(anc_key.clone()) {
                break;
            }
            current = anc_key;
        }
    }

    // Resolve direct children once for authored and generated term pages.
    let mut children_by_term: BTreeMap<String, Vec<(String, String, usize)>> = BTreeMap::new();
    for (key, site) in &index.sites {
        let Some(parent_key) = &site.parent else { continue };
        let count = distinct_member_count(&index.members_by_field, key);
        children_by_term.entry(parent_key.clone()).or_default().push((
            site.display.clone(),
            TermIndex::site_target(key, site),
            count,
        ));
    }
    index.children_by_term = children_by_term;
}

/// The number of DISTINCT member URLs across every field this term key was
/// reached through — not a raw sum over fields, which would double-count a
/// document reaching the term through two different fields (each field
/// legitimately records that document once).
fn distinct_member_count(
    members_by_field: &BTreeMap<(String, String), Vec<String>>,
    key: &str,
) -> usize {
    let mut urls: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for ((k, _field), list) in members_by_field {
        if k == key {
            urls.extend(list.iter().map(String::as_str));
        }
    }
    urls.len()
}
