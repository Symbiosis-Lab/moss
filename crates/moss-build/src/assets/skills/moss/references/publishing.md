# Publishing a moss site

Read `moss guide` first: it holds the rules every task shares.

Keep the host the folder already uses. Check `[hooks] deploy` in `.moss/config.toml` before setting up anything. A site can use its own server, a deploy plugin or the default host, seta. Ask before changing destinations. Hosting and services such as newsletters are separate choices.

The command was `moss deploy` before moss 0.15.34. The old name keeps working until at least December 2027 and prints one line naming the new one; a script that also runs on an older moss keeps `moss deploy`.

- **Your own server (SFTP):** for an existing destination (`deploy = "server"`), run `moss publish <folder> --check --json`. For a new destination, `moss publish <folder> --to deploy@example.org:/var/www/studio --check` saves the destination even if the check fails. Use the actual login and absolute web directory. Confirm the host fingerprint independently before trusting it. Each computer needs its own authorized publishing key. With permission, `moss publish <folder> --connect` uses existing SSH access to add that computer’s key. Recheck on the client’s computer. The check tests access, not which pages will change. Publish with `moss publish <folder>` only when approved. No seta sign-in or environment selection is needed.
- **GitHub Pages (`[hooks] deploy` set to the GitHub plugin):** the person signs in with the code GitHub shows and publishes to `<user>.github.io`. If that repository exists, a window asks whether to replace it or use a new one; a taken name is reported when the plugin creates the repository, and the window opens again. Details are in the plugin's README.
- **First publish with seta (provided by Symbiosis Lab):** `moss env production <folder>` (or
  `staging`) **then** `moss publish <folder> --site-id=<name>` → publishes to
  `<name>.mosspub.com`. The order matters: without a prior explicit `moss env`,
  `publish` will not register a site, and `--site-id` alone silently does
  nothing. The hosting service can also refuse a new site with a site limit, including a limit of 0 when it is taking no new sites.
- **Refused as "<folder> isn't signed in to <address>":** the folder's key is
  not signed in, on a first publish or when the key is gone (a fresh git clone,
  say). `moss publish <folder> --email <address>` (plus `--site-id=<name>` on a
  first publish) emails a sign-in link, waits up to 15 minutes for it to be
  opened, then publishes. Ask the human which email the site belongs to first.
  Never pass `--email` unasked; it sends a real email.
- **Every publish after the first:** `moss publish <folder>` — the site id
  already lives in `.moss/state.toml`.
- **Refused because the live site is newer:** `moss publish` to mosspub.com hosting
  (`--prebuilt` included) refuses when the site was published from another
  copy of the folder after this copy's last publish. Bring this folder up to
  date with that copy (usually `git pull`) and publish again. `--overwrite-newer`
  undoes the other publish — use it only when the human says to. A
  `[hooks] deploy` plugin's destination is not checked.
- **Before publishing on routes that support a dry run (SFTP uses the check above):** `moss publish <folder> --dry-run`
  builds exactly as a publish builds (the build may use the network as any
  build does: plugins the flags allow, link previews from third-party sites), prints the pages added, edited and deleted and
  the addresses that would go offline, and stops. It uploads nothing and
  records nothing, and exits 1 where a publish would be refused by the checks it
  ran. It asks the server once, with the read a deploy starts with: whether
  this folder's key may publish its site (`Publishing:` in the text, `owner`
  in `--json`), and whether another copy published since. Not the owner
  refuses, with the `--email` fix; a newer publish from another copy refuses
  unless `--overwrite-newer`; no answer (offline, a skewed clock) says why and
  refuses nothing. The upload itself is not tried, so a passing dry run is not
  a promise the deploy goes ahead.
- **Refused because a page would go offline:** a page the human wrote (a markdown page, an HTML page, a notebook) that the site has served must not vanish unasked. When a build would stop serving one for a reason other than the human deleting its source (its address changed, an HTML page moved to another folder, an old address of a page stopped forwarding), `moss publish` and `--dry-run` list each page with its cause and refuse. Generated files and the folder's other files (pictures, stylesheets, scripts, downloads) never hold a publish; a file that was for members and would be open to everyone does. Keep the page working (for a moved page, add the printed `"/old/" = "/new/"` line under `[redirects]` in `.moss/config.toml`; past 20 pages, `moss publish <folder> --dry-run --json` lists every one, and its `redirects_to_add` holds the lines to paste; in that JSON, `refusal.kind` is one of `unresolved_inputs`, `missing_references`, `drafts_linked`, `links_in_cloud`, `links_in_flight`, `pending_derivations`, `build_unfinished`, `removals`, `stale_content`, `output_collision`, `no_environment`, `foreign_inputs`, `not_owner`, `stale_copy`; a setup failure prints `{"error"}` instead; an `output_path` is a file of the build output, an `address` is what a visitor asks for; with `--prebuilt`, which has no sources, every missing HTML page counts and the refused files are `transfer.removed_output_paths`), or pass `--accept-removals` — only when the human has said to lose those pages. A page listed as in a form's inbox (`in_inbox` in the JSON) is public although an inbox is private: ask the human whether to take it offline (accept) or keep it public (move its file out of the inbox); the flag accepts everything listed, not only that page. When no page embeds a picture that is still in the folder any more, moss keeps its `.webp` derivative's address as a redirect to the picture by itself, listed under `kept` in the dry run's JSON. An entry of your own for that address in `[redirects]` wins.
- **Custom domain:** `moss domain link <folder> example.com` (`www.example.com`
  works too) links the bare domain and `www`, and for a domain registered elsewhere
  prints the DNS records to type at the registrar: leave MX and other TXT records
  alone. Where the domain's DNS provider supports one-step setup it also prints a
  link (`connect` in `--json`, else null): give it to the human, since only they can
  sign in at their DNS provider to approve it. `moss domain status <folder> example.com` reads live DNS and the
  certificate and says what is left; it exits 0 when live, 3 while waiting, 4 if it
  failed. All three take `--json`. Only a registered domain of two labels is
  supported, not `blog.example.com`. `moss domain list <folder>` shows what is linked.
  Linking records the address as `url` under `[site]` in `.moss/config.toml`; a folder from before `url` existed has `domain` there instead, which is still read, and the two naming different hosts stops the build.
- **Shown inside another site:** mosspub.com hosting lets only the site itself frame its pages. To let another site show it in an `<iframe>`, list that site's origins under `[site]` in `.moss/config.toml`: `embeddable_on = ["https://example.org", "https://www.example.org"]` (`https://` and a host, at most 10), then publish. Removing the key and publishing again takes the permission back. Inside the frame the site's cookies are third-party, so reader sign-in and subscribing do not work there; public pages do.
- **Subscribers, visits and forms on another host:** `moss site sign-in <folder> --email <address>` signs the folder in to moss and uploads nothing: it mails that address a link, waits until it is opened and registers the site's name (`--name`, else from the folder's name; it can't be changed later). Publish where you like afterwards; the pages then carry the subscribe form, the visit counter and the request forms. A folder that is signed in already is asked nothing. Signing in chooses no host: `moss publish` still goes where `[hooks] deploy` says, and to moss with none.
- **Handing a site to another account:** `moss site transfer <folder> --to <email>` mails that address one link; accepting it moves the site to their account (its address, files, subscribers and history stay), and this folder's key can no longer publish it. When this same folder should keep publishing as the new owner, add `--keep-publishing`: the receiver can then also take this folder's key, on its own button, and the folder publishes as them from then on; it is refused when the key has also published another site of the sender's. Run it with `--dry-run` first; `--cancel` withdraws a pending transfer. A site billed through Stripe, or with a domain bought through moss linked, is refused. Ask the human for the address first: it sends a real email.
- **The site's records come home:** every publish, and `moss data pull <folder>` at any time, copies what the hosted site collected into `.moss/data/`: subscribers and their consent (`email/events.jsonl`), form entries (`forms/<scope>.csv`), comments with commenters' emails (`social/comment.jsonl`), bookings (`booking/bookings.jsonl`) and analytics (`events.jsonl`). These files hold your contacts' details and travel wherever you share the folder; they are never published.
- **Site built by another generator:** `moss publish <folder> --prebuilt=_site`
  skips `moss build` and uploads that directory as it is. Publish a moss site without `--prebuilt`: a folder moss built is sent this way without its drafts and its members-only pages. The publish is refused, and names the files, when the site online has letters, mailing lists or members' pages, because it would remove them.
- **Any other host:** set the site's address under `[site]` in `.moss/config.toml` (`url = "https://example.com/"`; `--site-url=` overrides it for one build), run `moss build <folder> --json`, then upload the folder it names as `output` yourself. Check the files before uploading. Older binaries can return a preview directory containing private files. The public output holds only what every visitor may read: no draft, no members-only version of a page, no letter to subscribers. Upload no other folder of the build, and make a script read `output` rather than a path of its own. If you uploaded a build of an earlier moss from a site with members-only pages, delete the folders `_gated` and `.moss-email` at the top of your site on your host. The address is required there because canonical URLs, `og:image`, the sitemap, and RSS are all absolute and otherwise derive from mosspub.com deployment state, which any other host never sets. A site served under a path gives the whole address (`url = "https://example.edu/~alice/"`): the build puts every link, picture, stylesheet and script it ships under `/~alice/`, so the output is uploaded as that folder's contents. A link starting with `/` is a page of this site; a page of another site on the same host (`/~bob/`) is linked by its full address. Flag details: `moss describe --json`.
