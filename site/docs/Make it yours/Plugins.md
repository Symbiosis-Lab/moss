---
title: Plugins
url: plugins
uid: 1bcf1f9b
order: 25
description: "Add what moss doesn't do yet."
translationKey: docs-extend
builds_on: ["[[How moss works]]"]
goes_on_to: ["[[When moss changes]]", "[[Build with an AI agent]]"]
---

A plugin adds something moss doesn't do by itself.

## Add one

In moss
: Settings (the gear) › App Settings › Preview features
: Settings (the gear) › + Install plugin

Plugins are unfinished, so moss lists them only with **Preview features** on. The page has hosts for your site ([[Hosting]]), networks to post to ([[Channels]]), newsletter services ([[Subscribers]]) and tools. Click one to add it.

A plugin can also be written for your site alone ([[Plugin reference]]), and an AI agent can do that for you ([[Build with an AI agent]]).

## A folder from someone else

In moss
: To change your answer: Settings › + Install plugin › Trust or Stop trusting

A plugin runs code on your computer, so moss asks **Trust "folder name"?** when you open a folder that came with plugins. Only trust a folder from someone you know. **Open without plugins** leaves them off; if one of them publishes the site, **Publish** waits until you trust the folder.

## Keys and passwords

Some plugins sign what they publish with a key, as IPFS does to keep your site at one address. moss keeps the key in your folder, in the hidden folder .moss/keys. It can't be made again, so back it up. Git leaves it out; a cloud drive copies it with the rest, also to anyone you share the folder with.

Passwords and sign-ins stay on your computer, outside the folder.

Details: [[Plugin reference]]

Yours isn't here? [Ask for it](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=service_request.yml). [[What's coming]].
