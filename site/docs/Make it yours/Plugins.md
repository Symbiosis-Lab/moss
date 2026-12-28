---
title: Plugins
url: plugins
uid: 1bcf1f9b
order: 25
description: "Connect your site to a host, a newsletter service or a social network."
translationKey: docs-extend
builds_on: ["[[How moss works]]"]
goes_on_to: ["[[Hosting]]", "[[Channels]]"]
---

To send posts to a social network when you publish, install its plugin. Plugins can also publish to another host or add page settings.

## Add one

In moss
: Settings (the gear) › + Install plugin

Choose a host, network, newsletter service or tool.

To write a plugin, start with a [[Plugin reference#A minimal plugin|manifest and a JavaScript file]] or [[Build with an AI agent|ask an agent]].

## Preview features

To see plugins still in testing, turn on **Preview features** in **Settings › App Settings**.

## A folder from someone else

In moss
: To change your answer: Settings › + Install plugin › Trust or Stop trusting

A plugin runs code on your computer, so moss asks **Trust "folder name"?** when you open a folder that came with plugins. If you don’t trust the source, choose **Open without plugins**. If a plugin publishes the site, **Publish** waits until you trust the folder.

## Keys and passwords

Some plugins use a private key to sign what they publish. IPFS needs the same key to keep your site at the same address.

Back up `.moss/keys/`. Lost keys can’t be recovered. Git ignores this folder, but a cloud drive may share it with everyone who has access to your site folder.

Passwords and sign-ins stay on your computer, outside the folder.

[[Plugin reference]]

Yours isn't here? [Ask for it](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=service_request.yml).
