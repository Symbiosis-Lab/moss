---
title: IPFS
lang: zh-hant
url: ipfs
description: 把網站放上一個人人都能保存副本的網路。
translationKey: docs-plugin-ipfs
builds_on: ["[[託管]]"]
cover: false
---

青苔會把你的網站放上 IPFS。在這個網路上，任何人都能保存一份你的網站，再傳給別人。

## 開啟

IPFS 還在預覽階段。要在青苔裡看到它，先按齒輪 <img class="app-ico on-light" src="/assets/app/channel-bar-ico-settings.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-settings.dark.png" alt="" width="36" height="36">，再按**應用程式設定**，打開**預覽功能**。

你需要一個 [Pinata](https://pinata.cloud) 帳號，由它讓網站保持在線上。

按齒輪，在**發佈**底下打開**託管**，按**新增託管…**，再按 **IPFS**。按**發佈** <img class="app-ico on-light" src="/assets/app/channel-bar-ico-publish.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-publish.dark.png" alt="" width="36" height="36">。青苔會要一把金鑰：到 Pinata 打開 **API Keys**，按 **New Key**，複製 JWT。貼到青苔，按 **Save & Deploy**。

## 改用自己的電腦

安裝 [IPFS Desktop](https://docs.ipfs.tech/install/ipfs-desktop/) 並打開。在青苔按齒輪，在**託管**底下的 **IPFS Provider** 輸入 `local`。這樣一來，只有在電腦開著、IPFS 也在執行時，網站才在線上。

## 你的網址

第一次發佈後，青苔會列出網站的幾個連結。分享 **dweb.link** 的那個。

每次發佈了改動，網站都會換一個新網址。舊網址仍顯示舊的版本。

IPFS 還不能用你自己的網域。

## 在那裡用不了的

- [[訂閱者|訂閱]]、[[表單]]、[[留言]]和[[流量統計|瀏覽次數]]。
- [[會員專屬頁面]]：不論是誰，都只看得到公開的部分。

## 不再使用時

網站會留在 IPFS 上。到 Pinata 刪掉它的檔案，每發佈過一次就有一份。如果有別人保存了副本，那份仍會在線上。

還有別的問題？[告訴我們](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=bug_report.yml&plugin=IPFS)。
