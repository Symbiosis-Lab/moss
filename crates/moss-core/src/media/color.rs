//! A readable text colour for a section's accent.
//!
//! A folder's `color:` is an accent, and an accent is often a poor text
//! colour: a pale yellow vanishes on a white page and a mid blue sinks into a
//! dark one. For each theme this derives a colour of the same hue that reaches
//! WCAG 2 contrast 4.5:1 against moss's default page background. CSS
//! `color-mix` cannot promise a ratio, so the search runs here.
//!
//! The backgrounds are the ones the default stylesheet is generated from
//! (`--moss-color-bg`). A theme that repaints the page background must check
//! its own contrast.

pub mod oklab;
pub mod wcag;

use crate::page::card::SectionAccent;
use oklab::{oklch_from_srgb, srgb_from_oklch};
use wcag::{contrast_ratio, relative_luminance};

/// Minimum WCAG 2 contrast for body-size text.
const MIN_CONTRAST: f32 = 4.5;
/// Lightness step of the search, in OKLCH lightness (0..1).
const STEP: f32 = 0.005;

pub type Rgb = (u8, u8, u8);

/// moss's default page background, `(light, dark)`: `--moss-color-bg` in
/// tokens.json, held equal by a test rather than parsed here, which would
/// carry the whole token file into every WebAssembly host.
pub const BACKGROUNDS: (Rgb, Rgb) = ((0xfa, 0xf8, 0xf5), (0x1c, 0x19, 0x14));

/// `#rgb` or `#rrggbb`.
fn parse_hex(hex: &str) -> Option<Rgb> {
    let digits: Vec<u8> = hex.trim().strip_prefix('#')?.chars().map(|c| c.to_digit(16).map(|d| d as u8)).collect::<Option<_>>()?;
    match digits[..] {
        [r, g, b] => Some((r * 17, g * 17, b * 17)),
        [r1, r2, g1, g2, b1, b2] => Some((r1 * 16 + r2, g1 * 16 + g2, b1 * 16 + b2)),
        _ => None,
    }
}

pub fn to_hex((r, g, b): Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

pub fn luminance((r, g, b): Rgb) -> f32 {
    relative_luminance(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

fn contrast(a: Rgb, b: Rgb) -> f32 {
    contrast_ratio(luminance(a), luminance(b))
}

/// sRGB bytes to OKLCH `(lightness, chroma, hue in radians)`.
fn to_oklch((r, g, b): Rgb) -> (f32, f32, f32) {
    oklch_from_srgb([r, g, b].map(|c| c as f32 / 255.0))
}

/// The OKLCH colour as sRGB bytes, brought into sRGB as CSS maps it.
fn in_gamut(lightness: f32, chroma: f32, hue: f32) -> Rgb {
    let [r, g, b] = srgb_from_oklch(lightness, chroma, hue).map(|c| (c * 255.0).round() as u8);
    (r, g, b)
}

/// `base` unchanged when it reaches 4.5:1 on `background`; otherwise the
/// nearest colour of the same hue that does, found by stepping lightness away
/// from the background (darker on a light page, lighter on a dark one).
fn readable_on(base: Rgb, background: Rgb) -> Rgb {
    if contrast(base, background) >= MIN_CONTRAST {
        return base;
    }
    let (lightness, chroma, hue) = to_oklch(base);
    let direction = if luminance(background) > 0.5 { -1.0 } else { 1.0 };
    let mut l = lightness;
    loop {
        l = (l + direction * STEP).clamp(0.0, 1.0);
        let candidate = in_gamut(l, chroma, hue);
        if contrast(candidate, background) >= MIN_CONTRAST || l <= 0.0 || l >= 1.0 {
            return candidate;
        }
    }
}

/// The accent for `color` (`#rgb` or `#rrggbb`) with its readable text colour
/// in each theme, derived once where the section is resolved. `None` for a
/// value that is not a hex colour, which is how a bad `color:` is rejected.
pub fn accent(color: &str, segment: String) -> Option<SectionAccent> {
    let base = parse_hex(color)?;
    let (light_bg, dark_bg) = BACKGROUNDS;
    Some(SectionAccent {
        color: color.to_string(),
        text_light: to_hex(readable_on(base, light_bg)),
        text_dark: to_hex(readable_on(base, dark_bg)),
        segment,
    })
}

#[cfg(test)]
#[path = "color_tests.rs"]
mod tests;
