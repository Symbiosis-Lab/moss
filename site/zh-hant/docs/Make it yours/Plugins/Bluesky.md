---
title: Bluesky
lang: zh-hant
url: bluesky
description: 你的文章，在 Bluesky 帳號上也貼一份。
translationKey: docs-plugin-bluesky
builds_on: ["[[管道]]"]
cover: false
---

青苔會把你選的文章，在你的 Bluesky 帳號上也貼一份，每篇都附上回到網站的連結。

## 開啟

Bluesky 還在預覽階段。要在青苔裡看到它，先按齒輪 <img class="app-ico on-light" src="/assets/app/channel-bar-ico-settings.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-settings.dark.png" alt="" width="36" height="36">，再按**應用程式設定**，打開**預覽功能**。

按[[青苔如何運作#管道欄|管道欄]]底部的 <img class="app-ico on-light" src="/assets/app/channel-bar-ico-add.light.png" alt="+" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-add.dark.png" alt="+" width="36" height="36">，再按 **Bluesky**。切到**管道**分頁，按**登入**。瀏覽器會打開 Bluesky 的頁面，在那裡登入並授權給青苔。**Account ID** 可以留白。

之後，每篇想貼過去的文章：打開它，按管道欄裡 Bluesky 的圖示 <img class="app-ico is-logo" src="/assets/providers/bluesky.svg" alt="" width="20" height="20">，再按**發佈** <img class="app-ico on-light" src="/assets/app/channel-bar-ico-publish.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-publish.dark.png" alt="" width="36" height="36">。網站上線以後，青苔會自動把文章貼出去。

## 貼出去的樣子

- **連同標題和連結不超過 300 字元：**整篇貼出。
- **更長：**不會貼出，除非寫成串文。

要把長文貼成串文，就在各段之間單獨寫一行 <code class="whole">---</code>，上下各空一行。每段最多 300 字元。

會員專屬頁面只會貼出所有人都能讀的部分。

## 修改或刪除頁面時

改了頁面，Bluesky 上那份維持原樣：青苔沒辦法編輯 Bluesky 上的貼文。

刪了頁面，Bluesky 上那份還在，要到 Bluesky 自己刪。

## 用自己的網域當帳號代碼

在 Bluesky 依序打開設定、帳號、帳號代碼、「我有自己的網域」，複製你的帳號 ID，它以 `did:plc:` 開頭。回到青苔，按齒輪，再按**管道**，貼到 **Account ID**，然後按**發佈**。最後在 Bluesky 把帳號代碼換成你的網域。

## 做不到的事

- 不會貼出圖片。
- 自架伺服器上的帳號無法登入。
- Bluesky 上的回覆不會回到你的網站。

還有別的問題？[告訴我們](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=bug_report.yml&plugin=Bluesky)。
