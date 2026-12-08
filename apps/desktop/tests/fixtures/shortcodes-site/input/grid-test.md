---
uid: cd990b76
title: Grid Use Cases
content_width: wide
---

The grid patterns this fixture covers. Cover cards are demonstrated in the [Cards](cards/) subfolder using children_style: grid.

## 1. Keeper portraits (:::grid 3)

3-column, linked image + linked heading. No cover card restructuring — site CSS controls appearance.

:::grid 3
[![](assets/portrait1.png)](https://example.com)

### [Ada Lin](https://example.com)
---
[![](assets/portrait2.jpg)](https://example.com)

### [Tom Reyes](https://example.com)
---
[![](assets/portrait3.jpeg)](https://example.com)

### [Mei Wong](https://example.com)
:::

## 2. Text-only cards (:::grid 2)

2-column, bold heading + text, no images.

:::grid 2
**Harbor Walls & Winter Storms**

How high should the harbor wall be?
---
**Boat Repair**

How can a small boat come through wind, ice, and tide?
---
**Harbor Ledger**

What drives the price of rope?
---
**Lamp & Oil**

What role does oil play in an old lamp?
:::

## 3. Asymmetric bio cards (:::grid 2 1:2)

2-column with 1:2 ratio. Image in narrow left column, bio text in wider right column.

:::grid 2 1:2
![](assets/portrait1.png)
---
**Nell Vale**
| Head Keeper

Nell repaints the channel markers each spring and keeps the key to the fog bell, which rings twice when the fog lifts.
---
![](assets/portrait2.jpg)
---
**Cora Mills**
| Assistant Keeper

Cora focuses on lamps and the oil they burn. Cora combines night watches and careful ledgers.
:::

## 4. Empty first cell (:::grid 2 1:2)

2-column with 1:2 ratio, first cell empty (person has no photo).

:::grid 2 1:2
---
**Ned Hale**
| Apprentice

Ned is in a second winter at the light. The work is in clockwork lenses and their care.
:::
