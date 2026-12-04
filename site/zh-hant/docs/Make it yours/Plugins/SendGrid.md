---
title: SendGrid
lang: zh-hant
url: sendgrid
translationKey: docs-plugin-sendgrid
description: "用自己的 SendGrid 帳號寄送電子報。"
builds_on: ["[[訂閱者]]"]
---

用自己的 SendGrid 帳號寄送電子報。

## 開啟

在 [SendGrid](https://sendgrid.com) 設定 **Sender Authentication**。開啟青苔的[[訂閱者]]，在**電子報服務**的更多服務中選 **SendGrid**，再回到服務列表選它。

## 設定帳號

打開 SendGrid 的 **API Keys**，建立名為 `moss` 的暫用金鑰，保留 **Full Access**。貼到青苔的 **API key** 並連接。選名單和寄件地址。青苔會另建一把權限較小的金鑰，然後刪除暫用的那把。

## 保留的資料

SendGrid 收到讀者的信箱、訂閱表單中的答案和寄給讀者的信件。你的名單保留在網站資料夾；從 SendGrid 取消訂閱的讀者，青苔也會同步標記。

## 使用前先知道

要切回青苔，到**訂閱者**中斷連接，再選青苔。SendGrid 裡的名單和 `moss delivery` 金鑰要去 SendGrid 刪除。

還有別的問題？[告訴我們](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=bug_report.yml&plugin=SendGrid)。
