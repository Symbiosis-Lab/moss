//! The pictures a page places in frames and the shape of each frame: what the
//! hero and the grid cells say of themselves at parse time, and the lead
//! picture the build's cover chain resolves once every page is known.

use crate::build::assets::paths::PathResolver;
use crate::build::page::cover::{CoverLookups, ShareCover};
use crate::build::page::meta::CoverRef;
use crate::build::types::{ParsedDocument, PicturePlaces};
use moss_core::asset_snapshot::AssetSnapshot;
use moss_core::ast::{Block, Document, HeroShortcode, Shortcode, Url};
use moss_core::media::FrameKind;
use moss_core::page::card_pictures::{is_raster_picture, PagePicture};
use std::collections::BTreeMap;

/// A picture's path from the site root with the frames it is placed in, each
/// with the shape the page gives it where that is not the stylesheet's own.
type Placed = Vec<(String, Vec<(FrameKind, Option<f64>)>)>;

fn raster(url: &Url) -> Option<String> {
    match url {
        Url::Resolved(r) if is_raster_picture(&r.href) => Some(r.href.clone()),
        _ => None,
    }
}

/// What the page's own markup places: the opening hero's pictures (`hero` is
/// the hero taken out of `doc`) and every picture in a grid's cell.
pub fn places_of(doc: &Document, hero: Option<&HeroShortcode>) -> PicturePlaces {
    let slides = hero.map(|h| h.image.iter().chain(&h.extra_images).filter_map(raster).collect()).unwrap_or_default();
    let hero_ratio = super::super::markdown::typed_renderers::hero_frames(false, hero.and_then(|h| h.max_height.as_ref())).first().and_then(|f| f.1).unwrap_or_default();
    let mut cells = Vec::new();
    moss_core::ast::visit_blocks(doc, |block| {
        if let Block::Shortcode(Shortcode::Grid(grid)) = block {
            for cell in &grid.cells {
                cells.extend(moss_core::ast::block_images(&Document::from_blocks(cell.clone())).iter().filter_map(|i| raster(i.src)));
            }
        }
        true
    });
    PicturePlaces { hero: slides, hero_ratio, cells }
}

fn place(out: &mut Placed, src: &str, frames: &[(FrameKind, Option<f64>)]) {
    let src = moss_core::resolve::fuzzy_path::percent_decode_path(src.trim_start_matches('/')).to_string();
    let at = out.iter().position(|(s, _)| s.eq_ignore_ascii_case(&src)).unwrap_or_else(|| {
        out.push((src, Vec::new()));
        out.len() - 1
    });
    for frame in frames {
        if !out[at].1.iter().any(|(kind, _)| *kind == frame.0) {
            out[at].1.push(*frame);
        }
    }
}

/// What the cover chain and the picture sizes are read from, for the whole build.
pub struct SiteInputs<'a> {
    pub path_resolver: &'a PathResolver,
    pub source_root: &'a std::path::Path,
    pub share_cover: ShareCover,
    pub lookups: &'a CoverLookups<'a>,
    pub assets: &'a AssetSnapshot,
}

/// Add the page's lead picture, the one the build's cover chain resolves, in
/// the listing card's three shapes. A page that opts out of a cover has none.
fn place_leads(out: &mut Placed, doc: &ParsedDocument, site: &SiteInputs<'_>) {
    if doc.cover_opted_out {
        return;
    }
    let lead = crate::build::page::og_choice::lead_cover(Some(doc), site.path_resolver, site.source_root, site.share_cover, site.lookups);
    if let Some(CoverRef::Local(path)) = lead.filter(|c| matches!(c, CoverRef::Local(p) if is_raster_picture(p.as_str()))) {
        place(out, path.as_str(), &[(FrameKind::ListingCard, None), (FrameKind::ListingCardNarrow, None), (FrameKind::ListingCardLead, None)]);
    }
}

/// Each page's pictures with their frames, by the page's url path. A picture
/// the build has no size for is left out: its frames cannot be drawn.
pub fn pictures_by_page(documents: &[ParsedDocument], site: &SiteInputs<'_>) -> BTreeMap<String, Vec<PagePicture>> {
    documents
        .iter()
        .filter(|doc| !doc.slot_only)
        .filter_map(|doc| {
            let mut placed = Placed::new();
            let places = &doc.picture_places;
            for src in &places.hero {
                place(&mut placed, src, &[(FrameKind::HeroDesktop, Some(places.hero_ratio)), (FrameKind::HeroPhone, None)]);
            }
            for src in &places.cells {
                place(&mut placed, src, &[(FrameKind::GridCell, None)]);
            }
            place_leads(&mut placed, doc, site);
            let pictures: Vec<PagePicture> = placed
                .iter()
                .filter_map(|(src, frames)| {
                    let (w, h) = moss_core::render::image::lookup_dims(site.assets, src).filter(|&(w, h)| w > 0 && h > 0)?;
                    Some(PagePicture::new(src, f64::from(w) / f64::from(h), frames))
                })
                .collect();
            (!pictures.is_empty()).then(|| (doc.url_path.clone(), pictures))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::content::MediaMetadata;
    use moss_core::page::card_pictures::BodyPicture;

    /// Every page asks for its pictures by address, so a site's saves slow down
    /// with pages × pictures unless the pages share one answer per picture.
    #[test]
    fn a_pictures_address_is_worked_out_once_for_all_pages() {
        let images: Vec<MediaMetadata> = (0..5)
            .map(|n| MediaMetadata {
                path: format!("Photos/{n}.jpg"),
                file_type: "jpg".into(),
                size: 0,
                modified: None,
                dimensions: Some((400, 400)),
                dominant_color: None,
                lqip_data_uri: None,
                is_animated: false,
            })
            .collect();
        let candidates: Vec<BodyPicture> =
            (0..3).map(|n| BodyPicture { href: format!("/photos/{n}.jpg"), alt: String::new() }).collect();
        let documents: Vec<ParsedDocument> = (0..4)
            .map(|n| ParsedDocument {
                url_path: format!("{n}/index.html"),
                body_cover_candidates: candidates.clone(),
                ..Default::default()
            })
            .collect();
        let root = tempfile::tempdir().unwrap();
        let overrides = std::collections::HashMap::new();
        let site = SiteInputs {
            path_resolver: &PathResolver::new(),
            source_root: root.path(),
            share_cover: ShareCover::Auto,
            lookups: &CoverLookups::new(&images, &overrides),
            assets: &AssetSnapshot::default(),
        };
        let worked_out = &crate::build::page::cover::ADDRESSES_WORKED_OUT;
        worked_out.set(0);
        pictures_by_page(&documents, &site);
        assert_eq!(worked_out.get(), images.len());
    }
}
