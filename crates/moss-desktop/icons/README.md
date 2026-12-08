# moss icons

The mark is one ink splash read as a palmately lobed leaf — body black, the far end of every branch and the drops that flew clear of it green (`#4f7031` on paper, `#a3d483` on dark). This directory holds the output.

Three SVGs are drawn by hand, all cut from the same trace. Two of them are compiled into the site builder, so they live with it rather than here. Everything else in this directory is generated from the third.

| File | Where | What it is |
|---|---|---|
| `icon.svg` | `crates/moss-build/icons/` in the public `Symbiosis-Lab/moss` repo | the detailed leaf, splash and all. Pure black, and pure white under `prefers-color-scheme: dark` — it is embedded as the default favicon (`DEFAULT_FAVICON`), where nothing else gets to colour it and a black leaf would vanish on a dark tab strip. |
| `mark-small.svg` | `crates/moss-build/icons/` in the public `Symbiosis-Lab/moss` repo | the same trace, re-cropped tight and simplified, for sizes where the detached drops do not resolve. Two-tone like the others, but the black half is `currentColor` rather than a literal, so CSS tints it; inlined into the site colophon and the launcher chrome. |
| `icon-plate.svg` | here | the same trace on a looser crop, sitting on the plate described below. Every raster in this directory is cut from it, and nothing in a built site links it, so it stays here with them. |

Regenerate the rest with `scripts/gen-app-icons.sh <path-to-a-moss-checkout>` (the loose PNGs, `icon.icns`, `icon.ico`, and the menu-bar template). It writes into this directory; read its header before running, because it dumps a live system asset and so depends on the host macOS version.

The app-bundle rasters are the mark on an opaque **plate** — moss's paper `#FAF8F5`, cut to the same 824-of-1024 rounded square macOS gives every app icon. A raster icon has one appearance and no say over what it is painted on, so on transparency a pure black drop is a black splash on a dark Dock or a dark Windows taskbar. Only `icon.svg` and `mark-small.svg` stay plate-free: `icon.svg` carries its own dark-scheme rule and `mark-small.svg` takes the surrounding text colour. The moss folder icon is no longer an asset here: moss-build composes it on the user's Mac from that Mac's folder icon and `icon.svg`.

`Assets.car` is the odd one out: it is compiled from the `moss.icon/` Icon Composer bundle by `actool`, which ships with the full Xcode rather than the Command Line Tools. `gen-app-icons.sh` refreshes the bundle's source layer (`moss.icon/Assets/icon.svg`) along with everything else, so only the compiled catalog can lag — and nothing ships it today: a built `moss.app` carries `icon.icns` and no `Assets.car`.

`mark_sync_test` guards the two places that inline `mark-small.svg` rather than linking it.
