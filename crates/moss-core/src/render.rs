//! HTML synthesizers for moss-emitted markdown content.
//!
//! Each submodule owns one media kind's `<X>` emission given typed
//! inputs (`TitleParams`, `&AssetSnapshot`, source URL). Pure functions:
//! no I/O, no async, no Tauri primitives. Consumed by moss-build's
//! markdown pipeline (the wikilink-embed dispatcher) and by moss-core's own
//! shortcode renderers.
pub mod audio;
pub mod cards;
pub mod html_tags;
pub mod iframe;
pub mod image;
pub mod markdown;
pub mod model;
pub mod pdf;
pub mod placement;
pub mod url_embed;
pub mod video;

/// A [`TitleParams`](crate::resolve::title_params::TitleParams) holding
/// `kvs`, for the synthesizers' tests.
#[cfg(test)]
pub(crate) fn params_with(kvs: &[(&str, &str)]) -> crate::resolve::title_params::TitleParams {
    let mut p = crate::resolve::title_params::TitleParams::default();
    for (k, v) in kvs {
        p.insert(*k, *v);
    }
    p
}
