use super::*;
use crate::vault::import::scrape::fetch::{private_pair, test_server, PrivatePair};

/// The gap this closes: a host's own `Retry-After` was previously
/// ignored outright — every retry used the same blind exponential
/// schedule (500ms, 1s, 2s, …) regardless of what the 429 response
/// asked for. `Retry-After: 1` asks for a full second, longer than the
/// 500ms the old schedule's first retry would have waited, so a crawl
/// that still only waited ~500ms here would prove the header was never
/// read. Timing is the only way to observe that distinction — total_pages
/// alone can't, since both the old and new code eventually retry and
/// succeed either way.
#[tokio::test]
async fn a_429_with_retry_after_is_honored_before_the_retry_that_imports_the_page() {
    let mut server = test_server().await;
    let rate_limited = server
        .mock("GET", "/page")
        .with_status(429)
        .with_header("Retry-After", "1")
        .with_body("rate limited")
        .create_async()
        .await;
    let ok = server
        .mock("GET", "/page")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>Real page body, long enough to be extracted \
             as content once the rate limit clears.</p></article></body></html>",
        )
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let config = ScrapeConfig::new(format!("{}/page", server.url()), tmp.path());
    let started = std::time::Instant::now();
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    let elapsed = started.elapsed();
    rate_limited.assert_async().await;
    ok.assert_async().await;

    assert_eq!(res.total_pages, 1, "the page imports once the rate limit clears");
    assert_eq!(res.failed_pages, 0);
    assert!(
        elapsed >= std::time::Duration::from_millis(900),
        "Retry-After: 1 must be honored as roughly a 1s wait, not the shorter \
         500ms default backoff the old code would have used instead: {elapsed:?}"
    );
}

/// A 429 that never clears must not be retried forever — bounded at the
/// pipeline's standard attempt count, after which the URL is reported
/// failed like any other permanently-unreachable page. `.expect(3)` below
/// is the proof: the mock itself fails the test if it is hit any other
/// number of times.
#[tokio::test]
async fn a_429_that_never_clears_fails_after_a_bounded_number_of_attempts() {
    let mut server = test_server().await;
    let rate_limited = server
        .mock("GET", "/stuck")
        .with_status(429)
        .with_body("rate limited")
        .expect(3)
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let config = ScrapeConfig::new(format!("{}/stuck", server.url()), tmp.path());
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    rate_limited.assert_async().await;

    assert_eq!(res.total_pages, 0);
    assert_eq!(res.failed_pages, 1, "a 429 that never clears is reported as a failed page");
}

/// The fix this file exists for: once a fetch to a host has exhausted
/// every retry on 429 (the test above), the crawl must not go straight
/// back to hammering that SAME host at full speed — the next request to
/// it is paced out. Sitemap-seeded (not link-discovered) so `/a`, `/b`,
/// `/c` are queued in a fixed, known order — `extract_links` returns a
/// `HashSet`, so sibling links from one page have no guaranteed order
/// (see the comment on the duplicate-variant test below), which this
/// test cannot tolerate: `/b` must be fetched right after `/a` fails,
/// and `/c` right after `/b` succeeds, or the timing math doesn't hold.
/// `/a`'s own three failed attempts already space its retries out by
/// ~1.5s (500ms + 1s backoff) — more than the pacer's first 500ms
/// growth step — so `/b` sees no EXTRA wait (it doesn't need to, to
/// prove the fix); `/c` is where growth becomes observable, since `/b`
/// itself answers almost instantly and leaves little of that 1.5s
/// credit behind.
#[tokio::test]
async fn a_terminal_rate_limit_paces_the_next_request_to_the_same_host() {
    let mut server = test_server().await;
    let base = server.url();

    let robots = server
        .mock("GET", "/robots.txt")
        .with_status(200)
        .with_body(format!("Sitemap: {base}/sitemap.xml\n"))
        .create_async()
        .await;
    let sitemap = server
        .mock("GET", "/sitemap.xml")
        .with_status(200)
        .with_header("content-type", "application/xml")
        .with_body(format!(
            "<?xml version=\"1.0\"?>\
             <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\
             <url><loc>{base}/a</loc></url>\
             <url><loc>{base}/b</loc></url>\
             <url><loc>{base}/c</loc></url>\
             </urlset>"
        ))
        .create_async()
        .await;
    let root = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>Root page, long enough to be extracted \
             as content by the generic scorer.</p></article></body></html>",
        )
        .create_async()
        .await;
    let stuck = server
        .mock("GET", "/a")
        .with_status(429)
        .with_body("rate limited")
        .expect(3)
        .create_async()
        .await;
    let b = server
        .mock("GET", "/b")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>Page b, long enough to be extracted \
             as content by the generic scorer.</p></article></body></html>",
        )
        .create_async()
        .await;
    let c = server
        .mock("GET", "/c")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>Page c, long enough to be extracted \
             as content by the generic scorer.</p></article></body></html>",
        )
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    let started = std::time::Instant::now();
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    let elapsed = started.elapsed();

    robots.assert_async().await;
    sitemap.assert_async().await;
    root.assert_async().await;
    stuck.assert_async().await;
    b.assert_async().await;
    c.assert_async().await;

    assert_eq!(res.total_pages, 3, "root, b, and c all import");
    assert_eq!(res.failed_pages, 1, "a's 429 never clears");
    assert_eq!(
        res.rate_limited_hosts.len(),
        1,
        "exactly one host was ever rate-limited this crawl"
    );
    assert_eq!(
        res.rate_limited_hosts[0].interval_ms, 500,
        "one 429 event grows the interval by exactly one doubling step from zero"
    );
    assert!(
        elapsed >= std::time::Duration::from_millis(1700),
        "`/a`'s own ~1.5s of retry backoff plus the ~250ms pacing wait before `/c` \
         (half the grown interval, decayed once by `/b`'s own success) must both show \
         up in the total crawl time, proving the wait is actually awaited rather than \
         merely recorded: {elapsed:?}"
    );
}

/// Gap 2: a failed fetch of a query-string variant of a path this crawl
/// has already CONFIRMED a duplicate on must not be reported as a page
/// that failed — the content is already on disk under that path, so the
/// report would name a duplicate of a real page. Counted as
/// `unreachable_variants` instead. `?itemId=1` confirms the duplicate
/// (rule 2: same path as root, byte-identical body, no canonical of its
/// own) before `?itemId=2` ever fails — guaranteed by linking `?itemId=2`
/// only from `?itemId=1`'s own page rather than from root alongside it:
/// `extract_links` returns a `HashSet`, so two sibling links discovered
/// off the SAME page have no guaranteed processing order, and an earlier
/// version of this test asserting that order flaked under
/// `--test-threads=1` alone (ablated: reverted to sibling links under
/// root, reproduced the flake in a handful of runs). Chaining the link
/// through `?itemId=1`'s own body instead means `?itemId=2` is not even
/// IN the queue until the loop iteration that confirms `?itemId=1` a
/// duplicate has already finished. See
/// `an_old_cms_style_path_with_no_confirmed_duplicate_still_reports_a_failed_sibling`
/// for the case where that precondition is absent and the failure must
/// be reported instead. A genuinely new URL that fails (`/new-page`,
/// no relation to anything already written) must still be reported
/// exactly as before this check existed — both are
/// exercised together so an over-broad fix (treating every failure on
/// a written path as a variant) would be caught by the same test that
/// proves the real gap is closed.
#[tokio::test]
async fn a_failed_variant_of_a_confirmed_duplicate_path_is_not_reported_but_a_failed_new_page_still_is()
{
    let mut server = test_server().await;
    let base = server.url();
    let shared_body = "Shared root content for the confirmed-duplicate-path test, long \
         enough to pass the content extraction scorer reliably.";

    let root = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!(
            // The links sit in a <nav> OUTSIDE <article> — link discovery
            // reads the whole document, but content extraction strips nav
            // chrome, so root's extracted body still comes out
            // byte-identical to `?itemId=1`'s. Only `new-page` and
            // `?itemId=1` are linked here; `?itemId=2` is reachable only
            // through `?itemId=1`'s own page below, so it cannot be
            // queued, let alone processed, before `?itemId=1` is.
            "<html><body><nav><a href=\"{base}/new-page\">New</a>\
             <a href=\"{base}/?itemId=1\">Confirmed duplicate</a></nav>\
             <article><p>{shared_body}</p></article></body></html>"
        ))
        .create_async()
        .await;
    let new_page = server
        .mock("GET", "/new-page")
        .with_status(404)
        .with_body("not found")
        .create_async()
        .await;
    // Same path as root, same extracted body, no canonical of its own —
    // rule 2 confirms this a duplicate before `?itemId=2` is ever fetched.
    // Its own `?itemId=2` link is the only way that URL is ever
    // discovered, which is what pins the processing order.
    let confirmed_duplicate = server
        .mock("GET", "/?itemId=1")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!(
            "<html><body><nav><a href=\"{base}/?itemId=2\">Unreachable after that</a></nav>\
             <article><p>{shared_body}</p></article></body></html>"
        ))
        .create_async()
        .await;
    let unreachable_variant = server
        .mock("GET", "/?itemId=2")
        .with_status(429)
        .with_body("rate limited")
        .expect(3)
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    root.assert_async().await;
    new_page.assert_async().await;
    confirmed_duplicate.assert_async().await;
    unreachable_variant.assert_async().await;

    assert_eq!(res.total_pages, 1, "only the root page is real content");
    assert_eq!(res.broken_pages, 1, "the genuinely new failing URL is still reported");
    assert!(res.failures.iter().all(|f| f.url.ends_with("/new-page")) && res.failures.len() == 1, "{:?}", res.failures);
    assert_eq!(res.duplicate_pages, 1, "?itemId=1 confirms the duplicate");
    assert_eq!(
        res.unreachable_variants, 1,
        "?itemId=2 fails on a path already confirmed to produce duplicates, so it is \
         counted on its own, not reported as a failed page"
    );

    let written: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("md"))
        .collect();
    assert_eq!(written.len(), 1, "only the root page, and nothing for new-page or either itemId variant: {written:?}");
}

/// Gap 2's narrowing, proven directly: an old-CMS site that routes
/// distinct posts through the SAME path (`?p=1`, `?p=2`, …, each with
/// its own self-canonical, exactly the shape
/// `distinct_query_string_pages_with_self_canonicals_both_import` above
/// proves must both import when both fetches succeed) must not lose a
/// later sibling's failure just because an EARLIER sibling at the same
/// path happened to import first. `?p=1` writes successfully and is
/// never a duplicate of anything; `?p=2` then fails outright. Before
/// this narrowing, `VariantFetchFailed` matched on "any page already
/// written at this path" and would have silently dropped `?p=2` with no
/// report — the loss the real variant case (the test above) is meant to
/// avoid in the other direction, just triggered by two real pages instead of one real page
/// and its lightbox/filter echo.
#[tokio::test]
async fn an_old_cms_style_path_with_no_confirmed_duplicate_still_reports_a_failed_sibling() {
    let mut server = test_server().await;
    let base = server.url();

    let page1 = server
        .mock("GET", "/blog/?p=1")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!(
            "<html><head><link rel=\"canonical\" href=\"{base}/blog/?p=1\"></head>\
             <body><article><p>First real post, unique content A, long enough to be \
             extracted as the article body for page one.</p>\
             <a href=\"{base}/blog/?p=2\">Next</a></article></body></html>"
        ))
        .create_async()
        .await;
    let page2 = server
        .mock("GET", "/blog/?p=2")
        .with_status(429)
        .with_body("rate limited")
        .expect(3)
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/blog/?p=1"), tmp.path());
    config.recursive = true;
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    page1.assert_async().await;
    page2.assert_async().await;

    assert_eq!(res.total_pages, 1, "only ?p=1 ever fetched successfully");
    assert_eq!(
        res.failed_pages, 1,
        "?p=2 is a genuinely distinct post that failed to fetch, not a confirmed variant \
         of ?p=1 — no Duplicate verdict was ever reached on this path, so it must still \
         be reported as an ordinary failure"
    );
    assert_eq!(
        res.unreachable_variants, 0,
        "nothing on this path has ever been confirmed a duplicate"
    );

    let written: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("md"))
        .collect();
    assert_eq!(written.len(), 1, "?p=1's real content, and nothing for ?p=2: {written:?}");
    assert_eq!(res.failures.len(), 1, "?p=2 is in the report: {:?}", res.failures);
}

/// A page that extracts to nothing is a page failure, not a crawl failure:
/// nothing is written for it, `failed_pages` counts it, and the run still
/// succeeds. Before `compose_note` had one owner, only
/// the local-file arm refused an empty body — this arm wrote an empty note
/// and called it a success.
#[tokio::test]
async fn an_unextractable_page_is_counted_as_failed_not_written_empty() {
    let mut server = test_server().await;
    let empty = server
        .mock("GET", "/nothing/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body("<html><head><title>t</title></head><body></body></html>")
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let config = ScrapeConfig::new(format!("{}/nothing/", server.url()), tmp.path());
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    empty.assert_async().await;

    assert_eq!(res.total_pages, 0, "nothing was imported");
    assert_eq!(res.failed_pages, 1, "the page is counted as failed");

    let written: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("md"))
        .collect();
    assert!(written.is_empty(), "no note, empty or otherwise: {written:?}");
    assert!(res.failures[0].no_content && res.failures[0].reason.contains("no article content found"), "{:?}", res.failures);

    // Once the page imports it is a page written, not one the folder had.
    empty.remove_async().await;
    let _page = server
        .mock("GET", "/nothing/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body("<html><body><article><p>Real page body, long enough to be extracted as content.</p></article></body></html>")
        .create_async()
        .await;
    let config = ScrapeConfig::new(format!("{}/nothing/", server.url()), tmp.path());
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    assert_eq!((res.total_pages, res.kept_pages, res.failed_pages), (1, 0, 0));
}

/// Bug fix: a recursive crawl must never write a non-HTML response as a
/// `.md` page. A real site's own links routinely point at a PDF, an
/// image, a calendar file, and the site's own RSS feed — all four are
/// fetched alongside one real HTML page here, and only the HTML page may
/// become a note. The feed is counted as skipped, not failed; the PDF, TIFF
/// and calendar are content, so they are downloaded as linked files.
#[tokio::test]
async fn non_html_responses_are_skipped_not_written_as_pages() {
    let mut server = test_server().await;
    let base = server.url();

    let index_body = format!(
        "<html><body><article><p>Real page body, long enough to be extracted as content.</p>\
         <a href=\"{base}/doc.pdf\">PDF</a>\
         <a href=\"{base}/photo.tiff\">TIFF</a>\
         <a href=\"{base}/event.ics\">ICS</a>\
         <a href=\"{base}/feed.xml\">Feed</a>\
         </article></body></html>"
    );
    let index = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(&index_body)
        .create_async()
        .await;
    let pdf = server
        .mock("GET", "/doc.pdf")
        .with_status(200)
        .with_header("content-type", "application/pdf")
        .with_body("%PDF-1.4 binary bytes here")
        .create_async()
        .await;
    let tiff = server
        .mock("GET", "/photo.tiff")
        .with_status(200)
        .with_header("content-type", "image/tiff")
        .with_body("II*\u{0} binary tiff bytes")
        .create_async()
        .await;
    let ics = server
        .mock("GET", "/event.ics")
        .with_status(200)
        .with_header("content-type", "text/calendar")
        .with_body("BEGIN:VCALENDAR\nEND:VCALENDAR")
        .create_async()
        .await;
    let feed = server
        .mock("GET", "/feed.xml")
        .with_status(200)
        .with_header("content-type", "application/rss+xml")
        .with_body("<?xml version=\"1.0\"?><rss><channel></channel></rss>")
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    index.assert_async().await;
    pdf.assert_async().await;
    tiff.assert_async().await;
    ics.assert_async().await;
    feed.assert_async().await;

    assert_eq!(res.total_pages, 1, "only the real HTML page is imported");
    assert_eq!(res.failed_pages, 0);
    assert_eq!(res.skipped_pages, 1, "only the feed is skipped");
    assert_eq!(res.linked_files_downloaded, 3, "the PDF, TIFF and .ics are carried");

    let written: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("md"))
        .collect();
    assert_eq!(
        written.len(),
        1,
        "no .md should be written for any of the skipped responses"
    );
}

/// A failed fetch is reported for ANY URL, except one whose own extension
/// already names a file a successful fetch would have skipped as non-HTML
/// (see `non_html_responses_are_skipped_not_written_as_pages`): a flaky
/// run must not list a PDF as a lost page. `/s/doc.pdf` proves that;
/// `/about` and `/page.html` (no extension, and an HTML-like one) prove
/// the exception is scoped to non-page extensions only.
#[tokio::test]
async fn a_failed_fetch_of_a_non_page_extension_is_not_reported_but_an_ordinary_failure_still_is()
{
    let mut server = test_server().await;
    let base = server.url();

    let index = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!(
            "<html><body><article><p>Real page body, long enough to be extracted \
             as content.</p>\
             <a href=\"{base}/s/doc.pdf\">PDF</a>\
             <a href=\"{base}/about\">About</a>\
             <a href=\"{base}/page.html\">Page</a>\
             </article></body></html>"
        ))
        .create_async()
        .await;
    // 404s (permanent, never retried) — a transient 429/503 would have
    // proven the same thing after outlasting its retries, but 404 keeps
    // the test to one request per URL.
    let pdf = server.mock("GET", "/s/doc.pdf").with_status(404).create_async().await;
    let about = server.mock("GET", "/about").with_status(404).create_async().await;
    let page_html = server.mock("GET", "/page.html").with_status(404).create_async().await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    index.assert_async().await;
    pdf.assert_async().await;
    about.assert_async().await;
    page_html.assert_async().await;

    assert_eq!(res.total_pages, 1, "only the real HTML page is imported");
    assert_eq!(
        res.broken_pages, 2,
        "/about and /page.html are ordinary failed fetches and are still reported"
    );
    assert_eq!(
        res.unreachable_files, 1,
        "/s/doc.pdf's own extension already answers the non-HTML question the fetch \
         never got to ask"
    );

    let mut reported: Vec<&str> = res.failures.iter().map(|f| f.url.as_str()).collect();
    reported.sort();
    assert_eq!(reported, [format!("{base}/about"), format!("{base}/page.html")], "nothing is reported for the PDF");
    let written: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("md"))
        .collect();
    assert_eq!(written.len(), 1, "only the real page is written: {written:?}");
    let index = std::fs::read_to_string(tmp.path().join("index.md")).unwrap();
    assert!(
        index.contains(&format!("]({base}/s/doc.pdf)")),
        "a file that could not be downloaded keeps its original link: {index}"
    );
}

/// Importing the same site into the same folder twice keeps each file's
/// plain name (no hash suffix because the first run left it on disk), and a
/// `?dl=1` variant of a link is the same file, downloaded once.
#[tokio::test]
async fn a_reimport_keeps_plain_names_and_a_query_variant_is_one_file() {
    let mut server = test_server().await;
    let base = server.url();
    let _index = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>Real page body, long enough to be extracted as content.</p>\
             <a href=\"/files/score.pdf\">A</a><a href=\"/files/score.pdf?dl=1\">B</a>\
             </article></body></html>",
        )
        .expect(2)
        .create_async()
        .await;
    let pdf = server
        .mock("GET", "/files/score.pdf")
        .with_status(200)
        .with_header("content-type", "application/pdf")
        .with_body("%PDF-1.4 score")
        .expect(2)
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    for written_then_kept in [(1, 0), (0, 1)] {
        let res = scrape_to_folder(ScrapeConfig::new(format!("{base}/"), tmp.path()), |_| {})
            .await
            .expect("the crawl itself succeeds");
        assert_eq!(res.linked_files_downloaded, 1, "the query variant is the same file");
        assert_eq!((res.total_pages, res.kept_pages), written_then_kept, "the second run finds the page already in the folder");
    }
    pdf.assert_async().await;
    let names: Vec<String> = std::fs::read_dir(tmp.path().join("assets/imported"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".pdf"))
        .collect();
    assert_eq!(names, vec!["score.pdf".to_string()]);
    let index = std::fs::read_to_string(tmp.path().join("index.md")).unwrap();
    assert_eq!(index.matches("](./assets/imported/score.pdf)").count(), 2, "{index}");
}

/// Two sites imported into one folder: the second site's home is named after
/// its host, not numbered like a clash between two pages of one site, and it
/// stays the home page there (its title is the site's name, kept). A clash
/// between two other pages is still numbered, and a re-import adds no file.
#[tokio::test]
async fn a_second_sites_home_is_named_after_its_host() {
    async fn page(server: &mut mockito::ServerGuard, path: &str, title: &str, links: &str) -> mockito::Mock {
        server
            .mock("GET", path)
            .with_status(200)
            .with_header("content-type", "text/html")
            .with_body(format!(
                "<html><head><title>{title}</title></head><body><article><h1>{title} {path}</h1>\
                 <p>Real page body for {path}, long enough to be extracted as content.</p>{links}</article></body></html>"
            ))
            .create_async()
            .await
    }
    let mut newsletter = test_server().await;
    let mut portfolio = test_server().await;
    let _mocks = [
        page(&mut newsletter, "/", "Letters", "<a href=\"/blog/\">Blog</a>").await,
        page(&mut newsletter, "/blog/", "Letters", "").await,
        page(&mut portfolio, "/", "Studio Name", "<a href=\"/blog/\">Blog</a><a href=\"/about\">About</a>").await,
        page(&mut portfolio, "/blog/", "Studio Name", "").await,
        page(&mut portfolio, "/about", "Studio Name", "").await,
    ];
    let public = crate::system::address::AddressClass::Public;
    crate::vault::import::scrape::fetch::test_name_as("newsletter.example", &newsletter, public);
    crate::vault::import::scrape::fetch::test_name_as("www.portfolio.example", &portfolio, public);
    let at = |name: &str, server: &mockito::ServerGuard| format!("http://{name}:{}/", server.socket_address().port());

    let tmp = tempfile::tempdir().unwrap();
    let names = || {
        let mut names: Vec<String> = std::fs::read_dir(tmp.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".md"))
            .collect();
        names.sort();
        names
    };
    let expected = ["about.md", "blog 2.md", "blog.md", "index.md", "portfolio-example.md"];
    for (step, base) in [at("newsletter.example", &newsletter), at("www.portfolio.example", &portfolio), at("www.portfolio.example", &portfolio)].into_iter().enumerate() {
        let mut config = ScrapeConfig::new(base, tmp.path());
        config.recursive = true;
        scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
        if step > 0 {
            assert_eq!(names(), expected, "after import {}", step + 1);
        }
    }
    let home = std::fs::read_to_string(tmp.path().join("portfolio-example.md")).unwrap();
    assert!(home.contains("title: \"Studio Name\"\n"), "the second home keeps the site's name: {home}");
    let index = std::fs::read_to_string(tmp.path().join("index.md")).unwrap();
    assert!(index.contains("Letters"), "{index}");
}

/// Images and the cover on a nested page are named relative to that page, the
/// same as files — not only found again by moss's search fallback.
#[tokio::test]
async fn a_nested_pages_images_and_cover_are_page_relative() {
    let mut server = test_server().await;
    let base = server.url();
    let _home = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>Home body, long enough to be extracted as content.</p>\
             <a href=\"/events/2026/\">Events</a></article></body></html>",
        )
        .create_async()
        .await;
    let _events = server
        .mock("GET", "/events/2026/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>Events body, long enough to be extracted as content.</p>\
             <img src=\"/img/poster.png\" alt=\"Poster\"></article></body></html>",
        )
        .create_async()
        .await;
    let _poster = server
        .mock("GET", "/img/poster.png")
        .with_status(200)
        .with_header("content-type", "image/png")
        .with_body("png")
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    let md = std::fs::read_to_string(tmp.path().join("events/2026.md")).unwrap();
    assert!(md.contains("cover: \"../assets/imported/"), "{md}");
    assert!(md.contains("![Poster|](../assets/imported/"), "{md}");
}

/// A builder gives a page without its own share image the site's, the start
/// page's `og:image`. That page took no cover, even when it shows a picture.
#[tokio::test]
async fn a_page_whose_share_image_is_the_sites_takes_no_cover() {
    let mut server = test_server().await;
    let base = server.url();
    let page = |og: &str, body: &str| {
        format!("<html><head><meta property=\"og:image\" content=\"{og}\"></head><body><article>\
                 <p>{body} body, long enough to be extracted as content.</p></article></body></html>")
    };
    let mut mocks = Vec::new();
    for (path, html) in [
        ("/", page("/img/share.png", "Home <a href=\"/plain/\">Plain</a> <a href=\"/own/\">Own</a>")),
        ("/plain/", page("/img/share.png", "Plain <img src=\"/img/inline.png\" alt=\"Inline\">")),
        ("/own/", page("/img/own.png", "Own")),
    ] {
        mocks.push(server.mock("GET", path).with_status(200).with_header("content-type", "text/html").with_body(html).create_async().await);
    }
    for img in ["/img/share.png", "/img/inline.png", "/img/own.png"] {
        mocks.push(server.mock("GET", img).with_status(200).with_header("content-type", "image/png").with_body("png").create_async().await);
    }

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    let read = |name: &str| std::fs::read_to_string(tmp.path().join(name)).unwrap();
    assert!(read("index.md").contains("cover: "), "the start page keeps its own image: {}", read("index.md"));
    let plain = read("plain.md");
    assert!(!plain.contains("cover:") && plain.contains("![Inline|]("), "{plain}");
    assert!(read("own.md").contains("cover: "), "{}", read("own.md"));
}

/// An empty assets folder is a folder the build reports as holding nothing,
/// a second message after an import that went well.
#[tokio::test]
async fn a_page_with_no_media_leaves_no_assets_folder() {
    let mut server = test_server().await;
    let _page = server
        .mock("GET", "/plain/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body("<html><body><article><p>Plain body, long enough to be extracted as content.</p></article></body></html>")
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let config = ScrapeConfig::new(format!("{}/plain/", server.url()), tmp.path());
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    assert_eq!(res.total_pages, 1);
    assert!(!tmp.path().join("assets").exists(), "no media, no assets folder");
}

/// A lightbox image is both embedded and linked to itself. The media pass
/// downloads it once; the wrapping link must point at that copy too, not stay
/// a root-relative path to a file the folder does not serve.
#[tokio::test]
async fn an_image_that_is_embedded_and_linked_is_one_file_with_both_references_local() {
    let mut server = test_server().await;
    let base = server.url();
    let _index = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>Real page body, long enough to be extracted as content.</p>\
             <a href=\"/s/pic.png\"><img src=\"/s/pic.png\" alt=\"Pic\"></a></article></body></html>",
        )
        .create_async()
        .await;
    let pic = server
        .mock("GET", "/s/pic.png")
        .with_status(200)
        .with_header("content-type", "image/png")
        .with_body("png bytes")
        .expect(1)
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    scrape_to_folder(ScrapeConfig::new(format!("{base}/"), tmp.path()), |_| {})
        .await
        .expect("the crawl itself succeeds");
    pic.assert_async().await;

    let files: Vec<_> = std::fs::read_dir(tmp.path().join("assets/imported")).unwrap().collect();
    assert_eq!(files.len(), 1, "one file on disk: {files:?}");
    let index = std::fs::read_to_string(tmp.path().join("index.md")).unwrap();
    assert!(!index.contains("/s/pic.png"), "no reference may stay remote: {index}");
    let body = index.rsplit("---").next().unwrap();
    assert_eq!(body.matches("./assets/imported/").count(), 2, "image and link both local: {index}");
}

/// An image embedded as `pic.png?v=2` and lightbox-linked to the same URL is
/// keyed identically by both passes: one request, one file.
#[tokio::test]
async fn an_image_with_a_query_embedded_and_linked_is_downloaded_once() {
    let mut server = test_server().await;
    let base = server.url();
    let _index = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>Real page body, long enough to be extracted as content.</p>\
             <a href=\"/s/pic.png?v=2\"><img src=\"/s/pic.png?v=2\" alt=\"Pic\"></a></article></body></html>",
        )
        .create_async()
        .await;
    let pic = server
        .mock("GET", "/s/pic.png?v=2")
        .with_status(200)
        .with_header("content-type", "image/png")
        .with_body("png bytes")
        .expect(1)
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    scrape_to_folder(ScrapeConfig::new(format!("{base}/"), tmp.path()), |_| {})
        .await
        .expect("the crawl itself succeeds");
    pic.assert_async().await;
    let index = std::fs::read_to_string(tmp.path().join("index.md")).unwrap();
    assert!(!index.contains("pic.png?v=2"), "no reference may stay remote: {index}");
    assert_eq!(std::fs::read_dir(tmp.path().join("assets/imported")).unwrap().count(), 1);
}

/// A linked file over the size cap is not written, is counted on its own
/// (not as a skipped non-HTML page), and its link keeps pointing at the
/// original.
#[tokio::test]
async fn an_oversized_linked_file_is_counted_on_its_own_and_keeps_its_link() {
    let mut server = test_server().await;
    let base = server.url();
    let _index = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!(
            "<html><body><article><p>Real page body, long enough to be extracted as content.</p>\
             <a href=\"{base}/big.pdf\">Big</a></article></body></html>"
        ))
        .create_async()
        .await;
    let _big = server
        .mock("GET", "/big.pdf")
        .with_status(200)
        .with_header("content-type", "application/pdf")
        .with_body("%PDF-1.4 0123456789")
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.linked_file_max_bytes = 8;
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");

    assert_eq!(res.oversized_files, 1);
    assert_eq!(res.skipped_pages, 0);
    assert_eq!(res.linked_files_downloaded, 0);
    assert!(!tmp.path().join("assets/imported/big.pdf").exists());
    let index = std::fs::read_to_string(tmp.path().join("index.md")).unwrap();
    assert!(index.contains(&format!("]({base}/big.pdf)")), "{index}");
}

/// Gap: a page's link to a file on its own site (a score PDF, here) used to
/// be left pointing at a file the folder never got. The file is downloaded
/// once under its own name, and every link to it — absolute or root-relative,
/// from the home page or from a nested one — points at the copy by a path
/// relative to the page that holds the link.
#[tokio::test]
async fn linked_files_are_downloaded_once_and_linked_relative_to_each_page() {
    let mut server = test_server().await;
    let base = server.url();

    let home = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!(
            "<html><body><article><p>Home page body, long enough to be extracted as content.</p>\
             <a href=\"/files/score.pdf\">Score</a>\
             <a href=\"{base}/files/score.pdf#page=2\">Score, page two</a>\
             <a href=\"/music/live/\">Music</a>\
             </article></body></html>"
        ))
        .create_async()
        .await;
    let music = server
        .mock("GET", "/music/live/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>Music page body, long enough to be extracted as content.</p>\
             <a href=\"/files/score.pdf\">Score</a>\
             <a href=\"/files/Violin%20Part.PDF\">Violin</a>\
             <a href=\"/theme.css\">Theme</a>\
             </article></body></html>",
        )
        .create_async()
        .await;
    let score = server
        .mock("GET", "/files/score.pdf")
        .with_status(200)
        .with_header("content-type", "application/pdf")
        .with_body("%PDF-1.4 score")
        .expect(1)
        .create_async()
        .await;
    let violin = server
        .mock("GET", "/files/Violin%20Part.PDF")
        .with_status(200)
        .with_header("content-type", "application/pdf")
        .with_body("%PDF-1.4 violin")
        .expect(1)
        .create_async()
        .await;
    let css = server
        .mock("GET", "/theme.css")
        .with_status(200)
        .with_header("content-type", "text/css")
        .with_body("body{}")
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    home.assert_async().await;
    music.assert_async().await;
    score.assert_async().await;
    violin.assert_async().await;
    css.assert_async().await;

    assert_eq!(res.linked_files_downloaded, 2);
    assert_eq!(res.unreachable_files, 0);
    let assets = tmp.path().join("assets/imported");
    assert_eq!(std::fs::read(assets.join("score.pdf")).unwrap(), b"%PDF-1.4 score");
    assert_eq!(std::fs::read(assets.join("Violin Part.pdf")).unwrap(), b"%PDF-1.4 violin");

    let home_md = std::fs::read_to_string(tmp.path().join("index.md")).unwrap();
    assert!(home_md.contains("[Score](./assets/imported/score.pdf)"), "{home_md}");
    assert!(
        home_md.contains("[Score, page two](./assets/imported/score.pdf#page=2)"),
        "{home_md}"
    );
    let music_md = std::fs::read_to_string(tmp.path().join("music/live.md")).unwrap();
    assert!(music_md.contains("[Score](../assets/imported/score.pdf)"), "{music_md}");
    assert!(music_md.contains("[Violin](../assets/imported/Violin%20Part.pdf)"), "{music_md}");
    assert!(
        !music_md.contains("theme.css.md"),
        "a stylesheet link must not become a page link: {music_md}"
    );
}

/// Bug fix: a capped recursive crawl must say so in its own result, not
/// only via a process exit code, and must say how many discovered
/// in-scope URLs it left behind — before this fix `ScrapeResult` carried
/// no such signal at all.
#[tokio::test]
async fn a_capped_crawl_reports_the_cap_and_the_leftover_count() {
    let mut server = test_server().await;
    let base = server.url();

    let index_body = format!(
        "<html><body><article><p>Root page with enough words to be extracted.</p>\
         <a href=\"{base}/a\">A</a><a href=\"{base}/b\">B</a><a href=\"{base}/c\">C</a>\
         </article></body></html>"
    );
    let index = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(&index_body)
        .create_async()
        .await;
    let leaf = |name: &str| {
        format!(
            "<html><body><article><p>Leaf page {name}, long enough to be extracted as content.</p></article></body></html>"
        )
    };
    let _a = server
        .mock("GET", "/a")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(leaf("a"))
        .create_async()
        .await;
    let _b = server
        .mock("GET", "/b")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(leaf("b"))
        .create_async()
        .await;
    let _c = server
        .mock("GET", "/c")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(leaf("c"))
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    config.max_pages = Some(2);
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    index.assert_async().await;

    assert_eq!(res.total_pages, 2, "the cap stopped the crawl after exactly 2 pages");
    assert!(res.capped, "the result must say the cap is what stopped the crawl");
    assert_eq!(
        res.remaining_urls, 2,
        "two of the three discovered children were never visited"
    );

    let written: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("md"))
        .collect();
    assert_eq!(written.len(), 2, "the index plus exactly one child were written");
}

// ── canonical/body-hash duplicate detection (a recursive crawl's queue
// routinely fills with query-string variants of one page — a lightbox
// `?itemId=…`, a listing filter, a calendar export) ───────────────────

/// Rule 1: a chain of lightbox-style variants, each whose own `<link
/// rel="canonical">` names the one real gallery page, sits BETWEEN that
/// page and a second real page discovered only at the end of the chain.
/// A strict chain (each variant links only to the next) keeps the fetch
/// order deterministic, unlike sibling links pulled from one page's
/// `HashSet`. `max_pages` is set to 2 — the count of REAL pages: if a
/// duplicate consumed a cap slot, the cap would be reached mid-chain and
/// `/gallery/finale` would never be discovered at all. Since it does not, both
/// real pages import and the crawl finishes clean.
#[tokio::test]
async fn canonical_duplicates_are_not_written_and_do_not_consume_the_cap() {
    let mut server = test_server().await;
    let base = server.url();

    let gallery = server
        .mock("GET", "/gallery")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!(
            "<html><body><article><p>Real gallery page body, long enough to be \
             extracted as content.</p><a href=\"{base}/gallery?itemId=1\">Item 1</a>\
             </article></body></html>"
        ))
        .create_async()
        .await;
    let variant = |n: u32, next_href: &str| {
        format!(
            "<html><head><link rel=\"canonical\" href=\"{base}/gallery\"></head>\
             <body><article><p>Lightbox chrome around item {n}.</p>\
             <a href=\"{next_href}\">Next</a></article></body></html>"
        )
    };
    let item1 = server
        .mock("GET", "/gallery?itemId=1")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(variant(1, &format!("{base}/gallery?itemId=2")))
        .create_async()
        .await;
    let item2 = server
        .mock("GET", "/gallery?itemId=2")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(variant(2, &format!("{base}/gallery?itemId=3")))
        .create_async()
        .await;
    let item3 = server
        .mock("GET", "/gallery?itemId=3")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(variant(3, &format!("{base}/gallery/finale")))
        .create_async()
        .await;
    let finale = server
        .mock("GET", "/gallery/finale")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!(
            "<html><body><article><p>A second real page, discovered only past the \
             duplicate chain, long enough to be extracted as content.</p>\
             </article></body></html>"
        ))
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/gallery"), tmp.path());
    config.recursive = true;
    config.max_pages = Some(2);
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    gallery.assert_async().await;
    item1.assert_async().await;
    item2.assert_async().await;
    item3.assert_async().await;
    finale.assert_async().await;

    assert_eq!(res.total_pages, 2, "the gallery page and /gallery/finale are both written");
    assert_eq!(res.duplicate_pages, 3, "all three itemId variants are duplicates");
    assert_eq!(res.failed_pages, 0);
    assert_eq!(res.skipped_pages, 0);
    assert!(
        !res.capped,
        "three duplicates must not have consumed cap slots meant for /gallery/finale: {res:?}"
    );
    assert_eq!(res.remaining_urls, 0);

    let written: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("md"))
        .collect();
    assert_eq!(written.len(), 2, "no duplicate must ever reach disk");
}

/// Rule 2 (fallback for a page with no canonical of its own): a second
/// fetch of the SAME URL PATH — a query-string variant, `?ref=share` —
/// whose extracted BODY is byte-identical to an already-written page's
/// is a duplicate too. A chain (root → note-a → the query variant)
/// keeps every URL inside the crawl's scope and its fetch order
/// deterministic.
#[tokio::test]
async fn no_canonical_but_identical_body_at_the_same_path_is_a_duplicate() {
    let mut server = test_server().await;
    let base = server.url();
    let shared_body = "Shared identical content for the duplicate-body dedup test, \
         long enough to pass the content extraction scorer reliably.";

    let root = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!(
            "<html><body><article><p>Root page body, distinct from the shared \
             note content and long enough to be extracted.</p>\
             <a href=\"{base}/note-a\">A</a></article></body></html>"
        ))
        .create_async()
        .await;
    let note_a = server
        .mock("GET", "/note-a")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!(
            // The "Next" link sits in a <nav> OUTSIDE <article> — link
            // discovery reads the whole document, but content extraction
            // strips nav chrome, so note-a's extracted body still comes
            // out byte-identical to its own query-variant's.
            "<html><body><nav><a href=\"{base}/note-a?ref=share\">Next</a></nav>\
             <article><p>{shared_body}</p></article></body></html>"
        ))
        .create_async()
        .await;
    let note_a_variant = server
        .mock("GET", "/note-a?ref=share")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!(
            "<html><body><article><p>{shared_body}</p></article></body></html>"
        ))
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    root.assert_async().await;
    note_a.assert_async().await;
    note_a_variant.assert_async().await;

    assert_eq!(res.total_pages, 2, "the root and the first-seen note are written");
    assert_eq!(
        res.duplicate_pages, 1,
        "the byte-identical same-path query variant is a duplicate"
    );
    assert_eq!(res.failed_pages, 0);

    let written: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("md"))
        .collect();
    assert_eq!(written.len(), 2, "the duplicate body must never reach disk");
}

/// Rule 2 must never fire across two DIFFERENT paths, even when their
/// bodies are byte-identical: two real, distinct pages (different
/// addresses) that happen to share the same short templated body — the
/// shape a "coming soon" location stub takes — must both import.
#[tokio::test]
async fn identical_body_at_different_paths_both_import() {
    let mut server = test_server().await;
    let base = server.url();
    let stub_body = "Coming soon — check back later.";

    let root = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!(
            "<html><body><article><p>Root page, distinct from the stub pages \
             below and long enough to be extracted on its own.</p>\
             <a href=\"{base}/boston\">Boston</a>\
             <a href=\"{base}/chicago\">Chicago</a></article></body></html>"
        ))
        .create_async()
        .await;
    let boston = server
        .mock("GET", "/boston")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!("<html><body><article><p>{stub_body}</p></article></body></html>"))
        .create_async()
        .await;
    let chicago = server
        .mock("GET", "/chicago")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!("<html><body><article><p>{stub_body}</p></article></body></html>"))
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    root.assert_async().await;
    boston.assert_async().await;
    chicago.assert_async().await;

    assert_eq!(res.total_pages, 3, "the root and both distinct-path stubs all import");
    assert_eq!(
        res.duplicate_pages, 0,
        "different paths never collide, regardless of a shared body"
    );
    assert_eq!(res.failed_pages, 0);

    let written: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("md"))
        .collect();
    assert_eq!(written.len(), 3, "both stub pages must survive: {written:?}");
}

/// Negative case: two real, DISTINCT pages behind an old-CMS-style query
/// string (`?p=1` / `?p=2`), each self-canonical, must both import — the
/// design's whole point is that a blanket query-string strip would
/// wrongly collapse exactly this shape into one page. Both pages map to
/// the same on-disk filename (query strings never enter `url_to_file_path`),
/// so this also proves `rename_for_collision` is still load-bearing after
/// this fix, not a deletion candidate.
#[tokio::test]
async fn distinct_query_string_pages_with_self_canonicals_both_import() {
    let mut server = test_server().await;
    let base = server.url();

    let page1 = server
        .mock("GET", "/blog/?p=1")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!(
            "<html><head><link rel=\"canonical\" href=\"{base}/blog/?p=1\"></head>\
             <body><article><p>First real post, unique content A, long enough to be \
             extracted as the article body for page one.</p>\
             <a href=\"{base}/blog/?p=2\">Next</a></article></body></html>"
        ))
        .create_async()
        .await;
    let page2 = server
        .mock("GET", "/blog/?p=2")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!(
            "<html><head><link rel=\"canonical\" href=\"{base}/blog/?p=2\"></head>\
             <body><article><p>Second real post, unique content B, long enough to be \
             extracted as the article body for page two.</p></article></body></html>"
        ))
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/blog/?p=1"), tmp.path());
    config.recursive = true;
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    page1.assert_async().await;
    page2.assert_async().await;

    assert_eq!(res.total_pages, 2, "both distinct pages must import");
    assert_eq!(res.duplicate_pages, 0, "distinct self-canonicals are never duplicates");
    assert_eq!(res.failed_pages, 0);

    let written: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("md"))
        .collect();
    assert_eq!(
        written.len(),
        2,
        "both pages collide on filename (query strings aren't part of it) and must \
         survive via rename_for_collision: {written:?}"
    );
}

/// Rule 1 must compare only against identities already WRITTEN, never
/// against a target merely sitting in the queue: this page's own
/// canonical names a second page that this crawl goes on to discover and
/// queue, but that second page's own fetch then fails outright. If rule 1
/// had pre-emptively dropped this page on the bet that the queued target
/// would supply the content instead, that bet would have cost the only
/// real copy this crawl ever had of it — nothing would be written under
/// either URL. This page's own content must survive regardless.
#[tokio::test]
async fn a_page_is_written_when_its_own_canonical_target_later_fails_to_fetch() {
    let mut server = test_server().await;
    let base = server.url();

    // The start URL's own path is the crawl root ("/"), which is the
    // one case `is_within_scope` treats specially and admits every
    // same-host URL regardless of path — needed here so the linked
    // `/canonical-target` is actually queued rather than filtered out
    // as a sibling path outside the starting URL's own prefix.
    let variant = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!(
            "<html><head><link rel=\"canonical\" href=\"{base}/canonical-target\"></head>\
             <body><article><p>Real content that must survive even though its own \
             canonical tag names a page that will fail to load.</p>\
             <a href=\"{base}/canonical-target\">Canonical</a></article></body></html>"
        ))
        .create_async()
        .await;
    let canonical_target = server
        .mock("GET", "/canonical-target")
        .with_status(404)
        .with_body("not found")
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    variant.assert_async().await;
    canonical_target.assert_async().await;

    assert_eq!(res.total_pages, 1, "the variant's own real content is written");
    assert_eq!(res.broken_pages, 1, "the canonical target's own fetch failure is recorded");
    assert_eq!(res.duplicate_pages, 0, "nothing was dropped on a bet that never paid off");

    let written: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("md"))
        .collect();
    assert_eq!(written.len(), 1, "only the real page lands on disk");
    let bodies: Vec<String> =
        written.iter().map(|p| std::fs::read_to_string(p).unwrap()).collect();
    assert!(
        bodies.iter().any(|b| b.contains("Real content that must survive")),
        "the variant's real content must not have been discarded: {bodies:?}"
    );
}

// ── sitemap discovery (a crawl that only follows links never reaches a
// page nothing links to, and stops discovering new pages at all once
// the page cap is hit) ──────────────────────────────────────────────

#[tokio::test]
async fn a_sitemap_index_followed_by_a_sitemap_seeds_unlinked_pages() {
    let mut server = test_server().await;
    let base = server.url();

    let robots = server
        .mock("GET", "/robots.txt")
        .with_status(200)
        .with_body(format!("User-agent: *\nSitemap: {base}/sitemap-index.xml\n"))
        .create_async()
        .await;
    let sitemap_index = server
        .mock("GET", "/sitemap-index.xml")
        .with_status(200)
        .with_header("content-type", "application/xml")
        .with_body(format!(
            "<?xml version=\"1.0\"?>\
             <sitemapindex xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\
             <sitemap><loc>{base}/sitemap-1.xml</loc></sitemap>\
             </sitemapindex>"
        ))
        .create_async()
        .await;
    let sitemap_leaf = server
        .mock("GET", "/sitemap-1.xml")
        .with_status(200)
        .with_header("content-type", "application/xml")
        .with_body(format!(
            "<?xml version=\"1.0\"?>\
             <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\
             <url><loc>{base}/unlinked</loc></url>\
             </urlset>"
        ))
        .create_async()
        .await;
    let index = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>Root page with no link at all to the \
             sitemap-only page, long enough to be extracted as content.</p>\
             </article></body></html>",
        )
        .create_async()
        .await;
    let unlinked = server
        .mock("GET", "/unlinked")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>A page no crawlable link reaches, only the \
             sitemap declares it, long enough to be extracted as content.</p>\
             </article></body></html>",
        )
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    robots.assert_async().await;
    sitemap_index.assert_async().await;
    sitemap_leaf.assert_async().await;
    index.assert_async().await;
    unlinked.assert_async().await;

    assert_eq!(res.total_pages, 2, "the root and the unlinked sitemap page both import");
    assert_eq!(res.sitemap_urls, 1, "exactly one URL came from the sitemap");
    assert!(!res.sitemap_truncated);

    let unlinked_md = tmp.path().join("unlinked.md");
    assert!(unlinked_md.exists(), "the sitemap-only page must be written to disk");
}

#[tokio::test]
async fn sitemap_urls_beyond_the_link_cap_are_still_imported() {
    let mut server = test_server().await;
    let base = server.url();

    let robots = server
        .mock("GET", "/robots.txt")
        .with_status(200)
        .with_body(format!("Sitemap: {base}/sitemap.xml\n"))
        .create_async()
        .await;
    let sitemap = server
        .mock("GET", "/sitemap.xml")
        .with_status(200)
        .with_header("content-type", "application/xml")
        .with_body(format!(
            "<?xml version=\"1.0\"?>\
             <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\
             <url><loc>{base}/s1</loc></url><url><loc>{base}/s2</loc></url>\
             </urlset>"
        ))
        .create_async()
        .await;
    let index = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!(
            "<html><body><article><p>Root page with three discovered-only \
             links and no sitemap coverage of its own.</p>\
             <a href=\"{base}/d1\">D1</a><a href=\"{base}/d2\">D2</a>\
             <a href=\"{base}/d3\">D3</a></article></body></html>"
        ))
        .create_async()
        .await;
    let s1 = server
        .mock("GET", "/s1")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>Sitemap-only page one, long enough to be \
             extracted as real content for this test.</p></article></body></html>",
        )
        .create_async()
        .await;
    let s2 = server
        .mock("GET", "/s2")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>Sitemap-only page two, long enough to be \
             extracted as real content for this test.</p></article></body></html>",
        )
        .create_async()
        .await;
    // None of the three link-discovered-only children may ever be
    // fetched: the cap of 1 is used up by the root page alone, and a
    // sitemap-declared URL is never capped, so no cap "room" is ever
    // freed up for them.
    let d1 = server.mock("GET", "/d1").expect(0).create_async().await;
    let d2 = server.mock("GET", "/d2").expect(0).create_async().await;
    let d3 = server.mock("GET", "/d3").expect(0).create_async().await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    config.max_pages = Some(1);
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    robots.assert_async().await;
    sitemap.assert_async().await;
    index.assert_async().await;
    s1.assert_async().await;
    s2.assert_async().await;
    d1.assert_async().await;
    d2.assert_async().await;
    d3.assert_async().await;

    assert_eq!(
        res.total_pages, 3,
        "root plus both sitemap-declared pages import despite a page cap of 1"
    );
    assert!(res.capped, "the link-discovered children are still capped");
    assert_eq!(res.remaining_urls, 3, "all three discovered-only children are left behind");
    assert_eq!(res.sitemap_urls, 2);
}

#[tokio::test]
async fn a_sitemap_url_wins_survivor_choice_over_a_link_discovered_duplicate() {
    // The gap this fixes: `/aboutus`, reached only by a link, and
    // `/about`, reached only via the sitemap, are the SAME page —
    // `/aboutus` declares `/about` as its own canonical. Before this
    // fix `/about` was never even queued (nothing links to it), so
    // `/aboutus` was the only copy ever written. Seeding sitemap URLs
    // ahead of link-discovered ones means `/about` is written FIRST,
    // so rule 1 (compares only against identities already WRITTEN)
    // now correctly makes `/aboutus` the duplicate instead.
    let mut server = test_server().await;
    let base = server.url();

    let robots = server
        .mock("GET", "/robots.txt")
        .with_status(200)
        .with_body(format!("Sitemap: {base}/sitemap.xml\n"))
        .create_async()
        .await;
    let sitemap = server
        .mock("GET", "/sitemap.xml")
        .with_status(200)
        .with_header("content-type", "application/xml")
        .with_body(format!(
            "<?xml version=\"1.0\"?>\
             <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\
             <url><loc>{base}/about</loc></url>\
             </urlset>"
        ))
        .create_async()
        .await;
    let index = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!(
            "<html><body><article><p>Root page linking only to /aboutus, long \
             enough to be extracted as content on its own.</p>\
             <a href=\"{base}/aboutus\">About us</a></article></body></html>"
        ))
        .create_async()
        .await;
    let about = server
        .mock("GET", "/about")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>The real about page, reachable only \
             through the sitemap, long enough to be extracted.</p>\
             </article></body></html>",
        )
        .create_async()
        .await;
    let aboutus = server
        .mock("GET", "/aboutus")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!(
            "<html><head><link rel=\"canonical\" href=\"{base}/about\"></head>\
             <body><article><p>A link-discovered variant of the about page, \
             declaring the sitemap's URL as its own canonical.</p>\
             </article></body></html>"
        ))
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    robots.assert_async().await;
    sitemap.assert_async().await;
    index.assert_async().await;
    about.assert_async().await;
    aboutus.assert_async().await;

    assert_eq!(res.total_pages, 2, "the root and the sitemap's /about both import");
    assert_eq!(res.duplicate_pages, 1, "the link-discovered /aboutus is the duplicate");

    assert!(tmp.path().join("about.md").exists(), "the sitemap's own URL must survive");
    assert!(
        !tmp.path().join("aboutus.md").exists(),
        "the link-discovered duplicate must never reach disk"
    );
}

#[tokio::test]
async fn no_sitemap_gives_unchanged_behavior() {
    let mut server = test_server().await;
    let base = server.url();

    let robots = server.mock("GET", "/robots.txt").with_status(404).create_async().await;
    let sitemap = server.mock("GET", "/sitemap.xml").with_status(404).create_async().await;
    let index = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!(
            "<html><body><article><p>An ordinary root page with one ordinary \
             link, long enough to be extracted as content.</p>\
             <a href=\"{base}/a\">A</a></article></body></html>"
        ))
        .create_async()
        .await;
    let a = server
        .mock("GET", "/a")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>The one linked child page, long enough \
             to be extracted as content.</p></article></body></html>",
        )
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    robots.assert_async().await;
    sitemap.assert_async().await;
    index.assert_async().await;
    a.assert_async().await;

    assert_eq!(res.total_pages, 2, "the root and its one linked child import");
    assert_eq!(res.sitemap_urls, 0, "no sitemap was found");
    assert!(!res.sitemap_truncated);
    assert!(!res.capped);
    assert_eq!(res.duplicate_pages, 0);
    assert_eq!(res.failed_pages, 0);
}

/// The sitemap protocol lets a site serve its sitemap gzip-compressed
/// (`sitemap.xml.gz`) with no `Content-Encoding` header — ureq itself is
/// never built with gzip transfer-encoding support here, so this is the
/// only path that ever needs to inflate one. Detected by the gzip magic
/// bytes, not the `.gz` suffix, so this also covers a server that names
/// the compressed file plain `sitemap.xml`.
#[tokio::test]
async fn a_gzip_compressed_sitemap_is_still_discovered() {
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::io::Write;

    let mut server = test_server().await;
    let base = server.url();

    let sitemap_xml = format!(
        "<?xml version=\"1.0\"?>\
         <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\
         <url><loc>{base}/unlinked</loc></url>\
         </urlset>"
    );
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(sitemap_xml.as_bytes()).unwrap();
    let gz_body = encoder.finish().unwrap();

    let robots = server
        .mock("GET", "/robots.txt")
        .with_status(200)
        .with_body(format!("Sitemap: {base}/sitemap.xml.gz\n"))
        .create_async()
        .await;
    let sitemap = server
        .mock("GET", "/sitemap.xml.gz")
        .with_status(200)
        .with_header("content-type", "application/gzip")
        .with_body(gz_body)
        .create_async()
        .await;
    let index = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>Root page with no link at all to the \
             gzip-sitemap-only page, long enough to be extracted as content.</p>\
             </article></body></html>",
        )
        .create_async()
        .await;
    let unlinked = server
        .mock("GET", "/unlinked")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>A page declared only by the gzip-compressed \
             sitemap, long enough to be extracted as content.</p>\
             </article></body></html>",
        )
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    robots.assert_async().await;
    sitemap.assert_async().await;
    index.assert_async().await;
    unlinked.assert_async().await;

    assert_eq!(res.total_pages, 2, "the root and the gzip sitemap's page both import");
    assert_eq!(res.sitemap_urls, 1);
    assert!(tmp.path().join("unlinked.md").exists());
}

/// Regression guard: one corpus site's sitemap index lists a per-locale
/// sitemap for each UI language, and each `<url>` entry names its
/// sibling-locale URL via the sitemap protocol's own `hreflang`
/// extension — the exact shape found on a real site while building this
/// fix, where `/en/post` is a UI-language toggle over the SAME article
/// body as `/post`, each self-canonical (so canonical-identity dedup,
/// rule 1, does not collapse them on its own). Seeding both sitemaps'
/// URLs unfiltered would double-import the whole site. `/en/post` must
/// never even be fetched.
#[tokio::test]
async fn sitemap_locale_alternates_collapse_to_one_representative() {
    let mut server = test_server().await;
    let base = server.url();

    let robots = server
        .mock("GET", "/robots.txt")
        .with_status(200)
        .with_body(format!("Sitemap: {base}/sitemap-index.xml\n"))
        .create_async()
        .await;
    let sitemap_index = server
        .mock("GET", "/sitemap-index.xml")
        .with_status(200)
        .with_header("content-type", "application/xml")
        .with_body(format!(
            "<?xml version=\"1.0\"?>\
             <sitemapindex xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\
             <sitemap><loc>{base}/zh-sitemap.xml</loc></sitemap>\
             <sitemap><loc>{base}/en-sitemap.xml</loc></sitemap>\
             </sitemapindex>"
        ))
        .create_async()
        .await;
    let zh_sitemap = server
        .mock("GET", "/zh-sitemap.xml")
        .with_status(200)
        .with_header("content-type", "application/xml")
        .with_body(format!(
            "<?xml version=\"1.0\"?>\
             <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\" \
             xmlns:xhtml=\"http://www.w3.org/1999/xhtml\">\
             <url><loc>{base}/post</loc>\
             <xhtml:link rel=\"alternate\" hreflang=\"en\" href=\"{base}/en/post\"/>\
             </url></urlset>"
        ))
        .create_async()
        .await;
    let en_sitemap = server
        .mock("GET", "/en-sitemap.xml")
        .with_status(200)
        .with_header("content-type", "application/xml")
        .with_body(format!(
            "<?xml version=\"1.0\"?>\
             <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\" \
             xmlns:xhtml=\"http://www.w3.org/1999/xhtml\">\
             <url><loc>{base}/en/post</loc>\
             <xhtml:link rel=\"alternate\" hreflang=\"zh\" href=\"{base}/post\"/>\
             </url></urlset>"
        ))
        .create_async()
        .await;
    let index = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>Home page, unrelated to the locale-mirrored \
             article, long enough to be extracted as content.</p>\
             </article></body></html>",
        )
        .create_async()
        .await;
    let post = server
        .mock("GET", "/post")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>The article body, in its original \
             language, long enough to be extracted as content.</p>\
             </article></body></html>",
        )
        .create_async()
        .await;
    // The UI-language mirror must never be fetched at all — collapsed
    // away before the crawl's own queue is ever seeded.
    let en_post = server.mock("GET", "/en/post").expect(0).create_async().await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    robots.assert_async().await;
    sitemap_index.assert_async().await;
    zh_sitemap.assert_async().await;
    en_sitemap.assert_async().await;
    index.assert_async().await;
    post.assert_async().await;
    en_post.assert_async().await;

    assert_eq!(res.total_pages, 2, "the home page and the one representative article");
    assert_eq!(res.sitemap_urls, 1, "the locale mirror collapses into its sibling");
    assert!(
        !tmp.path().join("en/post.md").exists(),
        "the UI-language mirror must never be written"
    );
}

/// The regression the collapse alone didn't fix: a UI-language toggle
/// link, present on every page of the ORIGINAL locale, discovers the
/// same mirror the sitemap already named as an alternate — regardless
/// of collapsing the SEED list, a plain link-following crawl reached it
/// anyway. It must never be fetched via this path either.
#[tokio::test]
async fn a_link_discovered_locale_alternate_is_never_fetched() {
    let mut server = test_server().await;
    let base = server.url();

    let robots = server
        .mock("GET", "/robots.txt")
        .with_status(200)
        .with_body(format!("Sitemap: {base}/sitemap.xml\n"))
        .create_async()
        .await;
    let sitemap = server
        .mock("GET", "/sitemap.xml")
        .with_status(200)
        .with_header("content-type", "application/xml")
        .with_body(format!(
            "<?xml version=\"1.0\"?>\
             <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\" \
             xmlns:xhtml=\"http://www.w3.org/1999/xhtml\">\
             <url><loc>{base}/post</loc>\
             <xhtml:link rel=\"alternate\" hreflang=\"en\" href=\"{base}/en/post\"/>\
             </url></urlset>"
        ))
        .create_async()
        .await;
    // The home page carries the same per-page language-toggle link a
    // real bilingual site puts on every page — an ordinary, in-scope,
    // crawlable link straight to the mirror the sitemap already named.
    let index = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!(
            "<html><body><article><p>Home page linking to the language \
             toggle, long enough to be extracted as content.</p>\
             <a href=\"{base}/en/post\">EN</a></article></body></html>"
        ))
        .create_async()
        .await;
    let post = server
        .mock("GET", "/post")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>The article body, in its original \
             language, long enough to be extracted as content.</p>\
             </article></body></html>",
        )
        .create_async()
        .await;
    // Must never be fetched via the link either, not just unseeded.
    let en_post = server.mock("GET", "/en/post").expect(0).create_async().await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    robots.assert_async().await;
    sitemap.assert_async().await;
    index.assert_async().await;
    post.assert_async().await;
    en_post.assert_async().await;

    assert_eq!(res.total_pages, 2, "the home page and the one representative article");
    assert_eq!(
        res.duplicate_pages, 1,
        "the link-discovered mirror counts as a duplicate, once"
    );
    assert!(
        !tmp.path().join("en/post.md").exists(),
        "the link-discovered mirror must never be written"
    );
}

/// Negative case: the block list is exactly what the sitemap declares as
/// an alternate, never a `/en/`-prefix heuristic. A second English page
/// with no declared `zh` counterpart — linked from the same home page
/// that links to the real alternate — must still be crawled normally.
#[tokio::test]
async fn a_link_to_a_non_alternate_page_under_the_same_locale_prefix_is_still_followed() {
    let mut server = test_server().await;
    let base = server.url();

    let robots = server
        .mock("GET", "/robots.txt")
        .with_status(200)
        .with_body(format!("Sitemap: {base}/sitemap.xml\n"))
        .create_async()
        .await;
    let sitemap = server
        .mock("GET", "/sitemap.xml")
        .with_status(200)
        .with_header("content-type", "application/xml")
        .with_body(format!(
            "<?xml version=\"1.0\"?>\
             <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\" \
             xmlns:xhtml=\"http://www.w3.org/1999/xhtml\">\
             <url><loc>{base}/post</loc>\
             <xhtml:link rel=\"alternate\" hreflang=\"en\" href=\"{base}/en/post\"/>\
             </url></urlset>"
        ))
        .create_async()
        .await;
    let index = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!(
            "<html><body><article><p>Home page linking to an English-only \
             page the sitemap never names as anyone's alternate, long \
             enough to be extracted as content.</p>\
             <a href=\"{base}/en/other\">English-only page</a></article></body></html>"
        ))
        .create_async()
        .await;
    let post = server
        .mock("GET", "/post")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>The article body, in its original \
             language, long enough to be extracted as content.</p>\
             </article></body></html>",
        )
        .create_async()
        .await;
    // Same `/en/` prefix as the real alternate, but never declared as
    // one — must be fetched normally, proving the rule isn't a prefix
    // heuristic.
    let en_other = server
        .mock("GET", "/en/other")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>An English-only page with no zh \
             counterpart in the sitemap, long enough to be extracted.</p>\
             </article></body></html>",
        )
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    robots.assert_async().await;
    sitemap.assert_async().await;
    index.assert_async().await;
    post.assert_async().await;
    en_other.assert_async().await;

    assert_eq!(res.total_pages, 3, "the home page, the article, and the non-alternate page");
    assert_eq!(res.duplicate_pages, 0, "nothing here is a declared duplicate");
    assert!(
        tmp.path().join("en/other.md").exists(),
        "a page under the same prefix but not a declared alternate must still import"
    );
}

/// A block drawn as a heading by font size alone is written as one and listed
/// in the run summary under its page.
#[tokio::test]
async fn blocks_read_as_headings_by_size_reach_the_scrape_result() {
    let mut server = test_server().await;
    let base = server.url();
    let index = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><head><style>h1{font-size:40px}.t{font-size:40px}.s{font-size:14px}</style></head><body><article>\
             <div class=\"t\">Our rules</div>\
             <p class=\"s\">Real page body, long enough to be extracted as content by the scorer without any trouble at all.</p>\
             <p class=\"s\">A second paragraph of the same small size, so the small size is the one the page reads in.</p>\
             </article></body></html>",
        )
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let res = scrape_to_folder(ScrapeConfig::new(format!("{base}/"), tmp.path()), |_| {})
        .await
        .expect("the crawl itself succeeds");
    index.assert_async().await;

    assert_eq!(res.sized_headings, vec![PageGap { page: "/".into(), kinds: vec!["h1: Our rules".into()] }]);
}

/// Widgets found while composing a page reach the run summary: a hosted
/// iframe is carried as a link, a contact form with no address anywhere is
/// dropped and counted — and neither leaves a trace in the written page.
#[tokio::test]
async fn widget_counts_reach_the_scrape_result() {
    let mut server = test_server().await;
    let base = server.url();
    let index = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><body><article><p>Real page body, long enough to be extracted as content \
             by the scorer without any trouble at all.</p>\
             <iframe src=\"https://pay.example/donate/123\" title=\"Give\"></iframe>\
             <form action=\"/send\"><input name=\"name\"><textarea name=\"m\"></textarea></form>\
             </article></body></html>",
        )
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let res = scrape_to_folder(ScrapeConfig::new(format!("{base}/"), tmp.path()), |_| {})
        .await
        .expect("the crawl itself succeeds");
    index.assert_async().await;

    assert_eq!(widget_kinds(&res.widget_carries), 1);
    assert_eq!(widget_kinds(&res.widget_gaps), 1);
    assert_eq!(res.widget_gaps, vec![PageGap { page: "/".into(), kinds: vec!["contact form".into()] }]);
    let note = std::fs::read_dir(tmp.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.extension().and_then(|x| x.to_str()) == Some("md"))
        .expect("the page is written");
    let body = std::fs::read_to_string(note).unwrap();
    assert!(body.contains("[Give](https://pay.example/donate/123)"), "{body}");
    assert!(!body.contains("<form"), "{body}");
}

/// A recursive crawl ends with `children: false` on the pages that are folder
/// indexes — the root, and `events` because `events/` exists — and nowhere
/// else. The folder is written after its page here (`events.md` lands before
/// `events/2026/one.md`), which is why the decision is made after the crawl.
#[tokio::test]
async fn a_recursive_crawl_marks_folder_indexes_children_false_and_leaves_leaves_alone() {
    let mut server = test_server().await;
    let page = |links: &str| {
        format!(
            "<html><body><article><p>Page body, long enough to be extracted as content \
             by the generic scorer.</p>{links}</article></body></html>"
        )
    };
    let mut mocks = Vec::new();
    for (path, body) in [
        ("/", page("<a href=\"/events\">Events</a> <a href=\"/about\">About</a>")),
        ("/events", page("<a href=\"/events/2026/one\">One</a>")),
        ("/events/2026/one", page("")),
        ("/about", page("")),
    ] {
        mocks.push(
            server
                .mock("GET", path)
                .with_status(200)
                .with_header("content-type", "text/html")
                .with_body(body)
                .create_async()
                .await,
        );
    }

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{}/", server.url()), tmp.path());
    config.recursive = true;
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    assert_eq!(res.total_pages, 4);

    let read = |rel: &str| std::fs::read_to_string(tmp.path().join(rel)).unwrap();
    for rel in ["index.md", "events.md"] {
        assert!(read(rel).contains("\nchildren: false\n---\n"), "{rel}:\n{}", read(rel));
    }
    for rel in ["about.md", "events/2026/one.md"] {
        assert!(!read(rel).contains("children"), "{rel}:\n{}", read(rel));
    }
}

/// No page declares its site name (no `og:site_name`, no JSON-LD), but the home
/// page's title is the name and every other page's `<title>` ends in it — the
/// crawl strips it from those once it has seen them all.
#[tokio::test]
async fn a_title_segment_shared_by_every_crawled_page_is_stripped() {
    let mut server = test_server().await;
    let page = |title: &str, links: &str| {
        format!(
            "<html><head><title>{title}</title></head><body><article><p>Page body, long \
             enough to be extracted as content by the generic scorer.</p>{links}</article>\
             </body></html>"
        )
    };
    let mut mocks = Vec::new();
    for (path, body) in [
        ("/", page("Studio Name", "<a href=\"/about\">A</a> <a href=\"/press\">P</a>")),
        ("/about", page("About | Studio Name", "")),
        ("/press", page("Press | Studio Name", "")),
    ] {
        mocks.push(
            server
                .mock("GET", path)
                .with_status(200)
                .with_header("content-type", "text/html")
                .with_body(body)
                .create_async()
                .await,
        );
    }

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{}/", server.url()), tmp.path());
    config.recursive = true;
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    assert_eq!(res.total_pages, 3);

    for (rel, want) in [("index.md", "Studio Name"), ("about.md", "About"), ("press.md", "Press")] {
        let md = std::fs::read_to_string(tmp.path().join(rel)).unwrap();
        assert!(md.contains(&format!("title: \"{want}\"\n")), "{rel}:\n{md}");
    }
}

/// moss renders the page title itself, so an imported body that opens with the
/// same heading prints it twice. The heading goes; a later heading stays.
#[tokio::test]
async fn a_body_heading_repeating_the_title_is_not_imported() {
    let mut server = test_server().await;
    let page = server
        .mock("GET", "/about")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(
            "<html><head><title>Our Story</title></head><body><article>\
             <h1>Our Story</h1><p>First paragraph, long enough to be extracted as content.</p>\
             <h2>Later</h2><p>Second paragraph under a later heading.</p></article></body></html>",
        )
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let config = ScrapeConfig::new(format!("{}/about", server.url()), tmp.path());
    scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    page.assert_async().await;

    let note = std::fs::read_to_string(tmp.path().join("about.md")).unwrap();
    assert!(note.contains("title: \"Our Story\""), "{note}");
    assert!(!note.contains("# Our Story"), "the title is not repeated in the body: {note}");
    assert!(note.contains("## Later"), "a later heading stays: {note}");
}

/// The single-file arm never runs the crawl's finishing pass, so the note
/// composer drops the repeated heading itself, site name included.
#[test]
fn a_composed_note_drops_a_heading_that_repeats_the_title_without_its_site_name() {
    let html = r#"<html><head><title>Our Story | Studio Name</title>
        <meta property="og:site_name" content="Studio Name"></head><body><article>
        <h2>Our Story | Studio Name</h2><p>First paragraph, long enough to be extracted as content.</p>
        <h2>Our Story</h2><p>Second paragraph under a later heading.</p></article></body></html>"#;
    let mut article = crate::vault::import::scrape::converter::extract_article(html, "https://example.test/about");
    let note = compose_note(&mut article, &HashMap::new(), None, "https://example.test/about", None)
        .expect("a note");
    assert!(note.contains("title: \"Our Story\""), "{note}");
    assert_eq!(note.matches("Our Story").count(), 2, "title once, later heading once: {note}");
    assert!(!note.contains("## Our Story | Studio Name"), "{note}");
}

/// A page whose `<title>` is a name the builder keeps internally and never
/// shows takes its visible leading heading as the title.
#[test]
fn a_composed_note_takes_the_heading_when_the_title_is_never_shown() {
    let html = r#"<html><head><title>T_Winter_Tale_S</title></head><body><article>
        <h2>The Winter's Tale</h2><p>First paragraph, long enough to be extracted as content.</p>
        <p>Second paragraph of the same page.</p></article></body></html>"#;
    let mut article = crate::vault::import::scrape::converter::extract_article(html, "https://example.test/work");
    let note = compose_note(&mut article, &HashMap::new(), None, "https://example.test/work", None)
        .expect("a note");
    assert!(note.contains("title: \"The Winter's Tale\""), "{note}");
    assert!(!note.contains("## The Winter's Tale"), "{note}");
    assert!(!note.contains("T_Winter_Tale_S"), "{note}");
}

#[test]
fn a_link_to_a_page_that_left_the_site_uses_its_destination() {
    let left = HashMap::from([("https://source.test/r/abc".into(), "https://example.test/r/abc".into())]);
    let note = super::super::writer::rewrite_links(
        "[Survey](/r/abc#answer) and [About](./about.md) and [again](/r/abc)\n",
        "https://source.test/", "index.md", &HashMap::new(), &left, None,
    );
    assert_eq!(note, "[Survey](https://example.test/r/abc#answer) and [About](./about.md) and [again](https://example.test/r/abc)\n");
}

const LEAF_BODY: &str = "Page body, long enough to be extracted as content by the generic scorer.";

fn leaf_page(title: &str, extra: &str) -> String {
    format!(
        "<html><head><title>{title}</title></head><body><article><p>{LEAF_BODY} {extra}</p>\
         </article></body></html>"
    )
}

async fn crawl_leaves(server: &mockito::ServerGuard, out: &Path) {
    let mut config = ScrapeConfig::new(format!("{}/", server.url()), out);
    config.recursive = true;
    scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
}

fn read_leaf(out: &Path, rel: &str) -> String {
    std::fs::read_to_string(out.join(rel)).unwrap()
}

#[test]
fn a_link_is_relative_to_the_page_that_holds_it() {
    assert_eq!(super::super::writer::relative_path("index.md", "about.md"), "./about.md");
    assert_eq!(super::super::writer::relative_path("notes/first.md", "about.md"), "../about.md");
    assert_eq!(super::super::writer::relative_path("notes/first.md", "notes/second.md"), "./second.md");
    assert_eq!(super::super::writer::relative_path("notes/index.md", "notes/2024/post.md"), "./2024/post.md");
    assert_eq!(super::super::writer::relative_path("a/b/c.md", "a/x.md"), "../x.md");
}

/// A crawl of `/`, `/notes/` (with `/notes/first/` under it) and `/about/`:
/// the collection keeps its folder and index, the leaves become files, and a
/// link from a nested leaf names the file that exists.
#[tokio::test]
async fn a_page_with_nothing_under_it_is_a_file_and_links_follow_the_final_paths() {
    let mut server = test_server().await;
    let base = server.url();
    let pages = [
        ("/", leaf_page("Example Journal", &format!("<a href=\"{base}/notes/\">N</a> <a href=\"{base}/about/\">A</a>"))),
        ("/notes/", leaf_page("Notes", &format!("<a href=\"{base}/notes/first/\">F</a>"))),
        (
            "/notes/first/",
            leaf_page(
                "First",
                &format!("<a href=\"{base}/about/\">About</a> <a href=\"{base}/\">Home</a> <img src=\"/img/pic.png\" alt=\"Pic\">"),
            ),
        ),
        ("/about/", leaf_page("About", "")),
    ];
    let mut mocks = Vec::new();
    for (path, body) in &pages {
        mocks.push(
            server.mock("GET", *path).with_status(200).with_header("content-type", "text/html")
                .with_body(body).create_async().await,
        );
    }
    mocks.push(
        server.mock("GET", "/img/pic.png").with_status(200).with_header("content-type", "image/png")
            .with_body("png").create_async().await,
    );
    let tmp = tempfile::tempdir().unwrap();
    crawl_leaves(&server, tmp.path()).await;

    for rel in ["index.md", "notes/index.md", "notes/first.md", "about.md"] {
        assert!(tmp.path().join(rel).is_file(), "{rel} missing");
    }
    assert!(!tmp.path().join("about").exists(), "an emptied folder is removed");
    assert!(!tmp.path().join("notes/first").exists());
    let first = read_leaf(tmp.path(), "notes/first.md");
    assert!(first.contains("[About](../about.md)"), "{first}");
    assert!(first.contains("[Home](../index.md)"), "{first}");
    assert!(first.contains("![Pic|](../assets/imported/"), "media follows the page up a level: {first}");
    let home = read_leaf(tmp.path(), "index.md");
    assert!(home.contains("(./notes/index.md)") && home.contains("(./about.md)"), "{home}");
}

/// Root-level posts become nav candidates in moss's organized mode, so a menu
/// of two pages must leave the posts out of the bar.
#[tokio::test]
async fn leaf_pages_that_become_root_level_files_stay_out_of_the_nav_bar() {
    let mut server = test_server().await;
    let base = server.url();
    let home = format!(
        "<html><head><title>Example Journal</title></head><body><header><nav>\
         <a href=\"{base}/about/\">About</a><a href=\"{base}/notes/\">Notes</a></nav></header>\
         <article><p>{LEAF_BODY} <a href=\"{base}/hello/\">Hello</a> <a href=\"{base}/notes/first/\">F</a></p></article></body></html>"
    );
    let mut mocks = Vec::new();
    for (path, body) in [
        ("/", home),
        ("/about/", leaf_page("About", "")),
        ("/notes/", leaf_page("Notes", &format!("<a href=\"{base}/notes/first/\">F</a>"))),
        ("/notes/first/", leaf_page("First", "")),
        ("/hello/", leaf_page("Hello", "")),
    ] {
        mocks.push(
            server.mock("GET", path).with_status(200).with_header("content-type", "text/html")
                .with_body(body).create_async().await,
        );
    }
    let tmp = tempfile::tempdir().unwrap();
    crawl_leaves(&server, tmp.path()).await;

    assert!(read_leaf(tmp.path(), "about.md").contains("\nnav: true\n"));
    assert!(read_leaf(tmp.path(), "hello.md").contains("\nnav: false\n"), "{}", read_leaf(tmp.path(), "hello.md"));
    assert!(!read_leaf(tmp.path(), "notes/first.md").contains("nav:"));
}

/// With no menu in the source at all, a root-level leaf still must not turn
/// into a nav item just because the site has a content folder.
#[tokio::test]
async fn a_site_without_a_menu_gets_no_nav_bar_from_its_root_level_leaves() {
    let mut server = test_server().await;
    let base = server.url();
    let home = format!(
        "<html><head><title>Example Journal</title></head><body><article><p>{LEAF_BODY} \
         <a href=\"{base}/hello/\">Hello</a> <a href=\"{base}/notes/first/\">F</a></p></article></body></html>"
    );
    let mut mocks = Vec::new();
    for (path, body) in [
        ("/", home),
        ("/notes/first/", leaf_page("First", "")),
        ("/hello/", leaf_page("Hello", "")),
    ] {
        mocks.push(
            server.mock("GET", path).with_status(200).with_header("content-type", "text/html")
                .with_body(body).create_async().await,
        );
    }
    let tmp = tempfile::tempdir().unwrap();
    crawl_leaves(&server, tmp.path()).await;

    assert!(tmp.path().join("notes/first.md").is_file());
    assert!(read_leaf(tmp.path(), "hello.md").contains("\nnav: false\n"), "{}", read_leaf(tmp.path(), "hello.md"));
}

/// Only a link the import wrote to a page it wrote is rewritten: code, and a
/// link to a file that is not an imported page, stay as they were.
#[test]
fn links_in_code_and_to_pages_the_import_did_not_write_are_left_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let body = "---\ntitle: \"First\"\n---\n\n[real](https://example.test/about/) and [mine](./notes.md) and `[x](https://example.test/about/)`.\n\n```\n[y](https://example.test/about/)\n![z](./assets/imported/p.png)\n```\n";
    let pages = vec![
        PendingPage::new("https://example.test/notes/first/", body).unwrap(),
        PendingPage::new("https://example.test/about/", "About").unwrap(),
    ];
    let paths = OutputPaths::reserve(tmp.path(), &UrlScope::new("https://example.test/").unwrap(), &pages).unwrap();
    let (written, _) = paths.write(tmp.path(), &pages, &HashMap::new(), true).unwrap();
    assert_eq!(written[0], "notes/first.md");
    let got = std::fs::read_to_string(tmp.path().join(&written[0])).unwrap();
    assert_eq!(got, body.replace("[real](https://example.test/about/)", "[real](../about.md)"));
}

/// A link's title (`[text](url "title")` once converted) stays a title after
/// the in-scope rewrite instead of becoming part of the destination path.
#[tokio::test]
async fn a_titled_in_scope_link_keeps_its_title_out_of_the_rewritten_path() {
    let mut server = test_server().await;
    let base = server.url();
    let page = |links: &str| {
        format!(
            "<html><head><title>Example Notes</title></head><body><article><h1>Example Notes</h1>\
             <p>{links} Some body text long enough for the content extraction scorer to keep.</p>\
             </article></body></html>"
        )
    };
    let _root = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(page(&format!("<a href=\"{base}/b/\" title=\"link-to-b\">the second page</a>")))
        .create_async()
        .await;
    let _b = server
        .mock("GET", "/b/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(page("Second page."))
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    scrape_to_folder(config, |_| {}).await.expect("the crawl succeeds");

    let all: String = walkdir::WalkDir::new(tmp.path())
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("md"))
        .map(|e| std::fs::read_to_string(e.path()).unwrap())
        .collect();
    assert!(all.contains("the second page]("), "{all}");
    assert!(all.contains(" \"link-to-b\")"), "the title survives: {all}");
    assert!(!all.contains("%20"), "the title must not be folded into the path: {all}");
}

/// A hosted builder's template puts a cart link in every page's header. The
/// site has no store, so `/cart` has no article and a crawl that followed it
/// wrote a failure stub into the site. The link is recognised by the
/// builder's markup, so a cart URL the author links from the body still works.
#[tokio::test]
async fn a_builders_cart_link_in_the_header_is_not_crawled_or_stubbed() {
    let mut server = test_server().await;
    let header = "<header><a href=\"/cart\" class=\"sqs-custom-cart icon--cart\">Cart</a></header>";
    let page = |title: &str, extra: &str| {
        format!(
            "<html><head><title>{title}</title></head><body>{header}<article><p>{LEAF_BODY} {extra}</p>\
             </article></body></html>"
        )
    };
    let mut mocks = Vec::new();
    for (path, body) in [("/", page("Example Home", "<a href=\"/about\">About</a>")), ("/about", page("About", ""))] {
        mocks.push(
            server.mock("GET", path).with_status(200).with_header("content-type", "text/html")
                .with_body(body).create_async().await,
        );
    }
    let cart = server.mock("GET", "/cart").with_status(404).expect(0).create_async().await;
    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{}/", server.url()), tmp.path());
    config.recursive = true;
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");

    cart.assert_async().await;
    assert_eq!(res.failed_pages, 0, "the cart link is not a failed page");
    assert!(!tmp.path().join("cart.md").exists(), "no stub page for the cart");
    assert!(tmp.path().join("about.md").exists(), "an ordinary page is still crawled");
}

/// The same URL linked from the article body is an ordinary link and is followed.
#[tokio::test]
async fn a_cart_url_linked_from_the_body_is_still_crawled() {
    let mut server = test_server().await;
    let home = leaf_page("Example Home", "<a href=\"/cart\">Our cart of crafts</a>");
    let mut mocks = Vec::new();
    for (path, body) in [("/", home), ("/cart", leaf_page("Cart of crafts", ""))] {
        mocks.push(
            server.mock("GET", path).with_status(200).with_header("content-type", "text/html")
                .with_body(body).expect_at_least(1).create_async().await,
        );
    }
    let tmp = tempfile::tempdir().unwrap();
    crawl_leaves(&server, tmp.path()).await;
    for m in &mocks {
        m.assert_async().await;
    }
    assert!(tmp.path().join("cart.md").exists());
}

fn bookmark_card(href: &str, title: &str, description: &str) -> String {
    format!(
        r#"<figure class="kg-card kg-bookmark-card"><a class="kg-bookmark-container" href="{href}"><div class="kg-bookmark-content"><div class="kg-bookmark-title">{title}</div><div class="kg-bookmark-description">{description}</div><div class="kg-bookmark-metadata"><img class="kg-bookmark-icon" src="https://notes.example.test/favicon.png"><span class="kg-bookmark-author">Example Notes</span><span class="kg-bookmark-publisher">Publisher Line</span></div></div><div class="kg-bookmark-thumbnail"><img src="https://notes.example.test/content/{title}.jpg" alt=""></div></a></figure>"#
    )
}

/// A link-preview card is one paragraph with one link, so markdown can parse
/// it and an in-scope target is rewritten like any other in-scope link.
#[test]
fn a_link_preview_card_becomes_one_block_link() {
    let html = format!(
        r#"<html><head><title>Example Notes</title></head><body><article><p>Intro paragraph, long enough to be extracted as content.</p>{}{}</article></body></html>"#,
        bookmark_card("https://notes.example.test/second-draft/", "SecondDraft", "A note about drafts."),
        bookmark_card("https://other.example.test/essay", "OutsideEssay", "An essay elsewhere."),
    );
    let scope = UrlScope::new("https://notes.example.test/").unwrap();
    let mut article = crate::vault::import::scrape::converter::extract_article(&html, "https://notes.example.test/first-light/");
    let note = compose_note(
        &mut article,
        &HashMap::new(),
        None,
        "https://notes.example.test/first-light/",
        Some(&scope),
    )
    .expect("a note");
    let paths = HashMap::from([("https://notes.example.test/second-draft".into(), "second-draft.md".into())]);
    let note = super::super::writer::rewrite_links(&note, "https://notes.example.test/first-light/", "first-light.md", &paths, &HashMap::new(), None);
    assert!(note.contains("](./second-draft.md)"), "{note}");
    assert!(note.contains("](https://other.example.test/essay)"), "{note}");
    assert!(note.contains("SecondDraft](./second-draft.md)\n\nA note about drafts."), "{note}");
    assert!(note.contains("OutsideEssay](https://other.example.test/essay)\n\nAn essay elsewhere."), "{note}");
    assert!(!note.contains("Publisher Line") && !note.contains("favicon"), "{note}");
    for line in note.lines().filter(|l| l.contains('[')) {
        assert_eq!(line.matches('[').count(), line.matches(']').count(), "a link opened and not closed: {line}");
    }
    assert_eq!(note.matches("](./second-draft").count(), 1, "{note}");
    let picture_link = super::super::writer::rewrite_links("[![](a.jpg)](https://notes.example.test/second-draft/)", "https://notes.example.test/", "index.md", &paths, &HashMap::new(), None);
    assert_eq!(picture_link, "[![](a.jpg)](./second-draft.md)");
}

/// The caption a writer puts under a link-preview card is their own words, kept
/// after the card with its inline links.
#[test]
fn a_link_preview_cards_caption_is_kept() {
    let card = bookmark_card("https://other.example.test/guide", "FieldGuide", "A guide elsewhere.").replace(
        "kg-bookmark-card\"",
        "kg-bookmark-card kg-card-hascaption\"",
    );
    let card = card.replace("</a></figure>", r#"</a><figcaption>A short guide, <em>read it</em> with <a href="https://other.example.test/notes">the notes</a>.</figcaption></figure>"#);
    let html = format!(
        r#"<html><head><title>Example Notes</title></head><body><article><p>Intro paragraph, long enough to be extracted as content.</p>{card}</article></body></html>"#
    );
    let mut article = crate::vault::import::scrape::converter::extract_article(&html, "https://notes.example.test/first-light/");
    let note = compose_note(&mut article, &HashMap::new(), None, "https://notes.example.test/first-light/", None).expect("a note");
    assert!(
        note.contains("A guide elsewhere.\n\nA short guide, *read it* with [the notes](https://other.example.test/notes)."),
        "{note}"
    );
}

/// A platform's outbound `?ref=<own host>` tag is dropped from every link;
/// every other parameter, the fragment and a `ref` naming someone else stay.
#[test]
fn a_composed_note_drops_the_platforms_own_ref_tag_from_outbound_links() {
    let html = r#"<html><body><article><p>Intro paragraph, long enough to be extracted as content.</p>
        <p><a href="https://other.example.test/page?ref=notes.example.test#faq">one</a>
        <a href="https://other.example.test/page?a=1&amp;ref=www.notes.example.test">two</a>
        <a href="https://other.example.test/page?ref=notes.example.test">three</a>
        <a href="https://other.example.test/page?ref=someone-else.test">four</a></p></article></body></html>"#;
    let scope = UrlScope::new("https://notes.example.test/").unwrap();
    let mut article = crate::vault::import::scrape::converter::extract_article(html, "https://notes.example.test/first-light/");
    let note = compose_note(
        &mut article,
        &HashMap::new(),
        None,
        "https://notes.example.test/first-light/",
        Some(&scope),
    )
    .expect("a note");
    assert!(note.contains("](https://other.example.test/page#faq)"), "{note}");
    assert!(note.contains("](https://other.example.test/page?a=1)"), "{note}");
    assert!(note.contains("](https://other.example.test/page)"), "{note}");
    assert!(note.contains("](https://other.example.test/page?ref=someone-else.test)"), "{note}");
}

/// A same-site link that redirects off the site, or to a mail address, is
/// rewritten to where it leads; no stub is written and nothing off the site
/// is requested.
#[tokio::test]
async fn a_tracking_link_is_rewritten_to_its_destination() {
    let mut server = test_server().await;
    let base = server.url();
    let _page = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!(
            "<html><body><article><p>Intro paragraph, long enough to be extracted as content.</p>\
             <p><a href=\"{base}/r/a1\">Fill in the form</a> or <a href=\"{base}/r/b2\">write to us</a>,\
             <a href=\"{base}/r/c3\">with a subject</a> or <a href=\"{base}/r/d4\">by phone</a>.</p>\
             </article></body></html>"
        ))
        .create_async()
        .await;
    let _form = server
        .mock("GET", "/r/a1")
        .with_status(302)
        .with_header("Location", "https://other.example.test/form?ref=127.0.0.1")
        .create_async()
        .await;
    let _mail = server
        .mock("GET", "/r/b2")
        .with_status(302)
        .with_header("Location", "mailto:editor@example.test")
        .create_async()
        .await;

    let _subject = server
        .mock("GET", "/r/c3")
        .with_status(302)
        .with_header("Location", "mailto:editor@example.test?subject=Hello there")
        .create_async()
        .await;
    let _phone = server
        .mock("GET", "/r/d4")
        .with_status(302)
        .with_header("Location", "tel:+1 555")
        .create_async()
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");

    assert_eq!((res.total_pages, res.failed_pages, res.left_by_redirect), (1, 0, 4));
    let spaced = std::fs::read_to_string(tmp.path().join("index.md")).unwrap();
    assert!(spaced.contains("](mailto:editor@example.test?subject=Hello%20there)"), "{spaced}");
    assert!(spaced.contains("](tel:+1%20555)"), "{spaced}");
    let note = std::fs::read_to_string(tmp.path().join("index.md")).unwrap();
    assert!(note.contains("](https://other.example.test/form)"), "{note}");
    assert!(note.contains("](mailto:editor@example.test)"), "{note}");
    assert!(!tmp.path().join("r").exists(), "no stub for either link");
}

/// The crawl carries a page's listing signal to the pass that knows the tags.
#[tokio::test]
async fn a_crawled_tag_archive_claims_its_tag() {
    let mut server = test_server().await;
    let base = server.url();
    let body = "<p>Intro paragraph, long enough to be extracted as the content of this page.</p>";
    let mut serve = |path: &str, html: String| {
        server.mock("GET", path).with_status(200).with_header("content-type", "text/html").with_body(html).create()
    };
    let post = |title: &str| {
        format!(
            r#"<html><head><title>{title}</title><meta property="article:tag" content="Field Notes"></head><body><article>{body}</article></body></html>"#
        )
    };
    let _home = serve(
        "/",
        format!(
            r#"<html><head><title>Example Notes</title></head><body><article>{body}<p><a href="{base}/first-light/">one</a> <a href="{base}/tag/tuesdays/">two</a></p></article></body></html>"#
        ),
    );
    let _post = serve("/first-light/", post("First light"));
    let _archive = serve(
        "/tag/tuesdays/",
        format!(
            r#"<html><head><title>Field Notes</title><script type="application/ld+json">{{"@type":"Series","name":"Field Notes"}}</script></head><body><article>{body}<p><a href="{base}/first-light/">First light</a></p></article></body></html>"#
        ),
    );

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");

    let archive = std::fs::read_to_string(tmp.path().join("tag/tuesdays.md")).unwrap();
    assert!(archive.contains("tag_page: \"Field Notes\"\n"), "{archive}");
    assert!(!archive.contains("Intro paragraph"), "moss draws the listing: {archive}");
}

/// The start URL is the user's own choice: a redirect off its host is
/// followed like any fetch (so a refused target stays refused), never counted
/// as a page that left the site.
#[tokio::test]
async fn a_start_url_that_leaves_its_host_is_not_counted_as_leaving_the_site() {
    let mut server = test_server().await;
    let _start = server.mock("GET", "/").with_status(302).with_header("Location", "http://localhost:1/home").create_async().await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{}/", server.url()), tmp.path());
    config.recursive = true;
    let left = scrape_to_folder(config, |_| {}).await.map_or(0, |res| res.left_by_redirect);

    assert_eq!(left, 0);
}

#[tokio::test]
async fn reserved_paths_keep_scoped_encoded_links_and_collision_fragments() {
    let mut server = test_server().await;
    let base = server.url();
    let root = "/field%20notes/";
    let first = format!("{base}{root}entry?p=1");
    let second = format!("{base}{root}entry?p=2");
    let home_body = leaf_page("Home", &format!(
        "<a href=\"{first}#one\">First</a> <a href=\"{second}#two\">Second</a>"
    )).replace("</head>", "<meta property=\"og:site_name\" content=\"Field Journal\"></head>");
    let _home = server.mock("GET", root).with_status(200)
        .with_header("content-type", "text/html").with_body(home_body).create_async().await;
    let _first = server.mock("GET", "/field%20notes/entry?p=1").with_status(200)
        .with_header("content-type", "text/html").with_body(leaf_page("First", &format!(
            "<a href=\"{root}#home\">Home</a> <a href=\"{second}#two\">Second</a>"
        ))).create_async().await;
    let _second = server.mock("GET", "/field%20notes/entry?p=2").with_status(200)
        .with_header("content-type", "text/html").with_body(leaf_page("Second", &format!(
            "<a href=\"{first}#one\">First</a>"
        ))).create_async().await;
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("entry.md"), "Author's existing page").unwrap();
    std::fs::write(tmp.path().join("field notes.md"), "Author's existing home").unwrap();
    let mut config = ScrapeConfig::new(format!("{base}{root}#start"), tmp.path());
    config.recursive = true;
    let result = scrape_to_folder(config, |_| {}).await.unwrap();
    assert_eq!(result.total_pages, 3);
    assert_eq!(result.failed_pages, 0);
    let mut origins = HashMap::new();
    for entry in std::fs::read_dir(tmp.path()).unwrap().flatten() {
        if entry.path().extension().is_some_and(|ext| ext == "md") {
            let content = std::fs::read_to_string(entry.path()).unwrap();
            let doc = moss_core::frontmatter::parse(&content);
            if let Some(origin) = doc.frontmatter.get("origin").and_then(|v| v.as_str()) {
                origins.insert(origin.to_string(), (entry.file_name().to_string_lossy().to_string(), content));
            }
        }
    }
    let (first_path, first_content) = &origins[&first];
    let (second_path, _) = &origins[&second];
    let (home_path, home_content) = &origins[&format!("{base}{root}#start")];
    assert!(home_content.contains("title: \"Field Journal\""), "{home_content}");
    assert_eq!(home_path, "field notes 2.md");
    assert!(first_content.contains("](./field%20notes%202.md#home)"), "{first_content}");
    assert!(first_content.contains(&format!("](./{}#two)", second_path.replace(' ', "%20"))), "{first_content}");
    assert!(home_content.contains(&format!("](./{}#one)", first_path.replace(' ', "%20"))), "{home_content}");
    assert_eq!(read_leaf(tmp.path(), "entry.md"), "Author's existing page");
    assert_eq!(read_leaf(tmp.path(), "field notes.md"), "Author's existing home");
}

#[tokio::test]
async fn reserved_paths_preserve_case_and_unicode_equivalent_pages() {
    use moss_core::content_graph::normalize_path;
    let mut server = test_server().await;
    let base = server.url();
    let routes = ["About", "about", "caf%C3%A9", "cafe%CC%81", "ABOUT?p=1", "ABOUT?p=2"];
    let mut mocks = Vec::new();
    let links = routes.iter().map(|route| format!("<a href=\"/{route}#part\">{route}</a>"))
        .collect::<Vec<_>>().join(" ");
    mocks.push(server.mock("GET", "/").with_status(200).with_header("content-type", "text/html")
        .with_body(leaf_page("Home", &links)).create_async().await);
    for (index, route) in routes.iter().enumerate() {
        mocks.push(server.mock("GET", format!("/{route}").as_str()).with_status(200)
            .with_header("content-type", "text/html")
            .with_body(leaf_page("Distinct page", &format!("Unique body number {index}. {links}")))
            .create_async().await);
    }
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("aBoUt.md"), "Existing author page").unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    let result = scrape_to_folder(config, |_| {}).await.unwrap();
    assert_eq!(result.total_pages, routes.len() + 1);
    assert_eq!(result.failed_pages, 0);
    let mut notes = HashMap::new();
    let mut destinations = std::collections::HashSet::new();
    for entry in std::fs::read_dir(tmp.path()).unwrap().flatten() {
        if entry.path().extension().is_some_and(|ext| ext == "md") {
            let filename = entry.file_name().to_string_lossy().into_owned();
            assert!(destinations.insert(normalize_path(&filename)), "duplicate resolver path: {filename}");
            let content = std::fs::read_to_string(entry.path()).unwrap();
            let doc = moss_core::frontmatter::parse(&content);
            if let Some(origin) = doc.frontmatter.get("origin").and_then(|v| v.as_str()) {
                notes.insert(origin.to_string(), (filename, content));
            }
        }
    }
    assert_eq!(notes.len(), routes.len() + 1, "every source body must survive");
    for (index, route) in routes.iter().enumerate() {
        let (_, body) = &notes[&format!("{base}/{route}")];
        assert!(body.contains(&format!("Unique body number {index}.")), "{body}");
        for target in &routes {
            let (filename, _) = &notes[&format!("{base}/{target}")];
            assert!(normalize_path(body).contains(&normalize_path(&format!("](./{}#part)", filename.replace(' ', "%20")))), "{body}");
        }
    }
    assert_eq!(read_leaf(tmp.path(), "aBoUt.md"), "Existing author page");
}

#[cfg(unix)]
#[tokio::test]
async fn reserved_paths_ignore_unreadable_unrelated_directories() {
    use std::os::unix::fs::PermissionsExt;

    struct RestorePermissions(std::path::PathBuf, std::fs::Permissions);
    impl Drop for RestorePermissions {
        fn drop(&mut self) {
            std::fs::set_permissions(&self.0, self.1.clone()).unwrap();
        }
    }

    let mut server = test_server().await;
    let _home = server.mock("GET", "/").with_status(200)
        .with_header("content-type", "text/html")
        .with_body(leaf_page("Home", "<a href=\"/post/\">Read the post</a>"))
        .create_async().await;
    let _page = server.mock("GET", "/post/").with_status(200)
        .with_header("content-type", "text/html")
        .with_body(leaf_page("Imported post", "The imported body survives beside existing author content."))
        .create_async().await;
    let tmp = tempfile::tempdir().unwrap();
    let unrelated = tmp.path().join("post");
    std::fs::create_dir(&unrelated).unwrap();
    std::fs::write(unrelated.join("keep.txt"), "Unrelated content").unwrap();
    std::fs::write(tmp.path().join("POST.md"), "Existing author page").unwrap();
    let restore = RestorePermissions(unrelated.clone(), std::fs::metadata(&unrelated).unwrap().permissions());
    std::fs::set_permissions(&unrelated, std::fs::Permissions::from_mode(0o000)).unwrap();
    assert_eq!(std::fs::read_dir(&unrelated).unwrap_err().kind(), std::io::ErrorKind::PermissionDenied,
        "the regression requires an actually unreadable directory");
    let nested = vec![PendingPage::new("https://example.test/post/child", "Nested").unwrap()];
    let error = OutputPaths::reserve(tmp.path(), &UrlScope::new("https://example.test/").unwrap(), &nested).err().unwrap();
    assert!(error.contains("Cannot inspect import destination"), "{error}");

    let mut config = ScrapeConfig::new(format!("{}/", server.url()), tmp.path());
    config.recursive = true;
    let result = scrape_to_folder(config, |_| {}).await.unwrap();
    assert_eq!(result.total_pages, 2);
    assert_eq!(result.failed_pages, 0);
    assert!(read_leaf(tmp.path(), "post 2.md").contains("The imported body survives"));
    assert_eq!(read_leaf(tmp.path(), "POST.md"), "Existing author page");
    drop(restore);
    assert_eq!(std::fs::read_to_string(unrelated.join("keep.txt")).unwrap(), "Unrelated content");
}

/// Importing a site again into its folder adds no `name 2.md` copies, and the
/// author's edits since (a body, the home page's title) stay as they are.
#[tokio::test]
async fn a_second_import_of_a_site_keeps_one_page_per_address_and_the_authors_edits() {
    let mut server = test_server().await;
    let base = server.url();
    let pages = [
        ("/", leaf_page("Example Journal", &format!("<a href=\"{base}/about/\">About</a> <a href=\"{base}/notes/\">Notes</a>"))),
        ("/about/", leaf_page("About", "")),
        ("/notes/", leaf_page("Notes", "")),
    ];
    let mut mocks = Vec::new();
    for (path, body) in &pages {
        mocks.push(
            server.mock("GET", *path).with_status(200).with_header("content-type", "text/html")
                .with_body(body).create_async().await,
        );
    }
    let tmp = tempfile::tempdir().unwrap();
    crawl_leaves(&server, tmp.path()).await;
    let about = read_leaf(tmp.path(), "about.md");
    let edited = about.replace("---\n\n", "---\n\nThe author's own words.\n\n");
    std::fs::write(tmp.path().join("about.md"), &edited).unwrap();
    let home = read_leaf(tmp.path(), "index.md");
    let renamed = super::super::super::page::with_title(&home, "Renamed by hand").unwrap();
    std::fs::write(tmp.path().join("index.md"), &renamed).unwrap();
    let before: Vec<_> = walkdir::WalkDir::new(tmp.path()).into_iter().filter_map(Result::ok).map(|e| e.path().to_path_buf()).collect();

    crawl_leaves(&server, tmp.path()).await;

    let after: Vec<_> = walkdir::WalkDir::new(tmp.path()).into_iter().filter_map(Result::ok).map(|e| e.path().to_path_buf()).collect();
    assert_eq!(before.len(), after.len(), "{after:?}");
    assert_eq!(read_leaf(tmp.path(), "about.md"), edited);
    assert_eq!(read_leaf(tmp.path(), "index.md"), renamed);
}

// ── the person's own site ───────────────────────────────────────────

const BODY_TEXT: &str = "Page body, long enough to be extracted as content by the generic scorer.";

fn page_with(inner: &str) -> String {
    format!("<html><body><article><p>{BODY_TEXT}</p>{inner}</article></body></html>")
}

async fn crawl_as(p: &PrivatePair, start: String, recursive: bool) -> (tempfile::TempDir, ScrapeResult) {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(start, tmp.path());
    config.recursive = recursive;
    config.client = p.client.clone();
    let result = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    (tmp, result)
}

#[tokio::test]
async fn a_page_is_fetched_from_the_own_site_and_not_from_another_private_address() {
    let mut p = private_pair().await;
    let own = p.own.mock("GET", "/page").with_header("content-type", "text/html").with_body(page_with("")).expect(1).create_async().await;
    let other = p.other.mock("GET", "/page").with_header("content-type", "text/html").with_body(page_with("")).expect(0).create_async().await;

    let (_, fetched) = crawl_as(&p, format!("{}/page", p.own.url()), false).await;
    let (_, refused) = crawl_as(&p, format!("{}/page", p.other.url()), false).await;

    assert_eq!((fetched.total_pages, refused.total_pages), (1, 0));
    own.assert_async().await;
    other.assert_async().await;
    assert_eq!(p.client.refused_report(), [format!("Not fetched: {}/page", p.other.url())]);
}

#[tokio::test]
async fn crawl_media_is_fetched_from_the_own_site_and_not_from_another_private_address() {
    let mut p = private_pair().await;
    let (own_img, other_img) = (format!("{}/own.png", p.own.url()), format!("{}/other.png", p.other.url()));
    let _page = p.own.mock("GET", "/page").with_header("content-type", "text/html")
        .with_body(page_with(&format!("<img src=\"{own_img}\" alt=\"a\"><img src=\"{other_img}\" alt=\"b\">"))).create_async().await;
    let own = p.own.mock("GET", "/own.png").with_header("content-type", "image/png").with_body("png").expect(1).create_async().await;
    let other = p.other.mock("GET", "/other.png").with_header("content-type", "image/png").with_body("png").expect(0).create_async().await;

    crawl_as(&p, format!("{}/page", p.own.url()), false).await;

    own.assert_async().await;
    other.assert_async().await;
    assert_eq!(p.client.refused_report(), [format!("Not fetched: {other_img}")]);
}

fn readymag_viewer(snapshot: &str) -> String {
    format!(
        "<html><head><script>window.ServerData = {{\"mags\":{{\"m1\":{{\"uri\":\"2000002\",\"pages\":[\
         {{\"uri\":\"home\",\"num\":1,\"htmlUrl\":\"{snapshot}/acc/2000002/Snip-home.html\"}}]}}}}}};\
         </script><!-- rmcdn.net --></head><body></body></html>"
    )
}

#[tokio::test]
async fn a_snapshot_is_fetched_from_the_own_site_and_not_from_another_private_address() {
    for snapshot_on_own in [true, false] {
        let mut p = private_pair().await;
        let snapshot_base = if snapshot_on_own { p.own.url() } else { p.other.url() };
        let _viewer = p.own.mock("GET", "/2000002/").with_header("content-type", "text/html").with_body(readymag_viewer(&snapshot_base)).create_async().await;
        let snapshot = if snapshot_on_own { &mut p.own } else { &mut p.other }
            .mock("GET", "/acc/2000002/Snip-home.html").with_header("content-type", "text/html")
            .with_body(page_with("")).expect(usize::from(snapshot_on_own)).create_async().await;

        crawl_as(&p, format!("{}/2000002/", p.own.url()), false).await;

        snapshot.assert_async().await;
        let refused = p.client.refused_report();
        if snapshot_on_own {
            assert!(refused.is_empty(), "{refused:?}");
        } else {
            assert_eq!(refused, [format!("Not fetched: {snapshot_base}/acc/2000002/Snip-home.html")]);
        }
    }
}

#[tokio::test]
async fn a_sitemap_is_fetched_from_the_own_site_and_not_from_another_private_address() {
    let mut p = private_pair().await;
    let (own_map, other_map) = (format!("{}/sitemap.xml", p.own.url()), format!("{}/sitemap.xml", p.other.url()));
    let _robots = p.own.mock("GET", "/robots.txt").with_body(format!("Sitemap: {own_map}\nSitemap: {other_map}\n")).create_async().await;
    let own = p.own.mock("GET", "/sitemap.xml").with_header("content-type", "application/xml").expect(1)
        .with_body(format!("<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\"><url><loc>{}/listed</loc></url></urlset>", p.own.url()))
        .create_async().await;
    let other = p.other.mock("GET", "/sitemap.xml").with_header("content-type", "application/xml").with_body("<urlset/>").expect(0).create_async().await;
    let scope = crate::vault::import::scrape::scope::UrlScope::new(&p.own.url()).unwrap();

    let found = crate::vault::import::scrape::sitemap::discover(&scope, &p.own.url(), &p.client).await;

    assert_eq!(found.urls, [format!("{}/listed", p.own.url())]);
    own.assert_async().await;
    other.assert_async().await;
    assert_eq!(p.client.refused_report(), [format!("Not fetched: {other_map}")]);
}

/// A path met both with and without its trailing slash is one page: each
/// copy names itself canonical, so only the slash tells them apart.
#[tokio::test]
async fn a_path_with_and_without_its_trailing_slash_is_imported_once() {
    let mut server = test_server().await;
    let base = server.url();
    let home = server
        .mock("GET", "/")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_body(format!(
            "<html><body><article><p>Example Node home page, long enough to be extracted as content.</p>\
             <a href=\"{base}/start-a-node\">Start</a><a href=\"{base}/start-a-node/\">Start again</a>\
             </article></body></html>"
        ))
        .create_async()
        .await;
    let mut copy = |path: &'static str, canonical: String| {
        let body = format!(
            "<html><head><link rel=\"canonical\" href=\"{canonical}\"></head><body><article>\
             <p>Start an Example Node, long enough to be extracted as content by the scorer.</p></article></body></html>"
        );
        server.mock("GET", path).with_status(200).with_header("content-type", "text/html").with_body(body)
    };
    let bare = copy("/start-a-node", format!("{base}/start-a-node")).create_async().await;
    let slashed = copy("/start-a-node/", format!("{base}/start-a-node/")).create_async().await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    let res = scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");
    home.assert_async().await;
    bare.assert_async().await;
    drop(slashed);

    let mut names: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".md"))
        .collect();
    names.sort();
    assert_eq!(names, ["index.md", "start-a-node.md"], "{res:?}");
    assert_eq!(res.total_pages, 2);
    assert_eq!(res.duplicate_pages, 1, "the second copy is counted as the duplicate it is");
}

/// Two sites in one folder, each with a picture of the same file name: the
/// second import names its own copy apart instead of writing over the file
/// the first site's page shows, and a re-import of the first site still
/// writes its own name.
#[tokio::test]
async fn a_second_sites_picture_does_not_replace_the_first_sites_of_the_same_name() {
    async fn site(server: &mut mockito::ServerGuard, picture: &str, bytes: &str) -> [mockito::Mock; 2] {
        let page = server
            .mock("GET", "/")
            .with_status(200)
            .with_header("content-type", "text/html")
            .with_body(format!(
                "<html><head><title>Home</title></head><body><article><h1>Home</h1>\
                 <p>Real page body, long enough to be extracted as content.</p>\
                 <img src=\"{picture}\" alt=\"\"></article></body></html>"
            ))
            .create_async()
            .await;
        let image = server.mock("GET", picture).with_status(200).with_header("content-type", "image/jpeg").with_body(bytes).create_async().await;
        [page, image]
    }
    let mut newsletter = test_server().await;
    let mut portfolio = test_server().await;
    let _mocks = [
        site(&mut newsletter, "/content/images/nine-questions.jpg", "newsletter picture").await,
        site(&mut portfolio, "/uploads/nine-questions.jpg", "portfolio picture").await,
    ];
    let public = crate::system::address::AddressClass::Public;
    crate::vault::import::scrape::fetch::test_name_as("newsletter.example", &newsletter, public);
    crate::vault::import::scrape::fetch::test_name_as("portfolio.example", &portfolio, public);
    let at = |name: &str, server: &mockito::ServerGuard| format!("http://{name}:{}/", server.socket_address().port());

    let tmp = tempfile::tempdir().unwrap();
    let assets = tmp.path().join("assets/imported");
    for base in [at("newsletter.example", &newsletter), at("portfolio.example", &portfolio), at("newsletter.example", &newsletter)] {
        scrape_to_folder(ScrapeConfig::new(base, tmp.path()), |_| {}).await.expect("the crawl itself succeeds");
        assert_eq!(std::fs::read_to_string(assets.join("nine-questions.jpg")).unwrap(), "newsletter picture");
    }
    let home = std::fs::read_to_string(tmp.path().join("portfolio-example.md")).unwrap();
    let link = home.split("](./assets/imported/").nth(1).and_then(|rest| rest.split(')').next()).expect("the portfolio's home shows its picture");
    assert_ne!(link, "nine-questions.jpg", "{home}");
    assert_eq!(std::fs::read_to_string(assets.join(link)).unwrap(), "portfolio picture");
    let mut files: Vec<_> = std::fs::read_dir(&assets).unwrap().map(|e| e.unwrap().file_name()).collect();
    files.sort();
    assert_eq!(files.len(), 2, "no copy left that no page shows: {files:?}");
}

/// The names another site's pages show are read as files: decoded, without
/// a query, from a nested page as from a top one; the import's own pages
/// reserve nothing.
#[test]
fn the_pictures_other_pages_show_are_read_as_file_names() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir(tmp.path().join("posts")).unwrap();
    std::fs::write(tmp.path().join("posts/first.md"), "---\norigin: \"https://first.example/post/\"\ncover: \"../assets/imported/cover.jpg\"\n---\n\n![](../assets/imported/my%20pic.jpg?w=2)\n").unwrap();
    std::fs::write(tmp.path().join("notes.md"), "# Notes\n\n<img src=\"./assets/imported/own.png\">\n").unwrap();
    std::fs::write(tmp.path().join("second.md"), "---\norigin: \"https://second.example/\"\n---\n\n![](./assets/imported/second.jpg)\n").unwrap();
    let mut names: Vec<_> = crate::vault::import::items::assets_shown_beside(tmp.path(), "https://second.example/").unwrap().into_iter().collect();
    names.sort();
    assert_eq!(names, ["cover.jpg", "my pic.jpg", "own.png"]);
}

/// A crawl whose pages each fetch many pictures runs for hours. A page goes
/// into the folder as soon as it is imported, so the open site fills while the
/// crawl runs instead of staying empty until the last page.
#[tokio::test]
async fn a_page_is_in_the_folder_before_the_next_page_is_fetched() {
    let mut server = test_server().await;
    let base = server.url();
    let ghost = |body: &str| format!(
        "<html><head><meta name=\"generator\" content=\"Ghost 5.0\"><title>Studio</title></head>\
         <body><article class=\"gh-article\"><section class=\"gh-content\">{body}</section></article></body></html>");
    let _home = server.mock("GET", "/").with_status(200).with_header("content-type", "text/html")
        .with_body(ghost("<p>Home body, long enough to be extracted as content.</p>\
             <img src=\"/content/images/work.jpg\" alt=\"Work\"><a href=\"/a-post/\">A post</a>"))
        .create_async().await;
    let _post = server.mock("GET", "/a-post/").with_status(200).with_header("content-type", "text/html")
        .with_body(ghost("<p>Post body, long enough to be extracted as content.</p>"))
        .create_async().await;
    let _picture = server.mock("GET", "/content/images/work.jpg").with_status(200)
        .with_header("content-type", "image/jpeg").with_body("jpg").create_async().await;

    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().to_path_buf();
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let record = seen.clone();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    scrape_to_folder(config, move |progress| {
        if progress.current_url.as_deref().is_some_and(|url| url.ends_with("/a-post/")) {
            record.lock().unwrap().push(folder.join("index.md").exists());
        }
    }).await.expect("the crawl itself succeeds");
    assert_eq!(*seen.lock().unwrap(), vec![true], "the home page is in the folder when the post starts");
}

fn ghost_page(body: &str) -> String {
    format!("<html><head><meta name=\"generator\" content=\"Ghost 5.0\"><title>Studio</title></head>\
         <body><article class=\"gh-article\"><section class=\"gh-content\">{body}</section></article></body></html>")
}

async fn serve_ghost(server: &mut mockito::ServerGuard, path: &str, body: &str) -> mockito::Mock {
    server.mock("GET", path).with_status(200).with_header("content-type", "text/html")
        .with_body(ghost_page(body)).create_async().await
}

/// A page is in the folder, its pictures at their live addresses, before they
/// download; a home page with a hundred pictures otherwise shows nothing for
/// many minutes. The write after the downloads is the import's own, so the
/// page keeps its path and is not reported as edited.
#[tokio::test]
async fn a_page_is_in_the_folder_before_its_pictures_download() {
    let mut server = test_server().await;
    let base = server.url();
    let _home = serve_ghost(&mut server, "/", "<p>Home body, long enough to be extracted as content.</p>\
         <img src=\"/content/images/one.png\" alt=\"One\"><a href=\"/a/\">A</a>").await;
    let _a = serve_ghost(&mut server, "/a/", "<p>Page a body, long enough to be extracted as content.</p>").await;
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("index.md");
    let seen = std::sync::Arc::new(std::sync::Mutex::new(None));
    let (look, record) = (home.clone(), seen.clone());
    let _picture = server.mock("GET", "/content/images/one.png").with_status(200)
        .with_header("content-type", "image/png")
        .with_body_from_request(move |_| {
            *record.lock().unwrap() = Some(std::fs::read_to_string(&look).ok());
            b"\x89PNG\r\n\x1a\npicture".to_vec()
        })
        .create_async().await;

    let pages = |folder: &Path| -> Vec<String> {
        std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".md")).collect()
    };
    let midway = std::sync::Arc::new(std::sync::Mutex::new(None));
    let (folder, during) = (tmp.path().to_path_buf(), midway.clone());
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    scrape_to_folder(config, move |progress| {
        if progress.current_url.as_deref().is_some_and(|url| url.ends_with("/a/")) {
            *during.lock().unwrap() = Some(pages(&folder));
        }
    }).await.expect("the crawl itself succeeds");

    let midway = midway.lock().unwrap().clone().expect("page a was reached");
    assert_eq!(midway, ["index.md"], "the second write keeps the first's path: {midway:?}");
    let early = seen.lock().unwrap().clone().expect("the picture was fetched");
    let early = early.expect("the home page is in the folder while its picture downloads");
    assert!(early.contains("/content/images/one.png"), "the early page shows the live picture: {early}");
    let last = std::fs::read_to_string(&home).unwrap();
    assert!(last.contains("assets/") && !last.contains("/content/images/one.png"), "the picture is local at the end: {last}");
    let report = std::fs::read_to_string(tmp.path().join(".moss/data/import/report.md")).unwrap();
    assert!(!report.contains("## Edited during the import"), "the import's own rewrite is not an edit: {report}");
}

/// A page the person edits while the import runs is theirs: the end pass
/// keeps the edit, and the tail the other pages share is not cut from it.
#[tokio::test]
async fn a_page_edited_during_the_import_keeps_the_edit_and_its_tail() {
    let mut server = test_server().await;
    let base = server.url();
    let tail = "<p>Write to the studio for commissions, talks and workshops.</p>";
    let _home = serve_ghost(&mut server, "/", &format!("<p>Home body, long enough to be extracted as content.</p>\
         <a href=\"/a/\">A</a> <a href=\"/b/\">B</a> <a href=\"/c/\">C</a>{tail}")).await;
    let mut pages = Vec::new();
    for name in ["a", "b", "c"] {
        pages.push(serve_ghost(&mut server, &format!("/{name}/"),
            &format!("<p>Page {name} body, long enough to be extracted as content.</p>{tail}")).await);
    }

    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("index.md");
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    scrape_to_folder(config, move |progress| {
        if progress.current_url.as_deref().is_some_and(|url| url.ends_with("/c/")) {
            let mut text = std::fs::read_to_string(&home).unwrap();
            text.push_str("\nHAND-EDIT\n");
            std::fs::write(&home, text).unwrap();
        }
    }).await.expect("the crawl itself succeeds");
    let home = std::fs::read_to_string(tmp.path().join("index.md")).unwrap();
    assert!(home.contains("HAND-EDIT"), "{home}");
    assert!(home.contains("commissions, talks"), "the edited page keeps its tail: {home}");
    let a = std::fs::read_to_string(tmp.path().join("a.md")).unwrap();
    assert!(!a.contains("commissions, talks"), "the tail is lifted from the pages it wrote: {a}");
    let report = std::fs::read_to_string(tmp.path().join(".moss/data/import/report.md")).unwrap();
    let edited = report.split_once("## Edited during the import").map(|(_, rest)| rest).unwrap_or_default();
    assert!(edited.contains("- index.md"), "the report names the page edited during the import: {report}");
}

/// A page written as a leaf moves under its folder when a child arrives later.
/// It moves by rename, so an editor showing it follows, and a page that links
/// to it names its path on the site, which the move leaves unchanged.
#[cfg(unix)]
#[tokio::test]
async fn a_leaf_page_moves_by_rename_and_a_held_link_to_it_still_names_it() {
    use std::os::unix::fs::MetadataExt;
    let mut server = test_server().await;
    let base = server.url();
    // Ghost writes links in a post's content as full addresses.
    let _home = serve_ghost(&mut server, "/", &format!("<p>Home body, long enough to be extracted as content.</p>\
         <a href=\"{base}/work/\">Work</a>")).await;
    let _work = serve_ghost(&mut server, "/work/", "<p>Work body, long enough to be extracted as content.</p>\
         <a href=\"/work/a/\">A</a>").await;
    let _a = serve_ghost(&mut server, "/work/a/", "<p>Work a body, long enough to be extracted as content.</p>").await;

    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().to_path_buf();
    let inode = std::sync::Arc::new(std::sync::Mutex::new(None));
    let record = inode.clone();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    scrape_to_folder(config, move |progress| {
        if progress.current_url.as_deref().is_some_and(|url| url.ends_with("/work/a/")) {
            *record.lock().unwrap() = std::fs::metadata(folder.join("work.md")).ok().map(|m| m.ino());
            let home = folder.join("index.md");
            let text = std::fs::read_to_string(&home).unwrap();
            std::fs::write(&home, format!("{text}\nHAND-EDIT\n")).unwrap();
        }
    }).await.expect("the crawl itself succeeds");
    let before = inode.lock().unwrap().expect("the work page is written as a leaf first");
    assert!(!tmp.path().join("work.md").exists());
    let after = std::fs::metadata(tmp.path().join("work/index.md")).unwrap().ino();
    assert_eq!(before, after, "the work page moved by rename");
    let home = std::fs::read_to_string(tmp.path().join("index.md")).unwrap();
    assert!(home.contains("HAND-EDIT") && home.contains("](/work/)"), "{home}");
}
