---
translationKey: docs-configuration
title: Configuration
url: configuration
order: 4
description: "Site settings, redirects and services."
builds_on: ["[[How moss works]]"]
uid: "35848180"
---

Settings in `.moss/config.toml` apply to the whole site. To change just one page, use [[Page properties reference|page properties]].

## Site and redirects

This site has a [[Search on your site|search box]]. Visitors who follow an old link to `/old-post/` reach the new page at `/writings/new-post/`.

```toml
[site]
url = "https://example.com/"
search = true

[redirects]
"/old-post/" = "/writings/new-post/"
```

## Services

### Comments

To host comments on your own Artalk server, set its address.

```toml
[services.comments]
enabled = true
server_url = "https://comments.example.com"
```

### Forms

[[Hosting|moss hosting]] receives [[Forms|form entries]] by default. For another service, set an endpoint.

```toml
[services.forms]
endpoint = "https://forms.example/f"
```

A form named `enquiry` posts to `https://forms.example/f/enquiry`. Set `enabled = false` to turn off forms.

To get a page in your private `Inbox` for each new `enquiry`, list the answers it may show by their field IDs. Every other answer stays out of the page.

```toml
[forms.enquiry]
publish_fields = ["organisation", "description"]
```

## Places on a map

To map the places your pages name in `location`, add this to `.moss/config.toml`:

```toml
[types.places]
type = "place"
properties = ["location"]
title = "Places"
```

Then give each place its coordinates in `.moss/places.toml`, a file you write yourself:

```toml
["Kyoto"]
lat = 35.0116
lng = 135.7681
precision = "city"
```

`precision` sets how exactly the map shows a place: `exact`, `city`, `region` or `country`. Without it, the map shows only the country. Each place gets a page with a map, and `/places/` shows them all. To also show a small map on every page that names a place, set `locator = "align-right"` under `[site]`.

[[Search on your site#AI and search engines|AI and search engines]] · [[Data files]] · [[Command line]]
