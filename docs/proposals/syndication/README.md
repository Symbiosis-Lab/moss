# Syndication: one contract for posting copies to other networks

**Status:** In progress. [How copies work today](../../../ARCHITECTURE.md#how-a-page-reaches-a-channel) describes what the app and engine currently do. The rules below include proposed behavior.

A site is the original, and the networks hold copies (the IndieWeb calls this POSSE: publish on your own site, syndicate elsewhere). An author writes a page once, in a folder of markdown, and moss posts a copy to each network the author has chosen for it after the page goes live, then writes each copy's address back into the page. Every network plugs in through one contract, so a new network is one plugin and no new machinery, and moss, not each plugin, owns the parts that must be right every time: which posts go where, never posting twice, and recording where each copy lives.

## The author's side

The author decides as little as possible. There is no kind of page to pick: no "post" and no "article". Any page can go to any network, and each network takes the page in the best form it has (see What moss shapes). The author's only choice is which networks a page goes to, and moss remembers the last choice so a new page starts with it.

- **Connect a channel once.** Connecting a channel adds it to the site's current choice; removing it takes it out.
- **A new page starts with the last choice.** The site's current choice is `[syndication] channels` in `.moss/config.toml`, a list of channel ids. When the author turns a channel on or off for a page (the app's channel buttons, or a page's own `syndicate:` written by hand), that page keeps its own list and the site's choice becomes that list, so the next new page starts the same way. Only such an explicit choice, or connecting or removing a channel, changes it; publishing does not, and neither does a copy of the file arriving from another computer through a sync client. A page's own list is kept as written even when it equals the site's choice, so a later change to the site's choice never alters a page the author set by hand. A page with no list of its own follows the site's current choice until it first goes live; from then on its copies are fixed by their records.
- **A page or a folder can still say its own.** A page's `syndicate:` (a list, or `false` for no copies) wins over everything. A folder can set one for every page in it with the `cascade:` every moss folder already has; its main use is `syndicate: false` on a folder that must never be copied, such as review pages sent to one person. The order is: the page's own `syndicate:`, then the nearest folder's, then the site's current choice.
- `syndicate:` entries name channels by id (`[channels.<id>]` in `.moss/config.toml`) or by the name the network goes by, ignoring case, so `x` and `xcom` name the same channel. An exact id is matched first, then a name only one channel goes by; a name two channels share is refused with a message naming both. The name is the one the channel's plugin states for it (`display_name`), so a plugin that renames its network stops matching pages that wrote the old name, and those pages are told no channel of that name is set up. Each entry is turned into its channel id, and duplicates dropped, before anything else reads the list, so records and idempotency keys only ever see ids. `email` in the list names the site's newsletter, which the app sends; it is not a channel and moss posts nothing for it.
- **Where a page lives decides how the site shows it, never where its copies go.** A folder of short notes can be drawn as a stream of whole posts, and a file named only by its date has no heading; that is layout. A template for a new note (`moss new notes/ --template note`) writes a file named by the date and time into that folder, so the author never names one by hand.
- After a copy is posted, moss adds its address to the post's `syndicated:` list, the field moss reads to avoid posting duplicate copies. Only the `syndicated:` line changes; the rest of the file stays as written. A file whose frontmatter moss cannot edit in place (the simplified `key: value` dialect, a duplicated key) keeps its bytes, and moss reports that the address was recorded only in its own record.
- A page goes out when it first goes live. Connecting a channel, or adding it to the site's choice or a folder's, does not post earlier pages: a page that was already live (on any publish target) before the channel was chosen for it goes out only if its own file names the channel.
- Credentials never enter the folder. They live in moss's secret store, outside the site, entered in the app's own credential prompt or, headless, with `moss plugin secret set <plugin> <key>`, which reads the value from standard input.

This changes two things from the earlier version of this design. A page with no `syndicate:` of its own and none from a folder used to get no copies; it now gets the site's current choice, so the networks a person has connected are used without any folder setup. And whether a page is a short post or an article is no longer read from whether it has a title: the network adapts to the page's content.

## When it runs

Two steps, so that a slow or failing network can never hold up or fail a publish.

1. **Plan, when a publish lands.** Every publish route passes one point once its bytes are live (`deploy::landed`). There moss decides, from local files only, which copies are now due, and writes one record for each. No network call happens here, so planning adds nothing a publish's own progress watchdog would have to wait for.
2. **Send, after the publish has returned.** `moss deploy` sends the due copies once the publish reports success, and prints one line per copy as each finishes: its address, or why it is not posted. Before posting a copy it fetches the copy's page, a few times over a few seconds, and holds the copy for the next run if the page does not answer, so no copy links to a page an edge is not serving yet (an onion address is taken on trust). The app sends after its own proof that the site is live, and shows each copy as it goes: sending, then posted, updated, unchanged, refused, unconfirmed, handed off or held. A later publish, or a hosted runner, finds any copies still due and sends them; a copy is never lost because the run that planned it stopped.

**What a copy says.** A copy links to the live page, so it says what that page says: the text, description, cover, language and site name of the last publish, also when the folder has been edited since and also when one channel is sent to alone. A page the last publish does not serve is not sent. Two cases go by the post the record keeps instead: an attempt that may have reached the network, which is finished with the words it began with, and a computer that does not hold the last publish, or a copy planned for another target. A press on a copy that already says what the live page says, while the folder's page is ahead of it, sends nothing and says that the page waits for a publish.

`moss deploy --dry-run` shows what the plan would be, per channel: for each copy its form, the text of each part with its length against the network's limit, and the link card. `--dry-run --json` prints the same under `copies`. It posts and records nothing. A site with no address of its own (one published only through a plugin that reports its address at publish) has none to show yet, so the dry run's links to its pages are paths; the copies themselves link to the address the publish reports.

A run sends at most ten copies per channel and holds the rest for the next publish. The case this guards is the first publish of a freshly imported site, where every page is new at once: a burst of old posts on someone's timeline cannot be taken back, so moss says what it held and how to send them.

## What a channel declares

A channel is a plugin with `contributes.channel` in its manifest, as today; posting is what a channel is. A channel that posts through this contract describes, in a `syndication` block, what its network can carry:

```json
"contributes": {
  "channel": {
    "setup": { "settings": [
      { "key": "handle", "type": "string", "required": true },
      { "key": "app_password", "type": "secret" }
    ] },
    "syndication": {
      "forms": ["short", "thread", "teaser"],
      "max_chars": 300,
      "counting": "graphemes",
      "images": { "max": 4, "alt": true },
      "idempotent": true
    }
  }
}
```

- `forms`: the shapes of copy the network takes. `short` is a post's whole text; `thread` is a post written in parts, posted as replies to the first; `long` is a whole article, where the network has an article format; `teaser` is a link post: the title, the page's `description:` (left out when absent or when it does not fit whole, never cut) and a link to the original. How a copy is shaped says nothing about who posts it: a network the author posts to by hand declares its forms like any other (below).
- `max_chars`, `counting` (`graphemes`, `chars`, `utf16` as a JavaScript string's length counts, or `weighted`, where a CJK character counts two), `link_chars` (what every address counts as, where the network counts it so: 23 on X and Mastodon, assumed for `weighted`) and `images` bound a copy. moss checks them, so a plugin is never handed a copy its network would refuse.
- `host_setting`: for a network on the author's own server (a Mastodon instance), the setting that holds the server's address. Its host joins the manifest's `domains` as a host the channel's copies live on, so a copy listed by hand there is adopted.
- `long_setting`: for a network whose article format only some accounts have (a paid plan), the on/off setting that says this account has it. The channel takes `long` only while that setting is on; otherwise a long page becomes the next form the channel declares. An article already posted stays as posted when the setting goes off. The field goes once a channel's connection can say what its account has.
- `max_article_chars`: the longest article the network's article form holds, counted by `counting` over the article's HTML as plain text with its link back (blocks and list items on their own lines, markup and pictures dropped), as a network that takes no markup receives it. A longer page becomes the next form the channel declares, as when `long_setting` is off.
- `editor`: the forms whose copy opens the network's editor in the panel for the author to finish. moss opens them one after another, in the order the post names its channels, and shutting one's panel stops the rest.
- `signals`: how the network's editor page says where an article stands. `address` is the editor's address with the draft's id as `{id}` and the author's own host as `{host}`; `answers` are the page's own answers to read, each with `on` (`load` as the editor opens a draft, `publish` after the author presses the network's own button), `method`, `path` (`*` is any one segment) and the JSON paths of `id`, `state` and `url`, and of `draft`, the draft's own id, where publishing gives the article another; `states` are the network's words for `draft`, `published` and `scheduled`. The plugin carries `recordings.json` beside its manifest, the fields moss would read of real answers with the ids replaced, and an answer is read only when those recordings show that it tells the cases apart: `draft_load` and `published_load` for `load`; those and `publish`, `schedule` and `refused` for `publish`. A network that answers a press with no body is read from the request itself (`request`), which says only that it was sent: its `schedule`, `refused` and `save` (the editor saving the draft by itself) must then read as no press at all. With `load` in force, moss reads a waiting draft as its editor opens, before it fills it again: a published one is recorded with its address, which is its id too, and one it can't read is left as it is. With `publish` in force, an answer that names the draft moss filled and says it is published or scheduled records it so, and the send goes on with the next channel. To read these answers the app wraps `fetch` and `XMLHttpRequest` in the pages of the folder's channels, from document start; the page's own call runs first and it gets its own answer. Whether a network's checks notice the wrapper isn't known.
- `finds_drafts`: `find_copy` asks the network for a waiting draft by its id and can say that it still is one (`draft: true`). A draft in an `editor` may have been published there, so moss writes into it only where `signals` or this lookup calls it a draft in the same run. Where neither can, it is left as it is.
- `idempotent`: the plugin passes the job's `idempotency_key` to its network (a record key, an `Idempotency-Key` header), so a retry cannot make a second copy. It changes what moss does after a crash; see below.

The plugin exports up to three functions, one per operation, each handling exactly one copy, and optionally a fourth that says which account it is signed in to. Whether a channel can edit its copies is read from which of them it exports, the way moss already detects every other hook.

| Export | Called when |
|---|---|
| `publish_copy(job)` | a post is due on this network and has no copy there |
| `update_copy(job)` | the post's source changed in the publish that just landed, and the copy's content would differ |
| `find_copy(job)` | a send stopped before the network answered, or a copy was handed to the author: is the copy there? Also when a page opens and before it is published, for each posted copy, by its recorded id: a definite `absent` takes its address off `syndicated:` and turns the channel off for that page |
| `delete_copy(job)` | the author chose Remove copy: delete it from the network; a copy already gone counts as deleted |
| `copy_account({ channel, config })` | once per run, before moss works on any of the channel's copies: which account is the channel signed in to? |

A job carries the site's address and name (and `site.icon`, the absolute address of the largest square raster of the site's own icon, 256 px or more; absent when the site has none, as moss's own mark is not the site's icon), the post's absolute address, its language, date and tags, the form moss chose, and the copy already shaped: the text of each part with its links, each picture's file and alt text, for a teaser its title, description and cover, and for a whole article its title, HTML, plain text (without the title or link back), description and cover. An update, a lookup of a posted copy and a delete also carry the copy's `id` and `url` in `previous`. Its `idempotency_key` is derived from the post's note id and the channel alone, so every retry, on any computer, carries the same key, and an edit made between a crash and its retry cannot turn the retry into a second post.

The plugin answers with the `HookResult` every hook returns, with the outcome in its `copy` field, as `check_setup` puts its verdict in `setup`:

- `success: true` with `copy: { id, url }` (for a thread, the first part's, with the rest in `parts`): posted.
- `copy.verify`, optional with any posted answer: `{ page_link: { rel, href }, site_file: { path, body } }`, what the site should carry so the network can tie the copy back to it. moss keeps it in the copy's record and, on every build, adds `page_link` to the head of the copied page and writes `site_file` under `.well-known/`; the build after the copy shows them. Only rel `site.standard.document` (href starting `at:`) and path `.well-known/site.standard.publication` are accepted; anything else is dropped with a warning.
- `success: false`: the network refused before anything was posted. `copy.refused` says what kind of refusal it was, so a person knows what to do: `auth` (the credential), `content` (the text or a picture), `rate` (too many posts for now), `network` or `unknown`, with the network's own message. It is sent again once its page changes or the author retries the channel.
- `success: true` with `copy: { handoff: { text, open_url, id } }`: see below.
- Throwing, a timeout, or no answer: moss cannot know whether a copy exists.

`find_copy` answers one of four things. `copy: { id, url }`: the copy is there. `copy: { handoff }`: a draft or scheduled post is waiting on the network; with `draft: true` beside it, the network was asked for it by its id and called it a draft, neither published nor scheduled. `copy: { absent: true }`: the network says there is no such copy. Anything else, a successful answer with no copy included, means moss still cannot tell, because a feed that has not caught up looks the same as an absence. Only `absent` lets moss post the copy again. `copy_account` answers `copy: { account }`, an id that stays the same while it is that account.

The plugin turns the job into its network's request (Bluesky's facets, Mastodon's form fields) and nothing else: it does not decide whether to post, does not read or write the post's file, and keeps no record of what it posted.

A network with no posting API declares the forms it takes, `teaser` for a teaser and link, and its `publish_copy` returns the shaped copy and the page where the author pastes it. moss prints it after the publish (the app shows it with a Copy button) and records the copy as *handed off*. Later runs look it up, and adopt it once it is published or once the author adds its address to `syndicated:`. Substack is this case: it has no API for posts or Notes, so its channel hands off a teaser and link.

A network that has a publishing API publishes through it, even where its own site offers an editor: the author is not sent to finish a copy elsewhere. Matters articles publish directly, like every other copy. A published Matters article is archived permanently and can be revised only a few times, so its button and preview say so, and the receipt says when a page's edits can no longer reach its Matters copy. A draft or scheduled post that a network holds for the author is a handed-off copy, which a lookup reports as waiting until it is published.

## Never twice

moss keeps one record per copy, in `.moss/deploy/copies/`, beside the records of what was published. One small file per copy, not one shared file, because the folder is often synced by a cloud client, and a sync conflict on one shared file would drop entries; a dropped *posted* entry is a repost. The records travel with the folder, so a second computer publishing it sees what the first one posted.

A record is keyed by the post's note id (the `uid:` moss keeps through renames) and the channel. It holds the copy's id and address, the hash of the content it was posted from, and its state. The key is the uid the post was built under, which the publish that puts it online writes into its file (creating a frontmatter block if it has none); a post whose stamp did not land keeps that uid through the publish record, so its records stay keyed the same.

| State | moss does |
|---|---|
| *due* | sends it (at most ten per channel per run; the rest stay *due*) |
| *sending* (a run stopped mid-call) | if the channel is `idempotent`, sends again with the same key; otherwise looks the copy up first, as for *unconfirmed* |
| *posted* | nothing, unless the post's source changed in a landed publish and `update_copy` is exported |
| *refused* | nothing, until its page changes or the author retries the channel (`moss deploy <folder> --retry-copies=<channel>`, which reaches every refused copy there) |
| *handed off* | looks it up with `find_copy` and records it as posted once found; absent or unknown, nothing, until the author adds the copy's address to `syndicated:` or resends that one post's copy on that channel (`moss deploy <folder> --retry-copies=<channel> --copies-of=<file>`), which hands it off again. A publish of its page rewrites the draft where it still is one. One moss can't read, or has no id for, is marked `unread` and left as it is, and no second one is made. The app also looks at it once when the send that filled it is over and its editor is shut, by `signals` or a `finds_drafts` lookup: a draft that is published or scheduled is recorded so, and any other answer changes nothing. A run looks up at most ten handed-off copies per channel, the most recently handed off first, and none handed off more than 30 days ago; a run that names the post (the app's resend of one post, or `--copies-of`) looks it up and says it is waiting again, which starts its 30 days over |
| *unconfirmed* | looks the copy up with `find_copy`: found, it is recorded as posted; absent, it is sent; when the channel cannot look it up, nothing, until the author adds the copy's address to `syndicated:` (moss adopts it) or runs `moss deploy --retry-copies=<channel>` |

The *sending* state is written to disk before the network is called and the result after, so a crash between them leaves a mark rather than an empty slot. A network that is not idempotent cannot make a retry safe, so for it moss chooses at most once: a copy may be missing, and the author is told, but it is not posted twice. `--retry-copies=<channel>` sends the channel's *refused* and *unconfirmed* copies again; it leaves *handed off* copies as they are, since handed off is where most such copies rest. With `--copies-of=<file>`, which sends only that page's copies, it is the per-post retry: a handed-off draft is read and rewritten in place through `update_copy` (a new draft only when the network says the draft is gone, when moss has no id for it, or when it waits in an editor on a network moss can't read), and a posted copy is rewritten, or posted again when the network refused the edit (`refused.cause: locked`), has no `update_copy`, or says the post is gone. Without `--copies-of`, a retry never posts a copy that exists.

A record also holds the account the copy was sent from, for a channel that exports `copy_account`. It is written with the *sending* mark, so an interrupted send is already tied to the account that made it. While the channel is signed in to another account, moss does not look the copy up, send it again or update it: an idempotency key does not stop a second copy on a different account, and another account's lookup says nothing about the first one's copies. The run says so once per copy, and the work goes on when the first account is signed in again. A copy with nothing on the network yet (due, or refused outright) is sent from the new account. A record written before accounts were kept takes the channel's account the next time it is worked on, so an interrupted send recorded then is tied to whichever account is signed in at its lookup.

Two more guards:

- A `syndicated:` address on a host that a channel owns counts as that channel's copy, so a lost record, or a copy posted before this design, is adopted rather than reposted. Its address is its id too, and a posted copy whose id is its address is never given to the plugin to edit: it stays as it is when its page changes.
- Two computers publishing the same folder at nearly the same time are not serialized: a sync client is not a lock. An idempotent network still cannot get two copies; for any other, at most once holds for each computer until the records have synced.

The hash only spares work: an unchanged copy is not sent again. It never causes an update by itself, because it is taken over the shaped copy, and a change in how moss shapes copies, or a renamed post's new address, must not edit every copy on a network. An update is sent only for a post whose source changed in the publish that just landed.

## What moss shapes

moss picks each copy's form from the page's content and what the channel declares, the same way for every page, so the author never says what kind of page it is. In order, the first that the channel takes and the page fits:

1. `short`: the whole page as one post, when it fits the network's limit. A page with a title of its own starts with the title on its own line; a file named only by its date has none.
2. `thread`: the page in parts, each a reply to the one before, when the page is written in parts (a thematic break, a line holding only `---` between blank lines, outside code blocks) and every part fits.
3. `long`: the whole page as an article, where the network has an article format. A page with no title of its own takes the label moss already gives it from its opening words.
4. `teaser`: the title, the page's `description:` when it fits whole, and a link card to the page. The page's own text is never quoted.

A page that fits none of the forms a channel takes is not copied there. The host asks the planner before Publish, so the app shows that channel greyed out on the page, with the reason. A picture is never such a reason: a network that takes pictures gets them, up to its limit and with their alt text, and one that does not gets the text and the link. Lengths are measured with the title and the link back included.

A copy keeps the form it was first posted in. When an edited page no longer fits that form (a post that grew past the limit, a thread whose number of parts changed), moss does not post a new copy in another form; it updates what the network lets it update and the receipt names the copies that keep their earlier version. Pages already copied under the earlier rule, which read the form from whether a page had a title, therefore keep their copies as they are.

## Sending without a screen per network

The author sees no screen for any network except the newsletter. Copies go out on their own after the site is live, so moss owes the author that nothing about them is a surprise:

- **Before Publish**, each channel button on the page says what that network will get: the account, the form (one post, a thread, an article, a link post) and anything left out (pictures it cannot carry, a description too long for the post). A channel that cannot take the page is greyed out, with the reason.
- **Preview copies** shows each copy read-only, built from exactly what will be sent; a change to the page or to a channel's settings rebuilds it.
- **Every cut links back** to the page, and every loss of pictures or formatting is named in the preview and on the button.
- **The receipt names each copy's outcome**, including a send whose answer was lost, which is looked up, never blindly sent again.
- **Edits are carried** where the network allows and the receipt names where it does not; **copies of a deleted page stay** on their networks: moss never removes them, since a folder moved by mistake must not erase a year of posts elsewhere. A copy goes only when the author chooses Remove copy on it; replies already brought back from it stay on the page as local comments.

The newsletter keeps its own confirmed step (audience, rendered email, a test send), because a delivered email cannot be taken back and reads differently from the page. A network whose publication cannot be undone in the same way gets the same treatment only when its button and preview cannot make the consequence plain.

- Text is the page's markdown as plain text: emphasis dropped, links kept as their address, pictures moved out of the text into the copy's pictures with their alt text. The first link is the copy's link card where the network makes one.

**As close to the page as each network allows.** What a network supports is kept (paragraphs, headings, lists, quotes, code, links); what it cannot show is converted, never silently dropped:

- Math becomes a picture of the typeset formula, with its TeX source as the alt text, made by the same renderer that already turns math into pictures for the newsletter. In a plain-text post the formula's picture joins the copy's pictures and its source stays in the text.
- Pictures are uploaded to the network, never linked to the site, with their alt text. Plain-text copies supply upload attachments in `pictures`; long articles supply images in their HTML, which the plugin imports once, with no duplicate attachments. A copy is not sent while any of its pictures failed to upload: the send is refused with the cause and tried again on the next run, so no copy ever goes out with a broken picture. This matters most where publication cannot be undone, as on Matters.
- A network that takes fewer pictures than the page has gets the first ones, and the button and the preview say how many were left out.

**A link to the original.** Every copy ends with a link to its page: short posts and each thread's last part carry the address in their text, articles end with a line linking to the page. It is a setting, `link_back`, on by default for every channel: `[syndication] link_back = false` in `.moss/config.toml` turns it off for all, `link_back = false` under `[channels.<id>]` for one network. A teaser always carries its link, since the link is what a teaser is for. The line names where the page was first published, with the site's name linking to the page itself, never the home page: "Originally published on Example Site." under an article; in Chinese "本文首发于 Example Site。". Short posts and the final thread part end with the bare page address. On a network that charges more for a post containing a link (X does), the setting's cost is shown beside it. The link is counted before checking the network's length limit; a copy that does not fit becomes the next form in the order above, or is not sent. The page adds no links to its copies, visible or hidden, and no comment reply links to them. The `syndicated:` field and `.moss/deploy/copies/` records still track copies for deduplication, editing and deletion.

## What it retires

The earlier path posted through one plugin hook, `syndicate`, that received every article and decided everything itself, including writing `syndicated:` back by re-serializing the author's frontmatter. Its last user, the Matters plugin, now posts through the copy hooks: short posts as Matters moments, articles published through Matters' API. The `syndicate` hook and its context are removed once the app no longer calls them, together with the app's post-publish syndication call and its before-and-after count.

## What lives where

- In this repository: the `syndicate:` key, the planner, the records, the write-back, the `syndication` manifest block and the three exports, the plan at landing and the send after it, the dry-run report, `moss plugin secret set`, and the calls a host makes: send one post's copies now, send the held rest now, and preview a post's copies.
- In the plugin registry: one plugin per network, each tested against a local server of that network where one exists (a Mastodon-compatible server, a local AT Protocol data server) and against recorded responses where none does.
- In the app: the credential prompt and the Publish summary of copies, both reading the same records.
- Not in this design: posting on a site's behalf from a hosted service with no computer running. That needs a credential the service can use without seeing it (a broker holding owner-approved, revocable grants), and is a separate design. The contract does not change for it: a due record is the same job wherever it is sent from.

## Build order

1. The contract: records, planner, write-back, the exports, plan at landing and send after, the dry run, `moss plugin secret set`. Tested with a fixture channel.
2. Bluesky, then Mastodon, through the author's existing accounts; then short posts on Matters; then LinkedIn and X.
3. Form read from content, the site's last choice, channel names, forms kept on update, and the `link_back` setting.
4. Pictures and math pictures in every copy, which need plugins to send a raw binary request body (today a plugin can send JSON or a multipart form, and Bluesky and LinkedIn take neither for an upload); Matters articles published directly once their pictures upload reliably.
5. Each channel button saying what its network will get, and greyed out with the reason when it cannot take the page.
6. Replies coming home into the store moss's comments already read.
