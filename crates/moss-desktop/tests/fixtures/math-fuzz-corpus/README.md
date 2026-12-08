# RaTeX fuzz corpus + crash repros

Provenance: an adversarial robustness spike behind the LaTeX math
crash-prevention envelope. This is a standalone cargo project — it is NOT a
workspace member and is never built by `cargo test`; copy it out (or `cargo run` in place) to use.

Pinned targets (see `Cargo.lock`): `ratex-svg 0.1.13` (features `standalone`, `embed-fonts`),
`resvg 0.47`.

## Contents

| File | What it is |
|---|---|
| `src/bin/issue1.rs` | Exact repro for [RaTeX#143](https://github.com/erweixin/RaTeX/issues/143) — uncatchable stack overflow in `layout_accent` (combining marks). Expected: abort, exit 134. |
| `src/bin/issue2.rs` | Exact repro for [RaTeX#144](https://github.com/erweixin/RaTeX/issues/144) — stack-blind `MAX_RECURSION_DEPTH` (8 MiB control renders; 2 MiB thread aborts, exit 134). |
| `src/bin/thread_stack.rs` | Harness: render stdin on a thread with argv[1]-byte stack. |
| `src/bin/randfuzz.rs` | 200k-case randomized token-salad fuzzer (catch_unwind + panic hook). Zero unwinding panics found. |
| `src/bin/probe.rs`, `src/bin/dump_svg.rs`, `src/bin/raster.rs` | Determinism probe / raw-SVG dump / resvg rasterization check. |
| `fuzz.py` | The 144 curated adversarial cases (unbalanced delimiters, CJK, emoji, RTL, control chars, …) driven through the harness in subprocesses. |
| `targeted.py` | 6,339 targeted multibyte byte-slicing cases (CJK multibyte slicing). Zero crashes found. |
| `bisect.py`, `bisect2.py` | Overflow-depth bisection across stack sizes (source of the 255/285/432 numbers). |
| `fuzz_results.json` | Recorded results from the original run. |

## Obligations

- CI fuzz gate: drive this corpus through a `--release` binary on every RaTeX version bump;
  a stack overflow aborts in every profile, so it fails the job loudly.
- Envelope cap tests must assert each constant sits below the measured failure thresholds
  reproduced by `bisect.py` (nesting cap 32 vs shallowest failure 255; length cap 4 KB vs
  combining-mark abort ~4,173 on 8 MiB).
- When the upstream fixes land, re-run `issue1`/`issue2` — they should print `OK len=…`
  instead of aborting; keep the envelope regardless (cheap redundancy).
