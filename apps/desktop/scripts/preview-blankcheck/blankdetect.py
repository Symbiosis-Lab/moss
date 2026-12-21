#!/usr/bin/env python3
"""Classify a captured window PNG as BLANK vs CONTENT.
Usage: blankdetect.py <png> [chrome_top_frac]
chrome_top_frac: fraction of height to crop off the top (window title bar). default 0.06
"""
import sys
from PIL import Image, ImageStat

path = sys.argv[1]
chrome = float(sys.argv[2]) if len(sys.argv) > 2 else 0.06

im = Image.open(path).convert("RGB")
W, H = im.size
# crop off the window chrome (traffic lights / title bar) at top, plus a thin border all around
top = int(H * chrome)
border = max(2, int(min(W, H) * 0.01))
content = im.crop((border, top + border, W - border, H - border))

stat = ImageStat.Stat(content)
mean = stat.mean                       # per-channel mean
stddev = stat.stddev                   # per-channel stddev
# downsample for a fast unique-color estimate
small = content.resize((160, 100))
colors = small.getcolors(160 * 100)    # list of (count, color) or None if too many
n_unique = len(colors) if colors is not None else 99999
max_stddev = max(stddev)
overall_mean = sum(mean) / 3.0

# BLANK heuristic: very low variation AND near-white (or near-uniform)
is_blank = (max_stddev < 4.0) and (n_unique < 12)

verdict = "BLANK" if is_blank else "CONTENT"
print(f"{verdict}  size={W}x{H}  mean={overall_mean:.1f}  max_stddev={max_stddev:.2f}  unique_colors~={n_unique}")
sys.exit(0 if not is_blank else 2)   # exit 2 => blank (so callers can `if ! cmd` style branch)
