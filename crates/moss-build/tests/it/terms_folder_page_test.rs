//! A page written directly in a kind's folder is the page of the name it has
//! as title, with no `<field>_page:` line. A written claim on a page elsewhere
//! still wins, and the build names both pages.

use crate::site::Site;

const PEOPLE: &str = "[terms.people]\nfields = [\"author\"]\ntitle = \"People\"\n";


#[test]
fn a_page_in_the_folder_is_the_persons_page_and_lists_what_names_them() {
    let site = Site::with_config(PEOPLE, &[
        ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
        ("people/林小雨.md", "---\ntitle: 林小雨\n---\n\nAbout her.\n"),
        ("essays/spring.md", "---\ntitle: Spring Essay\nauthor: 林小雨\nbyline: 文／林小雨\n---\n\nSpring.\n"),
        ("essays/autumn.md", "---\ntitle: Autumn Essay\nauthor: 林小雨\nbyline: 文／林小雨\n---\n\nAutumn.\n"),
    ]);
    let built = site.rebuild_logged();

    let person = site.html("people/林小雨/index.html");
    assert!(person.contains("About her."), "the written page keeps its address:\n{person}");
    assert!(
        person.contains("Spring Essay") && person.contains("Autumn Essay"),
        "the written page lists both pages that name her:\n{person}"
    );
    for essay in ["essays/spring/index.html", "essays/autumn/index.html"] {
        let page = site.html(essay);
        assert!(page.contains("href=\"/people/林小雨/\""), "{essay} links the name to her page:\n{page}");
    }
    assert!(
        !built.problems.iter().any(|p| p.contains("hides the term")),
        "a page in the folder no longer hides the term: {:?}",
        built.problems
    );
}

#[test]
fn a_page_in_the_folder_under_another_file_name_takes_the_generated_address() {
    let site = Site::with_config(PEOPLE, &[
        ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
        ("people/ada.md", "---\ntitle: Ada Example\n---\n\nAbout Ada.\n"),
        ("essays/spring.md", "---\ntitle: Spring Essay\nauthor: Ada Example\nbyline: By Ada Example\n---\n\nSpring.\n"),
    ]);
    site.rebuild_logged();

    let stub = site.html("people/ada-example/index.html");
    assert!(stub.contains("url=/people/ada/"), "the generated address forwards to her page:\n{stub}");
    assert!(site.html("people/ada/index.html").contains("Spring Essay"));
    let essay = site.html("essays/spring/index.html");
    assert!(essay.contains("href=\"/people/ada/\""), "the name links to her page:\n{essay}");
}

#[test]
fn a_written_claim_elsewhere_wins_over_the_folder_and_both_are_named() {
    let site = Site::with_config(PEOPLE, &[
        ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
        ("people/ada.md", "---\ntitle: Ada Example\n---\n\nIn the folder.\n"),
        ("about/ada.md", "---\ntitle: Ada Example\nauthor_page: true\n---\n\nClaimed.\n"),
        ("essays/spring.md", "---\ntitle: Spring Essay\nauthor: Ada Example\nbyline: By Ada Example\n---\n\nSpring.\n"),
    ]);
    let built = site.rebuild_logged();

    assert!(site.html("about/ada/index.html").contains("Spring Essay"), "the claim hosts the listing");
    assert!(!site.html("people/ada/index.html").contains("Spring Essay"), "the folder page does not");
    let essay = site.html("essays/spring/index.html");
    assert!(essay.contains("href=\"/about/ada/\""), "the name links to the claim:\n{essay}");
    assert!(
        built.problems.iter().any(|p| p.contains("/about/ada/") && p.contains("/people/ada/")),
        "one warning names both pages: {:?}",
        built.problems
    );
}

#[test]
fn a_page_in_the_folder_that_nobody_names_stays_a_plain_page() {
    let site = Site::with_config(PEOPLE, &[
        ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
        ("people/ben.md", "---\ntitle: Ben Sample\n---\n\nAbout Ben.\n"),
        ("essays/spring.md", "---\ntitle: Spring Essay\nauthor: Ada Example\nbyline: By Ada Example\n---\n\nSpring.\n"),
    ]);
    let built = site.rebuild_logged();

    assert!(site.html("people/ben/index.html").contains("About Ben."));
    assert!(!site.output("people/ben-sample/index.html").exists(), "no term, no forward");
    assert!(
        !built.problems.iter().any(|p| p.contains("Ben Sample")),
        "no warning about a name nobody used: {:?}",
        built.problems
    );
}

#[test]
fn a_page_in_a_subfolder_of_the_kinds_folder_stays_a_plain_page() {
    let site = Site::with_config(PEOPLE, &[
        ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
        ("people/team/ada.md", "---\ntitle: Ada Example\n---\n\nOn the team.\n"),
        ("essays/spring.md", "---\ntitle: Spring Essay\nauthor: Ada Example\n---\n\nSpring.\n"),
    ]);
    site.rebuild_logged();

    assert!(!site.html("people/team/ada/index.html").contains("Spring Essay"), "a subfolder page hosts no listing");
    assert!(site.html("people/ada-example/index.html").contains("Spring Essay"), "the generated page does");
}

#[test]
fn a_folder_page_written_as_its_own_folder_index_stands_for_its_title() {
    let site = Site::with_config(PEOPLE, &[
        ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
        ("people/ada/index.md", "---\ntitle: Ada Example\n---\n\nAbout Ada.\n"),
        ("essays/spring.md", "---\ntitle: Spring Essay\nauthor: Ada Example\nbyline: By Ada Example\n---\n\nSpring.\n"),
    ]);
    site.rebuild_logged();

    assert!(site.html("people/ada/index.html").contains("Spring Essay"));
    assert!(site.html("essays/spring/index.html").contains("href=\"/people/ada/\""));
}

#[test]
fn an_editions_folder_page_stands_for_the_name_in_that_edition_only() {
    let site = Site::with_config(PEOPLE, &[
        ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
        ("de/index.md", "---\ntitle: Start\n---\n\nWillkommen.\n"),
        ("de/people/ada.md", "---\ntitle: Ada Example\n---\n\nÜber Ada.\n"),
        ("de/essays/fruehling.md", "---\ntitle: Frühling\nauthor: Ada Example\nbyline: Von Ada Example\n---\n\nText.\n"),
        ("essays/spring.md", "---\ntitle: Spring Essay\nauthor: Ada Example\nbyline: By Ada Example\n---\n\nSpring.\n"),
    ]);
    site.rebuild_logged();

    assert!(site.html("de/people/ada/index.html").contains("Frühling"));
    assert!(site.html("de/essays/fruehling/index.html").contains("href=\"/de/people/ada/\""));
    let essay = site.html("essays/spring/index.html");
    assert!(essay.contains("href=\"/people/ada-example/\""), "the default edition keeps its generated page:\n{essay}");
}

#[test]
fn two_folder_pages_with_one_title_keep_the_first_and_say_so() {
    let site = Site::with_config(PEOPLE, &[
        ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
        ("people/ada.md", "---\ntitle: Ada Example\n---\n\nFirst.\n"),
        ("people/bea.md", "---\ntitle: Ada Example\n---\n\nSecond.\n"),
        ("essays/spring.md", "---\ntitle: Spring Essay\nauthor: Ada Example\n---\n\nSpring.\n"),
    ]);
    let built = site.rebuild_logged();

    assert!(site.html("people/ada/index.html").contains("Spring Essay"));
    assert!(!site.html("people/bea/index.html").contains("Spring Essay"));
    assert!(
        built.problems.iter().any(|p| p.contains("duplicate term claim") && p.contains("/people/bea/")),
        "{:?}",
        built.problems
    );
}

#[test]
fn a_folder_page_credited_only_by_a_page_kept_from_search_engines_stays_plain() {
    let site = Site::with_config(PEOPLE, &[
        ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
        ("people/ada.md", "---\ntitle: Ada Example\n---\n\nAbout Ada.\n"),
        ("drafts/note.md", "---\ntitle: Note\nauthor: Ada Example\nsearch_engines: false\n---\n\nPrivate.\n"),
    ]);
    site.rebuild_logged();

    assert!(!site.output("people/ada-example/index.html").exists(), "a hidden credit makes no term page or forward");
}

#[test]
fn a_folder_page_for_a_place_named_only_as_a_parent_lists_the_pages_below_it() {
    let site = Site::with_config(
        "[terms.places]\ntype = \"place\"\nfields = [\"location\"]\ntitle = \"Places\"\n",
        &[
            ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
            (".moss/places.toml", "[\"Harbor City\"]\n\n[\"Old Quarter\"]\nparent = \"Harbor City\"\n"),
            ("places/harbor-city.md", "---\ntitle: Harbor City\n---\n\nAbout the city.\n"),
            ("posts/market.md", "---\ntitle: Market Walk\nlocation: Old Quarter\n---\n\nStalls.\n"),
        ],
    );
    let built = site.rebuild_logged();

    let city = site.html("places/harbor-city/index.html");
    assert!(city.contains("About the city."), "the written page keeps its address:\n{city}");
    assert!(city.contains("Market Walk"), "the city's page lists what is credited to a place in it:\n{city}");
    assert!(
        !built.problems.iter().any(|p| p.contains("place_page")),
        "no claim is asked of a page already in the folder: {:?}",
        built.problems
    );
}
