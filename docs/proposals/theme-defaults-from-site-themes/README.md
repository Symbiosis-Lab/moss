# Three defaults site themes keep writing for themselves

Status: Proposed

Cleaning one large site theme turned up rules that every site with the same content would need, written against page addresses, picture file names or fences because moss gives the theme nothing better. Two smaller gaps from the same pass ship without a design, since they add no vocabulary a page or a theme reads beyond one option and one token: `dates:none` on a listing, and `--moss-picture-ground`. The three below change what an author writes or what a theme sees, so they are designed first.

## 1. A listing says which folder it holds

Today a listing's container carries `data-layout`, `data-list-axis`, `data-list-holds` and `data-list-has-covers`. Two listings of different folders with the same shape look the same to a theme. A site whose four archive pages each list a folder of past events as a dated grid of covers, and whose season pages list a folder of entries as a dated grid of covers, cannot give the archives their own column count without keying on the page's address (`body[data-path^="/archive/"]`) or wrapping each embed in a fence the page would not otherwise need.

Proposed: the container also carries `data-list-folder`, the listed folder's address in the form `body[data-path]` uses, with both slashes: `<div class="moss-cards" data-layout="grid" data-list-folder="/archive/talks/" …>`. A `depth:all` listing names the folder it starts from; the home page's own listing names `/`. The theme writes `.moss-cards[data-list-folder^="/archive/"]`, and the rule follows the listing to any page that embeds the folder.

Why the folder and not a word the author picks: a name the author writes (`list:archive`) is vocabulary a page carries only for its stylesheet, which the guide asks pages not to do. The folder is already the thing the author chose; the address is the one fact about it every page and theme agree on. A rename of the folder changes the attribute, as it changes every link to it, and `moss doctor` can report a theme selector that names a folder the site no longer has.

Rejected: the folder's `type:` or a field value. Not every folder declares one, and the case here is two folders of the same kind of page.

Questions for review: whether the attribute belongs on `.moss-cards` (beside its siblings) or on `.moss-cards-container`; whether a hand-picked `:::grid` of page references, which holds no folder, gets none (proposed: none).

## 2. A card whose words stand over its cover

A poster listing (one card, the season's latest, laid out as a poster with its title and dates over the picture) needs about a dozen theme rules today: the cover stretched to the card, the words positioned over it, a scrim under them, the colour of the words and the meta. They are written against the picture's file name, so the next season's poster loses the look.

Proposed: a listing style, `style:poster`. It draws the `grid` card markup unchanged (cover, then `.moss-card-content`), and `data-layout="poster"` lays the content over the bottom of the cover: the cover keeps `--moss-card-cover-ratio`, the words sit on a scrim of `--moss-poster-scrim` (a gradient from transparent to the dark end of the ink scale by default) in `--moss-poster-ink` (the light end), and a card with no cover falls back to the `grid` card. `![[/awards/comics/|style:poster,sort:date,limit:1,more:none]]` is the season poster with no theme rule; `limit:` above 1 gives a grid of posters.

Why a style and not a `covers:` value: `covers:only` is a filter on which pages list, and a second meaning on the same key would read as one. Every other card shape is a `style:` value.

Questions for review: whether the scrim should be measured from the cover (moss already takes each cover's dominant colour and tone) instead of a fixed gradient; whether `lead` should take it as a variant.

## 3. A page's hero picture available to the theme

A theme that repeats the hero's picture elsewhere on the page (as the page's ground behind a translucent band, say) has to name the picture's file in its stylesheet. It then loads the original file while the hero loads a resized one from its `srcset`, so the reader downloads the same picture twice, and the rule is wrong the day the author changes the picture.

Proposed: moss writes `--moss-hero-image: url("…")` in the `style` of `<body>` on a page with a hero picture, naming the same file the hero's `<img>` names in its `src`. The theme writes `background-image: var(--moss-hero-image)` on whatever element it likes. On `<body>` because a custom property only inherits downward, and the page's ground is above the hero.

The second download is avoided only when the theme's URL is the one the browser took from the `srcset`. Two ways to get that, for review:

- (a) The hero's `<img>` `src` and the property name the same, largest resized variant. A browser that picks a smaller candidate for a narrow screen still downloads twice there, but never the original.
- (b) The property is an `image-set()` of the hero's variants by resolution, and the hero's `srcset` is the same set by width. Closer, but the two selection rules differ, and Safari's `image-set()` support for `type()` is recent.

Recommended: (a), since a theme that uses the picture as a page ground is drawing it large, where the largest variant is the one the hero takes too.

Rejected: a hero option that tells moss to draw the ground itself. It is one site's composition; the property lets each theme compose its own.
