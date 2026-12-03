# preview-blankcheck — WKWebView blank detection harness

Detects the "blank-until-scroll" WKWebView compositing failure that the DOM
cannot reveal (the DOM is present; only the compositor failed to paint). Used to
verify the in-place-morph fix (no blank) on-device.

Usage:
    scripts/preview-blankcheck/moss_blankcheck.sh <moss-PID> /tmp/out.png
    # exit 2 = BLANK (content region near-uniform), 0 = CONTENT

How it works (no Accessibility/Automation permission, no focus steal):
  listwins.swift <pid>  -> CGWindowListCopyWindowInfo -> largest layer-0 window id
  screencapture -x -o -l <id>  -> captures that window even when OCCLUDED
  blankdetect.py <png>  -> crops chrome, mean/stddev/unique-colors classifier

CGWindowID is per-run; always re-derive by PID (the .sh does).
