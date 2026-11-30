---
title: Plugins
url: plugins
uid: 1bcf1f9b
weight: 25
description: "Add what moss doesn't do yet."
translationKey: docs-extend
builds_on: ["[[How moss works]]"]
goes_on_to: ["[[When moss changes]]", "[[Build with an AI agent]]"]
---

A plugin is a small add-on that does something moss doesn't do by itself: bring in your posts from another service, publish to your own hosting, or send each post to a network moss doesn't know yet. For a different look you don't need one; a theme is enough ([[Themes]]).

You don't write a plugin yourself. Ask your AI agent to find or make one: "Design a website with moss: mosspub.com/start.md" ([[Build with an AI agent]]), then say what you want it to connect to. It keeps the plugin in your folder, with the rest of your site.

A plugin runs code on your computer, so moss asks before it does. When you open a folder that has plugins, the app asks **Trust "folder name"?** and lists them. **Trust** lets them run; **Open without plugins** leaves them off, and publishing waits until you trust the folder. **Stop trusting** in the settings turns them off again. Only trust a folder from someone you know.

## Where plugins show up

- Importing your posts from another service ([[Bringing a site in]]).
- Publishing your site to your own hosting ([[Hosting]]).
- Posting each new page to another network ([[Channels]]).
- Looking after a service such as analytics ([[Analytics]]).

A plugin that keeps a signing key for you, to prove a site or post is yours, keeps it outside your folder and out of git. Back it up, because it can't be recreated.

Details: [[Plugin reference]]
