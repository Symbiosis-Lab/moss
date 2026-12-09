---
title: GitHub Pages
lang: zh-hant
url: github-pages
description: 網站放在你自己的 GitHub 帳號裡。
translationKey: docs-plugin-github
builds_on: ["[[託管]]"]
cover: false
---

青苔會把你的網站放上 GitHub Pages，用的是你自己的 GitHub 帳號。

## 開啟

GitHub Pages 還在預覽階段。要在青苔裡看到它，先按齒輪 <img class="app-ico on-light" src="/assets/app/channel-bar-ico-settings.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-settings.dark.png" alt="" width="36" height="36">，再按**應用程式設定**，打開**預覽功能**。

你需要一個 [GitHub 帳號](https://github.com/signup)。從 Windows 還不能發佈。

按齒輪，在**發佈**底下打開**託管**，按**新增託管…**，再按 **GitHub**。按**發佈** <img class="app-ico on-light" src="/assets/app/channel-bar-ico-publish.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-publish.dark.png" alt="" width="36" height="36">，再按 **Sign in to GitHub**。青苔會顯示一組代碼，瀏覽器也會打開 GitHub：在那裡輸入代碼，授權給青苔。GitHub 會要求存取你所有的儲存庫；青苔只會寫入放網站的那一個。

如果青苔說需要 Git，按 **Download**。

## 你的網址

網站會在 `yourname.github.io`，放在青苔替你建立的同名公開儲存庫裡。

如果你已經有這個儲存庫，青苔會問網站要放在哪裡。**Deploy to yourname.github.io** 會取代那裡現有的網站。也可以輸入一個名稱，按 **Create & Deploy**：網站就會在 `yourname.github.io/name`。

如果你的資料夾本來就是 GitHub 上的儲存庫，網站會放進它的 `gh-pages` 分支。

想用自己的網域，就在 GitHub 打開這個儲存庫，按 **Settings**，再按 **Pages**，填入 **Custom domain**。要在買網域的地方加哪些紀錄，見 GitHub 的[說明](https://docs.github.com/en/pages/configuring-a-custom-domain-for-your-github-pages-site)。然後再按一次**發佈**。

## 要知道的事

- 在青苔以外的託管上，哪些功能能用，見[[託管#換個地方託管|託管]]。
- 網址像 `yourname.github.io/name` 這樣時，[[會員專屬頁面]]不論是誰，都只看得到公開的部分。
- 刪掉的頁面會從網站上消失，但任何人仍能在儲存庫的歷史紀錄裡找到它。
- 網站裡有超過 100 MB 的檔案，就無法發佈。

## 不再使用時

網站會留在 GitHub 上。要撤下，就打開儲存庫的 **Settings**，再按 **Pages**，按網址旁的三個點，選 **Unpublish site**。檔案會留在儲存庫裡，直到你刪掉為止。

還有別的問題？[告訴我們](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=bug_report.yml&plugin=GitHub%20Pages)。
