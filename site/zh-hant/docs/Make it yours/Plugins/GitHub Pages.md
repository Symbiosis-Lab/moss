---
title: GitHub Pages
lang: zh-hant
url: github-pages
translationKey: docs-plugin-github
description: "用自己的 GitHub 帳號託管網站。"
builds_on: ["[[託管]]"]
---

用自己的 GitHub 帳號託管網站。

## 開啟

準備 [GitHub 帳號](https://github.com/signup)。按齒輪，到**託管**新增 **GitHub Pages**，登入並授權。如果青苔提示缺少 Git，按**下載**。目前無法從 Windows 發佈。

## 網站的網址

網站預設放在公開的 `yourname.github.io` 儲存庫。如果你已有這個儲存庫，可以把原站換掉，也可以取一個新名稱，發到 `yourname.github.io/name`。如果資料夾已經是 GitHub 儲存庫，青苔會發到 `gh-pages` 分支。

## 換網址或下架

要使用自己的網域，打開儲存庫的 **Settings → Pages**，設定 **Custom domain**，再依 [GitHub 指示](https://docs.github.com/en/pages/configuring-a-custom-domain-for-your-github-pages-site)新增 DNS 記錄並重新發佈。

## 使用前先知道

GitHub 的單檔上限是 100 MB。刪除網頁不會抹掉儲存庫的歷史。要下架網站，在 **Settings → Pages** 的網址選單選 **Unpublish site**；檔案不會隨之刪除。

還有別的問題？[告訴我們](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=bug_report.yml&plugin=GitHub%20Pages)。
