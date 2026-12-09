---
title: Mastodon
lang: zh-hans
url: mastodon
description: 把文章也发到你的 Mastodon 账号。
translationKey: docs-plugin-mastodon
builds_on: ["[[渠道]]"]
cover: false
---

青苔把你选的文章在你的 Mastodon 账号上也发一份，附上原文链接。

## 开始使用

Mastodon 还在预览中。要在青苔里看到它，先点齿轮 <img class="app-ico on-light" src="/assets/app/channel-bar-ico-settings.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-settings.dark.png" alt="" width="36" height="36">，再点**应用设置**，打开**预览功能**。

点[[青苔如何运作#渠道栏|渠道栏]]底部的 <img class="app-ico on-light" src="/assets/app/channel-bar-ico-add.light.png" alt="+" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-add.dark.png" alt="+" width="36" height="36">，再点 **Mastodon**。点**渠道**标签，再点**登录**，填上你的服务器，再点一次**登录**。浏览器会打开你服务器的页面，在那里同意授权。**Account** 可以不填。

<figure class="app-shot">
<video class="app-clip on-light" src="/assets/app/add-mastodon.zh-hans.light.mp4" poster="/assets/app/add-mastodon.zh-hans.light.webp" width="1152" height="864" controls muted loop playsinline preload="none" aria-label="指针点渠道栏的 +，点 Mastodon，再点渠道标签和登录；填入 mastodon.social，再点登录，账号名出现。"></video>
<video class="app-clip on-dark" src="/assets/app/add-mastodon.zh-hans.dark.mp4" poster="/assets/app/add-mastodon.zh-hans.dark.webp" width="1152" height="864" controls muted loop playsinline preload="none" aria-label="指针点渠道栏的 +，点 Mastodon，再点渠道标签和登录；填入 mastodon.social，再点登录，账号名出现。"></video>
</figure>

之后想发哪篇，就打开哪篇，点渠道栏里 Mastodon 的图标 <img class="app-ico is-logo" src="/assets/providers/mastodon.svg" alt="" width="20" height="20">，再点**发布** <img class="app-ico on-light" src="/assets/app/channel-bar-ico-publish.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-publish.dark.png" alt="" width="36" height="36">。

## 发过去是什么样子

<!-- figure:mastodon-posts -->
<figure class="fan-out" data-width>
<div class="fan-out__posts"><svg viewBox="0 0 342 298" role="img" aria-label="连标题和链接在内不超过 500 字符：全文"><rect x=".6" y=".6" width="340.8" height="276.8" rx="14"/><circle cx="29" cy="25" r="10"/><path class="b" d="M48 21h70"/><path class="t" d="M48 31h48"/><text x="18" y="62">The Sick Rose</text><text x="18" y="80">O Rose thou art sick.</text><text x="18" y="98">The invisible worm,</text><text x="18" y="116">That flies in the night</text><text x="18" y="134">In the howling storm:</text><text x="18" y="170">Has found out thy bed</text><text x="18" y="188">Of crimson joy:</text><text x="18" y="206">And his dark secret love</text><text x="18" y="224">Does thy life destroy.</text><text class="link" style="font-size:11px" x="18" y="260">williamblake.art/…/the-sick-rose</text><text class="name" x="1" y="293">连标题和链接在内不超过 500 字符：全文</text></svg><svg viewBox="0 0 342 190" role="img" aria-label="超过 500 字符：标题、描述和链接"><rect x=".6" y=".6" width="340.8" height="168.8" rx="14"/><circle cx="29" cy="25" r="10"/><path class="b" d="M48 21h70"/><path class="t" d="M48 31h48"/><text x="18" y="62">The Tyger</text><text x="18" y="98">Tyger Tyger, burning bright, / In the forests</text><text x="18" y="116">of the night.</text><text class="link" style="font-size:11px" x="18" y="152">williamblake.art/…/the-tyger</text><text class="name" x="1" y="185">超过 500 字符：标题、描述和链接</text></svg></div>
</figure>
<!-- /figure -->

描述在[[页面属性]]里写。会员专属页面只发所有人都能读到的部分。

想把长文章发成一串嘟文，就在各段之间单独写一行 <code class="whole">---</code>，上下各空一行。每段最多 500 字符。

## 改动或删除页面之后

改了页面，再点**发布**，Mastodon 上的那份也会跟着改。但如果短文章改到超过 500 字符，或者一串嘟文的段数变了，那份就保持原样。

删掉页面，Mastodon 上的那份还在，要到 Mastodon 上去删。

## 做不到的事

- 不发图片。
- 发过去的嘟文都是公开的。
- Mastodon 上的回复不会出现在你的网站上。

还有别的问题？[告诉我们](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=bug_report.yml&plugin=Mastodon)。
