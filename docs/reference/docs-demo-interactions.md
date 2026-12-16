# The window on How moss works

The Play marker follows the sentence it illustrates. Pressing it replaces the still in that same figure with the browser window. Stop and reader input leave the window editable. Replay opens a fresh sample. Phones show a faded still and Share link without fetching the engine.

The standalone playground has no player. In a frame, `?sample=1&lang=en` (also `zh-hans` and `zh-hant`) gives the same window a disposable folder. The article loads `scenes/write-and-preview.json` and plays it through `window-player.js`, `player.js` and the same `driver.js` that draws left and right presses for the other surfaces. The driver aims at the editor’s document end and waits for the corresponding built preview. The reader’s saved playground folder stays separate.

The threaded engine needs an isolated top-level document. On a host without isolation headers, first Play registers `demo-isolation.js` for the current article path and reloads that article once at the same scroll position. Check any new cross-origin embeds on this page under isolation. In particular, keep the cross-origin challenge out of the article unless its response opts in. Other pages retain their usual headers.

Run `RUNS=10 node scripts/check-docs-window.mjs <preview-url>` and `node scripts/check-docs-window-controls.mjs <preview-url>` from the repository root. The host must serve the playground at `/docs/playground/` and support service workers. The second check also exercises right-click on Versions and verifies that opening the playground directly gives an unscripted folder.

## Earlier window and panel checks

The `window-` rows below describe the earlier frame and its tests in `scripts/check-docs-demo.mjs`. They assume automatic playback and a nested preview. The separate editor and Analytics panels still use [the marker player](docs-demo.md).

| id | The reader | Expected |
| --- | --- | --- |
| `window-autoplay` | Scrolls until half of the window is on screen | Nothing loads or plays before that; then the scene plays once, and scrolling away and back does not play it again |
| `window-typing` | Watches the scene | The scene's text is typed into the editor, and the preview beside it shows the same text |
| `window-replay` | Presses Play on the ▶ marker after the scene ended | The marker reads Stop while the scene plays again, then Play when it ends; the scene types its text again into the editor and the preview |
| `window-stop` | Presses Stop on the marker while the scene plays | The scene stops where it is, the marker reads Play, and the editor keeps what was typed so far |
| `window-takeover-editor` | Clicks in the editor while the scene plays | The scene stops at once and the editor is the reader's; nothing more is typed for them |
| `window-takeover-preview` | Clicks in the page preview while the scene plays | The scene stops at once, the same as a click in the editor |
| `window-reader-typing` | Types in the editor | The preview shows the new text after a short pause, drawn once for a burst of keystrokes and not once per key |
| `window-link-inside` | Clicks a link in the preview that points to another page of the sample folder | That page opens in the preview pane; the docs page does not navigate |
| `window-link-outside` | Clicks a link in the preview that points outside the sample folder | The pane stays on its page and a note says the link leaves the sample folder; the docs page does not navigate |
| `window-pane-scripts` | Types a script into the page, as a `<script>` element or an `onerror` attribute | The preview shows the page, and neither script runs in it |
| `window-theme` | Switches the docs page between light and dark | The editor, the preview and the rendered page all switch with it |
| `window-locale` | Opens the page in English, Simplified Chinese or Traditional Chinese | The window loads that language's sample folder: its scene text is typed, and the editor, the preview and their labels are in that language |
| `window-hold-load` | Has reduced motion or Save-Data turned on | The window loads nothing and plays nothing, showing the still, until the reader presses Play |
| `window-hold-load-play` | Presses Play on the ▶ marker below the window, with reduced motion or Save-Data on | The press reaches the marker and not the still above it: the window is marked live and the editor and engine are requested only after the press, and the scene plays |
| `window-first-interaction` | On a phone (390 px) on a slow mobile connection (Slow 4G: 150 ms round trip, 1.6 Mbps), scrolls the window on screen, clicks in the editor and types | The key lands in the editor; the time from the scroll to the key is printed and recorded under Weight |
| `window-marker-inline` | Reads the sentence that introduces the window, in English, 简体 and 繁體 | The ▶ sits at the end of that sentence, and the window follows the paragraph |
| `window-narrow` | Opens the page at 390 px wide | The editor sits above the preview with no sideways scrolling, and the preview comes into view to show what the scene typed |
| `window-divider-drag` | Drags the divider between the editor and the preview 120 px left, then 200 px right | The editor's width follows each drag, and the release ends it; at 390 px the stacked window shows no divider |
| `window-refusal` | Presses Publish in the window's corner, lets a pane post a refusal no press caused, waits 3 seconds, then clicks in the editor | Publish asks for the publish the app runs and the window refuses it as a publish: "Publishing needs the moss app" (the `refusedPublish` string) shows beside the button, whole inside the window, the background refusal adds no second note and leaves this one as it is, and the note stays until the click in the editor; at 390 px the stacked window shows no app controls |
| `window-refusal-pane` | Presses the preview pane (right of the editor), whose page then posts a refusal as opening an outside link does | The window shows "Opening links needs the moss app" (the `refusedOpenExternal` string) beside the pane's page: the note is within 12 px above or below it and centred over it, as the window sees it; at 390 px the stacked window is not checked |
| `window-app-controls` | Presses Settings, the website channel, the + below the channels and the device toggle in turn | Each asks for what the app does on that press and the window refuses it: the same "Only in the moss app" note shows beside the control just pressed; at 390 px the stacked window shows none of them |
| `window-scroll-sync` | At 1280 px, adds sixty paragraphs to the page in the editor, then turns the mouse wheel over the editor: once partway down, once past its end | The preview pane scrolls with it: the paragraph at the editor's top shows in the upper part of the pane, and at the editor's end the pane is at its own end |

The preview follows the editor's scroll, one way, as in the app. The editor sends its top visible line, and whether it is at its top or its end, to the window, which scrolls the page in the preview pane with the same function the app's preview runs. Scrolling the preview does not move the editor in the window.

## Analytics

Analytics carries the app's Analytics tab in its settings dialog, over three months of invented visits; any other tab is refused with the "Only in the moss app" note. Each row is checked in Chromium and WebKit at 1280 and 390 px, light and dark, English and 简体, with the figure whole inside the page and nothing in it scrolling sideways.

| id | The reader | Expected |
| --- | --- | --- |
| `editor-versions-restore` | Presses ▶ on The editor, in every language and at both widths | The scene opens the older version of the sample page and restores it: the page's words change, and the notice names that version's day, not today's |
| `live-analytics-map` | Presses ▶ on Analytics, then presses 7d | The scene picks 90d and the second country, and the counts show only that country's visits; 7d redraws the tab for seven days, and no settings rail shows beside the page |
| `live-aim` | Plays every scene the docs link, in every language and at both widths | Each press lands inside the control it names, and after a step that opens a page the preview shows the editor's page |

## Weight

The still loads with the page. The window's two documents load only when it nears the screen, or on Play under reduced motion or Save-Data. As served by a deploy (Brotli), measured on 2026-12-08: `home/ui/app-window.html` transfers 169,159 bytes and `home/ui/app-editor.html` 563,474 bytes. Measure again with `curl -s -H 'Accept-Encoding: br, gzip' -o /dev/null -w '%{size_download}' <site>/home/ui/app-editor.html` when either changes.

On a phone on a slow mobile connection, a reader waits about 10 to 11 seconds from scrolling the window on screen to their first key landing in the editor (`window-first-interaction`, 390 px, Slow 4G: 150 ms round trip, 1.6 Mbps, the CPU 4x slower in Chromium; measured on 2026-12-08 in Chromium and WebKit). The row fails over 15 seconds. Without the throttle it is under half a second, so the wait is the transfer.

## What the film showed, and where it went

The window replaced two films on this page: `Intro to moss.mp4`, and the earlier `docs-write-and-preview` film. This lists each thing they showed and where a reader sees it now.

| The film showed | Where the reader sees it now |
| --- | --- |
| A folder made on the desktop and opened as a site | The `new folder` film further down How moss works, kept because Finder is in the shot |
| Writing a first page in the editor while the page preview beside it follows | The live window: its scene types into the editor and the preview follows, and the reader can type too |
| The empty-folder start screen: Start writing, Starter, URL, Plugin | The list under Open a folder on How moss works, in words. No demo: the start screen belongs to the app, not to the window's sample folder |
| Making a home page for the site | In words on Folders and pages |
| A photo dragged in from Finder, shown on the page | Dropped: the drag starts in Finder, which a web page cannot show live, and the sample folder has no pictures. The `new folder` film keeps Finder in the shot |
| Page settings on a page, such as its date | In words on Page settings and The editor |
| The formatting bar at the bottom of the editor | In words on The editor and Markdown |
| Choosing a starter site and starting from it | On Templates, in words: save a page as a template, start a page from one. Picking a whole starter site is dropped: it needs the app's start screen |
| Editing a starter's title and text and seeing the site change | The live window, with the reader's own typing |
| Publishing the site | The `first time publish` film on Hosting, kept because the email and name steps are system UI
