//! What a frame keeps of a picture, and the frames a picture is placed in.
//!
//! A picture fills its frame under `object-fit: cover`, so its frame shows a
//! window of it. An author marks an [`Area`] every frame must keep in view;
//! [`Area::for_frame`] gives the `object-position` that keeps as much of it as
//! the frame's shape allows. The build and
//! a host's preview share this one computation, both tested against the rows of
//! `position.vectors.json`.

/// A rectangle of a picture, `focus:x%,y%,w%,h%` with integer percentages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Area {
    pub x: u8,
    pub y: u8,
    pub w: u8,
    pub h: u8,
}

impl Area {
    /// The area as written, or `None` when it is empty or leaves the picture.
    pub fn new(x: u8, y: u8, w: u8, h: u8) -> Option<Self> {
        (w > 0 && h > 0 && u16::from(x) + u16::from(w) <= 100 && u16::from(y) + u16::from(h) <= 100).then_some(Area { x, y, w, h })
    }

    /// The area's centre as percentages: where a position goes when no frame is known.
    pub fn centre(&self) -> (u8, u8) {
        let mid = |from: u8, len: u8| (u16::from(from) * 2 + u16::from(len)).div_ceil(2) as u8;
        (mid(self.x, self.w), mid(self.y, self.h))
    }

    /// What a frame of `frame_ratio` (width over height) keeps of a picture of
    /// `image_ratio`. Under `cover` the window is as wide or as tall as the
    /// frame lets it be, so the only choice is where it sits on the axis the
    /// frame crops: centred on the area, kept inside the picture.
    pub fn for_frame(&self, image_ratio: f64, frame_ratio: f64) -> Framed {
        let (window_w, window_h) = if frame_ratio > image_ratio { (1.0, image_ratio / frame_ratio) } else { (frame_ratio / image_ratio, 1.0) };
        let part = |v: u8| f64::from(v) / 100.0;
        let (x, w, y, h) = (part(self.x), part(self.w), part(self.y), part(self.h));
        let start = |from: f64, len: f64, window: f64| (from + len / 2.0 - window / 2.0).clamp(0.0, 1.0 - window);
        let (left, top) = (start(x, w, window_w), start(y, h, window_h));
        let position = |at: f64, window: f64| if window < 1.0 { at / (1.0 - window) * 100.0 } else { 50.0 };
        Framed { x: round2(position(left, window_w)), y: round2(position(top, window_h)), cut: window_w < w || window_h < h }
    }
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// How a frame shows a picture: the `object-position` percentages, rounded to
/// two places, and whether the frame is too small to keep the whole area.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Framed {
    pub x: f64,
    pub y: f64,
    pub cut: bool,
}

impl Framed {
    /// The CSS `object-position` value.
    pub fn css(&self) -> String {
        format!("{}% {}%", self.x, self.y)
    }
}

/// The frames the build draws a picture in, one per shape the stylesheet gives it.
/// The inventory names each picture's frames by kind; a host draws them from the ratios beside.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum FrameKind {
    /// The opening hero from 48rem.
    HeroDesktop,
    /// The opening hero on a phone.
    HeroPhone,
    /// A listing card's cover.
    ListingCard,
    /// A listing card's cover in a narrow grid.
    ListingCardNarrow,
    /// The lead card's cover.
    ListingCardLead,
    /// A picture in a grid's cell.
    GridCell,
}

/// A desktop hero's box is this tall as a share of its width (`--item-hero-ratio`'s fallback).
pub const HERO_BOX_HEIGHT_RATIO: f64 = 0.42;
/// A phone is read at this width, and its hero's box is at least 18rem tall.
pub const PHONE_WIDTH_PX: f64 = 390.0;
pub const PHONE_FLOOR_PX: f64 = 288.0;

impl FrameKind {
    /// The frame's width over height as moss's own stylesheet draws it, for a
    /// picture of `image_ratio`: a phone's hero shows the picture whole down to its floor.
    pub fn ratio(self, image_ratio: f64) -> f64 {
        match self {
            FrameKind::HeroDesktop => 1.0 / HERO_BOX_HEIGHT_RATIO,
            FrameKind::HeroPhone => image_ratio.min(PHONE_WIDTH_PX / PHONE_FLOOR_PX),
            FrameKind::ListingCard => 4.0 / 3.0,
            FrameKind::ListingCardNarrow => 3.0 / 4.0,
            FrameKind::ListingCardLead => 3.0 / 2.0,
            FrameKind::GridCell => 1.0,
        }
    }

    /// The custom property the stylesheet rule that draws this frame reads.
    pub fn property(self) -> &'static str {
        match self {
            FrameKind::HeroDesktop => "--moss-at-hero",
            FrameKind::HeroPhone => "--moss-at-hero-phone",
            FrameKind::ListingCard => "--moss-at-card",
            FrameKind::ListingCardNarrow => "--moss-at-card-narrow",
            FrameKind::ListingCardLead => "--moss-at-card-lead",
            FrameKind::GridCell => "--moss-at-cell",
        }
    }
}

/// Where each frame of `frame_ratios` shows `area` on a picture of `image_ratio`:
/// what an editor draws while the area is dragged, before it is written.
pub fn frame_area(area: Area, image_ratio: f64, frame_ratios: &[f64]) -> Vec<Framed> {
    frame_ratios.iter().map(|&ratio| area.for_frame(image_ratio, ratio)).collect()
}

/// One `property:position` declaration per frame, for an area on a picture of `image_ratio`.
/// A frame's shape is the stylesheet's own unless it carries one the build wrote.
pub fn declarations(frames: &[(FrameKind, Option<f64>)], area: Area, image_ratio: f64) -> Vec<String> {
    frames
        .iter()
        .map(|(kind, ratio)| {
            let at = area.for_frame(image_ratio, ratio.unwrap_or_else(|| kind.ratio(image_ratio)));
            format!("{}:{}", kind.property(), at.css())
        })
        .collect()
}

#[cfg(test)]
#[path = "frame_tests.rs"]
mod tests;
