---
title: Page properties
url: page-properties
uid: 939e6b3e
order: 7
description: "Set how a page looks and where it shows up."
translationKey: docs-author-frontmatter
builds_on: ["[[Folders and pages]]"]
goes_on_to: ["[[Sites in several languages]]", "[[Templates]]"]
---

The body is what your page says. Page properties tell moss how to show it, where to list it, and who can read it. Change them in the row of chips above the page in the editor.

## Properties and values

In `stage: Open`, the property is `stage` and its value is `Open`. A property’s type determines how you edit it. A date has a calendar. A choice has a menu.

To offer two choices, add this to `.moss/config.toml`.

```toml
[properties.stage]
type = "choice"
of = ["Open", "Closed"]
```

Add `stage: Open` to a page or template. To see open and closed projects together under separate headings, write `![[Projects/|group:stage]]`. This only changes that listing.

To give each person a page of their own, collect the names in `author` and `editor` under a shared type.

```toml
[types.people]
properties = ["author", "editor"]
```

A person who wrote one article and edited another gets one page with both credits. Two people who share an identical name will also share a page. Use distinct names if they need separate pages.

## Change, add and remove

Click the **Date** chip and set another day. [▶](#scene=change-date)

Right-click a chip and choose **Remove setting**. [▶](#scene=remove-field)

Press **+** at the end of the row, choose **Show in Nav**, and click it until it shows ✓. [▶](#scene=show-in-nav)

The page is now in your site's menu. To find a setting in the list, type part of its name.

## What you can set

- **Date**: when it was published.
- **Description**: the summary in lists, search results and link previews. Its picture: [[Media and files#Link preview picture|Link preview picture]].
- **Cover**: the picture that stands for it in lists ([[Media and files]]).
- **Tags**: each tag gets a page that lists everything with it.
- **URL**: a short address that stays when you rename the page.
- **Search engines**: off asks them to skip the page, and leaves it out of your own lists, feeds and search ([[AI and search engines]]).

**Draft**, **Listed** and the menu properties are in [[Folders and pages]]. To limit who can read a page, see [[Members-only pages]].

On a folder's home page, **Sort** sets the order of its pages and **Child Layout** how they're shown.

Leave **Sort** unset to pin a few pages without losing the date order of the rest. Give the pinned pages **Order** numbers in the folder you're listing. The lowest number comes first, above any year headings. Once at least half the pages have numbers, the list reads like a course outline and hides its dates and year headings. A page listed from another folder doesn't bring its number with it unless you choose **Sort → Order**.

## A setting of your own

In moss
: \+ after the chips › type a name, such as Venue › New setting › Text, Number, Date, Link or Page › Add

What you fill in shows on the page, and every page's **+** list now has the setting.

Details: [[Page properties reference]]
