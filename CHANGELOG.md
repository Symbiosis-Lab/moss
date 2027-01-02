# Changelog

All notable changes to moss will be documented here.

## [Unreleased]

### Fixed

- `moss guide` now says that paying readers can come over from Ghost and how: moss writes their addresses to a list in `.moss/lists/`. It said that paid access was not available yet. It also covers iPhone photos, equations and vertical type.
- In a narrow editor, the preview of a suggested picture no longer covers the list of suggestions. It stands beside the list where there is room, and under it where there is not.
- While you type a picture's name after `![[`, the margin no longer marks the half-typed name as a missing file.
- When blank lines are added to a page and taken out again in quick succession by another program, the preview follows the last change. Before, clicks and scrolling in the preview could stay matched to the lines as they were with the blank lines in.
- In Chrome and Edge 124 or later, the links in the header of a site whose theme lays out its own header no longer jump once while the page loads on a slow device.
- When a channel's page cannot be reached, its panel says that the page didn't load and offers Retry. Before, the panel stayed white, and Reload and Sign in did nothing until moss was restarted.

### Changed

- On a site hosted by moss, a reader's Subscribe is answered sooner. The check that keeps bots out takes seconds, and it now begins when the reader enters the email field instead of after the press. If it gets no answer for eight seconds a second one starts beside it, and the press takes whichever passes.
- An imported home page keeps topics side by side when the theme shows them that way, each a heading over a list of its posts, as Ghost's Headline does. Before, each topic became its own full-width row of cards. Topics whose posts show pictures or excerpts stay rows of cards.

## [0.15.38] - 2026-12-30

### Fixed

- An HTML page in a folder for members no longer stops the whole site from publishing: only the folder's readers can open it, and the sitemap leaves it out. When only such a page needs a list, moss asks for the list's file before it builds.
- A folder's `members` rule now treats every kind of file the same way. A notebook in such a folder stays open to everyone, and the build says which files it cannot read.
- A change no page shows can be published by itself: who may subscribe, the reply-to address, a form or comment setting, a picture replaced under the same name. Before, moss showed a check mark and Publish did nothing, so a site switched to invite-only stayed open to new sign-ups.
- On a Mac, building a large site again and again after small edits no longer slows down every second time: moss reuses the old copy of the site it was about to delete instead of making a new one.
- In `moss edit --serve`, the preview catches up on changes made while its connection to moss was down. Before, it could keep showing the old page until the next save.
- A property opened from the editor's `+N` menu always opens by its place in the bar. The third one opened used to cover the window's close buttons, and Escape lost the keyboard's place.
- With Preview features on, marking the important part of a picture shows it on the page in the right frame even when the preview took over a second to answer or reloaded while the picture's popover was open.
- A link to a page whose name has a rare accented capital, such as `H̱okmah`, finds the page again instead of staying blank, and the link picker offers it.
- An article sent to LinkedIn or X keeps its pictures and cover when the folder remembers the site's older moss address. Before, they were left out, because that address now forwards to the new one.
- A draft moss saved whole in LinkedIn, Substack, X or Matters no longer shows Open draft and Skip in the publish panel. They stay when a picture or the title did not arrive.
- Opening a page while a channel is signed in to another account no longer takes the link to a copy posted from the first account off the page. The copy is still up; only the account that posted it can say it is gone.
- After a publish to channels only, the summary's heading follows a post that goes out while it is open. Before, it kept saying that the channel needed you.
- An article can go to a network's editor again after moss quit with that editor open. Before, a press on the channel did nothing. The channel's tooltip now says that the network may already have the article.
- The app shows each mistake in a site's `config.toml`, such as a misspelt setting or a value of the wrong type, and what to write instead. Before, only `moss build` said so.
- The preview no longer shows an edit you took back. When moss was stopped while it was updating a page and you then undid the edit, opening the site again showed the undone text until your next change. Publishing at that point did not put it online.
- A publish that could not send an article to its channels now says that nothing was sent, why, and what to do next, for instance when `.moss/config.toml` can't be read or another publish of the folder is still sending. Before, the publish panel could show the channel as posted or skipped.
- moss no longer posts an article twice after a send whose answer never came. Turning the channel on again makes the next publish look for the first post before it sends anything. Where moss can't look, as on LinkedIn, it says the article may already be there and to check before posting again.
- When an article is posted or scheduled from a draft whose editor did not take some of its pictures, its row in the publish panel names them, as the saved draft's row does. Before, it said only "Posted".
- The first build of a large site on a Mac is faster: the finished files are written two at a time, and the search index goes in as one folder instead of one file per page. On Linux, rebuilding a large site after an edit is faster.
- When a channel's page is still open as the publish ends, the publish panel now comes back once you close that page. Before, it stayed shut, so you were not told when a posted article had lost a picture.
- When moss cannot read a site's settings, the publish button says so. Before, with only channels turned on, it asked you to publish your site first.
- Sending an article to a channel before the article is on your published site now opens the summary, which says to publish the site first. Before, nothing was sent and nothing was said.
- A press on Copy, on a code block or a heading's mark, shows "Copied" long enough to read. Before, a slow clipboard used that time up, so on a busy computer the word could be gone before it was seen.
- Opening the font sizes on an article with the keyboard puts you on the current size, and closing them returns you to the button. Before, the focus stayed on the button, which was hidden. Escape also closes sizes opened with the mouse.
- An empty folder opens with the starter choices again, whether you open it or make it as a new site. Before, a Mac showed only a blank home page until you pressed the edit button.
- While a Ghost import waits for the sign-in page, and while it downloads the export afterwards, moss shows the same screen as its other waits, with the time waited. Before, a green bar pulsed.
- On macOS and Linux, `moss import` puts the readers from a Ghost export on the site's waiting list, as the app does when it opens the same file, so you can add them under Email Newsletter ▸ Subscribers once the site is published. Before, the command only printed where it had kept the reader files.
- The Ghost sign-in form appears as soon as it loads. Before, moss held it back for 15 seconds.
- Before the first publish, Subscribers says how many readers publishing will add, where it read "0 eligible for email".
- In the preview, a card whose picture is not there yet looks as it does on the published site when the theme styles it by the picture's file name, such as a title tile for a poster to come. Before, it was a wide empty frame.
- The preview asks for a missing picture a few times and then stops, and never asks another site. The picture still shows when it arrives.
- When the LinkedIn or Substack editor leaves out part of an article's text, moss says about how many characters are missing and offers Try again. Before, it called the draft filled, and the article could go out cut short. On X this covers only a draft moss fills in X's editor; a draft X makes from the whole article at once, the usual case, is not checked yet.
- On a Mac, with the file list focused, Command-A and Edit > Select All select the files in the list, and Command-C no longer copies text from the page behind it.
- In a folder with no `sort:` setting, pages that share an `order:` number now list dated pages first, newest first; before, they went by their address. Such pages can change places on the next build. To keep an order of your own, give each a different number.
- **A link's card opens even when you point at it early.** It used to stay away until you moved the pointer, if moss had not looked the link up yet.
- **Scroll the editor to the top and the preview is at the top.** It could stop a little short, with the page's heading out of view.
- `moss guide plugins` shows a working `process` plugin, the kind that runs before the pages are made: its manifest, its code, what moss hands it and what it may read, write and fetch in a build and under `moss sync`. It no longer names the enhance hook, which is gone, and `moss describe` no longer says plugins fill slots in a page.
- In the list of starter folders, "Use this starter folder" works as soon as the list opens and uses the starter shown. Before, it stayed grey until you clicked one, although the first already looked chosen.
- The first press on a sign-up or request form counts while the pictures and fonts above it still load. Before, the page could move the button away under the finger, and the press did nothing.
- An imported footer keeps its shape: menus and social links are one line of links instead of bulleted lists, and a Ghost sign-in import keeps the sign-up form, centred. A heading inside a `::: {center}` or classed block in `footer.md` no longer breaks the block apart.
- On a phone, two ordinary 4:3 photos in a gallery or photo set share a row, and the last row fills the width, or is centred when it is a single portrait. Before, each took a row of its own and the last one stopped at about two thirds of the width.
- In vertical writing, a folder's cards with covers, shown as a grid, stand up to three to a column, as in `:::grid 3`. Before, they were far too large. A folder embedded this way also has even space before and after it, where it used to touch the text that followed.
- The note moss keeps in a site folder for coding agents names every place moss may be installed and how to get it. Before, it named only the Mac app and said there was no other way to install moss.

### New

- A PDF, CSV or other data file used only below the members-only line of a page is for that page's readers too, as in a members folder. A file a public page also uses stays public. Before a publish, moss names the files of a members page that anyone can open, pictures, video and audio included. In `moss publish --dry-run --json`, `members_files` replaces `public_scripts`: each entry gives the file, its page and who can open it.
- A `![[clip.mp4|loop]]` clip in the text no longer starts the moment the page opens: it is written without `autoplay`, with its poster and nothing downloaded, and the site script plays it while it is near the window and pauses it when it is away. A clip the reader paused stays paused, and under reduced motion or without scripts it stays the poster. A hero's film still starts at once.
- A picture names its dark twin with `![[window.png|dark:window-dark.png]]`, the word a hero's `dark=` already is: the figure holds both pictures with one caption and one alt text, the reader's theme shows one and only that one is downloaded, and the build warns when the two are not the same shape. Feeds, newsletters, the sharing picture and the Markdown copy take the light one.
- A video whose MP4 is under 2 MiB gets no adaptive ladder and no player script and is sent as one file. A small clip used to get seven renditions larger than the clip. A larger video keeps its whole ladder. The next publish of a site with such clips removes their ladder files without counting them toward the refusal of a mass removal, and says how many go ("60 ladder files of 12 clips go (now played as one file each).").

### Changed

- Settings › Analytics now lists every event your site counts, not only the ten most clicked. To count clicks on a button or link of a site published to mosspub.com, put `data-track="donate"` on it; the browser's console now says when a name can't be counted. `moss guide authoring` has the rules and examples.
- Pages send less once you publish again: no more clicks on links and downloads your site didn't mark for counting, and nothing about how far and how long a page was read. moss never kept these.
- When a footer's words end in a paragraph, such as a row of links or a copyright line, moss's mark sits on that line instead of on a row of its own below it. A long paragraph wraps beside the mark and never runs under it. In such a footer a form or buttons above the paragraph take a row of their own. Other footers are unchanged.
- `moss guide` opens on a short page that says which case a folder is in and names the section to read for each request. The `example` topic is now `first-site`, building and checking moved to a new `build` topic, and a heading with a list number ("4. Fallback taste") also opens without it.
- `moss guide --find <word>` prints the matching headings with their word counts and no text from them; open one with `moss guide "<heading>"`. A sign-up form, a closing picture, a folder drawn as a list and callouts each have a section of their own, and "Shortcodes", "Places" and "The nav bar" open on a list of their parts. Every section `moss guide` names for a request, and `moss guide` itself, now fits in about 4 KB: "Events", "Members pages", "Multilingual sites", "Request forms", "Embedding media and pages" and others open on a short part and list the rest, and "Publishing a moss site" is one section per case. "The site's name, icon and look as data" now says the name is the home page's `title:`.

## [0.15.37] - 2026-12-25

### Fixed

- Readers you bring over from Ghost can sign in on a post for subscribers with their email address, without subscribing again, on sites hosted by moss. This doesn't apply to readers who unsubscribed.
- moss 0.15.32 and older can update itself again, to this version, from three days after 0.15.36 came out.
- An event that links to its page on another site is one link again in a list, with its title, date and place as before. Since 0.15.35 the list also showed the other site's name, the year and a ★.
- The import card of an empty site brings in the whole site. For a Ghost site it opens the sign-in and brings the posts and readers too, as File > Import from URL does.
- A first publish to moss no longer gets lost in the folder when the site comes online at once. Before, moss could go on as if the site had never been published, and newsletter readers imported from Ghost were not added. If that happened to your site, publish again: the publish is recorded and the readers are added.
- Imported newsletter readers are added when a newly published site takes a while to come online. Before, they waited until you opened the folder again. Subscribers says what they wait for, and a newsletter you send meanwhile says so too.
- Signing in to a Ghost site during an import no longer stops with "browser-panel closed while opening". If you cancel the sign-in, the empty site gets its editor back.
- On a Mac, `moss build` is fast again on a site with drafts or members' pages: it copies only the files that changed into the folder to upload, instead of all of them on every build.
- A reader you left out of a newsletter stays left out if moss was still holding them back when you wrote it. Before, they could get the letter once they were released.
- Subscribers says which addresses of an import were not added, and why. Before, such a reader was shown as waiting, and the line that names them did not appear.
- A form's inbox and a map layer's source folder stay out of the published site when their capitals on disk differ from the ones in `.moss/config.toml`. Before, their pages were published. If such pages are already online, they stay there until you accept their removal at the next publish.
- Keep the last paragraph in view when editing a page with a long list of child pages below it.
- When a page in a form's inbox is already online, moss says so and gives both ways out: publish to take it offline, or move it out of the inbox to keep it public. A refused publish that lists several kinds of change now names `--accept-removals` once, for everything listed.
- A dialog no longer opens with a blue line under its title.
- Saving a page on a site with many pictures updates the preview sooner: moss no longer searches all the site's pictures again for every page to find its cover.
- A linked page that never answers no longer holds up every `moss build` by ten seconds. After one timeout, builds go on without its preview for an hour; publishing still asks for it.
- `moss build` no longer reads every finished video again when none of them changed, so a small edit on a site with many videos builds faster.
- When two video files in a folder are identical, each one's page gets the current video. Before, the second could keep an older version if two builds overlapped.
- A plugin setting you have not set now shows its default in the plugin's settings tab instead of appearing blank or switched off.
- A tag or author that only drafts name no longer appears on the published site. Before, it got a public page of its own and was named in the tag or author list, the sitemap, `llms.txt` and the site's search; the draft's own title and text were never published. The next publish removes those pages. A draft with `tag_page:` or `author_page:` stands for its tag or author once it is published; until then the generated page stays.
- After a save, the line that opens the publish panel stays for the same two and a half seconds every time. Before, it could vanish almost at once.
- When a redirect, or a folder's answer about previous and next links, doesn't go through in the check before publishing, the dialog now says so. Before, the buttons came back with no word.
- A private `<!-- comment -->` below a list no longer appears in the published copy of a page's source when a code block in the list is left open. The same goes for one left open in a definition or a block of HTML. If your site publishes its source, publish it again to replace the copy that is online.
- moss started through a link to it, such as `/usr/local/bin/moss`, finds its data files again. In 0.15.35 the Mac app started this way left out equations, diagrams and maps, and publishing was refused.
- A folder that holds only drafts no longer gets a page of its own on the published site, so its name stays private until one of them is published. The next publish removes such a page. A folder that also lists a published page, or a page cross-listed with `also_in:`, keeps its page. In the preview, the address of a folder with no published page now says so instead of showing 404.
- When you replace a picture with one that is also somewhere else in the folder, the page now shows the new picture. Before, it could keep the old one. A site already published that way is corrected the next time you build and publish it.
- A link you follow in the preview just as moss refreshes the page now opens. Before, the preview could stay on the page you were leaving.
- Edit paragraph in the preview's menu now finds the paragraph in most cases after you add lines above it. It can still put the cursor on the wrong line now and then.
- When a second preview takes a folder and gives it back, the first one shows every save again. Before, saves made after that did not appear.
- `moss publish --prebuilt` stops before it sends anything when the site online has letters, mailing lists or members' pages, and names them. Before, publishing a ready-made folder took them off the site without saying so. Publish from the site's sources instead.
- A channel stays shown as signed in from the first sign-in on, even before its network says whose account it is. A posted copy tied to a known account waits until moss knows it is the same one, and Check asks.
- Importing from Ghost 6 now brings over every member of a site with more than 100. Before, the import stopped and said the reader list was incomplete. A member or comment added or deleted while Ghost is being read no longer makes the import miss or double another one.
- A Ghost import with **Public site only** ends by saying that the readers were not imported, and how to bring them.

### New

- Each markdown copy of a page opens with your site's menu and language links, so a reader of the copies can get around the site.
- A list that a page cuts short now ends, in its markdown copy too, with the link to the full list.
- An embedded web page has a readable name in a markdown copy: the embed's caption or the page's title, not the file name.
- A site hosted on moss is set up for booking the first time you save its hours.
- Change your booking hours or time zone, or switch booking on or off, and it is live as soon as you save, with no publish. The booking tab says when a change is live, waiting or not accepted, and asks which to keep when another computer changed them too or your site already shows other hours.

### Changed

- Choose which form answers can become page text. List their field IDs in `publish_fields` under `[forms.<name>]` in `.moss/config.toml`. Every other answer stays in the private archive. A form without the list no longer creates inbox pages. In 0.15.35 and 0.15.36 each new entry became an inbox page with every answer except those in email and phone fields. Such pages keep their answers after the update, so remove private ones before you move a page out of the inbox. Update moss on every computer that publishes the site. `title` now takes a field ID, not a question's wording.
- On a phone the foot of a page shows moss's mark alone, without the name under it or the empty line that held it. On a computer the name still appears when you point at the mark or reach it with the keyboard.

## [0.15.36] - 2026-12-25

### Fixed

- Links and embeds work again on sites where several pages share a name, such as the same page in several languages. 0.15.35 left them blank. Each one now leads to the nearest page of that name, in the same language where there is one. If links are missing on a site you published with 0.15.35, publish it once more.
- When a page does not settle which of several same-named notes is meant, the build and the editor say which one is shown and how to choose another.
- A `[[/address/]]` link to an address a page sets with `url:` works again.
- A link or embed whose folder is out of date works again. `[[Old/Plan]]` shows the page when it has moved to another folder. If several pages have the name, moss shows the nearest one. The build and the editor name the page shown and any others.
- moss asks for updates at a new address, so that a later version can reach every older one. moss 0.15.32 and older cannot install 0.15.36 by themselves; the version after it can.

## [0.15.35] - 2026-12-22

### New

- View subscribers imported from Ghost in Settings before setting up Email Newsletter. The list stays private on this computer.
- Download a smaller Mac installer for Apple Silicon or Intel. The universal installer still works on both.
- Declare page properties under `[properties]` and share a named type across roles with `[types]`. Existing folders still build. Preview an optional configuration update with `moss migrate . --properties`.
- Group a card listing by a property with `![[Projects/|group:stage]]` or `children_group: stage`. A choice uses its display label. Grouping creates no additional pages.
- Each listed page is also published as plain markdown, `index.md` beside its `index.html` and named in the page's head, so a markdown browser can show your text. On by default when the site allows search engines and AI answers; `markdown = false` under `[site]` turns it off. Drafts, unlisted pages and pages out of search have no copy, and a members-only page's copy holds its public part alone.
- A name-list field can list its allowed values with `of` under `[fields.<name>]`, as a choice does. The editor offers them in a menu by their labels, the kind's root page lists them in that order, each value's page is named by its label, and a misspelt value warns, naming the file and the allowed values.
- A page for a list that is waiting for its sign-in link reloads by itself when the link is opened in another tab of the same browser, and shows the whole page.
- A picture can mark the area every frame keeps in view: `![[eagles.jpg|focus:30%,10%,40%,50%]]` gives its left edge, top edge, width and height. A hero, a listing card and a grid cell each place it for their own shape, on a desktop and on a phone. `|whole` says the same as `|contain`.
- `moss guide <topic> --list` prints that topic's headings with their word counts, for a short topic as for a long one, instead of failing.
- When the server is holding new accounts for the day, the screen waiting for your sign-in link says that new accounts are limited today, and so does `moss` on the command line.
- A hero's picture is written like any other picture: the editor's Hero row and picture picker put the embed on the first line of the block (`![](cover.jpg)`), so the picture gets the margin tile and popover every picture has, and the guide, the reference and `moss describe` lead with it. `image=cover.jpg` on the fence builds as before. A hero's picture also reads its settings inside the brackets, `![Two herons|focus:50%,72%](cover.jpg)`, as an ordinary picture does; settings after the path still win, and a word the brackets do not know stays in the alt text. One page changes: in a hero, `![Dock|cover](p.png)` now reads `cover` as a setting, where it used to be the picture's alt text `Dock|cover`.
- Publish or Try again on an article copy that is not posted yet makes a new draft in the network's editor; no draft outlives its run. When the person closes the page, moss asks the network once more for that draft: found published or scheduled it is recorded, still a draft with no press seen it goes back to due, and anything it cannot tell stays unconfirmed, reading "Not confirmed · check the network, then try again" with Try again.
- A plugin's `fetch(url, { method: 'POST', read: true })` says the call only asks, so moss still sends it from a copy whose page has been closed; a write that does not say so is refused as before.
- Publishing an article to a network is steadier: a picture that does not land says which step failed, a failed channel asks you to sign in before anything else and sends nothing from its icon, a failed icon turns green without opening a window and says why on hover, X's own answer to Publish settles its copy within a second, the panel offers "I published it" for the open editor, and a run in which something was posted always ends with the summary.
- The guide says where a folder's pictures and files go: in its own `assets/` subfolder, so the folder shows its pages.
- Buy or choose a domain before your first publish. moss saves the choice in your folder and connects it when you publish.
- After you sign in to Ghost, moss reads the public homepage and a public post for the navigation, colours and typography. Importing an export from disk skips this step.
- Imported themes use the reading column and article title sizes for phones and larger screens. A homepage can keep its recent posts in a grid independently of featured posts.
- A homepage cover shown together with a tagline can become a hero using the saved picture.
- Ghost imports bring over site logos, site and tag covers, photo galleries, audio, video and linked attachments in supported formats. The import report names attachments left on the old site. Semplice image marquees become scrolling galleries and complete rows keep their column proportions. Repeated pictures alone stay still.
- Split introductions keep their picture on the indicated side. Fluid portfolio homepages can use the full page width and separate heading sizes for phones and larger screens.
- Ghost database exports keep their publication times in ISO format. Empty image placeholders no longer embed their own page.
- Imported fonts prefer a supported web font when a stylesheet lists a legacy format first.
- Imported article titles keep their alignment, line height and letter spacing, including sizes that scale with the screen width. Responsive portfolio headings keep their letter spacing and can supply the heading font when the sampled article has no title.
- Theme import respects `!important` when a phone style overrides a later default.
- An imported article keeps its cover picture and caption when the header opens with a short introduction.

### Changed

- Horizontal article headings and image captions break across lines more evenly. Multiline captions have more space between lines, and supporting browsers try to keep a single word from ending up alone on the last line of an English paragraph.
- Large sites build their sitemap with one pass over the documents to look up page dates and exclusions.
- The menu a word in the path opens hangs from the line it stands on, with no gap, square on top. A folder of folders opens across the page's frame, its own page heading the columns over a rule and each folder's name in bold over its pages; a folder of pages opens with its rows' text under the word. The menu fits in the window and scrolls inside, opening at the top and scrolling only to show the current page; it fades in from the word, and not at all with reduced motion.
- Sites with `archival` lose the edition line at the update, without the usual year of notice.
- `[site] archival` is now `[site] publish_source`: it still publishes the site's source under `_moss/source/` at the same addresses, and `archival` keeps working with a note. Pages no longer show an edition line or a citation, and carry no `dcterms.modified` or `moss:edition` meta tags. The source README no longer names an edition. `moss migrate` rewrites the key. The published source now also leaves out pages out of search (by themselves or their folder), guests' pages, HTML comments and every front matter field no page shows, and a page's markdown copy ends with a link to its source file.
- A page directly in a term kind's folder is the page for the name in its title, with no `<field>_page:` line: with `[terms.people]`, `people/ada.md` titled Ada Example lists every page that credits Ada Example, and every mention links to it. A page in the folder that nobody credits stays a plain page. A claim on a page elsewhere still wins, and the build names both pages.
- On a site that already has such a page, the name's generated page (`/people/ada-example/`) now forwards to it.
- Post again, from the channel button or a receipt row, turns the page's channel back on as it readies the copy. Keep, on a copy waiting to be deleted, keeps the copy and leaves the channel off. A Remove copy whose page could not be saved no longer queues the deletion.
- The link-preview card moss draws for a page with no picture takes the site's own background, text and muted colours (`--moss-color-bg`, `--moss-color-text`, `--moss-color-muted` in the theme's `:root`) when the theme sets no `--moss-share-card-*` colour, so a themed site's previews no longer come out on moss's paper.
- A misspelt `[site]` key and a `[site]` value of the wrong kind are now build problems, counted and failing `--strict`: `publish_sourse = true` names `publish_source`, and `ai_answers = "yes"` says it takes true or false. A key near no setting, and a retired one, stay notes. `moss build --json` lists each problem the build printed under `problems`.
- Every build and publish from the command line names the folders ordered by hand whose pages don't link to the previous and next page, until the folder's home page says `series: true` (show the links) or `series: false` (go without them). Since 0.15.30 only the first build after an older moss said it, and a folder opened on a new computer never did. A new folder is named too, until it answers. The app asks before a publish, with Show links and No links for each folder, and Publish goes on without an answer.
- After a page edit, `moss build` checks for changed sources once when no process plugin can write to the site.
- When a source changes, `moss build` skips checking whether the previous output can be served unchanged.
- In the editor, a page whose site runs its own script now updates in place as you type, instead of reloading and flashing a page without the script's work. The page's script runs once more in a hidden copy and what changed is merged in, keeping the place you scrolled to and what you opened or typed on the page. A page the merge cannot keep whole (a script that listens for changes, a drawing the script made, a card with its own click handler that your edit adds) still reloads, and the log says which.
- Large sites read pages for search in parallel batches while preserving their order in the index.

### Removed

- `[site] author`, which only the citation read. `author:` under the home page's `cascade:` gives every page its author.
- The classes `moss-edition`, `moss-edition-line`, `moss-edition-rights`, `moss-cite`, `moss-cite-label` and `moss-cite-text`, with the edition line and the citation block they styled.

### Fixed

- Keep the loading screen visible while Ghost sign-in opens, even when the editor finishes loading in the background.
- The editor preview for an embedded folder now shows the pages that listing includes, in the same order as on the page.
- Back and Forward in the preview keep the editor on the same page after you open an image or page from the file tree.
- Clicking preview text moves the editor caret without covering the page with a label or border. Option-click (Alt-click on Windows and Linux) still shows the source and style.
- Ghost sign-in keeps the site address, public-only option and draggable divider when the page opens before the new site window finishes loading.
- If an embedded heading is missing, moss shows “Embed unavailable” instead of including the entire page.
- Reopening a site after an interrupted import no longer restores a subscriber list you deleted.
- When several files match an embed, the editor shows a document icon alongside the warning instead of marking the file as missing.
- Closing the file tree puts the page you have open in the path above the text, so Rename and Delete there act on that page and not on one opened before it.
- The question before a delete always names the page, also when other pages link to it.
- In the app, a tooltip whose words change while it is showing stays inside the window, instead of running off the edge.
- The folder `moss build` names holds only what every visitor may read, so it can be put on any host: members-only versions, letters to subscribers and drafts stay out of it. A site with none of these gets the same folder as before. If you uploaded a build by hand from a site with members-only pages, delete the folders `_gated` and `.moss-email` at the top of your site on your host. A script that copies a build folder by a path of its own should read `output` from `moss build --json`. Sites on mosspub.com are not affected.
- A site with `[site] archival = true` no longer publishes drafts, the welcome letter, private comments (`%%…%%` and `{>>…<<}`) and text marked as deleted (`{--…--}`) in its source copy (`_moss/source/`). If your site has this setting and had any of these, publish it again.
- `moss publish --prebuilt` given a folder that `moss build` made no longer puts the site's drafts online. If you published one this way, publish the site again without `--prebuilt`.
- A LinkedIn channel you turned on stays marked as on, with its pending dot, while the editor holding its draft is open after Publish.
- Opening a folder whose files are still in the cloud shows the waiting screen at once instead of the start screen: the window no longer waits on the plugin listing before it draws.
- A plugin whose manifest is still in the cloud is left as it is instead of being reinstalled over a newer copy.
- Send Logs builds its report without waiting on a config or key file still in the cloud, and says `unknown` for the environment until the config arrives.
- Support log streaming keeps its buffered warnings while the folder's config is unreadable for a moment, instead of switching off and dropping them.
- The publish receipt keeps the network’s answer and warns if moss couldn’t save it locally. Check that network before sending the same copy again.
- Sending an article into a network's editor no longer reports a draft as filled when the editor kept only part of it; the send stops and says the draft differs. An article whose opening paragraph comes back later in it is no longer refused as pasted twice.
- The subscribe form says "Try again later." when the site takes no sign-ups for now. It said "Something went wrong. Try again?", and trying again at once got the same answer.
- On a Mac, a publish pressed while moss is still making pictures it began with its window hidden no longer waits for them at the lowest priority the system has. On a busy Mac that could take many minutes. Pictures are now made at the same pace whether the window is hidden or shown, on a quarter of the cores until you publish.
- A site published to GitHub Pages or IPFS at a name inside a domain, such as `blog.example.com`, lists the records for that name. The app listed GitHub's records for the whole domain, and adding those would have pointed `example.com` itself at GitHub; it also never counted the name as connected.
- Publishing to another host tells that host about a domain you own. moss asked its own server to write the domain's records first; the server knows only domains bought through moss, so the domain step failed there and the host's plugin was never called. The domain counts as connected once its DNS has been read.
- The Domain box takes a name inside a domain, such as `blog.example.com`, for a site another host publishes, and offers to connect it. On moss hosting it says to type a whole domain, instead of a failed search.
- A picture only drafts show is no longer published: it stays in the preview and is left off the site with every resized copy of it. Marking a published page `draft: true` takes the pictures only it showed off the site at the next publish.
- An imported page whose headings carried the source site's empty permalink mark (a `#` link named "Permalink to this section") no longer gets those words in every heading.
- With `block_width` set, the date row keeps the reading column and its Aa button sits beside the date, instead of both being centred across the wide band; an open callout keeps the column too, as a folded one already did. The date row now also carries the class `moss-date-line`, and every callout `moss-callout`; `date-line` and `callout` stay.
- Publish is no longer grayed out when the only channel you turned on is signed out or failed last time. It asks you to sign in or try again.
- Try again on a website that failed to publish now publishes it. It did nothing.
- New page and From template create the page in the folder of the page you have open, so it gets that folder's fields. They used to offer the top folder.
- A field you clear in the editor and then set again goes back to its own line in the file, instead of to the end.
- Changing a field in the editor keeps the quotes its value was written in.
- One press of Undo, Redo, Insert, Show Embed, Zoom In, Zoom Out or Actual Size in the menu acts once. One Undo could take back several steps at once, and one Zoom In could jump to the largest size.
- In the app, menus, a field's popover, a block's options and the small box that asks for one line stay inside the window, also when their content grows while they are open. A menu with no room below its button opens above it instead of covering it.
- A link or date typed into a field in the editor that will not work now says so under the field, and the last good value stays. A link is saved when you finish with the field, not while you type it, and leaving the field with one that will not work shows what you typed in a message that stays until you close it. Before, the link was saved and its button disappeared from the page. A choice that is not in the list shows as itself in the menu, instead of as the empty row.
- On a site in three or more languages, a click on a language in the header opens that language. The last language's click area no longer covers the one before it.
- In the header, no button's click area overlaps another's: the contents button no longer reaches into the search button beside it.
- Importing a site that shows its emoji and symbols as small pictures, as WordPress does, brings them in as the characters themselves, not as full-size pictures or gaps.
- A site name in the header no longer breaks in the middle of a word on a phone. Where its longest word does not fit beside the languages and buttons, they move below the name.
- "From an existing site" takes a Ghost site's bare address: `example.com` that forwards to `www.example.com` and on to Ghost's own address was refused.
- A picture imported from a Ghost site is the full-size one, not a 1200-pixel copy.
- A sign-in page that takes longer than 12 seconds to load is no longer called empty. When no page arrives, the panel says that the page didn't load, or names the site it can't reach.
- The progress panel that opens when you hover the line under the address bar stays open while the pointer rests on it. It closed after a moment, and a click meant for it went to the page behind.
- Words typed in the editor while a save is still running are kept when you then open a page that has no source file. Before, they could be lost.
- Tab reaches each property above the page in the editor, and Enter or Space opens it. Before, Tab skipped them, so they could not be opened without a mouse.
- On a page limited to an email list, a signed-in subscriber who is not on the list is told so and can sign in with another email, instead of seeing "Subscribed" where the sign-in box was.
- A comment in a page's opening paragraph, the members-only marker included, no longer prints on its card in a listing.
- The live preview no longer reloads while you type in a site whose theme script is only a comment, and a picture or stylesheet that changed under its address is fetched again in place instead of reloading the page. A reload that is still needed says why in the log.
- Scrolling to the end of a long page no longer leaves the editor empty when the file tree takes part of the window.
- A click on the file tree's root crumb is no longer lost when the editor's panel changes width while the button is down.
- On a touch screen at the smallest text size, a tap just above the lower edge of a picture's tile in the margin opened the next picture's popover. A line with a tile is now at least as tall as the tile.
- With the editor open beside a narrow preview, the address bar no longer covers the Plugins off button or the STAGING and LOCAL badge: it narrows to clear them.
- When everything you turned on is already published, the grayed-out Publish button says "Nothing to publish". It said no channel was selected.
- After a publish to moss hosting, moss says your site is live only when every page the publish changed shows its new version at its public address. When moss cannot see the new version of a changed page yet, it says so.
- Opening a footnote no longer makes the page briefly grow longer.
- Pressing Send on a letter another computer has already sent says it was sent earlier, and to how many people, instead of showing an internal error. If the other computer is still sending it, the app follows that send.
- Importing a Ghost export a second time keeps one file per page when the export names no site address, which Ghost's own export does not. Each post is found again by its id and each tag page by its tag, so a page you moved or renamed is still recognised, and no extra `import-invalid.md` home page is written. A page of your own for one of the export's tags is used as that tag's page and left exactly as you wrote it.
- A home page named for its language, such as `index.fr.md`, is published at that language's address (`/fr/`) in every language moss recognizes. Before, only English, German and Chinese worked, and a French home got `/index-2/` with a warning that two files publish to the same address. The same goes for a page with `lang: fr` whose `url:` another page also has: it moves from `/about-2/` to `/fr/about/`. If your site was published with such a numbered address (moss 0.15.20 or earlier; later versions refused to publish it), the old address forwards to the new one.
- After you scroll the preview yourself, typing, pressing Return, deleting or undoing in the editor no longer pulls the preview back to the line you are editing. Your place holds, through the save, the rebuild and a reload, until you click in the text, scroll the editor, move the caret or open another page.
- On case-sensitive disks, importing a website keeps your existing page and numbers the incoming page when their filenames differ only in case or Unicode normalization.
- Select All in the editor (⌘A, or Edit > Select All) takes the whole page on a long page, wherever the caret is and however it is scrolled, so cutting, copying or typing after it acts on everything instead of the part on screen. A list or a CSV file is taken whole for copying too, in its table as in its text.
- Nav settings opens the linked page and shows its navigation checkbox. Revealing a file in the tree keeps pending edits with the document they came from.
- If a move to Trash stops partway through a selection, the file tree refreshes and the message tells you which item failed, how many moved and how many were left to try.
- Cleanup leaves unrelated files alone when the retired builds folder is a symbolic link.
- Importing a home page keeps hand-picked groups of posts under their headings and lists the latest posts where the feed appeared. Short posts keep their own text even when the related posts below them are longer.
- In the editor, clicking a folder in the collapsed breadcrumb shows only that folder’s contents. Tree lines stay aligned when you resize the panel and stop when a folder’s only file already appears beside its name.
- The editor and preview use the same note for a wikilink or embed. Paths starting with `./`, `../` or `/` point to one location. A name like `[[Status]]` or `![[Team/Status]]` must match just one note. If several match, the editor lists them and the preview leaves the reference unresolved.
- Hovering over a site no longer covers other sites with the full folder path.
- Opening the editor and moving the pointer over the preview leave the page clear. Hold Option (Alt on Windows and Linux) while hovering to see the source file.
- The preview now shows the imported homepage even when another build briefly serves the empty starter page.
- Signed-in Ghost imports show locally saved readers in Subscribers. Readers awaiting sync and readers whose newsletter is unclear stay out of newsletter recipient counts.
- Ghost imports show the current step, elapsed time and a Stop button while downloading and saving pages. The preview refreshes when local pages are ready and again after the design is applied.
- When you paste a website address, Continue opens the folder picker directly unless the site or sign-in address changes.
- If the Ghost sign-in page never arrives, the import panel shows Retry and keeps Public site only available.
- Adding or removing blank lines keeps the preview aligned with the source, including embedded paragraphs.
- Clicking or editing a line briefly highlights its block in the preview. Clicking the block highlights the source. Hold Option or Alt to inspect labels.
- Choosing Edit paragraph selects the same words in the editor when they match a continuous stretch of source text.
- Restoring a version stops before overwriting or removing files whose current contents cannot be recovered from history. Saving a copy leaves earlier copies untouched.

## [0.15.34] - 2026-12-13

### New

- A page can be for some readers only: `access: everyone`, `subscribers` or the name of a list of email addresses you keep in `.moss/lists/<name>.csv` (an `email` column; the file is never published). Someone not on the list sees the page's public part and a sign-in box, and a form on such a page can be sent only by the people it admits. `members:` still works as before.
- A domain bought through moss asks, in its Domain row, for the email confirmation the registrar needs, with the date the domain would pause and a Send again link, until the buyer confirms.
- The Linux command-line program is a static build, so `moss` runs on any Linux, including Ubuntu 22.04 and 24.04 and Alpine. It used to need a very recent system library and failed on older systems.
- A `.md` file that `[build] passthrough` names is published as the file itself, byte for byte, and is not a page: it appears in no navigation, listing, sitemap, search or `llms.txt`. Markdown inside a passthrough folder is still drawn as pages.
- In the editor, the + list offers the fields your site declares under `[fields.<name>]` and no longer calls them unknown. A `choice` is a menu: it lists its labels from `of`, in the language moss is set to, and writes the value. A field declared `in` some folders is offered only on the pages in them, and the editor calls a field by its `label`.
- In the editor, a colour in theme CSS has a swatch: click it to pick another, and the value keeps the way you wrote it (hex, `rgb()`, `hsl()`, `oklch()`). A text colour under 4.5:1 against its own background gets a small contrast mark.
- Under a theme token's line (`--accent: ...`) the editor shows a control for the value: a colour picker, a button for each font stack the file declares, a slider over a scale of `--space-1`, `--space-2` or `--text-sm`, `--text-lg` steps, or a value field. The preview restyles while you drag, and releasing writes one change that one undo takes back.
- With the caret on a theme token's line, the preview outlines every element on the page that token styles and labels it with the token, its line and how many elements it reaches.
- While the editor is open, hovering over the preview names the element's source line and a click puts the cursor there. Alt-click picks a link or a control, which a plain click leaves alone, and Alt with the arrow keys steps through the elements around the pick.
- `[site] series_position = false` leaves out the "2 of 4" line under a series page's previous and next links, for a site read in any order, such as documentation.
- A series folder with `children_depth: all` now runs through its subfolders: the last page of one group leads to the first of the next, and a subfolder with its own `series:` keeps its pages.
- A link written `[Search every document](#search)` opens the site's search, unless the page has an element with the id `search`, which the link still scrolls to.
- The not-found page carries `data-page="404"` on its body, beside `home` on the front page, so a theme can style it without a class in `404.md`.
- `moss provider connect` ends with what the switch did with the records: the newsletter line says how many subscribers the service has, and what stays only in the folder is counted from it (page views, bookings, comments, form entries), as "Your 2,310 past visits stay in your folder; GoatCounter counts from today." `--json` adds `carried` and `kept`.
- `moss plugin update <id> [<folder>]` takes the newer version the plugin catalog offers for a plugin already in the site, as the app's update button does, and keeps the files the plugin wrote beside its code. It also replaces a copy this moss no longer runs. `moss plugin install` on a folder that already has the plugin keeps that copy and says so, with its version, the newer published one if there is one, and the `moss plugin update` line that takes it; it used to print "Installed" and change nothing.
- `moss import` takes a table: a CSV or TSV file, or a spreadsheet's CSV export address, becomes one page per row, with the title from the first column (or `--title`) and every other column as a field, typed where the site declares it. Importing the edited table again updates each page in place by `--key` and keeps its text.
- In the editor, the + search offers New setting “name” for a name that matches no field. Pick its kind (text, number, date, link or page) and Add: moss declares the field in `.moss/config.toml` with `place = "facts"`, so its value shows in the page's facts, and opens it on the page.
- A theme's nested rules (`.card { & h2 { … } }`) are read like any other by the build's theme checks and by `moss doctor --surface`; they were skipped.
- A theme rule that styles a block by where it sits among the page's blocks, so that moving a section changes how it looks, is reported. The build warns where the selector alone shows it, such as `article.container > p:first-of-type { font-size: 2rem }`, and `moss doctor --surface` matches the rest against the built pages, with each rule's line. A rule that sets only the space or the line between two blocks (`p + p { margin-block-start: … }`) is not reported. The build's warning adds to the problem count, so `moss build --strict` fails on such a theme.
- `sharing_cards = false` under `[site]` turns sharing cards off: moss draws none, a page shares its own picture whatever its shape, and a page with no picture names none. The next publish removes the cards already online, so a link shared earlier can lose its preview picture. On by default.
- A plugin's settings are drawn with controls for what they hold: a time zone and a currency chosen from a list, opening hours as times, a price in its currency's own decimals, suggested numbers, and services listed by name, closed, in an order you set, with their ids made by moss. Every plugin gets them; a manifest names them with `format`, `suggest`, `summary`, `key_from`, `order_in`, `names_in` and `fold` (see the plugin guide).
- A folder of hand-made pages, each with its own `index.html`, is listed like any other: each page is a row in the folder above it, with the title, description and picture from the page's head and the date from its folder's name. `listed: false` in an `index.md` beside a page leaves it out.
- A code block has a Copy button, and so does a line of code in a paragraph of its own, which is now drawn as a block line. It copies the source text exactly. A theme that already draws its own copy button shows two: delete the theme's, or hide moss's with `.moss-copy { display: none }`.
- With `floating_nav = true`, pressing a folder's word in a page's path opens the folder: its own page, then its listing in the listing's order, with the current page marked. It works in the header and in the bar that comes back on scroll-up. Cmd-click and middle click still open the folder's page.
- `children_count` under `[site]` in `.moss/config.toml` says once what every listing's folder cards count in, and the term cards of a kind that sets no `count` (`children_count = "{n} entry|{n} entries"`, a table of text per language, or `false`). A listing page's own `children_count:` still wins. The editor's preview counts in it too.
- The editor no longer offers a setting the last build would not read on the page, and shows one the page sets that changed nothing there dimmed, with its delete action. The build records each such setting in the page's inventory row as `unread`; `children_count` counts as read only where a listing on the page counted a card in it.
- `moss doctor --simplify` names what a site could drop: a setting a page or the config sets that changed nothing in the build, a key every page of a folder sets to one value (write it once under `cascade:` in the folder home), one card count wording written in several places (write it once as `children_count` under `[site]`), and a `[site]` key or `[terms.<kind>]` flag equal to its default. Each finding is one line naming the file and what to delete or move.
- A channel plugin can say how its network's editor shows that an article is published or scheduled (`signals` in its `syndication` block, proven by a `recordings.json` beside the manifest), so moss leaves an article alone that was published since it filled the draft. Where it can also show the author's press of Publish, moss records the copy with its address, or as scheduled, and opens the next channel's editor.
- `moss site sign-in` signs a folder in to moss for subscribers, visits and forms, wherever the site is published, and uploads nothing. Having a moss site id no longer makes moss the host: a folder with no host set goes to moss once it has been published there.
- A theme sets the colour behind pictures that do not fill their box with one token, `--moss-picture-ground`: card covers fitted with `contain`, empty cover slots and collage pictures shown whole all sit on it. It is the surface colour unless set.
- A folder listing takes `dates:none`: its cards stay in date order but show no date, in the `summary`, `lead`, `grid` and `list` styles, so `![[reading/|style:summary,sort:date,dates:none]]` lists the newest first with no date under each title. A card's kicker stays, without the year it would otherwise carry, and year headings are left out unless `group:year` asks for them.
- A listing embed can count and chart the pages it holds. `style:count` is the number alone, as text in its sentence; `style:bars` draws one bar per group of a term kind's root or a folder of subfolders, and `by:<field>` splits each bar by that field's values. `count:<kind>` counts each group's namesake term in another kind, so regions whose pages claim where an organisation sits can chart where it works. `where:<field>=<value>` keeps only the pages whose field holds the value, in any listing style. A term kind's `sort = [...]` gives its names an order, which its root, its bars and a `by:` naming its field follow. Edit a page and the next build redraws every number and bar that counts it.
- A folder listing names the folder it lists on its cards wrapper, `data-list-folder="/reading/"` (the form `body[data-path]` takes), on every page that draws or embeds it, so a theme styles the reading list wherever it appears with `.moss-cards[data-list-folder="/reading/"]`. A hand-picked `:::grid` carries none.
- A theme's script can run moss's bot check with `mossTheme.botCheck(url)`, so a form the theme writes itself needs no copy of it. The check opens over a modal dialog, where it used to open under it.
- A `url` field declared with `card = true` and a `text` (`text = "Apply"`) is drawn on every listing card as a link labelled with that text, beside the title link, as an event's Tickets link is. A value that is not an http or https address stays plain text. `until = "<date field>"` shows the link through that day and drops it from the first build after it; a page without that date keeps its link, and `until` on any other field is a build warning.
- A `/` typed on an empty line, the + in the margin and the insert shortcut open one menu that starts on at most seven rows: the ones for where the caret is (a grid's cell, a button group's button, a folder page's own listing), then Picture or file, Page or folder, List, Callout, Grid and Buttons. Typing filters it across everything moss can insert, and the highlighted row shows the text it writes. What you type after the `/` stays out of the file, the preview and undo until a row is chosen; leaving it keeps your words as text. On a narrow screen the menu is a sheet above the keyboard. The columns block is called Grid, and searching Columns still finds it. A typed `:::` works the same way: choosing a block writes its opening and closing lines at once, a bare `:::` followed by Enter stays text, and Escape drops the colons and keeps your words.
- In the editor, create a page for the open page: it lands beside the page when that is its folder's own page, and otherwise inside a folder named for the page, which the page moves into with its address and the links to it kept.
- A page, folder, table or notebook dragged into a page is written as `![[…]]`, which brings its content in. Pictures, video and audio keep `![](…)`.
- `moss guide <topic>` lists the topic's sections with their word counts, `moss guide <topic> "<heading>"` prints one section, `--find <word>` searches the headings and text, and `--full` prints the whole topic.
- `moss plugin check <dir>` says whether this moss loads a plugin, and refuses what loading refuses: a version floor above this moss, a manifest it cannot read, a built-in host's name or a missing entry.
- A listing takes `style:poster`: a grid of cards with each card's words laid over its cover, on `--moss-poster-scrim` in `--moss-poster-ink`. A card with no cover, or with a quote cover, stays a plain grid card.
- The site script sets `--moss-hero-image` on `<html>` to the picture the hero loaded, so a theme that paints the hero again as the page's ground does not download it twice. A video hero or a page without a hero sets none.
- `MOSS_IDENTITY_DIR` gives a folder its sign-in key from outside it, so a folder other people write in can publish without holding the key. moss only reads it there: when it holds no key, a publish or sign-in is refused with the path named, and no key is made.
- `moss doctor --surface` names a theme rule on a card that reaches only some of its cards because it also names what the card sits in, with how many it reaches and the first page it misses.
- Every card says its shape wherever moss draws it: `data-shape="grid"`, `"list"` or `"minimal"` on `.moss-card`, in a folder's listing, a folder embedded in a page, a `:::grid` and a link card alike. A theme rule on `.moss-card[data-shape=list] .moss-card-title` styles that part on every page. A tile's text part is `.moss-card-body`, as a row's is; `.moss-card-content` still works. A theme rule on a bare `.moss-card-body` now reaches tiles too; add `[data-shape=list]` to the card to keep it on rows.
- A theme sets the space between the header's links with `--moss-nav-link-gap` on `:root`, and the logo's spacer follows it.
- `:::grid {summary}` draws the pages you pick as the rows of a summary listing, as a folder listing's summary style does, with no class to write.
- A folder other people write in can be part of a site: name a shared cloud folder under `[build] guest` in `.moss/config.toml`, and each markdown page in it is built as its name, its text and its web links, whatever its file holds: markup, pictures, front matter and any link that is not http or https show as typed, and nothing in it runs or changes the site. Only the folders named are read, so a subfolder a visitor makes publishes nothing until you name it too. A guest folder inside no other has its page while nobody has written there yet, so a link to it keeps working. `[build] plain` builds a folder you sort yourself as text, links and pictures. The file name is a guest page's title, and the one link in it is where its card leads. Guest pages are in the site's lists and search and never in search engines; move one to a plain folder to have it found. A publish is refused while a folder named there is missing, except one inside a guest folder, which a visitor could delete. The guide's "A folder other people write in" has the rules.
- In the editor, an embed has one popover. Press its tile in the margin, hold Cmd and hover over its line, press Shift-Cmd-Y, or choose Edit › Show Embed to open it at the caret. A page or folder embed shows what the page includes, as built. A PDF, HTML page, app, external page or 3D model has the width handle in it, and one undo takes a width change back. On a narrow screen the popover is a sheet. It replaces the embed's hover card.
- In the editor, the `!` of an embed on its own line is a small tile in the margin, a thumbnail of the picture or an icon for the kind of embed. Backspace at the start of an embed's text turns it into a link (`![[a|60%]]` becomes `[[a]]`), keeping your label, and one undo takes it back. A press on a `:::` line selects the whole block, and a `+++` inside a block is one object in the margin that the caret steps over. A finger holds a grip before it drags, so a swipe that starts on one still scrolls the page.
- In the app, a ready-made site to start from is a starter folder; "template" means only a page to start new pages from. The column of channels beside the preview has a name for screen readers: channel bar.
- A domain you own, connected in the app, is set up the whole way, as `moss domain link` does it: `example.com` and `www.example.com` are both connected, the records to add show right after Connect, and "Finish setting up acceleration" starts it or says that it could not. Typing a domain somebody has registered in the Domain box offers "Connect example.com" as the first row, and the panel under the box names the records it has not found yet. The app used to connect only the bare name, and that link did nothing. A connection that fails leaves the site's address as it was.
- A channel's mark in the publish rail says whether the next publish sends there: green goes out, a check on a gray logo is already out, and amber with "!" waits for you. A gray or amber channel answers a click with the choices that fit: open the post, post it again, try again, sign in or leave it out, and a copy that failed says why. Only green channels are sent, so pressing Publish again no longer posts an article twice. With the website already up to date, a send to channels alone no longer rebuilds or pushes the site. The button says when the published version goes because the website is left out, and the Publishing tab in Settings shows the same check once the site is live.
- Settings › Forms lists the answers a request form has collected, as well as the email-list forms; request-form answers used to reach you only as files in the folder.
- After a Ghost import, readers who were still being emailed but could not be added are counted in a notice that opens Settings at Subscribers, where you can add them or discard them.
- The documentation's How moss works page plays a live moss window, and the editor you try in the docs is the app's editor. The Chinese documentation is rewritten page by page from the English.
- With `[build] header = "none"`, the home page no longer draws a bar that holds only the site's name: it keeps the controls alone, and a theme need not hide the bar by hand.
- `moss new <folder> --template <id>` works with a template saved from a folder's home page: it makes a folder named after the title with the page inside, as the app does, where it used to refuse.
- A picture takes a size in pixels, written as Obsidian writes it, after the last `|`: `![Partner|120](logo.svg)` or `![[logo.svg|200x150]]`. The picture shows at that width (and height), and the number no longer turns up as its alt or caption: a page that wrote `![[logo.svg|Partner|120]]` showed the caption "Partner|120" and now shows the picture 120 pixels wide with "Partner" as its alt. A paragraph of pictures that all carry a size, each on its own line or inside a link, stays a row at those sizes instead of becoming a gallery, so a row of partner logos is plain markdown; a percent (`|30%`) counts as a size in such a paragraph, and a theme sets a common height with `p[data-pictures="sized"] img`. Such pictures do not open the full-screen viewer. A number of 1000 or more is read as a width and named in the build notes.
- `sections: true` (in a page's frontmatter, a folder's `cascade:` or under `[site]`) wraps each `##` heading of a page and what follows it, up to the next, in a `<section class="moss-section">` as wide as the window, with its text in the page's column; what comes before the first heading is a section of its own. A theme paints alternate sections with `.moss-section:nth-child(even of .moss-section)`, and the pages stay plain Markdown. Margin notes stay in the margin, and the endnotes and listings stay after the last section.
- `block_width` (same three places) sets the width a page's top-level grids and fenced-div bands take when they carry no width word: `body`, `wide`, `page` or `screen`. The text column and its margin notes stay as they are, and the pictures in a widened block are fetched for its width. `content_width: screen` is now shorthand for `content_width: full` with `block_width: screen` and builds as before.
- A callout title written as a heading (`> [!faq]- ### What is it?`) is that heading: it shows inside the callout's summary in the callout's own type size, takes an id from the page's heading ids like any other heading, and is listed in the page's contents.
- In the app, the publish check's "old link has no redirect" row for a moved page has a Redirect button. It writes the `[redirects]` line moss proposes (one per folder moved together, one per other move), rebuilds, and the publish carries on once nothing is left. Before, the only ways out were Cancel and Publish anyway.
- A theme can give a page's running text a face of its own with `--moss-font-reading`, for example a serif text under a sans interface. The date line, byline, cards, buttons, forms and a stream's rows keep the body face; a page drawn whole in a stream reads in the reading face. `moss import` sets it when a site sets its article text in a face apart from the rest, as Ghost's Casper theme does. Unset, everything keeps the face the theme gives the page.
- `moss guide --find <word>` prints the sentences that matched (up to three, then a count) under each matching heading, so a paragraph can be read without opening the whole section; it listed the headings alone. `moss guide <topic> --find <word>` searches one topic.
- `nav_cta: true` on a page in the nav bar draws its link as a button, for a call to action such as "Donate" or "Get involved", in the phone menu too. The link carries `data-nav-cta`, so a theme restyles it with `.nav-links a[data-nav-cta]` instead of matching the page's address, which broke when the address changed.
- `children_style: masonry` (or `style:masonry` in a folder embed) packs a grid's cards into columns at their own heights, each picture cover at its own shape, for testimonials or pictures of mixed shapes. Browsers with CSS grid lanes draw it (Safari 26.4 and later); the others show the plain grid in the same order. The listing carries `data-masonry` beside `data-layout="grid"`.
- An embed of a folder that names no style (`![[voices/]]`) draws it in the `children_style` the folder's home page declares, as it already took that page's sort. The embed's own `style:` still wins.
- `moss doctor --templates` (and bare `moss doctor`) names a folder with three or more dated pages that no template's `_template_folder` names, so the next page of that kind starts from a template. Where a template names no folder, the note names it and says to add the folder to it. It is information: the exit code stays 0, as with `--math`, and `--json` prints it under `templates`.
- `date_style = "written-day"` under `[site]` keeps a full date's day on cards and listing rows ("Dec 3, 2026" where they showed "Dec 2026"), in the form the page's own date line uses, so a site no longer needs a theme script to rewrite them. A month or a year date shows as before, and `datetime` attributes and feeds do not change. `written`, the default, builds as before; an unknown value warns and builds as `written`.
- A theme can keep moss's phone menu up to its own breakpoint with one line in its own media query, `@media (max-width: 48rem) { :root { --moss-nav-menu: sheet; } }`, instead of copying the menu's styles. The menu button, the sheet, and the closed links leaving the tab order all follow. Browsers without CSS style queries (Firefox before 151, Safari before 18) keep the links in the header row.
- `card = "kicker"` on a declared field draws its value as the first child of a grid or summary card's title, inside `.moss-card-kicker`, as a line above the title; a theme sets it in the title's first line with `.moss-card-title > .moss-card-kicker { display: inline; }`. `card = true` still draws it in the meta. The kicker comes before the title link, so the link and the card's name stay the title alone.
- `::: {center}` centres a section's words and leaves its width alone; a width word beside it (`::: {wide center}`) still sets the width.
- In the app's editor, a press on a block's `:::` opens its options as one-press choices: columns, widths, a scrolling row and the rest, so none has to be typed. The quote menu names the callout kinds. `moss describe --json` lists the choices each option takes (`range`, `values`, and `group` for words where the last one written wins).
- `floating_nav = true` brings the header back as one row on any scroll up, in place of the separate floating bar: the same element, so the page never moves and search, the menu, the path and the contents button keep working across the change. It now works on every page with a header, a site with a plain menu included, and pages whose sections are worth listing get the contents ruler or the contents button. `header_scroll = "hide"` is read as `floating_nav = true`, and `moss migrate` rewrites it; such a site now also gets the contents ruler, the contents button and the menus in its path, and without JavaScript its header scrolls away with the page instead of staying. For theme authors: the row's frame is in a cascade layer after `themes`, so a theme's normal header rules give way in the row and `!important` keeps them.
- For theme authors: the floating nav island is gone, and with it `.moss-nav-island`, `-bar`, `-trail`, `-current`, `-more` and `-actions`, its `data-shown`, `data-header`, `data-ruler` and `levels` menu values, and the `--moss-nav-island-*` properties (`--moss-nav-island-controls` and `-controls-guess` are now `--moss-nav-controls` and `--moss-nav-controls-guess`). Style `header` and `.main-nav`, which become the returning row; `header[data-row]` marks it. The contents button, its panel and the reading line keep their `moss-nav-island-` names. The build warns about a theme rule that names a removed one.
- `moss import` of a website takes a post's body from the author's own markdown when the site's RSS feed carries it in `source:markdown` (as micro.blog and scripting.com feeds do), instead of converting the page's HTML. Pictures, links and embedded videos in it are handled as in an imported page, and a script or an event handler in its HTML is dropped. A feed usually lists only recent posts; every other page still comes from its HTML.
- Settings shows your host's public page in a Provider row under Host: moss hosting's own, or the page a hosting plugin names.

### Changed

- The app calls its hosting "moss hosting" everywhere, where some places said "seta". When a trial ends, Settings and a refused publish both say "Your moss hosting trial has ended."
- A page with `comments: true` on a site with no `[services.comments]` section is now a counted build problem naming the page and the missing section, where the build said nothing and the page showed no comments.
- `moss doctor --surface` reports a valued `[data-section="work"]` selector as keyed to an address, since it stops matching when the folder is renamed; a bare `[data-section]` stays clean.
- Pressing the number beside a cited footnote returns to its first reference in the text, both in the endnote list at the foot of the page and in the lifted sheet on narrow screens (where the sheet stays open). The `↩` return link stays beside every cited note; uncited notes keep a non-link number, and a note starting with a block other than a paragraph (such as a list or code block) now also gets its number.
- A bare `:::` line with nothing left to close shows as written. Right under a paragraph it used to turn that paragraph into a definition list holding `::`. `moss migrate --apply` deletes each such line, and the build's warning about it says so.
- The Analytics switch is gone from a site's settings. A site hosted on mosspub.com is counted and shows its numbers under Analytics; a site published elsewhere is not counted unless it sets its own `script` or a provider plugin under `[services.analytics]`. The switch never stopped the counting. An `enabled` line left under `[services.analytics]` does nothing, and a site published elsewhere with `enabled = true` there no longer fails to load its settings. Where a `script` sits beside `enabled = false`, the build notes that the script still runs.
- In a site's settings, "Share and copy" is now "Quote cards": readers select a passage to copy it or share it as a picture. The `selection_tools` key is unchanged.
- In a site's settings, the folder for "In one site-wide folder" under Asset path is chosen in the folder dialog instead of typed. A folder outside the site is refused.
- A site's feeds (`rss.xml`, `feed.xml`, `feed.json`) list the newest 20 articles instead of every article, so a feed stays small for its subscribers, and editing an older article no longer sends the feeds again when you publish.
- `moss doctor --surface` reports every classed div, even one on a single page, and exits 1 for it; it used to report a class only when three or more pages carried it. A script that runs it on a site with such a class now fails until the class is replaced with markdown. `--all` is still accepted and changes nothing.
- A page with no `description:` or `byline:` shows the opening of its body on every card: a `[[page]]` alone in a `:::grid` cell, a grid listing and the folder embed, as list and summary listings already did.
- A page's place among its siblings is now `order:` (`order: 2`), and a folder sorted by hand is `sort: order`; a term kind's place in the nav is `order = 2`. `weight:` and `sort: weight` keep working the same way, and the first build names the pages that still use them. `moss migrate --apply` rewrites them, and moves an `order:` list, the older spelling of `sort:`, to `sort:`. Where a page has both `order:` and `weight:`, `order:` wins.
- A folder ordered by `order:` or by a typed list (`sort: [first, second]`) no longer links its pages to the previous and next one. Add `series: true` to the folder's home page to keep the links, or run `moss migrate --apply`, which adds it to each such folder; the first build after an older moss names them.
- Opening a folder that holds exactly one site opens that site, and a note in its window says which folder it is inside. A drive, the home folder, Desktop, Documents, Downloads, a whole disk, a folder with several sites, or one moss could not read to the end still asks, on one screen that lists the sites. A folder with a site inside it is no longer offered as a site of its own.
- English dates abbreviate the month: an article's date, its cards and listings, event times and a map's "As of" stamp read "Nov 13, 2026" instead of "November 13, 2026". German and Chinese dates are unchanged.
- A page whose tall or square cover cannot be decoded shares a sharing card with the page's title alone. It used to share the broken picture file.
- `moss history` is now `moss versions`, the app's word. `moss history` keeps working and prints the same; versions stay in `.moss/history/`. `moss describe --json` lists moss's own blocks under `blocks`, beside `shortcodes`, which stays.
- `moss describe` and `moss --help` list `moss data pull`, which brings a hosted site's records into its folder.
- The app uses the documentation's words in every language: what you add to a page is a **setting** (was property or field), the Settings tab is **Publishing** (was Deployment), a folder's first page is its **home page** (was home file). Nothing in your folder changes.
- `moss deploy` is now `moss publish`, the app's word, with the same flags, output and exit codes. `moss deploy` keeps working until at least December 2027 and prints one line on stderr naming the new command. Plugin hooks and the `deploy` keys in `.moss/config.toml` keep their names.
- For theme authors: a code block is now `<div class="moss-code"><pre>…</pre></div>`, and the space around it belongs to `.moss-code`. A theme that gives `pre` a smaller margin, or reaches a block with `article > pre` or `h2 + pre`, needs `.moss-code` in its place.
- Every section heading shows its link mark on hover and keyboard focus, so existing sites' short pages now show it too; it used to need two sections of 80 words. Headings in grid cells (unless their id is named) and in the footer still have none, and `heading_anchors = false` under `[site]` still turns the marks off. Pressing the mark copies the address and turns it to a check; the message at the bottom of the window is gone for this. The mark no longer takes room in the line, so a heading wraps as it would without one, in a theme that lays its headings out with `flex` or `grid` too. A mark is left out where the space beside the heading is too narrow for it.
- `nav_label` also names a page in the path (breadcrumb) and in the link above a title under `breadcrumb: label`. A folder page titled "Course of Reading" with `nav_label: Reading` now reads "Reading" there.
- `moss doctor` with no check named runs `--math`, `--surface` and `--simplify` in one report, and `--json` prints it as one object: the surface keys as before, plus `math` and `simplify`. It builds the site first, since `--surface` and `--simplify` read the build; `--surface` no longer skips the theme-rule check when there is no build. It exits 1 when `--surface` or `--simplify` finds anything, and `--math` alone or with a clean surface still exits 0. `--math` takes `--json` now, and an unknown option exits 2. `--all` is still accepted and does nothing, and will be removed in the next release.
- A country map draws the borders the site supplies, and moss ships none: name a GeoJSON or TopoJSON file with `shapes:` under `country_map:` (a path from the site's root, or a list of files). A country map without `shapes:` draws no map, and the build says so; run `moss migrate --apply` to keep the map it had, which downloads the borders moss used to draw into `.moss/maps/` and names them under `shapes:`, or give the page a file of your own. `within:` draws the features of the file whose parent it names, for any country the file holds, and a place kind frames its region pages from `shapes` under `[terms.<kind>]`. Search finds the file's places by their names and code, not by city.
- Previous, the series and next share one line under a page, the series in the middle, with ← and → for arrows instead of < and >. On a phone the series keeps a centred line of its own below, as it had at every width. A theme that lays out `.moss-series-nav-links` itself keeps its layout; a theme that sets the margin of `.moss-series-nav::before` sets `row-gap` on `.moss-series-nav` instead.
- On a Chinese page, a paragraph, list item or quotation holding inline code is set ragged instead of justified, which opened wide gaps around code that cannot break.
- In a `:::grid 1` (or a bare `:::grid`), a cell that opens with an uncaptioned picture and has words after it draws the picture beside the words at every width, small on a phone, where it used to draw a full-width square above them. Add a caption to keep the picture above, or set `--moss-grid-beside` in the theme for another width. Grids of two or more columns are unchanged.
- A site's channels stand in one order, by their ids, in the app's rail and when Publish opens the networks' editors one after another. The rail's order could change when moss was started again, and the editors opened in the order a post's `syndicate:` listed them.
- A publish writes into a draft that waits in a network's editor only where the network says that it is still a draft. One that was published is recorded as posted, and one moss can't read is left as it is and said to be, where it used to be rewritten. A copy handed off without a draft id is no longer handed off a second time by a publish; retrying its channel for that one post does (`moss deploy <folder> --retry-copies=<channel> --copies-of=<file>`).
- A site with a moss site id keeps its subscribe form, its visit counter and its request forms when it publishes to another host, such as through a deploy plugin or to your own server. They used to be left off its pages. Its welcome letter and Reply-to work there too, sent to moss and never to that host, and each publish brings its new form entries, comments and visits into the folder.
- A folder whose pages carry no `order:` and would be listed by title is listed by `order:` when one of its subfolders carries one; that number was ignored. Cards, streams, the nav bar and the file tree follow. A folder of dated posts stays in date order, and one with too few dates for that no longer warns about them once a subfolder is numbered.
- The nav bar, a group inside it and the editor's file tree list their entries in the order of the folder's own listing. Where a home page or a group's page declares a sort (`sort: date`, `sort: title`), the nav follows it and an entry's `order:`, or a term kind's, no longer moves it there; where none is declared, `order:` decides as before.
- In the editor, an embed of a page, folder, notebook, table, PDF, HTML file, app, external page or 3D model is one line of text, with its `!` in the margin as its grip; it used to draw a card under the line. Pictures, video, audio and file cards stay.
- A cloud drive's conflict copy of a page (`About 2`, `About (1)`, `About (conflicted copy …)`, kept when two computers edit one page) is held back from publishing and moss asks; "Publish it as its own page" publishes it. It used to be published as a page of its own and could take the original's uid. A page honestly named `Chapter 2` is not a copy.
- The editor's preview ends with the site's footer as the build draws it, and a listing in it reads the app's clock, so an ended event is no longer under "upcoming".
- Sharing cards are drawn after the preview paints, in one queue per folder at background pace, so a build no longer shares the processor with them. A publish does not wait.
- A refused publish that proposes `[redirects]` lines can have the app write each one for you.
- Builds are quicker in a synced folder: moss asks Google Drive or iCloud for every online-only source and every picture's cached copy at once, a build with nothing changed after a first build stops at its entry, and an edit's rebuild no longer lists a sync client's copy of the cache.
- moss leaves the files an older moss kept in a site's `.moss` folder where they are (the old redirect history, publish record, article map, review file, visit cursor, subscriber list and Buttondown record, and a damaged place-map pack), so updating one computer no longer removes what another computer on the folder still reads. Each is read only until its replacement exists.
- A grid-shaped card lifts on hover wherever it is drawn, a link card in prose included, instead of only in a grid listing or a `:::grid`.
- A theme that styles `.moss-card` draws the whole card: moss's fill behind a tile's text, the cover band over it, the band's ink and the hover lift are left out, as the three dots are for a theme that styles `hr`. Any rule whose selector ends at `.moss-card` counts, a variant such as `.moss-card[data-when=past]` included. To keep any of them, copy its rule from `moss describe --css .moss-card-body`.
- `npm install -g @symbiosis-lab/moss` on a Mac downloads about 35 MB instead of 130 MB. The binary now comes from npm as a compressed package for your platform and chip (`@symbiosis-lab/moss-darwin-arm64`, `-darwin-x64`, `-linux-x64`, `-linux-arm64`, `-win32-x64`), so it also arrives through an npm mirror; Linux and Windows installs are about half the size. An install without optional dependencies still downloads the binary from the release.
- A copy the network refused is sent again when you retry it (`moss publish --retry-copies=<channel>`, which the line about it names) or change its page. Every later publish used to send it again.
- The editor's preview draws a `style: stream` listing's pages whole, as the build does, where it drew plain rows.
- An AI agent following `moss guide design` first asks you for a mood board, a reference library or sites you admire. With none, it researches similar sites online, in parallel where it can, draws several concepts from what they do well and shows you a visionary version before it builds. The guide also lists what has worked in designing moss sites.
- A page's card in a `:::grid 1` sets its cover beside its title and description, as a cell's own picture already does. `:::grid {summary}` and `:::grid {.summary}` are now written `:::grid 1`: both still build as the new spelling and the build says so, and `moss migrate --apply` writes it in the pages, with `per-line=` where a grid or gallery still says `cols=`.
- **BREAKING (`moss-build` API):** `ActionPanelOpened` carries `cover: Option<u32>`. When it is set, a new panel webview waits until the host answers `action_panel_loading_painted` with that number (or 400 ms pass), so a host answers once its loading view is on screen.
- Pages without an `order:`, or with the same one, that tie now list dated first, newest first, instead of by filename; pages that still tie list by filename.
- With no `sort:`, a page's `order:` pins it in its own folder's listing. The rest keep their own date or title order, and a listing with at least half its pages numbered shows no dates or year headings. A page from another folder doesn't bring its number unless the listing explicitly uses `sort: order`. Subfolder cards can be pinned too, and count toward that half. An index moss generates without pins still lists newest first and groups by year when the style calls for it. In a series, the numbered steps come first, then the dated rest, oldest first.
- Upcoming events list soonest first without pins or hidden dates when the author uses `when:upcoming` without an explicit sort. With `group:upcoming`, pins apply only to the rest of the list, after the upcoming events. A limited list takes the upcoming events first, so its one-slot version still shows the next event.
- The sections button in the floating nav island is its ruler glyph alone: the current section's name no longer stands beside it, on any site and under `header = "none"`. A screen reader still hears "Sections on this page".
- A build of a large site with search is faster after an edit: the search index's word list is put together on every core instead of one. On 10,000 pages, writing the index takes less than half as long.
- Ask an AI agent to "redesign this site with moss" and it follows one loop from `moss guide`, whether the site is a moss folder yet or not: it looks for your mood board and references in the folder and asks you for more, researches similar sites online with helpers working in parallel, then shows you two or three visionary versions as pictures of your key pages and builds only the one you pick, or your mix. Your pages stay in standard Markdown: the redesign changes the theme, not how you write. The design guide also names a few open-access collections of public-domain pictures, each with what it is best for.
- The header and floating navigation follow each page's reading column by default. On pages with a sidebar, they span both columns. For a consistent width across pages, add `body { --moss-nav-width: var(--moss-site-max-width); }` to the theme.
- The gap between a blockquote's rule and its text follows the reader's text size, about 20px at the default English reading size.
- When you publish or schedule a draft moss filled in a network's own editor, in the app's side panel, the copy is recorded as posted (or scheduled) as soon as the network's editor answers the press, on a network whose plugin declares that answer and has recordings that prove it. Elsewhere nothing changes: the channel still offers Send again, and whether to send again is your call.
- **BREAKING (`moss-build` API):** `PluginManager::pressed` takes a slice of `Seen` answers and is true when any one of them says the draft is out.
- `moss build --serve` rebuilds on every change and refreshes the preview, as `--serve --watch` did; `--watch` stays accepted. `--no-watch` serves the build as it is. A `--serve` run now stands by while another moss process serves the folder, saying so on stderr, and takes over when that process stops; with `--no-watch` it refuses instead, as before.
- Buying a domain in the app attaches it to the site in the same step when the server supports it, so a failure between the purchase and the link no longer leaves the name parked. An older server, or a folder that has not published yet, keeps the separate link that followed the purchase.
- An Obsidian block id names the block it ends: `Text. ^nodes` puts `id="nodes"` on the paragraph, `- item ^nodes` on that list item, and a line that is only `^nodes` after a list, quote, callout or table on that whole block, where it used to leave an empty `<span id>` at the paragraph's end (and showed the own-line form as text). A `/#nodes` link now scrolls to the start of the block and `:target` styles it; the id is the same, so stored links keep working. `![[Page#^nodes]]` after a list embeds the whole list. An id a heading on the same page also has stays with the heading, a `^id` on a heading line is dropped without changing the heading's id, and the build warns for both.
- A `> [!abstract]` callout (or `[!summary]`, `[!tldr]`) written with no title and not folded shows no "Abstract" label, so it reads as the page's lede; a theme sets it by `.callout[data-type="abstract"]`. Obsidian shows the label; moss leaves it out on purpose. Every other callout type, and any folded callout, keeps its label.
- Each kind of `moss doctor --surface` finding names the guide section it enforces, as the command that prints it (`moss guide "Pages stay plain"`, `moss guide authoring "Keep the theme stylesheet readable"`), so the report says where the rule is explained.
- A build of a large site writes far less when one page changes: the text of every page now lives in shards beside the build, so an edit rewrites one shard and a small page index, and anything that needs no page text (the editor, link completion, a build's features) no longer reads it.
- A site whose request forms have no `[services.forms] endpoint`, or have them switched off, now builds with a note instead of a problem, so `moss build --strict` passes: a folder cannot tell where it will be served, and a starter or a site bound for another host has no endpoint yet. Published pages still leave the forms out until one is set.

### Fixed

- A scrolling row with more cards than fit (`:::grid 3 {scroll}`) inside a narrow box on a wide screen, such as one half of a two-column grid, shows one card and a slice of the next, as on a phone, where it squeezed every card into the box and broke words mid-word. Rows 28rem wide and wider are unchanged.
- Settings → Channels no longer shows the previous folder's channels when you open another folder while the first one's plugin list is still loading.
- On Linux, the preview and the side panel follow the window when you resize it; after one resize they kept the old height.
- A card's cover no longer makes a screen reader say the title twice: the cover is silent where the card's link already reads the title.
- Two copies of a folder publishing at once can no longer let the older copy replace the newer live site while both report success. The hosting service refuses the older copy, and moss says when the other copy published.
- `moss data pull`, and the read-back after each publish, no longer report a bookings failure for a site without `[services.booking]`; on 0.15.30 the pull exited 1 for every such site.
- A folder whose `state.toml` names a site the hosting service has never heard of no longer fails every publish with "404 Site not found": moss registers the site and publishes.
- A site whose output holds a symbolic link, such as a macOS Finder alias, publishes; it was refused at the start of the deploy.
- An upcoming event ends at the minute its own `timezone:` says, for a reader in any time zone, and a page left open stops offering tickets when the event ends. A reader east of the event used to see Tickets vanish before it ended.
- A request form sends the page it was filled in on, so the entry is filed under that page and not under "/".
- An embed with a height (`![[page.html|Title|100%x100vh]]`) is drawn at that height, as authored, and no longer changes height as the page loads.
- Link previews are better: `/favicon.ico` is served, a page with no picture of its own shares its folder's cover, a picture over the size limit is served at the limit instead of failing, and a page's description is its first sentence, past a name, a date or a link label. A preview card with only words keeps them inside the centre square that chat apps crop to.
- A paid page offers no subscribe form, and an analytics `script` with no id is written as a plain script tag.
- A region's page in `places.toml` frames its outline when moss has it, where it framed whichever of its towns had entries.
- Shutting one channel's panel while a post goes to several no longer marks the channels behind it "Draft saved" though their editors never opened. They are left not sent, and the next Publish opens them.
- `moss deploy` no longer refuses an unchanged page as "would roll back to older source content" when, after its publish, moss filled in the page's empty `uid:` line or gave a page without front matter one holding only `uid:`. Since 0.15.30 this was forgiven only for a `uid:` line added to existing front matter.
- A page with `slot: footer-left` that is also a page no longer puts its title into every page's footer, so each page has one top-level heading. The footer draws its text as `footer.md`'s is drawn, in columns at its headings, and a `#` heading in a footer is drawn one level down.
- "Show in file list" on a picture in the preview selects that picture's file every time; just after the editor opened a page it could do nothing.
- Matters no longer opens its sign-in by itself when a folder opens; it waits for a press on Sign in. `moss build --strict` no longer fails because a plugin isn't signed in.
- Stopping the `moss` command installed from npm with a signal (`kill <pid>`) now stops moss too. A server started with `moss build --serve` or `moss edit --serve` used to keep running on its port after the command ended.
- When a network's editor is closed after moss filled it, the app looks once, out of sight, whether the draft was published or scheduled there, and records it. This works on the networks that can say so.
- Opening a site while it is signed out of Matters no longer fails with "a webview with label `browser-panel` already exists".
- An article sent to LinkedIn gets its cover. moss pressed the editor's own Next instead of the one in the cover's dialog, so the dialog was left open and the cover was thrown away. A draft that already shows a cover keeps it.
- An article sent to a channel no longer carries an empty link in each heading, the page's own "Permalink to this section".
- A character reference in a page's text (`&#58;`, `&amp;`) shows as its character on the page's card, in its link preview and in its description; cards showed it as typed.
- Settings › Publishing offers Add a host… under the Host menu again; it was hidden whenever Preview features was off.
- Sending one live post to a channel with the website off now sends it. A send planned its copies only at a publish that changed a page, and planned nothing when the published build was made on another computer, or said nothing when the folder had no article map; it now plans the copies that are due, or says why it planned none.
- Sending a post to a channel while the website is already up to date no longer rebuilds and publishes the website first, and no longer asks the folder to be ready to publish.
- The phone and desktop preview toggle in the toolbar shows its name when you hover over it, as the toolbar's other buttons do.
- Sending an article to LinkedIn and X is steadier. A refill replaces the draft's body instead of adding another copy of the article after it; LinkedIn's pictures go through the editor's own picture control, so they reach the draft; a draft you shut before its page showed is filled again by the next send; and a fill writes only at the editor's own addresses, never into a comment field on a public page. LinkedIn is checked when you turn it on, keeps your last choice, and Publish resumes the article draft you selected. X's panel opens on the press instead of seconds later, because a channel plugin's own file no longer counts as a change that starts a second build. Continue after a stop skips channels you have since turned off.
- Closing a channel's sign-in window without signing in no longer counts as signed in: an amber channel stayed green, and a copy refused for want of the sign-in was sent again without one.
- Opening two pages at once no longer fails to create the channel panel for the second.
- A dimmed channel's logo in the rail reads on light and dark pages instead of fading to near-invisible. The address field in the publish form re-checks while you type the name, and no longer shows "Not available" for an old name. Settings no longer warns "not reaching moss" for a domain without evidence of it. In the Domain panel the date follows the app's language, the refused acceleration's error no longer runs into the panel below in Safari, and the time after the state is no longer cut off in German.
- A page is saved by replacing the whole file at once, so a build, the preview or a sync client reading during a save never sees an empty or half-written page.
- A vertical page several windows wide paints in Chromium; it painted as one flat colour once the text ran about twice the window wide.
- A video whose encode failed is shipped as it was and no longer queued again on every build, which made a publish wait forever.
- An overflowing scroll row's cards are as wide as a plain grid's, and adding one card to a row that fitted no longer shrinks every card. Only a page with a scroll row loads the scroll-row script. An event row on a phone keeps its title readable and no longer scrolls the page sideways, and text right after an embedded list has the space prose leaves above one.
- The divider between the editor and the preview grabs 6pt on each side of the line instead of 12 and 32, so a press meant for the page no longer moves it. A small card on the first screen keeps its words whole in a narrow pane, where a Chinese word was cut before its last character.
- A margin note cited in a paragraph that ends short of the column, such as one in smaller type under a theme that sets its width in `ch`, sits in the margin past the column instead of over a grid or table below it.
- A heading only screen readers announce, written inside a `:::{.visually-hidden}` div, is no longer listed as the page's one section in the contents bar, which lists the visible headings under it instead.
- The warning about a site that keeps one language both as `index.fr.md` beside a page and in a `fr/` folder links to the page on sites in several languages at its current address.
- A PDF embedded with a height (`![[report.pdf|Annual report|100%x100vh]]`) is drawn at that height. A height in `vh` was read as pixels, and a title written before the size made the size part of the title. A 3D model reads `Title|WxH` the same way.
- A site on moss hosting names the address it is served at in its canonical and share links from the first publish after the hosting service moves it to another name, such as from mosspub.com to mosspub.page. That publish used to name the old address, and only the next one the new.
- A link reaches a page whose file name starts or ends with spaces (`  Field Notes.md`), and the page keeps the address it had.
- A card no longer shows a block reference's anchor (`^id`) as text at the end of its excerpt.
- A card's text shows a character escaped with a backslash, such as `\*`, as that character; the backslash used to show too.
- A page renamed twice between publishes keeps every older address forwarding to it. Before, an address from before the first rename forwarded to the name the page had after it, which no longer existed.
- A theme that styles `hr` draws the divider for `---` alone; moss's three dots no longer show on top of a line the theme draws. A divider in the footer is the footer's hairline, as before.
- `moss site transfer --keep-publishing` says when the hosting service declines to hand the folder's key over. It used to promise the folder would keep publishing, and once the link was accepted the folder could no longer publish the site.
- A form field's name keeps the letters of every script: `E-Mail für Rückfragen` is `e_mail_für_rückfragen`, where it used to be `e_mail_f_r_r_ckfragen`, so the columns of `.moss/data/forms/<form name>.csv` read as the questions. Entries sent before the site's next publish keep their answers in the same column as the ones after. A spreadsheet that refers to the old column heading needs the new one.
- A single checkbox in a form is sent as `yes` when ticked, so its column in the form's CSV and in the Forms list reads as an answer; it used to be `on`. Entries already received keep `on`.
- The picture viewer carries no empty `src` or `href`: an empty address is invalid HTML and resolves to the page itself.
- Publishing a post again opens the channel's editor and fills it when the last send failed or left no draft to rewrite. It used to say the draft was saved and open nothing.
- A switch in a site's settings is read out by its label; a screen reader said only "switch".
- A page with no `description:` that opens with a list shows the items in its link preview and on cards without the dashes typed before them: "400g spaghetti · 2 cloves garlic". A numbered list keeps its numbers.
- A folder that holds its own `index.html`, or that `[build] passthrough` names, publishes its JPEG and PNG pictures byte for byte, as it already did its videos. They were re-encoded, and scaled down to 1200 pixels when larger. Their metadata, such as the place a camera recorded, is now published too; re-encoding dropped it. Such a picture goes out at its full file size, so keep a large original outside these folders, where moss scales and compresses it.
- A second copy of the shared cache that a sync client made (`cache 2`) stays in the folder after moss takes what only it holds, and the build output an older moss kept in the folder stays where it is. The first build after updating from before 0.15.29 makes the whole site again.
- A save that changes only a page not on screen ends the preview's "Updating…" on "Updated" at once, as a save of the page shown does. The line used to stay a second and a half longer and then go blank.
- Leaving for another page while the preview is still refreshing no longer leaves "Updating…" and the progress bar up until the next save.
- Opening a second folder while a site is open: the wait screen no longer says “Opening” with the name and path of the site that was open before, and no longer counts “0 folders looked at”.
- On a site with margin notes, between about 1000 and 1300 pixels wide, the bar that returns on scroll-up stands on the text column; it stood up to 40 pixels to its right.
- The places explorer opened on a region (`?place=`) that the site's `shapes` outline shows that region, not a ten-degree area around its places.
- A margin note no longer makes the page scroll sideways under a theme whose page frame is wider than its text: it stops at the window's edge.
- On a page with margin notes, a heading or rule no longer waits below a long note, leaving a gap under the paragraph before it. The note runs on beside the next section and the next note stacks below it. A heading still clears a picture the text wraps around, and from a right-aligned picture on it also waits for the notes.
- A band marked `wide`, `page` or `screen` starts below a margin note or a wrapped picture that would reach it, and the last margin note on a page stays inside the article instead of running over the comments or the footer.
- `moss domain link`, run again on a domain that already works, no longer takes the site offline when the hosting service cannot read the domain's DNS records at that moment. It asked for the domain to be set up from scratch; now it leaves the domain as it is and says to run the command again.
- A copy listed in a page's `syndicated:` that moss did not post stays as posted when the page changes. Publish used to hand it to its channel's plugin as an edit, and on X the copy was then recorded as a draft.
- The menu a page's path opens is drawn over the page's text-size control (`Aa`, `字`), which showed through it.
- If a config parse error points to unquoted non-ASCII text, moss keeps the parser's line and explanation and suggests quoting it, as in `[fields."階段"]`.
- Adjacent prices such as `$5–$10` and `一个$5，两个$10` stay text instead of becoming an equation. Bold and linked prices keep their formatting.
- Article metadata now names its authors and links to their author pages when available.
- On a Chinese page, an English paragraph, list item, quotation or note is no longer stretched to the full width of the column, which opened wide gaps between its words on a phone, and no Chinese line is pulled apart before a web or e-mail address. A passage written in another script than its page now carries its own `lang`, which screen readers read it by; a `lang` you set on an element around it is kept.
- The first open after an update no longer rewrites a cache record for every picture in the synced folder. moss keeps what it learns about each picture's format on this computer, so Google Drive or iCloud has nothing to upload.
- A form sent with something missing says what. Every form moss draws, and a plugin's form that asks for it with `data-moss-check`, marks each empty field with its reason, lists them under the button as links, which screen readers announce, and brings the first one into view, above a phone's keyboard. Until now most forms left it to the browser's own bubble.
- Publishing a post to one network with the website left out sends the page as it is on the site, with its description and cover. It used to send the post as an earlier publish had it, or the folder's unpublished edits.
- GitHub, comment and NeoDB requests go through your proxy, as the rest of moss does; behind one they timed out.
- A video shipped without FFmpeg no longer makes every build queue it again.
- A video that a build with an empty cache encodes again is not uploaded again unless its source or encoder settings changed.
- A site published as a draft finds its own last publish, so the newsletter's "is this page published" answer and its pictures are right.
- A page that moves to a new path and keeps its address keeps the uid published there, and its comments.
- A page that sits on a term kind's root address lists in the kind's sort, or its own.
- On a page with `contents: pictures`, the open list of sections no longer covers the start of the text: its names, the picture and the fade behind them stop a gutter short of the text, as the plain contents' titles do. Where the margin has no room for a name, they still open over the text at full length.
- `moss import` of a dark site (dark page, luminance under 0.18, light text) now fixes the site to the dark colour scheme instead of writing `light` beside dark colours.
- `moss import --recursive` writes a page once when the site links it under addresses that differ only by scheme, a leading `www.`, a fragment or a trailing slash, and the pages declare the same canonical or have identical bodies, instead of a second copy named `name 2.md`.
- `moss import` decodes addresses a CDN hides from scrapers: a link that pointed at `/cdn-cgi/l/email-protection` becomes a `mailto:` link, and "[email protected]" becomes the address.
- A heading written on two lines (`#### Title<br>Subtitle`, or a two-line heading underlined with `===` or `---`) gets an id that keeps the words apart, `title-subtitle`, and is listed on one line as "Title Subtitle" in the contents list. The id used to run the lines together (`titlesubtitle`); a link to the old id still lands on the heading.
- A paragraph that is one bold run and nothing else carries `class="moss-bold-line"`, so a theme can style a bold line standing as a small title. The selector the guide taught for it, `p > strong:only-child`, also matched a sentence with one bold word in it; the guide now teaches `p.moss-bold-line`. moss draws nothing for the class.
- A channel's panel no longer turns see-through for a moment as it opens, most visibly before a sign-in page: the page beneath showed through until the loading view was drawn.
- A page made from a template starts with `start` and `end` empty, as it starts with today's date, so an event page does not repeat the date of the page the template was made from.
- A `style:list` row under year headings with `dates:none` shows a folder's `card = true` fields, as a card does; it showed the title alone.
- `also_in:` takes an address relative to the page's own folder (`also_in: [../works]` in a notes folder lists the page in `works`), where it matched nothing before.
- In the editor's preview, a page listed in a style that a plugin of its own folder draws, while the folder is not trusted, says so where the list would be: a notice names the plugin, with a Trust button that opens the folder's trust question. It showed moss's own list with no word of why. The published page and `moss build` keep moss's own list, now marked `data-moss-style-off`, and the warning names the plugin.
- A refused form at the very end of a page, such as the subscribe form in the footer, now lifts its reason above an iPhone's keyboard and Safari's address bar.
- A Ghost site whose theme draws its own members-only lock box now imports those posts as members-only and empty, ready for the export, instead of with the lock text as their body. The old platform's footer credit ("Published with …", "Powered by …") no longer comes across.
- `moss guide <topic> "<start of a heading>"` opens the section when one heading starts that way.
- `moss import <site> --recursive`: posts without a picture of their own no longer all take the home page's share image as their cover; they come in with no cover.
- A link in any URI scheme (`ipns:`, `hyper:`, `mailto:` and the rest) is an external link instead of an unresolved page; `javascript:` and `vbscript:` links are still refused.
- A spreadsheet import types a built-in column (`partial`, `listed`) by the field's own type, so a yes/no cell is written as a boolean and the row stays listed.
- `moss import` reads a title every page shares as the site's name, and each page takes its own heading as its title.
- `moss publish --site-id` refuses an id naming another site than the folder's.
- A publish dry run of a new site asks the server whether its name is free and refuses a taken one; when the server does not answer, the check reads "not complete" instead of passing.
- `moss import` names a picture by its address's file name, or by its alt text where that name says nothing (none, `image.png`, a hash), instead of a hash. Names are given in page order, so importing again gives the same names, and a name with spaces stays a valid link.
- `moss import` writes a favicon given inline as a `data:` URL to `assets/favicon.<ext>` instead of trying to download it.
- In the editor, a click on the page just after a rebuild reloads it now brings that page's file back.
- A PDF opened in the editor while a folder's first build is still finishing is shown in the preview once it is there; the preview stayed on the page before it.
- A site folder renamed to where a deleted site's folder used to be keeps its own plugin secrets, its trust answer and its caches. Before, it started over as a new folder on this computer, and its plugins asked for trust again.
- A file saved while the preview was moving to another page, as when it is saved just as Publish is pressed, shows its new text once that move ends, including when the move is given up and the page stays on screen. It kept the old text until the page was opened again.
- A save made in a folder just opened, while its first pictures are still being made, shows in the preview within the folder check's 20 seconds when the file watcher misses it. It showed only after every picture was done.
- `moss migrate` on a site with a video says only what it changes. It sometimes printed its scratch build's own summary, and a "1 problem reported above" line with no problem above it.
- The Publishing tab in Settings no longer shows a check just because the site was published once. It shows a check or an amber mark only while a domain setup is running, where they mean the address is live or a check failed.
- A domain bought in the app is now attached to the site. The attach could be lost: saving the new domain starts a preview build whose domain check ran at the same moment, and the purchase's own check was turned away and forgotten, so the name kept answering "Domain registered with moss". Your own checks (a purchase, a publish, a settings save) now wait for a running check instead of being refused, and a failed one is logged.
- A domain moss hosts is marked connected only once the server has it attached to the site, and a publish asks the server whether it is attached instead of trusting that the address answers: a bought name that was never attached answers from the server's holding page, which made every later publish skip the attach. A site marked connected by an earlier version while its name is still unattached is attached on its next publish.
- The domain panel no longer asks the server for a Domain Connect link for a domain bought through moss, which the server refuses on every check.
- `moss doctor --surface` and `--simplify` run while a preview is serving the folder, reading the build that preview serves, instead of failing because the folder is already served.
- On a phone, a tap on a row of a listing in the footer (`![[folder/|style:list]]` in `footer.md`) opens that row. Each row's link reached 16px past its box into the next row, and Safari gave the tap to the next row's link; the link is now its own 44px-tall box, so rows never overlap, also when a theme sets the card to `display: contents`.
- `moss doctor --surface` no longer lists a theme's open-menu rule as matching nothing: a class moss's own site script adds (`.nav-links.mobile-open`) and an ARIA state a script flips (`[aria-expanded="true"]`, also `aria-pressed`, `aria-checked`, `aria-selected`) are read as states, like `:hover`. The rest of the selector must still match a built page.
- In the app's preview, a listing's cards show a declared field a folder gives its pages through `cascade:`, as the published cards do; before, only a field a page wrote itself showed.
- Pressing a link to a section of the same page (`#hours`) in the phone menu closes the menu. It used to stay open over the section.
- In a site with a nav bar, the nav entry of the folder a page is in is marked on every page inside it (`class="active"`, `aria-current="true"`), also when the header shows the site's name. A home listed in the nav is never marked this way, since every page is inside it. A theme that styles `.nav-links .active` sees it on more pages.
- The search, language and theme buttons stay on one line with the nav links when one of the links is the current page; they stood about two pixels low. A theme that replaces the current link's underline also sets `margin-block-end: 0`.
- A nav link that a theme gives `position: static` no longer catches the presses meant for its neighbours on a touch screen.
- The footer's subscribe form answers to `#subscribe`, so a button or a nav entry can link to it.
- A description cut from a page's text no longer stops at "Rev." before a name, as it already ran on past "Dr." and "Prof.".

## [0.15.32] - 2026-12-02

### Fixed

- The draft of a newsletter for a page whose name ends in a number, such as `Letter 2`, is kept when a page called `Letter` has a draft too; a build removed it as a copy, and gave the draft of a lone `Letter 2026` to `Letter`. The same is true of a file a plugin names that way under `.moss/data/`. Only a fixed list of files moss names itself is checked for the copies a sync service makes.
- The cache cleanup no longer removes files from `.moss/cache`, which a synced folder shares between computers. It could remove pictures and records another computer had written and this one knew nothing of. A picture's record stays too when a copy it names has the wrong size; the copy is made again. Each computer still cleans the store it keeps for itself. Every computer that opens the folder needs this version: any moss without this fix still removes these files.
- A kept file in `.moss/history` that does not hold its version's bytes, because it is damaged or a sync service has not finished writing it, is no longer deleted when moss reads it. The Versions panel and `moss history` say it cannot be read instead of "not kept", and the next publish of the same content writes it again.

## [0.15.30] - 2026-11-27

### New

- A plugin can mark an `acct` setting `"from": "account"` in `site_settings`: moss does not draw it, and the site's identity tags (`rel="me"`, `fediverse:creator`) are written from the account the folder is signed in to, until the person signs out; a value written under `[services.<plugin>]` still wins.
- A site on mosspub.com can send its subscribers, with their answers to the subscribe form, on to a mailing-list service: write `service = "sendgrid"` under `[channels.email]` in `.moss/config.toml`.
- A channel plugin's copy job carries the site's own icon (`site.icon`, a square PNG of 256 px or more; none when the site uses moss's mark or an ICO), and a posted copy can ask the site to carry a verification link and file (`copy.verify`); moss adds the link to the copied page's head and writes the file on the next build. Every site now also gets 256 and 512 px icon PNGs.
- A HEIC or HEIF photo, as an iPhone saves it, is a picture like any other: on a Mac or iPhone moss makes its webp copies, and its page, RSS feed and email name only those, since only Safari can show a HEIC. A computer that cannot read HEIC uses the copies a Mac kept in the folder; without them it shows the HEIC file as before and says to build once on a Mac or iPhone. A HEIC moss cannot read asks you to export it again.
- `moss deploy` publishes a folder to your own server over SFTP. Name it once with `moss deploy --to deploy@example.com:/var/www/html`, then `moss deploy --check` shows the line to add to the server's `~/.ssh/authorized_keys` and the server's key to trust (`--trust <fingerprint>`). Each publish uploads only what changed, pages last, and deletes only files moss put there; other files in the folder are left alone.
- `share_cover = "as-is"` under `[site]` shares a page's own cover, or its first usable body picture, as its link-preview image whatever its shape, so a portrait poster is not drawn into moss's generated card; the default `"auto"` keeps today's behaviour, and any other value stops the build. A shared cover's `og:image:width` and `:height` now state the size of the picture as served, not of the original.
- A theme can sign the link-preview card moss draws with its logo instead of the site name: `--moss-share-card-logo: url("logo.svg")` in `:root`, a file in `.moss/theme/`. A card on the theme's own `--moss-share-card-bg` no longer carries moss's taupe edge.
- A plugin can mark a `string` setting `"at_sign_in": true`: moss's sign-in row asks for it before the plugin's `login` runs, writes the answer to the plugin's `config.toml`, and the settings page does not draw it again. `login` and `logout` receive the plugin's settings as `ctx.config`.
- A folder embed takes `repeat:none` to leave out the pages a listing higher on the same page already shows, with `limit:` counted after, so a wall of past events under a "next event" lead no longer repeats the event the lead fell back to once nothing is upcoming.
- A Han font a theme hosts whole (one `@font-face`, a `.ttf` or `.otf` file, no `unicode-range`) is published in about a hundred slices, each with its own `unicode-range`, cut by the site's language, so a page downloads only the slices its text uses. Slices are encoded after the pages are written and kept on the computer for every site that uses the same font.
- A `:::form` on a site published to mosspub.com works with no setting: entries go to the host, and `moss data pull` and every publish bring them into `.moss/data/forms/<form name>.csv`, one row per entry, columns in the order the form declares them. An `endpoint` under `[services.forms]` still sends them elsewhere, and `enabled = false` turns forms off.
- `country_map:` takes `within: <country>` to shade that country's first-level regions instead of the world; Germany's 16 Länder are drawn, and a country moss has no pack for is a build problem naming the ones it has. The first column names regions by ISO 3166-2 code (with or without the country prefix) or by local or English name. A column of counts takes `binned: [1, 5, 10, 20]` in place of `levels`: half-open bins, the last open at the top; a count below the first bound is drawn plain, and `binned` together with `levels` is a build problem.
- A folder's plugin trust follows the folder through a rename, and a copy of the folder is asked again.

### Changed

- A folder ordered by `weight:` or by a typed list (`sort: [first, second]`) no longer links its pages to the previous and next one. Add `series: true` to the folder's home page to keep the links, or run `moss migrate --apply`, which adds it to each such folder; the first build after an older moss names them.
- A bare `:::` line with nothing left to close shows as written. Right under a paragraph it used to turn that paragraph into a definition list holding `::`. `moss migrate --apply` deletes each such line, and the build's warning about it says so.
- A `.moss/config.toml` that still sets `domain` under `[site]` gets a note that the key is now `url`. It still works.
- The plugin catalog shows each plugin as a tile with a round logo. A circled plus at the logo's lower left adds it: it bends into a ring round the logo while it installs and closes into a circled minus.
- On a site with no stylesheet of its own, the header's search, language and theme buttons come before the site name in the page, so the Tab key reaches them first. A page that links a stylesheet (the theme's `style.css` or its own) keeps 0.15.29's header: the name, then `.nav-right` holding the menu button, the links and the buttons, in that order for the Tab key too.
- On such a site, on a page with a plain site name, links that do not fit beside the name now sit at the end of the header, under the search, language and theme buttons, instead of at its start. Links on a row of their own sit as far under the name as before, within 2 pixels, and start 16 pixels below the buttons, so a tap on a link does not reach a button. Links that share the last line of a wrapped name end under the buttons at the header's end with a mouse on a screen 768 pixels or wider; on a touch screen or a narrower window they sit before the buttons. A long name with three links takes two rows at 700 pixels wide, where it used to fit on one, and on a phone, links that fitted beside a logo only once the gaps narrowed now go to a second row. A name that wraps keeps its line spacing, except where its text is smaller than the header's other text, as on a phone with the default theme, where its lines are up to 1.5 pixels further apart.
- With a logo taller than the search, language and theme buttons, the buttons and links stay centred on the logo, and links on a row of their own are as tall as the logo. On a 412-pixel-wide phone a 52-pixel logo makes the header 5 pixels taller than before, and a 72-pixel logo up to 94 pixels taller, where a wide logo also moves under the buttons; at 600 pixels a 72-pixel logo makes it 72 pixels taller, since the links take a row of their own. A theme with a tall logo shrinks it on narrow screens.
- `llms.txt` is now the index llmstxt.org describes, not the text of every page: the site's title and description, then a section per top-level folder listing each page as a link to its address with the `description` from its front matter. Editing a page's words no longer changes it, so publishing that edit no longer sends it again; it changes when a page is added, removed, retitled or re-described. An AI tool that read the site's text from it now follows the links.
- A page with a subscribe form loads its script as one cached file, `forms.js`, shared with request forms, instead of about 11 KB of script written into every page. A reader who is already subscribed still sees "Subscribed" as the page appears.
- Request forms no longer carry the hidden `_hp` field (class `moss-form__hp`), and the subscribe form no longer sends `website`. Nothing read either one; a form service that checks a honeypot of its own keeps doing so.
- `moss doctor --surface` also names the `{.class}` text and raw HTML blocks pages write, and exits 1 when it finds anything, so a script or a hook can hold a site to plain pages.
- Security: a plugin reaches only the hosts its manifest lists in `network.hosts`, and a host you typed into one of its settings. A request to any other host, or a redirect to one, is refused with a message naming the plugin and the host. A build reaches no network: a plugin that fetched during a build, such as one bringing in comments, fetches only when you sync or publish, and the build warns once per fetch it refused.
- Security: a plugin that lists a loopback address (`127.0.0.1`, `::1`, `localhost` or a name under it) in `network.hosts` reaches only the port it names there (`127.0.0.1:5001`), not every program listening on the computer. An entry may carry a port for any host; a loopback entry without one reaches nothing.
- A site on moss hosting that has not been published yet is shown at `<name>.mosspub.page`, where new sites are now made, also when you are not signed in and in the message that a name is taken. A site already published keeps the address the hosting service gave it, and its mosspub.com address keeps working.

### Fixed

- A listing embedded in a page's body (`![[/stage/|style:grid]]`) counts its folder cards in the page's `children_count`, as the page's own listing does, instead of "articles".
- The editor's file list no longer stays on "Files unavailable" when moss answers slowly, as it can while building a large site: a list that arrives late still shows.
- The live preview keeps what a theme's or page's own script draws, such as a map, when the site rebuilds: a page that runs one reloads instead of having its content swapped in place, which erased the drawing and left its empty frame.
- `moss deploy` no longer refuses a page as "would roll back to older source content" when the page is the published one without the `uid:` line moss wrote into it after that publish, as a copy from git or a sync has it. A page that is really older still needs `--accept-stale-content`.
- `moss build --serve` on a folder with nothing new since the last build prints the preview's address again ("Preview server ready! Access at …"). Since 0.15.27 it said only "Unchanged since the last build."
- A folder lists its children in the same order as cards (`children_style: grid`) and as a stream as it does in rows: subfolders first, then the pages. Cards and streams used to mix subfolders in among the pages by date. A subfolder that holds only subfolders, with no pages of its own to count, leads with the other subfolders too; it used to sink below them, out of its `weight:` place. A folder of pictures alone still lists as a page.
- A folder whose home page types its order (`sort: [first, second]`) lists its children in that order in every style, subfolders included. Rows used to lift the subfolders above the pages and regroup the pages under year headings; `children_group: year` still asks for the headings, and puts the subfolders back above them.
- Security: a program a plugin runs no longer inherits moss's whole environment. It gets the path, home, user, locale, temp directory, proxy and certificate settings and what the plugin sets itself, so an SSH agent (`SSH_AUTH_SOCK`), tokens and other credentials you have exported stay out of its reach.
- A site with a long name keeps its header still while the page loads: the search, language and theme buttons sit at the end of the first line from the first paint, and the name wraps beside them. The header used to rearrange itself once the page's script ran, moving everything below it.
- A publish never changes a `uid:` already in a page. A duplicated note's copy used to have the original's uid replaced in its file; it now keeps it, and is published under a uid of its own that it keeps when renamed unedited.
- A channel not yet signed in shows only its Sign in action in settings, instead of "Couldn't check …": a plugin's `copy_account` refusal with cause `auth` now means signed out.
- A heading inside a grid cell (a figure's number, a card's title) is no longer listed in the page's contents; a page whose only `##` headings are in cells lists its `###` sections.
- On a wide screen, a page's contents stay in the left margin from the top of the page to the bottom. Before, near the end of a long article they faded out and moved back into the floating nav's sections button.
- A site that declares its language (`[site] lang`, or `lang:` on the home page) keeps it on every page. A Chinese page full of English names or bios was built as English (`<html lang="en">` and English interface text) because moss guessed its folder's language from the text. Now only a page's own `lang:`, a folder index's `lang:`, a language folder or a filename suffix overrides the site, and the guess is made only on a site that declares no language. A site that relied on the guess to make a folder another language sets `lang:` in that folder's `index.md`.
- A theme that lays out a breadcrumb header itself by flattening `.nav-right` (`display: contents`) keeps that layout; moss no longer moves the search and theme buttons up beside the trail.
- A theme that lays its header out itself keeps that layout at every width. One that keeps the header to one row (`flex-wrap: nowrap` on `.nav-content`, often with a fixed height) no longer has its links drop below the header onto the page when they do not fit, with a plain site name or a logo: they stay on the row and scroll sideways inside it, and an open submenu still hangs below the header. One that sets `display: contents` on `.nav-right` keeps its own order, and a long site name wraps as the theme's `white-space` says instead of being cut off.
- On a computer that cannot read HEIC, a HEIC's picture gets the photo's own width and height instead of 800 by 600.
- A picture moss could not make smaller copies of, such as a damaged HEIC, shows its original on the page and in the feeds. Both used to name a copy that was never made, so readers saw a broken image.
- On a computer, a page whose breadcrumb trail needs two rows in the header no longer jumps up as it finishes loading. The header keeps its height when the search, language and theme buttons move up beside the trail.
- An event that has ended no longer offers Tickets or "Add to calendar" on its page, cards and rows (Online stays, since after an event it is often the recording), and one that ends after the site was built turns past in the reader's browser at that minute, so a finished event stops selling tickets without a rebuild.
- A notebook is served under its folder's address, beside the folder's page: a folder named `Lab Notes` serves `lab-notes/analysis.ipynb` and `lab-notes/analysis.html`, and a folder whose page sets `url:` serves its notebooks there too, so a page's link to the notebook reaches it. A notebook published before at its old address keeps answering there.
- A wikilink inside a `:::buttons` block (`[[subscribe|Subscribe]]`) is a button to its page, as a markdown link is; it used to be left out of the page.
- A Finder alias in a copy of a site folder publishes the copy's own file; it used to be skipped as pointing outside the folder, taking its address offline.
- An article with comments no longer logs a 405 in the `moss edit` preview.
- The Obsidian plugin checks the notes of a moss folder inside a vault, below its top level, as it checks a vault that is a moss folder: each note against the files, fields and language of the moss folder it sits in, with links read from there. A moss folder inside another is its own site, left out of the one around it, as in a build. Notes outside every moss folder stay unchecked.
- After you rename a folder, its old address forwards to the new one when you publish, whether or not the folder has an `index.md`. Before, publishing reported the folder's page deleted, and old links to it broke.
- Search on a Chinese site finds every page with the words you type. The index split Chinese text into words with a different dictionary from the search box's, so a search for 酷兒 missed a page whose only 兒 was in 酷兒性.
- A term kind of one field with `cards = true` credits its names on a card without a role: `fields = ["stage"]` reads "Approved", not "Approved, stage".
- A place in `.moss/places.toml` without coordinates that other places name as `parent` (a region its towns roll up to) no longer gets a "will not appear on a map" note on every build; a place no other names keeps the note.
- A German form marks an optional field "freiwillig" instead of "Optional".
- A declared field, term kind or role with no label reads its name with spaces for underscores: `angabe_ort` shows as "Angabe ort", not "Angabe_ort".
- A `style:map` embed at phone width no longer hides most of its map under the row of cards: a collapsed map under 20rem tall leaves the row out, and expanding it brings the row back.
- In `.moss/data/forms/<scope>.csv`, an answer that picks several choices reads "Print; Web" instead of `["Print","Web"]`, and a cell starting with a tab or carriage return is quoted against spreadsheet formulas like one starting with `=`.
- A place page's map pins a work with several places at its place inside that region, instead of at its first place, which could lie in another region.
- On a place's own page, a map dot that stands for several of its places links to the explorer or to one of those places, never to the page above.

### Removed

- The Sync button a plugin could show after a build. moss only sends posts out to other platforms and never fills the folder from them; pages that came in earlier stay as ordinary pages. A manifest's `imports` key is still read without error.
- **`moss-build` API:** `MossEvent::DeployWaitingForBuild`. Nothing emitted it; a publish's stages arrive on `deploy-progress`.

## [0.15.29] - 2026-11-22

### New

- A channel plugin's copy job names the site the post lives on (`site.url`, `site.name`), and a long article carries the page's plain text (`article.text`, without its title or link back), so a network that keeps an article as a record of its own can store the full text and point back to the site.
- A plugin can sign with ECDSA P-256 in `crypto.subtle` (generate a key, export it as a public JWK or a PKCS#8 private key, import it back, sign), so a sign-in that binds its tokens to a key on the computer, as Bluesky's does, completes in moss.
- A channel plugin can state the longest article its network holds (`max_article_chars` in its `syndication` block); a longer page goes in the next form the channel takes.
- A page that opens with a wide picture directly above its only `# Heading` shows that picture as its banner, as if it were written inside `:::hero`: window-wide under the header, loaded first and used as the share picture, its description kept for screen readers. A picture is wide when it is wider than tall and at least 1200 pixels wide. A logo, a portrait or a smaller picture stays in the text column with its caption, as before, and so does a picture with a width word (`![Harbour|body](harbour.jpg)`), a caption line under it, text between it and the heading, or a page with a second `# Heading`.
- `moss root <file> --json` also says what an editor shows beside a page: its address on the site, whether it is a draft, whether it is published and changed since, where its copies went, and the settings it takes from a folder's `cascade:`. `moss describe --json` lists moss's own shortcodes with their attributes, for completion in an editor.
- A channel whose accounts live on many servers, such as Mastodon, names the account's server when its sign-in completes, and moss takes a `syndicated:` address on that server as the channel's copy without a server setting.
- A place-typed kind with `landscape = "detail"` draws its maps from the pack in the folder's `.moss/maps/` (`landscape-<sha256>.bin.br`, checked against the digest in its name). A pack still in the cloud is downloaded before the site publishes; a missing or damaged one is a problem under `--strict` and stops `moss deploy`, and the build draws moss's own map meanwhile.
- `moss migrate --apply` gives a place-typed kind `landscape = "detail"` and copies moss's place-map pack into `.moss/maps/`, so the site's maps stay as they are once moss stops carrying the pack. It never replaces a usable pack already there, and a second run writes nothing. Until a site is migrated, its builds say so.
- In the Obsidian plugin, the preview pane's header has two buttons while a page shows: "Open in browser" opens that page in your browser (also the command "moss: Open in browser"), and "Publish this folder" hands the previewed site to the moss app, whatever note is open.
- A theme that still uses a class, `data-*` value or `--moss-*` property moss no longer writes gets a build warning that names the release it went in and what to use instead, or says nothing replaces it. Before, a renamed property fell back to the browser default with no message, and a class that left without notice was reported only as "not a moss component".
- A short note can continue an earlier one: write `in_reply_to: "[[name]]"` in its frontmatter, and every page of the thread shows the others, the earlier ones above its title and the later ones after its body. A stream listing shows a thread as one unit, folded to its first part and last two when it is longer than three. `in_reply_to` can also name a post elsewhere by its address, shown as "In reply to" above the page, and any page field now takes an address as well as a page of the site.
- Every site has a JSON Feed at `/feed.json` beside `rss.xml`, with each article's summary, picture, tags and language. Once a page is published its item keeps one id through renames, so a reader can tell a new article from an edited one.
- Settings choose the site-wide asset folder with the system folder picker, and refuse a folder outside the site.
- For a network with no posting API, its plugin can put a long article into the network's own editor in moss's browser panel: the text is pasted at once and each picture lands in its place.

### Changed

- A page that no other form of a channel takes goes as its title, the `description` from its front matter and its link. A description that does not fit whole is left out, and moss no longer quotes the page's opening in its place.
- A publish right after a build, with nothing changed since, no longer makes every page again: it keeps the pages nothing changed, as `moss build` does. The first build after a publish still makes every page.
- A site on moss hosting takes its address from what the hosting service answers at publish, kept in `.moss/state.toml`, instead of always assuming `<site>.mosspub.com`. The next build writes that address into canonical links, `og:url`, the sitemap and feeds, and `moss deploy` prints it; a build still makes no network request. An authored `[site] url` ranks above it as before, and a folder that has not published since updating keeps the assumed address.
- The plugin catalog shows each plugin as a tile with a round logo. A circled plus at the logo's lower left adds it: it bends into a ring round the logo while it installs and closes into a circled minus.
- A folder holding two files whose names differ only by letter case or accent encoding, two pictures or videos that would publish under one name, or a `[site] url` and `[site] domain` naming different hosts builds again, as it did before 0.15.21. The build keeps one file of each pair, the same on every computer, and `url` over `domain`, and counts a problem naming both, so publishing stays refused until one is renamed or removed.
- The built site is kept on your computer, in its cache folder, instead of in `.moss/build.nosync/` inside the site folder, so a synced folder (iCloud Drive, Google Drive, Dropbox) no longer holds thousands of generated files. The first build of a folder moves the old output out, and the preview opens on the last build at once when it can. Use one version of moss on a computer at a time: an older one still builds into the folder. If the system clears its cache, the next build makes the site again.
- When moss signs in or publishes, it tells the hosting service which computer it is running on: a random key kept in moss's local app data on that computer, different for each folder, with the kind of computer (MacBook Pro, a Windows PC). Nothing is refused or asked because of it, and a CI run sends none. The privacy page says what is kept.
- `cols=`, a grid's `---` divider and `sidebar:` still render as their current spelling and now give a note naming it instead of a problem, so `moss build --strict` passes a folder written for an older moss. `:::apply` and `:::toc`, which no longer render, stay problems and name the release that removed them.
- What a build knows only about one computer (file hashes and stats, the preview server's token, each page's filled bytes, the last comment refresh) now lives in moss's cache folder on that computer instead of in the site folder. A copied or moved folder no longer carries facts that are wrong on its new disk, and a sync client no longer uploads a copy of every page when the stylesheet changes. The first build after updating moves what an older moss left there. Stores on the computer drop what no folder or moss version still uses.
- A program that writes through the preview server finds its token file from the server's stderr: each time the server publishes a token it prints `HTTP carrier token file: <JSON-encoded path>`, also with `--quiet`. The file is no longer under `.moss/build.nosync/`.

### Fixed

- A theme that lays out its own header by flattening `.nav-right` (`display: contents`) keeps that layout above 20rem, and a long site name there wraps when the theme sets `white-space: normal` on it instead of being cut off; at 20rem and narrower moss places the name as on any header. Since 0.15.28's work on the header, moss moved the search and theme buttons up beside the site name whenever the links did not fit on one row with it.
- A theme that keeps its header to one row (`flex-wrap: nowrap` on `.nav-content`, often with a fixed height) no longer has its links drop below the header onto the page when they do not fit. They stay on the row and scroll sideways inside it, and an open submenu still hangs below the header.
- `moss build --serve` on a folder with nothing new since the last build prints the preview's address again ("Preview server ready! Access at …"). Since 0.15.27 it said only "Unchanged since the last build."
- Before a publish, moss no longer warns that folders such as `/assets/` will go offline. This came up after a publish from a ready-made folder, or after the attachment folder was set to `assets`.
- In a site folder kept in Google Drive or another cloud-synced folder, the open preview no longer builds the whole site again when the sync app marks a picture it has just uploaded. On Google Drive that happens a moment after every write, so a picture added, or a folder opened for the first time, cost a second full build.
- The preview's page panel no longer says "Preparing…" for about 20 seconds after every save. The page was already up to date; the panel was showing moss waiting for a pause in typing before it keeps a copy of the site for publishing.
- A picture among an opening hero's words, such as a title drawn as an image, loads with the page and at high priority. It used to wait until after the first paint, so on a slow phone it appeared seconds after the rest of the screen.
- Each dash of the contents list in the left margin is a 24-pixel target, the size accessibility guidelines ask for; the dashes were 20 pixels apart.
- On a phone, a header with a breadcrumb trail no longer jumps when the page finishes loading: it keeps its height, and only the search, language and theme buttons move up beside the trail. A trail that just fits one row no longer pushes those buttons below it. A theme that resizes those buttons sets `--moss-nav-toggle-size`.
- Signing in to a channel whose plugin stores its token under a name with `:` (Matters keeps one per account) works on Windows. Secret and key names are now stored under a file name Windows accepts, the same on every computer; tokens and keys stored by earlier versions on macOS and Linux keep working, and signing out removes both copies. A name may be any text up to 128 bytes except one containing `/`, `\`, NUL or `..`, or a Windows device name such as `con` or `com1`; each character other than an ASCII letter, digit, `.`, `_` or `-` counts three bytes or more toward a limit of 200.
- A comment that a plugin fetches during a build now appears on the page in that same build. It used to appear one build later.
- Setting the attachment folder to `assets` no longer stops a published site's `/assets/` addresses from answering: they keep forwarding to the home page, as they do without the setting.
- A sign-in that shows its own page in moss, such as a server picker, no longer stops after a minute while the page is open: moss waits for the person until the page closes. When the sign-in ends, its page closes with it, so a click can no longer go to a sign-in that has already stopped.
- On a window wide enough for the contents list in the left margin, scrolling back up anywhere in a long page brings the floating bar, without its sections button while that list is on screen. The bar used to stay away until the end of the article, so it seemed to appear only at the bottom of the page.
- A copy of a site opened on another computer, or downloaded again, shows its pictures' colour placeholders in the preview at once, instead of decoding every picture again to find them.
- A feed reader gets each article as a reader of the page sees it: the title is not repeated at the top, and links and pictures work in RSS readers too.
- In the Obsidian plugin, the preview follows the open note and updates after each change, bringing the line being edited into view. It opens beside the editor instead of in the right sidebar, and folders that hold `.moss/` carry the moss mark in the file tree.
- The places explorer's world map no longer stays blank, showing only the water colour, after the browser drops and restores its drawing surface under memory pressure.
- Chinese pages name moss 青苔 in the footer's GitHub link label and in two build messages; commands and paths keep the Latin name.
- A folder's language follows what its files say now. It used to keep the language it was first given until a file was added or removed, so two computers could publish the same folder in different languages.
- An empty folder's home page shows the same site name before its first page as after it: `my-site` reads "my site" from the start.
- Opening a folder in the file tree's breadcrumb opens only that folder, not every folder above it.
- The asset folder control in settings keeps its shape in a narrow row instead of shrinking to an empty circle.
- `moss history --restore --at` takes the commit a version's row in `moss history` shows, not only the version id. An id that starts with the text still wins, and a commit shared by two versions is refused as ambiguous.
- The site's Versions screen lists the site's saved versions. It showed "No versions yet" however many there were.

### Removed

- The `at_sign_in` setting flag. A channel asks what its sign-in needs inside its own sign-in page; a manifest that still declares the flag draws the field as an ordinary setting.

## [0.15.27] - 2026-11-19

### Fixed

- A folder that holds only files, such as pictures, downloads or a JSON file another service reads, no longer gets a blank page with the folder's name and a sitemap entry. Its files are served as before; a folder gets a page once a page sits somewhere beneath it.
- What moss knows only about this computer (which files it has hashed, which cached copies it has checked, the preview server's token) is kept on the computer, outside the site folder. Deleting it costs one re-read of the files and never changes a page. The first build after upgrading moves what an older version left in the folder.
- A link card shows its page's title, description and picture the first time a folder is opened in the app. A card for a link moss had not fetched before stayed a bare address for the whole session, and was published that way, unless an earlier session had fetched it.
- A publish fetches the link cards its pages still show as bare addresses, and rebuilds the pages that show them, before it ships. A card whose fetch was still under way after opening the folder, or had failed, was published as a bare address.
- In the preview, a picture that wasn't ready when its page loaded appears as soon as moss has it, without a reload; one whose first request failed stayed on the placeholder until its smaller sizes were made. A picture on its way has one look in the preview, light or dark and under Reduce Motion: the moving grid over the picture's own shape, with a thin edge in the text colour. The grid stays until the picture has loaded.
- A link card whose page has no picture takes no room for one, so the card starts at its words. A card whose picture moss hasn't fetched yet keeps the picture's place with a thin edge, and the preview's moving grid fills it until the picture arrives. Both used to show the same grey box. In a grid where other cards have pictures, a card without one keeps an empty box, now with the same edge as a waiting picture, a little stronger than before.
- A link card whose picture did not download gets it later. A picture that timed out, or whose server failed, is asked for again by the next publish and, while the folder is open, every five minutes; the card keeps its title and its box meanwhile. A picture that is gone, or is not a picture, leaves a card with no picture, which closes up. Such a card used to keep an empty box until its link was fetched again from scratch.
- A page embedded in another (`![[Data]]`) shows its own embeds there too: a CSV table, a note, a folder listing. They were drawn on the embedded page itself but showed as plain links on the page that embeds it, and the build reported nothing.
- In the preview's address bar, the arrow keys move the highlight through the suggested pages again, and Enter opens the row that is highlighted. A wheel or trackpad over the suggestions scrolls them, not the page behind.
- When the cloud service holding a folder stops sending its files, the opening screen names it: "Google Drive isn't sending files." with "Quit Google Drive and open it again." under it (the same for Dropbox, OneDrive and Box; iCloud Drive, part of the system, gets no quit). It used to say "Downloads have stalled" whenever nothing had arrived for 90 seconds, which a slow but working download also triggered. The opening screen no longer repeats the folder's path in a tooltip; the button beside it shows the folder.
- At 0 files the download meter on the opening screen shows nothing lit. It used to draw a line across the whole meter, which read as a full bar.
- A build that a newer one overtakes stops making pictures' smaller copies and is not shown; the newer build makes them. Saving several times in a row ran one such pass per save at once, each on a full core, for minutes after the last build ended.
- A page whose first paragraph ends a line with a backslash (a markdown line break) no longer shows the backslash in its automatic description.
- A picture added to a page in the editor shows in the preview at once. When the page was saved before the copy landed, it said "Picture not found" until moss noticed the new file, up to 20 seconds later.
- When a picture a page shows is moved or renamed, the editor no longer asks for it at the address it left. That request failed, and the picture could show as broken for a moment.
- A picture moved or renamed in the editor's file list is shown at its new place in the preview at once. The preview kept "Picture not found" until the folder was next noticed as changed, 20 seconds or more.
- On a page with a styled section (`:::{.band}`), clicking a block in the preview opens the editor at that block's line again, and `moss doctor` names the right line. Every block after such a section was two lines late.
- In the plugin catalog, a channel stays where it is after you add one, so the next press lands on the channel you meant. Added channels moved to the front on each press, and a second press could remove a channel you had just passed.
- The + under the channel pill stays a plus while the catalog is open, and the + at the end of the settings tabs says "Install plugin".
- A channel that only posts copies, such as X, Substack or LinkedIn, no longer opens a sign-in when its folder opens while it is signed out; it asks when it posts, and in its Settings row. Opening the folder used to bring up Matters' sign-in instead, and `moss build --strict` failed with a warning that the channel's content would be skipped, though none was. A channel that brings content into the build, like Matters, still opens its own sign-in once.
- When a picture has no alt text, the build's note suggests `![describe the image|](pic.jpg)`, the form that writes alt text. It suggested `![describe the image](pic.jpg)`, which on a picture alone on its line becomes a visible caption with empty alt text.

### New

- A theme can style the link-preview card moss draws for a page with no picture: `--moss-share-card-bg`, `--moss-share-card-ink` and `--moss-share-card-muted` colour it, `--moss-share-card-picture` places a picture along its right edge, and the card uses the theme's heading face when the theme hosts it as a `.ttf` or `.otf`.
- `header=over` works on a full-width band that opens the page (`::: {screen header=over}`) as it does on an opening hero: the site header lies over the band's pictures, its ink is read from every picture in the band, and the header passes the pointer through to the band's links. On a band that is not the page's first block it does nothing.
- A channel signs in through its own sign-in page in your browser, and its settings page shows the account it signed in to, with Sign out. Mastodon asks which server first, already filled in with mastodon.social; nothing else is typed in.
- A channel plugin can make your domain your identity on its network: from one setting in its `[services.<plugin>]` table, moss writes the proof on every build, a file under `.well-known/` such as Bluesky's `atproto-did`, a `rel="me"` link to your profile, or Mastodon's `fediverse:creator`. A build with `--no-plugins` writes them too, and a proof the last build served that is now gone is named in the build's output.
- For plugin authors: `contributes.identity` declares those proofs, and an `acct` setting holds an `@name@host` address.

### Changed

- A folder's plugins are trusted once, for the folder. The first time a folder carrying plugins moss didn't ship is opened, one question asks "Trust <folder>?": Trust runs every plugin in it, now and later, and Open without plugins leaves them off, with a "Plugins off" chip, the channel rail and Settings → Plugins as the ways back. Plugins used to be approved one by one, and could ask again after any edit to their code. The answer is kept on the computer, never in the folder, so a folder passed on carries no trust with it; `moss build` reads the answers the app recorded, and `--allow-plugins` still runs a folder's plugins without one. Code moss ships, or whose exact bytes the plugin registry lists, needs no trust.
- `moss build --no-plugins` keeps what plugins declare as data (elements, published settings, identity proofs) and skips only their code, so a CI build publishes what the app's build does.
- Opening a folder in the app that hasn't changed since moss last built it shows the last build at once instead of building it again: on a site of about 400 pages the preview is ready in about a second, with half the memory. A build that runs while the app sits in the background is no longer slowed by macOS's App Nap, so the first edit after a quiet spell shows about as fast as any other.
- In the editor, the picture's line shows the focus point's position as the dot is dragged or moved with the arrow keys. It is written to the file once, when the dot is let go, and one undo takes the whole move back.
- A social network's button works only on an article, as the email's does; on the home page and other folder pages it is grey. A folder's channels are no longer set from its page; a `cascade: syndicate:` list in the folder page's front matter still applies to the posts under it.

## [0.15.26] - 2026-11-17

### Fixed

- A picture already published keeps the sizes it was published with. Since 0.15.21 each build made and uploaded a new 1200-pixel-wide copy of every published picture; a picture added since the last publish still gets every size.
- Replace… on a picture works in the browser editor: the picked file is uploaded and its reference written. It used to upload the file and leave the reference as it was.
- A right-click on a picture no longer offers the grid's settings or the theme rules that style it; the grid's row (now Columns) stays for the grid's own area, and theme rules show while internal files are shown.
- The series navigation at the foot of a page shows an arrow and the neighbouring page's title, without a "Previous" / "Next" word (上一个 / 下一个 in Chinese) above each title. A screen reader hears the direction word before the title, and the links carry `rel="prev"` and `rel="next"`. `.moss-series-nav-text` and `.moss-series-nav-label` are no longer emitted; a theme rule that targets them now matches nothing, and the build's theme check says so instead of pointing to the v1 migration page.
- In a grid listing, a folder card whose count is hidden (`children_count: false`) shows its folder's `description:` under the title, as a page's card does. It used to show the title alone.
- A theme stylesheet brought in by `@import` has the fonts and pictures it refers to published under names that change with the file, like those in `style.css`, and `@import "fonts.css"` without `url()` is renamed the same way. Such a sheet kept pointing at the plain names, so a font replaced behind it could be answered from an old copy.
- Selected text is tinted with the site's accent colour. The tint was moss's green whatever accent a theme set.
- Bold text is bold in a font the theme hosts as Regular and Bold only. moss asks for it at weight 480, which a browser draws in Regular when the family has no face from 401 to 500; the build now sets `--moss-font-weight-strong` to the family's lightest face above 500 unless the theme sets it. Headings keep the weight they drew. `--moss-font-weight-strong` is new: the weight of `strong` and `b`, a comment's author and a callout's title.
- A captioned picture without alt text that opens in the picture viewer takes its caption as its alt text. It was named by an `aria-label` while keeping `alt=""`, which marks a picture as decorative, so accessibility checkers reported a focusable picture marked presentational.
- In a folder whose page sets `url:`, an HTML page you delete is named before a publish, in the dry run and on the receipt, and a picture keeps its old sizes answering while it stays. moss looked for these files under the folder's own name instead of the address the folder is served at. A page deleted before the first publish with this version is not listed yet.
- Hiding many comments at once while another hide or a sync is writing them finishes the whole list. Since 0.15.25 it could stop partway with "the file kept changing under the lock".
- Under `moss build --serve --watch` and in the editor, a picture added while the preview is open shows as its original until its smaller sizes are made. It showed as a broken picture until then.
- The lock files that earlier versions of moss left in `~/.moss/locks`, one for every folder they ever built, are removed in the background after a build, a few hundred at a time. A machine that runs many builds could hold about a million of them.
- In a card grid, a listing or a `:::grid` of pages, the covers of the first four cards load with the page, and the first of them is fetched at high priority. Only the first cover loaded at once, so a cover further along the first row, often the page's largest picture, waited for lazy loading. A page that opens with its own picture keeps every card cover lazy.
- In a site folder kept in Google Drive or another cloud-synced folder, a picture encoded again on a machine where the cloud already holds its file no longer writes that file again, so the sync service does not upload it a second time. On an evicted Drive copy of a large site, a 120-second preview had re-uploaded 756 files.
- In a site folder kept in Google Drive, iCloud or another cloud-synced folder, a picture whose optimized copies are still in the cloud has them downloaded instead of made again, and its metadata is not written back when nothing changed.
- Saving a page while pictures are being made no longer renders the whole site over and over. A build that joins pictures another build is already making now waits for them before it finishes, so on a 250-page site one edit during a picture batch renders the site 3 times instead of 13, with about a third less CPU time and 100 MB less memory.
- A page saved while a folder's first build is running shows as soon as the preview starts watching, not after the picture batch has finished.
- When new pictures or picture sizes finish, as on the first open after an upgrade that adds a size or after you add a picture, only the pages showing them are rendered again, not every page: 45 pages instead of 315 on one site.
- The search panel keeps its border all the way round when it shows no results. The line under the search box lay on the panel's bottom edge and covered the bottom of the border and of its focus ring.
- Opening a folder whose files are still arriving from Google Drive, iCloud or another cloud service builds as soon as the files arrive. moss used to wait up to a minute after each arrival before trying again, so such an open could take several minutes.
- After a reader subscribes, the form shows a check mark and the word at the button's height, ending where the button ended. The word used to float in the middle of the row.
- The Obsidian plugin leaves a vault that is not a moss folder alone: it underlines nothing, explains and completes no fields and reads no site files until the vault's own folder holds `.moss/`. It checked every vault as if it were a site. A moss folder inside a vault, below its top level, is not checked yet.
- A page with no `title:` is no longer reported as missing one, in the Obsidian plugin or the editor: moss takes the title from the file name.
- A page's long copy for Substack, X, LinkedIn or Matters keeps its links working: a link to another page of the site or to a footnote leads back to the site, as its pictures already did.

### New

- `[members] reply_to = "desk@example.org"` in `.moss/config.toml` sends readers' replies to the site's mail (the subscribe link, the welcome letter, newsletters) to that address instead of the owner's sign-in email. On mosspub.com hosting it is handed to the host privately and appears in no published file.
- Every listing says what its cards stand for: `data-list-holds` on `.moss-cards` is `entries` (pages), `collections` (folders and terms, each with a count) or `mixed`, and `data-list-axis` (its order) is now on list and summary listings too, not only on grids. A theme can style a listing of folders apart from a listing of pages.
- Right-clicking a picture in the preview offers Replace picture…, Set focus point (where the page crops it), Edit description and Show in file list, each acting on that picture in the editor, then Edit this page at the picture's line, Copy picture address, the page's address and Open in browser. Of two pictures on one line, the one clicked is the one acted on, and a picture in a gallery is reached too. The browser editor shows the same menu.

### Changed

- On a site with `floating_nav = true`, a page whose sections hold little text, such as two headings over a card grid and a few links, no longer gets the floating nav island or the contents ruler. moss decides from the page's text: the island stays where at least two sections each hold 80 words of paragraphs, quotes or list items. Under `header = "none"` such a page keeps its controls without the sections button.

## [0.15.25] - 2026-11-16

### Fixed

- A page whose `children:` names a folder, such as an archive listing every post, is no longer drawn again on every build that changes nothing.
- A subscribe or comment form whose bot check never loads or never answers shows its error after 20 seconds, and pressing the button again tries again. The button kept spinning for two minutes. A reader who is shown the puzzle still has two minutes to solve it.
- A link preview is not fetched from a name that resolves to a private or link-local address. Only an address written as numbers was refused before.
- A YouTube video on a page plays from `youtube-nocookie.com`, so the page sets no YouTube cookie until the reader starts the video. An existing `youtube-nocookie.com` address in a page is recognised as a YouTube video too.
- A transparent picture scaled down for the page has clean edges. The colour hidden under its transparent pixels used to bleed into the edge, drawing a grey fringe.
- A link in a `:::grid` cell finds its page's card when its address has spaces inside the parentheses (`[Title]( /work/ )`) or a title after it, as the same link does in a paragraph. The cell used to stay a plain link, with an "Unresolved link target" warning or none.
- In the editor, resting the pointer on a folder embed's path (`![[Termine/|when:upcoming]]`), or on an embedded page's name, opens no card. The card only repeated the path. A page property whose value is shown whole has no tooltip repeating it.
- A picture whose address has a query of its own (`pic.png?v=2`) keeps that query when the preview refreshes it, and a picture addressed with a fragment (`icons.svg#mark`) is refreshed.
- `panel=none` and `panel=auto` on a hero, and a closing picture's measured ink, work for a picture in a folder whose name is not plain ASCII (`活動/assets/art.jpg`). The picture was not found for measuring there, so the words kept their tinted panel and nothing was reported.
- A word a `:::grid` or `:::gallery` does not read outside its braces is reported instead of dropped: `:::grid 2 wide` warns that the word goes inside the braces (`:::grid 2 {wide}`), and so does a word after them (`:::grid {wide} 2`). `:::gallery 3 wide` keeps its three columns.
- A theme that writes its colours in `oklch()`, `oklab()`, `lab()` or `lch()` has them in `/_moss/tokens.json` as hex. They were left out, so a newsletter for such a site, which reads its colours from that file, came in moss's default colours; the browser's theme colour and the web app manifest used moss's page colour too. A colour outside sRGB is brought into it the way CSS Color 4 maps one. On any site, the text colour moss derives from a folder's `color:` can shift slightly for a saturated accent, since it now uses the same mapping; it still meets 4.5:1 contrast.
- The editor's suggestion list shows about thirteen rows before it scrolls, as the field menu does. It showed four. A suggestion with no glyph (a block's name, an attribute, a width) starts at its text, with no empty space before it.
- In Safari, several tabs open on one `moss build --serve --watch` preview all finish loading after a rebuild. With seven tabs some stayed loading without end, and a tab sometimes reloaded twice.
- `moss build` fails when it could not write the site: it prints "Build failed: the site was not written." and exits 1. It used to print "0 problems" and exit 0 while the folder still held the site from the build before, so a script that read the exit code went on with a site that lacked the latest edits. The same now holds when the build's background work failed or its output could not be verified.
- `moss deploy` says "Build failed: the site was not written." when its build could not write the site, before it refuses to publish. It used to print "0 problems" first.
- A picture is converted by the next build after its conversion crashed. A crash before the picture was reached left it marked as being worked on, so every later build in that session skipped it and the page kept the unconverted original.
- A build in one folder no longer disturbs the pictures another folder is converting in the same session. It could make the other folder convert a picture twice, or drop a notice about a picture there.
- `moss import` run again on a folder counts the pages it wrote apart from the pages the folder already had: `0 page(s) imported, 47 already in the folder`. A crawl used to say it imported every page again, and an export said 0 with no count of the pages kept.
- Publish no longer waits without end after part of a build crashed. A crash while copying the folder's files, converting an image or a video, or in the render, left the folder marked busy, so every later publish in that session sat at "waiting for background build tasks" until it timed out.
- The button that sets a domain's records up at its DNS provider is offered only where the provider will write every record moss asks for. At a provider holding an older copy of moss's records it wrote two of them and left the rest.
- On macOS a folder with many files at its top level is watched as soon as it opens. With 300 files it took a minute or more, and changes made meanwhile waited for the 20-second check of the folder.
- A page deleted soon after it was put back is noticed when the operating system does not report the delete. It kept being served until the page was put back again, when two builds had started within the same second just before.
- The preview's right-click menu copies and opens addresses without `_t=…`, which came along once the preview had reloaded the page or a picture.
- A page renamed while it is open in the preview is shown at its own address. The preview sometimes opened it at `…/index.html`, and Copy page address copied that.
- `moss doctor --surface` counts a class written on a grid, gallery, hero or buttons fence (`:::grid 2 {.tall}`) as used in pages. It called such a class "used nowhere".
- Publishing after a build that failed is refused: "Nothing published — the last build failed. Change a page to build again, then publish." When a build failed, its background work failed, or its output could not be written or read back, a publish used to send the site as the build before it left it, without the latest edits and without saying so. A build stopped on a file still downloading from the cloud is refused the same way until the file arrives. `moss deploy --dry-run --json` reports it as `build_unfinished`.
- An edit to a post in the site's feed updates the editor's preview in place. It used to reload the whole page.
- A page made or renamed in the browser editor in the first second after it opens is built at once. It used to wait until the folder was noticed as changed, up to 20 seconds.
- `moss build --serve --watch` opens a folder at once while a plugin is still reading its files, and fills each page in when the read ends. It used to wait for the read.
- With the caret on a hero's picture far down a long page, the outline of what the page keeps now appears on the picture. It was missing until the caret was moved away and back.
- After a hero's words are dropped at start, centre or end, the box over them stays and takes the next drop. On a busy computer it could disappear until the caret was moved away and back.
- A quotation fills the text column. The browser's own 40px margin stood on each side of it, so on a phone a quote was set in a column about 22 characters wide.
- A deleted page stops being shown in the preview. Its address kept answering with the old page when the page was deleted within 20 seconds of the last build, or while a folder that had been open only briefly was closed.
- In the editor's light theme, muted text (hints, counts, secondary labels) is darker and now meets the 4.5:1 contrast of WCAG AA on the page ground and on raised surfaces; it was 3.75:1.
- In the dark theme a menu has a thin outline, the address bar's list is raised like the other menus, and muted text in a menu meets 4.5:1.
- A newsletter is not sent for a post the published site does not show. Publishing a post whose file says `draft: true` no longer opens its email and says the newsletter was skipped, and sending one the last publish left out says to publish the site first; the email used to go out linking to a page that was not there.
- A newsletter's list of recent posts links each post at the address the site serves, and leaves out pages the site does not show. It used to build each address from the file's name and list whatever the folder held, so a post with its own address was linked at a page that did not exist, and a draft or a post written since the last publish could be listed.
- A newsletter's "Read on the web" link opens the post. It used to open the site's home page, and links in the post written relative to it pointed there too.
- A site with a comment server also gets the build that renders only what changed. The record of the last comment refresh, rewritten by every build, was counted as something a page reads, so such a site rendered every page each time.
- `syndicate:` takes the name a network goes by as well as its channel's id, ignoring case, so `syndicate: [x]` posts to the X channel (`xcom`). Such a page was told no channel named x was set up. A name two channels go by posts to neither, and the publish says which two.
- `moss deploy --dry-run` prints the length of an article copy's text. The line read "would post as long ( characters)", with no number.
- `moss deploy --prebuilt --dry-run` counts and lists every file the publish would remove. It counted only pages and files with an address of their own, so a replaced file under `_moss/`, such as a renamed plugin copy, read as "remove 0 files" while the publish removed it.
- A heading whose id is named with `{#id}` shows its permalink mark on hover wherever it stands: on a page too short for marks, the home page included, and in a `:::grid` cell. It showed none there. `[site] heading_anchors = false` still turns every mark off, and `moss describe` lists the setting again, saying that `true` is the default and adds no marks.
- The ↗ after a linked collage picture's title, and after the address on a page that lives on another site, is drawn as text in the link's colour. Where the site's fonts have no such arrow, some browsers drew a colour emoji instead.
- The selected ＋ and the gear sit exactly on the ends of the toolbar; the selected circle used to cross the toolbar's outline.
- When a folder is open in another moss app, the app's "could not open" screen says so and what to close. When the preview could not start for another reason it says that, instead of "The build stopped before the site was ready". The server's own message is under Details.
- A folder that an editor plugin or the command line is previewing opens in the app: the earlier preview hands the folder over even while a page of it is open in a browser, and that page reconnects to the app's preview. Before, the app could be refused and show "could not open".
- When a folder cannot be served because another moss process has it, the message names that process's address, kind, pid and version only when it answers as the folder's server, and otherwise says the folder is already served by another moss process. It no longer prints "already served at  by Server (pid 0, moss unknown)".
- Try again on "This page is taking longer than expected" ends the wait: when its build finishes and the page is still not there, the preview shows what is at that address.
- The create menu offers a page's version in another language only when it has none. A version linked by `translationKey` under a different file name was not counted, so the menu offered one and making it failed. The refusal now names the page that is the translation: "This page is already translated: <file>."
- When making a page fails, the log now carries the reason the message gave.
- In the app, the message that answers your own command (Send Logs' "sending" and "sent") shows at once while the preview is still preparing a page. It used to wait for that screen to clear, so a wait that never ended never showed it.
- In the app, the Edit button no longer stays beside the open editor when Preview features are on.
- ⌘K pressed right after a click on a link's address or a picture's path keeps its card. The card lost its fields and buttons a moment after it opened.
- The buttons on a link's or picture's ⌘K card can be read in dark mode. They were pale grey words on a pale grey button.
- The red underline on a missing picture stays on the file's name. On `![[slide.jpg|800x450]]` it widened to the brackets and the size a moment after the page opened, where resting the pointer shows nothing.
- The width buttons on a picture's ⌘K card wrap onto a second row. They ran out past the card's edge.
- A picture written with a query or fragment after its name (`photo.jpg?v=2`) is found: it was reported as missing and stopped the publish.
- A page that opens with a `:::hero` of only a picture, directly followed by a `# Heading` with the page's title, shows that heading once. It was printed twice on a page that is not in the navigation: the injected title above and the body's heading below. HTML comments at the top of the page no longer change this: above that hero, above a `:::hero` that holds the `# Heading` itself, or above the `# Heading` alone, the title was printed twice and is now printed once.
- A `# Heading` inside an HTML comment is not read as the page's heading. On a page in the navigation it replaced the page's title, and when it was the only one the page showed no title at all.

### Changed

- A build of a site with many old addresses is faster when little or nothing changed: the forwarding page at each old address is no longer read back and looked up on every build.
- A build of a site with many pictures is faster when they have not changed: each converted picture's fingerprint is remembered instead of being read again on every build.
- A build of a site with search is faster after a small edit: only the search files the edit changed are written again, where every one of them, several hundred on a large site, was copied on each build.
- A build after an edit checks the files it keeps from earlier builds with one look at each, where it took about four: on a large site with many pictures that part of the build takes less than half as long.
- On a phone, the return arrow of a footnote in the open notes drawer scrolls the page to the place that cites it and leaves the drawer open, with that place in the part of the page above the drawer. It used to close the drawer. Dragging the drawer down or tapping the page still closes it.
- Before a publish, moss names only the pages you wrote that would go offline: a markdown page, an HTML page or a notebook's page, and an old address of one of them that stops forwarding. Generated files (feeds, sitemaps, cards, QR codes, calendar files, `llms.txt`, picture and video renditions) and the folder's other files (pictures, stylesheets, scripts, downloads) are no longer named and no longer hold a publish. A file that was for members and would be open to everyone still holds it. `moss deploy --dry-run` says "Pages going offline" and counts the other removed files without naming them; its JSON `pending_removals` and `change_set.removed` hold the same pages, while `transfer.removed` still lists every file. After a publish the CLI prints "Pages taken offline:". `RemovedAddress` loses `withdrawn_by`, and `WithdrawnBy` is gone.
- Pictures are scaled down with the processor's vector instructions: a site's first build spends about a tenth less CPU time and a tenth less memory on its pictures. A picture converted by this build differs from the same picture converted before in a few pixels; pictures already converted are kept.
- After a moss update that changes how pictures or videos are converted, an unchanged picture or video keeps the file it already has while that file still fits the page, so the next publish uploads it again only when it must. Every picture and video ladder used to be converted again and uploaded with new bytes at the same address.
- In the editor, a picture inside a `:::` block and a hero's picture are drawn small below their line at all times, so the text no longer moves when the caret reaches a picture's line. The focus point is a dot on that picture, with an outline of what the page keeps; it replaces the second picture and the line of instruction that appeared under the line. Drag the dot, or press ⌥⏎ (Alt+Enter) on the line and move it with the arrow keys (Shift for steps of 10). A hero written with a bare path (`:::hero cover.jpg`) is drawn without a dot; write it as `image=` to set its focus point.
- Resting the pointer on a picture drawn in the editor, or on its path, no longer opens a card repeating the picture. ⌘K on an embedded picture's line still opens the card with its fields.
- In the editor, dragging the dot no longer repairs a picture line whose focus point was left in its address (`(photo.jpg|focus:20%,62%)`): that line names no file, so no picture is drawn for it. Move `|focus:20%,62%` from the address into the brackets by hand.
- A copy whose send was cut off is posted again only when its network says outright that there is no such copy. A channel plugin that answered "nothing found" now leaves the copy waiting, as it does when the network cannot be asked, until `moss deploy --retry-copies=<channel>`; the channel's next release answers in the new way.
- A copy handed to you to post yourself is found and recorded once you post it, not only when the network kept a draft of it. If it cannot be found it stays handed off. `moss deploy <folder> --retry-copies=<channel> --copies-of=<file>` hands that page's copy to you again (`--copies-of` sends only that page's copies); `--retry-copies` alone leaves handed-off copies as they are.
- A copy stays with the account it was posted from. While a channel is signed in to another account, moss does not look it up, post it again, edit it or delete it; the publish says so once, and the work goes on when that account is signed in again. This applies to channels whose plugin says which account is signed in.
- For plugin authors: `find_copy` answers `copy: { absent: true }` when the network says there is no such copy; any other answer without the copy now means moss cannot tell. A channel can export `copy_account`, answering `copy: { account }`. The `handoff` form is gone: a channel that hands copies to the author declares `teaser` and answers `handoff`, as before.
- The build names, in a note, each `.js` or `.mjs` file under a members `cascade:`, since scripts there are published to everyone, and `moss deploy` and `moss deploy --dry-run` give their count and the first. Put members-only data in a CSV or JSON file.
- The ＋ in the app's toolbar opens a page of channels only: the places a copy of a post can be sent, each named under its icon, with the ones already added first. Hosts are added from Deployment, and every other plugin is behind "Other plugins" under the channels; that link is marked when one of them has an update, was withdrawn or waits to be allowed.
- A plugin's settings page has a Remove action.
- In the toolbar a channel that is not selected keeps its logo's colour; only a selected channel carries the circle.
- A `moss build --serve --watch` that waited for another moss process and then takes over the folder prints its address line again, since the port can differ.
- A new page shows in the preview at its own address before anything is written in it. Since 0.15.21 a page with no text and no fields built nothing, so the preview waited on "Preparing this page" without end. Giving the page its title brings the preview to its new address at once: the rename asks for its own build, where it used to wait for the folder to be noticed as changed, up to 20 seconds. A page made in the editor (a new page, a copy, one from a template, a translation) shows in the preview at once too. The empty page is still never published and is in no listing, feed, sitemap or menu; `moss list` gives its reason as `empty`, and a publish that links to it says the page is empty. An empty home file (`index.md`, `README.md`, or a note named after its folder) still builds nothing, so its folder keeps the index moss generates. A published page whose file turns up empty still stops the publish as a lost address. For an app embedding the engine: `CommandHost::changed` is required; `ops::watch::hand_off` implements it.
- In the editor, the number of files a page can't find shows once, on the page. The breadcrumb used to repeat it on every folder up to the site; a folder now shows a number only while it is closed in the file list, and otherwise only the amber tint that leads to the page. The number on the open page is a button: each press moves the caret to the page's next missing file.
- A picture the editor can't find says what was looked for ("No file named slide.jpg in your folder. The site can't be published without it."). Its ⌘K card offers the same picture under another extension when the folder has one, Choose a file…, and Remove, which takes the line with it and comes back with one undo. The width buttons are not shown for a file that is not there.
- In the preview, a picture or other media file that is not in the folder is a box reading "Picture not found: slide.jpg". It was an empty frame of the size asked for with that size as its caption, a broken image, or a bare link.
- For plugin authors: `moss describe` no longer lists the `syndicate` hook, which moss no longer calls. A channel posts through the copy hooks (`publish_copy` and the others listed there).
- An edit saved in moss's editor shows in the preview without waiting for the computer to report the change to the file: the save asks for its own rebuild. That report took anywhere from a twentieth of a second to five seconds, and sometimes never came until the next periodic check.
- A page renamed in moss's editor is seldom built twice. The computer's report of the same rename used to build the site again on most renames.

### New

- A channel's `copy_account` can answer that it is signed out (`signed_out: true`) and give the account's name (`name`); a signed-out channel's copies wait until someone signs in, and moss remembers each channel's sign-in on this computer, outside the site folder.
- A channel plugin can make its article form depend on a setting (`long_setting` in its `syndication` block), for a network whose articles only some accounts have. With the setting off, a long page goes out in the next form the channel takes.
- A program that starts `moss build --serve` can set `MOSS_STOP_ON_STDIN_CLOSE=1`: the preview then stops when that program closes moss's standard input or exits, however it ends. The Obsidian plugin sets it on macOS and Linux, so its preview no longer keeps running after Obsidian quits. The guide's "Starting moss from another program" has the details.
- A site on your own network can be imported by giving its address or its name, for example `http://192.168.1.20:2368` or `http://nas.local:2368`, and the report says it is on your network. Any other private address a page names (an image, a stylesheet, a sitemap), whether written as a number or as a name that leads to one, is not fetched, and the report lists each one under "Not fetched".

### Removed

- The `delete_copy` channel export. Deleting a post leaves its copies on their networks, so moss never calls `delete_copy`; a channel that exports it can drop the function.


## [0.15.24] - 2026-11-13

### New

- A `members: subscribers` page is now also built whole, under `_gated/` at the same path, and the publish lists it with its public version as the fallback: a host that checks membership serves the whole page at the page's own address to subscribers and the public version to everyone else. moss's hosting is sent these files only when it says it enforces the gate; every other host gets the public versions, and the publish says so. A page or file that was for members at the last publish and would now be open to everyone refuses the publish until you accept it (`moss deploy --accept-removals`). In the app, the check before publishing lists those addresses and says how to keep them for members.
- A folder's `cascade: {members: subscribers}` now covers the data files beneath it as well as the pages: a CSV, JSON, PDF or other file there (not a picture, video, audio, notebook, stylesheet, script or font) is published only as a members-only copy under `_gated/`, listed in the publish with who may read it, and a host that checks membership serves it at its own address to subscribers. A host that cannot is sent no gated file, and the publish says so. A page anyone can read cannot embed such a file: the build stops and names it. No folder may be named `_gated`.
- `moss import` reads a WordPress export (Tools → Export → All content): `moss import <export.xml> <folder>`, or `moss import <address> <folder> --export <export.xml>`. moss crawls the site first, so published pages keep the body visitors see, page-builder pages included, then adds from the export what the public site does not show: drafts, private pages, custom post types, dates, categories and tags, the menu, the media library and old addresses as redirects. A page the crawl could not see is written from the export. Authors are written by display name, never by login or email address; comments are counted, not imported. Exports over 128 MB are refused.
- A `--recursive` import carries the site's look as moss design tokens in `.moss/theme/style.css`: its fonts, with their files copied into the folder, its text, background, accent, link and muted colours in light and dark, and its base text size, line height and heading weight, each only where it differs from moss's own and only when the folder's stylesheet sets none of its own. A site with no dark scheme is set to light. What no token can say is listed as `design not carried:`.

### Changed

- In the editor, a hover card opens only when it has something the line does not show: resting on an external link opens nothing (⌘K still offers the address, Open and Unlink), a page link's card opens only when that page has a description, and the "⌘-click to open" line is gone. In the dark theme the cards are dark again; they had turned pale under light text.
- The warning about a theme colour set without a dark value is no longer shown on a site whose `color_scheme` is fixed to light or dark, which never shows the other side.
- `moss deploy` says to update moss when the server no longer accepts this version, instead of a bare API error.
- Every menu in the app and the editor has one shape: the right-click menus, the Host and domain pickers, the slash menu, the field menu behind the chip bar's +, link and file completion and the address bar's suggestions are a rounded box with rounded rows. Each had corners, padding and a border of its own, and completion was a square grey list.
- `moss build`, and the first build of `moss build --serve --watch`, no longer render every page when only some pages changed since the last build. The build compares the folder with what the last one recorded: every file's size, times and, when those cannot vouch for it, contents; every file under `.moss/` it must read (the configuration, the theme, redirects, data, plugins); the environment variables that reach a page; the build's own `--site-url` and `--no-plugins`; and the moss version. When only Markdown pages moved, it renders those and the pages that show them, as a watch rebuild does; anything else renders the whole site. The day a build is as of now counts as one of those inputs on every path, so the first build on a new day renders every page once, and a watch rebuild after midnight no longer carries pages that still list yesterday's upcoming events. On a site of 315 pages, a build with nothing changed went from about 3.2 s to 2.2 s, one with a single edited page from 6.7 s to 5.7 s, and the first build of a watch session from 2.4 s to 1.4 s. A publish still renders every page. For an app embedding the engine: `BuildTrigger::Unobserved` asks for this; `Full` keeps rendering everything. `MOSS_NO_INCREMENTAL` turns it off.

### Fixed

- Importing a site again into the same folder no longer writes a `name 2.md` beside each page: a page whose `origin:` names the same address keeps its file and its text and gains only the descriptive fields it lacks (never `draft`, `members`, `nav` or `weight`, so a field you removed stays removed), and a failed fetch's stub is replaced once the page imports.
- The email a publish opens for a post's subscribers starts from the post as that publish put it on the site, so an edit made while the site uploaded waits for the next publish instead of reaching subscribers.
- A page from `moss build --serve --watch` that is open in an ordinary browser tab reloads when the site is rebuilt. Only the preview inside moss was refreshed before, so the tab kept the old text until it was reloaded by hand. In such a tab the reload key, the menu on a right click, every link and a click on a picture work as on the published page. Tabs opened on this computer share one connection to the preview server, so any number can be open at once.
- A click, a double click or a right-click row in the preview reaches the page's own file when the editor shows another one (the footer, the stylesheet, a page the preview has left): a double click or a menu row opens the page at that place, and a single click no longer highlights unrelated lines in the other file.
- Inside a grid column or a hero, a click in the preview highlights the paragraph clicked and a double click puts the caret on it; both took the whole column or hero, so the caret landed on its first line.
- Right-clicking inside a grid column lists "Grid settings" once; the column was listed under the same name.
- An import drops a page builder's spacer paragraphs and writes a looping strip's repeated pictures once; an alt that is the picture's own file name (`DSC_0042`) is no longer shown as a caption; and a page that opens with its own title as a heading takes it instead of a composite search-engine title.
- `moss deploy --email` (and any command that waits for a sign-in link) stops as soon as the link has expired and says so: "The sign-in link sent to <address> expired before it was opened. Run the command again with --email to get a new link." Before, it kept checking, then reported that the service could not be reached.
- Editing a page in the preview no longer strips the margin notes, the selection popover, the mobile selection bar or the link-preview card: they stay after each edit, and a footnote reference still shows its margin note instead of jumping to the end-of-page list. Before, they were gone until a full reload.
- Checking a site name reports a failed check as a failure, where it used to say the name was taken.
- The editor no longer marks a folder embed as a missing file when a folder's own page lists its folder by name (`events/events.md` writing `![[events/]]`). The build already read it as that folder's listing. Renaming the folder now renames it in that embed too (`![[dates/]]`), where it used to leave the old name.
- A new page whose file name is not spelled like its address, such as `untitled 2.md`, made while `untitled.md` is still there, opens in the editor. It showed "No page to edit" and stayed that way.
- An article copied to a network keeps its pictures and formula pictures. On a channel that stated no picture limit, such as Matters, each was replaced by its alt text.

## [0.15.23] - 2026-11-12

### New

- `moss import` brings in a Ghost site from its own export (the `.zip` or `export.json` Ghost downloads from its settings): every post and page with its full text, drafts included, tags, authors and the addresses Ghost served them at, with members-only and paid posts kept as such. The member list never enters the folder; it is kept in a private directory outside it, for the step that moves readers.
- `members: subscribers` (or `paid`) on a page keeps its body out of everything the site publishes (the page itself, listings, feeds, search, the sitemap, share cards, email and the archive) and shows a subscribe notice in its place, in the site's language. `cascade: {members: subscribers}` on a folder's page applies it to the folder's pages, and a page's own `members:` wins (`public` opens one page). A declaration moss cannot read with certainty, or a folder page it has not read, counts as members-only.
- A folder that `moss import` writes members-only pages into gets `min_moss_version = "0.15.23"` in `.moss/config.toml`, so an older moss that does not know `members:` refuses to publish it instead of publishing those pages whole.
- Publishing a site with members-only pages from any of moss's publish routes sets the folder's minimum moss version, and refuses to publish if it cannot be written, so an older moss cannot publish those pages whole.
- A card with a picture cover carries the picture's width over its height as `--item-cover-ratio` in its `style`, so a theme can lay cards out by each cover's shape (a row of covers at one height, say) without script.
- `chrome: none` in a page's frontmatter draws that page without the site's header, floating nav island, footer and skip link, for a landing page that stands alone. The page keeps its title, the search, language and theme controls at its top, and the colophon; `<body>` carries `data-chrome="none"`, and a theme takes the controls away there with `--moss-controls-display: none`.
- A plugin named `booking` that declares `public_data` owns `[services.booking]`: moss's own booking reader switches off for that table, so the plugin's own keys draw no warning and moss writes no `booking` object into `/_moss/commerce.json`. The build prints one line saying so.
- A country map can show the reader's own date in its "As of" stamp and panel: `as_of: today` under `country_map:`. The date is written in the page's language; a reader without script sees the page's `date:`, or the day of the build when the page has none.
- A `##` or lower heading whose section holds only folder embeds is left out while every one of those embeds lists nothing, so a section of posts or upcoming events can be written before its first entry exists; the build prints a note naming the heading's anchor, and the heading appears with the first page.
- `children_listed: here` on a folder's home keeps the pages under that folder out of the listings that flatten the folders above it (the site home's whole-tree listing, an ancestor's `children_depth: all`, an archive of the home), while the folder's own listing, feed, search and sitemap keep them. A folder of short posts no longer floods the home.
- A bare embed of the page's own folder (`![[./]]`, or the folder by name) places the page's own listing at that spot instead of after the body, so a home can list its articles and then show a heading and a folder embed below them. An embed with options, and any embed on a page that draws no listing of its own, stays a plain embed.
- A folder can show its pages whole with `children_style: stream`, or `style:stream` in a folder embed: one column, each page's title as a heading when it has one of its own, then its body and its date as a link to the page. For short dated posts, a changelog or a page of quotes; a page that lists a folder itself is drawn as a row. Pictures load lazily and are capped by `--moss-stream-media-max`.
- `search_engines: false` on a page asks search engines not to index it (`noindex`) and leaves it off every listing, feed, the sitemap, `llms.txt`, tag pages, hover previews, the places map, the photography and video pages and the site's own search, and it posts no copies to channels. On a folder's home it covers every Markdown page in the folder, generated folder pages included, which then only listings of the folder itself show, and a folder above holding nothing else gets no generated page, so a page reached only by its link stays that way. A raw `.html` page whose head says `noindex` is left out of the site's search as well as the sitemap. A draft's photos and videos no longer appear on the photography and video pages.
- A row in a folder listing with no page behind it (`partial: true`, `listed: true`) can link to a file or folder on the site, with a site path in `external_url:` such as `/reports/annual-2025.pdf`, so a listing can carry a PDF or a hand-made HTML folder beside its pages.
- A page can draw its terms as links under its title: `line = true` in a `[terms.<key>]` table gives one line per field, each name linking to its term page in the page's own edition. Only a place-typed kind does this by default, so no site changes, and `[terms.tags]` or `[terms.authors]` may now leave out `fields` and keep their built-in field. `moss describe` lists the keys of a `[terms.<key>]` table.
- A folder can close every article in it with one file: a `partial: true` page with `slot: before-article-end` is drawn at the end of each article in that folder and the folders beneath it, the nearest file winning, and never in feeds, search or email.

### Changed

- The macOS `moss` download is 1.1 MB smaller.
- A page with `nav: true` inside a folder whose home page is also in the nav bar is now listed in a submenu under that folder's entry, instead of as its own link in the bar. The entry stays a link with a button beside it that opens the list (keyboard and touch work, Escape closes); deeper pages join the same list. A page whose folder is not in the nav bar stays a top-level link, and a site with no such pages is unchanged.
- A `[NOTE]` line no longer names the moss module that wrote it, and the note for a `panel=none` hero is one line per hero: the worst ratio its words (and its credit) reach with what they need, the widths and the themes, then what to do.
- Update moss on every device that deploys the site. Copies blocked by an unsuitable edit now have an `unavailable` record state; older moss versions cannot read those records and leave that work unsent. Added fields on other copy records do not make them incompatible.
- Copies sent to networks now choose the first fitting form: a short post, a thread, a whole article, then a teaser, whether or not the page has a title. Edits keep the form already posted and report when the earlier version must remain.
- Copies carry pictures and formula PNGs with alt text, within each network's limits. Article footers name the original site and follow the page's language; `link_back = false` globally or per channel turns off optional backlinks, while teasers keep theirs.
- A page with link cards shows a saved edit sooner: a build no longer copies, decodes and encodes each card's picture again when the files encoded from it under the current settings are already cached.
- moss accepts the plugin catalog only when the registry's own key signed it. A catalog or kill list served without its signature, or signed by any other key, is refused and the copy moss already has stays in force, so a mirror or a hijacked address can hold back an update but never forge one.
- A picture on the line after a paragraph's text, or before it, with no blank line between, is its own paragraph, as if the blank line were there, and several picture lines together make a row. An italic line under the picture stays its caption. Without one, a standard-markdown picture's alt text stays alt text and does not become a caption, while a wiki embed's pipe text is its caption, as on its own line. A picture that shares its line with words stays in the text. A picture split out this way can now be a page's social card or a list's cover.
- A folder whose `.moss` a sync service renamed, such as `.moss 2`, or that moss set aside after it was published, is put back by itself when nothing else can be meant, from the app and from the command line. While the folder is still arriving from the cloud, moss asks for the files it needs and waits, and never starts a second site beside it.
- A build run from the command line no longer reads each page's cached copy again to check it: what an earlier build checked is trusted while the file's size, modification and change times and inode still match.
- A build no longer injects and saves every page again on a large site. The cache cleanup, which starts once the cache has grown enough, could not see the finished pages the cache keeps and deleted them, so the next build redid them all, which grew the cache enough to delete them again. It now keeps the pages the last build used and clears the ones from a style you have moved on from.
- A page no longer links automatically to its syndicated copies, including hidden markup and comment reply links; each copy links back to the page. Copy records remain available for deduplication, edits and deletion.
- A publish with nothing to upload now still sends the copies a post newly names, and ends with its check that the site is live.
- When a folder and a folder inside it set the same `cascade:` key, a page now takes the nearer folder's value. Before, the outer folder's value won, so a site that sets one key at two levels can change.
- A page with many footnotes builds faster: moss finds each note's text in one read of the page instead of one per note. A page with no `description:` whose opening paragraph cites no footnote is no longer parsed a second time to find its description.
- **BREAKING (`moss-build` API):** `ActionPanelOpened` carries `login: Option<LoginKind>` (`matters` or `ghost`) in place of `is_login_browser: bool`, so a host tells which sign-in a browser panel shows by its kind rather than by its title.

### Fixed

- In the editor, the `members` and `search_engines` fields show a hint like every other field; they had none.
- An event's `start` and `end` in the editor's page properties open a date picker with an optional time beside it, instead of a plain text box. A date alone stays a date; adding a time writes `YYYY-MM-DD HH:MM`, and a value that was not changed is left as it is in the file.
- A PDF, picture or other file opened in the editor stays in its viewer. The preview follows to the file's own address, and the editor took that address for a page moss generated and replaced the viewer with "No page to edit".
- A picture declares the width it is drawn at in three more places, so a browser that cannot measure it first (Safari, and every browser for the page's first picture) no longer enlarges a file that is too small: in the column of a `content_width: wide`, `full` or `screen` page; in a grid with a ratio (`:::grid 2 5:7`) or `mid=N`, where it declares the grid's widest cell; and as the cover of a page's card in a `:::grid` cell, which declared a listing card's width however wide the cell was. A collage's pictures declare half the collage's width, which is its lead tile's.
- After a click on the page in the preview, a saved edit shows in it. Clicking text focused the page's main area, and the preview then kept the old text there until it was reloaded.
- The create menu lists a template that a sync client had left in the cloud. In the app the file could not be read, so the menu showed no template at all and said nothing.
- An event page whose `start` is still empty, or written in a form moss cannot read, is no longer listed under `when:past` (or `children_when: past`). A new event made from a template showed up among the past events until its date was typed. It is in neither the past nor the upcoming listing until it has a date; a listing with no `when` shows it as before, and a page with no `start` at all still counts as past. The build names each page it leaves out: an empty `start` as a note, one it cannot read as a problem.
- A shortcode written between the lines of a raw HTML block with no blank lines around it (`<div>`, `:::grid`, its cells, `:::`, `</div>`) is rendered in place. The page used to show an empty comment where it stood.
- A raw `<img>`, `<video>` or `<audio>` tag whose `src` names a file that is not in the folder counts as a missing file when publishing, like a Markdown image's. The publish used to go out with the broken picture.
- A publish refused for missing files names each one with the source file and line that asks for it, in `moss deploy --dry-run` too, instead of only a count.
- Markdown written inside a raw HTML block (`<pre>`, `<script>`, `<style>`, or any block opened by a tag, up to its blank line) no longer counts as a missing file when publishing: the page shows that text as written.
- On a `content_width: screen` page, a picture in a top-level grid or band asks for a file as wide as the band it is drawn in. It asked for one sized to the text column, so a first picture, and every picture in Safari, was enlarged from too small a file.
- A picture in a grid of two or more columns asks for a file as wide as the window on a phone, where the grid is one column. It asked for a fraction of that, so a first picture, and every picture in Safari, was enlarged there. A collage, a scroll row and a vertical site keep narrower cells on a phone and fetch a larger file than they draw.
- Form controls, scrollbars and an SVG picture that recolours itself for dark mode follow the page's theme instead of the OS setting (`color-scheme` on `<html>`). Safari still gives a picture the OS setting. On a dark page an embedded page that declares no colour scheme is drawn on white, not over the page.
- A hero with `panel=auto` or `panel=none` is read only where its words are: an ordinary hero's words box as wide and tall as its words, or the `--moss-hero-content-width` a theme sets, and on a phone only with `mobile=overlay`, where the words are over the picture. A dark patch the words never reach no longer keeps their panel or puts a note in the build.
- A hero with `header=over align=top` sets its words below the site header, on a phone with `mobile=overlay` and from 48rem, instead of under it.
- A picture in `footer.md` fits the page's width; one wider than a phone used to widen the whole page sideways.
- A faded closing picture (`fade=top`) with a `max-height=` is that tall on a phone too, and grows there only as far as its words and the room below them need. Before, a phone gave it at least 38rem whatever the cap, so a footer picture capped at 400px stood 608px tall on a phone, with or without words.
- Plugin `fetch` honors `redirect: "error"` without contacting the redirected address, and `redirect: "manual"` returns the redirect response. The default still follows redirects.
- A folder embed (`![[Notes-src/|limit:1]]`) or `more:` naming a folder whose home sets a different `url:` now finds it, and the embed draws its "More →" link to the folder's address; before, the embed listed nothing or lost the link. A folder with a non-ASCII name and an ASCII `url:` works the same.
- A hero's words still sit on their tinted panel, but the panel's edge now fades into the picture over 2.5rem on every side that faces it, instead of cutting the picture with a hard line. On a phone under `mobile=overlay`, or wherever a theme widens the words' box, that edge used to read as a dark band across the photo. The words stay on the solid panel, so their contrast is unchanged. `--moss-hero-panel-feather` sets the fade's width, and `0px` restores the hard edge; a theme that clears the panel (`background: none` on `.moss-hero-content`) gets no fade.
- The Previous, Next and folder links of a series point at a page's clean address (`/letters/second/`), like every other link moss writes, instead of its `index.html`.
- In a folder sorted newest first, a series now runs oldest to newest, so Next opens the newer page and a reader can go through it in the order it was written. Pages that share a date keep their order.
- `moss import` rewrites a link that redirects off the site, such as a click-tracking short link, to where it leads: the off-site address, or the `mailto:` or `tel:` address it names. Before, a link to the old host was left, which dies with the old site, and one that redirected to a mail address became a "Page Unavailable" page that the post linked to. A redirect that returns to an address already visited now says the site redirects it to itself in a loop.
- `moss import` drops the `?ref=<the site's own host>` that some platforms add to every outbound link. Other parameters and the `#fragment` stay, and a `ref` naming another host is left alone.
- `moss import` turns a platform's tag archive into the page of that tag. A page titled like a tag that imported pages carry, and that declares itself a listing (a `CollectionPage` or `Series` in its structured data, or a `tag` or `category` class on the page), is written with `tag_page:` and its description as the body, so moss draws the list of tagged pages and `/tags/<tag>/` forwards to it. Before, it was an ordinary page holding a flat copy of every post card with root-relative links.
- `moss import` turns a blogging platform's link-preview card into one link, `[![](picture) Title](address)`, with its description on the next line and its publisher row dropped. Before, the card became a link whose text spanned several paragraphs, which showed as literal brackets, and a card pointing inside the site was not rewritten to the local page.
- `moss import` keeps a heading with a line break as one heading: `<h3>Step 1.<br>Find the room</h3>` is written `### Step 1.<br>Find the room`, where the second part used to fall out as a paragraph.
- `moss import` keeps every post of a page that lists posts as several `<article>` cards inside one container, when the cards share a class. Before, only the first card was imported.
- Selecting across wrapped list items highlights every letter to the end of each row; the highlight used to stop about a letter short of the right edge on some systems.
- A small image written in a hero's words, such as a logo inside a link on a closing picture's last line, stays inline at its own size. Before, it was taken for the hero's picture: it grew to the full width and, on a phone with the words over the picture, sat on top of them.
- `moss build --strict` reports a badly named template once, and counts it as one problem. Before, it was often reported twice.
- A site's `tagline` can be placed again, for example as an eyebrow above an article's title. Existing `[fields.tagline]` declarations with `type = "text"` keep working.
- For plugin authors: a plugin can declare a custom element under `contributes.blocks`, placed with a `:::<name>` fence around ordinary markdown. moss emits the element with its validated attributes and the fence's body as children, and loads the plugin's script and stylesheet only on pages that use it. No plugin code runs at build, and the body stays when the plugin is missing or the script does not run.
- For plugin authors: `contributes.public_data` publishes the values a plugin names by path (`cancel.late_percent`, `services.*.name`) from its own `[services.<plugin>]` table as `/_moss/extensions/<plugin>.json`, for its element to read in the browser. Anything else in that table, at any depth, is left out with a warning.
- For plugin authors: `contributes.site_settings` draws a plugin's settings in its tab and writes each change into the site's own `[services.<plugin>]` table, refusing any key the manifest does not draw, at any depth, and keeping the file's comments and order, so the same keys stay editable by hand. Settings can be nested (`object`, `map`, `array`), a number can be shown in larger units (`scale`, `unit`), `actions` add a button that makes a signed call to one of moss's services, and top-level `translations` show the manifest's words in the reader's language. `public_data.fill` publishes the address of a moss service for the site when the table leaves that key out.
- A booking offer's service may say `charge = "hourly"` or `"fixed"`; without it the kind is still read from the keys present.
- Dragging the focus point of a markdown image (`![a view](photo.jpg)`) in the editor writes the position where the build reads it, after a pipe in the brackets: `![a view|focus:20%,62%](photo.jpg)`. It was written into the address, `(photo.jpg|focus:20%,62%)`, which names no file, so the picture stopped loading on the page and stayed broken until the line was corrected by hand. Dragging the dot again on a line left that way repairs it.
- In the editor, opening a page from the file tree and then clicking through to the home page in the preview brings the editor to the home page's file. The editor used to keep the other file open while the preview showed the home page.
- On a Mac, the ＋ button in a folder whose name has a capital letter (`Termine/`) keeps using the folder's template for every new page. After the first new page it opened the next one without the template, because the new page was handed to the editor under a lowercase spelling of its folder.
- Reader comments and plugin icons are cleaned with a newer release of the HTML sanitizer (ammonia 4.1.9), which closes a way for script hidden inside embedded SVG or MathML markup to survive cleaning.

## [0.15.22] - 2026-11-11

### Fixed

- Saving a page shows in the preview sooner again on a site with link cards. 0.15.21 rewrote and flushed each card's picture details on every build, even unchanged, which cost about 7 ms a card on every save; a build now writes them only when they change.
- On a Mac, marking a site folder that is a git repository with moss's icon no longer risks emptying the repository's local ignore list (`.git/info/exclude`): when that file can't be read, moss now leaves it as it is instead of rewriting it with only its own line.

## [0.15.21] - 2026-11-09

### New

- On a Mac, every full build marks the site's folder with moss's leaf in Finder, from the command line as from the app; before, only a publish from the app did. Each Mac draws the icon from its own folder icon, the icon file is kept out of iCloud Drive, Google Drive and Dropbox and out of git, an older moss icon is redrawn and an icon you set yourself is left alone.
- The desktop app says when it is out of date, quietly. It looks for an update at launch, about once a day while it runs and after the computer wakes, and offers each new version once. A downloaded update then waits on one line in the launcher, "moss update ready · Restart"; Settings shows the version you run and the one waiting, and says when moss couldn't check for updates for three days. A folder that needs a newer moss offers the update on its own notice.
- A site can be served under a path, such as `https://example.edu/~alice/`. `url` under `[site]` in `.moss/config.toml` is the site's address, path included: every link, picture, stylesheet and script the build publishes is put under that path, and search and link previews find their files there. `url` replaces `domain`, which is still read when `url` is absent; `moss domain link` writes `url` and removes `domain`, and a folder whose two keys name different hosts stops the build with a message naming both.
- `moss site transfer <folder> --to <email>` hands a site published to the moss host to another account. That address gets one link by email and accepts from it within 72 hours; nothing moves until then. The site keeps its address, files, subscribers and history, and once the transfer is accepted this folder's key can no longer publish it. With `--keep-publishing` the receiver can also take this folder's key, on a separate button, so the folder keeps publishing the site as them; this is refused when the key also publishes another of your sites. `--dry-run` shows what would move (the site, its domains, its subscription) and sends nothing, `--cancel` withdraws a pending transfer so its link stops working, and `--json` prints the result as JSON. A site whose billing, or a domain bought through moss, has to move first is refused with a sentence that says so.
- The moss plugin for Obsidian now runs on Obsidian mobile as well as desktop. On every device it checks the open note with moss's own rules (frontmatter errors, unknown fields, shortcode problems and links that lead to no note, each on its line), explains fields on hover and completes field names, including those an installed plugin adds, without the moss CLI. "Preview this page" shows the note as moss renders it, with the site's theme (`.moss/theme/style.css` and the sheets it imports), in a side pane that updates after each edit; it shows the page itself, not the site's navigation or listings, and runs no site scripts. Building, previewing and publishing the whole site stay on desktop, through the moss CLI and app. Install from source by building the plugin and copying `main.js`, `manifest.json` and `styles.css` into the vault; it has no release yet and is not listed in the community plugin directory. See the [installation instructions](packages/obsidian-moss/README.md#install-from-source).
- For plugin authors: a deploy hook's context now has `site_dir`, a read-only folder holding exactly the files in `site_files`, copied for that one call (a reflink where the disk supports it) and removed when the call returns, and `index_file`, a path beside it for `GIT_INDEX_FILE`. A deploy plugin no longer reads the built site out of `.moss/`, and the next build cannot change the files under it while it publishes. One plugin publish of a folder runs at a time: a second shows "Waiting for another publish of this folder…" until the first is done, and a copy left by a publish that crashed is cleared by the next one.
- `moss edit --serve` serves the editor and preview to any browser, on this computer or another device, and signs this machine in by itself; `--no-browser` or `--port` serves it too, without `--serve`. `--no-browser` prints a sign-in link and QR code for another device instead, and behind an HTTPS proxy `--public-url` names the address it is reached at; `moss guide editing` walks through both. `moss sessions` lists browser sessions and revokes one or all of them.
- The engine announces `SourceContentChanged` with the paths of the pages (and the four `.moss` sources the editor reloads) whose bytes the watcher saw change, before the rebuild starts, so an editor reloads a page another program rewrote without waiting for the build, and even when the build fails.
- moss-core can check and render one page from supplied values, with no build or filesystem access, for hosts such as a phone app or Obsidian on mobile: `page::check_page` reports frontmatter errors, unknown or malformed shortcodes and links that resolve to no file, each on its line in the file, and `page::render_page` renders the page against the site's file list, with `page::preview_document` wrapping it in the published article shell with the site's CSS. `schema::compose_schema` builds the site's schema from values (declared name-list fields, plugin fields, plugin listing styles), and the CLI and the desktop app now use that same function. See the [moss-core 0.23.0 API notes](crates/moss-core/CHANGELOG.md#0230---2026-11-08).
- A row in a folder listing needs no page: a file with `partial: true` and `listed: true` is listed in its own folder (the folder's page and every `![[folder/]]` embed) with its title, picture and card fields, drawn without a link, or linking to an http(s) `external_url:`. Nothing else publishes it: no address, sitemap, feed, search, prev/next or page count. A row that does not link no longer lights up under the pointer.
- `==words==` highlights them: they render as `<mark>`, in the theme's `--moss-color-highlight` (a pale yellow by default, a dark one in the dark scheme, the system colours under forced colours), as in Obsidian.
- Hosts can serve the editor on an isolated UI origin behind HTTPS or a reverse proxy, with a one-time sign-in link carried in the URL fragment and revocable browser sessions that expire after 30 days of inactivity. Active sessions renew without signing in again; revocation also closes their event streams. A signed-in device or the local token-file client can mint a fresh link for another device.
- Editors can share save-conflict decisions, source-folder policies and file-tree construction through moss-core’s `source_edit` API. It works on supplied values; the host still performs file reads and writes, history and trash operations. See the [moss-core 0.23.0 API notes](crates/moss-core/CHANGELOG.md#0230---2026-11-08).

### Changed

- Headings no longer break inside a word with an automatic hyphen, in German, Dutch, Danish, Norwegian, Swedish or Finnish, where a long compound on a phone came out split in two. They keep whole words, as in every other language; a theme that wants hyphenation sets `hyphens: auto` on its own headings.
- A `moss build` or deploy, and the first build after the desktop app starts, no longer read every page, stylesheet and script twice to find which pictures they name: the last build's reading is kept in `.moss/build.nosync/cache/memo/` and only files changed since are read. On a 319-page site a build that changed nothing went from about 1.97 s to 1.84 s. The desktop app and the `moss` command line cannot use each other's reading, so the first build after switching between them reads every file once.
- A build no longer writes again the files whose bytes it did not change, such as each page's QR code, the pages that redirect an old address, and moss's own scripts and stylesheets. Every build used to replace them, so anything that judged a file by its date read it again. On a 319-page site a build that changed nothing went from about 1.8 s to 1.5 s.
- Rendering a page no longer compiles two text patterns for every section of its body, which it did to fix up the paths of pictures and media. On a 5,000-page site the markdown step of a build that changed nothing went from about 0.8 s to 0.1 s.
- A `moss build` or publish after an edit writes only the files that changed into the new copy of the site, as the desktop app already did: which copy was last complete is now kept beside it, in `.moss/build.nosync/generations/`, instead of only in the running app. On a 319-page site a build after a one-paragraph edit went from about 5.9 s to 4.3 s.
- A build no longer reads every cached video again to check it: a video's files that an earlier build checked are trusted while their size, modification and change times and inode still match, recorded per computer in `.moss/build.nosync/cache/verified-video-blobs.json`. On a site of 162 pages with seven videos, a build that changed nothing went from about 6.6 s to 1.4 s. The first build after upgrading reads each cached video once more to record it. Build and deploy records in `.moss/build.nosync/profile.jsonl` also say whether a debug or a release moss made them (`build_profile`).
- A folder whose cache records a sync service keeps only in the cloud gets them back in minutes instead of most of an hour on its first build: moss now asks the system to download them rather than reading them one at a time (an emptied test folder on Google Drive went from 6 min 30 s to about 1 min), and a one-shot `moss build` shows how many are saved before it exits.
- In a folder whose shared cache a cloud service keeps only online, a build no longer waits on each copy it saves into that cache, which it keeps on this computer either way, and a copy that fails is said in the log and counted in the build record. On an emptied Google Drive copy of a 319-page site, the desktop app's first build went from about 48 s to about 16 s.
- A page with no `uid` of its own is built under the same `uid` on every machine: eight hex characters taken from a SHA-256 of its path and contents, where it was a random one kept per machine, so two machines that build or publish a new page before syncing no longer give it two uids. Two pages that claim one uid are settled by which one was published with it, then by `date:`, then by path, no longer by file creation time, which a synced copy resets. A site built with `moss build` and uploaded by another tool never has its uids written into its pages, so a page there without a `uid:` gets another one each time its text changes; give it a `uid:` of its own to keep its comments joined to it.
- **Breaking:** a folder holding two files whose names differ only by letter case (`Photo.jpg` and `photo.jpg`) or by how an accented letter is stored (`é` as one character, or as `e` and an accent) no longer builds, on any machine. A Mac or Windows disk keeps only one file of such a pair, so the site would build differently there. The error names each pair and which file to rename. Before, a case pair was a warning that only `--strict` refused, and an accent pair went unnoticed. Two pages whose addresses clash are reported as before. Each folder is also read in one order on every machine, by name with accents composed, so pages that tie on every sort key keep one order, and the feed breaks a date tie by address.
- **Breaking:** two pictures or videos that would be published under one name no longer build: `photo.jpg` beside `photo.png` (both become `photo.webp`), `photo.png` beside `photo.webp`, or `clip.mov` beside `clip.mp4` (one video player, one thumbnail). Before, whichever file was written last replaced the other, so two machines could publish different pictures from the same folder. The error names both files.
- A sign-in names the folder and its site to the hosting service, so the page the link opens says what is being signed in. A folder copied from another one, whose key is signed in to the other folder's site, is given a key of its own at sign-in, and the copy is kept with the folder's retired keys. A publish the service refuses because the folder isn't signed in to its site now says "My Blog isn't signed in to my-blog.mosspub.com. Sign it in: moss deploy <folder> --email <address>", and `--email` does that; `moss deploy --dry-run` reports the same refusal.
- `moss deploy` says which folder it published and where ("Published My Blog to https://my-blog.mosspub.com — 3 uploaded, 0 removed"), its first-publish refusal is "My Blog isn't signed in to mosspub.com. Sign it in: moss deploy <folder> --email <address>", a taken name says how to choose another, and `moss deploy --help` is under half as long. Standard output and `--json` are unchanged apart from the new `not_signed_in` refusal kind.
- The desktop app says what is signed in and where: the first publish reads "Publish My Blog to mosspub.com" with a "Sign in My Blog to mosspub.com" button, and Settings › Deployment offers "sign in to example.com" in place of "re-verify". That dialog no longer claims that other folders and devices lose access to the site; signing in again doesn't revoke them. German and both Chinese translations follow.
- A build is as of one moment, read once: `SOURCE_DATE_EPOCH` when it is set, otherwise the clock. Whether an event is upcoming or past, and the date an archival edition carries, follow the day that moment falls on in the site's time zone (the home page's `cascade:` `timezone:`, else UTC), so two machines that build one folder on the same day agree. Before, each build read its own machine's clock and zone, to the minute. A review's details are fetched once for each `review_of` address and kept until the address changes, and a link card keeps the title and picture it was first fetched with, or the lack of a picture when that download failed; neither refreshes itself after a day or a week any more.
- A link card's title, icon and picture are kept in the site folder, one file per link under `.moss/data/social/links/`, so every machine that syncs the folder draws the same card instead of fetching its own. A card an older moss fetched moves there on the first build. A card or picture the sync client has not downloaded yet is asked for and left out of the preview, and a publish waits for a build that has read it. To fetch a card again, delete its file (each file names its `url`).
- A copy a publish sends to a channel carries each post as that publish built it, even when the folder was edited or a post deleted while it uploaded, and the publish receipt names the addresses that went live. Each built generation keeps its own list of posts beside it under `.moss/build.nosync/`, removed with the generation.
- A review's catalogue entry is kept per item under `.moss/data/social/reviews/`, one file per `review_of` address, holding only what the catalogue gave (no fetch time, no rating), so every machine that syncs the folder draws the same colophon, and editing a review never fetches its item again. The star rating comes from the review's own `rating:` at each build. The single `review.json` an older moss kept moves there on the first build and is then removed. To fetch an item again, delete its file.
- The desktop app's publish receipt has a Copies line: a summary, then one row per network with the copy's state and the fixes for it, in English, German and both Chinese scripts. The row for the site going live is labelled Website, a copy waiting to be pasted reads "Ready to paste", and a panel that fills the window hides the preview's address bar and divider, leaving the layout button as the way back. When `moss deploy` can't confirm that a copy went out, it says what each way out costs a thread: adding the copy's address to `syndicated:` tracks only the thread's first post, and `--retry-copies` posts again any part of the thread that did get through.
- The bar above the Matters editor during a publish, its Skip button and the Matters sign-in screen's title bar read in German and both Chinese scripts, following the app's language.
- The default fonts now suit the page's language. On a page in any language but Chinese, Japanese or Korean, page, folder and card titles are set in a Latin serif: Source Serif where it is installed, otherwise Charter on a Mac, iPhone or iPad, Sitka or Cambria on Windows, and Georgia or Noto Serif elsewhere. Before, they were drawn in the Latin letters of a Chinese Song face (Songti on Apple devices, SimSun on Windows). Chinese characters in such a title still come from the Chinese faces. Body text on these pages is at regular weight (400) instead of 320, which drew it lighter than regular, and on Windows and Android it is set in Segoe UI or Roboto instead of a Chinese face's Latin letters. A title that runs to two lines sits tighter (line height 1.2, where it was 1.5). A Chinese, Japanese or Korean page looks as before, whether its language is set with `lang:` or `[site] lang` or detected from its text, and Chinese or Japanese in a collage quote keeps the Chinese faces on a page in any language. A theme that sets `--moss-font-heading`, `--moss-font-body` or `--moss-font-weight-body` still wins, but `--moss-font-heading` no longer changes a Chinese or Japanese collage quote; set `--moss-font-cjk` for that. The guide says how a bilingual site gives one language its own faces.
- **Breaking:** `server` is now the name of a host built into moss. A folder whose `[hooks] deploy` in `.moss/config.toml` is `"server"` is refused before anything is built, dry run included: "this version of moss cannot publish to [hooks] deploy = "server" yet". Before, moss looked for a deploy plugin of that name. A plugin named `server` or `moss` no longer loads.
- `moss deploy --dry-run` now asks the server whether this folder’s key may publish its site (`Publishing:` in the text, `owner` in `--json`) and whether another copy published since. A key that is not the owner’s is refused (`not_owner`, with the `--email` fix), as is a newer publish from another copy unless `--overwrite-newer` (`stale_copy`); no answer (offline, a skewed clock) refuses nothing and says why.
- A plugin's `process` or listing hook that moss starts because the site was built may now write only its own storage under `.moss/plugins/<name>/` and its own comment-data file under `.moss/data/social/`; writing or downloading anywhere else in the folder, or running a program, is refused with a sentence naming the plugin and the path. The same hook started by the person (an install, a sign-in, Sync) keeps its full reach. Work a build's run finds but leaves to the person it returns as `offer: { title }` ("3 new posts"): the app shows it on the plugin's task with a Sync button that runs the hook again as the person's own act, and `moss build` prints it with a hint to Sync in the app. A person's run of a plugin waits for that plugin's build runs to finish, and a build skips a plugin the person is running. For plugin authors: a plugin that imports into the folder does it when the person starts it and returns `offer` from a build.
- A publish is now refused when it would put older pages live, as when a sync client restores an old copy of the folder: a page that changed since the last publish to the same place but whose file is older than the one published then, or whose text equals a version published before. The refusal names each page. Restore the current files, or, for a deliberate revert, pass `moss deploy --accept-stale-content`, which accepts exactly the pages found; a revert of a page to exactly an earlier published version asks for it too. New pages, ordinary edits, a first publish and a fresh checkout pass. `moss deploy --dry-run` reports it (`stale_content` in `--json`) and does not take the flag.
- Two sources that publish to the same address (a `url:` two pages share, a page and an `.html` file, two `.html` files, a copied folder's `url:`) are now a build problem naming both sources and the address, so `moss build --strict` fails, and every publish (to the moss host, through a deploy plugin, and `--dry-run`, kind `output_collision`) is refused until each source has its own address; there is no flag to publish past it. A plain build and the preview still render. Before, two pages sharing an address had one moved to a numbered address (`-2`) with a hint on its `url:` field, and a page and an `.html` file at one address kept only one of them. A file named exactly in `[build].passthrough` replaces its page by design and is not reported.
- A Markdown file with no text and empty frontmatter, as a new page starts out, builds no page and no address until it has content; the build log notes "Skipping empty page" with its path.
- A page saved by an editor that writes a new file and renames it over the page, as most editors do, now rebuilds only that page in the preview, as a save in place does. Before, each such save re-rendered the whole site (all 500 pages of a 500-page site for a one-word edit), and on a Mac so did every later save of that page. A save that adds or removes a file still rebuilds the site's structure.
- A build of a large site no longer reads and hashes every built file again to check it before shipping it: a file an earlier build checked is trusted while its size, modification and change times and inode still match, recorded per computer in `.moss/build.nosync/cache/verified-blobs.json`, and a build that changes no media trusts its cached videos, thumbnails and posters the same way instead of decoding them again. On a site of 4,500 files one edit's build took about 7 s less, out of 18.8 s on a busy machine; on a build that changed nothing, the check had been about two thirds of the time spent finishing it. The first build after upgrading reads each source and built file once more to record them.
- An edit in the preview reads less from disk: while it runs, moss keeps what it has learned about each picture (its size, colours and format) and about each built page (its injected parts and the pictures it names), and reads them again only for files that changed. On a site of 416 pages and 903 pictures that took about 250 ms of reading, and about 200 ms of processor time, off each one-paragraph edit.
- `moss build` and `moss deploy` reuse the site's search index when the built pages are the same as at the last build and moss has not been updated, instead of indexing and compressing every page again; on a site of a few hundred pages in two languages that saved over a second per build. A changed, added or removed page indexes the site as before.
- Pictures get a 1200-pixel-wide copy between the 800 and 1600 ones, so a phone showing a picture across its screen downloads that copy instead of the 1600 one: a 2400-pixel hero's copy for a phone goes from 136 kB to about 81 kB. Each picture wider than 1200 pixels is encoded once more; the first build after upgrading encodes only the new copy and keeps the others.
- A place map drawn over a historical map embeds its map picture as WebP instead of JPEG, about a fifth smaller (a 1440 × 1903 crop of a scan went from 1.43 MB to about 1.16 MB), so on a phone it competes less with the page's first picture. The explorer's tiles stay JPEG.
- Each moss program is about 1.9 MB smaller (about 0.9 MB compressed) per architecture: HTTPS now uses one cryptography library, ring, instead of two. Building moss from source no longer needs CMake, or NASM on Windows.
- For plugin authors: `executeBinary` runs only the program moss itself would run for a granted name: a bare name looked up on the PATH, that name in a PATH or standard install folder (such as `/opt/homebrew/bin`), or a tool moss downloaded; any other absolute `binaryPath` is refused, symlinks resolved first, and the blanket `execute_binary` grant follows the same rule. `env` accepts only `GIT_TERMINAL_PROMPT`, `COPYFILE_DISABLE` and `GIT_INDEX_FILE` (which must name a file in the deploy hook's scratch folder, such as `index_file`), and a call that sets anything else is refused, naming the variable. An absolute `workingDir` is used as given and must be inside the project and outside `.moss/`, or inside a deploy hook's `site_dir`; a path with `..` is refused. A program that runs past its time limit is stopped with every process it started.
- Saving a version (`moss history --save`, the Versions panel's "+"), restoring a page or the site, and comparing a version with now no longer wait for a build: they read the site's files as they are on disk, so a site with videos still encoding saves a version at once. A whole-site restore moves to the Trash only pages added since that version; images, notebooks and other files it never recorded stay where they are. A save works the same on a copy of a site that has never been built, such as a synced folder or a fresh clone, and writes nothing outside `.moss/history`. Saving, restoring and comparing first download a file no build has recorded if it is still in the cloud; a file no build has recorded that it cannot read, or one still in the cloud after the wait, stops the save, restore or compare with that file's name, rather than being recorded as deleted.
- A page shows the `#` permalink beside its headings only when at least two of its sections (a `##`, `###` or `####` heading and the text up to the next heading) hold 80 or more words of paragraphs and quotes, so short pages and pages of lists, tables and pictures stay clean. Every heading keeps its `id` either way. The mark now follows the heading text instead of hanging in the margin, and shows at low emphasis on touch screens. `heading_anchors` is no longer a setting; a site that already set it to `false` keeps the marks off.
- The preview command carrier accepts only `X-Moss-Token`; cookies no longer authenticate it, and `/__moss/session` has been removed.
- A saved page reaches the preview sooner: the build tells the preview what changed the moment it shows its render, before search, map assets and media run, and again from the seal for the files written after that, each file named once. The watcher waits 50 ms after a save instead of 250 ms. On a site of 315 pages an edit went from about 830 ms to about 590 ms between saving and the preview being able to fetch it, and from about 910 ms to 680 ms on one thread. For an app embedding the engine: `FileChanged` now comes from the pipeline through `host.events`, twice per shown render with the same `render_seq` (at the show, then from the seal for late bytes and repaired pages), so an app that sent its own `FileChanged` after a rebuild must stop; `PipelineConfig.refresh` is replaced by `rename_pairs`, the watch batch's `(old, new)` source pairs, of which the event's `source_renames` names the ones it applied. The preview client refreshes on every `FileChanged` that names the page it shows or a file the page loads, and no longer on `BuildComplete`.
- A save from a sync client, which renames the new file over the page and touches it a moment later, builds once instead of twice: an event that arrives while a build runs is checked against the bytes that build read, so a touch that changes nothing is dropped and an edit made after the read still builds. On a site of 315 pages the preview settled about 630 ms after such a save instead of about 1,190 ms, and the build work per save halved.
- The editor draws a photo from the copies the last build made of it rather than the original file, so a page of large photos opens faster and uses less memory: the inline picture lets the browser choose among the built copies for the width it is drawn at and the screen's density, and picks up a new copy once the next build is live. It still sizes each picture from the original's dimensions, so nothing moves when a copy arrives, and a photo with no current copy, or changed since the last build, shows the original as before. Opening the image file itself shows the original. For another editor using the preview server, `/__moss/source/<path>?w=<width>` (a width the build makes copies at; another value is refused with 400) answers the widest built copy up to that width, or the narrowest when every one is wider, or the original when none is current; the resolved asset's `rung_widths` lists the widths built, and `?original` asks for the file itself.
- Building or previewing a folder no longer writes into its notes. A first build used to add a `uid:` line to every note with frontmatter, drafts included; now a page's `uid` is written into its frontmatter by the publish that first puts it online, so comments, copies and redirects still follow the page through a later rename. Until then the build keeps a provisional `uid` for each page in `.moss/build.nosync/`, which never syncs. A note without frontmatter gets a frontmatter block holding only its `uid` at that publish. A note edited between the build and the publish is left as it is and gets its `uid` at the next publish. Pages that already carry a `uid` are unchanged.
- A build no longer writes `.claude/skills/moss/` or `.cursor/rules/moss.mdc` into a site because Claude Code or Cursor is installed in the home folder or the site. `moss agents sync` writes them for the agents installed (`moss agents init` does too), and from then on every build keeps them current. Every build still writes `.moss/agents/SKILL.md` and prints where it is, so an agent told to run `moss build` still finds the guide.

### Fixed

- In a folder kept by a sync service, the extra copies of moss's cache that two computers sometimes made at once (`.moss/cache 2`, or a conflicted copy) are folded back into `.moss/cache` at the next build and removed, so they stop taking space and syncing.
- Site search in the moss app stays current on a site that has redirects or a not-found page; before, its search index stopped updating after the first one.
- In a folder kept by Google Drive, moss no longer converts the same pictures again on every build. Drive can keep the build's cache records only in the cloud, and moss used to give up on such a record, or drop it when too many were waiting, so the result was never kept. It now fetches the record, adds the result, keeps what other computers wrote to it, and saves it. The first build of such a folder takes longer while it fetches them; the builds after it are fast. A one-shot `moss build` also waits up to ten seconds at exit for records it is still saving.
- In the desktop app, a notice that waits for you (an update ready to install, a folder that needs a newer moss, a download under way) stays until you close it or press its button. It used to close by itself after a few seconds.
- A site folder whose `.moss` had been put aside under another name (`.moss.removed-<date>`, or a sync client's copy such as `.moss 2`) is no longer offered set-up as a new site, which made a second `.moss` beside its own. When there is one such copy and it can only be this folder's site data (a sync client's copy, or a put-aside copy of a published site, in an ordinary folder with no other site inside it, once the folder has finished downloading its list of files), the desktop app puts it back as `.moss` by itself and opens the site; otherwise it asks before using the copy. `moss` prints the `mv` that puts it back, and when there are several copies, the app and `moss` both name them for you to choose. Answering "Keep this whole folder" when one site sits inside another no longer puts a published site's `.moss` aside, and a site inside opened from that question is checked again before it opens.
- Quitting or restarting the desktop app while it is still saving cache records into a folder kept by a sync service now lets them finish, for up to three seconds and only while they keep landing, so the next build, on this computer or another, does not convert those pictures again.
- In a folder kept by Google Drive or iCloud whose list of files has not arrived yet, the desktop app looks for `.moss` again once the list is in, before it decides the folder holds no site. A folder too deep or too large to check fully is offered set-up again when moss could read the folder itself in full, and refused, with a request to open it again once it has synced, when it could not.
- A folder that has a site, or was signed in, and has lost its sign-in key (`.moss/identity/secret-key`) is no longer given a new key on its next publish, which the hosting service would not accept for its site. `moss deploy` refuses with the command that signs it in again, `moss deploy <folder> --email <address>`, which makes the new key and signs it in; `--dry-run` reports the same refusal as `not_signed_in`. A key that is still downloading from a cloud drive is waited for, never replaced.
- A file whose name stores an accented letter as a letter plus an accent mark (as a sync client may write `é`) is now built, published and edited under the one-character spelling, so every machine gives it one address. Such a file that was published before moves to that address, and the publish check lets the move through, since a Mac disk cannot hold both spellings to keep the old one answering; a link saved to the old address stops working. The editor, `moss expand` and the watcher's change keys find a file under either spelling; history restore and `moss map` on Linux still need the composed spelling.
- On Windows and Linux, shortcut hints in tooltips and context menus read `Ctrl+E` instead of macOS's `⌘E`, the file tree and the folder screen say "Show in folder" instead of naming the Finder, deleting a file says Recycle Bin on Windows, and the editor and app chrome use the desktop's own interface font instead of falling back to Roboto or a generic sans.
- Taking a network out of a post's `syndicate:` list stops moss sending the post there. Before, a copy planned earlier was still posted on the next publish, or a copy already posted was updated. The copy's record is kept, so naming the network again picks up where it stopped.
- A build refused because its folder is missing or empty no longer creates a `.moss` folder in the directory it was run from.
- **Breaking:** `moss plugin install <id> <folder>` installs only into a site's top folder: any other folder is refused with "<folder> is not a moss site root (no site .moss folder here)", and the success line names the site the plugin went into. Before, a folder inside a site installed into that site, and a folder outside every site could find moss's own settings folder (`~/.moss`, or `MOSS_HOME`) above it and install the plugin into that folder's parent without a word. Run without a folder, it still installs into the site that holds the current directory.
- The links in a latest-posts sidebar (`sidebar: "[[Blog]]"` on a page, or `children_in: sidebar` on a folder) now work from every page. On any page but the home page they pointed under the current page and led nowhere. The sidebar's More link is fixed the same way.
- With `[site] header = "none"`, the search, language and theme controls stay on the title's first line until their row scrolls out of view; they left it about a row too early. A theme that changes the controls' size now moves them on the title line by the matching amount.
- When moss hosting refuses a publish because the site would go over its storage limit, or because a newer publish of the same site has started, the publish shows the hosting service's own explanation instead of "API error: 413" or "409" with the raw reply. moss now sends each file's size when a publish starts, so the service can refuse a publish over the limit before any file uploads instead of partway through.
- In the desktop app, the box for editing a hero's words no longer covers the preview the moment you open a page that starts with a hero, or when you switch back to the app; it appears once you put the caret on the hero.
- In the desktop app, Enter in a page's title puts the caret in the page's text. Before, the text typed next could be lost, or the file tree opened a rename of the page and the typing renamed it again.
- Comments you hid stay hidden after the folder gets a new signing key (a copy or clone without its key, a lost key, a site handed over without it); before, every hidden comment showed again at the next publish. The folder now remembers each key it replaced in `.moss/identity/previous-keys.jsonl` and honours hides signed by any of them, while new hides are signed with the current key. When that file was lost along with the key, `moss comments list` and the build name the earlier key, and `moss comments adopt-key <folder> <pubkey>` trusts it again; it refuses a key that signed nothing for this site or signed for another site.
- `moss deploy --email <address>` now signs in a new key on a folder whose site already exists, such as a regenerated key or a site moved to another account: when the publish is refused because the key does not own the site and the key belongs to no account, moss sends the sign-in link, waits for it to be opened, and tries once more. Before, `--email` did nothing there. A key already linked to an account is never sent a link, and a refusal for any other reason sends none.
- Pictures download closer to the size they are drawn at. A gallery thumbnail on a phone takes the copy for its own width instead of the full-size picture (a 110-pixel thumbnail fetched about 230 kB where the 800 copy serves), and Safari, which cannot measure it, now reads a counted `:::gallery N` as at least two across. The first picture on a page, and a card or cover that loads at once, no longer fetch a screen-wide copy in Chrome. A `:::grid` of page links no longer loads a card at high priority beside the page's hero or first picture, and otherwise only the first card across all the page's grids does.
- `moss deploy` and every other request to the moss host work on a Linux computer with no system CA certificates, such as a minimal container image without the `ca-certificates` package, using Mozilla's root certificates; before, moss crashed before sending anything.
- A plugin that needs git can download it on Windows and Linux when none is installed; the download had a copy for macOS only. On Windows moss also finds Git for Windows in `%ProgramFiles%\Git\cmd` or `%LOCALAPPDATA%\Programs\Git\cmd`, so one installed while moss is open is found without a restart, and a plugin granted `execute_binary:git` can run that `git.exe`; before, the grant never matched it.
- On Windows, a program moss runs with a time limit is stopped together with every program it started when the limit passes, and when moss itself quits mid-run; before, a program it had started could keep running. A program that finishes on its own leaves what it started running, as on macOS and Linux.
- A plugin whose `min_moss_version` moss cannot read no longer runs: it is refused with a sentence naming the value, the app's catalog hides it, and an update check treats it as needing a newer moss. Before, the value was ignored and the plugin ran.
- A site header laid over a hero picture (`header=over`) now keeps its site name and links at 4.5:1 contrast or better on any picture. The build measures the top of the picture (and of the dark theme's picture separately): where white reads, the header stays white over the soft shade; on a pale picture it takes the hero's dark ink with no shade; where nothing can be measured, or the hero is a video, it is white over a stronger shade across the top. Before, it was always white over the soft shade, which a pale picture left hard to read. A theme that changes `--moss-hero-tone-color` is not measured again.
- On a phone, a stacked hero's heading follows `--moss-hero-title-size`, as the token documents for every width; it was fixed at 1.5rem there. A site that never sets the token looks the same.
- The current page's link in the header navigation sits on the same line as the other links. moss marks it with a 2px rule underneath, which lifted its text 2px above theirs on every site; a theme's own border or padding on a nav link no longer moves its text either. The phone menu is unchanged. `moss guide authoring` now says what the rule is and how a theme replaces it.
- Site search now holds a site's own HTML pages as they are. A published search index carried the previous build's text of an edited `.html` page, a home page or folder page written as `index.html` was left out of it, and a deleted `.html` page stayed in it; and while a build ran, the preview answered such a page with a 404 until it was copied back. A site whose home page is an authored `index.html` (`[build] passthrough = ["index.html"]`) also no longer renders a home page on every build only to replace it, so a build that changed nothing counts as unchanged.
- `moss deploy --accept-removals` no longer prints that the addresses it accepted would stop working. A dry run without the flag still lists them.
- A rebuild that starts while the previous one is still shipping, as the live preview does under quick edits, no longer drops a picture copy that the earlier build's pages still use; such a page could name an image that answered 404.
- A save from the editor whose text is already on disk, such as a retry after the answer to the first try was lost, now counts as saved instead of reporting a conflict over identical text. A save after another program changed the page is still a conflict.
- Changing a field from the editor, or any moss command that edits frontmatter, now works on a frontmatter block whose keys are all indented, and beside a quoted key that holds `: ` (`"a: b": …`); before, the edit was refused with nothing changed.
- After someone subscribes, the sign-up button now turns into a round check mark one line of the confirmation tall on every site, even when the theme styles its own buttons; before, a theme's button padding or height could stretch it into an oval or a rectangle.
- A `:::subscribe {placeholder="..."}` block keeps its own hint text even without `button="..."`; before, the page replaced it with the default "your@email.com".
- `<meta name="theme-color">` (page heads, media pages and the defaults added to a site's own pages) takes the theme's page colour, `--moss-color-bg` as the page root sets it, following `var()` through the theme's own properties and counting a selector list that includes `:root`; it was moss's default paper whatever the theme set, so a phone's browser bar did not match the page. A faded closing picture now also reads a page colour set through `var()`, where no section changes it. The theme lint counts each selector of a list, so `:root, main {}` sets the root.
- In a loose folder (one opened without a site), following a `[[page#section]]` link in the editor now opens `page.md`; it looked for a file named `page.md#section`. On a site that has never been built, a link in the editor now opens the page it names instead of nothing.
- A page the build replays from its parse cache is recorded at the bytes it was rendered from. A rebuild that ran before the previous build had finished saving could record the page's older bytes, so undoing an edit back to exactly those bytes did not rebuild the page.
- An embedded note (`![[chapter]]`) whose text cannot be read when the page is built now shows a visible "Embed unavailable" box, as a missing folder or map embed already did, instead of disappearing from the page without a trace. An embed of a note that no longer exists is unchanged: it shows as an unresolved link.
- The visit counter on a site published to the moss host tries a visit again, at most twice, when the host is busy or the network fails, and the host counts a visit that arrives twice once. A site gets this when it is next published.
- After republishing to moss hosting, the visit counter sends outbound-link clicks, supported file-download clicks, and coarse scroll-depth and visible-time ranges to compatible hosts.
- Turning off Preview features disables live crop and word-box editing in the preview and cancels an unapplied crop, restoring the page’s previous crop. A crop already saved by the editor is kept for the rebuilt page.
- A plugin’s offered Sync action now runs the plugin and shows whether it is waiting or running. An offer stays visible across builds that do not run its task.
- The panel divider now shows keyboard focus on its visible seam, so you can see which divider the arrow keys will move.

### API changes

- **BREAKING (`moss-build` API):** `deploy::plugin_push::run_plugin_deploy` takes `deploy::push::PublishOverrides` (`overwrite_newer`, `accept_removals`, `accept_stale_content`) in place of its `accept_removals: bool`. `Identity::key_on_disk`, returning `KeyOnDisk`, replaces `Identity::has_usable_signing_key`. `editor::resolve::url_index::ArticleMapIndex` is gone: build the index with `moss_core::resolve::editor::urls::ArticleMapIndex::from_map(&reference_map(&map))`; `NoFolderIndex` and `NoUrlIndex` live in moss-core, and `compute_passthrough_roots` is `moss_core::source_edit::policy::compute_passthrough_roots` and takes the HTML paths (`&[&str]`). An `Advisory` carries a `lifetime` (`Build`, cleared at the next build, or `UntilTaskRestates`), and `AppOp::RunPluginProcess` is a new in-app action, labelled Sync.

## Earlier changes (through 0.15.19)

### New

- `[site].color_scheme` accepts `"auto"` (default), `"light"` or `"dark"`. Fixed palettes apply before first paint, keep browser chrome and preview consistent, and omit only the theme toggle while retaining search and language controls.
- A page or a folder's `cascade:` can name the networks its posts are copied to with `syndicate: [bluesky, mastodon]`, each a channel set up under `[channels.<id>]` in `.moss/config.toml` with its plugin. After a publish lands, moss posts each new page's copy once (a second publish running in the same folder leaves the copies to the first), shaped for its network (its length, its links and a teaser card to the original), adds the copy's address to the page's `syndicated:` list, and says why a network refused. `moss deploy --dry-run --json` shows each planned copy, `moss deploy --retry-copies=<channel>` sends the failed ones again, and `syndicate: false` posts no copy of a page. A network whose articles are finished in its own editor can hold a copy there as a draft until the author publishes it.
- A quotation whose last paragraph begins with an em dash and links to an `http` or `https` address (`> — Jane Doe, ["Title"](https://archive.example.org/record/123), 1958`) now names that address as its `cite`, and the page lists each such address once under `citation` in its structured data, so a machine can tell which record the words are quoted from. A grid quote cell does the same from its italic source line. The page looks exactly as before; a relative link or a last paragraph without the dash changes nothing. `moss guide authoring` now describes this and the footnotes that move into the margin on a wide window.
- On a static place map (the locator beside a page, and the places root or a `style:map` embed with `explorer = false`), a dot whose place has its own page is a link to it: named for the place, reachable by keyboard with a focus ring, and at least 24 by 24 px to hit, without changing how the dot looks. Dots that stand for several places are named for all of them and link to the first one's page. A place's own page does not link its own dot. A site that sets `line = false` thus keeps a way from a page to its place page. A map with links is a labelled `figure` instead of `role="img"`, so assistive technology can reach them; a theme can recolour the ring with `--moss-place-focus`.
- `tagline:` on the home page follows the site name in the home page's browser-tab title and its `og:title` and `twitter:title` ("Name - tagline"), as WordPress's Tagline does; every other page's title, the nav and the feed keep the plain site name, and the tagline is not drawn on the page.
- `header_scroll` under `[site]` keeps the header at the top while a reader scrolls: `"sticky"` keeps it there, and `"hide"` slides it out of view once the reader scrolls down past it and back on any scroll up. It stays while focus is in it or the phone menu is open, never hides under a reduced-motion setting, degrades to sticky without JavaScript, and a heading reached by a link is not left under it.
- Folded callouts open and close with a short height motion in browsers that can animate `<details>` content, and `::: {accordion}` around folded callouts makes them open one at a time.
- A paragraph made only of links (one or more, with only spaces and line breaks between them) now carries `class="moss-links"`, so a theme can style a row of buttons as `p.moss-links > a` and one call to action as `p.moss-links > a:only-child` without keying the rule to an address. A sentence holding a link and a paragraph of picture links do not get it, and moss draws nothing for the class itself.
- A page field can end the page with the pages it links to: `[fields.next]` with `type = "page"` (or `"pages"`) and `place = "end"` draws, after the body and before comments, a section headed by the field's `label` with one summary card per linked page, so a case study can close on a hand-picked next project. A card headlines the linked page's opening `# Heading` when it differs from its title, and `pictures = 2` (1 to 12) draws that many of its pictures as a strip.
- A page or a folder's `cascade:` can name the networks its posts are copied to with `syndicate: [bluesky, mastodon]`, each a channel set up under `[channels.<id>]` in `.moss/config.toml` with its plugin. After a publish lands, moss posts each new page's copy once, shaped for its network (its length, its links and a teaser card to the original), adds the copy's address to the page's `syndicated:` list, and says why a network refused. `moss deploy --dry-run --json` shows each planned copy, `moss deploy --retry-copies=<channel>` sends the failed ones again, and `syndicate: false` posts no copy of a page. A network whose articles are finished in its own editor can hold a copy there as a draft until the author publishes it.
- An article with copies elsewhere marks them for tools that pair copies with originals: one `rel="syndication"` `u-syndication` link per copy at the end of the article, in a hidden element, so nothing is added to the page a reader sees. `syndicated:` may be one address or a list.
- `moss migrate --import-sources <list.json>` moves the addresses a page was imported from out of `syndicated:` into `origin:`. Imports made before `origin:` existed recorded the source in `syndicated:`, so tools that read a page's copies would take a site's former address for one. Only the addresses in the list move; a page's other copies stay, and nothing is written without `--apply`, which saves a version of the site first.
- `search_engines`, `ai_answers` and `ai_training` under `[site]` decide each use of a site's pages on its own. With one set, robots.txt states the owner's choices and asks each group of crawlers separately, every page carries the matching `noindex` or `noai, noimageai` robots tag, `/.well-known/tdmrep.json` says whether text and data mining is reserved, and `llms.txt` is written only while AI answers are allowed. Search engines are never blocked from reading a page, since they must read it to see its `noindex`. `ai_policy` stays as a name for a state of the three, and a site that sets none keeps the robots.txt it had. When a setting stops a file, the publish check reads the file's absence as the owner's choice and names the setting.
- `[site] me` lists a site owner's profile addresses on other sites (one address or a list), and each becomes a `<link rel="me">` in every page's head, which Mastodon reads to mark the site verified on that profile. `[site] atproto_did` writes `/.well-known/atproto-did`, so the site's domain can serve as a Bluesky handle. A value that is not an http(s) address or a `did:plc:`/`did:web:` identifier is reported and left out.
- A file named by its date is a dated post: `2026-11-06.md`, `2026-11-06 1432.md` and Obsidian's `202611061432.md` take their date (and time) from the name, so they are ordered and listed in the feed, and they have no title: the page shows no heading and its tab, card and link preview use its opening words. Words after the stamp (`2026-11-06 Autumn.md`) are the title. A `date:` or `start:` in the page wins over the name, and such a page keeps the heading its name gives it.
- `![[books.csv|style:list]]` draws a data file as a list, one item per row in the file's order: the title cell linked to the link cell, then the description, with each cell's links and emphasis kept. `where:<column>=<value>` keeps the matching rows, in a table too. A filter that matches nothing, or names no column, is reported with the page.
- A picture strip can slide sideways in a loop: `motion:marquee` beside `pictures:N` in a folder embed (`children_motion: marquee` on a folder's own page), or `:::gallery marquee` in a page. The pictures are drawn a second time in the same track, hidden from screen readers and the keyboard, so the loop has no seam; `--moss-marquee-speed` (pixels per second) sets one pace for strips of any width, neighbouring strips run opposite ways, and the loop pauses under the pointer (`--moss-marquee-hover: running` turns that off) and while focus is inside it. A "Pause motion" button before the first moving strip stops and restarts every strip on the page and is remembered across pages. For readers who ask for less motion, and without scripts, the strip is the still one, and so is a strip too short to fill its box.
- A summary listing can draw each row's own pictures as a strip: `![[work/|style:summary,pictures:5]]`, or `children_pictures: 5` on a folder's own page. A row shows its cover first and then the page's pictures in reading order, up to the number given (2 to 12), so a work feed of one row per project needs nothing added to the project pages. A page with one picture draws it as before; a page with none draws none. On a wide screen the pictures share one row; on a phone the strip scrolls sideways. `--moss-card-pictures-ratio` sets each picture's shape and `--moss-card-pictures-gap` the space between them.
- `color:` on an ordinary page is now that page's own accent: its `<body>` carries `--moss-section-color` over any colour its folder gives, and no other page changes; `data-section` keeps naming the coloured folder, or is the page's own name where no folder is coloured. Before, only a folder's home page read it.
- A summary row on a listing sorted by `weight` or `title` now draws its place, event time and `card = true` fields; the row had no meta line at all on those sorts.
- A site that takes bookings describes what it offers in `[services.booking]` in `.moss/config.toml`: its services, hourly (`per_hour` and `hours`) or fixed (`minutes` and `price`), with the fields each asks for, an optional deposit, the windows a booking may start in, notice, how far ahead it may be booked, the cancellation rule, its time zone and its booking pages. The build publishes it as the `booking` object of `/_moss/commerce.json` for a booking service to read. A misspelt key or a broken rule is a build problem that fails `--strict`, and the offer stays out of the file until it is fixed, without touching the site's forms or other services.
- `moss doctor --surface` now lists the class names your theme's stylesheets invent: classes in `.moss/theme/` (and the sheets they `@import`) that moss does not write itself, each marked as used in your pages (a `{.x}`, `::: {.x}` or HTML `class=`) or used nowhere. A theme that names only moss's own classes prints that it names none of its own. Class-like text in attribute selectors, strings, `url()` and comments is ignored. In `--json` it is the `theme_own_classes` field; the existing fields are unchanged.
- Subscribe and comment forms on a site published to the moss host are protected from bots without a visible widget. When the host asks for its bot check, the check runs out of sight and the form sends once it passes; a reader sees a challenge only when the check cannot decide without them, in a dialog that takes focus and closes with Escape, and a failed check shows the form's error at once. A site gets this when it is next built and published with this moss; a site built before keeps working as it did.
- A request form is written in the page as a plain list inside `:::form`, one field per line in the page's own words (`- Your name *`, `- Email * {type=email}`; a select or radio field takes its choices as a nested list), with `next=` for the page a sender lands on and `button=` for the button's words. The build draws it as a moss form that posts to the endpoint in `[services.forms]`, and `--strict` fails when `next=` names a page that does not exist. A form with no endpoint stays in the page but is hidden on the published site. Subscribe and request forms share one pending marker, `data-moss-pending`, renamed from `data-moss-pending-site`; a theme that styled the old attribute must follow the rename.
- A `text` field's value keeps inline emphasis on a listing card and where the field is placed on its page: `venue: "*Example Journal of Gardens,* 4(35): 1-7"` shows the journal in italics and the rest in roman, so a bibliography no longer italicises the whole field with CSS. `*x*` and `_x_` are `<em>`, `**x**` is `<strong>`, `` `x` `` is `<code>`; a markdown link keeps its words and drops its target, and any other markup stays escaped text; a placed text field written as a link now shows its text only, where it printed the markdown literally. `data-value` on a card holds the plain text. Before, the asterisks printed as written.
- A folder embed takes `more:none` (`![[shows/|limit:3,more:none]]`, or `children_more: none` in a folder's own frontmatter) to draw no "More" link under a capped listing, for a page that writes its own link there instead of hiding moss's with CSS.
- A page whose body is a markdown table becomes a country map with `country_map:` in its frontmatter (`by`, `levels`, optional `unrated` and `action`): each country is coloured by the named column in equal-area Equal Earth, with a legend, an as-of stamp from the page's `date:`, and a panel that opens from a tap, a list row or a `#country` address. `![[page|style:map]]` embeds it on another page with the rows as a list. An unknown country, a value outside `levels`, a duplicate, Antarctica and disputed land are build problems that fail `--strict`.
- A country map previews on hover (a label with the country and its level, and a lifted colour, where the device hovers), lifts a whole level when its legend item is hovered, frames the chosen country beside the panel (at most 2.5 times the world view, eased, or at once with reduced motion), opens the panel as a bottom sheet under 56rem where the world scrolls sideways, and fades the levels in lowest first the first time it is in view. Above it sits a search field that finds every country by name, short name or major city (Natural Earth populated places) and chooses it as a tap does; `search: false` under `country_map` turns it off, and without script it is a link to the list.
- A page can place a country map's list apart from the map with `![[Risk levels|style:levels]]`, for something of its own between them such as a sign-up form: the map embed on that page then leaves its list out, and the list keeps its colours, its rows that open the panel, and the search field's link to it.
- `children_style: lead` (or `style:lead` in a folder embed) draws a folder as a front page: the first page leads, with its picture beside its date, title and opening line on a wide screen and stacked above them on a phone, and the other pages form a register of three equal columns, or ruled rows on a phone, with no pictures. It works with `children_limit`, `children_more` and `children_group: none`, and the listing carries `data-lead` for a theme to restyle.
- `moss list --json` gives a page that exists in other languages a `translations` list: where each of its other-language versions publishes, as linked by `translationKey`, a filename suffix or a mirrored path. An editor or agent can tell which rows are one piece without reading the files. A page in one language has no such list, and the table output is unchanged.
- `moss deploy --dry-run --json` prints the dry run as JSON with every list in full. `refusal` is `{kind, text}`, so a script can tell a refusal for addresses going offline (`removals`) from one for unpublished links or files still downloading, and `moss deploy --help` lists every kind; `pending_removals` lists each refused address with its cause (with `--prebuilt`, the refused files are `transfer.removed_output_paths`); and `redirects_to_add` holds the `[redirects]` lines that keep every moved address working, one per folder moved together, ready to paste into `.moss/config.toml`. A field named `output_path` is a file of the build output and one named `address` is what a visitor asks for. The text report still stops each list at 20 lines and now says where the rest is. Before, an agent with more than 20 moved files could not read the rest out of moss.
- `moss describe --json` lists the `[redirects]` table under `config_tables`: the form of an entry and what the build does with one, the folder rule included. An agent found the table only in the guide before, since `site_settings` covers `[site]` alone.
- A `[redirects]` line whose two sides end in `/` moves a whole folder: `"/review/old-name/" = "/review/client/2026-10-29/"` keeps every address under the old folder answering, where before each file needed its own line. Each page and `.html` file served under the new folder gets a forwarding page at its old address, and every other file a copy of the file the new folder serves. What the old folder still serves is left alone, and a line whose new folder serves nothing is reported. A line naming the site root (`"/blog/" = "/"`) moves no folder, since it would copy every address of the site; it still redirects the page. An existing line with `/` on both sides now also keeps the files under the new address answering under the old one, which only adds addresses.
- `moss list --json` gives each page a `position`: `home` for the root of the site or of a language tree, `folder` for another folder's index, `page` for the rest; a slot such as `footer.md` has none. It is where moss itself placed the page, so an editor or agent can tell which fields apply there without working it out from the path. The table output is unchanged.
- `moss list --json` gives each page a `resolved` object: the value moss uses for `title`, `url`, `layout`, `lang`, `nav`, `typesetting`, `listed` and `children`, and on a folder index or home also `sort` and `children_depth`, whether the page sets the field or moss picks it. An editor or agent can tell what leaving a field out does, for example that a page without `layout:` is an article. The table output is unchanged.
- A declared field takes `card = true` (`[fields.holder]` with `type = "text"` and `card = true`), and every listing card and row then shows its value for a page that has one, in the meta after the date and the term credits, as plain text in `<span class="moss-card-field" data-field="holder" data-value="…">`. A collection that needs a holder or a date as written on each card no longer has to turn the field into a term kind with `cards = true`, which also published a term page for every value. Select a card by a value with `.moss-card:has(.moss-card-field[data-field="mark"][data-value="wanted"])`.
- `moss import` now carries a page's Open Graph `article:tag` metadata into the imported page's `tags:`, so posts from blogs that declare their tags this way arrive already tagged.
- `content_width: screen` (in a page's frontmatter, a folder's `cascade:`, or under `[site]`) makes every top-level `:::grid` and fenced-div band as wide as the window, so a page of full-width bands no longer needs `{screen}` on each one. The column is the same as `full`; a block with a width word of its own, such as `{body}`, keeps it.
- A paragraph of two or more pictures, with nothing between them but spaces and line breaks, lays out as a gallery row, the same as `:::gallery rows`, at the top of a page and in a grid cell; an italic line under a picture is its caption. Prose, a linked picture or a non-image embed keeps the paragraph as it is. The fenced `:::gallery` now takes a wikilink picture's `|` text as its alt, as a single picture does.
- `moss build` now reports a problem when the theme's `style.css` sets a `--moss-color-*` token on `:root` and gives it no value under `:root[data-theme="dark"]`. Dark mode keeps the light value in that case, which can leave light text on a light page. The problem comes once per file, names every such token and says to declare it under `:root[data-theme="dark"]`; commented-out declarations are ignored.
- A plugin whose native program is not published for the computer it is on now says so up front: the catalog shows it as not available, with a sentence such as "Not available on this computer: PDF OCR runs on Apple silicon Macs only.", and install refuses it. Before, install succeeded and the failure showed only when the first file was read. The registry index may list a plugin's `platforms`; an entry without the list, and every JavaScript plugin, is offered everywhere as before.
- A derivation plugin gets a cache directory of its own, `MOSS_CACHE_DIR` (`~/.moss/stacks/derive/<plugin>/.cache`): the binary may write there under the sandbox, and what it keeps survives across runs and sites, so a plugin can stop re-reading a scanned document it has already read. It is never synced and moss may clear it, so entries must be disposable. Before, the sandbox let a derivation write only to a scratch directory removed after each run.
- `[site] credit` puts a site's own line before moss's mark in the colophon: `credit = "Designed by [Example Studio](https://example.org)"` shows `Designed by Example Studio · (mark)` as the page's last line, or on the foot of a closing picture, in the footer's smallest size and ink. The mark sits on the text's baseline. A heading, list, image or second line is refused with a problem naming the key, raw HTML shows as text, a link that is not http, https, mailto or site-relative is dropped with a problem, and `colophon = false` leaves out the credit with the rest. Sites without the key build byte for byte as before.
- A site can say which moss its design needs: `min_moss_version = "0.15.15"` at the top of `.moss/config.toml`. An older moss still builds and previews the site, with a notice that pages may look wrong (a counted problem, so `--strict` fails), and refuses to deploy it or write its settings. A plugin manifest's `min_moss_version` counts the same way, and the notice names the plugin. Before, an older moss rendered newer syntax wrong without a word, and would publish it. Naming a floor is also what records `schema_version = 7`, which stops a moss from before this change publishing the site: a save of a config that has the key records it, and a moss that only opens, builds, previews or publishes a site never rewrites its `config.toml` or leaves a `.bak-v` file beside it. A site already saved as 7 keeps working. A config saved by a newer moss is now a counted problem too, so `--strict` fails on it. A development build such as `0.15.16-dev` now meets a floor of `0.15.16`, for plugins and starters too.
- `:::grid {rows=equal}` lines the parts of the cards in a row up across it (picture, title, text, whatever each card holds, and the cover and text of a collection card), using subgrid the way a folder listing's grid already does. The build writes `data-rows="equal"` and `--moss-grid-parts`, the most blocks any card has (at least 2); a collage or a scroll row ignores it.
- A place in `.moss/places.toml` takes an optional `slug`, so `["上海"]` with `slug = "shanghai"` is served at `/places/shanghai/`. The name stays the display text and the key `location:` matches, every link and map follows the slug, and the address the name gave forwards to it. A slug that is not lowercase ASCII letters, digits and hyphens, or that two places share, is a build problem that names the rows.
- `--moss-hero-credit-size` (default `0.75rem`) sets the size of a closing picture's credit. The ink measurement reads it from `:root` as a positive px, rem or vw length, so the credit's area and the contrast it needs follow the size; before, a theme could size the credit only with a rule the measurement could not see.
- `--moss-title-size` sets the size of a page's title and a folder's title at every width. A folder's title on a phone is no longer larger than on a desktop: it was the reading-size ratio (about 37.8px) below 48rem and 2rem (32px) above, and is now capped at 2rem; an article's title is unchanged.
- `--moss-hero-words-gap` (default `--moss-space-sm`) is the one space between a hero's heading and its text and between its text and its links, so a theme sets one value instead of subtracting the link's own margin. A heading followed straight by the links used to leave two gaps (the heading's margin and the link's) and now leaves one, 16px by default instead of 32px.
- `--moss-hero-credit-size` (default `0.75rem`) sets the size of a closing picture's credit. The ink measurement reads it from `:root` as a px or rem length, so the credit's area and the contrast it needs follow the size; before, a theme could size the credit only with a rule the measurement could not see.
- `--moss-hero-words-gap` (default `--moss-space-sm`) is the one space between a hero's heading and its text and between its text and its links, so a theme sets one value instead of two margins.
- `:::grid 3 {mid=2}` sets the grid's column count from 48rem up to 64rem (1 to 6; the build writes `data-columns-mid`), replacing an author ratio in that range; a collage and a scroll row ignore it. A `rows=equal` grid spaces its rows of cards by counting these columns, so use `mid=` rather than a theme rule that changes the grid's columns.
- `:::grid {rows=equal}` lines the parts of the cards in a row up across it (picture, title, text, whatever each card holds, and the cover and text of a collection card), using subgrid the way a folder listing's grid already does. The build writes `data-rows="equal"` and `--moss-grid-parts`, the most children any card renders once its markup is final (a wrapper around a whole card counts as one), at least 2 so a collection card fits; the parts of a card sit `--moss-grid-part-gap` apart (10px) while the grid's `gap` stays the space between cards, and a card moss cannot count (raw HTML with an unclosed tag) is reported by every build and fails `--strict`; a collage or a scroll row ignores it.
- `--moss-hero-title-size`, `--moss-hero-link-size` and `--moss-hero-link-padding` set a hero's lead heading size and its link button's size and padding, which were fixed (2.5rem, then 1.75rem and 1.4rem on narrower windows; `0.5em 1.2em`). A closing picture's ink measurement reads them from `:root` as it reads a heading rule's size, so words with a themed size stay in ink; the guide now names `--moss-hero-content-width` as the way to set the words' measure.
- `--moss-link-color` and `--moss-link-hover-color` set the colour of links in a page's text at rest and under the pointer or focus. Their defaults are the old colours (the text colour, then the accent), so a site that sets neither looks as before; a theme that accents its links sets both, so a hover or focus still shows. The guide no longer says links stay accented, which they never did at rest.
- A collage quote written in Chinese or Japanese is set in `--moss-font-cjk` (by default the heading face, so Traditional pages get Traditional Han serifs) at 17px to 21px, 16px on a phone, with 0.08em letter-spacing, where before it took the body's size and face; a long quote keeps its smaller size. The build marks such a quote `data-script="cjk"`, and its blockquote `lang="ja"` when a tenth of its letters are kana; `--moss-font-quote` still wins when a theme sets it.
- A number range in a heading ("Maren Oduya, 1626–1705") no longer breaks across lines at its hyphen or dash: the build wraps each digit–dash–digit run in a title, a folder title or a body heading in `<span class="moss-nobreak">`. The text, the heading's id and its contents label are unchanged.
- A detail layer's section of `NOTICE.txt` now gives, for each plate, how well its control points fit (root-mean-square error in metres) and, when `region.json` has an optional `georeferenced_by`, who made the georeference.
- A detail layer's `source` folder is read by the build and no longer published: its scans, annotations and `region.json` files, and the folder's index page, stay out of the site, and the image pipeline no longer re-encodes the scans. A markdown page inside it is left out too, with a note naming it; a `source` that is the whole site is refused; an archival site keeps the folder's data files in its source copy.
- First part of detail layers, a historical map or today's streets under a site's places: `[map.layers.<name>]` in `.moss/config.toml` declares a layer (`kind`, `source`, `bbox`, `max_zoom`, `budget`, `credit`) and a wrong value stops the build naming the table and key; `moss map bbox [<folder>]` prints the frame a site's places need and a suggested `max_zoom`; a site with layers gets a `layers.json` beside its map data, `data-layers` on the explorer figure and an empty credit line in every map figure. Drawing a layer arrives later; sites without layers are unchanged.
- A historical layer is drawn at build time: georeferenced map scans kept in the layer's `source` folder (an Allmaps annotation, the image, and a small `region.json`) are warped into raster tiles in the explorer's world coordinates, written under `_moss/map.<hash>/layers/<name>/` with a tile index, the plates' outlines, credits and a `NOTICE.txt` section. The tiles total is checked against `budget` (an error under `--strict`), a rebuild draws nothing again until a plate, the layer or a place changes, and `[map.layers]` accepts `annotations` to order the plates. Layer names may use only letters, digits, `-` and `_`.
- A map with a detail layer no longer enlarges the moss landscape into angular shards at city zoom: past the depth the world data supports, its relief, sea floor, urban areas and coast fade out over half as much zoom again, leaving the flat land and water tones, so a harbour, a river mouth or the sea still reads as water and only the coastline is coarse. Where a layer draws, it is unaffected. The docs recommend a whole-city sheet as a base layer with the plates as a second layer declared after it.
- A detail layer's credit line shows only while the layer draws something in view, not merely when its extent is on screen, and sits at the top left under the scope chip whenever the map has a card row (the places page and a hydrated map embed alike), at the bottom right on a map without one.
- The note "place lies outside every historical map plate" now names only places that pages use in the place kind's fields, where before it also listed any gazetteer entry with exact coordinates, such as a borough or the city. A plate that covers none of those places gets a note saying so and what its tiles cost; it stays drawn.
- A `process` plugin can read the site's settings and save binary files into the site folder. Its context carries `site_config`, the site's `.moss/config.toml` as plain JSON, read-only, with the `[plugins]` table and every key named like a credential (`token`, `secret`, `password`, `api_key`, `credential`, `private_key`) left out. `writeFileBinary(path, bytes)` in `@symbiosis-lab/moss-api` writes exact bytes under the same rules as `writeFile`, and `downloadAsset` takes `{ filename, headers }` so downloads whose URLs end alike no longer overwrite each other. Plugin HTTP requests now identify themselves with moss's `User-Agent`; before, they sent the HTTP library's default.
- `--moss-container-padding-narrow` (default `1.5rem`) sets the side gutter below 48rem on its own, so a site can have 16px on phones without changing its desktop gutter. `--moss-container-padding` is now `2rem`: its `clamp(1rem, 5vw, 2rem)` never applied at 48rem and up (5vw is already over 2rem there) and below 48rem the phone rule replaced it, so no gutter changes at any width. Sites that set neither render as before. `--moss-font-section` sets the face of the section headings in a page's text, which use the body face; `--moss-font-heading` sets the page, folder and card titles, and `moss describe` now says so.
- The maps drawn without scripts (a page's locator, a `style:map` embed, the map before the explorer loads) now show a historical layer: when every place on the map is `precision = "exact"` and lies on a layer's plates, the map frames those places closely, draws the layer over the land tone clipped to the plates' edges, and carries the layer's credit in its corner. One JPEG per distinct frame is written beside the layer's tiles, counts toward its `budget` and is not drawn again by a rebuild. A map with a city, region or country place, or a place off the plates, keeps its wide frame.
- A home page that embeds a place root's map (`![[/places/|style:map]]`) while that root is also a nav item gets a build note naming the kind and both places; the output is unchanged.
- `moss fetch <folder>` downloads every file in a folder that is still only in the cloud (Google Drive, iCloud Drive, Dropbox, OneDrive), so the folder can be copied or backed up without each read blocking. It lists and reads only and writes nothing in the folder, shows progress, and exits 1 when the provider stops delivering.
- A heading can give its section a short name for the contents list: `## Opening hours of the reading room and its annex {contents-label="Opening hours"}`. The contents ruler, the floating bar's section name and its sections panel show the short name; the heading itself keeps its text. It combines with `{#id}` and `contents=end` in any order, and a quoted name may hold spaces. Section names too long for their row are now cut at their end with an ellipsis everywhere, where before the ruler, the bar and the panel cut them in the middle; and a panel row whose picture failed to load no longer shrinks its name to its first letter.
- A hero takes `max-height=`: one length in px, rem or vw, or `clamp()` of px and vw lengths (`max-height="clamp(440px, 50vw, 680px)"`). It sets `--moss-hero-max-height` on that hero, and on a closing picture the build measures the words' and credit's ink over the part of the picture the capped box shows, at the position the image names (`image="closing.jpg|focus:50%,72%"`). Any other value is a build problem and caps nothing. Before, a capped closing picture was measured uncropped and the guide said to keep the panel; a theme that sets `--moss-hero-max-height` itself is still honoured, but only the option is measured. A closing picture's `max-height=` under 22rem at 48rem wide is a build problem, since its words may not fit.
- A closing picture can rise out of the page: `fade=top` on the `:::hero` that ends `footer.md` fades the picture's top into the page colour (38% of its height), in light and dark. On a phone the picture keeps at least 38rem and fades over its top half, so its words sit on the faded top. The words' ink is measured over what the reader sees there, each theme over its own page colour, as the theme's `:root` or `:root[data-theme="dark"]` sets `--moss-color-bg`; a colour the build cannot read keeps the panel. The credit stays at the picture's foot, and its ink is measured there per theme: the theme's secondary text colour or its page colour, whichever clears 4.5:1 (near-white in light mode over a dark foot), with a small panel only where neither does. Closing pictures without the option are unchanged, and `fade=` on any other hero warns.
- A key under `[site]` in `.moss/config.toml` that the build does not read gets a note: `[site] colophn = false` says it is unknown and suggests `colophon`, and `[site] title` says a site's name is the home page's `title:`. A note does not fail `--strict`, since older moss versions left keys that no code reads now. Before, the key was ignored without a word.
- `moss guide --list` says when to read each topic: the overview comes first, then one line per topic. Before, it printed bare topic names, and an agent with no reason to choose one opened `authoring`, the largest, without the task recipes in the overview. Each reference now opens with a line pointing back at `moss guide`.
- A `[terms.<kind>]` block can set `count`, worded like a folder listing's `children_count`: `count = "{n} photograph|{n} photographs"` makes the kind's term cards read "3 photographs". `count = false` hides the count, and a kind without one keeps "3 articles".
- A page whose body embeds a listing that shows the same pages its automatic child listing shows (for example a home page with `![[/tags/fruit/|style:grid]]` and no `children: false`) gets a build note with the count. Before, the pages appeared twice with nothing to say why. The listing output is unchanged; `children: false` turns the child listing off.
- A `[fields.NAME]` with `type = "url"` can take `text = "View the item"`: every value of that field is drawn as that phrase, linked to the address, instead of the address itself, so a long address no longer wraps across a facts row. A table gives a text per language, as `label` does. Without `text` the address is the link text, as before; a `text` on a field of another type is a build warning.
- A folder's `cascade:` can carry `author:`. Every page beneath it gets that author as its own `author:` would give it: a byline naming them links to their author page and the page is listed there. A page that writes its own `author:` keeps it. A cascade that already carried `author:`, which was ignored with a warning, now applies.
- A term index (`/boroughs/`, from a `[terms.<kind>]` block) draws each term as a folder card: its picture is the first page's picture in the term page's order, and its count is how many pages carry the term. Before, each term was a bare name in a grid. A term none of whose pages has a picture shows a card without one. A claimed term keeps its claiming page's own card and gains the count. The cards leave the index's order and grouping as they were: terms stay in one alphabetical list with no divider.
- A heading can name its anchor with a lone `{#id}`: `## Opening hours {#hours}` gives `id="hours"`, and the braces leave the heading's text and its contents entry. The old generated id (`opening-hours-{hours}`) is not kept. A class or key=value in the braces still prints them and warns. A section embed (`![[page#Opening hours]]`) finds the heading by that id or by its words. Link a heading whose id is named by that id, `[[Page#hours]]`; its words no longer reach it.
- A `[fields.NAME]` with `type = "group"` and `of = [...]` places several declared fields, or the page's `title` and `date`, as one element in its `place`, and it honours the group's `in` scope. Each part keeps its own `data-field`, a part with no value is left out with its separator, and the stylesheet draws the separator from `--moss-field-group-separator`. A group with no `place`, an empty or repeated `of`, an unknown name, its own name or another group in `of`, or the name `title` or `date` is a build warning and is skipped. In a `key-figure` place only a number is set large, so a text group there draws as a small line.
- A standard image takes the same picture words as a wikilink image: `![Newton|focus:60%,45%](newton.jpg)` keeps that point in view instead of captioning the picture with its crop, and each `|` segment is read on its own on both forms, so `![[x.jpg|focus:20%,62%|A caption]]` keeps both. An alt with no pipe stays the alt even when it is a display word (`![Cover](c.jpg)`). On a wikilink image a display word in its own segment now always applies: `![[x.jpg|left|Caption]]` crops to the left and captions the picture "Caption", where before the whole pipe was the caption. A picture inside a link followed by an italic caption line (`[![Newton](n.jpg)](/works/newton/)` then `*Newton, c. 1800*`) is now a figure whose link wraps the picture, on any page; without the caption line a linked logo stays as it was. A picture's placeholder and its display words now share one style, so a `contain` picture keeps its blurred preview while it loads, and then sits on the surface colour instead of a band of its own colour.
- Image display words are documented and checked. The words after a picture's pipe (`focus:X%,Y%`, `contain`, `cover`, `fill`, `none`, `scale-down` and the position words such as `top` or `bottom left`) are listed in the authoring guide and in `moss describe --json` beside the hero and collage components. A caption that is a display word with two adjacent letters swapped, or a `focus:` point that does not parse, now gets a build note naming the page and the word; the caption itself is unchanged.
- On a phone, a closing picture that keeps its words' panel (the picture is too busy under them for ink) now fades the panel out toward the picture's subject, over 2rem below the words, instead of ending in a hard edge across the picture. The words' own box and its contrast are unchanged, and the room the picture keeps clear below the words is the same.
- A closing picture is now as tall as the picture itself at the window's width (from 48rem), so a landscape etching shows whole; before, the box was 42% of the window's width, which cut the foot of a landscape picture away (the three trees of a harbour etching, at 1360px). It may be taller than the window; the reader scrolls through it. `--moss-hero-max-height` caps it, and the crop then keeps the side away from the words (`align=top` keeps the picture's foot).
- With `[site] header = "none"` the page's first element (the home title) no longer sits on the window's top edge: the page takes the top space the header's own padding would have given (`--moss-space-lg`), plus the safe-area inset. A page that opens with a hero keeps the picture at the edge. A theme that added top padding to the home page by hand can drop it.
- A full-width band (`:::{.band screen}`) now keeps its text on the page's text column: its first line starts where the article's text starts and it is as wide as the article's text. Before, a band's text started one page gutter further out than the text above and below it (32px at desktop width), and a closing picture's words started at 5% of the window (68px at 1360px) rather than at the text column. Both now share the article's left edge at every width, with the default content width and with `content_width: full`. A theme that sized a band's children by hand to compensate can drop that rule.
- A closing picture (a `:::hero` as the last block of `footer.md`) no longer puts its words on a panel when the picture is quiet where they sit. moss reads the picture's own luminance as it is shown at each width, at the scale of the letters' strokes: a window about 0.08 em wide of the smallest type of each part slides over the pixels that part covers, so hatching finer than a stroke is averaged away and a dark shape a stroke wide is not. The words are read where the glyphs sit (the heading's lines, any text and the row of links inside the box's padding, as their text length and the default type scale set them) from where the page's own text column starts, with the fade applied per pixel; the credit is read over its own box at the inline end above the colophon's row. Where dark or light ink clears 4.5:1 (3:1 for large type) against the worst window, the words are set in that ink straight on the picture. A busy picture, a long heading that wraps down into the landscape, or type the build cannot read keeps the panel. `panel=always` keeps the panel; `panel=none` is the author's call for a picture they have looked at themselves: the words and the credit get the better of the two inks at each layout and theme with nothing behind them, it is never a problem (`--strict` passes), and the build prints one note naming where the ink cannot be shown to reach its contrast, with the reading. An ordinary hero can ask for the same measurement with `panel=auto`; heroes that do not ask are unchanged. The picture is read from its file only when a hero uses it, so a site with no hero reads none.
- A closing picture is no longer darkened across its top, and its `caption="…"` is now its credit: small, inside the picture at its foot on the end side, in an ink measured there. Before, the caption was set below the picture and read as a stray line under the page.
- On a phone a closing picture keeps at least half of its own height below the words, with no panel or darkening over it, so its subject shows; before, the words' panel covered most of it.
- `[site] colophon = false` leaves moss's "Published with moss" line out of every page. Before, only a theme's CSS could hide it, and the element still shipped.
- A footer can end with a closing picture: write a `:::hero` as the last block of `footer.md` and it runs edge to edge as the last thing on the page, with its words on it at every width (on a phone the picture is cropped so the words stay on it) and moss's colophon on its bottom edge. Themes no longer need to repaint the footer or hide the colophon for this. A hero also takes `align=top`, which puts its words at the top of the picture, and `dark=night.jpg`, the picture dark mode shows in place of `image=`.
- `[site] header = "none"` removes the header band: no `<header>`, no site name, no nav links. A one-page site (an index of collections, each a `##` section) has no use for a band that holds only its own name and the theme toggle, and the guide now says to use it there. The floating nav island takes the header's place on every page; it has no breadcrumb trail, it names the site and then the section being read in a button that opens the sections panel, and it appears once the first section heading reaches the top of the window and stays to the end of the page. The search button, language switcher and theme toggle are one group that moves with the navigation: at the top end of the page's first block, then in a column at the foot of the contents ruler where the ruler shows, or at the end of the island's bar where it does not. A page with fewer than two sections shows the controls alone from the start. The skip link stays, and `/` and Cmd-K open search without the header's button. Generated media pages keep a header.
- `contents=end` marks where a page's main sections stop, on a fenced block (`::: {.band screen contents=end}`) or a heading (`## Colophon {contents=end}`, which combines with `{#id}` and `contents-label`). The left contents ruler lists only the sections before it, steps aside once it passes the middle of the window and returns on scroll-up; the island's sections panel still lists every heading. The build emits `data-contents-end` on the element.
- Where the contents ruler is on screen the floating nav island is hidden, so a page shows one contents list at a time; the island comes back where the ruler does not show. On a right-to-left page the ruler stays away for now and the island is the contents list. On a page that ends with a closing picture and has no `contents=end` marker, the ruler stays up until the closing picture comes into view.
- The contents ruler now steps aside from any block wider than the text column, such as a `screen` band or gallery, while it overlaps the ruler, and returns once the block has passed, so it no longer paints over a full-width band.
- A page can put pictures in its contents list with `contents: pictures` in its frontmatter. On a wide screen the list in the left margin stays the plain ruler of dashes at rest, in the same place, and nothing on the page moves. Hovering it (or tabbing into it) magnifies the list in place: every row shows its section's name on one line, ended with an ellipsis past about 34 characters, and the row under the pointer grows tallest and shows a picture of the section's first image after its name, keeping that image's focal point. The focus moves one row for every 34px the pointer travels and the focused row stays under the pointer; past either end the list stays put. A click on the open list goes to the focused row, Escape closes it, and with reduced motion the rows resize without animating. A soft fade of the page colour sits behind the names. The nav island's sections panel on a phone shows the same pictures. The picture is the narrowest width moss already generated for that image, so it costs no new file. Pages without the field are unchanged.
- `:::grid {collage}` sets a collection's highlights as a collage: the first cell is the lead and the others are smaller tiles, pictures or quotes. On a wide screen the lead takes one column at full height (narrower when its picture is upright, such as a poster) and the others pack six columns beside it; the build chooses the rows and each tile's width from what the cells hold, for every count from 3 to 9. A row is at least `--moss-collage-row` tall and grows only to fit a quote, never for a picture. On a phone the lead runs full width, a quote takes a full row at its own height, and pictures sit in rows of three, a short last row widened. A picture's credit sits on a band of the page colour at its foot and slides up on hover and keyboard focus; a bold run at its start (`*__Title__ 1890 · Public domain*`) is set as a title line over a smaller line of facts, and a tile too small for both keeps the title. Tapping a picture on a touch screen opens the picture viewer with its credit, a linked picture included, with a link to its page. A cell that is a blockquote and one italic source line is set as a quote (`figure.moss-quote`, in `--moss-font-quote`), in a collage or a plain grid, and is never cut off. It takes 3 to 9 cells; another count warns with the line and builds a plain grid. A theme no longer needs a placement rule per tile for this; `--moss-collage-gap`, `--moss-collage-row` and `--moss-collage-lead` adjust it.
- A site can name its own build and say how to cite it: `archival = true` under `[site]` in `.moss/config.toml` (off unless set, so existing sites build as before). Every page then shows an edition line with the build date and a short id taken from the site's source, carries `dcterms.modified` and `moss:edition` meta tags, and ends with a "Cite this page" block naming the author (from `author`, if set), the page, the site, the edition and the page's address. The build also publishes the Markdown pages and data files under `_moss/source/`, with a README listing the files, the front matter fields in use and the licence from `license`, so readers can reuse the work. Set `SOURCE_DATE_EPOCH` to pin the date for a reproducible rebuild.
- On a phone narrower than 320px the nav menu now opens as a full-screen sheet under the header, on the header's background, with the links large in the heading font on the page margin; the menu button turns into a cross. Escape closes it and returns to the button, the page behind does not scroll, and the link for the current page is marked for screen readers (`aria-current="page"`) as well as coloured. A theme can set `--moss-menu-bg`, `--moss-menu-ink` and `--moss-menu-link-size`.
- A hero can draw from a folder listing: `:::hero {from="work/|when:upcoming"}` shows the first page that listing would show, with its picture, title, date and place, and a link to it, and the hero's own picture and words are what shows when the listing is empty. With `when:upcoming` the first page is the one that comes soonest. A site's home page can feature the next production and let it go on its own once it ends, without anyone editing the home page. A listing that cannot be found warns and the hero shows its own picture and words; a hero with nothing of its own and no page to draw leaves no empty box.
- The guide's hero section now teaches `from=`, with a theatre example and the rule that a listing below can use `when:past` so no show appears twice, and `moss describe` shows `from=` on the hero.
- A hero drawn from an event steps aside when the event ends: a visitor who opens the page after the end date sees the hero the page falls back to instead of a show presented as the next one, without waiting for the site to be built again. Without JavaScript the hero as of the last build shows.
- A listing written inside a hero, such as `![[work/|style:list]]` under its heading, now shows its pages; before, it reached the published page as a raw `<!--MOSS_MARKER_FOLDER_LIST…-->` comment and the page's description quoted it. The build now also warns, and `--strict` fails, when any built page still holds an unexpanded listing.
- A root `AGENTS.md`, `CLAUDE.md` or `GEMINI.md` now shows in the editor's file tree, as it does on disk; it is still not published. The tree also marks each file that has a special role on the site (agent instructions, welcome email, footer, 404 page, and the settings page of a copied-as-is `index.html`), decided by the same rules the build uses.
- A `%% note %%` comment can now open in the middle of a line and close on a later one; everything between the two markers is removed, and the heading after it stays. Before, only a one-line pair or markers alone on their own lines were removed, and a half-open one could swallow the next heading. A `%%` with no partner stays visible on the page and the build warns with its line.
- The guide now says that setting a key to an empty value on one page (`description: ""`) cancels a folder's `cascade:` for that page.
- A dated page can drop the text-size control (the "Aa" button beside its date). Set `reader_controls: false` in its frontmatter, or `cascade: { reader_controls: false }` on a folder's home page for every page in the folder; a page can set `reader_controls: true` to keep it. Event pages never draw it.
- A page with a month-precision date such as `date: 2026-02` now shows as "February 2026" ("2026年2月" on a Chinese page) on cards and rows, in place of "2026 · 02". A folder whose pages are only partly dated, so that its listing falls back to title order, now makes the build warn with the folder and the undated pages, and `--strict` fails; add the missing dates or set `sort: title` on the folder's home page.
- A theme can now set `--moss-card-min` once on `:root` to change the minimum column width of every card grid, as the guide says. Before, moss set its own value on each grid by sort order, so the `:root` value never applied and a theme had to restyle the grid itself. A value set on the grid still wins, and with none set the grid keeps its per-sort defaults.
- Links in a footer, such as a row of social links in a paragraph of `footer.md`, now keep a 44px touch target on a phone even when the label is short ("X", "Email"). Before, a short label was under 44px wide. Their look and the footer's layout do not change, so a theme no longer needs its own rule for it.
- The guide's `moss new` example now names the file `moss new` writes (`work/Example Show.md`, named after the title) and its `--translation` path, and says what a card without a picture shows beside cards that have one (its description as an italic quote). `moss build --help` says how to choose the `--serve` port: `MOSS_PREVIEW_PORT_BASE`.
- `moss list` and `moss list --json` now show an event page's start day in the DATE column when the page has `start:` and no `date:`; before, the column was empty. A page that has both shows its `date:`.
- A callout with a type moss does not know, such as `> [!bio]- Bio`, still shows as a note but the build now warns with the page and the type, so `--strict` fails instead of passing silently. `moss describe` lists every callout type (it showed five of thirteen) and names the aliases that stand for them.
- `moss new --translation` now writes the translated page the way `moss new` writes a page from a template: from the target language's template text (or the original's own frontmatter lines when there is no template), edited in place. The fields keep the same order every run, blank fields stay blank instead of becoming `null`, and the picture that opens the original page opens the translation too. Before, the fields came out in a different order each time.
- A page with no `description:` no longer takes a row of section links, such as `[About](#about) · [Cast](#cast)`, as its description on cards and in meta tags. A paragraph that is only links and separators is skipped, and the next paragraph of prose is used.
- `moss domain link <folder> example.com` now tells you what to do next. For a domain registered elsewhere it links the bare domain and `www`, and prints the DNS records to set at your registrar (the address for the bare domain, the `www` CNAME and the two certificate-validation records), noting that email records stay untouched. The bare domain redirects to `www`. For a domain bought through moss it says moss manages the DNS. `www.example.com` is accepted as input, and running it again reuses the records instead of requesting new ones.
- `moss domain status <folder> example.com` looks the records up live, marks each one done or not yet with what it resolves to now, shows the certificate state, and ends with one verdict: live, waiting for DNS, waiting for the certificate, or failed with the reason. It exits 0 when live, 3 while waiting and 4 on failure. `moss domain link`, `status` and `list` take `--json` for a stable object, errors included. Only a registered domain of two labels, such as `example.com`, is accepted; a subdomain is refused.
- `moss guide authoring` now says that a missing image alt text is a build warning that `--strict` does not fail on, that the newsletter form of an unpublished site shows only when moss serves it (`moss build --serve`) and is hidden on a static file server, that a fenced div works inside a hero, and when the header's nav moves under the site name and how to keep it on one row.
- A fenced div with the `screen` width word, such as a coloured support band, now reaches both edges of the window on a phone too, with its content kept inside the page gutter. Before, it folded back into the padded column below 48rem and themes fought it with negative margins.
- A folder embed with one misspelled or unknown option, such as `![[work/|style:grid,when:past,bogus:1]]`, now keeps the options it knows and ignores the unknown one. Before, it dropped every option and printed the whole option text as a caption. The build now warns, naming the page, the unknown option and the options that exist, so `--strict` fails and you notice the typo.
- A folder listing can now show only upcoming or only past events: write `![[work/|style:grid,when:past,limit:3]]` in a folder embed, or `children_when: upcoming` on a folder's own page. A page with no `start` or `date` counts as past, and `limit` counts from the pages that pass. An upcoming-only listing reads soonest first unless a `sort:` is given, so `![[events/|when:upcoming,limit:1]]` is the next event; past pages stay newest first.
- An event page, and every event card and list row, now says whether the event is upcoming or past: the page's time line, the card and the row carry `data-when="upcoming"` or `data-when="past"`, decided when the site is built, so a theme can colour a forward date with `[data-when="upcoming"]`. An upcoming card or row also shows a short word after its time, "Upcoming" (in German "Demnächst", in Chinese "即将上演" / "即將上演"), as `.moss-event-upcoming`, so a theme no longer writes the word in CSS.
- An event page no longer shows the reader's "Aa" text-size button after its time and place. Dated articles keep it.
- A page's `subtitle:` now shows under its title on every card and list row of a folder's listing, in grid, summary and list styles, muted and smaller than the title. Style it with `.moss-card-subtitle`.
- A page's `subtitle:` now also shows under the page's own title, wherever the title block sits (first, or after or beside the leading picture), so a bilingual site no longer writes the second-language title in the body as well. A field you declare with `place = "subtitle"` and the same value is drawn once, not twice. Style it with `.moss-subtitle`.
- On a phone, a header whose logo, links and toggles overflow the row by a few pixels now tightens its outer and toggle gaps and stays on one row, instead of dropping the links and toggles under the logo. It still splits into two rows when the tightened row would not fit either.
- A hero's words can be given a width: set `--moss-hero-content-width` (for example `29%`) in your theme and the words block over the picture uses it instead of shrinking to its longest word on a wide poster.
- `moss new` makes a page from a template from the command line: `moss new work/ --template production --title "Example Show"` writes the page and prints its path. `moss new --translation <page> --lang zh-hans` makes the page's version in another language, at the mirrored path and linked to the original. `moss new --list --json` shows the site's templates, folders and languages, so a script or an agent can check them first.
- A template can name the folder its pages belong in with `_template_folder: work/`, and a page made from it with `moss new` lands there whatever folder was asked for. A template can also have a version in another language, `production.zh-hans.md`, which a page made in that language's folder starts from.
- `moss build` warns when a template names a folder that does not exist, or has a language version for a language the site has no folder for, and when a template file cannot be read as a template. `--strict` fails on any of them, as it does for the other build problems.
- A page made with `moss new --template` keeps the template's lines in the order you wrote them, and a field the template leaves blank stays blank (`start:`) instead of becoming `start: null`. Only the title, the date and the template's own `_template_` keys and page-specific fields change.
- A field left blank in a page's frontmatter (`start:`, `location:` or `description: ""`) now counts as not written. A page made from a template builds under `--strict` before every field is filled, and draws no empty date, place or fact row for the blank ones. It used to fail with "wrong type: got null" for each.
- `moss guide authoring` explains templates: where they live, their `_template_` keys, language versions, and `moss new`.
- A folded callout, `> [!note]- Title`, now folds: it shows only its title until a reader opens it, and `> [!note]+ Title` starts open. It used to render as an ordinary open callout, so authors wrote raw `<details>`. It is a native `<details>` with the title as its `<summary>`, so it works from the keyboard and with screen readers.
- A scroll row of more than seven cards (`:::grid N {scroll}`) shows the current card's number and the total, "12 / 40", between ‹ and › buttons that move one view, instead of a sliding window of seven dots, which could not tell a reader where they were in a long row. The number keeps one width as it changes, so nothing beside it moves. Rows of up to seven cards keep their dots; rows of eight to ten used to have dots and now get the count. A theme can draw its own indicator for a row from the row's new `moss-scroll-position` event and the indicator's `data-current`, `data-first`, `data-last` and `data-count`.
- Adding a scroll row's indicator no longer moves the page below it: the indicator takes exactly the space the row left for it.
- A page can show its picture first and the title under it. `title_block: after-picture` in its frontmatter, or `cascade: { title_block: after-picture }` on a folder's home page for every page in the folder, moves the title block (eyebrow, title, subtitle, date and byline, key figures and facts) to just after the body's leading picture. A page whose body opens with text or a heading, or has no picture, keeps the title first. Before, a theme had to re-order `article` with a CSS grid.
- `title_block: after-picture` and `beside-picture` now work with any picture that opens the body on a line of its own: `![Dusk|](x.jpg)`, `![[x.jpg]]` and `![](x.jpg)`, not only a captioned one. They used to do nothing, silently, for those. A page that sets `title_block` but does not open with a picture now gets a build warning naming the page, so `--strict` fails on it.
- A page can show its title block beside its picture. `title_block: beside-picture` (or `cascade: { title_block: beside-picture }` on a folder's home page) sets the title block next to the body's leading picture in two columns on a wide screen, and stacks it under the picture on a phone. It applies to the same pages as `after-picture`: a page whose body opens with text or a heading, or has no picture, keeps the title first.
- `moss migrate` rewrites what `moss doctor --surface` finds. `moss migrate --lift <class> --as <field> --place <place>` moves each `::: {.class}` div that holds one paragraph of plain text into its page's frontmatter as a declared field, removes the div and declares the field in `.moss/config.toml`; `--place` says where moss draws it instead (`eyebrow`, `subtitle`, `key-figure` or `facts`), or `none` to keep it in the frontmatter only. A page it cannot lift safely is left as written and listed with the reason. With no `--lift` it removes a `translationKey` that the page's path already implies, and only after building a scratch copy of the site with and without it gives the same output. Nothing is written without `--apply`, which first saves a version you can restore with `moss history --restore`, and only the frontmatter lines it names change.
- Saving a page in the editor now rewrites only the frontmatter fields you changed. The other fields keep their order, quoting and comments, where before every save re-wrote the whole block, reordering keys and dropping quotes, so a one-word edit could show up as a change to every field. A page whose frontmatter is not valid YAML, or that uses Windows line endings, is still saved the old way.
- `moss doctor --surface` now lists the rules in your theme's stylesheets that style nothing: rules whose selectors match no element on any page of the last build, such as a rule still keyed on a class the pages no longer carry. It ignores `:hover`, `::before` and other states a built page can't show, and lists a rule apart when a script on the site mentions one of its class or attribute names, since the script may add it at runtime. Run `moss build` first; without a build the check says so and is skipped.
- `moss describe --css` no longer mistakes a comment at the end of the previous rule's line for part of the next selector, which could hide the `@media` query a rule sits in.
- `moss doctor --surface --all` lists every classed div, including one used on a single page, so after moving facts into frontmatter fields you can check that none are left. Without `--all`, the report still lists only classes used on three or more pages.
- A hero can set its words in the middle of the picture: `:::hero {align=center}` centres the panel and its text, with a shading that darkens from the centre instead of one side. `align=end` and the default bottom-start placement are unchanged.
- An image can name the point that must stay in view when it is cropped: `focus:X%,Y%` in its options, whole percentages from the top-left, such as `![[photo.jpg|focus:20%,62%]]` or `:::hero {image="photo.jpg|focus:20%,62%"}`. `focus:50%,50%` is `center` and `focus:0%,0%` is `top-left`; the nine named positions still work.
- `moss deploy --prebuilt=<dir> --dry-run` shows what a prebuilt publish would upload and which addresses it would take offline, without building or sending anything.
- A theme can make a dark footer band with three properties, like the header's: `--moss-footer-bg` (a colour), `--moss-footer-ink` (text, links and headings) and `--moss-footer-rule` (the line above the footer and any `---` inside it). The band runs the full page width. Two things change for every site: headings in the footer no longer get a permalink mark, and a `---` in the footer is a plain line instead of the three dots. Otherwise a site that sets none of the properties looks the same.
- A listing page can set what its folder cards say they count. `children_count: false` hides the count, and `children_count: "{n} productions"` replaces "N articles" (`{n}` is the number; `"{n} production|{n} productions"` gives a singular form for 1, and text without `|` is used for every number). Without it, cards read as before. It applies to listings made with `children:` on a page, not to `![[folder]]` embeds, and a text without `{n}` builds with a warning.
- A `:::gallery` item can carry a visible caption and a link. An image followed on the next line by one italic line takes that line as its caption, the same rule a figure in running text follows: `![Harbour](harbour.jpg)` then `*Dusk, [the quay project](projects/quay.md), 1931*`. The caption shows under the item, in the grid and in `:::gallery rows` (the justified rows keep their proportions), and the full-screen viewer shows it, link included, as the large view's caption; before, the viewer's title was the alt text alone. An item without the line looks as it did. An italic line directly under a gallery item used to be read as another, broken, item; it is now that item's caption.
- A picture on a page now opens large. A figure (with or without a caption), a picture alone in its paragraph that has alt text, a picture in a `:::grid` cell and a `:::gallery` photo all open in the full-screen viewer that gallery photos already used, which shows the caption with its links and credit, steps through the page's pictures in reading order with the arrow keys or the on-screen previous and next buttons, closes with Escape or the close button, keeps Tab inside it and returns focus to the picture. A picture inside a link, a hero or a listing card, one with neither alt text nor a caption, and one inside an element with the class `no-viewer` (`:::{.no-viewer}`, or `{.no-viewer}` on a `:::grid` or `:::gallery`) stays a plain image, and so does every picture when scripting is off. The viewer's markup reaches only a page that has such a picture, and its script only a site that has one. A gallery's arrows used to stop at the gallery's own photos.
- A site can now write its own welcome email. A `welcome-email.md` at the top of the site, or at the top of a language folder such as `zh-hans/`, holds a `subject:` (required), optional `preview:`, `from:` and `reply_to:`, and a markdown body that may use `{{site_name}}`, `{{site_url}}` and `{{email}}`. It is not built as a page; for a site published to mosspub.com hosting, the build publishes it with the site as `.moss-email/welcome.<language>.json` so the hosting service can send it once to each new subscriber, with the unsubscribe line added for you. A file without a `subject:` sends nothing and produces a build warning.
- A width word on a fenced div now takes effect: `:::{.band screen}` (or `wide`, `page`) makes the band that wide, and the text inside stays at the reading width, centred, so a theme paints a full-width band with one `.band { background: … }` rule. Before, the word was read and dropped.
- A site can declare its own frontmatter fields in `.moss/config.toml` with `[fields.<name>]` tables, each with a type such as `choice`, `period`, `count` or `pages`. moss checks every page's value against its type, in either frontmatter style, and warns, naming the file and the field, when a value does not fit; `moss build --strict` fails on it. Dates and periods use EDTF (ISO 8601-2): `1930`, `1930-10` or `1930-10-12`, with `?` for uncertain, `~` for approximate and `%` for both, and a period is `1927/1933` or `1927–1933`, with `1927/..` for an open end. A choice matches an unquoted number or boolean by its text, so `floors: 2` fits the choices `1`, `2`, `3`. A choice takes a label per language, `of = { Building = { en = "Built", de = "Errichtet" } }`, and a count reads its digits in the page's language, so `1.250 Wohnungen` on a German page is 1250. A `[[link]]` in a page-typed field is checked as the author wrote it, and `in` also covers a language tree, so `in = ["Housing"]` checks `de/Housing/`. Listing plugins receive each page's declared fields already parsed, in a new `fields` object on every page record, a reason in a new `field_errors` object for any value that does not fit, and every declaration in a new `declarations` object on the listing context, so a date or period arrives with its precision and qualifier rather than as text to split.
- A declared field with a `place` now shows on the page. `eyebrow` fields read as a small line above the title (`Built · 1927–1933`), `subtitle` as a line under it, `key-figure` as a large number with its noun, and `facts` as a labelled list that sits in the right margin on a wide screen and under the title on a narrow one. A value is written once in frontmatter and read in the page's language, so a German page shows `ab 1923` for `1923/..`, and a `page` field links to the page it names. A facts row is labelled by an optional `label` on the declaration (a string, or a table per language), else the field name capitalised. A theme sets the eyebrow's separator with `--moss-eyebrow-separator`. `description` and `publisher` can take a `place` too, drawing the page's own authored value, and each placed element carries a `data-field` attribute with the field's name, listed in `moss describe` as a guaranteed hook. A site with no placed fields builds as before.
- A term kind can have a place in the nav bar: `nav = true` in its `[terms.<key>]` block of `.moss/config.toml` puts the kind's root page (such as `/partners/`) in the nav, labelled with the kind's `title`, and `weight = 2` places it among the pages by weight the way a page's own `weight` does. The entry appears once the kind has at least one term. Before, a kind's root page could only reach the nav through a hand-written page at that address.
- A folder's home page can set `color: "#a3312a"` to give every page under the folder an accent: each such page carries `--moss-section-color` on `<body>` and `data-section` naming the folder, and listing cards for those pages carry the property too, so a theme can colour a section's badges, titles or cards from one value. The nearest coloured folder wins, and a value that is not a hex colour warns once and is ignored. moss's default styles do not read it, so a site looks the same until its theme does.
- German is now a site edition. A `de/` tree (or `lang: de`, `[site] lang = "de"`, a `.de.md` suffix) gets German interface strings instead of English ones: navigation, search, reading preferences, comment and subscribe forms, event times, and dates in the German form ("15. Oktober 2026", weekdays and months in German). `<html lang>` and `hreflang` are `de`, and the language switcher labels it `DE`, as it labels English `EN`. The site scripts (search, share, comments, subscribe, sidenotes, fullscreen) read German too. The editor app's own language is unchanged.
- A folder's `color:` now also comes with `--moss-section-text`, a text colour of the same hue that reaches 4.5:1 contrast against moss's default page background in both the light and the dark theme, so a theme writes `color: var(--moss-section-text)` and a pale yellow or a dark blue stays readable. A colour that already passes is used as written. A theme that changes the page background checks its own contrast.
- `moss deploy --dry-run` now names the files it would remove, as it names changed pages. Removed pages and other public addresses stay in "Addresses going offline"; a new "Also removed" list holds the rest (a replaced stylesheet or image, as its served address such as `/style.1a2b3c.css`), the first 20 and then "and N more". Before, it gave only the count, and confirming that the removals were superseded hashed names rather than pages meant comparing two builds by hand.
- A plugin can now contribute a way of listing a folder. It declares `contributes.listing_styles` and exports `listing(ctx)`; a folder's home page then names it with `children_style: <id>`, and the editor offers it beside `list`, `summary` and `grid`. The plugin receives the pages moss's own listing would show, with their addresses, languages, translations, resolved frontmatter, rendered bodies and term pages, and returns the HTML that replaces the listing, tags for the page's `<head>`, files to write beside the page, and warnings. Without the plugin (or with `--no-plugins`) the folder is listed in moss's default style with one build warning, and a plugin that throws, times out or returns something unreadable does the same. Pages that name a plugin style are rendered on every build.
- Hand-written pages can be counted on mosspub.com hosting: add `<script src="/_moss/js/beacon.js" defer></script>`. The visit counter is now one script file instead of being inlined into every page.
- A site's `404.md` is now also written at `/404.html`, the address static hosts serve for an unknown URL, instead of only at `/404/`; `/404/` keeps working. The page is left out of the sitemap, the feed, `llms.txt`, search and every listing (before, it was listed in the sitemap and `llms.txt` and indexed for search), both addresses carry `<meta name="robots" content="noindex">`, and a `404.html` file you place at the site root is served as written.
- `moss build` now ends with one line saying what it covered, clean or not: `Built 12 pages (3 skipped) · 0 problems`, before the existing `moss: N problems reported above` line when there are any. A clean `--strict` build used to print nothing that told "zero problems" from "nothing checked". The line has no `moss: ` prefix, so a grep for problems still matches only problems. `--strict` fails on problems, which the author can fix in the folder; notes are advice and never fail it. A problem prints as `[WARN]` and counts, whichever part of moss printed it (before, a bare warning was printed but not counted, so the build exited 0 with "0 problems" beneath it). A note prints as `[NOTE]` and is tallied on the closing line only when there is one: `Built 3 pages · 0 problems · 1 note`. The dead-link report (root-relative links to a path moss did not write) is a note, not a problem: a proxy or redirect in front of moss can legitimately serve the path. A file the build left out because it is still downloading from cloud storage, a process suspended during the build and other waits on something outside moss are notes too. Build timing, the cache, the network and moss's own invariants are not the author's to fix, so they now log at INFO instead of WARN; the command line hides INFO unless `MOSS_LOG_LEVEL=info` is set. The count in parentheses is the documents that only fill a slot (`partial: true` files, `footer.md`) and so are not pages.
- Every `.js` and `.mjs` file in `.moss/theme/` is now served from a content-hashed URL (`/_moss/theme/kernel.<hash>.js`) through an import map moss writes in `<head>`; `script.mjs` also loads as an ES module. `script.js` stays a classic script, `import "./kernel.js"` and `import("./kernel.js")` load the hashed copy, and editing one file changes only its own address. Every script file is published twice, plain and hashed, so the plain URLs keep working. A theme with no script file besides `script.js` builds exactly as before; one with sibling scripts gains the map and the hashed copies, and a sibling that is not UTF-8 is left unhashed with a warning.
- Fenced blocks now follow pandoc's nesting rule: a fence with a name or `{attributes}` opens a block, and a bare line of three or more colons closes the innermost open block, whatever its colon count. `::: {.intro}` around `::: {.figure}` used to end the outer block at the inner closer and spill the rest of it onto the page; it now nests, and the docs no longer ask you to count colons. A closer of another length than its opener now closes it (it used to be body text, leaving the block open to the end of the page). An opener that nothing closes, and a closer with nothing left to close (it showed as literal `:::` text), now each produce a build warning naming the line, which `--strict` counts. The editor's block scan follows the same rule.
- `moss root <path> --json` prints the canonical site root that owns a file or folder, or `null` when no site owns it. It stops at the home directory and does not scan or change files.
- `moss render --json` renders newline-delimited `{id, source}` requests from stdin and returns the rendered HTML and moss CSS without reading a site folder. It preserves source line numbers, typesets math, and leaves relative Markdown links unchanged; raw HTML is returned as authored for the embedding application to sanitize.
- `--moss-sidebar-width` now sets the width of the side rail beside a page on a wide screen. It was documented but nothing read it; the rail kept its own fixed rule. The default is the rail's old width, so no site changes until a theme sets it.
- Completing a `:::hero` in the editor now offers every attribute it takes: `alt`, `caption`, `header`, `mobile` and `align`, plus the width words `wide`, `page` and `screen`, which `:::grid` and `:::gallery` now offer too. The width words are inserted bare (`{wide}`) in all three, where the editor used to insert `wide=`, which sets no width.
- A plugin can now show a folder's files, such as scanned documents, as pages by deriving their text. `moss import <folder>` sets the folder to show its files this way and writes a two-line page beside each file; the folder's decision is kept in the `[derive]` table of `.moss/config.toml`, and follows the folder if you rename it. On any page, `![[file#text]]` on a line of its own shows the text derived from that file, and the page can take its title from the file. `moss expand` turns such a line into ordinary editable text. A plugin that arrives with a folder, rather than one you installed, runs only when you pass `--allow-plugins`.
- A first publish from the command line can now confirm the folder's email itself. Run `moss deploy --email <address>` and, when the hosting service says the folder's key is not yet linked to a confirmed account, moss sends a sign-in link to that address, waits up to 15 minutes for it to be opened, and then publishes. Use the address of the account that should own the site: if the link is opened by a different account, nothing is changed. Without the flag nothing is sent, and the refusal tells you to add it.
- The fonts and pictures a theme's `style.css` refers to are now also published under names that change whenever the file changes (`fonts/a.<hash>.woff2`), and the stylesheet points at those names, so a host can let browsers keep them indefinitely. The plain address under `/_moss/theme/` still works for pages and your own HTML. Files over 5 MB, references that leave the theme folder or point at a missing file or a symbolic link, and absolute or `data:` addresses are left as written, and a stylesheet with nothing to rewrite keeps its address.
- A site's first build now links its videos' streaming versions and full-size hero stills. Pages were rendered before the videos were encoded, so `moss build` and `moss deploy` on a fresh checkout published every video as the plain file, and every hero with the small thumbnail, until a second run; the desktop app healed itself on its next rebuild. A one-shot build now renders its pages once more after the videos finish, and only when that encode produced a thumbnail, poster or streaming version the first render could not name. If that second render fails, the first one stands as the site and the build reports a problem, so `--strict` fails on it. The second render is an ordinary incremental build, so a site with nothing new to encode pays nothing, and a video that gets no streaming version (too short, or its encode failed) is never linked to one. `moss build --serve` without `--watch` renders once and keeps serving, so its preview links the streaming versions only after the next build.
- Text derived from a file is now wrapped in a `<div class="moss-derived" data-fragment="…">`, so a theme can tell it from your own writing and lay it out beside the file. `moss expand` still writes plain markdown, and descriptions, listing excerpts and `llms.txt` keep the words and leave the wrapper out.
- A plugin can also supply a page's description. A page that lists `description` under `inferred` (the pages `moss import` writes now do) shows it as its meta description and on the cards or rows that list it, unless the page writes its own; `moss expand` writes it into the page as it does the title.
- `moss import <folder> --recursive` shows every folder beneath it in one command, leaving any folder you already decided as it was, and prints a line per folder.
- `MOSS_DERIVE_JOBS` (1 to 64) sets how many files are read at once, where it used to be half the cores up to four.
- On Chromium browsers, the first video on a page now starts at the quality the browser's own estimate of the connection supports, where it used to start on a low rung for about two seconds before moving up. The browser's figure (rounded and capped by the browser) only picks the starting quality; after the first piece arrives the player measures the connection itself. Browsers that don't report one (Firefox), and visitors who turned on data saving or report under 1 Mbps, start as before. If that figure turns out too high and the first piece has not arrived within 3 seconds (or half its length, if shorter), the player drops to the lowest quality once and climbs again from what it measures.
- A hero that opens with a video now shows a sharp still while the video starts, instead of the small 800-pixel thumbnail stretched across the window, and keeps it for a visitor whose browser blocks autoplay or who prefers reduced motion. The build cuts the same frame at the video's own size (up to 1920x1080, never enlarged) as `clip.poster.jpg` beside `clip.thumb.jpg`, for every video, including ones cached by an earlier build, which gain it without being re-encoded. Cards, galleries and videos in an article keep the thumbnail.
- Video is delivered up to 1080p. The streaming ladder gains a 1920x1080 size at 4 Mbps, and the web copy uses it for a video that fills it, where both stopped at 720p and looked soft when a video fills a full-screen background on a high-density display. A size is offered only when the video is at least that large on its limiting side, and a long video still loses the largest sizes to the per-file size limit. Existing streaming ladders are re-encoded once on the next build.
- Every page's `<body>` carries `data-path` with its published address (`/` on the front page, `/contact/`, `/zh-hans/about/`), so a theme styles one page with `body[data-path="/contact/"]` and a section with `body[data-path^="/work/"]`, without guessing at the page's markup. `data-page="home"` is unchanged.
- `--moss-header-rule` sets the colour of the hairline under the header's navigation; set it to `transparent` on a header with a `--moss-header-bg` band, where the hairline used to draw inside the band and a theme had to write a `.nav-content` selector to remove it.
- `--moss-header-bg` and `--moss-header-ink` set the site header's band colour and the colour of its nav links and site name, so a theme no longer writes `body > header` and `.main-nav a` rules that also beat the `header=over` hero; a `header=over` page stays transparent with light links.
- A home page whose body is only its opening hero no longer renders an empty `<article class="container">` that left about 64px of blank page above the footer; `<main id="main-content">` stays and the page keeps its hidden `<h1>`.
- `--moss-cover-ink` sets the text colour on a card's tinted band (default white), so `--moss-cover-color: transparent; --moss-cover-ink: var(--moss-color-text)` gives plain readable cards without class selectors.
- A hero of several videos that play one after another now shows a clip indicator above its caption: one thin bar per clip, the playing clip's bar filling as it plays. Each bar is a button that jumps to that clip (staying paused if the reader paused). It is not shown under reduced motion. The sequence's pause control is now the same localized checkbox as a rotating hero's, instead of an English-only button.
- A `:::hero` with slide captions and words no longer draws them over each other: the caption sits directly above the words (side by side with `align=end` on a wide screen), and in a stacked phone hero it is a credit line under the picture. The pause button stays at the bottom end when captions are present. `--moss-hero-max-height` now also sets the height of a `mobile=overlay` hero on a phone, so `100svh` fills the first screen.
- Slide captions on a hero with words no longer paint a dark gradient of their own on top of the hero's bottom shading (it showed as a rectangular step beside `align=end` words).
- A multi-slide hero taller than its videos' own shape (`--moss-hero-max-height: 100svh`) now fills the whole frame with every slide instead of leaving a band with no picture at the bottom; its captions no longer paint a second shadow that showed as a band; and on a phone with `header=over` the pause button sits below the header's buttons instead of under them.
- An image's bracket text ending in a bare `|` is its alt text only: `![Two dancers face each other on a pink stage|](x.jpg)` renders the image with that alt text and no figcaption, so alt text can be given without a visible caption. Wikilink embeds (`![[x.jpg|…]]`) are unchanged. The same form works inside `:::gallery`, where it used to leak the `|` into the alt text and the viewer caption. A width or percentage token can come before the bare `|` (`![A lake at dusk|page|](lake.jpg)`): the image takes that width with no figcaption, where it used to show the `|` in the caption.
- `:::hero {header=over}` on a page's opening hero lays the site header over the photo: the header is transparent with light type, and the hero starts at the top of the page under it. Other heroes ignore the option.
- `:::gallery rows` lays a gallery out as justified rows: each row fills the width and every photo keeps its proportions, with `--moss-gallery-row-height` setting the row height.
- `breadcrumb: label` on the home page shows each page's parent section as a small link above its title, in place of the header trail.
- On a site with the floating nav island (`[site] floating_nav = true`), a long page gets a contents ruler on wide screens: one short dash per section in the left margin, pinned to the window, with the section titles opening beside it on hover or keyboard focus (or a first tap on a touch screen). The current section's dash is longer and in the accent colour, sections already read are darker, and a title too long for the margin ends in an ellipsis. It appears only where the margin leaves room for at least about seven CJK characters of title, fades out while the article's body is off screen (over a cover above it, past the end of it), and is left out under vertical typesetting, in print, and when its dashes would not fit the window's height. While it is on screen the island's sections button is hidden, so a page never shows two contents menus. A theme can switch it off with `.moss-contents-ruler { display: none }`. Where the ruler is not shown, the island's sections button names the current section before its icon (ended with an ellipsis in a fixed width, and left out on windows too narrow for it), the icon is now a small ruler, and the sections panel marks its rows the same way as the ruler instead of with a bold label and a side rule.
- Event pages publish calendar files. A page with `start:` gets an `.ics` file beside it (`/events/talk/event.ics`) and an "Add to calendar" link in the meta line under the title, beside Tickets and Online, and a folder with a home page publishes a subscribable `calendar.ics` (`/events/calendar.ics`) of the events its listing shows, with a `webcal://` subscribe link on the folder page. Times with a `timezone:` are written with that zone, so they land correctly in every calendar app; a timed event without one is written as floating local time and the build warns once. An all-day `end` stays inclusive on the page and is converted to iCalendar's exclusive end in the file; `status: cancelled` writes `CANCELLED` and `postponed` writes `TENTATIVE`. Adds the `jiff` crate (bundled time-zone data, about 200 KB) to `moss-build`.
- An event page's meta line under the title shows the event's facts in place of the posted date: its time in the page's language (`Sunday, November 1, 2026, 2:00–4:00 PM`), a `status` label, the `location` when it is not a place page, and `Tickets` and `Online` links. A cancelled event's time is struck through.
- An event page publishes schema.org `Event` markup in place of `Article` markup, with its dates, status, place, tickets and online location, so search engines can show it as an event.
- Listings sort a page by its `start` when it has one, so `sort: date` and `sort: date-asc` place an event by its time without a repeated `date:`, and a row or card shows the event's time and place.
- `children_group: upcoming` (or `group:upcoming` on a folder embed) lists events that have not ended first, soonest first, then everything else, newest first.
- An event's time carries the same date parts as a listing's time, so a theme can set the date large and the time on its own line.
- The comma between an event's date and its time is a `moss-when-sep` span, so a theme can hide it.
- An event card with a `tickets:` address gets its own Tickets link beside the title, which still links to the event page.
- An event card with an `online:` address gets an Online link beside Tickets.
- The separator between a card's date or place and its credits is a `moss-event-sep` span on every card, so a theme can style or hide it.
- An event's Tickets and Online links carry `moss-event-tickets` and `moss-event-online`, and a listing's place is a `moss-event-place` span after a `moss-event-sep` separator, so a theme can tell them apart and style them.
- A folder's home page can set `cascade: {timezone: …}` once for every event beneath it, and an event that names its own zone keeps it.
- The agent guide gains a section on your own JavaScript and drawings: the theme `script.js` is one classic end-of-body script on every page, a dynamic `import()` reaches sibling theme files at `/_moss/theme/<path>`, raw `<svg>`, `<canvas>` and `data-*` pass through, and an SVG in a partial must open on its own line and hold no blank line or it is wrapped in a `<p>` or cut short.
- A header nav link no longer needs a page behind it: a file with `partial: true`, `nav: true` and `external_url:` appears in the header nav as a link to that address (`#anchor`, `/path#anchor`, `mailto:`, `https://`), ordered by `weight` like any nav entry and labelled by `nav_label` or `title`. It is still no page and stays out of the sitemap, feeds, search, `llms.txt` and listings. A partial with `nav: true` and no `external_url:` adds nothing, and the build now says so by file name.
- In `footer.md`, each heading now starts a column, and anything after a `---` line is the bottom row. The heading and what follows it, up to the next heading of the same or a higher level, are wrapped in a `<section>`, content before the first heading is a section of its own, and the default stylesheet lays the sections out as columns across the page width, stacking on a narrow screen. The blocks after the first `---` are wrapped in `<div class="footer-bottom">`, shown as one row with space between them. A `footer.md` with neither headings nor `---` is unchanged. Footer headings written in markdown no longer get an id or a permalink link, even with `heading_anchors = false`, so a footer `## Contact` no longer duplicates the id of a page's own; an id written in raw HTML is kept.
- A `key=value` pair in a fenced div's attribute block is now written onto the `<div>`, by the rule pandoc's HTML5 output uses: a key that is a standard HTML attribute in pandoc's list (`title`, `lang`, `style`, `width`, ...), starts with `aria-` or `data-`, or contains a `:` is written as it is, and any other key gets a `data-` prefix. `::: {.figure fig=teapot title="A teapot"}` gives `<div class="figure" data-fig="teapot" title="A teapot">`; `id=` and `class=` pairs become `data-id` and `data-class`. Before, the pair was dropped without a warning, so a script could not find the block it was meant to enhance.
- A page with `partial: true` in its frontmatter is a transclusion source only: `![[name]]` still inlines it, but it is not built, so it has no URL and is absent from nav, sitemap, feeds, `llms.txt`, listings and `moss list` (which shows it as hidden). Before, a reusable block such as an inline SVG published as a live page of its own, and `draft`, `listed: false` and `_`-prefixed folders did not prevent it.
- The two reference spellings are interchangeable. `![attrs](x)` renders exactly what `![[x|attrs]]` renders for every kind of target, so a page, table, notebook or folder (`![](notes/essay.md)`, `![](journal/)`) and a YouTube, Vimeo or CodePen address (`![](https://www.youtube.com/watch?v=…)`) can be written in standard Markdown, with the text in the brackets read the way the text after the pipe is. A gallery line accepts a file name with parentheses (`photo (1).jpg`) written as a standard image.
- Served output changes: `![[photo.jpg]]` with nothing else is now a plain image like `![](photo.jpg)`, a bare `<p>` instead of a `<figure class="moss-image">`, so a theme rule on `.moss-image` no longer matches it; the default stylesheet centers a plain image narrower than the column in both spellings. A wiki embed of an image URL is an image rather than a frame around it, and `![](gone.md)` for a page that does not exist is an unresolved link, as `![[gone]]` is, instead of a broken `<img>`.
- The docs and the agent skill write images and media in standard Markdown, and the importer writes downloaded audio and files that way too: `![](photo.jpg)` for an image and `![](clip.mp4)` for a video, audio, PDF or 3D model file, with a path relative to the page. Wikilinks (`![[photo.jpg]]`, `[[Page]]`) remain fully supported and still find a file by name alone.
- Maps can be placed explicitly in article text with `![[#|style:map|align-right 50%]]`, using the current article’s locations, or a named document in place of `#`. Width, alignment, and captions use the existing embed controls, and a map of the current article replaces its automatic locator.
- `moss comments list` shows every comment on a site, newest first, with the page it is on and whether it is hidden, and `moss comments hide <id>` / `unhide <id>` keep a comment (and the replies under it) off the site at the next publish or bring it back, so spam can be dealt with from the command line before publishing. Hiding uses the site's own signing key and fails rather than create a new one; `--json` is supported throughout.
- A page or folder can set `nav_label:` to show a shorter name in the site's nav bar and footer links than its `title:`, so a long title such as "Course of Reading" no longer has to crowd the bar or be shortened everywhere. The page's own heading, browser tab title, listing cards, breadcrumbs and feeds keep the title; a blank `nav_label` is ignored.
- A page in the nav bar that sets `external_url:` now links there from the nav: an `https://` address, `mailto:`, `tel:`, a section anchor such as `#services`, or a site path. `nav_label` still names the entry and the page itself is still built. Only the header nav does this; footer links keep the page's URL.
- A hero that rotates through several pictures can now be paused: a small button in its corner stops the changing pictures (and starts them again), and they also hold still while a reader hovers over the hero or tabs into it. The button needs no script and is hidden for readers who have asked for reduced motion, who already see one still picture.
- **`moss-build` API:** the preview bridge can hand its host a bitmap of the page it is in. A host window posts `{ type: "moss-capture-request", id }` to the preview frame; the page answers the parent window only, with `{ type: "moss-capture-response", id, ok: true, width, height, bitmap }` (a transferred `ImageBitmap` of the page at its current size and scroll position) or `{ type: "moss-capture-response", id, ok: false, error }`. Nothing is rendered until asked, and a resource that does not arrive within 2.5 seconds is left out rather than waited for. The bridge's `moss-navigation` message carries `capture: true` so a host can tell a bridge that answers from an older one.
- **`moss-build` API:** `RegistryIndex::starters()` reads the registry's `starter` entries (new `StarterEntry` and `TourStop` types, with a starter's optional `demo_url`) beside `plugins()`, which still excludes them. Starters share the index's signature, serial and revocation rules and its id rules; a starter row that cannot be read is dropped without failing the index.
- **`moss-build` API:** `MossEvent::StarterState` carries one starter's whole state row (`StarterStateRow`, `StarterState`, `StarterFailure`, and `StarterProgress` for a copy into a folder in progress) for a host that downloads and previews starters, and `zip_extract::extract_zip_capped` unpacks an archive under the plugin extractor's guards with ceilings the caller sets, so a host unpacking a downloaded archive can cap it at what that archive can plausibly hold.
- A site with no favicon of its own now gets moss's default tab icon on a round ground, light in a light browser and dark in a dark one, so the mark stays readable on any tab strip colour instead of vanishing on some tinted browser themes. A favicon you supply is still used exactly as you made it.
- A site can redirect an address by hand: a `[redirects]` table in `.moss/config.toml` maps an old address to a new page, file or `https://` link, covering a moved `.html` file or a link out to another site. Every redirect the site has, including a renamed page and the old `/feed.xml`, is also listed in `_moss/redirects.json` for hosts that can answer with a true permanent redirect.
- A publish that would stop serving an address the site has served is now refused, unless you deleted the page or file behind it. `moss deploy` lists each address with what happened to it (a page that moved, a generated file no longer produced, a file still in the folder that is no longer published) and, for a moved page, the exact `"/old/" = "/new/"` line to add under `[redirects]` in `.moss/config.toml`. Add the redirect, or pass `--accept-removals` to publish and accept losing exactly those addresses; a different address that goes offline later asks again. After a publish, the addresses you removed are listed by name instead of counted. `moss build` prints the same addresses as an advisory without changing its exit status or the `--strict` count.
- `moss deploy --dry-run` builds the site exactly as a deploy does, including any plugin the flags allow (the build may use the network as any build does, for plugins and for link previews), and prints what the deploy would do: the pages added, edited, deleted and restyled, the addresses that would go offline, and the upload and remove counts since this folder's last publish (unknown when there is none). It uploads nothing and records nothing, fails where a deploy would fail on a local check (no site yet, a config from a newer moss), says when a deploy would register a site or create a signing key, exits 1 when the real deploy would be refused, and says that it did not check what needs the server, such as whether another copy published since.
- `map` is now the one per-page switch for a page's own map, both ways. `map: false` on a located article hides its locator, and `map: true` shows it on a site whose `[site] locator` is `none` (drawn right-aligned, the only placement there is); unset follows the site. On a place page the key keeps its meaning — that page's own term map, on or off. A page with `map: true` and no `location:` that resolves to a place with coordinates draws nothing and prints no error; `route: true` draws on whichever map the page shows. Before, `map: false` stopped at place pages and the locator ignored it.
- `line = false` in a place-typed `[terms.<key>]` table drops the automatic "Location: …" line from every page, for a site whose design carries the place some other way. The default is unchanged (the line renders); a page's `location:` still feeds listing cards, the places root, each place's page and every map, including the locator, exactly as before. Like `explorer`, the key is read only for a place-typed kind and ignored on any other.
- A `[terms.<key>]` table with `cards = true` shows that kind's names on every listing card for a page that has them, each followed by its role, as in `Ada Example, conductor`.
- Any frontmatter field named in a `[terms.<key>]` table's `fields` list is a name-list field for that site, so a site can add its own dimension, such as a concert's `conductor`.
- A page whose `location:` list is already in travel order can set `route: true` to draw it as a route: a dashed line through the stops, in that order, with numbered badges, on that page's own map and the locator beside it. Precision is still the privacy control — a country-precision stop is too coarse a point to draw a line through, so it blocks the whole route and prints one build diagnostic naming the page and that stop, while a region-precision stop joins the route at the same soft area marker it's already shown with, its badge drawn as an outline rather than filled so it still reads as an area rather than a point. Two stops close enough that their badges would overlap offset the later one with a short leader line back to its real position. A listing map — the `/places/` root, a folder's `style: map` card — never draws a route, regardless of the flag, since there is no single page-ordered list to draw one from. Two stops that straddle the 180° meridian currently draw a straight line across the whole map rather than the short way around; routes that stay on one side of it are unaffected.
- Places get maps. With `[site] locator = "align-right"`, a page whose `location:` names a place in `.moss/places.toml` shows a small map beside its place line; each place's own page carries a map, `/places/` shows them all on one world map, each marked by its own precision, and `![[/places/<place>/|style:map]]` embeds one anywhere. The maps are drawn at build time as inline SVG, with no tiles, scripts or third-party requests, in a cut-paper style: stepped land elevation and sea depth with smoothly curved edges, their colours spread over the heights and depths each map actually shows, under soft light from the north-north-west; rivers that keep their bends, lakes, ice, reefs, salt flats and built-up areas; a small globe showing where the frame sits; and matching light and dark themes. A map that crosses the 180° meridian or reaches toward a pole draws without a seam. A map whose places span continents draws at the detail its size can show, instead of being left out. A place's precision in the gazetteer is also its privacy: the closest a map ever zooms is a frame about 10° across, an exact place or city is a small outlined dot that keeps its size however small the map is shown, and a region or country is marked by a soft fade rather than a pin. The locator sits beside the article's opening text — its first paragraph, list or blockquote — level with that text's own first line; an opening heading, rule or photo stays the full width of the column, above the map rather than squeezed beside it.
- The `/places/` page is now a map you can pan and zoom, with the articles along the bottom, clusters that open into a ring where the map can't separate them, and detail that loads in as you zoom past the world map's own resolution; without JavaScript the static map stays exactly as it was. A dot marks each work by its own place, bunching into a cluster count where several sit close together; zooming in far enough that a cluster could separate does, and one that genuinely can't — two points too close to ever pull apart — blooms into a small ring of its own dots instead, scoping the article row below to just those while the rest of the map dims. Clicking a work, on the map or in the row, expands its card in place with a description, its place names, companion pages, and a link to read it, and fits the camera to everywhere that work is set. The camera, the current place, and the selected work all round-trip through the URL, so a reload or a shared link lands back where you were. Major cities, mountain ranges, peaks and river names now label the map itself, in the page's own language, thinning out and filling back in as you pan and zoom so they never cover a marker, each other, or the controls. A breadcrumb at the top of the map always names where you are — every work, or one place — and clicking an earlier step widens back out, while the last step opens a menu of the places inside it, listed by how many works each one holds, for digging back in. The small map beside a located article, and any `![[place|style:map]]` embed, becomes this same live map too, once it's scrolled near enough to view: it keeps to the static image until then and stays it entirely without JavaScript, when the live map fails to load, or on a data-saving connection, where it loads only on a tap. Collapsed, it shares its gestures with the page around it — ctrl/⌘+wheel or a pinch to zoom, two fingers to pan, one finger left free to keep scrolling — with a single button to expand it full size. Expanded, the map keeps its scale, so the larger frame shows more of the surroundings rather than the same view enlarged, and redraws at the larger size so it stays sharp. An article's map marks every place the article names, and once expanded its breadcrumb starts with a switch between this article and all articles: all articles opens the whole map with the article's own marker ringed and the other works along the bottom, and this article brings its places back. A map that draws a route stays the static image, since the live map does not draw routes yet. A river's name appears once per stretch of the view instead of once per segment.
- A new `[site] header` setting in `.moss/config.toml` controls what leads the header. The default, `"brand"`, is today's masthead: the site name (or a breadcrumb trail, on a page with no nav items around it) on the left, nav items and the theme toggle on the right. `[site] header = "nav"` drops the site name from the header on every page — home page included — and opens the nav instead with a Home link, followed by the site's own nav items in the usual weight order, all left-aligned; the theme toggle (and search, if enabled) stay on the right. The Home link marks itself `aria-current="page"` while you're on the home page, the same signal any other nav item gets when it's the exact page being viewed. This mode drops the breadcrumb trail, so a page nested deeper than its own section's nav item — `/essays/2024/some-post/` under an "Essays" item at `/essays/` — marks that item `aria-current="true"` instead, the one remaining cue for which section a deep page is under.
- A page's footer no longer renders at all when it has nothing to show — no `footer.md`, no `footer: true` pages, no feed link, no subscribe form, no plugin footer content. Before, an empty footer still printed its divider and its own blank band above moss's colophon line; now the whole element is gone and the colophon sits directly under the page content.
- A chapter or companion page in the same folder as a located work's home page now inherits that work's place, unless it declares its own `location:`. A folder's home page is the page named exactly after the folder itself; a page that instead declares its own `location:` keeps it, and a folder whose home is `index.md` or another index file is unaffected — none of its children inherit anything.
- A listing card now shows a page's resolved place next to its compact date — a grid card, a summary card, and a plain date-and-title row alike — so a folder of dated, located pages (a chronology of lectures, say) reads as a chronology of places rather than just a column of dates. It's the same name, or names, the page's own automatic place line already shows, joined the same way; a folder's own article count is unaffected, since a count isn't a date to sit beside.
- `sort: date-asc` orders a folder's children oldest-first — the reverse of `sort: date`'s newest-first default — for a chronology meant to be read in the order it happened, like a sequence of lectures. Year-grouped listings lead with the oldest year under it, same as the rows within each year; `sort: date` and every other axis are unchanged, and `date-asc` works the same way in a `![[folder|sort:date-asc]]` embed.
- An import writes a source page's gallery as one `:::gallery` block with each image once, in source order, instead of a column of separate images.
- An image whose alt text is only a file name is imported with an empty alt, so the file name does not show as a caption under the photo.
- An import downloads the documents and media a page links to on its own site (PDFs, scores, office files, images, audio, video, archives and calendar files) into the imported folder, so those links keep working. A file over 100 MB is skipped with a warning.
- Markdown definition lists render: a term line followed by a `: ` line becomes a `<dl>` with `<dt>` and `<dd>`, so a credit like `Set Design` then `: Ines Varga` is marked up as a term and its definition. A paragraph followed directly by a line starting with `: ` now renders the same way, so a site that used that pattern as prose should check those pages.
- Folders synced by Nextcloud's Mac app are recognised: the loading screen names Nextcloud instead of showing its storage path, and downloads say they come from Nextcloud.
- A page can have its own script and stylesheet: put `essay.js` and `essay.css` beside `essay.md` with the same name and only that page links them, the stylesheet after the theme's and the script as a module after the theme's. A folder's home page owns `index.js` and `index.css` the same way.
- A folder's `cascade:` can carry a declared field (`[fields.<name>]`), so a value every page in the folder repeats is written once. A page's own value wins, and a cascaded value is checked against the field's type and `in` scope as a page's own value is. Before, a declared field named in `cascade:` was ignored with a warning.

### Changed

- Every request moss sends to the moss host on your behalf (publishing, domains, comments) is now signed over the whole request: its method, address, query and body. A copied request can no longer be replayed with a different body. The sign-in email names the app and the kind of computer that asked ("moss command line on Mac Studio"), so you can tell a sign-in you started from one you did not; the computer's own name is never sent.
- `moss plugin install` refuses a plugin its publisher marks as a preview (`"preview": true` in its manifest or registry entry) unless Preview features is on in moss's Settings, and the refusal says how to turn it on. The app's catalog already hid these plugins; now typing the id cannot go round it. A preview plugin already in a site keeps running.
- When the header's site name, links and tools no longer fit on one row, search, language and theme stay on the first row beside the site name or the breadcrumb trail and the links take a row of their own, on every page alike. Before, the tools trailed the links on the second row and moved with them. On a phone a long site name stays beside the menu button while it takes at most two lines.
- Share and Copy on selected text are a site setting now, `selection_tools` under `[site]` in `.moss/config.toml`, and off unless a site turns them on. A site without them ships no QR codes, no share-card script and no selection script (about 10 kB less script on every page); a site that set nothing loses the two buttons and its `qr/` codes at its next build, and the publish check reads the missing codes as the site's choice. Comment on selected text still appears on a page with comments.

- Dragging pages into a folder works in the browser editor: `move_entries` (`{"paths": [...], "targetDir": …}`) is served over the HTTP command carrier. A name already taken in the folder gets the next free suffix (`a-2.md`), links follow each page, and the whole move is one undo, the same as a rename.
- The browser editor's add list knows where the last build placed the open page and the value it gave each field the page leaves out: `page_facts` (`{"filePath": …}`) is served over the HTTP command carrier, and a loose document refuses it with the no-project error. `describe_source_role` no longer fails with "not inside project" when the folder was opened through a symlink.
- Deleting pages in the browser editor asks again before it breaks links to them: `scan_references_for_delete` takes `{"paths": [...]}`, the shape the editor sends, where it took one `path` and the confirmation was silently skipped. `get_cloud_unavailable_files` and `get_publish_preflight` take the `folderPath` the caller asks about and refuse one that is not the open folder. Dropping the first image on a page whose attachment folder does not exist yet creates the folder. Over the carrier, the file tree keeps publish dates it has already read between listings.
- `rename_entry_with_refs` over the HTTP command carrier answers with a summary (`moved`, `edited_link_count`, `edited_pages`, `skipped_pages`, `undo_id`) instead of the applied plan, and `undo_rename` takes `{"undoId": …}` instead of `{"applied": …}`. The id works once, in the folder the rename ran in, and the last 20 renames can be undone. A client that sent the plan back must send the id. `editor_bootstrap` over the carrier now answers with the schema that includes the installed plugins' fields and the site's name-list fields, the same schema `validate_content` checks against, and `resolve_url_for_file` reads the live build instead of the folder's first one.
- `save_editor_content` over the HTTP command carrier takes `expectedHash`, the SHA-256 of the file bytes the caller last read (every parse now returns it as `hash`), and writes only when the file still has it. A file changed since answers `{"status":"conflict","disk":…}` with the parsed text on disk and writes nothing. `saved` returns the new `hash` in place of `mtime_ms`. The file is rewritten in place, so it keeps its inode, mode and links.
- A heading's automatic id drops punctuation, the way GitHub's does: `## Breit, warm, hinter Möwenfelsen.` is `#breit-warm-hinter-möwenfelsen`, not `#breit,-warm,-hinter-möwenfelsen.`, and full-width punctuation such as `，。《》` goes too. A link to the old id still lands: the heading carries it on an empty element inside it. A heading of punctuation only is `#section`, and an id written as `{#v1.2}` also answers `#v12`, the spelling `[[Page#v1.2]]` links to.
- A folder shown as a card in a grid is a tile again: its cover, page count and title, without the folder note's `description:`, which a third of the column cut short. The description still shows on the folder's page and in list and summary listings.
- The open contents list of a `contents: pictures` page fades its names with distance from the pointer, down to a colour at about 4.6:1 against the fade behind them over a black or a white picture (`--moss-contents-faint`), where before they went only to the secondary text colour, which is about 6:1 with the default palette. The list works the colour out when it opens, from the text colour and the colour under it (the page, or a coloured band in any colour syntax), so it holds for any palette; where the text itself falls short of 4.6:1 there, the names keep the secondary text colour. The fade behind the names is solid 2rem further out, so the longest name stays on it. The focused row's dash is full ink.
- A collage quote is set as type, not as a headline: at the tile's top at 15 to 17.5px (13.5 to 15px when long, 16px on a phone), with no automatic hyphenation, and its source pinned to the tile's foot in 11px mono, in the secondary ink, with no underline and a hairline above it as wide as the source. The source's link covers the whole tile, so the tile stays a link. A quote still never overflows: its size steps down with the tile's width, and its row grows to fit the words. Before, a quote was about 20px, centred, hyphenated mid-word, and its source was an underlined accent link in the body face. A theme rule such as `article a { color: … }` still colours the source, as it colours every link.
- A collage credit shows its whole title at every width from 48rem, in 500 weight, balanced, with ↗ kept to the title's last word when the picture links. It is never cut to an ellipsis, broken mid-word (its size follows the tile's width) or clipped by the label's height: the facts line goes first. The facts line is hidden under 900px and in tiles too small for it, and where it shows the credit takes up to 55% of the tile instead of 40%. Below 48rem no credit is drawn on a picture and the tile links straight to the picture's page; the credit stays in the page for screen readers, a link in it keeps its tab stop and shows the credit while focused, and on a touch screen it shows in the picture viewer.
- A picture shown whole (`contain`) in a collage keeps 12px of paper around it instead of filling the tile edge to edge.
- A body picture's `sizes=` now leads with `auto,` and keeps the content column as its fallback (`auto, (min-width: 48rem) 47.25rem, 100vw`). A lazy picture a theme draws small, such as a cover in a link or a list drawn 104px tall, now fetches for its drawn width instead of the 1600px file; an eager picture or an engine without `auto` still gets the full column, so a picture drawn at the column's width is never understated.
- The contents list comes up when the first section's heading reaches the list's own top, not when the heading is some fraction of the way up the window. Before, it came up when the heading was above 85% of the window's height, so a page's opening showed the list or not depending on the window's height (at 1100px wide and 900px tall the list covered the opening; at 1360px it did not). Its open veil is now translucent (95%) rather than opaque.

- A page with `contents: pictures` keeps a lane free for its contents list where the list can stand in the margin (a window at least 64rem wide, a mouse or trackpad, a horizontal left-to-right page): the text column narrows to `min(column, window − 2 × 92px)` in CSS, so the list never sits on the text and nothing moves after load, and the floating bar no longer shows on that page, over a band or the closing picture included. A page without the field keeps its column. The fade behind the open names takes the colour of the block under the list, so it no longer draws a page-coloured patch over a tinted band.
- The contents ruler steps aside only where a wide block's content reaches its margin: a `screen` picture or gallery still sends it away, but a band whose words keep the text column no longer does.
- On every page with the floating nav bar, the current section is now the last one whose heading has passed 35% of the window's height, where before it was the one whose heading had reached the bar at the top. The mark on the contents ruler, the section named on the bar and the current row of its panel change as the reader reaches a section rather than once it has nearly scrolled away. A fragment jump still marks the section it went to. On a page with `contents: pictures`, the focused row of the open contents list sets its name a little larger and in medium weight.

- `moss build` with no folder builds the site containing the current directory, found the same way `moss history` finds it. Before, it printed the usage and exited 1. Flags work without a folder (`moss build --strict`), and `moss build <folder>` is unchanged.
- **Breaking:** a page marked `draft: true` is no longer published. It still builds and shows in the preview, but `moss deploy` and plugin deploys leave it out, so its address stops working on the live site; before, it was published at its own address and only hidden from lists, feeds and the sitemap. The first publish after this change lists those addresses as no longer published without asking you to accept them. If another page links to a draft, publishing stops and names each link. To keep a page reachable by its link but out of lists, use `listed: false`. `moss build` still writes the draft into `.moss/build.nosync/current/` for the preview, so delete draft pages before uploading that folder by hand (`moss list` shows which they are).
- When mosspub.com hosting is not taking new sites (the server reports a site limit of 0), publishing says so, and where the server offers a contact address, tells you to write there to hear when it reopens. Before, it read "includes 0 sites".
- A page with no `cover:` is now listed with its own first picture: its opening hero's picture, else the first figure, gallery picture or grid-cell picture in its body. Listing cards, grid cards and `covers:only` all see it. The picture is not drawn again on the page itself. A picture set inside a sentence, in a heading or a table, inside a link to another page, a vector or video, and a remote or `data:` address are not taken. Write `cover: false` to list a page without a picture, or `cover: file.jpg` to choose another. The share image follows the same rule: it also takes a gallery's first picture now, and no longer takes a picture set in a sentence, a heading or a table, inside a link to another page, or a vector.
- The wording now says mosspub.com hosting, a service provided by Symbiosis Lab, instead of "moss hosting": in `moss deploy` help and messages, `moss history`, the agent skill and the docs. moss publishes anywhere a deploy target or plugin reaches, and mosspub.com is one destination among them.
- A declared term kind with no `title` is now headed by its key capitalized ("People", not "people") on its root page, in the page title and in the breadcrumb of its term pages, matching its menu entry.
- Term pages are now per language edition. An author, tag or site-declared term used on pages under `de/` has its page at `/de/<kind>/<name>/`, listing only German pages, beside the default edition's `/<kind>/<name>/`; the pair are translations of each other, in the language switcher and as `hreflang` alternates. Byline links, `ctx.terms` for listing plugins and `<field>_page: true` claims stay inside the page's own edition, and the same claim on a page and its translation is no longer a duplicate. A kind with `nav = true` gets its nav entry in every edition that has one of its terms, and a page shows only its own edition's entry; `title = { en = "Partners", de = "Partner" }` labels that entry and the kind's root page per language. Without a `title`, a built-in kind's root is named in its edition's language (`作者` under `zh-hans/`), or in the site language's in an edition moss has no interface strings for. This changes sites with a language tree that use terms: a name only German pages used moves from `/<kind>/<name>/` to `/de/<kind>/<name>/` and the kind's root moves the same way, and the old addresses forward there. A tree for the site's own language (`en/` on an English site) is part of the default edition, so the root home now lists its pages. On a site whose root holds nothing but its home page, that tree is an edition like the others and the root is only a language chooser. Place-typed kinds are unchanged.
- A language edition's home and top level now behave like the root's. `de/index.md` lists its whole tree, subfolders included, and never a page of another edition or of the root, and a page directly inside `de/` joins the German nav bar without `nav: true` and is left out of the German home's listing. This changes sites with language trees whose home page relied on the narrower default of listing only direct children, including a home moss generates because there is no `de/index.md`; add `children_depth: direct` to the home to keep that listing. Every page of an edition, generated ones included, links its site name to the edition's home.
- On a page that is also a term's page (a person's own page that their name links to), the list of pages carrying the term now comes before a closing `## Sources` or `## References` section (`## Quellen`, and the Chinese equivalents) instead of after the whole body, so the sources stay at the foot of the page, in reading order as well as on screen. Any other page body is unchanged.
- `moss import` turns a site builder's map block into a map with a directions link.
- `moss import` lists, page by page, the embedded widgets it could not carry, instead of only counting them.
- Hover link previews now open only for a link inside a page's written paragraphs. They no longer open over hero captions, image captions, credit lists, cards, lists, navigation, the header or the footer, where a card hid the work the link points at. Links written in ordinary paragraphs keep their previews, so a site that links from its prose is unchanged. The `[site].link_preview = false` setting that turns previews off is now documented in `moss describe`.
- A closing picture's words start close to the top of the picture (24px on a desktop) and its heading sets tighter; a theme's width cap (a length, `clamp()` or `ch`) or `line-height` on that heading no longer makes the build give up on ink for the words.
- A link in a closing picture's words is a button in the text colour on the page colour at 80%, so it reads on any picture.
- A closing picture's credit sits in the page's text column, right-aligned to its end, on one line where it fits, in moss's UI face; `--moss-hero-credit-font` sets another. It is painted in `--moss-color-text-secondary`, and the build measures that same colour.
- A `panel=none` note gives the worst spot and the typical ground side by side.
- On a `contents: pictures` page, the controls (search, language, theme) in the foot of the window are hidden while the closing picture is in view, wherever the contents list itself is away, and return with it, instead of floating over the picture's sky. They stay reachable at the top of the page and, with the list, as it comes back. `--moss-closing-clear` is gone.
- A wide image is shown as a sideways-scrolling strip only when it is more than four times as wide as it is tall (it was three), so wide logos and banners fit the column instead of being cut off. Tall images keep the three-times rule.
- A video is no longer padded up to a fixed bitrate. Every encode, the web copy and each size of the streaming ladder, now aims at a picture quality (libx264 CRF 23) and treats the rate for its size as a ceiling, where it used to aim at that rate and spend it whether or not the picture needed it. Footage that needs the rate is held to it as before; a simple picture gets much smaller. A 91-second 1708x1080 screen recording dropped in as a raw 70 MB `.mov` is published as a 6.1 MB file, where it was 22.5 MB, and its seven ladder sizes total 15.5 MB. The streaming playlist advertises each size at what its segments measure (their peak and their average), on every ffmpeg version, so a size that came out light is offered to a slow connection. The web copy is now one encode pass instead of two. Every video that is re-encoded at all is re-encoded once on the next build; no address changes.
- `moss import` keeps an embedded form or other hosted page from the original site as a frame on the page, with a link under it, instead of replacing it with a link.
- The series navigation's previous and next links show a visible "Previous" / "Next" label (localized) above each title, so the direction no longer rests on the arrow alone. A theme selector that targets the title as a direct child of the link now goes through `.moss-series-nav-text`, which wraps the label and the title.
- A folder shown as a card in a grid now shows its folder note's `description:` under its title, beside its page count.
- A page's card with no `description:` now shows its first `byline:` row under its title, in the description slot. An explicit `description:` still wins, and the page itself is unchanged. Folder listings in the non-grid styles take the row as written before they fall back to a body excerpt.
- A key in `cascade:` that cascade does not carry is reported as a build warning naming the keys it does carry, where it used to be dropped without a word.
- An unresolved folder embed is a build problem, so `moss build --strict` exits 1 for it.
- **BREAKING:** A site theme can now override `--moss-cover-color` and `--moss-hero-panel-bg`. moss used to write both as inline `style` custom properties, which no stylesheet rule can outrank. It now publishes the per-item values as `--item-cover-color` and `--item-hero-panel-bg` and paints with `var(--moss-cover-color, var(--item-cover-color))` (and the same shape for the panel), so a theme-set token wins and, with none set, each card and hero keeps its own colour. **A theme that read the inline `--moss-cover-color` or `--moss-hero-panel-bg` of a card, grid cell or hero must read `--item-cover-color` / `--item-hero-panel-bg` instead.**
- Each `:::gallery` image is now wrapped in `<a class="moss-gallery-link" href="<full image>" data-title="<alt>">`, inside the `.moss-gallery-item`. With `fullscreen.js` (shipped site-wide when any page has a gallery) the link opens the image in the full-screen viewer and the arrow keys step through that gallery; without it the link opens the image. **BREAKING:** A theme that styled `.moss-gallery-item > img` by child combinator needs to target `img` as a descendant.
- `FileChangeEvent.modified_paths` is now filled in: the page sources (markdown, slot files included) whose bytes changed in the rebuild, plus `.moss/config.toml`, `.moss/places.toml` and the theme `style.css`/`script.js` — the only other sources read synchronously enough for the diff to be race-free — deduped against `source_creates` and `source_renames`. It was documented as logging-only and was always `None`; a rebuild whose only change is such an edit now emits an event too.
- **BREAKING (`moss-build` API):** `markdown::process_markdown_file` takes one `SiteMarkdown` value in place of its four `implicit_figure`, `math`, `hard_line_breaks` and `heading_anchors` bools; the value also carries `[site].typesetting`. `SiteMarkdown::default()` is the drop-in for the common `false, true, true, true`; set only what differs, e.g. `SiteMarkdown { math: false, ..Default::default() }`. A caller with a `SiteConfig` passes `site_config.markdown()`. `folder_embed::expand_markers_in_documents` gains a trailing `site_typesetting: Option<&str>`.
- A page in the navigation now shows its title, like every other page. A navigation page that already has a `# Heading` in its body still shows one title.
- **BREAKING (`moss-core` API):** `moss_core::heading::title_outcome` lost its `hidden_by_chrome` parameter, which only nav pages set; a nav page now shows its title.
- **BREAKING (`moss-build` API):** `deploy::resolve_publish_inputs`, `deploy::push::run_hosted_deploy` and `deploy::prebuilt::run_prebuilt_deploy` take `overwrite_newer: bool` after `requested_site_id` (pass `false` to keep the stale-copy refusal), and `cli::deploy::DeployFlags` gains an `overwrite_newer` field.
- An article whose body opens with a `# heading` identical to its title shows that heading once; moss no longer adds a second copy above it.

### Fixed

- On a static place map, places whose 24 px tap targets would overlap on the narrowest drawn map share one link, named for all of them, to their shared place page, the explorer when the site has one, or the first place page, so nearby places no longer compete for the same tap. Each place keeps its own dot where it is.
- A site logo in a folder whose name has capitals or spaces (`logo: Pictures/Mark.png`, `logo: My Logos/mark.png`) shows on the published site. The header asked for the folder as written while the file is published under the folder's URL name (`pictures/`, `my-logos/`), so the logo was a broken image; with capitals alone, every preview on a Mac still showed it. A language edition's `logo:` is now found the way `cover:` is, starting from its own page's folder.
- The visit counter on a site published to the moss host no longer sends the part of a page's address after `#`. The host never read it, and some sign-in links carry a token there. A site gets this when it is next published.
- A page titled with its own place (`title: Harbor`, `location: Harbor`) no longer shows a place line that only repeats its title. Its cards, maps and place page still name it, and a page with several places keeps the line for the others.
- A rebuild that starts while the previous one is still shipping, as the app's live preview does under quick edits, no longer ships a page whose bytes do not match its own manifest. A page that rebuild left unchanged kept the bytes the previous build had just staged, under the hash of the last generation to ship, so a publish of that generation could record a stale hash for the page. A page rendered since the last generation shipped is now rendered again until one of its own generations ships.
- Headings in German, Dutch, Danish, Norwegian, Swedish and Finnish may now hyphenate words of ten letters or more, so a long compound word no longer pushes a lone word or a closing question mark onto the heading's last line on a phone. Headings in other languages still keep whole words.
- A places root with `explorer = false` is an ordinary folder page again: its title shows, its map follows its words, and its places are listed.
- A text field (the country map's search, a form's text area) shows focus on its own border instead of a second box 2px outside it.
- A site whose pages forward their old addresses through `[redirects]` or a moved page keeps the forwarded pages' QR codes, so the publish check no longer refuses the publish for each one.
- `moss fetch` no longer downloads moss's own cache from a cloud drive, which a copy of the folder leaves out anyway.
- A first publish with `--email` no longer prints a warning, or counts a problem, while it waits for the address to be confirmed.
- Link cards are fetched through the system proxy, and each redirect of a card's address is checked before it is followed.
- `route:` is a known frontmatter field, so a page with `route: true` no longer gets an "unknown field" hint.
- `moss --help | head` and any other command whose output is cut short end quietly instead of panicking.
- A plugin's `fetch` can send `DELETE`, and the plugin runtime has `URLSearchParams`, `URL.searchParams` and HMAC signing through `crypto.subtle`.
- A hero's credit line (`caption=`) no longer slips under the hero on a phone: with `mobile=overlay` its first line used to sit beneath the words' panel at the picture's foot.
- A heading's `#` permalink sits on the baseline of the heading's first line, in the heading's own line box, so a heading with a rule or top padding above its words no longer draws the mark above them.
- A closing picture (the last `:::hero` of `footer.md`) whose fence holds only the picture and its `caption=` keeps its credit at the foot, its `align=` crop and its `fade=top`; before, a picture with no words lost all three.
- In a hero's words, only a paragraph of nothing but links (or a `:::buttons` row) is drawn as buttons; a link inside a sentence is a text link in the words' colour, underlined. The row of buttons carries `moss-hero-actions`, for a theme that styles the buttons alone.
- A place map drawn over a historical map layer takes the shape of the part of the picture the layer covers. A portrait sheet used to sit in the middle of a fixed landscape frame with bare ground on both sides; now the figure is cut to the sheet and its picture is cut with it, and a tall one is held to 80% of the window's height and stays left-aligned. A map with no historical layer, or whose layer fills the frame, is unchanged, and the places explorer keeps filling the window.
- An italic line under a line of several pictures in a page now captions the whole row, centred under it. Before, it became the caption of the last picture alone and sat in a narrow column under it.
- `--moss-card-cover-ratio: auto` gives each card's cover its own picture's shape, uncropped, in a grid listing, a `:::grid` of page cards and a summary list, and the titles of a grid row still line up. Before, it collapsed every cover to nothing, so a collection of pictures of different shapes had to crop them to one box or letterbox them. A cover in a captioned listing is no longer cut short at the bottom when a ratio crops it, and the lead card of a `lead` listing now follows `--moss-card-cover-fit`. A video or an embedded page has no shape until it loads, so give a listing of those a ratio.
- A wiki embed of a web address that ends in `/`, such as `![[https://player.example.org/embed/album=1/|An album|700x120]]`, is now a frame. It was read as a folder listing and printed "No pages under …" on the page.
- A theme stylesheet with `/*` or a brace inside a quoted string, as in `a[title="/*"]` or `content: "}"`, is now read whole. Before, everything after it was lost to the build's theme checks, the hero's text colours, `moss describe`'s CSS query and `moss doctor --surface`.
- The search box and a long scroll row's previous and next buttons now read a page's `<html lang>` the way every other site script does. A `zh-Hans-HK` page showed them in Traditional Chinese while the rest of the page was Simplified, and `deu`, `yue-HK` and `cmn-Hant` pages showed them in English.
- After subscribing, the confirmation ("Check your email to confirm.") sits beside the check mark on one line, where the email field was. It used to take a line of its own below an empty row, so on a wide footer the check mark sat far to the right of the words.
- A subscribe form on a page in Chinese (or any language the moss host writes) now gets its confirmation mail, confirm page and welcome letter in that language: the form sends the page's language with the sign-up. Before, a site in one language other than English got them in English.
- `moss build` and `moss deploy` now refresh a site's comments from its comment server before rendering, so a site published from the command line shows the comments the server has now. Before, the refresh ran in the background and ended with the command, so the published page showed comments only as fresh as the last build in the moss app. The build waits up to 20 seconds (`MOSS_COMMENT_WAIT_SECS` sets another limit in seconds, and `0` skips the refresh); when the server does not answer in time or the refresh fails, it prints a note that comments may be stale and the date of the last refresh, and publishes the comments it has.
- A page with no `description:` whose opening picture block holds only a heading no longer has a description that starts with the heading's `#` mark: `<meta name="description">`, `og:description`, `twitter:description` and the structured-data description now read `A sentence about the work.` instead of `# A sentence about the work.`.
- A `[redirects]` line from a page inside a folder to that folder, such as `"/zh-hans/apply/" = "/zh-hans/"` for an old page of a language edition, now forwards that one page. It used to move the whole folder under itself, writing a forwarding page under the old address for every page of the edition.
- After subscribing, "Check your email to confirm." stays until the reader types in the field again or taps the check mark; before, it cleared after four seconds with the field, hiding the one step left. The email field also offers the browser's saved address.
- A listing sorted by date (`sort: date` or `date-asc`) now orders pages that share a date by their `weight:`, lower first, before falling back to the page address. Before, two articles of the same year stayed in address order whatever weight the author gave them. Pages without a weight keep the order they had.
- A published site's theme switch and reading-size control keep working in a browser that blocks site data (every cookie blocked in Safari, a sandboxed frame): before, each storage access raised `SecurityError` and stopped the rest of the script. The choice now lasts for the visit without being remembered.
- `moss import --recursive` no longer follows the cart and account links a hosted builder's template puts in every page header, so a site without a store no longer gets a "Page Unavailable" `cart` page.
- `moss import` writes a heading from h2 to h6 of 40 words or more that ends in a full stop as a paragraph (a builder's "Heading 4" style is often used for body text), so it no longer gets a heading anchor and a line in the page's contents list.
- A page with `date: 2023`, a bare year written without quotes, now shows that year as its date. The guide already allowed it, but YAML reads the number as an integer and the build dropped the field.
- `[redirects] "/home/" = "/"`, which forwards an old page address to the home page, no longer warns that the line "moves no folder" (and so no longer fails `--strict`). The warning stays for a line that names the site root while the old side is a real folder, such as `"/blog/" = "/"` with posts in it.
- The site-root `assets/` folder (where `assets/favicon.svg` and the pictures and files `moss import` brings in live) no longer publishes a page titled "assets" at `/assets/` and one per subfolder, in the sitemap and in listings. The files are served as before, and the old folder addresses forward to the home page, so links to them keep working. A page placed under `assets/` still makes it a section with its own page.
- `moss doctor --surface` no longer reports a theme rule as styling nothing when it styles a folder listing's entries, or its empty state, and the listing's contents depend on the day of the build (no upcoming event, say); such rules get a section of their own, and in `--json` an unmatched theme rule carries `listing`.
- A forwarding page at an old address now says `noindex`, so a search engine never indexes it. Moving an unlisted page left an indexable page at its old secret address, naming the new one.
- A `[redirects]` line for a picture now serves the picture the new address serves. A line such as `"/old.png" = "/review/new/pic.png"` copied the raw file from the folder, so the old address gave other bytes than the new one (for a re-encoded picture, a full-colour file more than twice the size of the palette PNG moss serves). Every file redirect is now a copy of what the build serves at its target.
- The publish check no longer passes a file you moved as one you deleted. A picture, PDF or other folder file moved to another folder keeps its bytes, and the check used to report its old address as "gone because you deleted its source" and let the publish take it offline. The same bytes served at a new address now read as a move: the publish is refused with the `[redirects]` line that keeps the old address working, as it is for a moved page.
- A site with a domain no longer publishes `_moss/redirects.json`. The file listed every redirect, old address beside new, so moving an unlisted page that is reached only by a private link (a draft or proposal sent to one person) printed its secret address in a public file at a fixed path. No host read the file: every redirect already answers through its own forwarding page or file copy, and those are unchanged. The next publish removes the file from the live site. A redirect with no static form (a non-HTML file sent to a page or an external URL, or an old address with capitals or spaces in a folder name) used to be kept only in that file; it is now reported as not redirecting, and a declared line of that kind no longer displaces an earlier redirect of the same address (`"/feed.xml" = "/about/"` leaves the old feed answering with the current one).
- `moss import --recursive` no longer turns a link's title into part of its address: a link such as `<a href="/b/" title="Second page">` arrives as `[text](./b/index.md "Second page")` instead of pointing at a file that does not exist. Titles in single quotes or parentheses are kept the same way.
- `moss import` no longer reports a page builder's empty layout elements (spacers, empty columns, such as `<x-row>` and `<x-column>`) as lost script widgets, so the import summary stops showing hundreds of widgets that never held content. An empty custom element is counted only when no ancestor or differently named sibling shares its name prefix.
- `moss import --recursive` no longer crashes on a page whose link redirects to an email address, a phone number or another non-web address. The page is now counted as failed with the reason, "redirected to a disallowed URL", and the rest of the import carries on; before, the worker fetching it panicked.
- `moss import --recursive` no longer imports another site's page when a link redirects off the site; the link stays as written and the summary counts it.
- `moss import` now drops a Ghost post's signup block whole, whether it is the editor's signup card or a theme's own block around a members form, so its title and "No spam" line no longer end every imported post. Only the form's own block goes, never the article around it; callout, image and bookmark cards stay.
- `moss import` now prints a progress line on stderr, at most every 30 seconds, while one page's pictures and linked files download slowly, for example `↳ 40 of 280 files for this page; requests are 10 s apart, about 40 min left`. Before, a site that asks for a delay between requests left the import silent for many minutes.
- `moss rename` now lists the links it did not rewrite because they name no file exactly (such as `./x/index.md` when the file is `x/index.md` elsewhere), with the files that hold them, so they can be checked by hand. Before, it said nothing.
- A recursive `moss import` now writes a page with no other imported page under its address as `<slug>.md` instead of `<slug>/index.md`, so a post renders as a post (date line, title block, cover) rather than as a folder page; its address is the same. A page with pages under it keeps its folder and `index.md`. Links between imported pages are now relative to the page that holds them (`../about.md` from `notes/first.md`), and code or links to files the import did not write are left alone. Root-level pages join the nav bar on a site with folders, so the pages the source menu does not show are written `nav: false`, now also when the source menu had fewer than two links.
- `moss build` now completes a link card whose site is slow to answer. A card linking to another website waited at most 1.5 seconds for that site (3 seconds for all of them), and a card it did not reach was published without its title, description and cover, which only the next build filled in. So the first build of a fresh copy of a site, on another computer or in a hosted build, could publish bare cards. A build that exits when it is done now gives each site up to 10 seconds and all of them up to 60. An address that refuses the connection or does not exist still fails at once, and a site that accepts the connection and never answers is given up on after 10 seconds.
- The editor no longer writes over a change another program made to the open page. When an agent, another editor or a sync client saved the page while you had unsaved typing, moss's next save replaced their text with yours. Now their edit joins what you are typing when the two touch different lines, and when they touch the same lines both are kept, theirs on disk and yours in the editor, with a notice that yours is not saved yet. Switching to another page and back keeps your text too.
- A hero video played through the adaptive player now starts in Safari and other WebKit browsers. Its stream begins a frame or two after zero, and WebKit waited at zero for it, so an autoplaying clip stayed on its poster; the player now starts where the stream does.
- A reader using only a keyboard can share, quote-comment or copy a passage. Selecting text with the keyboard (Shift and the arrow keys, or select-all) now shows the Share, Comment and Copy bar as a mouse selection does; the next Tab moves into it, Tab and Shift+Tab move between its buttons, and Tab past either end or Escape closes it with the selection still in place. Before, the bar appeared only for a mouse selection.
- The comment form keeps a keyboard reader's place and says what happened. After a comment is posted, focus stays on the send button instead of jumping to the top of the page, and a screen reader hears "Sent". The verification step that can appear before posting takes focus while it is open and gives it back when it closes, and is named in the page's language. The underline under each comment field, its only outline, is darker so the fields can be seen against the page (WCAG 1.4.11).
- A grid card no longer keeps dead space at its foot when its last part is a fenced div around a paragraph: the card's last child and that child's last child now have no bottom margin in every grid, where before only a direct last paragraph was reset. Existing grids lose it too, by what ends the card: a row of buttons 32px, text then a list 24px, a list 16px, a `<details>` 8px, a picture nothing.
- A paragraph in a quote's blockquote no longer adds margin at the blockquote's edges: the last one left about 7.5px under the words, in a collage and in a plain grid. Paragraphs are now spaced only from each other.
- A collage quote tile is padded as designed: 22px above, 20px at the sides and 18px below (16px, 16px and 14px on a phone). The padding rule of every non-picture tile outranked the quote's own, so a quote tile had 16px all round at every width. The tile now reads its padding from `--_tile-pad`, which the quote sets.
- A collage quote's source is 10px below 48rem, as designed for a phone; it was 11px at every width.
- A collage quote is no longer set below its reading size in a narrow tile: between 768px and 1100px a quote shrank to 12px to 14px so that its longest word fitted whole, where it now stays at 15px (13.5px for a long quote, 16px on a phone), a long word is hyphenated by the page's language (words of seven letters or more) rather than set smaller, and the row grows to fit the words.
- The keyboard focus ring on a collage tile is visible: it was painted under the tile's picture, so a focused tile differed from a blurred one only by its caption. The ring is now drawn above the picture, inside the tile's edge.
- A rem length inside `clamp()` is read by the build wherever a size is: `max-height="clamp(20rem, 50vw, 680px)"` and a theme's `--moss-hero-title-size: clamp(1.875rem, 3.9vw, 3.125rem)` were refused, so a closing picture's words kept their panel; rem is taken at the 16px root the measurement assumes elsewhere.
- The parts of a `{rows=equal}` card no longer carry a margin when a part is a fenced `:::` block around one paragraph: the paragraph kept its own top and bottom margin inside the part, so a label or a facts line took more room than its text and the rows drifted apart.
- A card in a `{rows=equal}` grid no longer lets a word with no break point (a long address) push its text out of the card: the card's own column is `minmax(0, 1fr)`, not `auto`.
- The guide and the description of `--moss-hero-content-width` now say it is the words block's border box, padding included, and that a title's measure belongs on the heading: `max-inline-size` in `ch` on the closing heading, which moss reads.
- Light text on a dark page no longer renders heavier than on a light one on macOS: the dark theme (the system setting and the toggle alike) turns on greyscale font smoothing (`-webkit-font-smoothing: antialiased`, `-moz-osx-font-smoothing: grayscale`), and light pages keep subpixel rendering.
- In `:::grid {rows=equal}` the margins of a card's parts are zero and the part gap does the spacing. moss's grid-card paragraph margins depend on the neighbouring paragraphs (the second of two, the last, one before a list), so the same part sat up to 8px apart in different rows. A card whose parts relied on those margins (a picture's gap above its caption, a heading's space above its text) now sits `--moss-grid-part-gap` from the part before it.
- In `:::grid {rows=equal}` a short part (a label one line tall) no longer grows by the difference between the grid's row gap and the part gap, and empty trailing tracks no longer keep a full gap. The grid's row gap is now the gap between a card's parts, and the space between rows of cards is a top margin on the cards below the first row that tops it up to `--moss-grid-card-gap` (the grid's usual row gap by default; a row gap a theme sets on such a grid is ignored, set the token instead). Rows come out shorter wherever a part was being stretched.
- On a page with no header, the search, language and theme controls at the top now stand on the title's first line, their centre on its centre and their end at the text column's end, where they stood at the bar's height and a few pixels inside the column. nav-island.ts writes the title line's centre as `--moss-nav-title-line` on `body` and the stylesheet does the rest; a page without a title, or set vertically, keeps the bar's place.
- A hero's `alt="…"` is documented (the guide and `moss describe`), and the build notes a closing picture, or a hero that is only its picture, that has none. It is a note, printed and never a problem, because a purely decorative picture may stay unnamed.
- The words of a closing picture with `fade=top` sit on the page-coloured fade, and now take the theme's own colours in ink there (`--moss-color-text` as the dark ink in the light theme and as the light ink in the dark one, `--moss-color-bg` as the other) instead of the fixed warm near-black and white. The build measures them with the same colours, and leaves the panel on the words when the theme sets either colour to something it cannot read. `panel=none` now draws no text shadow, which the light ink kept before (`data-panel="none"` marks it).
- A captioned picture in a `:::grid` card no longer gets the prose figure margin (about 34px above and below), which beat the card's own reset and made every such card 49 to 120px taller than the card around it. A grid card's pictures sit flush with the card again.
- A heading's hidden `#` permalink takes no room in the line and adds no overflow: it hangs in the heading's start gutter, so a no-break range at the end of a line keeps its line and a heading whose last line reaches the edge no longer widens a phone page. Shown on hover or keyboard focus (a tap reveals it on touch), it moves no line and the focus ring is the link ring.
- With `[site] header = "none"` the room kept for the theme controls is now one float on the article, not one inside the title, so a subtitle set beside the title is no longer pushed away from it by the float's width. The title and an inline subtitle wrap only when they would reach the controls, and a long title still wraps before them. The room is kept only where the article opens with a visible title (or a label or eyebrow above one); a page whose title is hidden under a hero keeps none, and a vertical page keeps none.
- The preview no longer paints an image paragraph or figure differently from the published page. It injected `content-visibility: auto` on them to make resizing cheap, which clips whatever is painted outside the box (an image widened past its figure by the theme) and collapsed a picture positioned over a parent block to no height. The preview now injects nothing that skips rendering.
- A historical map plate whose image no longer matches its annotation is refused instead of drawn in the wrong place. When a library re-cuts an image after the annotation was made, the control points are pixels of the old image and a clamped fetch is warped off by kilometres while the residual note still reads a few metres. The build now skips a plate whose image is not the size its `region` at `scale` gives (more than 1 px off), or whose `region` lies outside the annotation's own `target.source` size, with a warning naming the plate, both sizes and the likely cause, which counts under `--strict`. The docs add a step before fetching: check the service's `info.json` against the annotation's size.
- A historical layer drawn over a small area no longer shows a hole away from its places: the build cut the two deepest levels to 300 m around a place, and a layer spanning only two levels had nothing left elsewhere, so the picture ended in a rectangle and the ground showed through past it. The shallowest level now always covers the whole extent, and a view deeper than the layer's deepest level shows that level enlarged. Layers drawn before are drawn again.
- The automatic place map no longer sits above a leading picture with an empty band beside it. On a page with a facts column (fields with `place = "facts"`) the map now heads that column above the first fact, at the column's width; on a page without one whose body has no text after its picture, the map follows the picture as a block of its own at the usual width on the end edge; a page with text and no facts column keeps the map floated beside the first text block. Vertical typesetting is unchanged.
- A long word in a grid card (a web address) no longer widens a phone page sideways: below 48rem the grid's single track, the cards grid, the comments form, the media grid and the info grid use `minmax(0, 1fr)` where they used `1fr`, which grows to fit the longest unbreakable word, and a grid card breaks a word that has no break point only when it would overflow.
- A collage's quotes set normally on a wide page that keeps a contents list, and a card listing keeps its reading cap. On a window at least 64rem wide, a page with `contents: pictures` caps its paragraphs at `min(column, main's width - 2 * lane)`. The width was written as `100cqi`, which a paragraph inside a collage tile (a size container) read against the tile: its text was capped at a few pixels, one letter per line, in a collage thousands of pixels tall. The formula now reads `main`'s width as a registered length, declared on `main`'s children where `100cqi` is live, so every block below inherits the page's column and a scrollbar's gutter is left out. A theme no longer needs `[data-collage] .moss-quote p { max-inline-size: none }`.
- A page with a latest-items sidebar (`sidebar:` in its front matter) lays out again: the article and the sidebar sit side by side on a wide window and stack on a narrow one. Before, both were squeezed into a strip a few pixels wide at every window size, and on a phone the sidebar ran off the right edge.
- Built pages meet WCAG 2.1 AA in more places, which changes how some of them look. A callout's title is set in a deeper shade of its colour on a light page and a paler one on a dark page, so every callout type reads at 4.5:1 on its own band; a callout colour a theme sets gets the same treatment. On a card that sits on its cover's colour, the meta, kicker and description lines are set in the full cover ink instead of a faded one. A link inside a sentence in `footer.md` is underlined. A code block can be focused from the keyboard, so a line too long for the screen can be scrolled without a mouse, and it and embedded video show the focus ring. A 3D model no longer runs past the text column on a phone. Every embedded page has a name for screen readers (its own `title`, else the name of the page it shows). The language switcher marks each label with its language, so "简" on an English page is read in Chinese. A places map is no longer announced as one picture once the live map has replaced it, which had hidden its buttons and cards from screen readers.
- A place name in `location:` that `.moss/places.toml` does not list is now a build problem (so `moss build --strict` fails) naming the page, the field and the name, with the nearest listed name as a suggestion; before, the page silently dropped off every map.
- A place-typed term can be fed by a field called `place` (`[terms.places] fields = ["place"]`), and draws on maps exactly like one fed by `location`: the locator, `style:map` embeds, the places root and each place's page. Before, the build refused it because `place_page:` was already `location:`'s claim key; it is still refused, with the reason named, when another term also lists `location`.
- `![[/places/|style:map]]` in another page now embeds the whole site's map; before, only a single place (`![[/places/kyoto/|style:map]]`) embedded and the root reported "No pages under /places/".
- A place in `.moss/places.toml` with no coordinates is now a build note, not a warning, so `moss build --strict` no longer fails on it; the place just stays off the maps.
- On a route with many stops close together, each numbered badge now sits on its own stop instead of being pushed away on a leader line. Every stop keeps its dot; numbers show only where they fit, and the first and last stop are always numbered.
- The automatic locator no longer sits over a leading picture written as a bare `![[photo.jpg]]`: it now follows the picture and floats beside the first real text.
- `moss build` on a folder whose files are only in the cloud no longer blocks on each file until the OS times out, or builds a partial site and exits 0. It waits while files keep arriving, and when none arrives for 90 seconds it exits 1, naming the provider, how many files are still in the cloud with a short sample, and what to open so they can download (`moss build` now asks the OS to fail a cloud read at once instead of waiting, as the app already did).
- The build's note about an image with no alt text skips a picture inside a link that has its own words (`[![](icon.svg) Opening hours](hours/)`), because the link's words name it. A picture that is a link's only content is still noted. The guide called the note a warning; it is a note, and `--strict` does not fail on it.
- A collage's credits and every quote's source are roman and set from the start without a theme rule: the figure-caption rule (italic, centred) now leaves collage tiles and quotes out, so a theme no longer has to undo it, and it is the one rule for a figure's caption. A credit's title is 0.78rem and its facts 0.66rem, the title keeps to two lines (one in a short tile) with ↗ beside it when the picture links (drawn by CSS, not read aloud, and never cut by the title's ellipsis), and the credit takes at most 40% of its tile, stopping at a whole line. A collage quote hyphenates, since its tile can be narrow. A quote's size follows its tile's width (`clamp()` over container units), so a short quote with a long word no longer runs into the tile's padding at 900px; a row still grows for a long quote.
- A page exactly 768px wide (48rem) now takes the wide layout everywhere. Before, the stylesheet wrote that edge four ways, and some of its rules counted 768px as narrow while others counted it as wide, so grids and collages stacked while the closing picture took its wide layout, and an index page on a 768px tablet doubled in height. Every viewport edge is now a half-open range, narrow below it (`width < 48rem`) and wide from it on (`width >= 48rem`), and the same at 64rem (1024px) and 80rem (1280px). This changes rendering only at exactly those widths: at 768px the body text is 18px rather than 17px, grids keep their columns, a collage keeps its lead column and pictures set left or right stay floated; at 1024px a page with a sidebar keeps it beside the text. A theme that targets these edges should write them the same way.
- With `[site] header = "none"`, the controls at the top of the page (search, language, theme) stand at the end of the title's first line, and the title wraps before them. Before, a long title ran under them on a phone.
- A facts label breaks only between words. At a desktop width a one-word label such as `Photographer` could split mid-word (`Photograph` and `er` on two lines) when its column was narrow, because the label could shrink to one character wide. A long value still wraps inside its column.
- `moss build --strict` no longer fails on "this site has no usable record of what is live yet", and the notice no longer outlives a publish for a site with no pages of its own to track (a lone home page): the record that publish wrote has no tracked pages, and the build read that as a missing record. A missing record is now a `[NOTE]` that does not count as a problem; a record that exists and cannot be read is still one.
- The open contents list of a page with `contents: pictures` no longer cuts a title in the middle ("Forty-one Landings of…861–62"). Each title shows on one line, ended with an ellipsis past about 34 characters, drawn over the page. A `content_width: full` page gets the list too. `[site] header = "none"` now gives the island's section name all the width the bar has, so a title is cut only when it does not fit, and shows the home page's own title and `subtitle:`, which the header normally carries and is otherwise hidden.
- Text that reads like an image attribute, such as `src="My Photos/a.jpg"` in a code block, inline code or a sentence, is printed as written. The build used to rewrite it as if it were a real image path, so a documentation sample could show `untitled/` or `../` that the author never wrote. Real `src`, `srcset`, `poster` and `data` attributes are still rewritten.
- A card's description is no longer cut short after an abbreviation such as "Dr." or "St.", and a description that is cut never shows markdown such as a stray `**`. It is cut after the same words as the page's plain description, and bold, italics, links and code still open at the cut are closed before the ellipsis.
- Publishing a site last published with moss 0.15.9 or earlier no longer stops with "1 address your site has served would stop working" for an internal `.moss-archive-sha256` file under a notebook asset folder. Moss's own `.moss-*` files are never counted as addresses a reader could lose.
- A folder embed that shows no upcoming event, such as `![[work/|when:past]]`, no longer prints "Download calendar · Subscribe to calendar" after its cards, even when the folder holds an upcoming event elsewhere. The links follow the listing as shown.
- `moss rename scene home/scene` now creates the missing `home/` folder inside the site and moves the entry there, as `mv` would, instead of failing with "Failed to resolve". Undoing the rename removes the folders it created if they are still empty. A destination that already exists is still refused, and so is one outside the site.
- Renaming or moving a file or folder rewrites the `[build].passthrough` entries in `.moss/config.toml` that name it or sit under it, keeping a leading `!`, comments and layout, so a renamed passthrough folder stays passthrough. `moss rename` reports how many entries it updated, and undoing the rename puts them back.
- The text of an `index.md` whose address a declared passthrough `index.html` owns, at the site root or in a language folder, no longer appears in `llms.txt` or the feed, though readers never saw it. Its title and description still serve the site, and the build warns once for each such file that has text.
- A language edition's `index.md` beside a declared `index.html` (`[build] passthrough = ["fr/index.html"]`) is that home's metadata, as at the site root, instead of a second page at `/fr/index/`. The old `/fr/index/` address forwards to `/fr/`, and the build no longer warns for the declared pair.
- A folder declared in `[build] passthrough`, and the folders inside it, no longer get a generated listing page, even when markdown pages sit inside. The pages themselves still render. A listing address a site had already published forwards to the nearest page above it, or to the home page. A page inside such a folder no longer shows a breadcrumb link to a listing that does not exist.
- A long title in a folder listing now wraps in full instead of ending in an ellipsis, so a title like "Return of the Example: A Very Long Subtitle" reads whole on a phone. A card's description now shows three lines before it is cut, not two.
- Each language edition now decides its breadcrumb trail from its own nav bar. Before, a nav item in one language edition turned the trail off in every other edition too, so the pages of an edition with no nav items of its own showed only the site name in their header, with neither a trail nor a nav bar.
- Plugin and tool archives are now read with a current zip library, since the old one had published flaws in how it unpacks symlinks and permission bits. moss's unpacking of plugin archives never used those paths: an entry that is a symlink was already refused, and setuid or other permission bits in an archive were never applied. Tests now pin both.
- In a card list where only some pages have a picture, a page with neither picture nor description no longer shows its title twice; its card keeps the row's shape with an empty tile.
- The warning for `---` as a `:::grid` cell divider now names the line it is on and says to write `+++`; with the page path in front, as every build warning has, it points at the exact line. Before, it gave no line.
- Site search no longer lists an old address that redirects to a moved page, so a search leads to the page itself rather than to "Redirecting…".
- Fields drawn above a title (the eyebrow) are separate words in the page's text, so search excerpts and copied text read "Station 10 Hakone" rather than "Station 10Hakone". The page looks the same.
- Opening site search or the picture viewer no longer shifts the page sideways on a computer that always shows scrollbars (Windows, Linux, or a Mac set to show them). Locking the page used to hide its scrollbar, so the page widened by the scrollbar's width.
- The search field shows focus on its outer border only, even when a theme gives every focused element its own outline. Before, such a theme drew a second box inside the field.
- A plugin in a folder synced by iCloud, Dropbox, Nextcloud or another cloud app now loads, and stays allowed, when its files have not been downloaded yet. Before, it was skipped with "Resource deadlock avoided" and the build drew the default listing instead.
- `moss history <folder> <page> --restore` and the page timeline read a relative page path from the site named, as the help says, when the current directory is outside it. Before, it was read from the current directory and refused as not inside the site.
- A non-ASCII character inside a quoted string in a stylesheet, such as `content: " · "` or `content: "全"`, no longer comes out garbled in the built CSS. The minifier re-encoded each byte of the character separately.
- A heading written with an attribute block (`## Pictures {.pictures}`, `{#id}`) now produces a build warning naming the file and line, which `--strict` counts. moss does not support attributes on a heading and prints the braces as text in the heading and its anchor id, as before; the warning says to wrap the section in a fenced div (`:::{.pictures}`) to give it a class or an id.
- A page's `byline:` now sits directly under its first heading even when that heading is inside a `:::grid` cell. It used to print above the grid, so the byline read above the heading it belongs to. An article whose body opens with such a grid and a heading matching its title no longer gets a second title above the grid.
- `moss deploy --prebuilt` refuses to take an address offline that the last publish served, the same check a normal publish makes.
- A site's redirect history is kept in `.moss/redirects.json`, which git tracks, so a fresh clone or another machine keeps every old address working. The old `.moss/data/redirects.json` moves there on the next build.
- A publish whose only change is removed theme or internal files (a font dropped from the theme, say) now takes effect. Before, `moss deploy` printed "0 uploaded, 0 removed" and the old files stayed live, because nothing counted as changed. It needs a hosting server that reports the count; against an older one the publish behaves as before.
- A page in a language folder (`zh-hant/notes/trip.md`) now pairs with the page at the same path in the default language (`notes/trip.md`) without a `translationKey`: its language switch, `hreflang` links (one per language) and breadcrumb point at its twin. Where a page does carry a `translationKey`, the key wins over the path for that language.
- A theme can set `--moss-footer-end` without a warning.
- The photography page now lists the photo a page marked with `<!-- photography -->`. On a default site, an unmarked photo earlier on the page could be listed in its place, because the page was found by matching the article's HTML and the match could run from one image to a later image's marker. A marked photo without alt text, and a marked photo on a site with `implicit_figure = false`, was left off entirely. Photos and videos written in markdown are now read from the page's own structure, including inside callouts, lists and `:::grid` cells; a photography marker lists only an image file and a video marker only a video file. Media written as HTML by hand (`<figure>`, `<video>`, `<iframe>`) is still read from that HTML, each element on its own.
- An old address of a translated page now forwards to the default language's page when its translation is gone. When a page in a language folder such as `zh-hans/` was renamed and its translation later deleted, the old address kept forwarding to the deleted address and readers got a 404. It now forwards to the default language's page at the same place (`/zh-hans/docs/old/` to `/docs/new/` when `/zh-hans/docs/new/` no longer exists), and back to the translation if one is published there again; a translation that is only waiting to download keeps its old address. When the default language has no page at that place either, the old address still forwards to the missing one, and the build's dead-link warning names it. The rename history in `.moss/data/redirects.json` is left as it was recorded.
- `moss build`, `moss deploy` and `moss history --save` now keep any other moss build of the same folder waiting until their own build is finished, where they used to let it start as soon as their pages were written. When the two builds produced different stylesheets (a different moss version, or a change such as adding the first callout), each could delete the other's stylesheet, so pages pointed at a file that was not there: the publish refused with "Deploy artifacts are not sealed yet", or a build finished with every page missing its styles. This happens when the app or a preview is left running on the folder while you build or deploy from a terminal. The other build now waits out the whole build, including video encoding.
- A folder's "Download calendar · Subscribe to calendar" links now follow the listing they describe. They used to close the page, after whatever came last, and on a home page with its listing off they pointed at a calendar of the whole site. Now an embedded `![[folder/]]` listing carries its own folder's links while that folder has an event that has not ended (once per page, after the last embed of that folder), a page with `children: false` prints no folder links at its end, and a folder page keeps them after its own listing. The calendar files and their addresses are unchanged.
- A page whose share image is a plate cover (a picture too tall or too wide for a social platform's crop) keeps its share card when its folder is copied or synced, where it used to get a new card and a new share-image address on every publish from the new location. The card's address is derived from the picture's bytes now, so each plate card changes address once, on the first build after upgrading. A social platform that cached the old address keeps showing the old card until it refetches.
- moss's colophon, the small mark linking to mosspub.com, is now the last child of the page's `<footer>` instead of a separate element after it, so a theme can place it inside its own footer layout. A footer that closes on a full-width picture no longer has to take the mark out of flow to lay it over the picture. A page with no footer is unchanged, and so is the default look.
- The search panel now shows keyboard focus on its own edge, and moss's text fields highlight their own border rather than a ring around them.
- A site's own PNG icon now gets the small tab sizes (from 32 px) and the home-screen icon (from 180 px) made from it, as an SVG icon already did.
- `moss build --serve` now prints the same "Reading … · n of m" lines as a plain build while a plugin reads files in the background; it used to stay silent until the text arrived.
- An embed written as `![[url|Title|420x620]]` now gets both its title and its size, and an embed with no title gets a default name (YouTube video, Vimeo video, CodePen, or the page's site), so screen readers can announce it.
- `moss import` keeps a site's own icon when the original serves it as WebP, JPEG or GIF, converting it to PNG, instead of falling back to the moss icon.
- Paragraphs in the site footer use the footer's full width instead of stopping at the article's reading width.
- An empty folder no longer publishes a blank page. The build names each empty folder it left out, and the folder appears on the site once it holds a page or a file. A link to such a folder now reports as broken, as a link to any missing page.
- A link to a folder written with `./` or `../` (`[Reports](../reports/)`) now resolves like any other link to that folder; it used to be reported as an unresolved link.
- A video whose file name has a space or a non-ASCII character (`new folder.mp4`, `封面.mp4`) now plays through its streaming ladder and gets its size, and a hero video its full-size still. The build made all three, but the page looked them up by the name as it appears in a URL (`new%20folder`), found nothing, and fell back to the plain file with no size.
- A site that had published a streaming ladder for a video that now gets none is no longer refused its next publish for "removing" the ladder's files; the video is served as the plain MP4.
- Documentation and `moss describe` now say what the build does in several places: a written grid ratio (`:::grid 2 1:2`) is the custom property `--moss-grid-ratio`, so a class rule setting `grid-template-columns` overrides it and one setting `--moss-grid-ratio` does not; `has-sidebar-layout` is on `<html>`, not `<main>`; `children_style` has no default and is chosen from the children when absent; `data-list-axis` omits a page's meta only in the list and summary layouts, and a folder always shows its count; the `--moss-card-cover-ratio` and `--moss-grid-ratio` descriptions no longer name a `:::cards` block or the wrong column order.
- A site that had published a streaming ladder for a video that now gets none (its bitrate is too low for the widest picture its size allows) is no longer refused its next publish for "removing" the ladder's files; the video is served as the plain MP4.
- Short background videos now sharpen to the quality the connection supports. A clip of a few seconds used to be fully buffered at the quality the player guessed before it had measured anything, then looped from that buffer without ever improving, so a hero could stay at 360p on a fast connection. In browsers that play adaptive video through a script rather than natively, such a clip is now fetched again once at the better quality; a slow connection keeps the lower quality and uninterrupted playback. A video that starts later on the same page begins from the connection speed already measured.
- A video that is not playing no longer downloads: a video marked `preload="none"` (the later clips of a hero that plays clips in sequence, or one in an article) now waits for the reader or the sequence to play it before fetching any video data, in browsers that play adaptive video through a script.
- A wide image inside a `:::grid` card is fitted to its card like the other images there. Before, a 3:1 logo in a card got the scrolling-strip treatment meant for panoramas in the article and a 2400px `sizes=`, so every browser downloaded the full-size file for a slot about 300px wide. Panoramas in ordinary article flow keep the strip. The card rule applies in both writing directions, so a vertical page loses the full-height scroll there too.
- An image's blurred placeholder is removed once the image has loaded. Before, it stayed behind any part of the picture that was transparent or letterboxed (a PNG logo, an `object-fit: contain` image), and a theme could only hide it with `!important`. An image that fails to load keeps its placeholder, since then the placeholder is all there is to show.
- Video keeps its own shape. A video that is not 16:9 (a 3:2 camera clip, a portrait phone video, a source with non-square pixels) was squashed or stretched into a 16:9 frame in the streaming ladder and the web copy; each size now fits the picture's real proportions with square pixels, and is never enlarged. Existing streaming ladders and web copies are re-encoded once on the next build. One visible consequence: a small clip that is not 16:9 (a 320x240 one, say) now gets a two-size streaming ladder where it had none.
- A looping video can now have a visible caption: `![[clip.mp4|loop|100%|A caption]]` loops and shows "A caption", where before the word `loop` ended up in the caption and the video did not loop. `loop` is a flag when it is its own `|` segment; a caption that merely contains the word (`A loop of rope`, `The Möbius loop`) is unchanged.
- A captioned video or other embed at full width (`![[clip.mp4|100%|A caption]]`) now lines up with the text column instead of starting 40px to the right and overflowing it; a narrower one is centred, as a captioned image is.
- A looping video in an article (`![[clip.mp4|loop]]`) keeps its own shape instead of being cropped to 16:9; a 1280x810 clip now shows whole.
- A video is delivered at its own size. The largest size of the streaming ladder and the web copy are the video's own picture (scaled down only above 1920x1080), where a size between two of the ladder's sizes was shrunk to the smaller one: a 1280x810 screen recording became 1138x720 and every line of text was resampled. A ladder size too close to the video's own (over three quarters of its pixels) is no longer made, since it saves almost nothing. A video whose bitrate was too low for the ladder used to get a ladder that stopped at 416 pixels wide, or none at all; it now gets a full ladder that ends on its own picture. A ladder that cannot reach the size of the web copy, because the per-file size limit drops its largest sizes, is not made, so no viewer is shown a smaller picture than the plain file. Existing ladders and web copies are re-encoded once on the next build.
- A video that already plays in every browser is kept as it is whenever it is no heavier than the ceiling for its own size and the size budget allows, whatever its size. Before, it had to match one of the ladder's sizes exactly, so a lean 1280x810 recording was re-encoded to a 1138x720 file about six times its size, and a twenty-minute recording the budget would place at 640x360 was shrunk to that.
- A link in a hero caption is underlined in the caption's colour, at rest and on hover and focus, as links in the body are. Before, the caption links had neither an underline nor a colour of their own, so nothing marked them as links (WCAG 1.4.1).

- An ordinary page whose body opens with a `:::hero` holding only an image and a link (no heading) now gets its title as a visually hidden `<h1>`; it used to get no `<h1>` at all. Home, folder and article pages now share one title decision.
- The alt-only form `![Description|](x.jpg)` follows one rule everywhere. An escaped pipe keeps its literal `|` whatever comes before it (`![*em*\|](x.jpg)` and `![\|](x.jpg)` are captioned, not alt-only), and an image inside a sentence keeps its trailing pipe in its alt text (`see ![icon|](x.png) here`), as the guide says: only an image on a line of its own is alt only.
- A link in a `:::hero` caption resolves like a link in the body: a `[text](page.md)` or `[[Page|label]]` to a page in a subfolder gets the page's real address instead of a relative guess, and a link to a missing page produces the same build warning. Hero captions and the `caption="…"` attribute are parsed as inline markdown into the page AST, so the URL passes that visit body links now reach them.
- A note that embeds its own folder by name (`![[Opera/]]`) no longer lists itself when it is not the folder's index page.
- A video or audio embed inside a definition (`Term` on one line, `: ![[clip.mp4]]` under it) renders as a player inside the `<dd>`, as it already did in a blockquote, instead of a broken image. A place-map locator now also counts a leading definition list as text, so it goes after the list rather than skipping it.
- Year-grouped lists sort undated pages that share a title by their URL path, the same tiebreak folder listings use, so the page order no longer changes between builds.
- A page with `breadcrumb: label` and a `date:` or `byline:` keeps its date row and byline under the title. The parent-section link above the title used to push them above it.
- A year-grouped list, such as a `style:list` folder embed sorted by date, puts undated pages after every dated page, newest first or oldest first. Before, they led the list, which contradicted the summary style and the series order.
- The guide's folder-embed options were written as `sort:date|date-asc|weight|title` and similar, which read as separators between options. They are now listed one by one, with a complete example.
- A home or folder page whose `:::hero` holds only an image and a link, with no heading, gets its title as a visually hidden `<h1>`. The hero used to count as the page's heading, so such a page had no `<h1>` at all.
- A folder note that embeds its own folder by name (`![[Opera/|limit:2]]` in `Opera/Opera.md`) no longer shows a "More →" link back to the page it is on.
- A folder embed finds its folder when the name has punctuation: `![[Notes & Drafts/]]` now embeds the folder served at `notes-and-drafts`, where it showed a missing-embed placeholder.
- A folder embed of a folder that has pages but no home page, such as `![[zz/]]`, now lists those pages; before, it printed "Folder not found" although the build wrote an index for that folder.
- A folder embed with `group:upcoming` applies the upcoming order before `limit`, so under the default sort `limit:1` shows the next event rather than the last upcoming one.
- A summary card for an event shows the event's time, which it dropped when the year sat in the card's kicker, leaving only the place and a bare year.
- The home page's `##` and `###` sections get the same `#` permalink anchors as every other page, so a section of the home page can be linked to. The page's level-1 title and the `:::hero` title stay unanchored, and `[site] heading_anchors = false` still turns the anchors off everywhere.
- A `:::grid` card's link is now named by its title alone. Its cover image repeated the title as alt text, so a screen reader read the title twice.
- A `:::grid` with five or six columns lays out that many columns. Before, any count above four silently fell to one column; a count above six now builds at six with a build warning.
- Empty-folder and text-page previews no longer wait for title-only social sharing images to render. Their images finish in the background before publishing; composed image covers retain their existing render and fallback behavior.
- A hero image can carry alt text from an `alt` key: `:::hero {image=cover.jpg alt="…"}` sets the picture's `alt`, including for the `image=` form that had no way to describe it. A hero without `alt` keeps the text written on its embed, or `alt=""` when there is none, which is correct for a decorative hero.
- A page listed in the nav bar keeps a level-1 heading for screen readers. Its visible title stays in the nav bar, and the heading is visually hidden, the way folder pages already do it. A body that opens with its own `# H1` is unchanged.
- A page with `listed: false` is no longer added to the navigation bar automatically; an explicit `nav: true` still adds it.
- An image that is the whole content of a link inside a figure or card no longer gets the prose image margin, which opened a gap around card thumbnails. The feed description of a nav-bar page now begins with its title heading, as articles outside the nav already do.
- A plain fenced div (`:::{...}`) that carries `lang=` or `data-*` keys now logs an advisory naming the keys. Those keys are not rendered, and the advisory does not count toward `--strict`.
- The skip link is marked `data-pagefind-ignore`, so "Skip to content" no longer opens search excerpts.
- On a wrapped site-name masthead, the nav links on row 2 now pack at the left edge with normal spacing between them instead of spreading across the row; the search, language and theme toggles stay at the right edge. A long site name on a wrapped masthead now wraps onto a second line in row one instead of being cut off at the edge.
- Concurrent builds no longer leave the notebook app with missing files in its cached bundle. Incomplete caches are rebuilt automatically.
- Expanding a map to fullscreen keeps it responsive and preserves its image quality. Zooming in or moving to a denser display still requests sharper detail.
- Media with `screen` width stays inside the text column in vertical layouts instead of extending into its padding.
- When a plain site-name masthead wraps to two rows, row 1 now holds the site name alone and row 2 holds the links with the search, language and theme toggles at its right end. The toggles used to sit on row 1 beside the name.
- The places explorer root on a site with nav items now shows the same nav header as every other page. It used to draw a breadcrumb trail there even though the nav bar was present. A site without nav items keeps the trail, and a homepage with `breadcrumb: true` still shows one.
- A Markdown table whose header row is blank (`| | |` over `|---|---|`) no longer draws its empty header as a second border under the table's top border. The body rows render as before, and a header with any text is unchanged.
- A card listing in a source page is no longer imported as a gallery of bare images: its titles, dates and excerpts are kept.
- An import drops a body heading that repeats the page title, which moss already shows, so the title appears once.
- An import of a Squarespace event page leaves out the back link, date, time, address, calendar export links and categories that repeat the page's frontmatter; a fact the frontmatter lacks stays in the page.
- A Squarespace summary block card shows its date and venue once, where it used to repeat them above the title, below it and in the thumbnail's date box.
- An import whose page title is an internal name that appears nowhere on the page, such as `IMG_0042`, takes the first heading of the body as its title, even when an image sits above that heading.
- An image can have a description that differs from its caption. Write the description in the brackets and the caption on an italic line directly under the image (`![A lake under a pink sky](hakone.jpg)` then `*Hiroshige, 1833–34. CC0.*`), the form the media docs already described; it now renders as a figure whose `<img>` keeps the description as its alt and whose `<figcaption>` is the italic line. With `implicit_figure = false` the italic line stays as text under the image. An italic span on the image's own line is unchanged. A caption-only image (`![Caption](hakone.jpg)`, `![[hakone.jpg|Caption]]`, or one in a `:::grid`) is announced once, through its caption, with `alt=""`; the docs now say so instead of claiming the alt matches the caption.
- The build logs `Accessibility: image '…' on '…' has no alt text` for an image with neither alt text nor a caption. It is advisory and does not count toward `--strict`.
- A page or folder whose file name is stored decomposed (the Unicode form macOS and iCloud write, such as `e` plus a combining accent) now gets the same address as the same name written composed, instead of losing its accents (`cafe-au-lait` versus `café-au-lait`), so links written either way reach it. An address that was published without its accents for a decomposed name now carries them.
- A folder that holds only a pre-built web app (such as `share/<id>/` with its own `index.html`, scripts and icons, and no pages) no longer gets a pointless empty listing page at `/share/` or a `qr/share.svg` beside it; the app is still served as before.
- A page with `url: share/ID` is now published at `share/id/`, not `share-id/`: a `/` in a frontmatter `url:` stays a path separator and each part is cleaned up on its own. Empty, `.` and `..` parts are dropped, so a `url:` cannot climb out of the page's folder.
- A raw `.html` page that declares `<meta name="robots" content="noindex">` is no longer listed in `sitemap.xml`, which contradicted the page's own instruction to search engines. Raw pages without it stay listed.
- The places explorer opens fitted to the places it shows, and its Fit all places button returns to that view, instead of opening on the whole world. A site whose places sit in one region now opens on that region; a single place opens at a regional zoom, and places spread across the globe still open on the world view.
- The title in `![alt](photo.jpg "title")` now reaches the built `<img>` as its `title` attribute, in a captioned figure, in running text and in a gallery; before, it was dropped everywhere. The caption is still the bracket text, and a captioned figure still leaves `alt` empty so the same words are not announced twice (write the italic-caption form for a separate description).
- A `:::buttons` line with an attribute block after the link, such as `[Quiet](/c/){role=secondary}`, no longer makes the whole block vanish without a word. The button is kept (buttons take no attributes; the first is primary and the rest secondary), and the build warns naming the line. A line that is not a link is likewise named in a warning instead of being dropped silently. So is a line holding two links, whose address would otherwise be silently wrong.
- Embedded map controls appear on hover or keyboard focus, keeping the map clear at rest. Touch controls and the fullscreen exit remain visible.
- Image previews can use the original image while a smaller version is being prepared, including when an older page is still open.
- Cloud folders no longer queue thousands of unnecessary cache downloads; files needed by the current page take priority.
- Scrollbars now use the browser and operating system defaults on every page and nested scroller, even when link previews are disabled. Vertical pages no longer hide their page bar by default; themes can opt out with the CSS in the theme guide.

- A file whose name starts with a dot, such as `posts/.draft.md`, is no longer published. The file tree and the asset copy already treated it as hidden, but the build still turned a dot-prefixed page into a live address. The first deploy after this change lists those addresses once in the removal check; `moss deploy --accept-removals` confirms.
- Keep world maps, regional map tiles, and their manifest complete when a cloud-only map cache folder cannot be materialized yet, or a cached map blob cannot be read; later builds refill and reuse the cache.
- A shortcode whose `{…}` attribute block cannot be read, such as `{image=a.jpg|cover}` with an unquoted value holding a space or `|`, now says so in the build output and shows how to quote it. Before, the whole block was dropped silently and the hero or grid built without its settings.
- A site with hand-written HTML pages no longer re-uploads or self-corrects them on every publish, and such pages can no longer make a publish abort. The page's recorded hash now matches the file that is actually published, so identical output gets the same generation id.
- Switching between `moss deploy --prebuilt` and a normal publish of the same site no longer re-uploads every file. The two paths now describe each file the same way, so only the files that changed go up, and byte-identical output counts as already live whichever path published it. The first deploy after upgrading still sends everything once, because the live site's record was written the old way.
- On a cloud-synced folder, a cache folder that another computer created and this one has not downloaded yet is fetched when moss needs to write into it, instead of the same images shipping unoptimized on every build.
- `&nbsp;` in imported text now becomes a real non-breaking space instead of staying as the literal text `&nbsp;`.
- `moss agents sync` now ignores `.cursor/rules/.gitignore` itself, so a project whose `.cursor/` holds only moss's rule file no longer shows an untracked `.cursor/` in `git status`.
- A comment refresh no longer erases earlier hide decisions that could not be converted to signed ones: where the site's signing key is missing (or the write fails), the refresh is skipped with a warning and the decisions are converted when the folder is opened where its key is.
- A link written as a site-root address of a Markdown file, such as `[notes](/notes/alpha.md)` or `[[/notes/alpha.md|notes]]`, now points at where that page is served instead of at a `.md` address that serves nothing. Any other address starting with `/`, including one with no `.md` or naming no page, is still kept exactly as written.
- The line a build prints for coding agents now tells them to run `moss guide`, instead of pointing at a skill file.
- A file whose name is used more than once now resolves to the copy nearest the page for a standard image `![](photo.jpg)` too, as it already did for `![[photo.jpg]]` and links, and the editor shows the same file the build uses; it reports an image as ambiguous only when several copies are equally near. An extension-less image such as `![](../photos/photo)` and a path that climbs out of the site now find their file the way the wiki form does, and rename, delete and the reference scan agree on which of two same-named pages a link means. A path that names an existing file now always means that file: `../c/p.png` from `a/b/` is `a/c/p.png` even when `a/b/c/p.png` also exists, for images, embeds and links, and when both `blog/notes/a.md` and `notes/a.md` exist, `[[notes/a]]` in `blog/post.md` is the one beside the page. A folder named like a language, such as `uk/` or `id/`, counts as an ordinary folder for this unless the site has a language folder of that name at its top. A name with an extension now only finds a file with that extension, so an image or embed whose extension names no file blocks publishing as a missing file: `![](photo.jpg)` or `![[photo.jpg]]` when only `photo.jpeg` exists, `![[logo.png]]` when only `logo.svg` does (before, the wiki form showed the other file). A link such as `[[chart.png]]` no longer goes to the page `chart.md`; it is reported as broken. The reference list and delete-with-references now cover the pages the build reads, including `.MD` and `.mdown` files, and no longer change links in hidden folders, nested sites or `node_modules`. The root `AGENTS.md`, `CLAUDE.md` and `GEMINI.md` are not published, so a link never resolves to them, but the links inside them are still kept current.
- On a disk that tells letter case apart, where `photo.jpg` and `Photo.jpg` can sit side by side, a path written from the page or the site root, such as `![](photo.jpg)` beside them, now shows the file it spells exactly instead of `Photo.jpg`, and the editor no longer flags it as written in the wrong letter case. Any other reference still picks the same one of the two every time.
- A link or embed without an extension, such as `[[note]]`, now finds a page saved as `.markdown`, `.mdown` or `.mkd` the way it finds a `.md` page; of two equally near pages that differ only in extension, the `.md` one is linked. Before, `[[note]]` went to `note.jpg` when the page was `note.markdown`, and `[[posts/note]]` could go to a `note.md` in another folder.
- Moving or renaming a folder no longer rewrites the links in pages inside it that are not part of the site, such as those under `node_modules`, in a hidden folder or in a folder that is a moss site of its own. The pages of a moved folder that is itself hidden or a site of its own are still kept current.
- `moss rename` run from inside a site on a file outside every site now says the file is not inside a moss site and how to make one, instead of suggesting `moss rename` on the site folder, which cannot rename that file.
- `moss rename --help` prints its usage and exits 0 instead of reporting an error.
- The preview now rebuilds when you edit a page saved as `.mdown` or `.mkd`, or a page whose name starts with a dot, which the build publishes like any other page.
- A page saved as `.mdown` or `.mkd` that is still only in the cloud now holds back a publish, as a `.md` page does, instead of the site being published without it.
- Images, PDFs and other files inside a folder that is a moss site of its own are no longer published as part of the site around it, as that folder's pages already were not. If an earlier publish included such files, the next `moss deploy` lists them as no longer published and stops once; publish with `moss deploy --accept-removals` to confirm.
- Picking a file from the link or image completions now writes a real path from the current page, such as `photo.jpg`, `photos/photo.jpg` or `../images/photo.jpg`, with spaces and other characters that would break a Markdown link written as `%20` and the like; a page is linked by its path with `.md`. Before, a bare name was written and found only by moss's name search, a space left an image link that rendered as plain text, and a file outside the page's folder came out as a `/`-rooted path. Typing `my%20ph` now finds `my photo.jpg` too, and among equal matches the files nearest the page come first. A query that starts with `/` and the `[[` forms are unchanged.
- `moss rename` in a folder that has never been built now updates the links across the whole folder. Before, it renamed the file, said the links were updated, and left every page outside the file's own folder pointing at the old name. It now says how many links it rewrote in how many files, and says so when there were none. If the old or new path is outside the current directory and no built site is found, it stops with an error and changes nothing. With no built site above the file, it also refuses to treat the current directory as the site when that is your home folder, a cloud drive's top folder, the whole disk or a folder that holds other moss sites, as `moss build` does, and says the file is not inside a moss site yet: run `moss build` once on the folder that should be the site, then rename again.
- `moss build`, `moss deploy` and `moss history` no longer accept your home folder as a site when it holds a `.moss` folder; that folder is where moss keeps its own app data, not a sign that your home folder is a site.
- A rename or move that fails partway, such as when one of the pages that link to the file can't be written, now puts everything back: the file returns to its old place and the pages already rewritten are restored exactly. Before, the file stayed moved and some pages were rewritten while others were not, with nothing left to undo it by. A page whose write fails halfway is written back from the text moss just read; if that fails too, the error names the page as possibly damaged instead of claiming nothing changed. If the rollback itself can't finish, the error lists which files are still moved or rewritten.
- Undoing a rename now restores a page that had the renamed file linked more than once. Before, no link on such a page was put back: the page was skipped with "reference text changed since the rename" and its other links kept pointing at the new name.
- Renaming or moving a file or folder onto a name that is already taken now stops with an error and changes nothing. Before, the existing file was silently replaced and the links to both ended up pointing at the survivor. The same goes when a folder's home page would land on a page already named that, and for a name that is only a link to the file. Changing only the capitalisation of a name still works.
- Renaming or moving a file or folder keeps a link that spelled out the real path to its file spelling out the real path afterwards, in the style you wrote: `../notes/a.md` stays relative (and gains or loses `../` as needed, also when the page itself moves), `/notes/a.md` stays rooted, `/docs/` stays an address, rewritten to the address the site serves the page at (`/docs/intro/` if its home page is renamed to `intro.md`, `/notes/new-name/` if `notes/beta.md` becomes `notes/New Name.md`, the page's own `url:` if it sets one, or `/docs-2/` or `/zh-hans/docs/` when another page already holds the address, as the site numbers or language-prefixes it; if that address can't be worked out, for instance because which of two pages keeps it depends on the order the folder lists them, the rename stops and changes nothing; such a link is matched to the page the site serves at that address, so one written by an earlier rename or by hand, like `/notes/new-name/` or a page's `url:` address, follows the next rename too) and `[[folder/page]]` stays a path (`[[./b.md]]`, never a bare `[[b.md]]`). Before, such a link lost its `../`, or was left unchanged after a move because the file could still be found by name, so other Markdown tools followed it to nothing. Links that only worked by name are handled as before.
- Renaming or moving a file updates the links in every page of the site, including pages whose extension is written in capitals (`Post.MD`), in agent instruction files such as `CLAUDE.md` or `AGENTS.md` at the top of the site folder, and in the file being moved itself, even when it comes from a hidden folder such as `.drafts/` or from a folder that is a moss site of its own, so its own links keep working at the new place. Files reached only through a symbolic link are left alone. When a link written as a site address points at a page that is in the cloud and not downloaded, the rename stops, says so and changes nothing; working out the address never starts a download.
- A link or image rewritten by a rename or move stays a working link when the new file name has a space, `#`, `?`, `%`, `|`, `<`, `>` or an unbalanced parenthesis: those characters are percent-encoded (or kept as written inside `<…>`), where before the link turned into plain text on the page. A new name with `#` is now accepted instead of refused. A wikilink cannot carry `|`, `#`, `?` or `]`, so a rename to such a name is refused and changes nothing.
- The places explorer's card row follows the pages' own order: pages with a `weight:` come first, lowest weight first, then by date, then by title. Before, a section ordered by weight was listed alphabetically. The dots of an opened cluster follow the same order.
- Renaming or moving a file now updates a link or image that has a title of several words, such as `![](photo.jpg "a view of the lake")`. Before, the link was skipped and kept pointing at the old name without any message. The title is kept exactly as written.
- Renaming or moving a file no longer breaks a wikilink with an alias inside a table cell (`[[page\|Alias]]`); the escaped pipe is kept, so the cell does not split.
- Renaming or moving a file no longer deletes a link that is the whole body of a footnote (`[^1]: [text](page.md)`); the link is updated and the footnote is left as written.
- An image or embed whose name was written percent-encoded, such as `![](my%20photo.jpg)` or `![[my%20photo.jpg]]`, now finds the file in the build. Before, the build reported the file as missing although links to the same name, and the editor, found it; a non-ASCII name written the same way (`%E7%85%A7.jpg`) is covered too, and a file whose real name contains `%20` still wins.
- A standard `![](clip.mp4)` embed of a video, audio, PDF, HTML or 3D model file in your site now renders the same player or frame as the `![[clip.mp4]]` form, in its own paragraph or mid-sentence; before, it came out as a broken image. A size in the alt text sizes it as it does after the pipe (`![400](clip.mp4)` matches `![[clip.mp4|400]]`), and plain alt text, or the image title when the alt is empty, becomes the player's accessible label, as the text after the pipe now does in the wiki form.
- `moss deploy` now ends with the number of files it actually uploaded. Its closing line used to report the size of the whole site as the upload count, so a publish that sent 404 files out of 1,039 said `1039 uploaded`; it now says `404 uploaded`, and a publish that sent nothing says `0 uploaded`.
- Hiding or unhiding a comment could lose to an older hide when the folder is cloud-synced and the small counter file that numbers these changes arrived behind the log of earlier ones, so the new change reused an old number. The next number is now one above the larger of the counter and the highest number already in the log.
- `moss deploy --dry-run` lists the pages you changed first: added, then edited, then deleted, then restyled, by path within each, and the cap cuts restyled pages before any other, saying how many (`and 60 more restyled`). Before, a long list of restyled pages sorted ahead of the one page you edited and pushed it out of the list.
- A language's home page lists that language's own posts again, linked under its own address, instead of the default language's posts.
- Videos with capital letters in their file name keep adaptive streaming across rebuilds. Before, the next build deleted the already-encoded streaming files before the page was written, so the page fell back to the single MP4; the same build also deleted any JupyterLite bundle file whose folder name has capitals.
- A site whose own folder name starts with a dot (such as `.mysite`) now builds its pages. The build treated the root's name as one of the dot-named entries it skips inside a site, so each page came out as an empty stub with no content or links and nothing was reported.
- A copy of a site folder no longer reads or deletes the original's files. The `current` link under `.moss/build.nosync/` pointed at the original folder by absolute path; it is now relative, so in a copy it resolves inside the copy. Existing folders are recognised in either form and switch to the relative link on their next build.
- A build by a development or per-machine moss binary no longer overwrites the "Run moss as <path>" line in a folder's agent instruction files while the path they already name is still a file on that machine, so a development build stops repointing a cloud-synced site's agents at itself. The installed app still takes the line back from a development binary, and a path that is gone or is not a file is replaced.
- The dead-links warning now lists the links, one per line with the page that holds each (the first 20, then "and N more"), instead of pointing at debug logs. It still does not count toward `--strict`. A link to a file whose name has an apostrophe (written `&#39;` in the page's HTML) is no longer reported dead when the file exists.
- A `moss build --serve --watch` process waiting for another preview to stop exits on Ctrl-C, where a build started from a background job ignored the interrupt.
- `order: [a, b]` on a folder's home page no longer prints a false "'order' has no meaning to moss" warning; as a list it is the documented alias for `sort`. A single `order:` value still warns, and the warning now says to use `weight` or `sort`.
- A page whose `date:` is a full timestamp such as `2019-10-16T07:42:16.551Z` is no longer reported as a build problem, so `--strict` no longer fails on it; the date was always rendered correctly.
- The RSS feed is served at `/feed.xml` again, with the same content as `/rss.xml`, so readers subscribed to its old address stop getting a 404. `/rss.xml` is still the address the site links to.
- A responsive image size that is missing from the cache is regenerated on the next build instead of staying missing until the source changes.
- A failed cache write now says whether its cache folder was not downloaded.
- On a cloud-synced folder, a cache record that has not been downloaded is now fetched instead of being treated as missing, so opening the site on a second computer no longer re-optimizes every image or drops responsive image sizes from the shared cache.
- On a cloud-synced folder, cached files that have not been downloaded are fetched when needed instead of being deleted and rewritten, so two computers sharing a site no longer re-upload each other's cache, and a build waits a bounded time for them, using the site's own file in their place where it has one, so a computer that is offline can still build.
- A section page whose folder has `nav: true` now keeps a heading for screen readers. Its title is still hidden on the page, because the nav bar already shows it, but the page used to have no `<h1>` at all unless the body wrote one; the title is now present and visually hidden. A folder page whose body opens with its own `# Title` no longer gets a second, injected title above it, nav or not.
- A home page with no visible heading gets a visually hidden `<h1>` for screen readers, unless its body already supplies a title.
- On the `/places/` map, a page with its own `location:` is never missing any more. It used to disappear when its folder's home page was at a different place, was a draft, or had a place with no coordinates. A page now joins its folder home's dot only when that home is on the map and the page is at the same place; every other located page is its own work.
- On the `/places/` map, a card's authors are listed with the language's own separator (a comma in English, the enumeration comma in Chinese) and the dot between author and date sits against the author's name instead of at the far end of the card. A page with a single marker is framed in the middle of the map on a phone rather than on its left edge, and an opened card's places link to their place pages, with chapter links set at a normal line height.
- In an article's embedded map, the exit-fullscreen button is a solid circle that reads over white map, the page's Skip to content link is no longer a stop inside the frame, and the map no longer loses 6 px of width to a scrollbar in Safari.
- On the `/places/` map, a located page in a folder whose home page names no place is now its own work on the map. Before, a site of located essays under an `essays/essays.md` section index had no works at all, because the unlocated index swallowed every page in its folder.
- On a site set in vertical typesetting, the `/places/` map and the maps embedded in articles now stay horizontal and fill their box instead of painting half outside a narrow vertical column.
- On the `/places/` map, a collapsed article card shows the author's name (the page's `author:`) and the date, not the first line of the byline credit; a page with no `author:` still falls back to the byline. The full byline stays in the expanded card.
- Maps use a softer, warmer palette in the light theme, with rivers drawn at half their former width. The live map also now picks up a site's own `--moss-place-*` colour overrides, which it used to ignore.
- The places explorer's root breadcrumb reads "All places" ("全部地点", "全部地點") instead of "All articles", since the pages it maps need not be articles. The "This article | All articles" switch on an article's own map keeps its wording.
- On the `/places/` map, the detail that loads in as you zoom is now sharp and matches the map under it. Coasts and lakes were rounded to about 11 km, a visible staircase up close; they now keep about 1 km. The detail tiles are drawn without blur or lighting filters, which Safari rendered blurry and in a different tint, with a light line where two tiles met, and a band of terrain now has the same colour in every tile. Zooming in stops where one pixel is about 500 m, instead of enlarging data that is no longer there.
- A full-width map or full-width figure now reaches the window's right edge on a site with footnotes. Between about 1216 and 1316 px wide, the page reserves room on the right for side notes, and a full-width band was sized to the page column instead, leaving a blank stripe beside it, in right-to-left pages as well as left-to-right ones.
- On the `/places/` map, the row of articles now runs edge to edge instead of stopping 12 px short of the map, collapsed cards show one same-size cover whatever the image's shape, and a card's one-line summary always shows the author and the date, ellipsising a long author instead of dropping the date.
- On the `/places/` map, clicking empty map, or pressing Escape while the map has focus, now closes the open article card without moving the map. Escape closes one thing at a time: an open cluster ring first, then an open breadcrumb menu, then the card.
- In vertical typesetting a page's locator map is now a block in the column flow instead of a float. The float put it at the bottom of a column, from where it reached sideways over the next columns — on a front page, over the folder cards and listing — and on an article it hung well below the top of the columns, aligned to nothing. It is now a block of its own that follows the opening text — read first, the map after it — and starts at the same top edge as the other columns, including when a theme centres the children of a wrapper around it; at phone width it keeps that position in the flow. Horizontal pages are unchanged.
- An explicit `sort: [a, b, c]` list on a folder page now keeps a named subfolder in its declared position. It already worked for a flat file — `appendix.md`'s own filename is "appendix", exactly what you'd write in the list — but a subfolder's home file is very often the generic `index.md`, and the match was reading that filename instead of the folder's own name; `appendix/` silently fell out of the list and back into the folder's inferred order the moment it held pages of its own. Any other order, or a self-named subfolder (`appendix/appendix.md`), was unaffected.
- A subfolder with its own `date:` now takes its place in a `date`/`date-asc` listing instead of always sorting above every page, dated or not — a chronology that includes a dated section (a run of lectures split into a dated sub-series, say) used to read out of order the moment one entry was a folder. Its card now shows that date (and its `location:`, if set) ahead of the article count, instead of the count alone with no date or place. A folder with no date of its own, and a year-grouped listing, are unaffected.
- A page with no `start`, no `date:` and no date in its filename now sorts after every dated page under `sort: date`, ordered by title; before, it took its file's creation time and ranked as the newest page.
- Header controls are easier to hit and easier to see on keyboard focus. The theme toggle, search button, language toggle, the floating nav island's sections button, the reading-size control and the mobile menu button all accept a tap within 44px of their centre now, not just their visibly smaller icon or glyph; the reading-size control gets the same focus ring every other header control already had instead of the browser's default one. In a site's own media gallery, the lightbox's close and arrow buttons are now a round tap target too, so their keyboard focus ring is a circle around the glyph instead of a tall rectangle traced around its bare inline box; and a `.github-link` a theme adds now fills and rings round on hover and focus, matching its mark, instead of behind a square card.
- A page's `description:` — and the description moss extracts from a page's own opening paragraph when there is none — is inline markdown again instead of leaking its `_`/`**`/`` ` ``/`[...]("()")` syntax as literal characters. A list card and a folder listing now render it as real `<em>`/`<strong>`/`<code>`/a link, safely — no block markdown, no raw HTML; a `<script>` or other tag in the source is inert text, never live markup. A `<meta name="description">` tag, an Open Graph or Twitter card, and llms.txt's site blurb reduce the same markdown to plain text instead, since markup has no meaning there. Underscore emphasis specifically (`_word_`) was previously left untouched everywhere, unlike `*word*` — the fix respects the same "not inside an identifier" rule real Markdown does, so a glued `prefix__word__suffix` or `snake_case_name` keeps its underscores; `_word_` or `__word__` set off by spaces or punctuation is emphasis either way, same as any other Markdown renderer.
- A link in a page's `description:` no longer produces a link inside a link on a summary or grid card. The whole card is already a link to the page, and a nested `<a>` is invalid HTML that browsers split apart, so inside a card the link keeps its words and drops its address; the rest of the inline markdown renders as before, and a folder listing's description, which sits beside the link rather than inside it, keeps its links.
- An auto-extracted description longer than the display budget no longer cuts a sentence in half. It now takes whole sentences from the page's opening paragraph while they fit, and only falls back to a mid-sentence cut — at the last word boundary, ending in a single "…" — when even the first sentence alone is too long; CJK prose, which has no spaces, cuts at a comma-like pause (`，`/`、`) instead when one falls within budget. Before, a fixed character cut ignored sentence boundaries entirely, so a short opening sentence still lost its second sentence mid-word and always ended in "...".
- A full `date:` (`1919-04-10`) or a year-and-month `date:` (`1919-04`) on an article page's own date line now renders in the site's language — "April 10, 1919" or "April 1919" in English, "1919年4月10日" or "1919年4月" in Chinese — instead of raw numbers joined by a middle dot ("1919 · 4 · 10"). That numeric form remains exactly what a listing card's compact date shows for a partial `date:`, which is unaffected; a year-only `date:` (`1925`) is also unaffected, in every language, since there is no month or day to spell out. A vertically-typeset CJK page's own date, already spelled out in Chinese numerals, is unaffected either way.
- Editing a page no longer re-runs the image pipeline over every other, unchanged image in the site. Rebuilding used to decide whether an image needed re-encoding from what the current process remembered rather than from the cache already on disk, so a fresh `moss build`, a relaunch of the app, or even just the next save in a long editing session could pay real CPU time re-checking hundreds of images whose bytes never changed. The skip decision now reads the same on-disk cache the build already writes, so it holds across rebuilds and across relaunches — only an image whose file actually changed gets re-encoded.
- A site with `[site] rss_footer = true` no longer links its footer to an `rss.xml` that was never written. The toggle alone used to be enough to print the link, even on a preview or otherwise undeployed build that resolves no site URL and generates no feed at all — every page carried a link to a file that didn't exist. The footer link now appears only when the site actually has a feed, the same way the `<head>` feed link already did.
- A heading's `#` permalink link no longer appears on a page's own title — an authored `# Heading` at the top of a page, or the title moss adds automatically — or on any heading on a site's home page, at any level. A title was never a section a reader deep-links into on its own, and a reader reaches the home page by visiting the site rather than by a link into one of its sections, so the trailing `#` was just noise in both places. The heading keeps its `id`, so a link someone already wrote to `#the-heading` still works; only the visible `#` link next to the heading is gone.
- Renaming or moving a file no longer drops a `?query` string from a link that pointed at it (`[text](note.md?v=1)`) when the link needs to change — the `?v=1` used to be silently lost.
- Renaming or moving a file now updates a reference-style link that points at it — `[text][id]` plus a `[id]: note.md` definition — the same way it already updates a plain `[text](note.md)` link; the `[text][id]` text itself is untouched.
- Renaming or moving a file whose link uses a percent-encoded destination (`[text](my%20note.md)`, the form Obsidian writes with wikilinks off) now finds and rewrites it, and keeps the same percent-encoded style — before, the encoded destination didn't match anything, so the rename left it pointing at the file's old name.
- Renaming or moving a folder that has no page of its own — no `index.md`, no self-named note, just moss's automatically generated folder page — now updates a bare `[[Folder]]` link to it along with everything else; before, that link was invisible to rename and was left pointing at the folder's old name.
- Renaming a folder that has its own same-named page (`Trip/Trip.md`) no longer breaks links to that page written as its bare filename (`[text](Trip.md)`, `[[Trip]]`, or a gallery/cover path) — they're renamed along with everything else instead of being left pointing at a file that no longer exists. Renaming or moving a file also now updates that file's own links to other pages when the move changes what a relative link like `../notes.md` points at, and a link is only ever rewritten when it actually needs to be, so files with nothing to change are left untouched.
- Renaming a page no longer rewrites a root-relative link to `/events` as `/events/events`, which the build serves as a dead link.
- Renaming or moving a file no longer rewrites a link to another website that ends in the same path, such as `https://tickets.example.org/events/2026/11/20`, to a local page.
- A build-time notice (a symlink moss had to skip, or a `config.toml` schema newer than this build understands) now clears itself the moment the underlying problem is fixed and the site rebuilds, instead of staying shown until the folder is closed and reopened. The build now says explicitly when it checked and found nothing, rather than staying silent — silence used to be indistinguishable from "never checked". A clean `moss build` on the CLI no longer prints a spurious extra status line for these checks; they only speak when they have something to report.
- A per-file notice about an image or video (for example, one shipped unoptimized because a size or format target wasn't met) now clears once the image or video is fixed, even on a rebuild where most other images and videos were unchanged and skipped. Before, fixing one file while its siblings sat untouched could leave that file's notice showing until the folder was closed and reopened, because the build only reported on the files it actually re-processed that round. Deleting the file it was about clears the notice too.
- Importing an article whose title has a dash in it before the site's name (`The Notebook — Abroad - Example Times`) keeps the whole title. The site name is now taken from the last separator only; before, a long first half could cut the title at the inner dash and drop the rest.
- Paragraph, heading and figure spacing in articles now scales with the reader's text size and the CJK line-height bump, instead of staying a fixed number of pixels while the text itself grows. Before, the gap between two paragraphs stayed the same 24px whether body text was 16px or 24px, so at the largest reader font size a paragraph break read as barely more than a line's own leading; the gap above a `##` heading also matched the gap below a photo exactly, so a section starting right after an image didn't read as a break at all. At the default text size the change is invisible — spacing lands within a pixel of before — except around a photo, which is now about 9px tighter.
- `moss deploy` no longer replaces a live site that was published from another copy of the folder after this copy last published — say, from another computer whose changes this folder hasn't pulled yet. It stops before uploading anything, says when each publish happened, and asks you to bring the folder up to date first; `--overwrite-newer` replaces the live site anyway. This covers `--prebuilt` deploys too, which now also record what they published, so a folder that switches between `--prebuilt` and moss's own build is not mistaken for another copy. Publishing from the app and through a `[hooks] deploy` plugin is unchanged.
- An image whose file extension doesn't match its contents (a PNG saved as `.jpg`) now gets its real width and height, placeholder colour and responsive sizes on the page instead of a generic 800×600 box, and the build log names the file so it can be renamed.
- Floated images, embeds, and folder listings now collapse to a full-width block on phones instead of staying pinned at their desktop float width or an explicit size. `![[photo.jpg|align-right]]` without a size now floats at half the column on desktop, as documented; before, it rendered full width because the cap never matched.
- Long unbroken text in an article, such as a URL in an endnote, now wraps inside the column instead of widening a phone's page, which left the navigation bar wider than the screen.
- On vertically typeset sites, a `:::hero {.plate}` image is no longer cut off on long pages, and a plate with a caption no longer disappears entirely; the caption runs vertically beside the plate, centred on it.
- On vertically typeset sites, a place map now sizes correctly on phones and on desktop in all three places it can appear: the article locator (`[site] locator = "align-right"`), the `/places/` world map and a place term page's own map, and an explicit `![[place|style:map]]` embed. Before, the map inherited the page's own vertical writing direction, so its width and height rules bound the wrong axis; measured live on an article locator at a 390px viewport, the map rendered 866px wide, clipped off the side of the screen, instead of collapsing to the column.
- A build warns, and `--strict` fails, when two source files differ only by letter case, such as `photo.JPG` beside `photo.jpg`: on a case-insensitive disk (the macOS and Windows default) one silently overwrites the other. Each pair is named once.
- On vertically typeset pages, an image or embed with a width (`|body`, `|wide`, `|page`, `|screen`) no longer covers the text that follows it; it stands in the column like any other figure, and `wide`/`page`/`screen` no longer leave a wide blank gap beside it. A `|wide|align-right` image or listing is centred on the column again instead of being pushed off the left edge of the page, and on right-to-left pages a `|wide` band is centred instead of sitting off to one side. An image or embed written with both a width token and a percent (`|wide|40%`) now takes the percent; embeds used to land partly outside the text column, and images used to ignore the percent.
- On vertically typeset sites, a standalone image in the body now fills the column's height. Before, a large image stopped at 756px wide, so a landscape painting sat short of the column and a handscroll shrank to a thin strip.
- On vertically typeset pages, body images now load a copy sharp enough for the size they are drawn at. They used to pick the copy meant for a horizontal column, so a painting drawn about 800px wide loaded the 800px copy and looked soft on a high-density screen, and a wide scroll loaded far less than it needed.
- Long, narrow images such as handscrolls and hanging scrolls now keep their detail when published. Images were capped at 2400px on the long side, so a handscroll became a strip about 100px tall. Now the short side of an image longer than 2:1 is kept at 1200px or more, up to WebP's 16383px limit; images up to 2:1 publish exactly as before. The first build after upgrading re-encodes every image once, and the files come out the same for images up to 2:1. The fallback copy for browsers without WebP, and link-preview images, still use the old cap.
- A long, narrow image such as a handscroll or hanging scroll no longer gets extra smaller copies thinner than the fix above. Those copies are generated at a fixed width or height, so an image elongated enough would have every smaller copy inherit the original strip proportions regardless — a 38415×1400 handscroll's smallest copy was 800×29px. Now, an image whose full-detail copy above is more than 10 times as long as it is short, on either side, publishes that full-detail copy alone, with no smaller copies at all; an ordinary wide or tall photo, up to that limit, keeps its full set of smaller copies exactly as before.
- A handscroll or hanging scroll in the body of a page no longer renders as an unreadable sliver. An image more than 3 times as long as it is short, on either side, now gets a default presentation instead of being fit to the column like an ordinary photo: on a horizontally-typeset page, it becomes a fixed-height strip that scrolls sideways in its own region (keyboard-reachable, with a visible edge shadow while there's more to see); on a vertically-typeset page, it takes the full height of the column and unrolls with the page's own sideways scroll, the way a handscroll is meant to be read, with no separate scroller. An ordinary photo up to that ratio is unaffected either way.
- `--moss-card-cover-fit` now applies to list-style folder listings too, not just grids, so a site can show whole pictures in its card thumbnails instead of a centre crop.
- `sitemap.xml` no longer lists pages whose files were deleted outside moss, for example by a `git pull`. The first build after such a deletion stopped publishing those pages but kept them in the sitemap, so search engines were sent to addresses that no longer exist. A site's first build now lists the same pages as every later build; the home page, the photo, video and experiment collection pages, notebook pages and `.html` pages from the folder used to be missing from it. Redirect pages and the email-subscription pages are no longer listed.
- A series whose pages share a date now reads, through its previous/next links, in the same order its folder's page lists them, and that order is the same on every build. Before, the links could run 4, 1, 2, 3 on one build and 4, 3, 2, 1 on the next. Pages given the same `weight:`, or the same title in a title-sorted folder, also keep one order now.
- The places explorer's opening view no longer flashes the world map stretched into large low-poly triangles: it opens within the world layer's own resolution and deepens to the fitted view once the detailed tiles under it have loaded, and keeps the shallower view if they fail. The opening view and Fit all places also stop at about 19 degrees across on a 1280 px map, where the bundled map data still looks clean; zooming in by hand reaches the same depth as before.
- A long or low-bitrate video's HLS delivery ladder no longer produces a single rung file too big for mosspub.com hosting to accept, and no longer re-encodes a rung above the picture quality the source itself actually has — the first used to fail the whole publish, and the second just wasted upload budget on a bigger file that looked no sharper. Each rung (and each audio track) is uploaded as one file, so its size is that rung's bitrate times the video's whole duration — a rung that fit the source's width just fine could still be hundreds of megabytes for a long clip. The ladder now drops a rung whose file would be too big, the same way it already drops a rung too wide for the source, and separately caps a rung's bitrate at what the source's own video stream carries, dropping the rung instead when that cap would leave it barely distinguishable from the rung below; the build log names the video when either narrowing is why its top quality is missing. Changing the per-file budget, or upgrading moss to a release that adjusts either of the two narrowings above, no longer re-encodes every streaming video on a site: only a video whose own streaming ladder would actually come out different is re-encoded, so a 13 Mbps 1080p source that neither narrowing ever touched is left alone. Ladders from before this change are picked up automatically, at no extra cost to a build that has nothing else to do: a video whose ladder already matches what today's settings would produce is adopted as-is on its next build, and only a video whose ladder needs to change re-encodes, once.
- An unchanged video's HLS delivery ladder that went missing from a rebuild — while its progressive copy and poster were untouched — is now relinked from the build cache instead of silently disappearing from the published site; before, only the progressive copy and poster recovered this way, and the ladder stayed gone, with a build log warning every build afterward, until the video was edited to force a full re-encode. A video re-encoded because its own file changed also keeps its previous ladder live in the meantime, instead of it dropping out while the new one is produced. A video whose ladder has fewer quality levels than the maximum no longer causes those spurious build log warnings either.
- A video's HLS delivery ladder that shrank from an earlier build — a rung dropped by a tighter per-file budget, a table change, or the cap on a rung's bitrate described above — no longer publishes the dropped rung's leftover files alongside the smaller ladder; before, those files were still uploaded on publish, and one of them being oversized could fail the whole publish even though the ladder moss just produced was fine on its own. A site whose build output already has this problem stops publishing the extra files starting with its very next build, no re-encode needed, and the build's routine cleanup reclaims their disk space over the builds that follow.
- A page that claims a term kind (`author_page:`, `tag_page:`, and friends) now shows its own cover beside its title, the same layout a folder-index page claiming the same term already used; before, the cover only ever reached the page's share/OG metadata once the claim added that term's listing below it.
- When a built-in term namespace (`author` or `tags`) moves into a declared kind, the old namespace root (`/authors/`, `/tags/`) now redirects to the new kind's root, alongside the per-name redirects it already emitted — unless a real page already lives at that address, in which case moss leaves it alone rather than burying it under a redirect; before, only the per-name URLs kept working and the root itself 404ed.
- A term that a page claims with `author_page:` (or a declared `<field>_page:`) forwards its generated address to that page; before, links saved before the claim returned 404.
- A hand-placed embed of a term page that has no real folder behind it — a place reached only through its generated listing, or an ancestor (a country, say) reached only through the gazetteer's roll-up — no longer renders as "Folder not found". Term membership, which the embed depends on to find its members, used to be derived after embeds were already resolved; it now runs first, so every declared kind's term page embeds as a listing of its members, ordered the same way its own generated page already was.
- A place named through `location:` no longer trips the "declared … but never appears in a byline row" warning, and no longer becomes a byline auto-link candidate. A place gets its own automatic place line instead of a byline credit, so it was never meant to appear in a byline row in the first place.
- An unrecognized `precision` in `.moss/places.toml` (`"town"`, say) still coarsens to `country`, the privacy floor, but the build diagnostic now names the file, the place, the value you wrote and the allowed set (`exact`, `city`, `region`, `country`) — before, it named only the place and the bad value, so a typo was indistinguishable from an intentional choice.
- A video that isn't 16:9 — square, portrait, or a landscape shape like 4:3 — now fills the column at its own shape instead of sitting pillarboxed inside a fixed 16:9 box with blank bars down the sides. The box now takes the video's real dimensions once the browser has read them; 16:9 is only the placeholder shown before that.
- Video embeds no longer print an English "Download video" link below the player.
- A video or audio embed that shares its paragraph with other text — most often a caption on the very next line, joined by a single line break rather than a blank one — now plays as a real `<video>`/`<audio>` element again instead of showing a broken image. Only an embed alone on its own line, with nothing else in the paragraph, was getting its real player before; one with a caption or surrounding prose fell back to the generic image renderer regardless of what kind of file it pointed at.
- Edits made in another app to a page — or to `.moss/config.toml`, `.moss/places.toml`, or the site's theme `style.css`/`script.js` — that is open in moss's editor now appear in the editor, instead of the editor keeping the old text and writing it back over them on the next autosave.
- A video shorter than about a second now gets a real poster image instead of a broken, empty one. The poster is captured from the middle of the clip rather than a fixed one-second mark, so the capture point always falls inside the video; if a capture still comes out empty, moss leaves out the broken poster instead of publishing it.
- A build phase that runs well past its internal timing budget — not unusual on a large site's `build` phase — now logs a WARN performance note instead of an `[ERROR]` line. Before, a successful build of a large site could print an `[ERROR]` line purely for taking a while, reading as a failed build to anyone scanning the log even though the site was generated fine and the build's own problem count never counted it.
- A very wide image inside a grid card no longer gets the article margin that pushed it below its neighbours.
- A page placed at the root of a place term (for example `places/index.md`) now keeps the map that root would otherwise show, with the page's own title and content leading it — before, writing that page silently replaced the map with no warning that it was gone. Set `map: false` on that page to turn the map off instead.
- An article that opens with a picture loads that picture first: its opening image is eager with a high fetch priority, as a hero already was, so on a slow connection the largest thing on the page is no longer found late. Later pictures stay lazy.
- The site logo in the header carries its image's size, so the header no longer shifts when the logo arrives.
- A site logo written as `./assets/logo.png` in the home page's frontmatter now gets its size too, and its address is the plain `/assets/logo.png` instead of `/./assets/logo.png`. Only the attribute changes; the file is served from the same address as before.
- A page with a hero and a folder listing below it has one high-priority image, the hero. The listing's cover images load lazily, so they no longer compete with the hero on a slow connection. A page without a hero gives that slot to whichever comes first in its opening content, a picture or a folder listing; a listing that opens the page keeps its first cover eager.
- `sitemap.xml` lists a static `.html` page and a notebook viewer at the address the site serves them at, ending in `.html`, instead of an address without the extension that returned 404.
- A page that stands for a person or other term and has a cover now has one heading in its markup, not an empty one before its title.
- A shortcode name may use letters and digits from any script, not only ASCII, matching the Rust parser.
- A page's facts list no longer pushes the page sideways when a theme widens the content column: the list hangs in the right margin only when that margin is wide enough, and otherwise stays in the column under the title. Its label column now fits the longest label, and long labels wrap.
- An import that drops many widgets from one page now prints each kind once with a count, such as `script widget demo-row (×3)`, instead of one warning line per widget. The count of widgets not carried is unchanged.

### Removed

- The `footer_align` frontmatter field is gone. It stopped changing where a footer link renders a while ago and had nothing left to do; a site that still sets it keeps building exactly as before — moss ignores frontmatter keys it doesn't recognize. **BREAKING (`moss-build` API):** `ParsedDocument.footer_align` is removed.
- **BREAKING (`moss-build` API):** `SetaError::NotAllowlisted`, `deploy::not_allowlisted_message`, `PageFeatures.inline_apply` and `features::email::render_inline_apply_form` are removed. The `:::apply` application form is gone, with its styles and its script. A leftover `:::apply` block now builds like any unknown block: a warning, and an empty `moss-unknown-shortcode` div.
- Publishing no longer has a message for an email that is not on an invite list; mosspub.com hosting is open to everyone, so the server never sends that refusal.
- **BREAKING (`moss-core` API):** the `link_candidates` module is removed; nothing in moss called it. Its candidate-path generator is gone with it.

## [0.7.14] - 2026-06-27

### New

- **Front-matter properties, reorganized** — the property picker now groups fields by scope (This Page / Child Pages / Child Styles / Whole Site) instead of "common/uncommon", orders them by how commonly they're used, and uses clearer names and tooltips. The two fields that both read "Also In" are now distinct ("Feed Slot" vs "Cross-list In"), and "Style" is now "Child Layout".

- **Playable video and audio in the editor** — embedded videos and audio now render as real, playable players in the live editor, with a hover handle to resize them just like images.

- **`%%` private comments** — wrap text in `%%...%%` to keep notes in your source that are stripped from the published site, matching Obsidian.

- **Zoom the editor and preview** — Cmd-plus / Cmd-minus / Cmd-0 adjust the editor font size and scale the preview pane.

- **Nested-site guard** — moss now prevents creating a new site inside a folder that's already part of a published site.

### Fixed

- Switching the app language while previewing a folder now reopens that folder instead of dropping to the launcher.
- The navigation pill and advisory panel no longer drag the window when clicked.
- Going offline no longer triggers a blocking error from Matters — a quiet status now appears on the Matters settings page, and a stale custom-domain step no longer posts a red error on every preview.
- Dragging an image into the editor now drops it on its own line with a clear horizontal guide; dragging into the file tree targets the folder directly under the cursor, works on breadcrumb folders, and auto-scrolls near the top and bottom edges.
- Clicking a folder in the file tree now only expands or collapses it; clicking a file (including a folder's home page) opens it.
- Importing from a URL is now a single, consistent action available on any folder.
- Front-matter inputs no longer auto-correct structured values like URLs and slugs, and property chips no longer get cut off at the edge of the bar.
- Clicking an asset in the editor now shows it in the preview as it appears on the published site, and no longer spins forever.
- The grid shortcode background now lines up with your content, and breadcrumbs use the full width when the editor is wide.
- Advisory messages are now translated, and "Open in Finder" reads correctly in Chinese.

## [0.7.13] - 2026-06-25

### New

- **Slash menu works mid-line, with block commands** — type `/` anywhere on a line (not just at the start) to insert a heading, bullet or numbered list, quote, code block, divider, image, or link, alongside the existing shortcodes. It stays out of your way inside URLs and mid-word.

- **References follow renames** — renaming a file or folder now rewrites every wikilink, embed, and Markdown link that points to it across your vault. Deleting a file that others link to shows a confirmation listing what will break, with the option to clean up those references for you.

- **Reader apply form, refined** — the `:::apply` form now shows field labels and an email helper line, left-aligned to match the site design, and renders in each page's own language on bilingual sites.

- **One copy button everywhere** — a single, consistent copy control across moss; the "Send logs" confirmation can now copy the ticket id with one click.

### Fixed

- Matters no longer re-attempts permanently-dead image downloads on every build, so the repeating "Image could not be downloaded" notice is gone. Images that are genuinely unavailable are now listed quietly on the Matters settings page instead.
- The frontmatter date field now shows the date in your locale with no time component and no off-by-one, and defaults to today when you add one.
- Settings → Deployment and Analytics now appear instantly from local data and refresh in the background, with an offline hint instead of a blank wait.
- Creating a new file in the editor's file tree reliably opens the rename field, writes the file, and selects it; reopening the editor starts with the tree collapsed.
- Dragging onto a folder shows a clear dashed outline, and dropping a file from Finder onto a row now files it in that row's folder instead of the project root.
- Background activity such as comment sync and update checks no longer interrupts you with advisories or blocking toasts; comment status moved to Settings → Services with a Retry. The advisory panel's expand/collapse handle and animation were tidied up.
- The layout divider no longer bounces back when you collapse it, and the right-edge controls stay fixed while you drag.
- Send Logs now captures failures from actions that previously failed silently (deploy, identity, email, config, plugins), so a problem report carries what's needed to diagnose it.

## [0.7.12] - 2026-06-24

### New

- **Reopenable Matters login** — connect your Matters account any time from Settings or while previewing an unlogged vault, without running an import. Login opens in a clean single-bar titlebar (identity, back, close), appears once on an unlogged preview (dismissible so it doesn't nag), and confirms with a "Connected to Matters" toast. If the login page can't load (for example behind the Great Firewall), you now get a clear message and a Retry button instead of a blank panel.

- **Ambient looping video** — embed a muted, autoplaying, looping background video with `![[clip.mp4|loop]]`. A subtle pause/play button appears on hover and is keyboard-accessible.

- **The app frame follows your preview** — the window titlebar now tints to match the backdrop of the page you're previewing, so the app chrome and your site read as one surface, including when you flip between light and dark.

- **Per-language footers and folder links** — bilingual sites can give each language its own footer (e.g. `zh-hans/footer.md`), and a folder link inside a language tree now resolves to that language's folder instead of the site root.

- **Fuller `moss describe`** — `moss describe --json` now reports the complete plugin contract (hooks, manifest fields, slots, and CLI commands) for plugin authors and tooling.

### Fixed

- The editor now renders `+++` dividers, nested `::::buttons`, and bare `![[note]]` embeds the same way the published site does.
- A folder or language-root homepage no longer shows a stray auto-generated folder title.
- Footers no longer leak a stray `>` character.
- In macOS fullscreen, the editor breadcrumb no longer leaves a gap where the traffic-light buttons sat.
- The editor no longer stacks a screenful of blank space above the body.
- Closing the login or browser panel before it finished loading no longer crashes the app.
- Article titles now match the spacing of body headings.

## [0.7.11] - 2026-06-23

### New

- **Unified dark mode** — the moon toggle in the editor is now the single control for dark/light: it pushes the theme into the preview immediately (no reload), pre-paints the correct theme before the first frame to eliminate flash, tracks OS-level preference changes, and removes the now-redundant theme radio buttons from App Settings.
- **Design tokens as a single source of truth** — all moss CSS tokens (colors, font sizes, heading weight, code palette, highlight colors) are defined in one place with explicit light and dark values, and the build emits them automatically. Your theme CSS in `.moss/theme/style.css` now takes top cascade priority without needing `!important`.
- **Heading weight is now themeable** — the `--moss-font-heading-weight` token controls the weight of all headings and article/folder/card titles (default 480; set 600 for bold). It was previously defined but inert.
- **Neutral navigation option** — a new `--moss-color-ui-accent` token separates nav/button chrome from content-link color, so you can keep links colored while making the navigation neutral.
- **`:::apply` form shortcode** — embed a reader invite/apply form in any page with `:::apply`; it collects an email, shows language-appropriate placeholder text, and confirms on submit.
- **`children_style: minimal`** — a folder option that forces the compact date + title listing on any folder, without relying on year-grouping auto-detection.
- **`moss describe` now includes frontmatter fields** — `moss describe --json` returns the full built-in frontmatter schema (type, widget, allowed values, default) so tooling and assistants work from the real schema.
- **Blueprint grid on every empty editor state** — the animated background now shows on all no-source pane states, not just the empty-folder onboarding screen.
- **Cloudflare Turnstile captcha support** — the comment form transparently handles a captcha challenge. Inactive until enabled server-side; existing comments are unaffected.
- **Matters force-fresh login** — each Matters login now clears the stored token and all domain cookies first, so you always authenticate fresh, and the folder rebinds to the newly authenticated account (self-healing a folder that drifted to the wrong account).
- **Friendly invite message when not allowlisted** — if the closed beta gate rejects your email during deploy setup, moss now shows the localized invite copy and the apply link instead of an opaque error.
- **`.moss/state.toml` can be tracked in git** — it's no longer auto-gitignored, so teams using a shared repo for cross-machine deploys can commit it.

### Fixed

- GitHub Pages deploys were publishing nothing — the plugin now reads from the active build generation instead of the always-empty legacy output directory.
- The progress panel showed a stuck "Waiting for you to Connect to Matters" advisory after a Matters import and couldn't be collapsed; the advisory now clears and the panel starts collapsed.
- After a Matters import into an empty folder, the editor stayed stuck on the "Create home file" placeholder even though the home file had been written; it now checks the filesystem directly when the build map lags.
- `article-map.json` is now written atomically, preventing partial-read failures during concurrent builds.
- The expanded progress panel could accidentally drag the OS window; the whole pill cluster is now no-drag.
- Matters login cookies (`__access_token`, `cf_clearance`) weren't cleared on macOS for httpOnly `SameSite` cookies; clearing now uses a domain-scoped path that handles them.
- The new-file creation flash used a loud emergency-green color; it now uses the same calm ambient-accent tint as the nav pill.
- The tray "Settings" item opened the per-folder settings modal instead of App Settings.
- Clicking the Dock icon / "Show Window" with nothing visible now surfaces the launcher (or the live preview) instead of silently reopening the last folder.
- The update-download toast no longer crushes CJK message text to a single character wide.
- Launcher dropdowns (language and subscriber-scope selectors) now pick up theme styling.
- The `:::apply` form placeholder is now language-specific instead of Chinese in every language.

## [0.7.10] - 2026-06-22

### New

- **青苔 — the app speaks Chinese as 青苔.** In Chinese, the app name, menus, tray, and onboarding now read 青苔 (the calque of the "moss" brand). English is unchanged.
- **Redesigned App Settings.** A cleaner launcher panel — a draggable titlebar that homes the window's traffic lights, with every setting's description always visible (no hover, no layout shift).
- **New files flash when created.** Files that appear in your vault — including during a Matters import — briefly highlight so you can spot them.
- **Smoother panel transitions.** Opening a plugin's external page (e.g. a Matters draft) now cross-fades from the editor instead of snapping.

### Fixed

- The editor could become uneditable after publishing — an invisible overlay left over from the publish animation swallowed clicks, so you couldn't place the cursor. It's now cleared the moment publishing finishes.
- The empty editor (no file open) showed a doubled divider; it's now a single line.
- "Published with moss" now follows your system language instead of defaulting to English when a site declares none.
- Canceling a Matters sign-in returns you to the editor, with a calmer sign-in label.
- A Matters import now titles your homepage from the vault folder name rather than your Matters display name.
- Comment author names now link to the author's website, and the reply arrow is monochrome.
- Fixed a race that could mis-render a plugin's browser panel when it first opened.
- Onboarding hints now reset correctly when you return to the editor.

## [0.7.9] - 2026-06-22

### New

- **Localized in three languages** — the whole app now speaks English, Simplified Chinese, and Traditional Chinese: editor, launcher, tray, settings, onboarding, the publish flow, and progress messages. Your published site also gets the correct language tags (Traditional Chinese is no longer bucketed as Simplified).
- **A real email composer** — sending a post to subscribers opens a full editor in the side panel (not a cramped modal), with an editable from-name, an auto-filled subject, a live preview field, and a clear recap of exactly who will receive it before you hit send. The email is its own draft and never rewrites your post.
- **Moderate comments from the preview** — hover any comment while previewing your published site and click Hide; it disappears on the next publish, with an Undo. Hidden comments stay hidden and can't reappear when comments sync.
- **Private notes in the editor** — press ⌘⇧M to leave a comment on your own draft. Click the gutter marker to read, edit, or resolve it. Notes never reach your published page or your email.
- **Sharper live preview** — clicking into bold, italic, a link, or inline code now reveals just that piece of raw markdown instead of the whole line, and a revealed link keeps its colored text while showing its URL muted beside it.
- **Drag files straight in** — drag images, video, audio, or PDFs from Finder/Explorer (or from the file tree) into the editor and moss imports them and drops in the right link at your cursor. Drop a whole folder to import it. Paste and drop now behave the same.
- **A calmer publish** — publishing shows a single progress ring covering every step (build, deploy, email, Matters), the editor locks for the few seconds a publish is in flight so an edit can't fork what ships, and syndication to Matters auto-detects when your post goes live.
- **Faster, safer deploys** — each build is an immutable snapshot, static files ship with content-hash names (no more stale-cache surprises after deploy), large files upload in chunks (no more Cloudflare timeouts), the progress bar fills by bytes uploaded, and a deploy that would wipe an unexpected number of files is blocked.
- **`listed: false`** — keep a page reachable at its URL but out of your feeds, nav, sitemap, and RSS. (`draft: true` still keeps a page out of your published site entirely.)
- **A launcher that stays put** — the launcher window now coexists with your editor and reopens instantly; Settings opens over whatever you're doing without disrupting it; the editor opens and closes with a smooth animation and the first file opens instantly.
- **Cover colors and more formats** — folder and grid cards pick up a cover color from the page they link to (or an explicit `color=` you set), and avif images and aac audio are now supported.
- **Crash reporting, scoped to crashes** — product analytics are gone; the only diagnostic is opt-out crash reporting, with file paths and personal data scrubbed before anything leaves your machine.
- **Matters handles login expiry gracefully** — an expired Matters session is detected up front with a clear prompt to log back in instead of failing mid-sync, and audio, images, and covers now upload reliably.

### Fixed

- The preview no longer shows a blank blueprint grid on cold start — it serves your last build immediately.
- Opening an article right after you rename its URL no longer gets stuck on a 404.
- Deploys no longer re-upload unchanged videos every session, and videos are no longer missing from the upload.
- Draft pages no longer leak into your top navigation or RSS feed.
- The publish-in-progress divider no longer flashes mid-drag, and the editor/preview no longer leave a gap or overlap at rest.
- Dark mode now reaches the editor and the email composer; the window's shadow follows its rounded corners.
- Matters: only a confirmed publish marks a post as synced; stray `#` permalinks no longer appear in Matters posts; comments now download for short-link Matters URLs.
- Building from the command line with a relative folder path no longer leaves the preview pointed at a stale build.

## [0.7.8] - 2026-06-11

### New

- **Email composer** — sending a post to your subscribers now opens a full composer in the
  side panel instead of a small modal. The email is its own draft (your post is never
  rewritten), it auto-saves while you edit, and each article shows a lamp in the channel
  rail: draft, armed, sent, or failed at a glance.
- **Ship with a ring** — publishing shows a progress ring around the Ship button, and your
  editors go read-only for the few seconds a send is in flight, so a mid-send edit can't
  fork what your readers receive.
- **Subscribe form from day one** — with email enabled, the footer subscribe form now
  appears in preview before your site is even published, renders identically in every kind
  of build, and publish verifies the form is wired to your live site before pushing.
- **Paste, drop, and formatting in the editor** — paste a URL onto selected text to make a
  link, paste screenshots straight from the clipboard, drop files at the cursor; bold and
  italic toggle whole words; ⌘K leaves your cursor in the link target; shortcodes insert as
  templates you can tab through.
- **Richer text rendering in the editor** — inline markup now renders inside table cells,
  markdown syntax reveals itself whenever your selection touches it (one consistent rule
  everywhere), and unresolved links dim quietly instead of flagging while you're still
  drafting.
- **Faster editor open** — the editor panel boots in one round-trip with a static skeleton,
  replacing the blank flash on cold start.
- **Settings from anywhere** — tray → Settings now opens App Settings from any folder (the
  window shrinks home to the launcher), the launcher lists your recent folders, and the
  tray menu is down to four entries. App Settings itself is reorganized into three calm rows.
- **Steadier window** — the preview never shifts while you drag the panel divider or resize
  the window; only the panel moves, and divider drags are smoother.
- **One progress language** — builds, publishes, domain checks, and plugin tasks all report
  through the same job system: consistent phrasing and counts in the panel, and quieter,
  short-lived toasts.

### Fixed

- Windows packaged builds no longer fail at the frontend build step.
- The email subscribe footer no longer appears and disappears depending on which build wrote
  the site last, and sites without a home note now get the form on the homepage too.
- Video wikilinks with a size hint (`|50%`) are no longer promoted to image figures.
- The settings modal keeps its size when switching tabs, and App Settings fits the launcher
  window.
- Escape pressed in the editor stays in the editor, and each media embed renders exactly one
  card.
- macOS native fullscreen exits cleanly before the window shrinks home to the launcher.
- The preview scrollbar redraws correctly after the divider moves.

## [0.7.7] - 2026-06-10

### New

- **Native fullscreen** — moss now uses real macOS fullscreen (the green button, Ctrl-Cmd-F, or
  View → Enter Full Screen): the window gets its own Space, the menu bar reveals on hover, and the
  moss title bar stays visible. The window can no longer get stuck in a half-fullscreen state.
- **App Settings in the launcher** — set your language, check for updates, and install the
  command-line tool from a new App Settings screen, opened from the launcher via the moss mark or ⌘,.
- **iCloud-aware video conversion** — videos stored in iCloud Drive no longer produce a flood of
  "moov atom not found" conversion errors. moss waits for the source to download before converting,
  and shows a gentle "still downloading from iCloud" note if it isn't ready yet.
- **Editor renders images from source** — the editor now shows images straight from your source
  files and refreshes them live as the source changes, rather than the published/optimized variant.
- **Build-progress surface** — a refreshed build-progress indicator with a single progress bar and
  a calm resting state.
- **Tidier build advisories** — when many files hit the same problem, the build panel collapses them
  into a single summary row instead of one row per file.

### Fixed

- Collections with an explicit `order:` are no longer re-sorted by date — your chosen order wins.
- Right-click → Publish on a cold start now opens the right folder at the right size, with no
  launcher flash.
- Error messages no longer show raw Cloudflare challenge HTML — just a short, readable message.
- Bundled plugins rebuild correctly instead of silently shipping a stale version (matters → 1.1.1).

### Work in Progress

Active branches not yet in this release — landing in a future version:

- **App Settings, phase 2** — reach App Settings from inside a folder (shrink back to the launcher).
- **Build advisory panel polish** — finishes the in-app build-advisory surface.
- **Open-source publishing pipeline** — publish a site's source alongside the built output.
- **Email surface redesign** — reworked email/invite flow.
- **Opt-in usage telemetry** — consent-gated diagnostics to help find crashes.
- **Windows support** — Windows build fixes and end-to-end smoke tests.

## [0.7.6] - 2026-06-08

### New

- **Per-site AI policy in `robots.txt`** — Every published site now states how AI crawlers may use
  its content, and sites **decline AI training by default**. No setup needed; it ships in your
  site's `robots.txt` automatically.

- **Matters import opens to a real home page** — Importing from Matters.town now creates a
  self-named home file (with a `home: true` marker), so the imported site opens to a proper home
  instead of landing on an arbitrary first article.

- **Build advisories in the app** (early) — Build-job advisories now surface in moss's interface —
  the first slice of a larger build-status design. More polish is on the way.

- **Point a project at a non-production backend** — A project can now target **production**
  (default), **staging**, or **local** through an `environment` key in `.moss/config.toml`, readable
  and writable with the new `moss env` command. When a project isn't on production, the titlebar
  shows a **STAGING** / **LOCAL** badge so you always know which backend you're talking to. This is
  primarily for testing — normal sites stay on production with no change.

### Fixed

- Links inside grid cards now resolve against their page, so multilingual sites no longer collide
  across languages.
- The update-download notification no longer flickers on slow connections.
- "Send logs" now handles Cloudflare challenge responses gracefully instead of surfacing raw error
  HTML.
- The desktop app no longer writes redundant DNS records for domains already hosted on moss.

### Work in Progress

Active branches not yet in this release — landing in a future version:

- **Build advisory panel polish** — finishes the in-app build-advisory surface previewed here.
- **Editor image refresh** — embedded images update in the editor when the source file changes on disk.
- **iCloud-aware video conversion** — handles iCloud "optimize storage" video inputs (the "moov atom not found" race).
- **Invite UI** — invite-based onboarding and sharing.
- **Open-source publishing pipeline** — a control panel with a publication manager, plus a publishing runbook.
- **Email-flyout removal** — a simpler subscribe experience.
- **seta error consolidation** — uniform error handling across backend calls.
- **Opt-in product telemetry** — consent-gated, so it's off unless you turn it on.
- **LLM-automation testability** — a headless harness for agent-driven testing of moss.
- **Windows port** — CI triage and an end-to-end smoke test (Windows is still not a shipping target).

## [0.7.5] - 2026-06-07

### New

- **Connect an AI coding agent to your site** — `moss agents install-skill` teaches Claude Code or
  Cursor how to author, style, extend, and import a moss site the canonical way; moss detects each
  installed tool and writes the skill into it. When a supported agent is present, the launcher also
  shows a one-tap "Connect" hint that installs the skill (and, on macOS, the `moss` command-line
  tool) and then quietly fades away.

- **Pick any file as a folder's home page** — Add `home: true` to a file's frontmatter to make it
  that folder's home regardless of filename; the marker survives folder renames, and on a
  multilingual site a home carries over to its translations automatically. "Start writing" and the
  create-home buttons now make a self-named home file (e.g. `blog.md`) with the marker in place.

- **Import your writing from Matters.town** — The Matters channel now imports reliably end to end:
  a single build pulls in every article and image, Chinese sites get a `文章` folder, and after the
  import the home opens, the file tree expands to your new articles, and progress shows live in the
  editor — the breadcrumb pulses while articles land and flashes green when it finishes.

- **Embed and resize folders, PDFs, videos, and apps** — `![[folder/]]`, `![[file.pdf]]`,
  `![[clip.mp4]]`, and the like now render as full-width cards in the editor that you can drag-resize
  from the corner. Embedded folders and apps also honor a size on the published site:
  `![[app/|80%]]`, `![[app/|800x600]]`, `![[app/|80vh]]`.

- **Share cards for every page** — Section landing pages and folder index pages now generate their
  own Open Graph / Twitter share card, with an auto-made card image, so pasting a link like
  `/research/` into Slack, iMessage, or X unfurls with that page's own title and image. The homepage
  also emits WebSite structured data so search engines and AI tools recognize your site.

- **Settings no longer closes your editor** — Opening Settings now dims only the preview and leaves
  your editor open underneath; the editor panel animates open and closed with a smooth morph, and
  the Settings dialog sizes to its content (no stray scrollbar).

- **Immersive controls on every embedded app** — Fullscreen and open-in-new-tab controls now appear
  on every local embedded app or article on a page (previously only the first), while external
  embeds are left alone.

### Fixed

- Embedded folders and apps (`![[/Resources/app/]]`, or any folder whose name has capital letters or
  spaces) could 404 on the published site even though they worked in local preview; they now resolve
  on deploy. Rebuild and republish to apply.
- A multilingual site's home page listed articles from the other languages; it now lists only its
  own (default) language.
- The home page's browser-tab title read "index" instead of your site's name; the tab title and the
  share-card title now always agree.
- Empty folders showed a "No articles yet." placeholder; they now render honestly, with no
  placeholder and no empty card box.
- Opening a folder or home that has no home file could silently open an unrelated article in the
  editor; it now offers to create the home file instead.
- Broken or not-found links and embeds now show in red rather than muted gray.
- Frontmatter validation no longer flags moss's own managed fields (like `home`) as "unknown field."
- Editor images no longer overhang the body text, tall images show at full width, and a small image
  given a `|NN%` width now scales up to match on the published page.
- A folder index without its own page now shows the same heading text and casing as one that has a page.
- `llms.txt` no longer includes raw `<style>` / `<script>` blocks.

### Notes for theme authors (breaking)

- **`layout: visual` is removed.** The black, full-bleed Visual template no longer exists. A page
  that still sets `layout: visual` now renders with the standard Page chrome, and the `.moss-visual`
  class is no longer emitted; no frontmatter value reproduces the old look.
- **Folder-derived names are humanized.** A folder `tech-tips/` without its own page now renders the
  heading "tech tips" (matching the page-backed case) instead of "Tech Tips", and a site whose name
  comes from a folder like `my-site` displays as "my site". Set an explicit `name` in
  `.moss/config.toml` to pin a specific site name.

## [0.7.4] - 2026-06-05

### New

- **Resize and place images in the editor** — Drag an image's bottom-right corner to
  resize it to a percentage width (double-click to reset), or type `|50%` after the
  filename. Images render inline with their source line just above (Obsidian-style),
  and images narrower than the column center automatically. Percentage widths carry
  through to the published page.

- **Live link and asset checking** — The editor flags broken links, broken
  `![[wikilinks]]`, and case-mismatched targets as you type, with a hover tooltip
  explaining each one. Image and asset references are checked the same way, and the
  build now resolves `./assets/…` subfolder paths and case mismatches more reliably.

- **In-place preview updates** — The live preview morphs in place on rebuild instead
  of doing a full reload, eliminating the blank flash WebKit showed on every edit. A
  slim progress bar runs along the nav pill while the site rebuilds, flashes green when
  it lands, and your scroll position is preserved.

- **Clearer editor panes for folders and empty pages** — Selecting a folder or a page
  with no source no longer shows stale content; the pane reflects the real state — an
  empty content folder, for example, offers a "create index" action.

- **Cleaner top-nav pages** — Pages and folders in the top nav no longer get a duplicate
  auto-injected title (the nav already names them) and use a tidier page layout.

- **Resilient frontmatter** — One malformed frontmatter field no longer blanks the whole
  page. moss keeps every valid field, self-heals values like an all-numeric `uid:` (which
  previously dropped all frontmatter and fell back to the filename), and surfaces a real
  parse error instead of failing quietly.

- **Website-only publishing by default** — Publishing starts with syndication channels
  unselected (website only), and resets to website-only when you switch folders.

- **File tree starts out of the way** — The file tree opens collapsed and is a sticky
  toggle, so navigating around your site never pops it open.

### Fixed

- Publishing could hang indefinitely on a stalled upload; it's now bounded by timeouts and
  fails retryably, and large-file uploads got a more generous per-request timeout (no more
  spurious 120-second failures).
- Edits sometimes didn't refresh the preview; the rebuild baseline is now race-free,
  double-fires are coalesced, and switching folders drops the previous folder's stale baseline.
- Editor-to-preview scroll sync used incorrect line numbers and could mis-map; it now uses
  real file lines.
- Text and images now stay aligned under any theme font — the content column uses a
  font-stable measure.
- `figcaption` could render at the wrong size from an undefined token; it now uses the
  defined caption size.
- Dark-mode hover color on article links was too dark; it's lightened to match the palette.
- Links inside grid prose cells keep their underline again (the navigational-card underline
  strip is now scoped to link cells only).

### Notes for theme authors (breaking)

- **Reading-size tokens renamed** — `--moss-font-size` / `--moss-font-size-base` are now
  `--moss-reading-size` / `--moss-reading-size-base`. Update any theme that overrode the
  old names.
- **Caption-less images in grid-card links now wrap in `<figure class="moss-image">`**
  (previously a bare `<p><img>`). If your theme positions grid-card images via
  `.moss-grid-card[data-kind="link"] > p:first-child`, add
  `> figure.moss-image:first-child` to that selector.

## [0.7.3] - 2026-06-03

### New

- **Find in editor and preview** — `Cmd+F` opens a find pill in both the editor
  (CodeMirror-backed find + replace, regex, case toggle) and the published-site
  preview (uses WebKit's window.find via an iframe RPC bridge). Same keystroke,
  same visual pill, two surfaces.

- **App language and locale** — moss now detects your system locale on first launch
  and switches the editor, file tree, import modal, folder mode, and chip-bar UI
  between English, Simplified Chinese, and Traditional Chinese. Change it from the
  tray menu; the app restarts safely to apply the new locale across all windows.

- **Editor formatting shortcuts** — `Cmd+B` for bold, `Cmd+I` for italic, `Cmd+K`
  for link, `Cmd+S` for save, `Cmd+~` for code (and the markdown toolbar) now
  toggle the surrounding markers on a selection. Toggling off respects nesting
  (italic inside bold is removed without touching the bold markers) and handles
  URLs containing parentheses correctly.

- **External link previews and embeds** — Paste a bare URL on its own line and
  moss turns it into a link preview card (with title, favicon, domain). YouTube,
  Vimeo, and other recognized providers turn into responsive iframe embeds via
  the new `![[url]]` synthesizer. Add `?t=120` or `&t=2m` to a YouTube URL and the
  embed picks up the timestamp.

- **External links open in a new tab** — `<a>` tags pointing outside the published
  site now carry `target="_blank" rel="noopener"`. In-site and same-origin links
  are unaffected.

- **Hero mobile layout** — `:::hero` blocks now honor a `mobile=` attribute
  (`mobile=overlay` keeps the overlay style on narrow screens; default stacks the
  text below the image instead of cropping wide photos on both sides). The hero
  also picks up a dominant cover color and exposes it as a CSS variable for theme
  authors.

- **Shortcode blocks render live in the editor** — `:::grid`, `:::hero`, and other
  block shortcodes now show as styled blocks while you type instead of raw fence
  syntax, with no flicker on edit. A slash menu inserts shortcodes, and `:::` and
  attribute names autocomplete. Click a rendered block to drop the cursor back into
  its source.

- **Theme assets mount verbatim** — Anything in your `.moss/theme/` folder is now
  copied to `/_moss/theme/` with its structure intact (previously flattened), so
  theme JS, fonts, and media keep their paths. A new `window.mossTheme.base` value
  gives theme scripts a stable prefix for asset references.

- **Passthrough subtrees** — A folder containing its own `index.html` is copied to
  the output verbatim — no image transcoding, no SPA injection — so you can drop a
  pre-built site (a game, a bespoke page) inside your moss site. Override detection
  with `[build].passthrough` in config (use a leading `!` to exclude).

- **Source-mapped previews** — Every shortcode block, breadcrumb, series-nav, and
  auto-injected article H1 now carries a `data-source-*` attribute. Clicking
  preview chrome in the editor jumps the cursor back to the line that produced it.

- **Live subscribe form in preview** — The newsletter subscribe form now renders
  fully styled in preview with a local success animation and hint when you submit,
  instead of appearing grayed out. Submitting in preview never sends a real request
  or fires confirmation emails.

- **Smoother launcher-to-editor transition** — Opening a folder from the launcher
  now grows the launcher window into the editor in place instead of swapping to a
  separate window, and the launcher, preview, and folder picker open centered on
  screen instead of jumping to the upper-left after a resize.

- **Smarter file-tree behavior** — When you delete the file you're editing, the
  editor falls back to the parent folder instead of going blank.

- **Settings polish** — Sites deployed via moss-host (with a `site_id`) hide the
  Buttondown api-key section in settings (the seta subscribe form takes over).
  Sites without a site_id keep the Buttondown configuration as before.

### Fixed

- Wikilink fragments with section headings (`[[Page#Heading]]`) are now slugged to
  match the rendered heading id. Section links never worked before for non-ASCII
  or multi-word headings.
- The hero overlay text on mobile no longer crops wide images on both sides — text
  flows below the image at its natural width.
- Heading anchor `#` symbols are excluded from text selection; clicking the
  permalink no longer drags-selects the heading text.
- The folder-embed `more:` frontmatter flag was removed — a "More" link now
  appears automatically on truncation.
- Heading margins respect Ma 間 rhythm: H1/H2/H3 use level-specific top/bottom
  spacing so headings gravitate visually toward the content below them.
- Subscribe form gating switched from `deploy_method` to `site_id`. Sites with
  a site_id but absent or stale `deploy_method` (older moss versions, or sites
  with custom workflows) now get the seta form correctly.
- File watcher refreshes the in-memory build hash store on rebuilds instead of
  re-reading the stale `hashes.json` from disk.
- Files with image extensions but non-image content (e.g. text saved as `.png`)
  are now skipped during compression instead of corrupting the pipeline.
- PNG images with transparency are flattened onto white before WebP encoding, so
  transparent regions no longer turn black in the published output.
- The frontmatter asset chip thumbnail is vertically centered and the chip uses a
  two-box layout so the overflow menu button is never clipped; thumbnails preserve
  transparency.
- Breadcrumb segments no longer truncate to an ellipsis a fraction of a pixel early
  on wide panels.
- Editor asset autocomplete no longer suggests files inside `.moss/` or other
  hidden directories.
- Heading anchor spacing and touch target visibility improved on mobile.
- Children-list links no longer inherit article link underlines.
- Live preview no longer crashes on a single-character frontmatter `title:` value.
- The editor keeps its undo history when a file is reloaded from disk (e.g. after
  an external edit), so Cmd+Z still works across reloads.
- Publishing skips macOS Finder aliases that can't be resolved instead of copying
  the raw alias blob into your site.
- Diagnostic logs sent via Send Logs are quieter and more useful — repetitive
  coherence-check noise is collapsed and deploy events are marked.


## [0.7.2] - 2026-05-31

### New

- **Heading permalink anchors** — Every heading in your published site now has a `#`
  anchor link. Hover to reveal it; click to copy the URL to clipboard.

- **Wikilink autocomplete with headings** — The `[[` autocomplete now suggests page
  headings alongside pages and assets. Type `[[Page#` to filter sections within a page.

- **Deploy any static site with moss** — `moss deploy --prebuilt=<dir>` publishes an
  externally-built site (Next.js, Quire, etc.) through your moss domain. moss handles
  hosting, custom domains, and CDN — you bring the output folder.

- **Unified folder listing** — Frontmatter `children:` and embedded `![[/folder/]]`
  now go through one renderer. Sorting, styling, and card density are consistent
  whether you configure them in frontmatter or via an embed.

- **Optimistic file operations** — Deleting or duplicating a file in the tree updates
  immediately without waiting for a rebuild confirmation.

### Fixed

- Nav width now tracks `content_width: wide` and `content_width: full` correctly.
  Previously it stayed at the default width regardless of the setting.
- Live preview no longer crashes when hovering over a wikilink to an image that
  hasn't been resolved yet.
- Multi-line linked-card delimiters (`:::grid`, `:::cards`) are now hidden in live
  preview, matching how they look in the published site.
- Heading anchors are suppressed on hero overlay headings, where they would have
  overlapped the cover image.
- Wikilink autocomplete no longer triggers inside code blocks; `]]` closes
  automatically on accept.


## [0.7.1] - 2026-05-31

### New

- **`moss` CLI on PATH** — Install the `moss` command system-wide from the tray menu.
  Once installed, use `moss compile`, `moss preview`, and `moss deploy` from any terminal
  without pointing at the app bundle.

- **Grid card descriptions** — Frontmatter `description:` now appears below the title
  in `{{grid}}` cards, giving readers a summary without opening the page.

- **Page titles never pulled from body H1** — moss now follows Obsidian's convention:
  the page title always comes from the filename or `title:` frontmatter, never from the
  first heading in the document body.

- **Adaptive file tree columns** — The file tree breadcrumb and indent columns now
  resize together based on your actual folder depth, so deep hierarchies stay readable
  without wasting space on shallow ones.

- **Save status moves to titlebar** — The save indicator now lives in the window titlebar
  rather than the editor chip bar. It only appears on failure — successful saves are silent.

- **Flush save on quit** — Closing or quitting moss now waits for any in-flight editor
  save to complete before the app exits, so unsaved changes are never lost.

### Fixed

- Launcher now remembers recently opened folders across sessions.
- Description text on dominant-color grid cards is now white for legibility.
- Summary and year-group card titles were missing their hover accent color.
- Plugin tasks were crashing on every run due to a wire type mismatch in task IDs.


## [0.7.0] - 2026-05-30

### New

- **Silent auto-save** — The editor now saves automatically as you write. There's no
  save button and no success notification — the indicator only appears if a save fails.

- **File tree overhaul** — The file tree is fully rebuilt with keyboard navigation,
  multi-select (Shift+click, Cmd+click), drag-and-drop between folders, OS drag-in
  from Finder, drag-out to external apps, and batch delete/move. Chevron and filename
  are now separate hit targets so expanding a folder doesn't also select it.

- **GFM tables in live preview** — Markdown tables now render as styled HTML in the
  editor preview, matching what your published site shows.

- **Wikilink base survives rename** — If you rename a file, any `[[wikilink]]` or
  asset reference in the editor that pointed to it updates its base path automatically.

- **Folder page empty state** — When you open a folder that has no index page yet,
  the editor shows a "Create page" prompt instead of a blank preview.

- **Onboarding launcher** — A new launcher window appears when no recent folders are
  available, with animated background and a single "Open folder" CTA.

- **Bundled blog and portfolio templates** — New site creation includes starter
  templates for blog and portfolio layouts.

- **`moss edit <path>`** — Open a specific file in the moss editor directly from the
  command line, scriptable from other tools.

- **Summary layout auto-detection** — Folder indexes with no dated children
  automatically switch to summary card layout.

### Fixed

- Preview navigation (SmartDiff) now tracks the page actually shown, not the last
  entry in history — fixes stale preview after clicking between pages quickly.
- Folder index URLs now resolve correctly in the editor link panel.
- `moss preview --watch` flag was silently ignored; it now works.
- Plugins failed to appear after first install without restarting the app.
- Grid folder cards were sorted by URL path instead of date.
- Web importer now handles image URLs that contain parentheses.
- `external_url` frontmatter now warns if the value isn't a valid http(s) URL.
- Hero and Gallery shortcode image URLs now resolve against the content graph
  rather than the filesystem path.
- correct ops_for doc-comment — production executes mount_preview directly
- moss-claude.sh auto-runs pnpm install in a fresh worktree
- preview follows breadcrumb/tree rename — wait on FileChanged not BuildComplete
- preview follows breadcrumb/tree rename — wait on FileChanged not BuildComplete
- restore @tauri-apps/plugin-dialog + grant dialog:allow-open
- unify rename-path math; fix root-level file rename (leading slash)
- inline folder-note pair as flex row; update grid-based tests to --ft-depth contract
- align bc seg inset to --ft-base (kill 4px spine shear); restore 1px row gap
- heading rename must pass absolute paths to rename_entry
- address pre-merge review (flash guard, listener signal, docs)
- render nested markup + inline images in CM6 live preview
- mount fresh preview into persistent shell, never destroy main
- deterministic listener cleanup for inline-URL card
- one-shot auto-open latch per opened folder
- load empty-home artifact instead of empty-state overlay
- scope ambient hairline to action-panel tasks; kill idle "Idle" tooltip
- drop left-click handler so clicking the icon just drops the menu
- sync — disable actions/checkout extraheader (matches feat/open-source-pipeline)
- make onboarding T6/T9 tests typecheck-clean
- hide animated blueprint-grid canvas in folder-mode-empty snapshot
- round-3 nit — accurate Reshow-race docstring
- round-2 review feedback — panic safety + restructure
- round-1 review feedback — gate, post_show, helpers
- drop quit-on-close so closing doesn't kill the app
- stub resolveUrlForFile with a Result in editor-external-update
- ESM-safe __dirname resolution in e2e helpers
- register moss-recent vocabulary in COMPONENTS
- work around Tauri 2.10 PathResolver init-order panic
- scrape-progress payload pages_scraped is string per bindings, parse with Number()
- use Tauri emit_to for cross-webview drill-down (CustomEvent doesn't cross webviews)
- debug_assert single-block reparse to harden block_meta invariant
- split file-tree DOM into bc-strip + nav-body siblings
- subgrid breadcrumb strip; drop sticky + tree-grid container
- TaskHandle methods no-op when Tauri unavailable
- .nav-grid 2-row grid; .nav-body subgrid w/ unconditional overflow
- clean up on tone escalation (inline -> awaiting, etc.)
- coordinate slot.display between Narrator and Awaiting
- add data-inline-task-anchor="save" for T7's Inline badges
- mount Inline + toast subscriber in editor-main.ts (action-panel webview)
- exclude the app's preview e2e tests from vitest collection (T2 follow-up)
- large card spans full row width per spec mockup
- gate tasks_dev behind cfg(debug_assertions) to prevent release leak
- restore ActivationPolicy on auto-open failure path
- cover Shortcode::Recent in dispatch_wikilink_embeds
- align icon-armed default with publish gate (round-3 convergence)
- dispatch_wikilink_embeds descends into Grid cells + Hero overlay
- convergence round-2 — articleScope wire + icon re-derive + phantom analytics
- exclude breadcrumb segs from selection visual state
- scrollEditorToLine(1) sets scrollTop=0
- scrollToSourceLine(1) goes to scrollTop=0
- preview reports line 1 when at literal top
- wire openSendModal into publish flow + finish lang→scope rename
- convergent Tier-A review fixes for Task 5.7
- audience line includes "confirmed" per spec
- gate icon-state override on user touch (Task 5.4)
- address P2 caveats from architecture + code review
- PR3.5 — classify wikilink-image alt to match production
- v2 amendment — keep Stage 1 callouts.rs until PR7a flips production
- drop dead _primary_lang param + comment/test polish
- tighten stale comment + document parse_inline_event scope gap
- PR0.6 — preserve inline content in tight-list items
- PR1 v2 — use MarkdownInline for DefaultHooks::render_image
- review feedback for dual-session-ports
- restore figure.image wrap for matters' sanitizer
- close native gap so hairline is the only visible seam
- wire-domain conversions for cross-webview boundaries
- close Stage 2 dispatch coverage gaps (list-item Tag::Image, format_img_tag)
- remove dead || true guard around setDropHighlight(null)
- add aria-posinset and aria-setsize to tree-body rows
- first row keyboard-reachable when no selection (initial focus)
- add aria-label to tree container (WAI-ARIA)
- updateTabIndex moves DOM focus + scrollIntoView for SR users
- replace in-place override mutations with functional rebuild
- move_one same-dir check uses canonical paths
- add project-root containment to import_files_to_dir (security)
- extract commitRename helper; preserve EntryId across in-app renames
- normalize source-domain wire paths to absolute before registry route
- layered Esc — clear selection first, collapse tree on second press
- fix TypeScript strict-mode errors in keyboard integration tests + editor-main
- sniff format by content, not extension
- port multi-select to Overrides model + unmount cleanup
- add wireDragOut to home file row (arch review #2)
- preserve toggle anchor on deselect; reconcile falls back to survivor
- omit Rename from project-root context menu


## [0.6.7] - 2026-05-26

### Added
- drag commits expansion via Overrides (bug #1, mode b)
- add nextExpandableFolder for drag-past-top reveal
- ImageContext::HeroBare for no-snapshot hero fallback
- add visibleStateV2 + effectiveNavHV2 (Overrides API)
- add toggleNodeV2 with unified Overrides
- add Overrides type and applyOverride helper
- register audio/PDF/static assets in AssetRegistry via copy_deferred_assets
- emit data-placeholder-src/poster/dims natively (regex-parity)
- fix getPreviewBaseUrl race with lazy getter in hover extension
- carry LQIP from AssetState::Pending through to Ready
- promote currentEntryId to sole source of truth
- track active entry by EntryId; swap isActive check
- swap editor-main identity comparisons to EntryId
- route through synthesize_iframe_html, retire moss-core escape valve
- build-time warning for raw <img>/<video> in markdown
- ImageContext::SiteLogo + route nav.rs through it
- ImageContext::EmailBody + route newsletter.rs through it
- ImageContext::TrackingPixel + route rss.rs through it
- route FileChangeEvent source-domain fields to EntryRegistry
- track currentEntryId alongside currentFilePath
- populate EntryRegistry during refreshTree
- add EntryRegistry module for session-scoped file identity
- asset widget with inline thumbnail + path validation
- asset hover preview + CSS seam
- cm-asset-resolver — body asset path validation
- asset resolution Tauri commands
- ChipBar + editor-main use FrontmatterStore
- save_editor_content returns mtime for echo suppression
- FrontmatterStore reactive module
- detect and warn when port 1420 is already held
- create_file writes empty files, no title: field
- monotonic heading routing — filename is the title
- Stage 2 dispatcher for moss-extension embeds
- add onBeforeDestroy callback for DOM rescue
- synthesize_image_html consumes AssetSnapshot
- synthesize_model_html implementation
- synthesize_pdf_html implementation
- synthesize_iframe_html implementation
- synthesize_video_html implementation
- synthesize_audio_html implementation
- populate source-domain fields on FileChangeEvent
- add compute_source_change_set helper
- add source-domain fields to FileChangeEvent
- Stage 1 sweep — native ![](file.X) routes by extension
- accept trailing {.class} attribute block
- Stage 1 emits markdown not HTML
- build AssetSnapshot + thread to moss-core resolve
- MediaAttrs gains class_names + extra_attrs passthroughs
- AssetSnapshot data contract for synthesizer
- title-attribute params grammar (moss: prefix)
- align-left/align-right pipe keyword for runaround layout
- inline ★ at end of kicker (Publisher · Year ★)
- linkblog `★` permalink mark next to external-url cards
- email checkbox in publish flow + two-phase progress UI
- email icon hover tooltip with current audience
- send-mode section (all / lang / test)
- subscribers section with table + filter + edit-lang
- Tauri commands for subscriber + send operations
- migrate legacy .moss/data/subscribers.csv path on first open
- sync orchestration with rejection + partial-import surfacing
- EmailSendMode config + audience resolver
- EmailClient using existing MossSetaClient + JSON helpers
- unified storage module — outbox + subscribers + sent
- types module — Subscriber, OutboxOp, ArticleSend, SentRecord
- pipe `publisher:` frontmatter into card kicker slot
- emit external_url + cover in imported article frontmatter
- route external_url pages through linkblog semantics
- replace check badge with circle/dot status badges
- moss import CLI + Clipper-quality article extractor
- add Resolved<T> wrapper with origin tracking
- register image variants + serve LQIP placeholders
- reject absolute symlink/alias targets

### Fixed
- clean up drag-session state on pointer interrupt + ancestor guard
- prune overrides for deleted paths after refresh
- drag bounds include manual override rows
- drag preserves manual expansions (bug #2)
- ChipBar asset widget uses lazy preview-URL getter
- keep current breadcrumb seg readable via min-width: max-content
- skip thumbnail when preview baseUrl is undefined
- render after rename success; don't depend on watcher echo
- restore ModelViewer camera-controls/auto-rotate defaults
- drop <img> → <figure class=image> wrap
- emit canonical ![alt](src) markdown not raw <img>
- emit canonical ![alt](src) markdown not raw <img>
- emit canonical ![alt](src) markdown not raw <img>
- suppress legitimate-gap drift warnings
- asset preview review fixes
- asset resolver searches asset dirs for wikilink-style basenames
- FrontmatterStore correctness fixes from review
- heading text is always filename (full monotonic)
- rescue #editor-heading before CmEditor.destroy()
- full-width breadcrumb divider; restack so tree scrolls behind it
- floor active breadcrumb columns to keep them readable
- preserve iframe HTML for direct (non-pipeline) callers
- preserve editor/preview context on source-stable URL changes
- delineate file-tree breadcrumb as sticky header
- match mobile-collapse specificity to default rule
- decouple title and star hover on preview cards
- address PR-2 review — numeric mtime + drop dead event
- deferred reload on dirty→clean to stop silent clobber
- rename MockFormRenderer → MockChipBar in editor:file-renamed test
- double-click rename, mid-edit input survival, post-rename home jump
- keep linkblog kicker inside card, ★ inline at its end
- finish channel-policy rework — delete cache, add provider input, centralize warnings
- close TOCTOU bind window + physically wire health marker
- channel policy — fresh fetch, no-provider warning, tab dot
- dual-loopback bind + /__moss_health/ marker for reuse-detection
- row-gap > line-height so text cells don't merge across rows
- wire-format alignment with seta + remove legacy CSV path
- always-write WebP for png/jpg/jpeg + combined "{publisher} · {year}" kicker
- break stage↔site hardlinks to recover from iCloud 0-byte stubs
- scope card surface/radius/overflow to grid-shape only
- drop stale moss-summary-layout wrapper class
- thread media_lookup through to resolved card emission
- emit meta-before-title to honor kicker-position spec
- scope shape-agnostic .moss-card rules to bare selector
- emit data-layout=\"minimal\" for year-grouped children
- match <a>-tag link cells in process_folder_links_in_grids
- regenerate flatten-* fixtures with relative meta URLs
- rework flatten-no-year-group fixture to take the flatten path
- re-resolve sort axis on flattened scope via helper
- preserve explicit children_group across non-Date sort axis
- unify partial/full branches; preserve moss-grid wrapper
- emit relative meta URLs when site URL is not deployed
- emit manifest registration on fingerprint-skip; review fixes
- preserve registration on fingerprint-skip; gate AssetReady on canonical link
- re-detect local iframe after folder-embed marker resolution
- force full-rebuild refresh emit when output dir is missing
- lowercase dir segments of relative symlink/alias targets
- gate webp_variant on cached encoded output
- mem::take sources payload; drop EmitMessage Clone; pin seal invariant
- propagate sources cache through coordinator (closes followup #2)


## [0.6.6] - 2026-05-18

### Added
- auto-iframe folder/ embeds with source index.html
- wire data-width on embed wrappers (P9 follow-up)
- register new vocabulary from listing-sort feature
- wire data-width on wikilink-synthesized images (P9 follow-up)
- wire data-width attribute on hero/gallery/grid (Phase 1 follow-up to P9)
- warn on pre-v1 class vocabulary in user themes (Phase 1 PR-1d)
- collapse buttons, grid-card kinds, image aspects (Phase 1 PR-1c.4-6)
- collapse embeds to .moss-embed[data-type] (Phase 1 PR-1c.3)
- collapse callouts to .callout[data-type] (Phase 1 PR-1c.2)
- collapse cards vocabulary (Phase 1 PR-1c.1)
- wrap default CSS in @layer cascade and stamp html version (Phase 1 PR-1b)
- write .moss/contract.json on every build (Phase 2)
- moss agents init - scaffold .moss/AGENTS.md (Phase 2)
- stage v1 vocabulary in COMPONENTS (Phase 1 PR-1a)
- moss describe - JSON + human output of moss contract (Phase 2)
- generate reference.md from COMPONENTS + tokens (Phase 0b Task 4)
- seed COMPONENTS with current emitted vocabulary (Phase 0b Task 2)
- canonical agents.md worldview for AI agents (Phase 2)
- add COMPONENTS const table for HTML contract (Phase 0b Task 1)
- render folder-list markers via shared listing pipeline
- emit folder-list marker for ![[/folder/|params]]
- drive chrome from resolved_sort.series_default
- emit container wrapper + data-list-axis attributes
- auto-fill + container queries; per-axis card density
- folder count subtitle when no description (non-date only)
- meta slot becomes sort-driven; migrate call sites
- drive listings through resolved_sort
- populate resolved_sort on every folder index
- ParsedDocument carries sort + resolved_sort; impls SortableDoc
- normalize legacy series:[list] at deserialize
- add sort:; move order: alias from series:
- sort_by_resolved dispatch
- resolve_folder_sort inference cascade
- resolve_folder_sort inference cascade
- SortField + SortAxis + ResolvedSort
- SortField + SortAxis + ResolvedSort
- add generate-contract-docs dev-bin (Phase 0a)
- add format_root_block formatter for tokens.json (Phase 0a)
- add contract::tokens loader for W3C Design Tokens (Phase 0a)
- add tokens.json — declarative source for CSS public-API tokens (Phase 0a)
- tokenizeDividerLine accepts +++ and ---
- async shortcode scanner plugin via Tauri IPC
- expose scan_shortcodes Tauri command
- editor_scan skips fenced code blocks
- editor_scan recognizes +++ and --- grid dividers
- editor_scan finds top-level shortcode block fences
- scaffold editor_scan position-aware shortcode scanner
- Step 8 — synthesizer owns figure wrapper for standalone images
- retire first_body_image regex (Step 5 of structural-html-emission)
- post-Step-7 follow-ups (cloud-storage, timeout UX, e2e tests)
- route colophon cover through image synthesizer
- retire wrap_img_in_picture (Step 7 of structural-html-emission)
- route gallery thumbnails through synthesizer
- cascade homepage hero into OG image and description
- wire production callers through render_cover_html manifest
- scaffold media_lookup + eager params on render_cover_html
- route link-preview favicon through structural synthesizer
- route :::hero image through structural synthesizer
- route markdown Tag::Image through structural synthesizer
- visual polish — band centering, kicker styling, vertical mode
- format article count as CJK numerals in vertical CJK mode
- add optional kicker slot to FolderCardProps + ChildItemProps
- embed Inter font for deterministic rasterization
- resolve_cover_chain returns typed CoverRef end-to-end
- fallible from_source + typed for_* constructors
- emit absolute og:image and twitter:image URLs
- plumb resolved SiteUrl through HTML generation
- accept --site-url override for build-time host injection
- resolve_site_url walks CLI → env → state.toml → localhost
- introduce SiteUrl type with parse, from_host, to_absolute, host

### Fixed
- make canonical-link failure fatal; document load-bearing carry-forward
- drop intermediate hashes.json write; sync seal+persist
- mark-and-sweep prune untouched carry-forward at seal
- never register a .webp variant that did not land on disk
- apply pretty-URL adjustment to iframe src
- right-align form-only auto-injected footer via data-moss-shape
- slugify folder_id for url_path lookups
- await background handle in headless builds with exits_after_build
- hoist pointer-events:none on cover video to shared rule
- scope list-layout card overrides to data-layout="list"
- repair frontend CSS tests broken by v1 contract refactor
- make nextStage monotonic — unstuck "Generating pages… (N / N)"
- flip Open-Q1 entries to Status::Emerging (Phase 0b review fix)
- remove em-dashes from user-facing descriptions
- restore internal tokens that were inadvertently deleted in Phase 0a Task 4
- add error-path tests + drop unused import (Task 2 review fixes)
- fold service accepts hyphenated shortcode names
- scanner tolerates undefined/partial invoke results
- EditorRange uses u32 so TS binding is number not string
- editor_scan accepts hyphens in shortcode names
- seed atomic in bridge_to_atomic to eliminate cancel race
- address arch review findings (DRY wrap_in_figure, detector helper, CSS comment)
- handle resolve-phase raw-HTML media in figure helper
- strip resolver sentinels at body_cover_path capture (arch review)
- address pre-merge review findings (warning UI surface, doc, names)
- same off-by-one in video task counter
- off-by-one in image counter + surface server-start failure
- apply task-completed counters; surface server-start failure
- persist + reuse dir_overrides for colophon synthesizer lookup
- top-align grid card text within the band
- bound per-notebook I/O with a 30s timeout
- let grid card band grow with description text
- wire child_summary covers through synthesizer manifest
- suppress LQIP style when extra_attrs carries style=
- register ImageOutputs/ImageVariants into wire manifest
- address impl-review findings on structural-html-emission branch
- align <picture>-wrapped images in single-image paragraphs
- update test selectors to bare [data-typesetting] form
- rename inner head wrapper to .moss-card-list-head
- skip moss-folder-title H1 on translation-home pages
- remove footer hint bar; defer selection-toolbar layout reads
- update iCloud pre-warm critical list for /_moss/ namespace
- update hardcoded /js/ paths to /_moss/js/ namespace
- drop dead dir_overrides param + field
- clarify allow comment on body-link format!
- trim double-blank + bind url once in test
- code review followups for Phase 5
- correct doc tense, add empty-input test, localhost note
- load system fonts so title and site name actually render


## [0.6.5] - 2026-05-12

### Added
- migrate non-normalized hashes.json keys on load
- add typed OutputPath newtype enforcing slug normalization
- migrate non-normalized hashes.json keys on load
- add typed OutputPath newtype enforcing slug normalization
- debug-assert catches missed source_to_output registration
- prepend folder-title h1 when folder index has no cover
- emit semantic h1 via folder_title helper
- add folder_title helper
- promote series-nav to sibling of <article> so the comment toggle hugs its divider
- breadcrumb extension hiding, flex layout, no horizontal overflow
- five-zone tree sort with publish-date and folder recency
- add read_frontmatter_only helper for tree construction
- DateSource enum, resolve_publish_date helper, TreeNode publish_date fields
- add date_from_filename_prefix primitive
- add date_from_frontmatter primitive
- mirror divider gap above toggle, drop "0" prefix at zero count
- drain pending_renames + suppress shadowed deleted_paths
- push old/new pair to pending_renames after fs::rename succeeds
- add pending_renames queue to RebuildState
- bump summary-card type ladder to 1.125 / 1 / 0.875rem
- dual-mode heading commit routed by HeadingSource
- FormRenderer.setFieldValue (empty-preserving)
- pipeline + editor backend through compute()
- unify children/sidebar feed family with location + limit
- drop heading: frontmatter field
- consolidate title resolution + body-based hero detection
- folder cards consume scan-cached dominant color
- auto-inject Buttondown form on self-hosted with api_key
- default order — links above auto-injected subscribe form
- tab visibility tracks section registration
- default-hidden tabs + setAvailable API
- emit <link rel=alternate hreflang> in <head>
- add build_hreflang_link_tags helper
- Pandoc-style implicit figures + uniform empty-alt guard
- deprecation warnings + stale comment cleanup
- add thumb-swap.js for missing-thumbnail fallback
- ship pass + restore for_deferred dual-arg + module docs
- BackgroundHandle materialization barrier
- ManifestCoordinator + EmitMessage + BuildContext channel form
- BuildContext emit handle (render-phase forms)
- PendingManifest/SealedManifest typestate
- complete Step 2c — delete :::toc, rename shortcode.rs
- port :::grid to typed AST (Step 2b)
- port :::hero to typed AST (Step 2 Hero)
- rename type alias PayloadFor → MossEventOf
- add onMossEvent helper for typed dispatch
- derive Clone on MossEvent + drop noise comment
- add typed MossEvent bus + wrapper
- migrate :::subscribe to attribute-based config (Task F)
- pure-CSS regions and unknown-name fallback (Tasks D + E)
- multi-line attribute blocks in shortcode opener
- +++ cell divider helper for unified shortcode grammar
- attribute-block parser for unified shortcode grammar
- watch channel + set_progress for menu-bar consumers
- plumb cancel flag into execute_generate_plugin (follow-up)
- wire bridge_call for *ConversionState cancellation
- cancel asset copy on window close
- close window immediately, drain JoinSet in background
- construct FolderSession per open folder, drain on switch
- add FolderSession with cancel token + JoinSet
- add TaskSupervisor with typed Detached metadata

### Fixed
- lowercase-only dir normalization + moss-host CLI deploy bypass
- address progress panel review feedback
- preserve filename + jupyter passthrough; filter dotfiles; drop em-dash
- skip dot-prefixed files in asset copy phase
- asset link normalization + actionable deploy error
- asset link normalization + actionable deploy error
- apply code/arch review feedback
- pass entityId on embed uploads, mirror cover-upload reorder
- scope comments override so series-nav→footer keeps 80px gap
- surface error toast on catastrophic plugin failure
- drop em-dash from search_domains error toast
- add breathing room above footer divider (80px)
- align Buttondown detection with newsletter send routing
- tighten unified-grid invariant per code+arch review
- publish click no-ops on article when email channel has no audience
- drop redundant breadcrumb separator glyph
- restore unified breadcrumb+tree grid for column alignment
- byte-safe date parsing, no panic on non-ASCII filenames
- align series-nav divider with footer divider via ::before pseudo
- mobile edge-alignment without forced wrap (v3)
- folder-h1 sources from doc.title to match dedup source
- address review feedback on mobile edge-alignment
- index-page dedup so folder-title h1 doesn't duplicate body h1
- edge-align nav and subscribe form below 32rem
- sort children by date before take(n) on body listings
- restore selection→quote→comment float-shell flow
- clear source_to_output on PendingManifest::new + unify mutex-poison recovery
- preserve `?query` and `#fragment` in iframe src=
- bump comment section margin-top selector specificity
- persist source→output mapping in manifest, drop heuristic guessing
- resolve hints to output paths via manifest, not extension swap
- root self-named home file detection (regression)
- collapse comment toggle flush above footer divider
- cover picture-wrapped images in figure margin reset
- address reviewer findings
- address review feedback on feed consolidation
- tighten figure-caption spacing, switch to child combinator
- video covers get dominant color via .thumb.jpg
- badge corner-positioning works for all callers
- slugify asset URL directory segments; footer breathing room
- also slugify Phase 2 cascade prefix; tighten tests + docs
- slugify folder segments in URL paths
- restore divider + left alignment when flex-shape rule activates
- generation counter prevents stale-apply on rapid folder switch
- tighten ApplyOpts types to match production callers
- one runProjectOpenHooks call per folder lifecycle
- make setAvailable a true no-op when visibility unchanged
- always unlink orphan *.placeholder.svg from output dir
- center loader by overriding object-position on placeholder swap
- self-heal fingerprint skip when canonical outputs are missing
- atomic link_to via temp+rename; sweep stale .tmp siblings
- loosen figcaption margin to space-sm for adequate visual separation
- tighten figure caption pairing, restore section-h1 top margin
- purge stale opt-out narrative + add integration tests
- empty alt for `![[file]]` no-alias; drop v2→v3 opt-out
- width-based chip truncation + promote-from-more-menu
- eager migration + CSS scope + test coverage
- include `_*` files and percent-encode wikilink asset URLs
- recurse into CssRegion + Unknown bodies for nested fenced divs
- drop Option wrapper in a variant A test call (post-rebase)
- defer stale-file cleanup past seal
- tighten copy_deferred_assets tx parameter to non-Option; clean up stale blocking_insert! comment refs
- folder_session.rs:33 stale doc reference (post-B rename)
- restore spinner UX in thumb-swap; clarify Pattern A/E comment
- unit test + accurate comments for register_with_hash mode-prefix preservation
- remove SVG placeholder generation (Pattern E)
- rename legacy MossEvent interface; update orchestrator doc comments
- delete orphan window-resized listener and dead test mock
- persist SealedManifest after each build (closes B1 from review)
- use spawn_blocking for image/video dispatch (post-Task 8)
- use xxHash3 in PendingManifest::register for byte-identical manifests
- apply Step 2a reviewer feedback (3 blockers + cleanup)
- shutdown prior session if reg.insert returns a replacement
- review fixups (DetachedScope on panic, dock icon when detached, runtime consistency, doc comments)
- align breadcrumb with traffic lights, match preview titlebar height


## [0.6.4] - 2026-05-02

### Added
- drive heading element from compute_heading_state
- compute heading state in Rust as single source of truth
- verbatim authored surface — strip slot chrome
- preserve filename case verbatim, mirror Rust pipeline
- preserve filename case verbatim, drop per-word title-casing
- strip ASCII punctuation, collapse hyphens, trim per segment
- heading element bound to filename, rename + breadcrumb trim coupled to heading: bool
- dblclick folder rows to rename
- drop .md from tree filenames, dim suffix for other types
- add pinned heading element above CM6
- thicken divider hairline 1px → 2px
- auto-H1 uses filename, gated on heading: false (not title="")
- add heading: Option<bool> frontmatter field
- rewrite title cascade as strict contract
- add dedup_leading_h1 helper
- add has_h1_in_hero helper
- wire cover resolver and favicon rasterizer into pipeline
- move date row + reading prefs below the title block
- inject site meta defaults into bundled SPA index.html
- generate auto OG card per page when no frontmatter cover
- wire canonical link and twitter card tags into templates
- auto-inject article H1 from title or filename
- canonical URL helper enforcing www-prefix for purchased domains
- og:locale, og:image dimensions, twitter card tags
- add inject_article_title_h1 helper
- rasterize favicon to PNG (16/32/180), letter-mark fallback
- auto-generated OG card via resvg (1200x630, content-hashed)
- cover-image fallback chain (frontmatter → body → card)
- emit mode-tagged manifest entries + upload symlinks
- resolve macOS Finder Aliases as URL aliases
- resolve macOS Bookmark alias files via CoreFoundation
- detect macOS Bookmark Data alias files by magic
- clean up stale symlinks between builds
- preserve symlinks during asset copy
- scaffold symlink preservation module
- default 16/9 aspect-ratio for html iframe embeds
- guard against author-written moss-newtab: literal
- asset links open in new tab
- synchronously prewarm link-meta before render in CLI mode
- redesign bare-URL link preview, scope global img rule
- inherit doc language from ancestor lang folder
- wire frontend panel + Tauri commands
- user-note dialog + build provenance + retention bumps
- client-side state machine for deployment setup tracking
- expand file-tree context menus + fix breadcrumb right-click
- surface ticket id + Error.name preservation test
- structured payment warns + console+uncaught bridge
- v1 to v2 migration promotes per-service sections to [services.<kind>]
- add Delete and Reveal to file-tree context menus
- introduce PageKind { Article, Folder, Asset }
- route [text](target) links through ContentGraph
- fake scrollbar below titlebar clearance zone

### Fixed
- move generate-bindings outside src/bin/ to dodge Tauri disk scan
- auto-inject moss-hosted subscribe form only when no footer.md
- comments require explicit opt-in on every host
- dblclick on breadcrumb segs starts inline rename
- address review — race guard, focus guard, error log, more tests
- always show current file in breadcrumb
- render at default body font-size
- align divider with body text on all viewports
- align divider with body content extent (not article outer box)
- skip pageview beacon while serving preview
- move font-size to children — fixes ch-unit max-width shrink
- tighten default chrome — smaller, closer to divider, left-aligned
- restore default chrome (divider + muted) on footer.container
- emit subscribe landing pages for all moss-deployed sites
- is_close_fence panics on multi-byte UTF-8 lines
- sweep unresolved href prefixes from shortcode-emitted HTML
- apply P1 findings from final review round
- hydration + button-state CSS lost track of moss-subscribe-form rename
- honor [services.comments] enabled = false
- close listen-during-stop race + parity polish
- derive deployment tab dot from live setup snapshot
- apply review feedback for change-card swap
- don't flash "Processing..." on submit while swapping card
- apply followup-PR review feedback
- hrefs/title-h1 in draft + titlebar strip painted
- heading polish — no hover/focus chrome; show file in expanded tree
- heading sits above CM6 content (flex-direction column)
- apply code/arch review feedback
- heading scrolls with markdown body (re-parent into cm-scroller)
- syndicate strictly post-deploy + path/heartbeat/titlebar fixes
- heading resolves index→parent-folder; remove dead cascade entry
- preserve body-H1 → title fallback for index pages
- force no-drag on nav pill descendants
- gate generate-bindings bin behind dev-tools feature
- emit <video src=> so .mov→.mp4 rewriter matches
- inject title above buried section H1s; tighten date spacing
- inject favicon link into bundled SPA <head>
- keep frontmatter chips in sync with the .md file
- skip empty meta tags; document no-head SPA passthrough
- walk scan limit to char boundary in inject_shell_frame_class
- regression tests + twitter alt for auto OG card
- gate injection on raw <h1 presence, not extract_h1_only
- make generate-bindings compile in release mode
- skip og:locale when locale is blank; doc twitter alt fallback
- guard og_card against long titles and bad color input
- make generate-bindings compile in release mode
- sort grid-style child cards by url_path when not pre-sorted
- tied weights fall through to alphabetical for cross-platform determinism
- second round of CI fixes for v0.6.4
- CI failures on v0.6.4 release PR
- final review fixes (SAFETY comments, non-macOS alias warn)
- address initial review I1+I2 (live_symlinks invariant, sync_dir partial-failure)
- preserve symlinks through stage→site sync
- detect local iframes with query strings or fragments
- address review of CLI link-meta prewarm
- make non-page-map asset hrefs root-aware
- add 1px border to .link-preview for dark-mode legibility
- address review of 021f09e8b
- promote translationKey:home to folder index
- preserve query string through resolve_link
- preserve query string in markdown link resolution
- address review findings on link-preview redesign
- trim archeology comment after dual-walk removal
- media files in assets/ folders reach variant pipeline
- widen detect_project_lang sample size from 5 to 20
- emit `<html lang>` per page, not site default
- thread site_lang through build pipeline
- eliminate 48px chrome-clearance flash on iframe load
- backfill first_checking_at on resume for legacy state.toml
- prefer extension-matching candidates in resolve_path tiebreaker
- R4 review fixes — recheck Noop debounce, defensive bounds
- no em-dash in user-facing cert copy; clear streak on recheck
- replace --moss-chrome-top var probe with class toggle
- file-tree scrollbar only on overflow + match breadcrumb spacing
- tighten pi16 assertions, expand PII denylist
- respect chrome-top safe area in mobile header padding
- call elements.submit() before stripe.confirmPayment()
- suppress Metadata(Any) events on directories to break iCloud rebuild loop
- restore top clearance under floating titlebar via opt-in CSS var
- add Debug+PartialEq to VideoConversionOutcome, update pipeline singleflight test
- restore test-build by using crate:: paths in relocated asset tests
- collection card cover owns geometry, children fill absolutely
- address code-review findings on file-tree delete
- update sync test to use skip_schema field name
- filter children listings by PageKind
- recognize nested callouts
- render inline markdown in first paragraph; close divs at column 0
- parse ![](path) markdown image syntax inside :::gallery
- grant CodeQL actions:read for telemetry API


## [0.6.3] - 2026-04-23

### Added
- post-nav scroll re-assertion for editor-driven navigations
- identity validation for editor→preview scroll-sync
- identity validation for preview→editor scroll-sync
- show blueprint grid pre-IPC and wire stage transitions
- include url in moss-scroll-position messages
- stage-aware progress label with scan/materialize/compile phases
- always emit navigate-preview on file select; fall back to / for 404 recovery
- add progress-panel stage state machine
- wire echo token for editor-driven preview navigation
- add PreviewStage field to state machine
- echo suppression token for editor-driven navigations
- emit scan-progress and scan-complete events
- add activePage canonical state to NavigationManager
- add ScanProgress and ScanComplete event payloads
- gate Modify events on source-content change
- add should_rebuild_for_paths gate over hashes.json
- add source_metadata_matches with mtime+size fast path
- add SiteHashes::source_metadata_for accessor
- separate installed/enabled/syndicated storage; migrate hooks.syndicate to [channels.*]
- versioned config migration module with v0 to v1 (hooks.syndicate to channels)

### Fixed
- preserve notebook hashes from carried-forward stale prune
- address review — move reset into function, add TODO markers
- isolate notebook cancellation from video cancel flag
- clear pendingEcho on no-op navigateToPage to prevent stale-echo misclassification
- bidirectional identity hardening — pathname comparison + sourceFile null-window drop
- prevent double scroll on editor-driven same-URL navigation
- clear stage on compile error so 'Opening folder…' doesn't stick
- reset .site-logo vertical margins
- route raw-TOML writers through migration path
- address review — TODO markers + negative test assertions
- preserve notebook outputs from stale cleanup
- per-page toggle is in-memory only; isSyndicatedTo accepts email:<date>
- label cloud downloads with actual provider, not always iCloud
- remove horizontal drift, add revert-to-idle
- absolutely center nav pill on the preview midpoint
- replace lang-equality filter on home_children with language-tree scoping
- release.yml detects stale tag pointing at wrong SHA (P1-10)


## [0.6.2] - 2026-04-23

### Added
- add sign_and_build helper with proptest invariant
- emit per-page progress from html_pages render loop
- update Rust register_domain to new server contract
- rebuild domain payment widget around resolveRegistrant
- ISO 3166-1 alpha-2 country list for domain widget
- emit markdown render progress through pipeline
- wire get_stored_payment_method to seta /api/payment/methods
- surface silent publish phases + skip unchanged rebuilds
- charge saved card server-side for repeat domain purchases
- charge_saved_for_domain Tauri command
- resolve subscription via /auth/whoami (PR D)
- emit default /subscribe/{confirmed,expired}/ landing pages
- detect revocation via always-on whoami reconcile (PR B)
- always register section, show re-verify on 403
- sort lookup (exact TLD) before creative suggestions
- inline AJAX + animated confirmation for moss-hosted forms
- set dropdown max-height to 360px
- pin exact match; cap AVAILABLE section at 8
- lower minQueryLength to 1
- dropdown uses NAME_SUGGEST path for creative alternatives
- propagate exactMatch through search state
- surface exact_match from NAME_SUGGEST through Tauri command
- deploy registers Detached; close handler unconditionally tears down UI
- run redirect pipeline at publish time
- add write_bytes_if_changed helper for derived state
- add .no-cards opt-out for grid folder-link conversion
- prefill registrant name and phone from last purchase
- persist selected host in pill input during purchase flow
- add compound-link pre-pass for grid cells
- put geo map and country list side-by-side
- add 'open in new window' button to immersive mode
- toggle_syndicator_hook owns rebuild; add BUILTIN_CHANNEL_TOGGLED event
- remove FeatureKey::Subscribe, email now driven by hooks.syndicate
- consume reconcile store in deployment tab; reset on project switch
- move internal-files toggle from nav to root context menu
- migrate legacy [features].subscribe via project-open hooks
- add reconcile session store with localStorage-backed cooldown
- add ReconcileOutcome + project-open coordinator; drop redundant PublicIdentity.verified
- add run_project_open_hooks sequencer for on-open side effects
- implement Change B — generalized link-cell wrap
- implement Change A — bare fenced divs
- warn on mixed multilingual structure (folder + sibling)
- fenced-div nesting via inner-more-colons arity rule
- scope nav items to current page's language tree
- wikilink resolution prefers same-language-tree candidates
- add debug/error logging to domain search controller
- restore email-gate footer link in domain dropdown from v0.6.1
- honor explicit site.lang in .moss/config.toml
- warn when style.css is at project root instead of .moss/theme/
- extract ComboSearchController, adopt domain-flow-state, section-descriptor labels
- accept .zh suffix as shorthand for .zh-hans
- default CSS for .callout-pending (dashed border, pale fill)
- lazy email reconciliation via /auth/whoami
- partition domain search into Available+Taken, sort by price, two-phase TLD search
- add pending callout type for placeholder content
- wire local-first aggregation into AnalyticsSection
- client-side aggregate + JSONL parser
- Rust events sync + Tauri command
- show search-failed row with retry on domain search errors
- consolidate 5-stack placeholders into one coming-soon note
- use alias names + full ISO-2 lookup for countries
- apply country filter to header + fade/suppress breakdowns
- render dismissible filter chip when country selected
- use renderGeoMap in place of COUNTRIES bar chart
- add CSS tokens and classes for geo map + filter chip
- restore keyboard navigation in domain dropdown
- renderGeoMap pure renderer for choropleth + list
- bucketForViews shading helper for geo map
- generate projected country paths for geo map
- Spotlight-style domain combo with inline purchase results
- moss domain list/link for custom-domain management
- arrow-key navigation + ARIA for Domain dropdown
- inline confirm/error UX for domain reassignment
- 30s domain status polling while Waiting for DNS
- transitional warning for pages missing body H1
- folder-cover renders label via moss-cover-label span
- chrome surfaces consume label, not title
- stop injecting article-title H1
- inline purchase-flow expansion below Domain caption
- derive label and has_body_h1 in markdown processing
- Domain pill-combo + dropdown + caption state machine
- add label field to ParsedDocument
- seta bindings for owned-domain listing, assignment, and status
- Email field with Verified/Unverified/Waiting pill states
- close editor on open, restore on close
- 24px corner radius matching window
- inject --moss-window-radius from WINDOW_CORNER_RADIUS
- glass-pill settings components
- add --moss-window-radius + dropdown surface tokens
- dispatch preview mode to iframe on toggle and load
- toggle moss-mobile class on moss-preview-mode message
- add --moss-radius-window matching WINDOW_CORNER_RADIUS
- canonical www URL + Live polling + CDN indicator
- CriticMarkup support in editor and compiler
- rebuild on .moss/theme/** and .moss/data/**
- pre-deploy hint banner
- TOML syntax highlighting via @codemirror/legacy-modes
- add hammer-icon toggle to show .moss/ in tree
- plumb showInternal through FileTree
- add show_internal flag to list_tree/list_directory
- moss tab — app-level settings section with auto-update preference
- app-level config infrastructure with auto-update preference
- StateMessage — shared empty/loading/error presentation
- Table — aligned row pattern for tabular data
- Toggle — reusable switch with TS helper and tests
- Section — add general-purpose section primitive
- Field — add __help and __error slots
- Input — unify --boxed modifier, refactor select as thin layer
- Button — add --small, --danger; adopt transition and focus tokens
- add spacing scale, transitions, focus ring to app tokens
- distinguish empty/error/ok states; surface sync failures
- mirror divider hover/drag state on action panel's right edge
- multi-format file viewer for non-text files in editor
- Visual template for image pages — black background, no chrome
- glass pill chrome redesign (Liquid Glass titlebar)
- image-as-page generation + visual page layout
- parse notebook title from .ipynb JSON metadata
- add mark-and-sweep garbage collection for orphaned cache entries
- redesign vertical typesetting with Chinese numerals, cards, and dates
- shortcode syntax highlighting + build-time code highlighting
- single-column nav + vertical summary cards
- add wheel-to-horizontal scroll for vertical-rl mode
- full-body vertical-rl layout + colophon i18n
- date range switches all dashboard sections, not just chart
- add hover tooltip to analytics time-series chart
- auto-start moss from mcp-server-wrapper.sh
- add email flyout component, bindings, and event bus integration
- add vertical typesetting support for CJK content
- implement subscriber management UI
- auto-add data-track to :::buttons links for analytics
- auto-track clicks on elements with data-track attribute
- add browser, OS, screen, UTM, and events sections to analytics dashboard
- enhance beacon script with screen_bucket and UTM fields
- add time-series sparkline and comparison indicator to analytics dashboard
- wire native email syndication into channel pipeline
- multi-language editor support, syntax highlighting, and ASCII art rendering
- add drag-in and drag-out support to editor action panel
- add copy_files_to_project command and tauri-plugin-drag
- render home file on same row as its folder in file tree
- add email settings section and update channel terminology
- PublicationManager loads built-in channel icons
- unified channel grid in settings modal
- add unified channel model backend

### Fixed
- filter home_children by language in multilingual sites
- sign the encoded path in upload_file
- harden subdomain field — IME safety, length cap, invalid-char hint, submit guard
- always slugify subdomain input, strip invalid chars as typed
- post-review P1 findings on v0.6.2 batch (19 new commits)
- right-align lone footer-right instead of flipping to left
- drop obsolete client-side subscription pre-flight
- drop saturate(8) filter hack from trial-expiring text
- caption no longer self-references the custom domain
- prune sources cache + add warm-cache regression test
- make lazy runtime spawn idempotent + tauri:// fallback for CLI dev
- plumb country_hint through Rust PaymentIntent + ChargeSavedResult
- show City field for everything except US (matches server reality)
- snapshots regen + tooltip selector + search step for new UX
- tolerate missing `active` field from whoami
- update hero CSS test and domain dropdown scenarios for shipped UX
- typecheck failures blocking a PR
- P0/P1 findings from post-v0.6.1 code review
- off-session consent disclosure + drop handleNextAction any-cast
- accept requires_capture status for phase 2 manual capture
- use seta-returned billing address for saved-card flow
- force full billing address collection via granular Stripe fields
- stop loaderror render loop on terminal PaymentIntent
- reset button chrome on .moss-link and migrate title= tooltips
- revoked-state gating + double-click guard + rename to re-authorize
- surface Stripe configuration failures instead of empty gap
- migrate deploy-time subscription check to whoami path
- normalize channel icon size to 18px
- re-search on focus, dynamic preconnect URL, stale test comment
- address review — register in manifest, user override
- add SiteDataResponse.subscribers + update MOSSPUB_VPS_IP
- drop AVAILABLE cap, hide taken creative suggestions
- address review — consolidate lang enum, scope CSS
- sanitizer drops non-ASCII chars (defense-in-depth)
- dropdown opens on focus only when owned domains exist
- refresh pill on built-in channel toggle
- open-new-window button uses anchor + opener plugin
- preserve natural aspect on mobile when no overlay
- preserve dots in Rust sanitizer so user TLD reaches seta
- extract TaskGuard helper; apply Detached to plugin-based deploy_site
- widen DeployGuard to cover entire push_site_inner
- include redirect stub hashes in upload manifest
- domain combo placeholder now on input, not separate label
- re-enable button before exit click in aria-label revert test
- regenerate snapshots + fix 2 behavioral failures
- clear pending-purchase pill on payment error; shrink try/catch
- emit target=_blank on compound external links
- correctly detect nested brackets in compound-link pre-pass
- friendly hint for invalid input, strip raw API error noise
- show TLD fallback price when registry returns null
- guard open-deployed-host click against non-https schemes
- channel pill spacing, deployment panel polish
- remove duplicate test_theme_style_edit_regenerates_custom_css
- re-enable button before second click in immersive toggle test
- re-enable button before exit click in exitFullscreen test
- add removeToastById to toast-manager mock in app-open.test
- mock runProjectOpenHooks in app-events.test.ts
- update deployment-email tests for reconciliation architecture change
- update test expectations for email-channel unification refactor
- remove orphaned ReconcileOutcome definition, use canonical from identity::commands
- remove duplicate pull_site_data_if_hosted_impl definition
- align-items flex-start for consistency with rest of site.css
- remove stale panelTrigger selector and add internal-btn regression test
- immersive mode for directory-style iframes + nav icons alignment
- replace grid-auto-rows: 1fr with align-items: start in .moss-grid
- add missing --- opening delimiter to people.md
- remove orphaned panel-trigger dead code
- address review findings
- align buttons EOF behavior with grid (best-effort render)
- friend-card auto-convert triggers only when cell is exclusively a link
- Batch G review cleanup — encapsulation, test helper wiring, retry guard, label kind, hint reorder
- show Searching-more hint on empty-popular; show AVAILABLE label when TAKEN also renders
- rebuild events cursor from events.jsonl when sidecar missing
- serialize concurrent event syncs with per-site mutex
- syncAnalyticsEvents returns number not string (matches Rust usize)
- restore Stripe checkout via DomainPaymentWidget; retire stacked combo
- filter chip uses DOM construction; document mouseover/mouseleave split
- revert combo on click-outside; preserve in-flight marker for newer query
- add land-neutral token to prefers-color-scheme dark block
- harden renderGeoMap against dup/unknown/empty ISO-2 inputs
- caption includes subdomain when no custom domain configured
- domain dropdown overlays below instead of pushing layout
- restyle Re-verify as subtle link with tooltip
- add sidebar gutter so tab pill doesn't touch edges
- don't restore editor on close
- add aria-label to Domain combobox + focus Reassign on confirm
- swap three missed chrome sites; clarify test framing
- preserve body H1 in all title-derivation branches
- caption uses subdomain, not custom host; rename OwnedDomain to AssignableDomain
- pass folderPath explicitly and reset cache on folder switch
- error feedback, post-unmount guards, focus on reverify
- wire tab id + contentEl aria-labelledby; drop dead addStaticItem call
- extend backdrop over titlebar stripe
- dark-mode dropdown coverage + themed underline color
- gate injected titlebar padding on :not(.moss-mobile)
- breathable horizontal gap on wrapped mobile nav
- round mobile phone frame to match window corner
- anchor consequence curve to window right edge, not preview iframe edge
- raise bump-SVG z-index above titlebar so curves reach top
- move .moss gitignore ownership into .moss/.gitignore
- window.location.href; untrack remaining built JS from git
- divider color, collapse-curve polish, titlebar consolidation, surgical internal-toggle, shared tooltips, code highlight
- address review follow-ups on setContent + setValues
- preserve cursor + focus on preview refresh
- map webp_variants through dir_overrides and derive srcset from <img src>
- guard wrap_img_in_picture against count mismatch
- register partial .webp outputs on cancellation (arch re-review gap)
- protect .webp outputs and isolate cancel flag (arch review)
- address Task 3 code-review nits
- preserve legacy theme files when .moss/build/ exists
- address architecture-review criticals + important items
- glass pill system polish — Safari-faithful dark theme, 48px titlebar, iframe scroll-under
- close see-through gap between editor and preview webviews
- hide moss-internal fields from chip bar
- polish hammer toggle — kebab-case key, distinct active state, a11y
- clear FileTree indexes on reload; strengthen re-home check
- address final code-review nits — dead branch + Windows atomicity doc
- address arch-review gates — auto-update UI + --moss-error token
- drop stale dark-mode fallback on border-light
- universal breadcrumb middle-truncation pattern
- show muted hint for invalid input instead of raw API error
- nav wraps based on actual content fit, not viewport heuristic
- page color via postMessage (cross-origin iframe requires it)
- divider line extends to titlebar, remove close button, guard title listener
- reduce control panel margin and center channel pill
- add --moss-color-bg CSS variable fallback for page color
- address code review findings for file viewer
- use .any() in watcher pre-filter to avoid dropping mixed-path events
- read --moss-color-bg CSS variable for page color extraction
- use setTimeout(100) for theme change color re-extraction
- scope matters auth token to project storage, preventing cross-project leaks
- delay page color extraction after theme toggle
- remove color-mix transparency — use page color at full opacity
- nav buttons are circles (44px, border-radius 50%)
- nav button hover clipped to pill shape
- iframe background matches page color (removes white stripe)
- page color semi-transparency + full-height nav button hover area
- nav pill focus state, iframe boundary, page color tinting
- pill polish — circles, hover states, channel divider, page color tinting
- use TypeScript sources for fullscreen + series nav
- URL autocomplete matches CJK paths and bare "/"
- use URL-space paths consistently in image-page detection
- Visual template auto-detect precedence + JS asset sync
- muted shortcode colors, folder-note link resolution, Cmd+hover cursor
- reload editor frontmatter when file changes on disk
- close settings modal on editor open + fix breadcrumb text collapse
- quote UIDs in YAML frontmatter to prevent scientific notation corruption
- run cache GC on blocking thread to avoid UI freeze
- only count bytes_freed after successful file removal
- HTML-escape notebook title to prevent XSS from metadata
- truncate breadcrumb segments on mobile to prevent overflow
- breadcrumb dot spacing above and below
- enforce content height constraint with min-height: 0
- spacing, card sizing, colophon, and alignment
- correct card layout, title-before-count order, Ma spacing
- cancel stale video conversion when opening folder without existing window
- theme-aware scrollbar colors
- dark mode toggle specificity + left scrollbar in vertical layout
- heal editor-preview sync after rebuild
- eliminate white strips + force visible scrollbar
- simplify body CSS for WebKit scroll compatibility
- correct child summary card layout in full-body vertical-rl
- detect duplicate UIDs and allow iCloud atomic save events
- reinitialize settings sections on folder switch
- redesign chart hover with column hit targets, split labels
- prevent PluginSection from overwriting EmailSection in settings
- address code review — doc ownership, derive Default, indent
- address critical review issues — unsubscribe URLs, syndicator filter, email-only flow, UTF-8 safety
- address code review issues in newsletter renderer
- compute comparison indicator from daily data for correct date ranges
- address all review findings for syntax highlighting feature
- use Option+drag for native drag-out, fix image URL encoding
- address code review — reuse copy_dir_recursive, handle partial failures
- address code review findings for unified channels


## [0.6.1] - 2026-04-10

### Added
- support PNG and ICO favicons in addition to SVG
- website button opens settings when it's the sole channel
- wire redirect system into build pipeline and deploy snapshot
- switch generate_uid to random hex and add redirect path helpers
- upgrade reqwest 0.11 -> 0.12 for HTTP/2 support
- use bulk upload for faster deploys
- add redirects module with pure redirect logic and tests (Task A)
- highlight active footer link, matching nav behavior
- unify divider snap/curve triggers + fix full-width titlebar layout
- add updateActionPanelBump Tauri command binding
- migrate [deployment] from config.toml to state.toml for existing sites

### Fixed
- correct article-map.json path in cli_tests
- remove header padding gap above hero section
- update stale comments referencing old threshold values
- improve mobile footer layout — stack vertically, widen subscribe form
- replace broken @tauri-apps/plugin-fs calls with Tauri commands
- prevent rebuild loop from save_site_lang writing config.toml
- show accurate upload progress during bulk deploy
- add re-entry guard to async handleMouseDown
- service toggles now trigger preview rebuild
- emit per-file progress during bulk upload, extend deploy stale timeout
- skip JupyterLite HTML in slot injection
- auto-configure custom domains for moss-hosted sites
- use append_data for tar paths longer than 100 bytes
- address code review findings
- use absolute URLs in redirect stubs
- use real SHA-256 hashes for notebook outputs instead of sentinel
- address architecture review findings
- add upload_url origin validation and path traversal protection
- improve chain resolution with cycle detection and use log::warn
- simplify first_error to plain Option after mutex removal
- remove mutex serialization in file uploads for true concurrency
- divider position architecture — localStorage as single source of truth
- layout-btn shows only in full-width + clamp restore position
- remove index.lock before write-tree to handle iCloud re-locking
- deploy heartbeat re-emits last known step instead of hardcoded 5/10
- await Rust command before hiding layout-btn, keep button always visible
- editor at y=0 in full-width mode so breadcrumb sits on titlebar
- correct divider curve direction + restore full-width pencil button
- GitHub Pages deploy pushes from .moss/build/site/ (not stale .moss/site/)
- review feedback — push preview offscreen below window, fix stale comment
- restore JupyterLite assets path to ~/.moss/assets/
- reduce check_subscription logging verbosity and simplify error handling
- decode URL-encoded pathname before syndication article lookup
- await toggle save before re-rendering to prevent UI/config desync
- close sub-pixel gap between card cover and content
- left-drag bump not showing + pencil icon broken after snap


## [0.6.0] - 2026-04-08

### Added
- surface tension snap indicator for divider
- unified preview→editor click-to-source for shortcodes, frontmatter, and template chrome
- split deployment state from config.toml into state.toml
- hover link preview for all moss sites
- add loading state for notebook viewer pages
- immersive mode for notebooks + data file co-location
- support .moss/ as preferred location for custom CSS, JS, and theme assets
- adaptive flat/organized site mode with smart defaults
- add JupyterLite support for interactive notebooks
- add Pandoc-style {.class} attribute syntax to all ::: shortcodes
- snap preview closed at mobile width (390px) instead of 40px from edge
- add children_style: grid, remove inline image-heading card restructuring
- add LinkedIn, X, and 小红书 plugins
- add 豆瓣 plugin — structured review pull, push scaffold
- add Substack plugin — pull, push, sync
- children accepts wikilink to target specific folder
- add progress bar, redesign toast, rename deploy_method to "moss"
- default subdomain from site name + real availability check with hint reset
- write cumulative CHANGELOG.md to moss-releases on each release
- add bound account guard to prevent unwanted article sync
- unify lock timings, annotate title, add selection sync
- add is_explicit flag to extract_date_from_doc
- detect script.js and emit custom.js with cache busting
- add logo frontmatter field for nav site logo
- add user_js_tag placeholder for custom.js injection
- add user_js_path() for custom.js cache busting
- dispatch moss-theme-change event on theme toggle
- language-aware text alignment defaults
- per-language site name, convention-based logo, home path
- add RSS toggle to Settings UI
- add rss feature toggle to suppress RSS footer link and feed generation
- add "Published with moss" colophon badge to generated sites
- use directory-based URLs for translated pages
- add language toggle in nav bar and fix translation URLs
- wire click-to-navigate through app shell to editor
- proportional scroll interpolation + click-to-navigate
- add data-source-line to li, hr, table, tr elements
- strip data-source-line from production HTML, keep in preview
- improve chip bar overflow menu and narrow divider snap zones
- add --moss-nav-width CSS variable for decoupled nav/footer width
- add per-page content_width frontmatter field
- add :::buttons directive for styled CTA button rows
- environment-aware subdomain suffix and UI badge in first-publish modal
- beacon host derived from resolved environment
- environment resolution for oracle URL, site suffix, and beacon host
- show subscription status in publishing settings
- add services settings page with toggles for analytics, comments, email
- inject Artalk widget and subscribe form for moss-hosted sites
- add analytics dashboard in settings reading from local data
- inject analytics beacon for moss-hosted sites + pull data on open
- add success toast, soft lock UX, opaque progress bar
- redesign first publish modal with trial flow
- add subscription check before deploy, expose check_subscription_status command
- add llms.txt generator and fix RSS tag passthrough
- parallel uploads, client-side validation, server timestamp
- add moss-service-inactive class to forms when endpoint is missing
- add [features] toggle, [services] endpoint config, and service status CSS
- add FirstPublishModal wizard for first-time publishing
- add FIRST_PUBLISH_COMPLETE event to event bus
- add push_site, setup_moss_host, and get_deploy_config commands
- add site hosting API types and methods
- add deploy progress types and event emission
- add site_id field to DomainDeploymentConfig
- add hero heading and CTA link styles to core CSS
- migrate from OS keychain to file-based key storage (v3)
- complete data fetching, client JS, syndication, analytics migration
- add review data fetching from NeoDB API (TDD)
- wire native features into run_pipeline()
- add generate_native_slots() for pipeline integration
- add native email subscribe form rendering (TDD)
- add native comment section rendering (TDD)
- add native review colophon rendering (TDD)
- add FeaturesConfig and review/rating frontmatter fields

### Fixed
- align tauri-plugin-fs Rust crate (2.5) with JS package (2.5.0)
- resolve_page_source prefers ArticleMap for multilingual file lookup
- left-drag bump direction, accent line style, snap at MOBILE_WIDTH
- target hover preview to wikilinks only, improve seta logging, update doc paths
- match site name and breadcrumb sizes on mobile, fix vertical alignment
- watcher uses theme/ not assets/, update stale doc comments
- theme pipeline, migration timing, and test fixtures
- divider can't be dragged far enough right (feedback loop)
- expand only direct children, show home files first
- preserve ^block-id prefix in embed markers
- use configured site language for primary page selection, support block ref embeds
- address code review findings for notebook enhancements
- address code review findings for notebook integration
- update code syntax accent colors to match new dark mode palette
- restore toggle alignment on narrow screens without nav links
- notebook viewer HTML missing from canonical output + stale cleanup
- replace card subgrid with flexbox to eliminate white line artifact
- services settings empty + RSS missing from footer
- count all leaf descendants recursively for collection grid cards
- resolve 240+ Dependabot security alerts
- always render article-title H1, remove matching body H1
- cosmetic improvements — nav alignment, article grammar, RSS footer default
- stale cleanup was deleting JupyterLite assets from output
- address code review findings (path traversal, URL encoding)
- correct merged doc comment and stale path in output layout
- index notebook files in build_content_graph
- JupyterLite path resolution and contents manifest
- footer layout, subscribe form CSS bug, and mobile nav overflow
- restore prose in doc comments changed by mechanical rename
- update stale class names in snapshot_tests.rs normalization regexes
- remove moss-moss- double prefix in card-video.test.ts
- make AppKit functions thread-safe, remove dead autoresize masks
- dispatch AppKit calls to main thread in action panel creation
- nav/footer follow content_width, auto-detect summary for descriptions
- inline grid equal image/row heights + regression tests
- close subgrid gap between card cover and content, use 4:3 cover
- card grid visual alignment — subgrid, 3:2 aspect ratio, smart text wrap
- adaptive card layout — same-line count vs stacked subtitle
- collection card layout — stack title and subtitle vertically
- grid card subtitle uses frontmatter description only, empty for bare leaf pages
- grid card subtitle shows description for folders too, document grid design
- children YAML pre-processing stops after frontmatter closes
- nav site-name wraps naturally on mobile, toggle aligns to last row
- nav site-name right spacing and toggle vertical alignment
- allow nav links to wrap on mobile to prevent horizontal overflow
- nav layout, hero crop, and site-name clamp for mobile
- address review feedback on CSS changes
- improve mobile responsiveness for tables, hero, and grid cards
- clear stale site config + use native opener for visit button
- align nav-surface height with titlebar (38px)
- position traffic lights via AppKit after window/webview creation
- use absolute path for tauri-specta bindings output
- consolidate slot injection to prevent marker leaks + rebuild before deploy
- address architecture review — handleGitHub result check, typed bindings
- address code review — trailing slash, unit tests, push failure toast
- deploy method routing, error recovery, and GitHub Pages guard
- user-friendly error messages + log full errors to Rust backend
- address code review — reqwest timeout, 404 vs 5xx, blur rerender
- route auth through Rust backend, debounced availability check
- address code review — i18n error strings, dead CSS, stale JSDoc
- preserve line count in shortcode processors
- hide Comment button when comments disabled, i18n copy attribution
- hide trailing space after heading markers in live preview
- align site logo with breadcrumb text baseline
- override base .moss-btn:hover green fill on secondary buttons
- use structural translation root check for auto-index filter
- make translation root directories transparent in breadcrumbs
- componentize BaseModal — shared CSS for all modals
- simplify secondary button hover to border-only
- secondary button hover text unreadable when green
- copy small videos (<100MB) as regular assets
- prevent duplicate title heading on homepage translations
- add data-moss-preview attribute for preview-only service forms
- re-apply hidden title after adding action-panel webview
- skip root script.js in asset copy loop
- address logo review findings
- reset window title after action-panel webview opens
- hide empty footer via CSS, keep slot marker for plugin injection
- decouple footer RSS from domain, hide empty footer, render inactive service forms
- also suppress feed.xml generation when rss feature is disabled
- handle root homepage in to_pretty_url
- sync permalink after slug dedup, add 3-language test
- address review findings — stale docs and shortcode annotations
- switch server back to site-stage/ after no-changes rebuild
- remove remaining MAX_BROWSER_WIDTH references causing runtime error
- replace fixed MAX_BROWSER_WIDTH with dynamic max, narrow snap-full to 40px
- address code review for :::buttons directive
- remove preview iframe title tooltip on hover
- exclude .moss-btn from article link hover color override
- add missing serde import for HostingEnvironmentInfo in domain commands
- deduplicate homepage translation instead of creating /index/ directory
- add title suffix and description for Page-template pages
- recognize language-suffixed home files and prioritize site language in slug dedup
- invoke pull_site_data_if_hosted on folder open for analytics
- RegisterSiteResponse deserializes server's 'id' field
- address code and architecture review findings
- address code review issues
- align sync protocol with oracle API
- prevent user style.css from overwriting default CSS in output
- add site_id field to integration test struct literals
- preserve existing dns_target when saving deployment info
- load comments from all social sources, not just comment.json
- ensure review cover image path is absolute
- cache comment provider, spawn_blocking for native slots, dedup article-map parsing
- use moss-core home detection for analytics migration
- address code review findings
- skip re-downloading comments deleted by user
- show progress during enhance phase and auto-refresh preview after slot injection
