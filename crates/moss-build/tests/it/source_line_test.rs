//! A click in the preview opens the editor at the block's `data-source-line`,
//! which must be the block's line in the editor's body (below the
//! frontmatter, counted from 1) however much the text above it was rewritten
//! before it was parsed: an inlined note, a `%%` comment, a CriticMarkup
//! deletion.

use crate::site::Site;

const BODY: &str = "\
![[note]]

PEMBED

%% one
two %%

PCOMMENT

<!-- html
comment -->

PHTML

:::grid 2
cell a
+++
cell b
:::

PGRID

inside para %%x
y%% end

PINLINE

{--del
eted--} text

PCRITIC

line a
%% whole line %%
line b

PWHOLE

%% solo %%

PSOLO
";

#[test]
fn a_marker_below_a_rewritten_construct_keeps_its_editor_line() {
    let site = Site::new(&[
        ("page.md", &format!("---\ntitle: Pointing\n---\n{BODY}")),
        ("note.md", "---\ntitle: Note\n---\nn1\n\nn2\n\nn3\n"),
    ]);
    let html = site.html("page/index.html");
    let wrong: Vec<String> = BODY
        .lines()
        .enumerate()
        .filter(|(_, line)| line.starts_with('P') && line.len() > 1 && line.chars().all(|c| c.is_ascii_uppercase()))
        .filter_map(|(index, marker)| {
            let expected = index + 1;
            let found = html.split(&format!(">{marker}</p>")).next().and_then(|head| {
                let open = head.rfind("<p ")?;
                let tag = &head[open..];
                let at = tag.find("data-source-line=\"")? + "data-source-line=\"".len();
                tag[at..].split('"').next()?.parse::<usize>().ok()
            });
            (found != Some(expected)).then(|| format!("{marker}: editor line {expected}, preview says {found:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// 1x1 PNG.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49,
    0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D,
    0x1D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

#[test]
fn a_hero_below_a_comment_keeps_its_editor_line() {
    let site = Site::new(&[("page.md", "---\ntitle: Pointing\n---\n%% c\nd %%\n\n:::hero {image=day.png}\n## Hello\n:::\n\nAfter.\n")]);
    std::fs::write(site.root.join("day.png"), PNG).unwrap();
    site.rebuild();
    let html = site.html("page/index.html");
    let from = html.find("class=\"moss-hero").expect("a hero");
    let hero = &html[from..from + html[from..].find("</section>").expect("the hero closes")];
    assert!(hero.contains("data-source-range=\"4-6\""), "{hero}");
}
