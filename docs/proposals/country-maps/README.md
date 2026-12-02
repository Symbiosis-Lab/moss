# Country maps: colour whole countries from a table

**Status:** In progress. Slices 1 to 3 have landed on develop. The borders now come from the site: moss ships no political shape, and a page names its own GeoJSON or TopoJSON file with `shapes:` (see "The site's own borders" below).

A site that rates or measures countries (a travel-risk desk, an NGO's country programmes, a lab's field sites by country) wants a world map with each country coloured by a value it owns and updates often, a legend, and the same rows as text for phones, screen readers and search. moss draws landscape maps of places today; it has no country shapes and no way to colour by a value. A country map is drawn equal-area in Equal Earth, on flat land made from the country shapes themselves, unlike moss's place maps (Patterson, over the landscape); see "Why its own drawing, not the landscape map" below for the reasons.

## The author's side

The data is a page whose body is a markdown table, the form an author already reads and edits:

```markdown
---
title: Risk levels
date: 2026-11-03
country_map:
  by: Level
  levels: [Low, Guarded, Elevated, High]
---
| Country | Level | Note |
|---|---|---|
| Mexico | Elevated | Avoid border crossings at night. |
| Japan | Low | |
```

- `country_map:` marks the page as a country map. `by` names the column whose value colours the country; `levels` lists that column's values in order, lowest first, which is both the colour ramp and the legend. The first column names the country. Any other column (here `Note`) is shown when a reader chooses the country.
- Each item in `levels` is a plain string or `{name, text}`. `text` is that level's default advice ("Take normal precautions."): when a country's row has nothing in its other columns, the panel shows its level's `text` instead.
- An optional `unrated: "<text>"` is what the panel shows for a country that has no row. Choosing such a country (uncoloured land) opens the panel with its name, a localised "Not rated" in place of the level, the `unrated` text if set, and the `action` link if set.
- `date:` is the day the values were last set. The map's stamp shows it ("As of 3 Nov 2026"), never the build day: a site rebuilt for another reason must not claim its data is new.
- The page renders as the map with its legend and stamp, followed by its own table. Any other page embeds it like any map: `![[Risk levels|style:map]]`, which draws the map, legend and stamp, followed by the rows grouped by level as a list.
- A cell may be blank: that country is listed in the text but not coloured. A country with no row is not coloured and not listed.

## What the build guarantees

- **Matching fails loudly.** The country column matches a feature of the site's `shapes:` files, ignoring case, accents and punctuation, by its code and then by its names (the properties read are a fixed list, so an unrelated property is never a match key). An unmatched name, a name two features share, a value not in `levels` and a country listed twice are each a build problem naming the page, row and value: a warning, and a failure under `--strict`. A country silently left blank is the worst failure this feature can have.
- **No borders of moss's own.** Which countries exist and where their lines run is the site's choice, in its `shapes:` file; moss draws the land under them from the landscape pack and no political line. A site that takes a point of view uses a file drawn from it, such as one of Natural Earth's point-of-view editions.
- **Offline, with its licence.** The site's file is read at build and never published; its credit, from a `NOTICE` beside it, goes into the map's `NOTICE.txt` with the land's.

## Why its own drawing, not the landscape map

moss's place maps draw a landscape (relief, rivers, sea floor, city labels) in Patterson's projection. A country map is a thematic map, and three reasons give it its own drawing:

1. **Equal area.** A choropleth compares areas by colour, so the projection must not inflate them. Patterson enlarges high latitudes, where Canada, Russia and Greenland would carry more colour than their share. The country map uses Equal Earth (Šavrič, Patterson and Jenny, 2018), the equal-area world projection made for this use. The landscape maps keep Patterson.
2. **One coastline.** The land is the landscape pack's, drawn under the site's countries in the land colour, so where a site's simplified coast and the pack's differ the gap reads as coast, not as a sliver of another colour.
3. **Legible colour.** Relief shading under a colour ramp changes how each level reads from place to place. The country map's land is one flat token.

Antarctica is not drawn and the frame runs from 84°N to 57°S, which removes a fifth of the height no country map of people's activity uses; a row naming Antarctica is a problem like any unmatched name. A faint graticule (every 30°) gives the projection its shape.

## Look and tokens

Inline SVG, one `<path>` per country, so light and dark themes follow live. Tokens, each with a light and dark default in moss's stylesheet:

- `--moss-country-land`: land with no value;
- `--moss-country-fill-low`, `--moss-country-fill-high`: the ends of the ramp; level *i* of *n* is mixed between them in OKLCH;
- `--moss-country-fill-1` … `--moss-country-fill-<n>`: set any one to override that step;
- `--moss-country-graticule`, and `--moss-country-chosen` for the chosen country's outline.

The tokens are read with their light default and a dark default under `[data-theme="dark"]`, so a site sets any of them on `:root`; `moss describe --json` lists them under `.custom_properties`. Every step must keep 3:1 against the land token in both themes (WCAG 1.4.11 non-text contrast; a test computes it for two to seven levels), and the legend names each level in text, so colour is never the only carrier. A map has at most seven levels, and a build problem names a page with more: more ordered steps than that cannot be told apart by colour. The default ramp is one warm hue, light to dark on the light theme and dark to light on the dark one, so order reads as magnitude; a test also holds adjacent steps apart in lightness.

## Choosing a country

A tap or click on a country, a click on a list row, and the address `#<country-slug>` all do the same thing: the country is outlined and a panel shows its name, level and other columns, with the as-of date. Esc, the panel's close button or a click on empty sea clears it. Keyboard users reach every country through the list, never through two hundred tab stops on the map. Without script, the list is the content and every row has its own anchor.

An optional `action` adds one link to the panel, with `{country}` replaced by the country's name, URL-encoded:

```yaml
country_map:
  by: Level
  levels: [Low, Guarded, Elevated, High]
  action: { label: "Request protection for this trip", link: "/book/?to={country}" }
```

## Slice 1

Data and matching, Equal Earth, the tokens, the map with legend and stamp, the list, the panel with its optional action, the hash, problems and `--strict`, `moss describe` and the guide.

Done means: a fixture table of about fifty countries builds strict with no problem; a misspelt name, a value outside `levels`, a duplicate row and a name two features share each fail `--strict` naming the row; the figure, legend and list agree; both themes pass the contrast rule; the page works at 390 px and in WebKit; the stamp shows the page's `date:`.

## Slice 2: hover, framing and the phone view

One rule under all of it: **hover previews, choosing commits.** A hover never moves the map, dims anything or opens the panel. Choosing (a tap or click on a country, a list row, a search result, or the address `#<country-slug>`) runs one action: the country is outlined, the map frames it, the panel opens, and the address takes the hash, so a rating can be sent as a link. Esc, the panel's close button or a click on empty sea returns the whole world.

- **Hover**, only where the device hovers (`@media (hover: hover)`; on touch a tap chooses at once, never a two-tap preview). A rated country lifts its colour one step and a small label shows beside the pointer, "NIGERIA · ELEVATED"; an unrated country lifts its land a shade and the label says "Not rated" (localised). The label stays inside the map, flips away from its edges, and never covers the panel. The map is not a tab stop per country; the keyboard path is search and the list.
- **The legend** answers "which countries are High?": hovering a level lifts every country at it and dims the rest; the list below groups the same countries by level, which is the keyboard's answer. Legend items are not tab stops.
- **Framing.** Choosing moves the map only as far as the region: the country is centred in the space beside the panel, at most 2.5 times the world view and never below it, so neighbours stay readable. The move eases over about 400 ms; with reduced motion it jumps. Reading the hash on load frames without animation.
- **The panel** sits over the map's right side on a wide screen. On a narrow screen (under 56rem) it is a sheet that rises from the bottom of the viewport, with a grabber, the close button and the action inside it.
- **The phone view.** Under 56rem the world is drawn wider than the screen inside a box that scrolls sideways (vertical swipes still scroll the page), so countries keep a tappable size; choosing scrolls the chosen country to the middle. Without script the box still scrolls and the list below is the content.
- **First view.** With script and without reduced motion, the levels fade in lowest first, once, the first time the map is a third in view. Without script every level shows in the still frame.

## Slice 3: search

A combobox above the map finds every country, rated or not, because a traveller types where they are going, not what was rated.

- It matches, ignoring accents and case, a country's names (Natural Earth `NAME`, `NAME_LONG`, `FORMAL_EN`), the alias list the build already uses (UK, USA, Ivory Coast, Burma), and major cities, which point to their country ("Lagos, Nigeria"). Cities come from Natural Earth's populated places, the same public-domain source, pinned in the countries manifest and cut by `scalerank` so the index stays small. Prefix matches rank before word-start matches.
- Results show at most six rows, each with its level swatch and level ("Nigeria · Elevated"; "Not rated"). Arrow keys move, Enter chooses the highlighted row (the first is highlighted as you type), Esc closes. It follows the ARIA combobox pattern, with a live count for screen readers. No match says so, with what was typed, and links to the list below the map.
- Choosing a result runs the same choose action as a tap.
- The build writes the index as its own JSON asset beside the shapes, fetched the first time the field gets focus, so the page carries none of it until someone searches.
- Without script the field is a link to the list.
- `search: false` under `country_map:` turns it off; it is on by default.

## The site's own borders

A page names its borders with `shapes:`, one file or a list, read from the site's root. One reader decodes GeoJSON and TopoJSON into features with a code, names and an optional parent, for the country map and for a place kind's region frames (`[terms.<kind>] shapes`) alike. `within:` became a filter: the features whose parent it names, by code or name, so it works for any country the file holds. Search lists the file's features by their names and code; the city list went with the built-in shapes. A feature the file marks as disputed (Natural Earth's `featurecla`) keeps the class `moss-country-disputed` for a theme to style, and is coloured, chosen and found like any other; its code is `brk_a3`, `code` or `id`, never its claimant's. Each page joins its rows after every page is read, so a changed shapes file needs no page parsed again.
