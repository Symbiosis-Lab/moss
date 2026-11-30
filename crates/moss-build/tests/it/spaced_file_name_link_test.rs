//! A link reaches a page whose file name starts or ends with spaces, and the
//! page keeps the address it had before links could reach it.

use crate::site::Site;

fn site() -> Site {
    Site::new(&[
        ("index.md", "---\ntitle: Example Lab\n---\n\nWelcome.\n"),
        ("courses/index.md", "---\ntitle: Courses\n---\n\n* [[Field Notes]]\n* [[Deep Time]]\n"),
        ("courses/  Field Notes.md", "---\ntitle: Field Notes\n---\n\nA course.\n"),
        ("courses/Deep Time .md", "---\ntitle: Deep Time\n---\n\nAnother.\n"),
    ])
}

#[test]
fn a_link_reaches_a_file_named_with_outer_spaces() {
    let site = site();
    let served = site.served();
    for page in ["courses/field-notes/index.html", "courses/deep-time/index.html"] {
        assert!(served.contains(page), "{page} is not served: {served:?}");
    }
    let (_, body) = site.links("courses/index.html");
    for href in ["field-notes/", "deep-time/"] {
        assert!(body.iter().any(|h| h == href), "no link to {href}: {body:?}");
    }
}
