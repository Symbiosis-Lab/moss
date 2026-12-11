---
title: Plugins
url: plugins
uid: 1bcf1f9b
order: 25
description: "Extend what moss can do, right from your site folder."
translationKey: docs-extend
builds_on: ["[[How moss works]]"]
goes_on_to: ["[[Hosting]]", "[[Channels]]"]
---

moss is designed so anyone can extend it. A plugin can be as simple as a JavaScript file and a manifest in your site's plugin folder. The manifest tells moss what to run and what the plugin adds.

moss runs the script in a sandbox and gives it APIs for tasks like publishing to another host. The plugin can also declare things moss shows in the app, like its own settings or new page properties.

## Add one

In moss
: Settings (the gear) › App Settings › Preview features
: Settings (the gear) › + Install plugin

Plugins are unfinished, so moss lists them only with **Preview features** on. The page has hosts for your site ([[Hosting]]), networks to post to ([[Channels]]), newsletter services ([[Subscribers]]) and tools. Click one to add it. [▶](#scene=settings-preview-features)

If you need a plugin just for your site, you can write one or [[Build with an AI agent|ask an AI agent to write it]].

## A folder from someone else

In moss
: To change your answer: Settings › + Install plugin › Trust or Stop trusting

A plugin runs code on your computer, so moss asks **Trust "folder name"?** when you open a folder that came with plugins. Only trust a folder from someone you know. **Open without plugins** leaves them off; if one of them publishes the site, **Publish** waits until you trust the folder.

## Keys and passwords

Some plugins sign what they publish with a key, as IPFS does to keep your site at one address. moss keeps the key in your folder, in the hidden folder .moss/keys. It can't be made again, so back it up. Git leaves it out; a cloud drive copies it with the rest, also to anyone you share the folder with.

Passwords and sign-ins stay on your computer, outside the folder.

Details: [[Plugin reference]]

Yours isn't here? [Ask for it](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=service_request.yml). [[What's coming]].
