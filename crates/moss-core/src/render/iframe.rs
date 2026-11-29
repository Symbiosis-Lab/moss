//! Iframe embed synthesizer.
//!
//! Receives the parsed [`TitleParams`], the source URL, and an
//! [`AssetSnapshot`]. Emits final `<iframe>` HTML.
//!
//! **Sole iframe HTML emitter.** The markdown embed dispatcher, external URL
//! embeds (`url_embed.rs`) and moss-build's folder-as-iframe feature, which
//! passes empty `TitleParams`, all converge here.

use crate::asset_snapshot::AssetSnapshot;
use crate::media::Placement;
use crate::render::placement::placement_attrs;
use crate::resolve::embed_renderer::html_escape_attr;
use crate::resolve::title_params::TitleParams;

/// Base wrapper class — kept in sync with moss-core's `CLASS_EMBED`
/// (`crates/moss-core/src/resolve/embed_renderer.rs`).
const CLASS_EMBED: &str = "moss-embed";

/// Synthesize iframe embed HTML for `Tag::Link` with `moss:kind=iframe` title.
///
/// Reads from `params`:
/// - `query` — appended to `src` after `?`
/// - `fragment` — appended to `src` after `#`
/// - `data-width` — canonical width token (`body | wide | page | screen`),
///   emitted as `data-width="…"` on the iframe
/// - `width` — pixel/percent dimension (e.g. `400px`, `100%`), emitted as
///   the HTML `width="…"` attribute
/// - `height` — a `px`, `%` or `vh` dimension, emitted as the
///   `--moss-embed-height` property in the iframe's one `style` attribute;
///   an HTML `height` attribute reads only pixels, so `100vh` there is 100px
/// - `title` — accessible name, emitted as `title="…"` attribute
///
/// Byte shape:
///
/// ```text
/// <iframe class="moss-embed" data-type="iframe"{data-width} src="{src}"{title}{width}{style} loading="lazy"></iframe>
/// ```
///
/// `assets` is currently unused — iframes target HTML files which moss does
/// not transform, so there is no variant URL to resolve. Kept in the
/// signature for parity with the other synthesizers (image, video, audio)
/// where it carries the variant manifest.
#[allow(unused_variables)]
pub fn synthesize_iframe_html(
    params: &TitleParams,
    placement: &Placement,
    src: &str,
    assets: &AssetSnapshot,
) -> String {
    // Reconstruct the iframe `src` from the URL slot + the `query` /
    // `fragment` params. pulldown-cmark would percent-encode `?` and `#`
    // if they stayed in the URL slot, so they travel as params and are put
    // back here.
    let mut full_src = String::from(src);
    if let Some(q) = params.get("query") {
        full_src.push('?');
        full_src.push_str(q);
    }
    if let Some(f) = params.get("fragment") {
        full_src.push('#');
        full_src.push_str(f);
    }

    let data_provider_attr = match params.get("data-provider") {
        Some(p) if !p.is_empty() => format!(r#" data-provider="{}""#, html_escape_attr(p)),
        _ => String::new(),
    };

    let place = placement_attrs(placement);
    let class_value = place.class_value(CLASS_EMBED);

    // Every frame needs an accessible name (WCAG 4.1.2): the author's or the
    // provider's title, else the name of the page it shows.
    let title = match params.get("title") {
        Some(t) => t.to_string(),
        None => frame_name_from_src(src),
    };
    let title_attr = format!(" title=\"{}\"", html_escape_attr(&title));

    let width_attr = match params.get("width") {
        Some(w) => format!(" width=\"{}\"", html_escape_attr(w)),
        None => String::new(),
    };

    let style: Vec<String> = placement.size.iter().map(|pct| format!("width:{pct}"))
        .chain(params.get("height").map(|h| format!("--moss-embed-height:{h}")))
        .collect();
    let style_attr = if style.is_empty() { String::new() } else { format!(r#" style="{}""#, html_escape_attr(&style.join(";"))) };

    let allow_attr = match params.get("allow") {
        Some(a) if !a.is_empty() => format!(" allow=\"{}\"", html_escape_attr(a)),
        _ => String::new(),
    };

    let sandbox_attr = match params.get("sandbox") {
        Some(s) if !s.is_empty() => format!(" sandbox=\"{}\"", html_escape_attr(s)),
        _ => String::new(),
    };

    let allowfullscreen_attr = if params.get("allowfullscreen") == Some("true") {
        " allowfullscreen"
    } else {
        ""
    };

    format!(
        "<iframe class=\"{}\" data-type=\"iframe\"{}{} src=\"{}\"{}{}{}{}{}{} loading=\"lazy\"></iframe>",
        class_value,
        data_provider_attr,
        place.data_width_attr,
        html_escape_attr(&full_src),
        title_attr,
        width_attr,
        allow_attr,
        sandbox_attr,
        allowfullscreen_attr,
        style_attr,
    )
}

/// `app/index.html` → `app`, `charts/sales.html` → `sales`: the last path
/// segment that names something, without its extension.
fn frame_name_from_src(src: &str) -> String {
    let path = src.split(['?', '#']).next().unwrap_or(src).trim_end_matches('/');
    let mut segments = path.rsplit('/').filter(|s| !s.is_empty() && *s != "." && *s != "..");
    let last = segments.next().unwrap_or("");
    let named = if matches!(last, "index.html" | "index.htm") { segments.next().unwrap_or(last) } else { last };
    let stem = named.strip_suffix(".html").or_else(|| named.strip_suffix(".htm")).unwrap_or(named);
    if stem.is_empty() { src.to_string() } else { stem.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::params_with;

    fn empty_snapshot() -> AssetSnapshot {
        AssetSnapshot::new()
    }

    #[test]
    fn iframe_basic_shape() {
        let p = params_with(&[("kind", "iframe")]);
        let out = synthesize_iframe_html(&p, &Placement::default(), "widget.html", &empty_snapshot());
        assert!(out.contains("<iframe"));
        assert!(out.contains(r#"src="widget.html""#));
        assert!(out.contains(r#"loading="lazy""#));
        assert!(out.contains(r#"class="moss-embed""#));
        assert!(out.contains(r#"data-type="iframe""#));
    }

    #[test]
    fn iframe_carries_the_whole_placement() {
        let p = params_with(&[("kind", "iframe")]);
        let place = Placement {
            width: Some("wide"),
            align: Some(crate::media::AlignSide::Right),
            size: None,
        };
        let out = synthesize_iframe_html(&p, &place, "widget.html", &empty_snapshot());
        assert!(out.contains(r#"data-width="wide""#), "got: {}", out);
        assert!(out.contains(r#"class="moss-embed moss-align-right""#), "got: {}", out);
        // A size replaces the width token (render/placement.rs).
        let sized = Placement { size: Some("40%".to_string()), ..place };
        let out = synthesize_iframe_html(&p, &sized, "widget.html", &empty_snapshot());
        assert!(out.contains(r#"style="width:40%""#), "got: {}", out);
        assert!(!out.contains("data-width"), "got: {}", out);
    }

    #[test]
    fn iframe_with_query_param() {
        let p = params_with(&[("kind", "iframe"), ("query", "k=v&x=y")]);
        let out = synthesize_iframe_html(&p, &Placement::default(), "widget.html", &empty_snapshot());
        assert!(
            out.contains(r#"src="widget.html?k=v"#)
                || out.contains(r#"src="widget.html?k=v&amp;x=y""#),
            "expected query in src, got: {}",
            out
        );
    }

    #[test]
    fn iframe_without_a_title_is_named_after_the_page_it_shows() {
        let p = params_with(&[("kind", "iframe")]);
        let named = |src| synthesize_iframe_html(&p, &Placement::default(), src, &empty_snapshot());
        assert!(named("widget.html").contains(r#"title="widget""#), "{}", named("widget.html"));
        assert!(named("../app/index.html").contains(r#"title="app""#), "{}", named("../app/index.html"));
        assert!(named("/charts/sales.htm?k=v").contains(r#"title="sales""#), "{}", named("/charts/sales.htm?k=v"));
    }

    #[test]
    fn iframe_with_title() {
        let p = params_with(&[("kind", "iframe"), ("title", "My Widget")]);
        let out = synthesize_iframe_html(&p, &Placement::default(), "widget.html", &empty_snapshot());
        assert!(out.contains(r#"title="My Widget""#));
    }

    #[test]
    fn iframe_with_allow_attr() {
        let p = params_with(&[("allow", "autoplay; encrypted-media")]);
        let out = synthesize_iframe_html(&p, &Placement::default(), "x.html", &empty_snapshot());
        assert!(out.contains(r#"allow="autoplay; encrypted-media""#), "got: {out}");
    }

    #[test]
    fn iframe_with_sandbox_attr() {
        let p = params_with(&[("sandbox", "allow-scripts allow-same-origin")]);
        let out = synthesize_iframe_html(&p, &Placement::default(), "x.html", &empty_snapshot());
        assert!(out.contains(r#"sandbox="allow-scripts allow-same-origin""#), "got: {out}");
    }

    #[test]
    fn iframe_with_allowfullscreen() {
        let p = params_with(&[("allowfullscreen", "true")]);
        let out = synthesize_iframe_html(&p, &Placement::default(), "x.html", &empty_snapshot());
        assert!(out.contains("allowfullscreen"), "got: {out}");
    }

    #[test]
    fn iframe_without_allow_omits_attr() {
        let p = params_with(&[]);
        let out = synthesize_iframe_html(&p, &Placement::default(), "x.html", &empty_snapshot());
        assert!(!out.contains("allow="), "got: {out}");
        assert!(!out.contains("sandbox="), "got: {out}");
        assert!(!out.contains("allowfullscreen"), "got: {out}");
    }

    #[test]
    fn iframe_allow_empty_string_is_omitted() {
        // Empty string should be treated same as absent — no allow= attr emitted
        let p = params_with(&[("allow", "")]);
        let out = synthesize_iframe_html(&p, &Placement::default(), "x.html", &empty_snapshot());
        assert!(!out.contains("allow="), "got: {out}");
    }

    #[test]
    fn iframe_allowfullscreen_false_is_omitted() {
        // Only "true" emits the boolean attr; any other value is treated as absent
        let p = params_with(&[("allowfullscreen", "false")]);
        let out = synthesize_iframe_html(&p, &Placement::default(), "x.html", &empty_snapshot());
        assert!(!out.contains("allowfullscreen"), "got: {out}");
    }

}
