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

[[Search on your site#AI and search engines|AI and search engines]] · [[Data files]] · [[Command line]]
