---
title: Bluesky
lang: zh-hans
url: bluesky
description: 把文章也发到你的 Bluesky 账号。
translationKey: docs-plugin-bluesky
builds_on: ["[[渠道]]"]
cover: false
---

青苔把你选的文章在你的 Bluesky 账号上也发一份，附上原文链接。

## 开始使用

Bluesky 还在预览中。要在青苔里看到它，先点齿轮 <img class="app-ico on-light" src="/assets/app/channel-bar-ico-settings.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-settings.dark.png" alt="" width="36" height="36">，再点**应用设置**，打开**预览功能**。

点[[青苔如何运作#渠道栏|渠道栏]]底部的 <img class="app-ico on-light" src="/assets/app/channel-bar-ico-add.light.png" alt="+" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-add.dark.png" alt="+" width="36" height="36">，再点 **Bluesky**。点**渠道**标签，再点**登录**。浏览器会打开 Bluesky 的页面，在那里登录并同意授权。**Account ID** 可以不填。

之后想发哪篇，就打开哪篇，点渠道栏里 Bluesky 的图标 <img class="app-ico is-logo" src="/assets/providers/bluesky.svg" alt="" width="20" height="20">，再点**发布** <img class="app-ico on-light" src="/assets/app/channel-bar-ico-publish.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-publish.dark.png" alt="" width="36" height="36">。网站上线后，青苔会自己把文章发过去。

## 发过去是什么样子

- **连标题和链接在内不超过 300 字符：**全文。
- **更长：**不发，除非写成一串帖子。

想把长文章发成一串帖子，就在各段之间单独写一行 <code class="whole">---</code>，上下各空一行。每段最多 300 字符。

会员专属页面只发所有人都能读到的部分。

## 改动或删除页面之后

改了页面，Bluesky 上的那份保持原样：青苔改不了 Bluesky 上的帖子。

删掉页面，Bluesky 上的那份还在，要到 Bluesky 上去删。

## 用自己的域名当用户名

在 Bluesky 里依次打开设置、账户、用户名、“我有自己的域名”，复制你的账号 ID，它以 `did:plc:` 开头。回到青苔，点齿轮，再点**渠道**，粘贴到 **Account ID**，再点**发布**。然后在 Bluesky 里把用户名换成你的域名。

## 做不到的事

- 不发图片。
- 自己架设的服务器上的账号无法登录。
- Bluesky 上的回复不会出现在你的网站上。

还有别的问题？[告诉我们](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=bug_report.yml&plugin=Bluesky)。
