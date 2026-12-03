//! The name seta knows a domain by.
//!
//! seta keys ownership by the registered host and `/api/domains/owned` folds a
//! `www.X` row into `X` when both belong to the same site
//! (`collapseWwwVariants`), while `/:host/status` and `/:host/cdn` require an
//! exact match against that list. A site whose authored domain is the
//! canonical `www.X` must therefore ask about `X`.

use crate::domain::seta::client::MossSetaClient;

/// Which of `owned` names `host` on the server: the host itself, else the apex
/// a `www.` host was folded into, else `host` unchanged (the server then says
/// what it thinks of it).
pub fn pick_server_name(host: &str, owned: &[String]) -> String {
    let host = host.to_ascii_lowercase();
    if owned.iter().any(|d| *d == host) {
        return host;
    }
    match host.strip_prefix("www.") {
        Some(apex) if owned.iter().any(|d| d == apex) => apex.to_string(),
        _ => host,
    }
}

/// `host` as seta names it. Only a `www.` host can differ, so any other host
/// costs no request; if the list cannot be fetched the host is used as given
/// and the real call reports the failure.
pub async fn server_name_for(client: &MossSetaClient, host: &str) -> String {
    if !host.to_ascii_lowercase().starts_with("www.") {
        return host.to_string();
    }
    match client.get_assignable_domains().await {
        Ok(r) => {
            let owned: Vec<String> = r.domains.into_iter().map(|d| d.host).collect();
            pick_server_name(host, &owned)
        }
        Err(_) => host.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::pick_server_name;

    fn owned(hosts: &[&str]) -> Vec<String> {
        hosts.iter().map(|h| h.to_string()).collect()
    }

    #[test]
    fn www_host_is_asked_about_as_the_apex_the_server_folded_it_into() {
        assert_eq!(
            pick_server_name("www.blakesnotebook.example", &owned(&["blakesnotebook.example"])),
            "blakesnotebook.example"
        );
    }

    #[test]
    fn a_www_host_the_server_lists_itself_is_kept() {
        assert_eq!(
            pick_server_name("www.example.org", &owned(&["www.example.org"])),
            "www.example.org"
        );
        assert_eq!(
            pick_server_name("www.example.org", &owned(&["example.org", "www.example.org"])),
            "www.example.org"
        );
    }

    #[test]
    fn an_unlisted_host_is_passed_through_for_the_server_to_judge() {
        assert_eq!(pick_server_name("www.other.com", &owned(&["a.com"])), "www.other.com");
        assert_eq!(pick_server_name("a.com", &owned(&["a.com"])), "a.com");
    }
}
