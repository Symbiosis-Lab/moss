---
title: X
lang: zh-hant
url: x
description: 你的貼文和文章先寫進 X，由你送出。
translationKey: docs-plugin-x
builds_on: ["[[管道]]"]
cover: false
---

青苔會把你選的文章寫進 X，每篇都附上回到網站的連結，再由你在那裡按下發佈。

## 開啟

X 還在預覽階段。要在青苔裡看到它，先按齒輪 <img class="app-ico on-light" src="/assets/app/channel-bar-ico-settings.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-settings.dark.png" alt="" width="36" height="36">，再按**應用程式設定**，打開**預覽功能**。

按[[青苔如何運作#管道欄|管道欄]]底部的 <img class="app-ico on-light" src="/assets/app/channel-bar-ico-add.light.png" alt="+" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-add.dark.png" alt="+" width="36" height="36">，再按 **X**。切到**管道**分頁，按**登入**。X 的登入頁面會在青苔裡打開，登入後就會關上。

之後，每篇想貼過去的文章：打開它，按管道欄裡 X 的圖示 <img class="app-ico is-logo on-light" src="/assets/providers/x.svg" alt="" width="20" height="20"><img class="app-ico is-logo on-dark" src="/assets/providers/x-dark.svg" alt="" width="20" height="20">，再按**發佈** <img class="app-ico on-light" src="/assets/app/channel-bar-ico-publish.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-publish.dark.png" alt="" width="36" height="36">。網站上線以後，X 會在青苔裡打開，貼文已經寫好。**要等你按下 X 自己的發佈按鈕，才會送出。**送出後關掉 X。

## 貼出去的樣子

- **連同標題和連結不超過 280 字元：**整篇貼出。一個連結算 23 字元，一個表情符號或中文字算 2 字元。
- **更長：**如果你的帳號有文章功能（X Premium），會放進 X 的文章編輯器，由你在那裡發佈。沒有的話，就是一則附標題、描述和連結的貼文。

描述寫在[[頁面屬性]]裡。會員專屬頁面只會貼出所有人都能讀的部分。

要把長文貼成串文，就在各段之間單獨寫一行 <code class="whole">---</code>，上下各空一行。每段最多 280 字元。只有第一段會寫進 X。貼出後關掉 X，再在青苔按**複製文字**，把其餘各段貼成回覆。

發佈文章前，先確認圖片都在。如果你先關掉 X，草稿會留在那裡。

如果青苔沒辦法把文章填進編輯器，會改成把文章顯示給你：按 **Copy and open X**，再貼到那裡。

## 修改或刪除頁面時

改了頁面再按**發佈**，文章的草稿會重新填入新的內容。貼文或串文則會在 X 裡再打開一次，變成新的一則：只想留下第一則，關掉 X 就好。

刪了頁面，X 上那份還在，要到 X 自己刪。

## 做不到的事

- 貼文和串文裡的圖片不會送出，只有文章裡的會，而且 AVIF 和 SVG 不會送出。
- 不會送出頁面的封面。
- X 上的回覆不會回到你的網站。

還有別的問題？[告訴我們](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=bug_report.yml&plugin=X)。
