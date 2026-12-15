#!/usr/bin/env bash
# Run the CSS cascade / theme render gates.
#
# These are the app/editor-chrome gates plus carrier-falsifier, the desktop
# app's HTTP-carrier proof; the site/cascade gates live with the engine's own
# tests. GATES_BUILD
# and GATES_NOBUILD below are split by evidence (reads MOSS_BIN) rather than
# by name, so a gate wrongly filed in GATES_NOBUILD fails loudly there instead
# of passing having never opened the binary it needed. Counts are deliberately
# not quoted here, because they went stale twice.
#
# `moss build` opens a Tauri window, so a display is required; on a headless
# Linux box that means xvfb. Builds are content-stamped, so a re-run with
# unchanged fixtures and an unchanged binary skips straight to the assertions
# (~35s warm for the site-building ones, against ~5min cold). The no-site gates
# cost seconds either way — about two minutes for all of them.
#
# Usage:
#   pnpm run test:render-gates                        # everything (build + nobuild)
#   bash scripts/render-gates.sh --group nobuild       # only the gates that open no binary — no MOSS_BIN needed
#   bash scripts/render-gates.sh --group build         # only the gates that need MOSS_BIN
#   bash scripts/render-gates.sh --list                # print the selected gate names, one per line, and exit
#   bash scripts/render-gates.sh --group nobuild --list  # same, scoped to one group
#   bash scripts/render-gates.sh --check               # every playwright/*.config.ts is classified exactly once; exit 1 and name it otherwise
#   bash scripts/render-gates.sh busy-affordance       # one, by config name (positional args override the group)
#   MOSS_BIN=../../target/release/moss pnpm run test:render-gates   # CI: reuse the artifact
#   RENDER_GATES_APP_UI_PROJECT=chromium pnpm run test:render-gates   # CI: see below
set -euo pipefail
cd "$(dirname "$0")/.."

# The gate that builds something: the HTTP command carrier itself. The site and
# cascade gates are the repo root's scripts/render-gates.sh.
#
# carrier-falsifier is the stated acceptance criterion for the HTTP carrier
# programme. It boots the SHIPPING editor bundle in a plain browser against a
# real `moss build --serve`, and it does so twice — once per binary. Both legs
# run because the fork between them is the thing it exists to catch: the
# falsifier failing on the moss-cli leg while passing on the desktop leg. It needs both MOSS_BIN and MOSS_CLI_BIN;
# see the check below.
GATES_BUILD=(
  carrier-falsifier
)

# The rest: no config, spec, or harness in this gate's chain ever reads
# MOSS_BIN or calls buildScratchSite. These can start before build-app
# finishes — that is the whole point of splitting this array.
GATES_NOBUILD=(
  # waiting-screen: the full-window screen's meter sits on a drawn grid line, and the screen
  # names the folder it opens, in Chromium and WebKit, through the real FullWindowScreen.
  waiting-screen
  # publish-to-channels: one post published to the site, the newsletter and each network, through
  # the shipped receipt, run sheet and ring in the real shell; scenes needing a served site skip.
  publish-to-channels
  # wash-poster-taint: the starter wash's texImage2D threw a SecurityError in the
  # installed app's WKWebView because the poster <img> came from another origin without
  # `crossorigin`, tainting the print canvas it was drawn into. Pure engine behaviour, so the gate
  # serves two throwaway localhost servers and asks WebKit and Chromium directly.
  wash-poster-taint
  # editor: the editor harness's own specs (chips, dark mode, layout, nav, smoke, toolbar,
  # tree-to-editor drop) against mock bindings; every other editor spec has a config of its own.
  editor
  # starter-wash-pigment: every leg logged "full wash" and the person saw none. Between real
  # starters (pages that are mostly paper) the canvas was all but clear from p = 0.15 to 0.85, so a leg read as
  # a fade. Runs the shipped frame, driver and engine on two real posters, one leg on a fake clock, and reads
  # the canvas back: only an engine can say what the wash draws.
  starter-wash-pigment
  # button-shape (every button is a capsule): opens
  # the design-system showcase directly off disk (file://, no server, no
  # binary) and asserts every button/[role=button]/.moss-btn inside the APP
  # tab has a computed corner radius of at least half its own smaller
  # dimension — the geometric definition of a capsule, which jsdom cannot
  # compute because it has no layout engine at all. `.moss-surface-handle` is
  # the one named exemption (asymmetric by design).
  button-shape
  # composer-exclusion drives the real composer in its harness page through the TO menu's
  # checklist level and the confirm step: filter flush under the back row, counts, left-out list.
  composer-exclusion
  # busy-affordance builds no site and opens no binary: it asserts on the
  # APP's cascade — the shared busy affordance — and serves the onboarding
  # harness.
  busy-affordance
  # domain-row serves nothing at all: it bundles the shipped Domain-row
  # renderers with esbuild and inlines the app stylesheets, and it asks four
  # questions with no answer outside an engine — where a baseline lands,
  # whether a `::before` rail is continuous under a tall step, and whether a
  # chip's resting background differs from bare text's. channel-lamp is
  # served the same way: the publish rail's marks are one SVG posed by CSS, so
  # which part shows and in what colour has no answer outside an engine.
  domain-row
  # menu-surface: each of the six kinds of menu opened by the code that ships it; the computed
  # corner, inset and row radius are the --moss-menu-* tokens in both engines and both themes.
  menu-surface
  channel-lamp
  # channel-chip-reason: the shipped PublicationManager on a hidden post; the chip that cannot take it is dimmed and its tooltip says the engine's reason.
  channel-chip-reason
  # overlay-edge: the shipped rail and tooltip layer at the window's edge, at 1280 and 390; a floating box that grows
  # after it opens stays inside the window.
  overlay-edge
  # fill-editor: the script moss runs in a network's editor, over a plain contenteditable in both
  # engines: each reshaping, CJK and RTL, pictures over their marks, and no mark left after a failure.
  fill-editor
  # publish-watch: the scripts that watch a filled draft's page, over a stand-in publish
  publish-watch
  # email-arming: the shipped publish handler over a stubbed Tauri bridge, in both engines. A
  # publish with the newsletter on opens the composer for a page the site shows and leaves it
  # shut for one whose file says `draft: true`.
  email-arming
  # hairline-hover: whenever the nav-pill
  # hairline's fill is visible, `.moss-seam-hit` must be visible and
  # hover/focus must reveal non-empty text. `.moss-seam-hit.is-hidden` is a
  # `display:none` rule jsdom cannot see the effect of, and the bug this pins
  # (a video queue's fill running with nothing to hover) was exactly a
  # "class toggled right, box never reachable" miss. Same no-server IIFE
  # approach as channel-lamp, wiring the SHIPPED ProgressPanel/PreviewHairline/
  # ProgressSeam classes rather than restating their markup.
  hairline-hover
  # import-progress: an import's row in the shipped progress panel over its
  # life (running with its page count, a 20 s quiet page, success, failure,
  # minimised), in both engines. Same no-server IIFE approach as hairline-hover.
  import-progress
  # The publish receipt's Live row mark (publish-receipt.ts): the
  # three attention-grouped live values paint the same bar, the pending ring
  # spins only outside reduced motion, and the checking→live morph is sampled
  # mid-transition, not only at its endpoints. Same no-server IIFE approach as
  # channel-lamp/domain-row; unlike them it does NOT force reducedMotion —
  # the gate's whole subject is the motion those two forced off.
  publish-receipt-live
  # The missing-reference report is a bounded modal: long localized paths at
  # a short desktop height must leave Close visible and make only its rows
  # scroll. Real Chromium/WebKit layout is the only layer that can see this.
  publish-preflight-modal
  # folder-trust: the question asked when a folder with plugins first opens,
  # the "Plugins off" chip and the Settings row. Whether the buttons stay on
  # screen in a short window and the chip's pill height are layout questions.
  folder-trust
  # special-file-modal: the confirm dialog before a footer, welcome email, 404 page, agent
  # instructions or page-settings file opens. Checkbox alignment against a wrapping label and
  # the buttons staying on screen in four languages are layout questions.
  special-file-modal
  # advisory-text-fit serves nothing either: it composes the real advisory
  # strings (i18n table + wording module + the groupNotices splitter) in all
  # three locales and asks whether each fits the fixed-width notices rail —
  # a text-metrics question with per-engine, per-locale answers that only an
  # engine can give. Registered in the same commit that fixed the truncated
  # publish-verify escalation sentence it now pins.
  advisory-text-fit
  # install-ring is the same family as busy-affordance/domain-row/
  # channel-lamp above — no site, no binary — for the plugin tile's install
  # affordance, and goes one step further: it measures the FRAMES BETWEEN two
  # states — the morph's whole correctness is where the ink goes on each one,
  # and `getBBox`/`getTotalLength` are the only instruments that answer it.
  install-ring
  # signin-countdown is the same family: the breathing drop in real time, on the
  # sign-in countdown's cover (paint, the close at 3 s) and on the editor while it closes.
  signin-countdown
  # layout-stability proves the watch every surface's stability check uses, on lists built to break it.
  layout-stability
  # threshold-screen serves a vite harness mounting the real
  # ThresholdScreenSurface over the real app stylesheet. Its two claims need
  # an engine: the nested-site threshold fits a 520px window in all three
  # locales (text metrics, per-engine and per-locale), and the primary
  # element actually HOLDS focus so Return commits the fast lane. No binary,
  # no site.
  threshold-screen

  # ── The app/editor cascade gates ────────────────────────────────────────
  # None of these need MOSS_BIN or xvfb up front: each either injects the branch's real
  # stylesheets into `page.setContent`, or serves a vite harness. They cost about two
  # minutes for all twenty — no `moss build`, no site.
  # The "Store dropped images" row, registered with the redesign that made it hold
  # still. Its claim — choosing a placement moves nothing — is pixels. Mounts the
  # shipped ServicesSection over one stubbed backend; verified to go red when the field
  # is hidden instead of disabled.
  attachment-row
  chip-bar
  chrome-backdrop
  # Two TEST-side requirements: it injects editor-tokens.css (without it the inset is
  # invalid and every measurement reads 0), and it must not assert the flat-16px spine at
  # a pane wider than the reading measure, where the cap correctly centres the
  # column instead. An unrun gate is how a shrink-wrapped `.cm-content` bug
  # reaches a user.
  content-alignment
  # The editor's two rows that host something besides themselves.
  # Each is an overlap question about
  # boxes that never share a parent's flow: the insert bar is absolutely
  # positioned inside a pane carrying `overflow-y: auto` (pinning holds only
  # because that box never overflows — asserted against 400 lines, not trusted),
  # and `.nav-right` floats over the breadcrumb row, so the spine allocator must
  # reserve a width that is glyph metrics and differs per engine. It runs the
  # SHIPPED code both times: a real EditorView with the real insertBarExtension,
  # and the real navReserve/allocateSpine. Its clearance test carries its own
  # mutation — it also runs the flat gutter it replaced and requires that one to
  # overlap, so the gate cannot pass for the wrong reason on a roomy panel.
  editor-chrome-geometry
  # Quiet chrome:
  # typing fades the editor band, path bar and file tree to opacity 0 (no rect
  # moves), pointer movement restores them, reduced motion is instant. A real
  # EditorView with the shipped insertBarExtension and quietChromeExtension,
  # mounted off disk — no binary.
  quiet-chrome
  # Stand-ins:
  # caret-invariant-layout asserts moving the caret changes no rect at all;
  # hung-markers asserts the hung-prefix gutter renders in CJK text and
  # narrow panes; distinct-caret-positions asserts the two positions either
  # side of a stand-in render at different coordinates. All three mount a
  # real EditorView off disk — no binary.
  caret-invariant-layout
  hung-markers
  distinct-caret-positions
  # caret-motion mounts the REAL CmEditor with editor.css's whole @import tree
  # and presses real arrow keys through every line of the author's test
  # document: → then ← must retrace the same offsets AND the same drawn caret,
  # every step must move the caret, Down/Up must reach every line. The three
  # gates above hand-author DOM, so none of them can see atomic ranges, replace
  # widgets and the hung CSS interacting. Registered failing, as
  # the audit of the hung-marker caret bugs.
  caret-motion
  # Not one of the sixteen — added with the collapsed-pane edge affordance. The edge
  # paints NOTHING at rest, so its entire contract is computed style: opacity 0
  # resting / 1 after hover plus the 150ms dwell, the muted fill that has to
  # clear 3:1 over the user's own site, and a reduced-motion block that drops
  # the fade while keeping the dwell. Both engines, both themes, no binary.
  edge-restore
  editor-measure
  # A file's room below its last line exists only while it overflows: a note
  # that fits must not scroll (WebKit's scrollbar narrows the measure).
  editor-room
  editor-visual
  file-tree
  # The file tree's gesture model. Rows now carry no listeners of their own — every
  # gesture is resolved from the event's row on the container — so whether an
  # engine's own click pairing still reaches the rename is a question jsdom
  # cannot answer: it only ever sees the events a test synthesises. The second
  # test is the reason the 250ms single-click defer could go: the row survives
  # the render its own click triggers, asserted against real CSS hit boxes and
  # a real pointer. Both engines; mounts the shipped FileTree over a stubbed
  # listTree, no dev server and no binary.
  file-tree-gestures
  # The titlebar's ＋▾ create menu. Its contract is placement —
  # under the caret, right edge on the caret's, inside the panel from 240px to
  # 520px — which the shared ctx-menu primitive computes from real rects that
  # jsdom reports as 0, plus the dismissal paths (Escape, outside press, the
  # caret's own toggle without a close-then-reopen), which depend on the real
  # order a press reaches the toggle and the document-level dismisser. Mounts
  # the shipped FileTree + CreateFlow in the real `.nav-right` over the tree
  # gate's stubs; both engines, no dev server, no binary.
  create-menu
  first-publish-visual
  fullscreen-inset
  # The launcher's App Settings form. Two numbers only a layout
  # engine has: the height the form MEASURES for its own window — which is the
  # window, so a measurement under the recents height makes it flinch smaller
  # on open — and where the "Aa" preview's ink sits against the slider track it
  # labels. Both are font-metric-dependent, hence both engines, and both are
  # zero to jsdom. All three languages: the height follows the copy.
  launcher-settings-geometry
  # The main shell's own Windows caption: layout flush at
  # the window's top-right corner matching platform::sync_overlay's geometry,
  # minimize/close's real :hover vs. maximize's synthetic SnapOverlayHover
  # mirror (no engine can simulate the real Snap Layouts overlay HWND
  # stealing the pointer — that half is VM-only), and every button's
  # click reaching the window-control seam. Mounts the shipped
  # the caption wiring in utils/fullscreen-class.ts over the real index.html titlebar markup; no server,
  # no binary.
  main-shell-caption
  # The browser panel's toolbar: a long address keeps its registrable end, and
  # the identity stays centred and clear of the traffic lights and buttons.
  # Mounts the shipped toolbar module; no server, no binary.
  panel-chrome
  # The whole shell, booted from the shipped main.ts and index.html with only
  # the Tauri IPC replaced: the pencil is not drawn beside the open editor,
  # and under a waiting screen a background toast waits while the answer to the
  # person's own action (Send Logs) is drawn on top. No server, no binary.
  shell-boot
  # The editor webview's OWN Windows caption: full-width and
  # document mode have no preview webview to draw one, so this webview draws
  # the same three buttons itself, gated on owns-caption over the platform
  # predicate main-shell-caption above already checks. Layout flush at the
  # window top-right and no intersection with .nav-right — both cascade-blind
  # to jsdom. Mounts the shipped nav-surface markup out of editor.html; no
  # server, no binary.
  editor-caption
  # A `:::` fence body's images collapse to one-line media tokens. The claim is a
  # number jsdom cannot produce: the line the caret enters must not change
  # height, because the token and the source it reveals are both exactly one
  # line. jsdom lays nothing out — every box there is 0x0 — so the decoration
  # tests can prove which decorations exist and nothing about whether the line
  # grew, which is the bug (a document height oscillating +/-2083px while
  # clicking around an image-heavy page) this design exists to prevent.
  media-density
  mobile-titlebar-clearance
  modal-band-containment
  modal-spacing
  onboarding-handlers
  panel-swap-overlay
  # The tooltip/toast/progress-panel layering: a tooltip whose
  # trigger lives inside a higher-tier surface must paint above that surface,
  # not under it at a flat --z-popup. jsdom computes no cascade at all, so
  # this is the only layer that can ask "what does elementFromPoint actually
  # resolve to at the tooltip's own coordinates" — mounts the shipped
  # initTooltips/createCopyButton/reconcileInlineCopy and the real
  # .moss-progress-panel[data-anchor="nav-pill"] markup. Both engines, no
  # server, no binary.
  tooltip-layer-occlusion
  pane-state-grid
  # The plugin settings form's row grammar: one control family
  # (the glass pills, never the bare UA select/input), aligned label/control
  # columns, grouped headings, and the `when`-hidden row's `display:none`
  # override winning over `.moss-field--inline`'s own `display:contents`.
  # Mounts the shipped SchemaFieldRenderer over a fixture plugin config; none
  # of it is visible to jsdom, which has no layout engine and no cascade.
  plugin-settings-form-controls
  # A plugin's site settings in its tab: an object's rows in the grid, a map
  # entry as a card with its own grid, a unit beside its input, a choice's
  # hidden rows gone, and nothing wider than the settings content.
  plugin-site-settings
  # The channel picker: channels only, each tile named under its icon, and the
  # selected plus on the toolbar's end cap.
  channel-picker
  # The settings rail's catalog circle + App Settings bridge. Registered with
  # the change that drew them: the circle is what replaced a
  # divider, so "32px, centred, same selected fill as a pill" IS the design,
  # and none of it is visible to jsdom.
  settings-rail
  # The starter picker's poster -> live hand-off: the live page is
  # laid out at the posters' 1600px width and scaled, so it sits where the
  # poster draws it at any frame size. Layout only an engine can answer; serves
  # the real essays preview from a server the spec starts itself, both engines.
  starter-frame-layout
  theme-sync
  # Versions mode's chrome reuse: the root
  # breadcrumb segment's crossfade/chevron-rotation settle asynchronously off
  # any promise a jsdom suite could await, and the gate verifies PAINTED state
  # (opacity, transform) — byte-identical rects can hide a root label
  # sitting invisible at opacity:0. Serves the vite test harness on its own
  # port (5201, never shared with another gate); both engines, no binary.
  versions-mode
)

# No namerefs — this has to run under macOS's bash 3.2, not just CI's bash 5.
# `"$@"` after the `shift` is the haystack; a caller passing a possibly-empty
# array (EXCLUDED today, if it were ever drained to zero) must expand it as
# `${arr[@]+"${arr[@]}"}`, not bare `"${arr[@]}"` — under `set -u`, bash 3.2
# treats a zero-element array as unset and errors on the bare form.
contains() {
  local needle=$1
  shift
  local x
  for x in "$@"; do
    [ "$x" = "$needle" ] && return 0
  done
  return 1
}

# Configs deliberately not run by either array above, as "name:reason" pairs
# — `--check` treats one of these the same as a GATES_BUILD/GATES_NOBUILD
# membership, so every playwright/*.config.ts (bar the vite.* harnesses) is
# accounted for exactly once. Wiring one of these in is a separate decision
# from this split: switching a gate on changes what CI asserts, and that
# risk should be taken on its own commit, reviewed on its own merits — not as
# a side effect of a commit whose only claim is "same gates, less waiting".
EXCLUDED=(
  "preview-surface:not wired yet; wiring is a separate decision"
  "toast-layout:4 of 44 tests fail, undiagnosed; see the config header"
)

is_excluded_gate() {
  local candidate entry
  for entry in ${EXCLUDED[@]+"${EXCLUDED[@]}"}; do
    candidate="${entry%%:*}"
    [ "$candidate" = "$1" ] && return 0
  done
  return 1
}

# Which of the above are APP-UI gates: their spec lives under
# tests/render-gates/{app,editor,editor-visual,preview,onboarding,pane-state-grid}
# and their subject is the app's own chrome (shell, editor pane, action
# panel) rather than a published page. moss ships that chrome as WKWebView on
# macOS; Linux CI's "webkit" project is WebKit2GTK, a different browser
# standing in for it because Linux is the only host CI can run headless on
# cheaply. It produces artifacts real WebKit does not
# — media networkState timing, frame cadence stepping over a 100ms
# transition, a wider fallback font reflowing a centred modal. RENDER_GATES_APP_UI_PROJECT, set by CI to
# "chromium", narrows these gates to one engine there; the WebKit half moves
# to a developer's Mac before a release instead, via
# `bash scripts/pre-release-check.sh` (which runs this script with no
# --project filter, so every engine a gate defines runs). carrier-falsifier,
# the only gate outside this array, defines no webkit project of its own —
# its claim (the HTTP carrier boots the editor headless) is engine-agnostic
# by design. So nothing this script runs needs WebKit on Linux CI; Playwright
# installs Chromium only there.
APP_UI_GATES=(
  advisory-text-fit attachment-row busy-affordance button-shape channel-lamp channel-chip-reason overlay-edge chip-bar fill-editor publish-watch
  chrome-backdrop composer-exclusion content-alignment create-menu domain-row edge-restore email-arming menu-surface
  editor editor-caption editor-chrome-geometry editor-measure editor-room waiting-screen
  editor-visual file-tree file-tree-gestures first-publish-visual
  fullscreen-inset hairline-hover import-progress install-ring signin-countdown launcher-settings-geometry layout-stability
  main-shell-caption panel-chrome shell-boot media-density mobile-titlebar-clearance
  modal-band-containment modal-spacing onboarding-handlers pane-state-grid
  panel-swap-overlay plugin-settings-form-controls plugin-site-settings channel-picker publish-preflight-modal folder-trust special-file-modal
  publish-receipt-live publish-to-channels
  quiet-chrome
  settings-rail starter-frame-layout theme-sync threshold-screen tooltip-layer-occlusion
  versions-mode
  caret-invariant-layout hung-markers distinct-caret-positions caret-motion
  wash-poster-taint starter-wash-pigment
)

# `--check`: every playwright/*.config.ts (excluding the vite.*-harness
# configs, which are spawned BY a gate's config rather than being one
# themselves) must be in exactly one of GATES_BUILD, GATES_NOBUILD, EXCLUDED.
# Zero means a config nobody classified — the "spec written, never wired"
# failure this whole split exists to end. Two means a gate double-counted,
# which would make --list's build/nobuild union larger than the config set.
check_classification() {
  local status=0 f base hits
  for f in playwright/*.config.ts; do
    base="$(basename "$f" .config.ts)"
    case "$base" in
      vite.*) continue ;;
    esac
    hits=0
    if contains "$base" ${GATES_BUILD[@]+"${GATES_BUILD[@]}"}; then hits=$((hits + 1)); fi
    if contains "$base" ${GATES_NOBUILD[@]+"${GATES_NOBUILD[@]}"}; then hits=$((hits + 1)); fi
    if is_excluded_gate "$base"; then hits=$((hits + 1)); fi
    if [ "$hits" -eq 0 ]; then
      echo "check: $base (playwright/${base}.config.ts) is in none of GATES_BUILD, GATES_NOBUILD, EXCLUDED" >&2
      status=1
    elif [ "$hits" -gt 1 ]; then
      echo "check: $base (playwright/${base}.config.ts) is in more than one of GATES_BUILD, GATES_NOBUILD, EXCLUDED" >&2
      status=1
    fi
    # A gate that defines a webkit project must be an APP_UI_GATE, or CI's
    # chromium-only narrowing misses it and it launches a WebKit that Linux
    # CI no longer installs. A webkit-only gate (button-shape) once did exactly that and
    # failed a release PR; excluded gates never run, so skip them.
    if ! is_excluded_gate "$base" \
      && grep -qE "name:[[:space:]]*['\"]webkit['\"]" "$f" \
      && ! contains "$base" ${APP_UI_GATES[@]+"${APP_UI_GATES[@]}"}; then
      echo "check: $base (playwright/${base}.config.ts) defines a webkit project but is not in APP_UI_GATES" >&2
      status=1
    fi
  done
  if [ "$status" -eq 0 ]; then
    echo "check: every playwright/*.config.ts is classified exactly once, and every webkit-defining gate is an APP_UI_GATE"
  fi
  node scripts/check-editor-spec-owners.mjs || status=1
  exit $status
}

# ---------------------------------------------------------------------------
# Argument parsing: --group build|nobuild, --list, --check, plus the
# pre-existing positional gate-name form, which still overrides everything
# else exactly as it did before this split.
GROUP=""
DO_LIST=false
DO_CHECK=false
POSITIONAL=()
while [ $# -gt 0 ]; do
  case "$1" in
    --group)
      [ $# -ge 2 ] || { echo "--group needs a value (build or nobuild)" >&2; exit 1; }
      GROUP="$2"
      shift 2
      ;;
    --list)
      DO_LIST=true
      shift
      ;;
    --check)
      DO_CHECK=true
      shift
      ;;
    *)
      POSITIONAL+=("$1")
      shift
      ;;
  esac
done

[ "$DO_CHECK" = true ] && check_classification

case "$GROUP" in
  "")
    GATES=("${GATES_BUILD[@]}" "${GATES_NOBUILD[@]}")
    ;;
  build)
    GATES=("${GATES_BUILD[@]}")
    ;;
  nobuild)
    GATES=("${GATES_NOBUILD[@]}")
    ;;
  *)
    echo "unknown --group '$GROUP' (want build or nobuild)" >&2
    exit 1
    ;;
esac
[ ${#POSITIONAL[@]} -gt 0 ] && GATES=("${POSITIONAL[@]}")

if [ "$DO_LIST" = true ]; then
  printf '%s\n' "${GATES[@]}"
  exit 0
fi

# MOSS_BIN is required only if the selected gates actually include one that
# reads it — that is the whole point of the split: `--group nobuild` (and CI's
# render-gates-nobuild job) must be able to start before build-app finishes,
# with no binary anywhere on the runner.
needs_bin=false
for gate in "${GATES[@]}"; do
  if contains "$gate" ${GATES_BUILD[@]+"${GATES_BUILD[@]}"}; then
    needs_bin=true
    break
  fi
done

if [ "$needs_bin" = true ]; then
  # CI points this at the release binary `build-app` already published, so
  # these gates cost an artifact download rather than a second compile of the
  # tree.
  export MOSS_BIN="${MOSS_BIN:-$PWD/../../target/debug/moss}"
  test -x "$MOSS_BIN" || {
    echo "no executable moss at $MOSS_BIN — run \`cargo build\` from ../../crates/moss-desktop/, or set MOSS_BIN" >&2
    echo "  (most gates need no binary: bash scripts/render-gates.sh --group nobuild, or npx playwright test -c playwright/<name>.config.ts)" >&2
    exit 1
  }
fi

# A display wrapper is a Linux concern: macOS has one, so requiring xvfb-run
# there refuses a suite that runs fine in seconds. Falling back to vitest and
# typecheck would leave the gate unrun, though its whole point is to
# catch what those two cannot see. On Linux the requirement stands.
XVFB=()
if [ "$(uname -s)" = "Linux" ]; then
  command -v xvfb-run >/dev/null || {
    echo "xvfb-run missing: install it (the xvfb package)" >&2
    exit 1
  }
  XVFB=(xvfb-run --auto-servernum --server-args="-screen 0 1280x1024x24")
fi

# carrier-falsifier spawns the open `moss-cli` alongside the app binary, and
# that leg is not optional (see its entry above). Resolve it the same way the
# spec does — explicit override, else release, else debug — and fail here with
# the build command rather than 60s into a Playwright timeout. Checked only
# when the gate is in the selection: a nobuild-only run never opens it.
for gate in "${GATES[@]}"; do
  [ "$gate" = carrier-falsifier ] || continue
  cli="${MOSS_CLI_BIN:-}"
  if [ -z "$cli" ]; then
    cli="$PWD/../../target/release/moss-cli"
    [ -x "$cli" ] || cli="$PWD/../../target/debug/moss-cli"
  fi
  test -x "$cli" || {
    echo "no executable moss-cli at $cli — run \`cargo build -p moss-cli\`, or set MOSS_CLI_BIN" >&2
    exit 1
  }
  # Hand the resolved path to the spec rather than letting it resolve again.
  # Its own check is `existsSync`, not `-x`, so a present-but-non-executable
  # release binary — precisely what the artifact round-trip produces before
  # the chmod step — made this loop fall back to debug and pass while the spec
  # picked release and died on EACCES. One resolver, not two.
  export MOSS_CLI_BIN="$cli"
  break
done

# Same resolution for the moss-server project leg (editor-boots-from-moss-server):
# a Tauri-free binary, built separately (`cargo build -p moss-server`), so
# neither of the two binaries above substitutes for it.
for gate in "${GATES[@]}"; do
  [ "$gate" = carrier-falsifier ] || continue
  srv="${MOSS_SERVER_BIN:-}"
  if [ -z "$srv" ]; then
    srv="$PWD/../../target/release/moss-server"
    [ -x "$srv" ] || srv="$PWD/../../target/debug/moss-server"
  fi
  test -x "$srv" || {
    echo "no executable moss-server at $srv — run \`cargo build -p moss-server\`, or set MOSS_SERVER_BIN" >&2
    exit 1
  }
  export MOSS_SERVER_BIN="$srv"
  break
done

status=0
for gate in "${GATES[@]}"; do
  echo "── $gate ────────────────────────────────────────────"
  cfg="playwright/${gate}.config.ts"
  project=()
  if [ -n "${RENDER_GATES_APP_UI_PROJECT:-}" ] && contains "$gate" ${APP_UI_GATES[@]+"${APP_UI_GATES[@]}"}; then
    if grep -qE "name:[[:space:]]*['\"]${RENDER_GATES_APP_UI_PROJECT}['\"]" "$cfg"; then
      project=(--project="$RENDER_GATES_APP_UI_PROJECT")
    elif grep -qE "^[[:space:]]*projects:" "$cfg"; then
      echo "SKIP $gate: no ${RENDER_GATES_APP_UI_PROJECT} project (RENDER_GATES_APP_UI_PROJECT)"
      continue
    fi
    # else: this config defines no named `projects` at all (one engine
    # already) — nothing to select, runs unchanged.
  fi
  # Playwright defaults to half the cores; each worker's Chromium can hold
  # several GB, so the default can exhaust memory. RENDER_GATES_WORKERS overrides.
  # The flag would also override a config's `workers: 1`, so a serial config keeps its own.
  workers=(--workers="${RENDER_GATES_WORKERS:-4}")
  grep -Eq 'workers: *1 *,' "$cfg" && workers=()
  ${XVFB[@]:+"${XVFB[@]}"} npx playwright test -c "$cfg" --reporter=line ${workers[@]:+"${workers[@]}"} ${project[@]:+"${project[@]}"} || status=1
done
exit $status
