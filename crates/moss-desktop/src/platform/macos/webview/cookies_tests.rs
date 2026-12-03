use super::record_matches_domain;

#[test]
fn clears_the_registrable_record_for_an_admin_subdomain_only() {
    assert!(record_matches_domain("example.co.uk", "admin.example.co.uk"));
    assert!(record_matches_domain("matters.town", "matters.town"));
    assert!(!record_matches_domain("notexample.co.uk", "admin.example.co.uk"));
    assert!(!record_matches_domain("example.co.uk.evil.test", "admin.example.co.uk"));
    assert!(!record_matches_domain("github.com", "admin.example.co.uk"));
}
