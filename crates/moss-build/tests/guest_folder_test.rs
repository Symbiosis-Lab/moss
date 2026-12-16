//! What strangers write in a guest folder is text, links and pictures on the built site.
use moss_build::build::site_config::publish_door;
use moss_build::vault::config::PLAIN_MOSS;
use std::fs;

#[path = "it/site.rs"]
mod site;

const PLAIN: &str = "[build]\nplain = [\"Geschenke\"]\nguest = [\"Geschenke/Neu\"]\n";

/// A PNG's signature and header, then nothing: its size can be read, its picture can't.
fn png_header(width: u32, height: u32) -> Vec<u8> {
    let mut chunk = b"IHDR".to_vec();
    chunk.extend(width.to_be_bytes());
    chunk.extend(height.to_be_bytes());
    chunk.extend([8, 2, 0, 0, 0]);
    let mut crc = flate2::Crc::new();
    crc.update(&chunk);
    let mut out = b"\x89PNG\r\n\x1a\n\0\0\0\x0d".to_vec();
    out.extend(&chunk);
    out.extend(crc.sum().to_be_bytes());
    out
}

fn picture(width: u32, height: u32, format: image::ImageFormat) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_fn(width, height, |x, y| image::Rgb([x as u8, y as u8, 90])).write_to(&mut bytes, format).unwrap();
    bytes.into_inner()
}

fn write_bytes(site: &site::Site, rel: &str, bytes: &[u8]) {
    let path = site.root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// The files under the output whose name or bytes hold `marker`.
fn found(site: &site::Site, marker: &str) -> Vec<String> {
    walkdir::WalkDir::new(site.output("")).into_iter().filter_map(Result::ok).filter(|e| !e.file_type().is_dir())
        .filter(|e| e.file_name().to_string_lossy().contains(marker)
            || fs::read(e.path()).is_ok_and(|bytes| bytes.windows(marker.len()).any(|w| w == marker.as_bytes())))
        .map(|e| e.path().strip_prefix(site.output("")).unwrap().to_string_lossy().into_owned()).collect()
}

/// Every file that is more than a page or a picture, each named and filled with a marker of its own.
const FILES: &[(&str, &str, &str)] = &[
    ("wayin-script", "wayin-script.js", "console.log('wayin-script')"),
    ("wayin-style", "wayin-style.css", "body { content: 'wayin-style' }"),
    ("wayin-html", "wayin-html.html", "<h1>wayin-html</h1>"),
    ("wayin-app", "app/index.html", "<script>'wayin-app'</script>"),
    ("wayin-svg", "wayin-svg.svg", "<svg xmlns='http://www.w3.org/2000/svg'><title>wayin-svg</title></svg>"),
    ("wayin-data", "wayin-data.csv", "a,b\nwayin-data,2\n"),
    ("wayin-pdf", "wayin-pdf.pdf", "%PDF-1.4 wayin-pdf"),
];

/// Pages whose name moss gives a meaning to, left out of a guest folder.
const NAMES: &[(&str, &str)] = &[
    ("wayin-index", "index.md"), ("wayin-readme", "tief/README.md"), ("wayin-language", "zwei/index.en.md"), ("wayin-self", "drei/Drei.md"),
];

fn hostile_files(config: &str) -> site::Site {
    let site = site::Site::unbuilt("en", config, &[
        ("index.md", "Home"), ("about.md", "About"),
        ("Geschenke/index.md", "---\ntitle: All the gifts\n---\nChosen."),
        ("Geschenke/Neu/gabe.md", "A kind gift"),
        ("Geschenke/Neu/.moss/config.toml", "[site]\n"),
    ]);
    for (_, path, text) in FILES { site.write(&format!("Geschenke/Neu/{path}"), text); }
    for (marker, path) in NAMES { site.write(&format!("Geschenke/Neu/{path}"), &format!("The {marker} text")); }
    write_bytes(&site, "Geschenke/Neu/foto.png", &picture(40, 30, image::ImageFormat::Png));
    site
}

#[test]
fn only_markdown_pages_of_a_guest_folder_are_published() {
    // A link is published only from a folder in lower case, so it needs a guest folder of its own.
    let site = hostile_files(&PLAIN.replace("\"Geschenke/Neu\"", "\"Geschenke/Neu\", \"gaeste\""));
    write_bytes(&site, "Geschenke/Neu/wayin-broken.png", b"\x89PNG but not one");
    write_bytes(&site, "Geschenke/Neu/wayin-huge.png", &png_header(30_000, 30_000));
    let mut heavy = picture(40, 30, image::ImageFormat::Jpeg);
    heavy.resize(10 * 1024 * 1024 + 1, 0);
    write_bytes(&site, "Geschenke/Neu/wayin-heavy.jpg", &heavy);
    site.write("Geschenke/Neu/wayin-long.md", &"wayin-long ".repeat(6_000));
    #[cfg(unix)]
    {
        site.write("preise.csv", "a,b");
        site.write("gaeste/gruss.md", "Hello");
        std::os::unix::fs::symlink("../preise.csv", site.root.join("gaeste/wayin-link.md")).unwrap();
    }
    site.rebuild();
    assert!(site.html("geschenke/neu/gabe/index.html").contains("A kind gift"), "a visitor's .moss folder hides nobody's page");
    assert!(site.html("geschenke/index.html").contains("All the gifts"), "a plain folder keeps its own index page");
    assert_eq!(found(&site, "foto"), Vec::<String>::new(), "a guest folder holds no picture");
    write_bytes(&site, "Geschenke/korb.png", &picture(40, 30, image::ImageFormat::Png));
    site.rebuild();
    assert!(!found(&site, "korb").is_empty(), "a plain folder keeps its pictures");
    let more = ["wayin-broken", "wayin-huge", "wayin-heavy", "wayin-long", "wayin-link"];
    for marker in FILES.iter().map(|f| f.0).chain(NAMES.iter().map(|n| n.0)).chain(more) {
        assert_eq!(found(&site, marker), Vec::<String>::new(), "{marker}");
    }
}

/// The setting changes nothing outside the folders it names.
#[test]
fn the_same_files_outside_a_guest_folder_are_built_as_before() {
    let site = hostile_files("");
    fs::remove_dir_all(site.root.join("Geschenke/Neu/.moss")).unwrap();
    site.rebuild();
    for marker in FILES.iter().map(|f| f.0).chain(NAMES.iter().map(|n| n.0)) {
        assert!(!found(&site, marker).is_empty(), "{marker}");
    }
}

/// An older moss would publish what these folders hold whole.
#[test]
fn publish_door_names_the_first_moss_that_reads_plain_and_guest_folders() {
    moss_build::system::seed_app_version(PLAIN_MOSS);
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".moss")).unwrap();
    let door = |build: &str| {
        fs::write(dir.path().join(".moss/config.toml"), format!("schema_version = 7\n[build]\n{build}\n")).unwrap();
        publish_door(dir.path(), false).map(|()| fs::read_to_string(dir.path().join(".moss/config.toml")).unwrap())
    };
    for key in ["plain", "guest"] {
        let kept = door(&format!("{key} = [\"Geschäfte\"]")).unwrap();
        assert!(kept.contains(&format!("min_moss_version = \"{}\"", PLAIN_MOSS)), "{kept}");
        for malformed in ["\"Geschäfte\"", "[3]", "[\"..\"]", "[\"\"]"] {
            let err = door(&format!("{key} = {malformed}")).unwrap_err();
            assert!(err.starts_with("[build]"), "{malformed}: {err}");
        }
    }
    assert!(!door("keep_generations = 2").unwrap().contains("min_moss_version"));
}

/// What a page must show as it was typed, since moss gives it a meaning on the owner's pages.
const TYPED: &[(&str, &str)] = &[
    ("form", ":::form\nName\n:::"), ("subscribe", ":::subscribe\n:::"), ("draft-embed", "![[Entwurf]]"),
    ("web-embed", "![[https://wayin-embed.example/film]] https://wayin-embed.example/two"), ("wikilink", "Siehe [[about]]"),
    ("math", "Preis $x^2$ ok"), ("mark", "Ein ==heller== Tag"), ("comment", "vorne %%wayin-comment%% hinten"),
    ("attributes", "# Titel {#kopf}"), ("footnote", "Wort[^1]\n\n[^1]: Am Fuß"), ("callout", "> [!note] Achtung"),
    ("table", "| a | b |\n|---|---|\n| 1 | 2 |"),
];

/// What a page says that must reach no file of the site as a live element, attribute or address, and the sign of it there.
/// The first seven are shown as typed, so their words are in the page's text and its search, but not as markup.
const HELD_BACK: &[(&str, &str, &str)] = &[
    ("html-script", "Hallo\n\n<script>wayinScript()</script>", "<script>wayinScript"),
    ("html-inline", "Hallo <b onclick=\"wayinClick()\">du</b>", "<b onclick"),
    ("html-frame", "Hallo\n\n<iframe src=\"https://wayin-frame.example/\"></iframe>", "<iframe src=\"https://wayin-frame"),
    ("html-picture", "Hallo <img src=\"https://wayin-img.example/a.png\">", "<img src=\"https://wayin-img"),
    ("html-style", "Hallo\n\n<style>.wayin-sheet { color: red }</style>", "<style>.wayin-sheet"),
    ("code-link", "[Hallo](javascript:wayinLink())", "\"javascript:wayinLink"),
    ("code-link-slashes", "[Hallo](javascript://x%0AwayinSlashes())", "\"javascript://x%0AwayinSlashes"),
    ("far-picture", "Hallo ![x](https://wayin-far.example/a.png)", "src=\"https://wayin-far.example"),
    ("field-link-slashes", "---\nexternal_url: javascript://x%0AwayinFieldSlashes()\n---\nHallo", "wayinFieldSlashes"),
    ("field-link", "---\nexternal_url: javascript:wayinField()\n---\nHallo", "wayinField"),
    ("field-cover", "---\ncover: https://wayin-cover.example/a.png\n---\nHallo", "wayin-cover.example"),
    ("field-tags", "---\ntags: [wayin-tag]\n---\nHallo", "wayin-tag"),
    ("word-tag", "Hallo #wayin-word", "\"wayin-word\""),
    ("field-author", "---\nauthor: wayin-author\n---\nHallo", "wayin-author"),
    ("field-description", "---\ndescription: wayin-description\n---\nHallo", "wayin-description"),
    ("field-label", "---\nnav: true\nnav_label: wayin-label\n---\nHallo", "wayin-label"),
    ("field-url", "---\nurl: /wayin-url/\n---\nHallo", "wayin-url"),
];

/// Outside a guest folder it is the footer of every page.
const FOOTER: &str = "---\nslot: footer-left\n---\nwayin-footer";
const TITLE: &str = "Ein <b>[[about]]</b> #wort {x}";

/// The text a reader sees in the page's main part, on one line.
fn seen(html: &str) -> String {
    let main = html.split_once("<main").map_or(html, |(_, rest)| rest);
    let main = main.split_once("</main>").map_or(main, |(main, _)| main);
    let text: String = main.split('<').map(|part| part.split_once('>').map_or("", |(_, text)| text)).collect::<Vec<_>>().join(" ");
    one_line(&moss_core::html_entities::decode(&text))
}

/// Without any space, since an element may stand between two signs.
fn one_line(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// A case of [`TYPED`] on its page, without the mark of the heading or quote it is in.
fn as_shown(typed: &str) -> String {
    one_line(typed.trim_start_matches("# ").trim_start_matches("> "))
}

fn hostile_texts(config: &str) -> site::Site {
    let site = site::Site::unbuilt("en", &format!("url = \"https://gifts.example/\"\nsearch = true\npublish_source = true\n{config}"), &[
        ("index.md", "Home of the owner"), ("about.md", "About the owner"),
        ("Entwurf.md", "---\ndraft: true\n---\nwayin-secret of the owner"),
        ("Geschenke/index.md", "---\ntitle: All the gifts\n---\nChosen."),
    ]);
    for (name, text) in TYPED { site.write(&format!("Geschenke/Neu/{name}.md"), text); }
    for (name, text, _) in HELD_BACK { site.write(&format!("Geschenke/Neu/{name}.md"), text); }
    site.write("Geschenke/Neu/field-footer.md", FOOTER);
    site.write("Geschenke/Neu/field-title.md", &format!("---\ntitle: \"{TITLE}\"\n---\nHallo"));
    site
}

/// The search index keeps its text compressed.
fn searched(site: &site::Site, marker: &str) -> bool {
    use std::io::Read;
    let index = moss_build::build::feeds::search::build_search_index(&site.output("")).unwrap();
    assert!(index.pages > 0);
    index.files.iter().filter(|f| f.rel_path.starts_with("fragment/")).any(|f| {
        let mut text = String::new();
        flate2::read::GzDecoder::new(&f.bytes[..]).read_to_string(&mut text).unwrap();
        text.contains(marker)
    })
}

#[test]
fn what_a_guest_writes_is_text_links_and_pictures_in_every_file_of_the_site() {
    let site = hostile_texts(PLAIN);
    let built = site.rebuild_logged();
    assert_eq!(built.problems, Vec::<String>::new());
    for (name, typed) in TYPED {
        let page = site.html(&format!("geschenke/neu/{name}/index.html"));
        assert!(seen(&page).contains(&as_shown(typed)), "{name}: {}", seen(&page));
    }
    for marker in HELD_BACK.iter().map(|h| h.2).chain(["wayin-secret"]) {
        // The owner's draft is built at its own address; no other file may hold its words.
        // A link preview carries typed markup as data, which its reader escapes.
        let typed = HELD_BACK.iter().take(7).any(|h| h.2 == marker);
        let elsewhere: Vec<String> = found(&site, marker).into_iter()
            .filter(|f| (marker != "wayin-secret" || !f.to_lowercase().contains("entwurf")) && (f != "_moss/previews.json" || !typed)).collect();
        assert_eq!(elsewhere, Vec::<String>::new(), "{marker}");
        assert!(typed || !searched(&site, marker), "{marker}");
    }
    let titled = site.html("geschenke/neu/field-title/index.html");
    assert!(seen(&titled).contains("fieldtitle") && !titled.contains("#wort") && !titled.contains("[[about]]"), "the header's title is dropped: {}", seen(&titled));
    assert!(seen(&site.html("index.html")).contains("Homeoftheowner"));
    let about = site.html("about/index.html");
    assert!(seen(&about).contains("Abouttheowner") && !about.contains("wayin-footer"), "field-footer: {about}");
}

/// Each text does what the test above looks for, so none of its cases is empty.
#[test]
fn the_same_texts_outside_a_guest_folder_keep_their_meaning() {
    let site = hostile_texts("");
    site.rebuild();
    for (name, typed) in TYPED {
        let Ok(page) = fs::read_to_string(site.output(&format!("geschenke/neu/{name}/index.html"))) else { continue };
        assert!(!seen(&page).contains(&as_shown(typed)), "{name}");
    }
    for (name, _, marker) in HELD_BACK { assert!(!found(&site, marker).is_empty(), "{name}"); }
    assert!(site.html("about/index.html").contains("wayin-footer"), "field-footer");
}

/// The names of the elements in `html`'s main part.
fn elements(html: &str) -> Vec<String> {
    let main = html.split_once("<main").map_or(html, |(_, rest)| rest);
    let main = main.split_once("</main>").map_or(main, |(main, _)| main);
    main.split('<').skip(1).map(|tag| tag.chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase()).collect()
}

/// Everything a visitor can type that moss would give a meaning, in one file whose header asks for more than text.
const EVIL: &str = "---\nlayout: evil\ntitle: Evil\n---\n<script>alert(1)</script>\n\n<img src=x onerror=alert(1)>\n\nA <b onclick=\"x()\">bold</b> word\n\n[click](javascript:alert(1))\n\n:::form\nName\n:::\n\n![[x]]\n\n{{ x }}";

/// The owner's case: nothing a guest writes does anything, and the header is neither shown nor believed.
#[test]
fn a_guests_page_shows_all_it_holds_as_text_and_takes_its_title_from_its_file() {
    let site = site::Site::with_config(PLAIN, &[("index.md", "Home"), ("Geschenke/Neu/Kiste.md", EVIL)]);
    let html = site.html("geschenke/neu/kiste/index.html");
    let shown = seen(&html);
    for typed in ["<script>alert(1)</script>", "<imgsrc=xonerror=alert(1)>", "<bonclick=\"x()\">", ":::form", "![[x]]", "{{x}}", "[click](javascript:alert(1))"] {
        assert!(shown.contains(&one_line(typed)), "{typed}: {shown}");
    }
    let tags = elements(&html);
    for live in ["script", "img", "b", "form", "iframe"] {
        assert!(!tags.contains(&live.to_string()), "{live}: {tags:?}");
    }
    assert!(!html.contains("href=\"javascript:") && !html.contains("<img src=x"), "{html}");
    assert!(html.contains("<title>Kiste"), "the file's name is the title");
    assert!(!html.contains("Evil") && !html.contains("layout"), "the header is dropped, not shown and not believed");
}

const NAMED: &str = "[build]\nguest = [\"Gaeste\", \"Gaeste/Zeit\", \"Gaeste/Leer\"]\n";

/// Only a named guest folder's own files are published, however they are named, and its listing is no menu entry and holds the pages of the guest folders named below it.
#[test]
fn a_guest_folder_publishes_its_own_pages_and_those_of_the_guest_folders_named_below_it() {
    let site = site::Site::with_config(NAMED, &[
        ("index.md", "Home"), ("Gaeste/eins.md", "Eins"), ("Gaeste/Zeit/zwei.md", "Zwei"), ("Gaeste/tief/drei.md", "wayin-deep"),
        ("Gaeste/Zeit/innen/vier.md", "wayin-deeper"), ("Gaeste/ index.md", "wayin-spaced"), ("Gaeste/Iconic Bar.md", "iconic-bar"),
        ("Gaeste/Kiste (conflicted copy 1).md", "wayin-copy"), ("Gaeste/Zeit/Icon\r/x.md", "wayin-iconfolder"),
    ]);
    for marker in ["wayin-deep", "wayin-deeper", "wayin-spaced", "wayin-copy", "wayin-iconfolder"] {
        assert_eq!(found(&site, marker), Vec::<String>::new(), "{marker}");
    }
    assert!(!found(&site, "iconic-bar").is_empty(), "a page whose name starts with Icon is a page");
    let listing = site.html("gaeste/index.html");
    assert!(!site.html("index.html").contains("href=\"/gaeste/\""), "and is in no menu");
    assert!(!site.output("gaeste/leer/index.html").exists(), "a named folder without a page has no page");
    assert!(listing.contains("gaeste/eins/") && listing.contains("gaeste/zeit/zwei/"), "the listing holds the pages of the named folder below it");
    assert!(site.html("gaeste/index.html").contains("content=\"noindex"));
}

/// A guest folder holding only folders no one named keeps its page: the site links to it before anyone has written there.
#[test]
fn a_guest_folder_with_no_page_of_its_own_still_has_its_page() {
    let site = site::Site::with_config("[build]\nguest = [\"Geheimtipps\", \"Geheimtipps/Zeit & Erlebnisse\"]\n", &[
        ("index.md", "[Alle Geheimtipps ansehen](/geheimtipps/)"), ("Geheimtipps/Bücher & Gedanken/Ostmoderne.md", "wayin-unnamed"),
    ]);
    assert_eq!(found(&site, "wayin-unnamed"), Vec::<String>::new());
    let listing = site.html("geheimtipps/index.html");
    assert!(listing.contains("content=\"noindex"), "{listing}");
    assert!(!site.output("geheimtipps/zeit-and-erlebnisse/index.html").exists(), "a guest folder named below one has a page only with a page in it");
}

/// The signs a plain page's text is written with show as themselves on its card, as on the page.
#[test]
fn a_plain_pages_card_shows_its_colon() {
    let shirt = "Gemeinschaftsprojekt: T-Shirt für 30 Euro; laut Shop gehen 10 Euro pro Shirt an das Netzwerk Polylux.";
    let site = site::Site::with_config(PLAIN, &[("index.md", "Home"), ("Geschenke/Merch, Spiele & Haltung/Sea-Watch Polylux - Soli-Shirt.md", shirt)]);
    let listing = site.html("geschenke/merch-spiele-and-haltung/index.html");
    assert!(listing.contains("Gemeinschaftsprojekt: T-Shirt"), "{listing}");
    assert!(!listing.contains("#58;"), "{listing}");
}

/// The header is dropped and the name is the title, though the header asks for more.
#[test]
fn a_guests_header_asks_for_nothing_and_its_file_name_is_the_title() {
    let site = site::Site::with_config(NAMED, &[("index.md", "Home"), ("Gaeste/ Honig Glas .md", "---\ndraft: true\nweight: -9\ntitle: Evil\n---\nText")]);
    let page = site.html("gaeste/honig-glas/index.html");
    assert!(page.contains("<title>Honig Glas") && !page.contains("Evil"), "{page}");
}

/// Picture markup is text in a guest folder, and a picture is not published; a plain folder keeps both.
#[test]
fn a_guests_picture_markup_is_text_and_a_plain_folders_stays_a_picture() {
    let site = site::Site::with_config("[build]\nplain = [\"Geschenke\"]\nguest = [\"Gaeste\"]\n", &[("index.md", "Home"),
        ("Gaeste/gabe.md", "Ein ![Foto](foto.png) Topf\n\n---\n\nZwei"), ("Geschenke/korb.md", "Ein ![Foto](foto.png) Topf")]);
    for folder in ["Gaeste", "Geschenke"] { write_bytes(&site, &format!("{folder}/foto.png"), &picture(40, 30, image::ImageFormat::Png)); }
    site.rebuild();
    assert!(seen(&site.html("gaeste/gabe/index.html")).contains("![Foto](foto.png)") && !elements(&site.html("gaeste/gabe/index.html")).contains(&"img".to_string()));
    assert!(elements(&site.html("geschenke/korb/index.html")).contains(&"img".to_string()));
    assert!(!site.output("gaeste/foto.png").exists());
}

/// A page leads to the web only by http and https, and a lone link is the card's.
#[test]
fn a_guests_links_lead_to_the_web_and_the_only_one_is_where_the_card_leads() {
    let site = site::Site::with_config(NAMED, &[("index.md", "Home"), ("Gaeste/Post.md", "Schreib [mir](mailto:a@gast.example) oder [](https://leer.example/x) bitte\n\nTitel\n---\nText")]);
    let page = site.html("gaeste/post/index.html");
    assert!(!page.contains("href=\"mailto:"), "{page}");
    assert!(page.contains("href=\"https://leer.example/x\"") && seen(&page).contains("Schreib[mir](mailto:a@gast.example)oderbitte"), "{}", seen(&page));
    assert!(!elements(&page).iter().any(|e| e == "h2" || e == "hr"), "a line of dashes makes no heading");
}

/// A visitor's upload that broke off: its size can be read and its picture can't.
/// The build names the file and goes on, as it does for the owner's pictures.
#[test]
fn a_picture_that_cannot_be_opened_stops_no_build() {
    let site = site::Site::unbuilt("en", PLAIN, &[
        ("index.md", "Home"), ("Geschenke/Neu/gabe.md", "---\ncover: halb.jpg\n---\nEin Topf ![Topf](kopf.png)\n\n![Topf](halb.jpg)"),
    ]);
    write_bytes(&site, "Geschenke/Neu/kopf.png", &png_header(400, 300));
    let whole = picture(1600, 1200, image::ImageFormat::Jpeg);
    write_bytes(&site, "Geschenke/Neu/halb.jpg", &whole[..whole.len() / 2]);
    let built = site.rebuild_logged();
    assert!(built.problems.iter().all(|p| p.contains("kopf.png") || p.contains("halb.jpg")), "{:?}", built.problems);
    assert!(seen(&site.html("geschenke/neu/gabe/index.html")).contains("EinTopf"));
}

#[test]
fn a_guests_link_vouches_for_nothing_on_the_page_and_on_its_card() {
    let site = site::Site::with_config(PLAIN, &[
        ("index.md", "---\nchildren_depth: all\n---\nHome, see [elsewhere](https://owner.example/)"), ("Geschenke/index.md", "---\nchildren_style: summary\n---\nAll"),
        ("Geschenke/kiste.md", "---\nexternal_url: https://shop.example/\n---\nA box, see https://other.example/x"),
    ]);
    let stranger = "rel=\"nofollow ugc noopener\"";
    let links = |page: &str, to: &str| -> Vec<String> {
        site.html(page).split("<a ").skip(1).filter_map(|a| a.split_once('>')).map(|(a, _)| a.to_string()).filter(|a| a.contains(to)).collect()
    };
    for (page, to) in [("geschenke/kiste/index.html", "https://other.example/x"), ("geschenke/index.html", "https://shop.example/")] {
        let found = links(page, to);
        assert!(!found.is_empty() && found.iter().all(|a| a.contains(stranger)), "{page}: {found:?}");
    }
    assert!(links("index.html", "https://owner.example/").iter().all(|a| !a.contains("ugc")));
}

/// Nobody has read a guest's page when it goes live. Moved to the plain folder it is the owner's choice.
#[test]
fn a_guests_page_is_on_the_site_and_in_no_search_engine() {
    let gift = "---\ntitle: Kiste\nsearch_engines: true\n---\nEin Honigglas";
    let config = PLAIN.replace("\"Geschenke/Neu\"", "\"Geschenke/Neu\", \"Geschenke/Neu/tief\"");
    let site = site::Site::with_config(&format!("url = \"https://gifts.example/\"\nsearch = true\n{config}"), &[
        ("index.md", "Home"), ("Geschenke/index.md", "---\nsearch_engines: true\nchildren_depth: all\n---\nAll"),
        ("Geschenke/Neu/kiste.md", gift), ("Geschenke/Neu/tief/topf.md", "Ein Topf"), ("Geschenke/korb.md", gift),
    ]);
    let sitemap = site.html("sitemap.xml");
    let for_machines = fs::read_to_string(site.output("llms.txt")).unwrap();
    for (page, kept_out) in [("geschenke/neu/kiste/", true), ("geschenke/neu/tief/topf/", true), ("geschenke/neu/", true), ("geschenke/neu/tief/", true),
        ("geschenke/korb/", false), ("geschenke/", false)] {
        assert_eq!(site.html(&format!("{page}index.html")).contains("content=\"noindex"), kept_out, "{page}");
        assert_eq!(!sitemap.contains(&format!("https://gifts.example/{page}<")), kept_out, "{page}: {sitemap}");
        assert_eq!(!for_machines.contains(&format!("https://gifts.example/{page})")), kept_out, "{page}: {for_machines}");
    }
    assert!(site.html("geschenke/neu/index.html").contains("geschenke/neu/kiste/"), "the site's lists show it");
    assert!(searched(&site, "Ein Topf"), "and so does its search");
}

/// A feed reader keeps what it fetched, whatever becomes of the file.
#[test]
fn a_guests_page_is_in_no_feed_until_its_owner_moves_it() {
    let site = site::Site::with_config(&format!("url = \"https://gifts.example/\"\n{PLAIN}"), &[
        ("index.md", "Home"), ("Geschenke/Neu/2026-12-01 Kiste.md", "Ein Honigglas"), ("Geschenke/2026-12-02 Korb.md", "Ein Topf"),
    ]);
    for feed in ["rss.xml", "feed.json"] {
        let feed = site.html(feed);
        assert!(feed.contains("Ein Topf") && !feed.contains("Honigglas") && !feed.contains("geschenke/neu/"), "{feed}");
    }
}

/// As the editor of a cloud drive saves what a visitor types on a phone.
#[test]
fn a_file_with_one_link_and_a_sentence_draws_a_card_that_leads_there() {
    let site = site::Site::with_config(PLAIN, &[
        ("index.md", "Home"), ("Geschenke/index.md", "---\nchildren_style: summary\n---\nAll"), ("Geschenke/Neu/Honig.md", "<https://honig.example/glas>\n\nEin Glas"),
        ("Geschenke/Honig.md", "Ein Glas vom Imker nebenan. <https://honig.example/glas>"),
    ]);
    let leads_there = |page: &str| assert!(site.html(page).contains("href=\"https://honig.example/glas\""), "{page}: {}", seen(&site.html(page)));
    leads_there("geschenke/neu/index.html");
    leads_there("geschenke/index.html");
    let text = seen(&site.html("geschenke/index.html"));
    assert!(text.contains("Honig") && text.contains("EinGlasvomImkernebenan") && !text.contains("honig.example/glas"), "{text}");
}

/// Two visitors may name their files alike, and one may empty theirs.
#[test]
fn two_names_for_one_address_and_an_empty_file_are_no_problem_of_the_site() {
    let site = site::Site::unbuilt("de", PLAIN, &[
        ("index.md", "Home"), ("Geschenke/Neu/Alte Kiste.md", "Eins"), ("Geschenke/Neu/alte-kiste.md", "Zwei"), ("Geschenke/Neu/leer.md", ""),
        ("Geschenke/Neu/altmark-kiste.de.md", "Drei"), ("Korb.md", "---\nurl: geschenke/neu/korb\n---\nVom Haus"), ("Geschenke/Neu/korb.md", "Vier"),
    ]);
    for (name, format) in [("kiste.png", image::ImageFormat::Png), ("kiste.jpg", image::ImageFormat::Jpeg)] {
        write_bytes(&site, &format!("Geschenke/Neu/{name}"), &picture(40, 30, format));
    }
    let built = site.rebuild_logged();
    assert_eq!(built.problems, Vec::<String>::new());
    assert!(site.html("geschenke/neu/korb/index.html").contains("Vom Haus"), "the owner's page keeps its address");
    for text in ["Eins", "Zwei", "Drei", "Vier"] {
        assert!(found(&site, text).iter().any(|f| f.ends_with("/index.html")), "{text}");
    }
}

/// Not by its own word, and not by one its folder has from the owner.
#[test]
fn a_guests_page_goes_to_no_channel() {
    let site = site::Site::with_config(&format!("url = \"https://gifts.example/\"\n{PLAIN}"), &[
        ("index.md", "---\ncascade:\n  syndicate: [bluesky]\n---\nHome"), ("post.md", "Ours"),
        ("Geschenke/Neu/kiste.md", "---\nsyndicate: [mastodon]\n---\nEin Topf"),
    ]);
    let map = moss_build::build::scan::article_map::ArticleMap::load(&site.root.join(".moss")).unwrap();
    let goes_out = |source: &str| {
        let page = map.articles.values().find(|a| a.source_path == source).unwrap_or_else(|| panic!("{source}"));
        (!page.hidden_from_search_engines, page.syndicate.clone().unwrap_or_default())
    };
    assert_eq!(goes_out("post.md"), (true, vec!["bluesky".to_string()]));
    assert_eq!(goes_out("Geschenke/Neu/kiste.md"), (false, vec![]));
}
