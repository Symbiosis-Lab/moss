---
title: SendGrid
lang: zh-hant
url: sendgrid
description: 用你自己的 SendGrid 帳號寄電子報。
translationKey: docs-plugin-sendgrid
builds_on: ["[[訂閱者]]"]
cover: false
---

電子報改從你自己的 SendGrid 帳號寄出，不再由青苔寄。

## 先設定好 SendGrid

你需要一個能寄出電子報的 [SendGrid](https://sendgrid.com) 帳號，費用由 SendGrid 向你收取。在 SendGrid 打開 **Settings**，再打開 **Sender Authentication**，驗證你寄信用的地址，或是你的網域。

## 開啟

SendGrid 還在預覽階段。要在青苔裡看到它，先按齒輪 <img class="app-ico on-light" src="/assets/app/channel-bar-ico-settings.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-settings.dark.png" alt="" width="36" height="36">，再按**應用程式設定**，打開**預覽功能**。

1. 還沒有名單的話，先建一份（[[訂閱者#建立名單|訂閱者]]）。
2. 按齒輪，再按**訂閱者**。在**電子報服務**選**更多服務…**，再按 **SendGrid**。
3. 回到**訂閱者**，在**電子報服務**選 **SendGrid**。
4. 按**在 SendGrid 開啟 API Keys**。在那裡按 **Create API Key**，命名為 `moss`，保留 **Full Access**，再按 **Create & View**。
5. 複製金鑰，貼到青苔的 **API 金鑰**，按**連接**。
6. 選一份 SendGrid 裡的**名單**，或選**新名單**。再在**寄件人**選你的地址。

青苔會另建一把權限較小的金鑰自己用，並刪掉名為 `moss` 的那把。

## 哪些會到 SendGrid，哪些留在這裡

SendGrid 會收到讀者的電子郵件地址、他們在訂閱框裡對問題的回答，以及寄給他們的每一封信：你的電子報、確認訂閱的連結、歡迎信和登入連結。

你的名單留在你的資料夾裡。有人透過 SendGrid 取消訂閱，青苔也會在名單上標記。

## 不再使用時

按齒輪，再按**訂閱者**，按**中斷連接**，然後在**電子報服務**選青苔。名單還在，信件又會由青苔寄出。

SendGrid 會留著它那份。到那裡刪掉名單，並在 **API Keys** 刪掉名為 `moss delivery` 的金鑰。

還有別的問題？[告訴我們](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=bug_report.yml&plugin=SendGrid)。
