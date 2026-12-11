//! A crawl of a site with dead and looping addresses, then a build of the
//! imported folder: the build's link audit names every link to a page the
//! source never served, because the import left no placeholder for it.
//! Its own binary: `allow_loopback` is process-wide and would let loopback
//! through for every test that shares the process.
use moss_build::vault::import::{import_source, ImportOptions};
#[path = "it/site.rs"]
mod site;

fn page(body: &str) -> String {
    format!("<html><head><title>Page</title></head><body><article><p>{body} Long enough for the content scorer to keep it as the page body.</p></article></body></html>")
}

#[test]
fn the_build_of_an_imported_folder_names_the_links_to_pages_the_source_never_served() {
    moss_build::vault::import::scrape::fetch::allow_loopback();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let mut server = runtime.block_on(mockito::Server::new_async());
    let base = server.url();
    runtime.block_on(async {
        server.mock("GET", "/").with_status(200).with_header("content-type", "text/html")
            .with_body(page(&format!("Home. <a href=\"{base}/works/\">Works</a> and <a href=\"/old-post/\">an old post</a> and <a href=\"/about/\">About</a>."))).create_async().await;
        server.mock("GET", "/about/").with_status(200).with_header("content-type", "text/html")
            .with_body(page("About the studio.")).create_async().await;
        server.mock("GET", "/works/").with_status(302).with_header("Location", "/works/").create_async().await;
        server.mock("GET", "/old-post/").with_status(404).create_async().await;
    });

    let folder = tempfile::tempdir().unwrap();
    let options = ImportOptions { recursive: true, ..Default::default() };
    runtime.block_on(import_source(&format!("{base}/"), folder.path(), options, |_| {})).unwrap();

    let built = site::build_logged(folder.path().to_str().unwrap(), moss_build::build::BuildTrigger::Full).unwrap();
    let audit = built.notes.iter().find(|line| line.starts_with("Dead links:")).cloned().unwrap_or_default();
    assert!(audit.contains("'/works/'"), "the audit must name /works/: {:?}", built.notes);
    assert!(audit.contains("'/old-post/'"), "the audit must name /old-post/: {:?}", built.notes);
    assert!(!audit.contains("'/about/'"), "a page that imported is not dead: {audit}");
}
