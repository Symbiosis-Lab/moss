---
uid: 459c04e5
title: Hand-Picked Summary Cards
---

`:::grid {.summary}` renders a hand-picked set of pages as SUMMARY cards — the same full-measure rows a folder listing with `children_style: summary` emits, through the same card emitter and the same `.moss-cards[data-layout="list"]` container. The cells stay in the author's order: no sort, no folder/article separation, no year grouping, no "More →" link.

:::grid {.summary}
[Great River Crossing Timetables](cards/river-crossings/)
+++
[Coastal Cloud Sketches](cards/coastal-clouds/)
+++
[Glass Floats](cards/glass-floats/)
+++
[Tall Lighthouses](cards/tall-lighthouses/)
:::

A column count is dropped — a summary card is a full-measure row, and two side by side is a grid card.

:::grid 3 {.summary}
[Storm Lantern Activity](cards/storm-lantern/)
:::

`{.no-cards}` wins: it says "do not convert my cells", which is stronger than "convert them into this shape".

:::grid 1 {.summary .no-cards}
[Great River Crossing Timetables](cards/river-crossings/)
:::
