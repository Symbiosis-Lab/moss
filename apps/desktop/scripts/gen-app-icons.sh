#!/bin/bash
# Regenerate the app-bundle rasters from ../../crates/moss-desktop/icons/icon-plate.svg, plus
# the menu-bar template image from crates/moss-build/icons/mark-small.svg.
#
# Requires: librsvg (rsvg-convert), ImageMagick 7 (magick), bc, macOS (iconutil,
#           osascript).
# Usage: scripts/gen-app-icons.sh <path-to-a-moss-checkout>   (run from the repo root)
#
# The menu bar takes the SMALL mark, not the detailed one. It renders at 16pt,
# where the mark's fine tips are well under a pixel and would only muddy the
# silhouette -- and a macOS template image is black-plus-alpha that the system
# recolours anyway, so the detailed mark's own dark-scheme rule buys nothing.
#
# Everything else here is the mark on an opaque PLATE, not the bare mark. A
# raster icon has one appearance and no say over what it is painted on: shipped
# on transparency, a pure black drop is a black splash on a dark Dock or a dark
# Windows taskbar, which is where the leaf it replaced was illegible too. The
# plate is moss's paper, so the icon carries its own light background wherever
# it lands, and the ink stays pure black.
#
# The plate's SHAPE is dumped from the live system rather than redrawn. macOS
# gives every app icon the same 824-of-1024 rounded square, but its corner is a
# continuous curve, not a circular arc -- an ImageMagick roundrectangle sits
# visibly inside it. Finder's silhouette and Preview's are pixel-identical
# (verified: 0 differing pixels), so any system app supplies the same shape.
# That makes the output a function of the HOST's macOS version: regenerate on
# the OS you want to match.
#
# NOT regenerated here: ../../crates/moss-desktop/icons/Assets.car, the COMPILED catalog of the
# moss.icon/ Icon Composer bundle. That needs `actool`, which ships with the
# full Xcode rather than the Command Line Tools. This script does refresh the
# bundle's source layer, so only the compiled catalog lags -- and nothing ships
# it today: a built moss.app carries icon.icns and no Assets.car.
set -euo pipefail
export LC_ALL=C

for tool in rsvg-convert magick iconutil osascript bc; do
  command -v "$tool" >/dev/null || { echo "gen-app-icons: missing '$tool'" >&2; exit 1; }
done

cd "$(dirname "$0")/.."
ICONS=../../crates/moss-desktop/icons
# The two marks the site builder compiles in live with it, in
# crates/moss-build/icons/ of a moss checkout, so this needs that checkout's
# path (see ../../crates/moss-desktop/icons/README.md).
MOSS_CHECKOUT=${1:?"usage: $0 <path-to-a-moss-checkout>"}
MARKS=$MOSS_CHECKOUT/crates/moss-build/icons
# icon-plate.svg, not icon.svg. Same trace, cut looser: on a 1024px tile the
# drops that make the mark read as a splash have room to resolve, and the app
# icon is never asked to survive at favicon size. icon.svg keeps the tight crop
# precisely because it IS the favicon, where those drops are one grey pixel.
SRC=$ICONS/icon-plate.svg
SMALL=$MARKS/mark-small.svg
[ -f "$SRC" ] && [ -f "$SMALL" ] || { echo "gen-app-icons: run me from the repo root" >&2; exit 1; }

PLATE_BG=${PLATE_BG:-#FAF8F5}    # moss's paper, the same value site.css uses
# The mark's span, on its longer axis, as a % of the plate it sits on -- one
# target for both masters (see resolve_frac below). Not a fraction of the
# SVG canvas: a canvas fraction is only ever right for the art it was tuned
# against, and drifts silently the moment the art changes underneath it --
# exactly how this script shipped a 31%x37% mark after a mark swap left a
# fraction tuned for the old art in place. Measuring the achieved span and
# solving for the fraction that hits TARGET_SPAN is self-correcting instead.
TARGET_SPAN=${TARGET_SPAN:-70}
SPAN_TOL=${SPAN_TOL:-10}         # tolerance the smallest frame's pixel rounding can meet

render() {  # render <svg> <px> <out>
  rsvg-convert -w "$2" -h "$2" -b none "$1" -o "$3"
}

_ink_bbox() {  # _ink_bbox <png> -- prints "W H X Y" of the mark's bounding
  # box against the same PLATE_BG it sits on (threshold a diff mask, read its
  # bounding box) rather than a per-pixel ink count. Flatten first: a
  # fully-transparent corner has no meaningful stored RGB and would otherwise
  # be misread as ink that differs from the plate.
  local bbox rest xy
  bbox=$(magick "$1" -background "$PLATE_BG" -alpha remove -alpha off \
                \( -size "$(magick identify -format '%wx%h' "$1")" xc:"$PLATE_BG" \) \
                -compose difference -composite \
                -colorspace Gray -threshold 3% -format '%@' info:)
  rest=${bbox#*x}; xy=${rest#*+}
  printf '%s %s %s %s\n' "${bbox%%x*}" "${rest%%+*}" "${xy%%+*}" "${xy#*+}"
}

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

# --- the 1024 master: mark on its plate -------------------------------------
mkdir -p "$WORK/shape"
osascript -l JavaScript "$(dirname "$0")/lib/dump-icon-reps.js" \
  "$WORK/shape" /System/Library/CoreServices/Finder.app >/dev/null
[ -f "$WORK/shape/1024.png" ] || { echo "gen-app-icons: no 1024px app-icon rep" >&2; exit 1; }

# -level crushes the icon's soft drop shadow (12% of the canvas) to zero while
# keeping the body opaque and leaving a narrow antialiased edge, so the plate
# ends exactly at the silhouette. A plain threshold would ship a jagged corner.
magick "$WORK/shape/1024.png" -alpha extract -level 55%,75% -strip "$WORK/plate-mask.png"
PLATE_BBOX=$(magick "$WORK/plate-mask.png" -threshold 50% -format '%@' info:)
# Fatal, not a warning: a dumped rep with no usable alpha makes the mask uniform,
# which downstream looks like a plain square plate.
[ "$PLATE_BBOX" = "824x824+100+100" ] || {
  echo "gen-app-icons: app-icon plate measured $PLATE_BBOX, expected 824x824+100+100." >&2
  echo "  A uniform mask means the dumped system icon had no shape in it; re-run." >&2
  echo "  A different rectangle means macOS changed the icon grid; re-derive it." >&2
  exit 1
}
magick -size 1024x1024 "xc:$PLATE_BG" "$WORK/plate-mask.png" \
       -alpha off -compose CopyOpacity -composite "$WORK/plate.png"
# Derived from the just-verified PLATE_BBOX rather than a second literal, so
# the plate geometry has one source. Valid at every downstream frame size,
# large or small: appicon() always downscales this same 1024 canvas uniformly.
PLATE_PX=${PLATE_BBOX%%x*}                # 824
_plate_rest=${PLATE_BBOX#*+}; PLATE_MARGIN=${_plate_rest%%+*}  # 100
CANVAS_PX=$((PLATE_PX + 2 * PLATE_MARGIN))                     # 1024

span_pct() {  # span_pct <png> -- prints "W% H%", the mark's bounding box as
  # a percentage of the PLATE (not the frame) it sits on, at whatever size
  # <png> was rendered or downscaled to. PLATE_PX/CANVAS_PX hold at every
  # size because appicon() always downscales the 1024 master uniformly.
  local sz w h bw bh plate_w plate_h
  sz=$(magick identify -format '%wx%h' "$1")
  w=${sz%x*}; h=${sz#*x}
  read -r bw bh _ _ < <(_ink_bbox "$1")
  plate_w=$(echo "scale=6; $w * $PLATE_PX / $CANVAS_PX" | bc -l)
  plate_h=$(echo "scale=6; $h * $PLATE_PX / $CANVAS_PX" | bc -l)
  printf '%.1f %.1f\n' "$(echo "$bw / $plate_w * 100" | bc -l)" \
                        "$(echo "$bh / $plate_h * 100" | bc -l)"
}

assert_span_and_edge() {  # assert_span_and_edge <png> <label> -- fatal,
  # same style as PLATE_BBOX above: every frame appicon() writes must land
  # within SPAN_TOL of TARGET_SPAN on its longer axis (the tolerance pixel
  # rounding at 16px, the smallest frame, can meet) and must not touch the
  # plate's edge -- a bolder target overshot at 16px crowds the rounded
  # corner the same way an undersized one leaves the mark adrift, just at
  # the other end. Two independent checks: the span band catches under- and
  # over-fill from a wrong fraction; the edge check catches a mark whose
  # bounding box reaches the plate boundary even if its longer-axis average
  # still reads inside the band.
  local png=$1 label=$2 sz w h bw bh bx by w_pct h_pct achieved lo hi margin_px ok
  sz=$(magick identify -format '%wx%h' "$png")
  w=${sz%x*}; h=${sz#*x}
  read -r bw bh bx by < <(_ink_bbox "$png")
  read -r w_pct h_pct < <(span_pct "$png")
  achieved=$(echo "if ($w_pct > $h_pct) $w_pct else $h_pct" | bc -l)
  lo=$(echo "$TARGET_SPAN - $SPAN_TOL" | bc -l)
  hi=$(echo "$TARGET_SPAN + $SPAN_TOL" | bc -l)
  ok=$(echo "$achieved >= $lo" | bc -l)
  [ "$ok" = 1 ] || {
    echo "gen-app-icons: $label span ${achieved}% is under the ${lo}% floor (target ${TARGET_SPAN}% +/- ${SPAN_TOL})." >&2
    exit 1
  }
  ok=$(echo "$achieved <= $hi" | bc -l)
  [ "$ok" = 1 ] || {
    echo "gen-app-icons: $label span ${achieved}% is over the ${hi}% ceiling (target ${TARGET_SPAN}% +/- ${SPAN_TOL})." >&2
    exit 1
  }
  margin_px=$(echo "scale=6; $w * $PLATE_MARGIN / $CANVAS_PX" | bc -l)
  ok=$(echo "$bx > $margin_px && $by > $margin_px && ($bx + $bw) < ($w - $margin_px) && ($by + $bh) < ($h - $margin_px)" | bc -l)
  [ "$ok" = 1 ] || {
    echo "gen-app-icons: $label's mark (bbox ${bw}x${bh}+${bx}+${by} on a ${w}x${h} frame) touches the plate edge." >&2
    exit 1
  }
}

resolve_frac() {  # resolve_frac <svg> <label> -- render <svg> once at a
  # trial fraction, composite it onto the plate, measure the achieved span
  # with span_pct, and print the fraction that would have landed it on
  # TARGET_SPAN. rsvg-convert scales its whole viewBox uniformly and
  # appicon()'s Box downscale preserves that ratio, so the right fraction is
  # a straight-line solve from one reference render rather than a search --
  # shared by both masters so this render/measure/scale sequence exists once.
  # trial=1.0 (the full 1024 canvas): the relationship stays linear well past
  # this, since neither mark reaches the canvas edge until roughly frac=2.
  local svg=$1 label=$2 trial=1.0 trial_px w_pct h_pct achieved
  trial_px=$(printf '%.0f' "$(echo "$trial * 1024" | bc -l)")
  render "$svg" "$trial_px" "$WORK/trial-$label.png"
  magick "$WORK/plate.png" "$WORK/trial-$label.png" -gravity center -compose over -composite \
         "$WORK/trial-master-$label.png"
  read -r w_pct h_pct < <(span_pct "$WORK/trial-master-$label.png")
  achieved=$(echo "if ($w_pct > $h_pct) $w_pct else $h_pct" | bc -l)
  echo "scale=6; $trial * ($TARGET_SPAN / $achieved)" | bc -l
}

LARGE_FRAC=$(resolve_frac "$SRC" large)
ART=$(printf '%.0f' "$(echo "$LARGE_FRAC * 1024" | bc -l)")
render "$SRC" "$ART" "$WORK/art.png"
magick "$WORK/plate.png" "$WORK/art.png" -gravity center -compose over -composite \
       -strip -define png:exclude-chunk=time,date "$WORK/master.png"

# --- the small-size master: mark-small.svg on the same plate ----------------
# For icon.ico's 16/32/48px frames, Windows' own title-bar and taskbar sizes
# (Microsoft's small-icon guidance wants a simplified silhouette
# at this tier, not the detailed one). mark-small.svg is already the
# simplified trace built for exactly these sizes ("sizes where the spray does
# not resolve", icons/README.md) -- a downscale of the detailed master above
# loses too much fine-ray detail by 16px to read as anything but noise. Same
# TARGET_SPAN as the large master, not a second constant: resolve_frac
# measures each SVG's own geometry, so one target lands each mark's own
# fraction correctly without a separate knob to keep in sync.
SMALL_FRAC=$(resolve_frac "$SMALL" small)
ART_SMALL=$(printf '%.0f' "$(echo "$SMALL_FRAC * 1024" | bc -l)")
render "$SMALL" "$ART_SMALL" "$WORK/art-small.png"
magick "$WORK/plate.png" "$WORK/art-small.png" -gravity center -compose over -composite \
       -strip -define png:exclude-chunk=time,date "$WORK/master-small.png"

appicon() {  # appicon <px> <out> [master] -- downscale a master rather than
  # re-render. <master> defaults to the detailed master built above; the
  # small-size master below is passed explicitly, only for the ICO sizes that
  # need it.
  # PNG32: forces true 8-bit RGBA. Left to itself ImageMagick palettes the small
  # sizes, and tauri's generate_context! rejects a non-RGBA bundle icon at COMPILE
  # time with "32x32.png is not RGBA" -- a build break, not a rendering one.
  # -filter Box, not ImageMagick's default Lanczos. A box average over a
  # supersample IS exact area coverage, which is what the vector renderer
  # computes analytically, so the downscale lands on the same pixels a native
  # render would. Measured against rsvg-convert at 16/32/48 px: RMSE 0.003-0.005
  # with Box against 0.020-0.023 with Lanczos, whose ringing costs up to 34/255
  # on a single pixel. Never add -colorspace RGB here: averaging in linear light
  # is right for photographs and wrong for dark-on-light art -- sRGB encoding is
  # concave, so it pushes mid-coverage pixels bright and THINS the mark (RMSE
  # 0.06-0.08, mean +0.02 to +0.04).
  magick "${3:-$WORK/master.png}" -filter Box -resize "$1x$1" \
         -strip -define png:exclude-chunk=time,date "PNG32:$2"
  assert_span_and_edge "$2" "$2 (${1}px)"
}

# --- the Icon Composer bundle's source layer --------------------------------
# A byte copy of the same art the rasters above are cut from. Hand-keeping it
# is a drift hazard for no gain: the layer is an app
# icon like every other output here, so it takes the app icon's crop.
cp "$SRC" "$ICONS/moss.icon/Assets/icon.svg"

# --- the three loose PNGs tauri.conf.json's bundle.icon names ---------------
appicon 32  "$ICONS/32x32.png"
appicon 128 "$ICONS/128x128.png"
appicon 256 "$ICONS/128x128@2x.png"

# --- icon.icns --------------------------------------------------------------
SET=$WORK/moss.iconset; mkdir -p "$SET"
for spec in 16:16x16 32:16x16@2x 32:32x32 64:32x32@2x 128:128x128 256:128x128@2x \
            256:256x256 512:256x256@2x 512:512x512 1024:512x512@2x; do
  appicon "${spec%%:*}" "$SET/icon_${spec##*:}.png"
done
iconutil -c icns "$SET" -o "$ICONS/icon.icns"

# --- icon.ico (Windows; multi-resolution) -----------------------------------
mkdir -p "$WORK/ico"
# 16/32/48 are Windows' own title-bar/taskbar sizes -- render them from the
# small-size master above. 64/128/256 keep the detailed master, same as
# icon.icns and the loose PNG set: no evidence of a problem there, and macOS
# never shows this file at all (own-titlebar means no OS-drawn caption icon).
for px in 16 32 48; do appicon "$px" "$WORK/ico/$px.png" "$WORK/master-small.png"; done
for px in 64 128 256; do appicon "$px" "$WORK/ico/$px.png"; done

# No separate ink-floor check here: assert_span_and_edge inside appicon()
# already ran fatally on every one of these frames, including 16x16 --
# Windows' own title-bar/taskbar size, the one every other size tier is free
# to ignore, and the frame that showed the quantization overshoot in testing.

magick "$WORK/ico"/16.png "$WORK/ico"/32.png "$WORK/ico"/48.png "$WORK/ico"/64.png \
       "$WORK/ico"/128.png "$WORK/ico"/256.png "$ICONS/icon.ico"

# --- menu-bar template (16pt @2x), forced to black + alpha ------------------
render "$SMALL" 32 "$ICONS/menu-bar/MenuBarIconTemplate@2x.png"
# -strip and the excluded chunks keep this reproducible: ImageMagick otherwise
# stamps tIME/date into the PNG, so a no-op re-run showed up as a diff.
magick "$ICONS/menu-bar/MenuBarIconTemplate@2x.png" \
       -colorspace sRGB -fill black -colorize 100 \
       -strip -define png:exclude-chunk=time,date \
       "$ICONS/menu-bar/MenuBarIconTemplate@2x.png"

printf '%-38s %s\n' "$ICONS/32x32.png"        "$(magick identify -format '%wx%h %b' "$ICONS/32x32.png")"
printf '%-38s %s\n' "$ICONS/128x128.png"      "$(magick identify -format '%wx%h %b' "$ICONS/128x128.png")"
printf '%-38s %s\n' "$ICONS/128x128@2x.png"   "$(magick identify -format '%wx%h %b' "$ICONS/128x128@2x.png")"
printf '%-38s %s\n' "$ICONS/icon.icns"        "$(wc -c < "$ICONS/icon.icns" | tr -d ' ') bytes"
printf '%-38s %s\n' "$ICONS/icon.ico"         "$(wc -c < "$ICONS/icon.ico" | tr -d ' ') bytes"
printf '%-38s %s\n' "$ICONS/menu-bar/MenuBarIconTemplate@2x.png" \
       "$(magick identify -format '%wx%h %b' "$ICONS/menu-bar/MenuBarIconTemplate@2x.png")"
