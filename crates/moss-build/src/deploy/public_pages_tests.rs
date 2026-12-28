use super::*;

fn page(published: &str) -> UnconfirmedPage {
    UnconfirmedPage { address: "/about/".into(), hash: compute_binary_hash(published.as_bytes()) }
}

/// `address` as the edge hides it: an XOR key, then each byte under it.
fn hidden(address: &str) -> String {
    std::iter::once(0x5e).chain(address.bytes().map(|b| b ^ 0x5e)).map(|b| format!("{b:02x}")).collect()
}

const PUBLISHED: &str = "<html><body><p><a href=\"mailto:hi@example.org?subject=Hello\">Write</a> or hi@example.org</p>\n    \
<script src=\"/_moss/js/theme.js\"></script>\n    \n</body>\n</html>\n";

/// The edge's two scripts and both of its address encodings, each where a live
/// response carries it.
fn through_the_edge(html: &str) -> String {
    html.replace("mailto:hi@example.org?subject=Hello", &format!("/cdn-cgi/l/email-protection#{}", hidden("hi@example.org?subject=Hello")))
        .replace(
            " or hi@example.org",
            &format!(
                " or <a href=\"/cdn-cgi/l/email-protection\" class=\"__cf_email__\" data-cfemail=\"{}\">[email&#160;protected]</a>",
                hidden("hi@example.org")
            ),
        )
        .replace(
            "<script src=",
            "<script data-cfasync=\"false\" src=\"/cdn-cgi/scripts/5c5dd728/cloudflare-static/email-decode.min.js\"></script><script src=",
        )
        .replace("</body>", "<script>(function(){a.src='/cdn-cgi/challenge-platform/scripts/jsd/main.js?ray=x'})();</script></body>")
}

#[test]
fn a_page_the_edge_rewrote_is_still_the_published_page() {
    assert!(page(PUBLISHED).is_served_by(PUBLISHED.as_bytes()));
    let served = through_the_edge(PUBLISHED);
    assert_eq!(served.matches("/cdn-cgi/").count(), 4, "the fixture carries every edit: {served}");
    assert!(page(PUBLISHED).is_served_by(served.as_bytes()));
}

/// The old copy differs by a word, by a sentence the edit deleted, or by
/// nothing but an address, and none of them may pass for the new page.
#[test]
fn an_old_copy_is_never_the_published_page() {
    for old in [
        PUBLISHED.replace("Write", "Wrote"),
        PUBLISHED.replace("</p>", "</p><p>Since deleted.</p>"),
        PUBLISHED.replace("hi@example.org", "old@example.org"),
    ] {
        assert!(!page(PUBLISHED).is_served_by(old.as_bytes()), "{old}");
        assert!(!page(PUBLISHED).is_served_by(through_the_edge(&old).as_bytes()), "{old}");
    }
}
