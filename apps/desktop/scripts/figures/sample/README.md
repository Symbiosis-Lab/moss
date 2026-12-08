# Sample output

Stills from `figure-wb-site-in-app.html` — the William Blake site inside the
**real moss window**: glass titlebar with the live URL readout, edit button,
control panel, send button. The stage is moss's own shell document; the site
layer stands in for the shell's cross-origin `#moss-preview-iframe` at the
exact rect the shell reports. Nothing in the layout is hand-arranged.

Four points along the loop — home → Illuminated Books → Songs of Experience →
The Tyger. The titlebar URL pill tracks the navigation because the capture
drives moss's real iframe, not just the recorded copy.

![](wb-site-in-app-0.jpg)
![](wb-site-in-app-1.jpg)
![](wb-site-in-app-2.jpg)
![](wb-site-in-app-3.jpg)

Plates in the stills: William Blake (1757–1827), *Songs of Innocence and of Experience*, public domain.

Recorded on **Linux**, which has two consequences visible here:

- the typography is not the SF that macOS users see (`-apple-system` resolves
  to a Linux font);
- there is **no editor pane**: on Linux the editor-beside-preview composition
  does not exist (opening the editor collapses the shell — see
  `capture-scene.mjs`). The editor+preview docs figure is authored on macOS;
  runbook in [MACOS.md](../MACOS.md).

Regenerate (see the parent [README](../README.md) for the full pipeline):

```sh
./scripts/moss-claude.sh /path/to/william-blake
node scripts/figures/collector.mjs 9777 /tmp/moss-figures.jsonl &
MOSS_PREVIEW_PORT=<port> node scripts/figures/capture-scene.mjs scripts/figures/scenes/wb-site-in-app.mjs
node scripts/figures/build-figure.mjs wb-site-in-app --scene scripts/figures/out/wb-site-in-app.scene.json \
  --scale 0.55 --caption "The published site, inside moss."
node scripts/figures/verify-scene.mjs scripts/figures/out/wb-site-in-app.scene.json \
  scripts/figures/out/figure-wb-site-in-app.html
node scripts/figures/preview-figure.mjs scripts/figures/out/figure-wb-site-in-app.html \
  scripts/figures/sample/wb-site-in-app --jpeg
```
