//! Sync test: every inline copy of the moss mark carries the same path data.
//!
//! ## Why this exists
//!
//! moss draws its mark in four ways, and only two of them are files the
//! designer edits:
//!
//! * `icon.svg` — the detailed ink splash on a tight crop. The Finder folder
//!   stamp and the default favicon (whose 180 px rasterization is the iOS
//!   home-screen icon) derive from it. It is shipped as its own bytes, so it
//!   is also the one that has to pick its own colour rather than inherit one.
//! * `icon-plate.svg` — the same trace on a looser crop, for the app icon,
//!   where the drops that make it read as a splash have room to resolve. The
//!   Icon Composer bundle carries a second copy of it, which `gen-app-icons.sh`
//!   writes and the last test here holds to the original.
//! * `mark-small.svg` — the same trace again, re-cropped and simplified for
//!   sizes where the detail does not resolve. Tinted by CSS.
//! * two **inline** uses of that small mark, in the site colophon and in the
//!   launcher chrome. Both are inline because both tint it with `currentColor`,
//!   and the colophon ships in every page of every built site — a `<link>`
//!   would cost a request per page to save nothing.
//!
//! Only one of those two is a *copy*. `colophon.html` is already a substitution
//! template, so the colophon takes the outline from the SVG at build time via
//! `{moss_mark}` and cannot drift by construction. `launcher.html` has no such
//! seam — it is served to a webview as written — so its copy is literal, and
//! this test is what holds it to the source.
//!
//! Duplicated path data drifts silently — a stale logo renders perfectly.
//!
//! Regenerate every mark with `build-leaf.sh` in the moss-logo repo, then
//! paste the small one's two `d="…"` values into the launcher below.

use std::fs;
use std::path::{Path, PathBuf};

use crate::open_crate;
use open_crate::open_crate_dir;

/// `rel` is either desktop-relative (joined onto `CARGO_MANIFEST_DIR` as
/// before) or an `open:<crate>/...` marker, which resolves to that
/// workspace crate.
fn repo_file(rel: &str) -> PathBuf {
    if let Some(suffix) = rel.strip_prefix("open:") {
        let (crate_name, sub_path) = suffix
            .split_once('/')
            .expect("open crate marker names a sub-path");
        return open_crate_dir(crate_name).join(sub_path);
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
}

/// The detailed drop, and the small mark: both are compiled into the site
/// builder, so they live beside it in `crates/moss-build/icons/`.
const ICON_SVG: &str = "open:moss-build/icons/icon.svg";
const MARK_SMALL_SVG: &str = "open:moss-build/icons/mark-small.svg";
/// The plate is app-bundle art alone — nothing in a built site links it — so it
/// stays next to the rasters `gen-app-icons.sh` cuts from it.
const ICON_PLATE_SVG: &str = "icons/icon-plate.svg";
/// The Icon Composer bundle's source layer: a byte copy of the plate that
/// `gen-app-icons.sh` writes. Deliberately absent from `EVERY_MARK` — the
/// byte-equality test below subsumes every check that array performs on it.
const COMPOSER_LAYER_SVG: &str = "icons/moss.icon/Assets/icon.svg";
const EVERY_MARK: [&str; 3] = [ICON_SVG, MARK_SMALL_SVG, ICON_PLATE_SVG];

/// The green drop's two values. It is the one colour in the mark that carries
/// meaning, so it is also the one that has to move when the ground does.
const DROP_GREEN: &str = "#4f7031";
const DROP_GREEN_DARK: &str = "#a3d483";

/// The black half's dark-ground value, which the two members of `EVERY_RETINT`
/// deliberately do NOT share. mark.css paints a mark that stands beside a name
/// and must not out-weigh it; icon.svg paints one that is alone on a browser's
/// tab strip and only has to be recognised. The reasoning, and the measurements
/// under it, are in mark.css's own dark block.
const INK_DARK_BESIDE_A_NAME: &str = "--moss-mark-ink: #ccc;";
const INK_DARK_ALONE: &str = ".k{fill:#fff}";

/// Everything that paints the drop, and so decides what the retint rules match.
const EVERY_PAINTER: [&str; 4] = [
    ICON_SVG,
    MARK_SMALL_SVG,
    ICON_PLATE_SVG,
    "../../apps/desktop/app/launcher/launcher.html",
];

/// Everything that has to lift the drop on a dark ground. Two copies of one
/// policy: `icon.svg` is served standalone as the favicon, where no
/// stylesheet reaches it, and `mark.css` is the one rule the site and the
/// app both load — the site builder appends it, the launcher `@import`s it —
/// where each bundle must not carry a copy of its own.
const EVERY_RETINT: [&str; 2] = [ICON_SVG, "open:moss-build/src/assets/css/mark.css"];

/// Every `d="…"` in an SVG (or HTML fragment), in document order.
///
/// Order is part of the comparison, not an accident of parsing: the black body
/// is painted before the green, and swapping them would put the body on top of
/// the branch tips and detached drops it is meant to sit behind.
fn mark_paths(source: &str, what: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = source;
    while let Some(i) = rest.find(" d=\"") {
        rest = &rest[i + 4..];
        let end = rest.find('"').unwrap_or_else(|| panic!("unterminated d= in {what}"));
        found.push(rest[..end].to_string());
        rest = &rest[end..];
    }
    assert_eq!(
        found.len(),
        2,
        "expected two paths in {what}, found {}. The mark is two-tone by \
         distance, not drop identity: the far end of every branch, and every \
         drop that flew clear of the body, are moss green; the body that \
         stayed is black. One path means someone pasted a silhouette.",
        found.len()
    );
    found
}

#[test]
fn the_launcher_mark_matches_the_source_file() {
    let source = fs::read_to_string(repo_file(MARK_SMALL_SVG))
        .expect("mark-small.svg should exist — it is the source of truth for the mark");
    let want = mark_paths(&source, MARK_SMALL_SVG);

    // Long enough that a truncated paste is caught, and a sanity check that we
    // did not match some unrelated one-glyph icon.
    assert!(
        want[0].len() > 500,
        "mark-small.svg's black path is only {} chars — that is not the leaf's body",
        want[0].len()
    );

    let rel = "../../apps/desktop/app/launcher/launcher.html";
    let html = fs::read_to_string(repo_file(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
    let inline = html
        .split("<svg")
        .find(|chunk| chunk.contains("viewBox=\"0 0 288 288\""))
        .unwrap_or_else(|| {
            panic!(
                "the launcher chrome ({rel}) has no <svg viewBox=\"0 0 288 288\"> — \
                 did the mark's viewBox change without this test being updated?"
            )
        });
    assert_eq!(
        mark_paths(inline, "the launcher chrome"),
        want,
        "the launcher chrome ({rel}) draws a different mark than \
         mark-small.svg. Paste the source file's two d=\"…\" values into it."
    );
}

/// The colophon's half of the same guarantee: it must keep taking the outline
/// from the SVG rather than acquiring a literal copy of its own.
#[test]
fn the_colophon_substitutes_the_mark_rather_than_copying_it() {
    let shell = fs::read_to_string(repo_file("open:moss-build/src/assets/templates/colophon.html")).unwrap();
    assert!(
        shell.contains("{moss_mark}"),
        "colophon.html should draw the colophon mark from the {{moss_mark}} \
         placeholder. If someone pasted the outline back in, the site colophon \
         has become a second place the mark is written down."
    );
    assert!(
        !shell.contains(r#"d="{moss_mark}""#),
        "{{moss_mark}} now substitutes the mark's whole <path> set, not one \
         outline — wrapping it in a single d=\"…\" drops the green drop."
    );
}

/// The detailed mark and the small mark are separate artifacts on purpose, but
/// they must not be *swapped*: the small one is what gets inlined per-page.
#[test]
fn the_two_marks_stay_distinct_and_correctly_sized() {
    let small = fs::read_to_string(repo_file(MARK_SMALL_SVG)).unwrap();
    let detail = fs::read_to_string(repo_file(ICON_SVG)).unwrap();
    let plate = fs::read_to_string(repo_file(ICON_PLATE_SVG)).unwrap();

    assert!(
        small.len() * 4 < detail.len(),
        "mark-small.svg ({} bytes) is no longer meaningfully smaller than \
         icon.svg ({} bytes). It is inlined into every page of every built \
         site; the detailed mark is a single cached asset. If they have \
         converged, one of them was overwritten with the other.",
        small.len(),
        detail.len()
    );
    assert!(
        small.contains("currentColor"),
        "mark-small.svg must stay tintable — the launcher and colophon both \
         colour it from CSS"
    );
    assert!(
        detail.contains("prefers-color-scheme:dark"),
        "icon.svg is written out as a site's favicon, where nothing else can \
         colour it — a pure black drop would vanish on a dark tab strip. It \
         has to carry its own dark-scheme rule."
    );
    assert!(
        viewbox_side(&plate) > viewbox_side(&detail),
        "icon-plate.svg is meant to be a LOOSER crop of the same trace than \
         icon.svg ({} vs {} units). Equal or tighter means only one of the two \
         was regenerated, and the app icon no longer shows its detached drops.",
        viewbox_side(&plate),
        viewbox_side(&detail)
    );
}

fn viewbox_side(svg: &str) -> f64 {
    let vb = svg.split("viewBox=\"").nth(1).expect("no viewBox").split('"').next().unwrap();
    vb.split_whitespace().nth(2).expect("viewBox needs 4 numbers").parse().expect("viewBox width")
}

/// The `.icon` bundle's layer is generated, and generated files rot when the
/// generator stops being run: `cp` is one line of `gen-app-icons.sh`, and a
/// plate regenerated without it leaves the Xcode-built icon a version behind
/// with nothing to say so. Hand-keeping it lets the drift this
/// catches happen.
#[test]
fn the_icon_composer_layer_is_a_byte_copy_of_the_plate() {
    assert_eq!(
        fs::read(repo_file(COMPOSER_LAYER_SVG)).unwrap(),
        fs::read(repo_file(ICON_PLATE_SVG)).unwrap(),
        "{COMPOSER_LAYER_SVG} has drifted from {ICON_PLATE_SVG}. Re-run \
         scripts/gen-app-icons.sh, which copies one to the other."
    );
}

/// The drop is retinted by attribute selector — `[fill="#4f7031"]` — rather
/// than by a class, because two of the three places that owe the rule are
/// stylesheets reaching into an SVG they do not own. That buys one hazard: a
/// selector keyed on a literal stops matching silently if the literal moves,
/// and a drop left dark on a dark ground looks like a design choice rather
/// than a bug. This is the test that makes it loud.
#[test]
fn every_dark_ground_lifts_the_green_drop() {
    for name in EVERY_PAINTER {
        let text = fs::read_to_string(repo_file(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(
            text.contains(&format!("fill=\"{DROP_GREEN}\"")),
            "{name} no longer paints its green drop {DROP_GREEN}. Every              `[fill=\"{DROP_GREEN}\"]` rule that lifts the drop on dark now              matches nothing, and matching nothing is not an error anywhere."
        );
    }
    for name in EVERY_RETINT {
        let text = fs::read_to_string(repo_file(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(
            text.contains(&format!("[fill=\"{DROP_GREEN}\"]")),
            "{name} no longer selects the green drop by the literal it is              painted with. See the list in EVERY_RETINT: both carry this rule,              because neither can read the other."
        );
        assert!(
            text.contains(DROP_GREEN_DARK),
            "{name} does not lift the green drop to {DROP_GREEN_DARK} on a dark              ground. At {DROP_GREEN} it sits a shade above the ground beside a              drop turned white: the two-tone reading inverts and the tips              read as a smudge."
        );
    }
}

/// The other half of the same two-copy policy, and the half that had no gate:
/// when the small mark's dark ink moves off `#fff`, `icon.svg`
/// can stay behind with nothing to say so, because the test above holds only the
/// green. The two values are meant to differ — see the consts — so what has to
/// be held is the *pair*, not either one: matched, they are a decision; drifted,
/// they are an accident, and both states look identical in a diff.
#[test]
fn the_two_dark_inks_stay_deliberately_apart() {
    let css = fs::read_to_string(repo_file("open:moss-build/src/assets/css/mark.css")).unwrap();
    let icon = fs::read_to_string(repo_file(ICON_SVG)).unwrap();

    // Exactly one dark arm. A built site sets data-theme before first paint,
    // so `[data-theme="dark"]` is the only way a page is dark; there is no
    // `prefers-color-scheme` twin, and a second copy reappearing here is the drift this test exists to catch.
    assert_eq!(
        css.matches(INK_DARK_BESIDE_A_NAME).count(),
        1,
        "mark.css must set `{INK_DARK_BESIDE_A_NAME}` in exactly one dark arm, \
         `[data-theme=\"dark\"]`. Zero means the mark beside the launcher's name \
         and the site's colophon keeps its light-ground ink on a dark page; two \
         means a `prefers-color-scheme` twin is back, which is dead when the \
         attribute agrees with the OS and wrong when it does not."
    );
    assert!(
        icon.contains(INK_DARK_ALONE),
        "icon.svg must keep `{INK_DARK_ALONE}` for its dark ground. Dimming it to \
         match mark.css looks like tidying up and is a regression: no stylesheet \
         reaches the favicon, and a tab strip is far lighter than the app's \
         chrome, so the ink that is right beside a name loses the contrast this \
         mark needs standing alone at 16px."
    );
}

/// An XML comment may not contain `--`. Every mark carries a hand-written
/// header comment, and a stray em-dash-as-two-hyphens in one makes the whole
/// file unparseable — which for `icon.svg` means a favicon no browser renders,
/// and for any of them a hard failure in `gen-app-icons.sh`. It costs one
/// render to find and nothing to prevent.
#[test]
fn the_icon_comments_stay_well_formed_xml() {
    for name in EVERY_MARK {
        let svg = fs::read_to_string(repo_file(name)).unwrap();
        let mut rest = svg.as_str();
        while let Some(i) = rest.find("<!--") {
            rest = &rest[i + 4..];
            let end = rest
                .find("-->")
                .unwrap_or_else(|| panic!("{name}: unterminated <!-- comment"));
            assert!(
                !rest[..end].contains("--"),
                "{name}: its header comment contains `--`, which XML forbids \
                 inside a comment. The file will not parse at all. Reword it \
                 (a comma or an em dash works)."
            );
            rest = &rest[end + 3..];
        }
    }
}

// ---------------------------------------------------------------------------
// The wordmark: the name beside the mark, and the face it is written in.
// ---------------------------------------------------------------------------

/// Every file that has to agree on which element holds the launcher's wordmark:
/// the script that writes the name into it, the shared stylesheet that sets
/// its face, and the render gate's harness. The class is not written here — it
/// is read out of the markup below, so a rename in `launcher.html` propagates
/// as a failure rather than as a silent English word in a Chinese window.
const EVERY_WORDMARK_USER: [&str; 3] = [
    "../../apps/desktop/app/launcher/launcher.ts",
    "open:moss-build/src/assets/css/mark.css",
    "../../apps/desktop/tests/render-gates/app/harness/launcher-settings-harness.ts",
];

/// moss has three string tables, one per audience, and each one spells the
/// product's name: `colophon_name` under every built site, `menu_app_name` in
/// the native menus and the launcher's caption, and `launcher.wordmark` in the
/// launcher's own title bar. They cannot be one table — a site's language is
/// the reader's, the app's is the writer's, and one is Rust while the other is
/// TypeScript — so this is what stops them from becoming three names.
///
/// The policy itself is stated where the app table declares it:
/// `app_name_is_brand_in_english_and_calque_in_chinese` in app_strings.rs —
/// English keeps the brand, Chinese takes the 青苔 calque. That test asks it of
/// one table; this asks the three to answer alike.
#[test]
fn the_product_answers_to_one_name_per_language() {
    use moss::infra::app_config::AppLanguage;
    use moss_build::i18n::Language;

    let ui = fs::read_to_string(repo_file("../../apps/desktop/node_modules/@symbiosis-lab/moss-ui/src/ui/i18n/ui-strings.ts"))
        .expect("ui-strings.ts");

    for (site, app, block) in [
        (Language::En, AppLanguage::En, "\nconst EN = {"),
        (Language::ZhHans, AppLanguage::ZhHans, "\n  'zh-hans': {"),
        (Language::ZhHant, AppLanguage::ZhHant, "\n  'zh-hant': {"),
    ] {
        let start = ui
            .find(block)
            .unwrap_or_else(|| panic!("ui-strings.ts has no locale block {block:?}"));
        let key = "'launcher.wordmark': '";
        let at = ui[start..]
            .find(key)
            .unwrap_or_else(|| panic!("no launcher.wordmark in the {block:?} block"))
            + start
            + key.len();
        let launcher = &ui[at..at + ui[at..].find('\'').expect("unterminated value")];

        let colophon = moss_build::i18n::t(site, "colophon_name");
        let native = moss::infra::app_strings::app_t(app, "menu_app_name");
        assert_eq!(
            launcher, colophon,
            "the launcher's title bar and the site colophon disagree on moss's name in {site:?}"
        );
        assert_eq!(
            native, colophon,
            "the native chrome and the site colophon disagree on moss's name in {app:?}"
        );
    }
}

/// The Chinese name is set in Long Cang, and the launcher gets there without a
/// second copy of the font: its `@font-face` points `url()` at the same woff2
/// the site builder embeds, and repeats only the `unicode-range` — the guard
/// that keeps a two-glyph face from drawing blank boxes for everything else.
/// That literal is what this holds to the Rust one.
#[test]
fn the_launcher_writes_the_name_in_the_site_s_own_hand() {
    use moss_build::build::emit::stylesheet::COLOPHON_FONT_RANGE;

    let rel = "../../apps/desktop/app/launcher/launcher.css";
    let css = fs::read_to_string(repo_file(rel)).expect("launcher.css");

    // The font file. A literal `../../../crates/moss-build/...` in the
    // checked-in CSS no longer resolves relative to the stylesheet on disk —
    // Vite resolves this `url()` through its `@moss-build-assets` alias, so
    // the test resolves it the same way, not as a literal path.
    let url = css
        .split("src: url(\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .unwrap_or_else(|| panic!("{rel} declares no @font-face src"));
    let suffix = url
        .strip_prefix("@moss-build-assets/")
        .unwrap_or_else(|| {
            panic!(
                "{rel}'s @font-face src {url} no longer matches the \
                 `@moss-build-assets` alias vite.config.js defines — update both together"
            )
        });
    let font = open_crate_dir("moss-build").join("src/assets").join(suffix);
    assert!(
        font.exists(),
        "{rel} points its @font-face at {url} ({}), which is not a file — \
         the launcher's Chinese wordmark would fall back to the UI font",
        font.display()
    );
    assert_eq!(
        font.canonicalize().unwrap(),
        repo_file("open:moss-build/src/assets/fonts/LongCang-colophon.woff2")
            .canonicalize()
            .unwrap(),
        "{rel} embeds a different font from the one the site colophon uses"
    );

    let declared = css
        .split("unicode-range: ")
        .nth(1)
        .and_then(|rest| rest.split(';').next())
        .unwrap_or_else(|| panic!("{rel} declares no unicode-range"));
    let expected = COLOPHON_FONT_RANGE
        .iter()
        .map(|c| format!("U+{:X}", *c as u32))
        .collect::<Vec<_>>()
        .join(", ");
    assert_eq!(
        declared, expected,
        "{rel}'s unicode-range has drifted from COLOPHON_FONT_RANGE — \
         a character inside the range that the subset lacks draws a blank box, \
         and one outside it never reaches the face at all"
    );
}

/// The wordmark lives in an element of its own so a `textContent` write cannot
/// eat the mark beside it — which only works while the markup, the script that
/// writes into it, the rule that sets its face, and the render gate's harness
/// all name the same element.
#[test]
fn the_wordmark_element_is_named_the_same_everywhere() {
    let rel = "../../apps/desktop/app/launcher/launcher.html";
    let html = fs::read_to_string(repo_file(rel)).expect("launcher.html");
    // The span inside the title that reads `moss` — the English fallback the
    // markup ships — is the element the word lives in; its class is read from
    // there. Searched from the title rather than from the top of the file, so
    // a span reading `moss` anywhere above cannot quietly become the thing
    // this test guards.
    let title_at = html
        .find("class=\"launcher__title\"")
        .unwrap_or_else(|| panic!("{rel} has no launcher__title"));
    let title = &html[title_at..];
    let name_at = title
        .find(">moss</span>")
        .unwrap_or_else(|| panic!("{rel} has no span reading `moss` inside the title"));
    // Back to the tag that opens it, then forward to the class inside that tag.
    // `class` need not be the attribute the tag leads with, and a search that
    // assumed it was would walk past this span to an earlier one and guard the
    // wrong element's name.
    let tag = title[..name_at]
        .rfind("<span")
        .unwrap_or_else(|| panic!("{rel}: the span reading `moss` has no opening tag"));
    let attrs = &title[tag..name_at];
    let class_at = attrs
        .find("class=\"")
        .unwrap_or_else(|| panic!("{rel}: the span reading `moss` carries no class"))
        + "class=\"".len();
    let class = attrs[class_at..].split('"').next().unwrap();

    for user in EVERY_WORDMARK_USER {
        let text = fs::read_to_string(repo_file(user)).unwrap_or_else(|_| panic!("{user}"));
        assert!(
            text.contains(class),
            "{rel} holds the wordmark in .{class}, but {user} never mentions it — \
             the name would stay English in a Chinese window"
        );
    }
}
