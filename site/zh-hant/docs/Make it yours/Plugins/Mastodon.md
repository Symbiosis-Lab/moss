---
title: Mastodon
lang: zh-hant
url: mastodon
description: 把你的文章也發一份到你的 Mastodon 帳號。
translationKey: docs-plugin-mastodon
builds_on: ["[[管道]]"]
cover: false
---

青苔會把你選的文章，在你的 Mastodon 帳號上也發一份，並附上回到網站的連結。

## 開始使用

Mastodon 還在預覽階段。要在青苔裡看到它，先按齒輪 <img class="app-ico on-light" src="/assets/app/channel-bar-ico-settings.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-settings.dark.png" alt="" width="36" height="36">，再按**應用程式設定**，打開**預覽功能**。

按[[青苔如何運作#管道欄|管道欄]]底部的 <img class="app-ico on-light" src="/assets/app/channel-bar-ico-add.light.png" alt="+" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-add.dark.png" alt="+" width="36" height="36">，再按 **Mastodon**。按**管道**分頁，再按**登入**，輸入你的伺服器，然後再按一次**登入**。瀏覽器會打開你的伺服器頁面，在那裡核准青苔。**Account** 可以留空。

<figure class="app-shot">
<video class="app-clip on-light" src="/assets/app/add-mastodon.zh-hant.light.mp4" poster="/assets/app/add-mastodon.zh-hant.light.webp" width="1152" height="864" controls muted loop playsinline preload="none" aria-label="指標按下管道欄的 +，再按 Mastodon、管道分頁和登入；輸入 mastodon.social，按登入，帳號名稱就出現了。"></video>
<video class="app-clip on-dark" src="/assets/app/add-mastodon.zh-hant.dark.mp4" poster="/assets/app/add-mastodon.zh-hant.dark.webp" width="1152" height="864" controls muted loop playsinline preload="none" aria-label="指標按下管道欄的 +，再按 Mastodon、管道分頁和登入；輸入 mastodon.social，按登入，帳號名稱就出現了。"></video>
</figure>

之後想發哪一篇，就打開那一篇，按管道欄裡 Mastodon 的圖示 <img class="app-ico is-logo" src="/assets/providers/mastodon.svg" alt="" width="20" height="20">，再按**發佈** <img class="app-ico on-light" src="/assets/app/channel-bar-ico-publish.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-publish.dark.png" alt="" width="36" height="36">。

## 發過去的樣子

<!-- figure:mastodon-posts -->
<figure class="fan-out" data-width>
<div class="fan-out__posts"><svg viewBox="0 0 342 298" role="img" aria-label="連標題和連結在內不超過 500 字元：全文"><rect x=".6" y=".6" width="340.8" height="276.8" rx="14"/><circle cx="29" cy="25" r="10"/><path class="b" d="M48 21h70"/><path class="t" d="M48 31h48"/><text x="18" y="62">The Sick Rose</text><text x="18" y="80">O Rose thou art sick.</text><text x="18" y="98">The invisible worm,</text><text x="18" y="116">That flies in the night</text><text x="18" y="134">In the howling storm:</text><text x="18" y="170">Has found out thy bed</text><text x="18" y="188">Of crimson joy:</text><text x="18" y="206">And his dark secret love</text><text x="18" y="224">Does thy life destroy.</text><text class="link" style="font-size:11px" x="18" y="260">williamblake.art/…/the-sick-rose</text><text class="name" x="1" y="293">連標題和連結在內不超過 500 字元：全文</text></svg><svg viewBox="0 0 342 190" role="img" aria-label="超過 500 字元：標題、描述和連結"><rect x=".6" y=".6" width="340.8" height="168.8" rx="14"/><circle cx="29" cy="25" r="10"/><path class="b" d="M48 21h70"/><path class="t" d="M48 31h48"/><text x="18" y="62">The Tyger</text><text x="18" y="98">Tyger Tyger, burning bright, / In the forests</text><text x="18" y="116">of the night.</text><text class="link" style="font-size:11px" x="18" y="152">williamblake.art/…/the-tyger</text><text class="name" x="1" y="185">超過 500 字元：標題、描述和連結</text></svg></div>
</figure>
<!-- /figure -->

描述在[[頁面屬性]]裡寫。會員專屬頁面只會發出所有人都能讀的部分。

想把長文章發成一串嘟文，就在各段之間單獨寫一行 <code class="whole">---</code>，上下各空一行。每段最多 500 字元。

## 改動或刪除頁面之後

改了頁面再按**發佈**，Mastodon 上那一份也會跟著改。但如果短文章改到超過 500 字元，或一串嘟文的段數變了，那一份就維持原樣。

刪掉頁面，Mastodon 上那一份還會留著，要到 Mastodon 上自己刪。

## 做不到的事

- 圖片不會發出去。
- 發出去的嘟文一律公開。
- Mastodon 上的回覆不會出現在你的網站上。

還有別的問題？[告訴我們](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=bug_report.yml&plugin=Mastodon)。
