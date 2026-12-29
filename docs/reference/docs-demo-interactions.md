# The window on How moss works

The Play marker follows the sentence it illustrates. Pressing it replaces the still in that same figure with the browser window. Stop and reader input leave the window editable. Replay opens a fresh sample. Phones show a faded still and Share link without fetching the engine.

The standalone playground has no player. In a frame, `?sample=1&lang=en` (also `zh-hans` and `zh-hant`) gives the same window a disposable folder. The article loads `scenes/write-and-preview.json` and plays it through `window-player.js`, `player.js` and the same `driver.js` that draws left and right presses for the other surfaces. The driver aims at the editor’s document end and waits for the corresponding built preview. The reader’s saved playground folder stays separate.

The threaded engine needs an isolated top-level document. On a host without isolation headers, first Play registers `demo-isolation.js` for the current article path and reloads that article once at the same scroll position. Check any new cross-origin embeds on this page under isolation. In particular, keep the cross-origin challenge out of the article unless its response opts in. Other pages retain their usual headers.

Run `RUNS=10 node scripts/check-docs-window.mjs <preview-url>` and `node scripts/check-docs-window-controls.mjs <preview-url>` from the repository root. The host must serve the playground at `/docs/playground/` and support service workers. `node scripts/check-docs-links.mjs <preview-url>` plays the scene on Links and embeds. The second check also covers what a reader does to the window: theme from either side, scrolling, links in the preview, and taking over a playing scene. It exercises right-click on Versions and verifies that opening the playground directly gives an unscripted folder.

## Panels beside the text

The Analytics page carries the app's Analytics tab in its settings dialog, over three months of invented visits; any other tab is refused with the "Only in the moss app" note. Each row is checked in Chromium and WebKit at 1280 and 390 px, light and dark, English and 简体, with the figure whole inside the page and nothing in it scrolling sideways.

| id | The reader | Expected |
| --- | --- | --- |
| `editor-versions-restore` | Presses ▶ on The editor, in every language and at both widths | The scene opens the older version of the sample page and restores it: the page's words change, and the notice names that version's day, not today's |
| `live-analytics-map` | Presses ▶ on Analytics, then presses 7d | The scene picks 90d and the second country, and the counts show only that country's visits; 7d redraws the tab for seven days, and no settings rail shows beside the page |
| `live-aim` | Plays every scene the docs link outside the window, in every language and at both widths | Each press lands inside the control it names |

## Weight

On a computer the window opens with the page and fetches the playground, 7 MB of it the compressed engine. A phone fetches none of it.
