---
title: Members-only pages
url: members
uid: "16544c3b"
weight: 19
description: "Pages for your subscribers."
builds_on:
  - "[[Subscribers]]"
  - "[[Page settings]]"
---

Some pages are just for the people on your list. Add one line to a page's settings, and everyone else sees its title, its description and a subscribe box:

```yaml
---
title: Studio notes
members: subscribers
---
```

Readers open members-only pages by subscribing, and unsubscribing closes them again. The page keeps one address for everyone.

## A public opening

To show the start of a page to everyone, put `<!--members-only-->` where the members' part begins. Without it, none of the text is public. Your whole page stays in your folder either way.

## A whole folder

To make every page in a folder members-only, set it once on the folder's home page:

```yaml
---
title: Studio
cascade:
  members: subscribers
---
```

A page inside that sets `members: public` is open to everyone.

## Who can join

Anyone can subscribe and read, unless you'd rather choose. With this in `.moss/config.toml`, only readers already on your list, the ones you added or imported, can open members-only pages:

```toml
[members]
join = "invite"
```

## Where it works

Members-only pages need a host that checks who's subscribed, so they work on sites published with moss; on another host, everyone sees the public version. Search, feeds, listings and embeds show the public version too. If a publish would open a page that was members-only to everyone, moss asks first.
