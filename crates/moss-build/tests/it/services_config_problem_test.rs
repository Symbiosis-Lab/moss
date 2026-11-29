//! A `[services]` value the build cannot act on is reported, never silently
//! built around.

use crate::site::LoggedSite;

#[test]
fn a_services_email_provider_is_reported_with_where_the_newsletter_provider_goes() {
    let site = LoggedSite::with_config("[services.email]\nprovider = \"buttondown\"\napi_key = \"btd-0\"\n", &[("index.md", "# Home\n")]);
    assert!(
        site.problems.iter().any(|p| p.contains("[services.email]") && p.contains("[channels.email] provider")),
        "{:?}", site.problems
    );
}

#[test]
fn a_site_with_no_services_has_no_services_problem() {
    let site = LoggedSite::new(&[("index.md", "# Home\n")]);
    assert!(!site.problems.iter().any(|p| p.contains("[services.")), "{:?}", site.problems);
}
