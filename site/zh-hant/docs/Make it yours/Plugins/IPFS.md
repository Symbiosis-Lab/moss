---
title: IPFS
lang: zh-hant
url: ipfs
translationKey: docs-plugin-ipfs
description: "把網站發到 IPFS，讓別人也能保存副本。"
builds_on: ["[[託管]]"]
---

把網站發到 IPFS，讓別人也能保存副本。

## 開啟

先開 [Pinata](https://pinata.cloud) 帳號。按齒輪，到**託管**新增 **IPFS**，並在青苔接上帳號。若改用自己的電腦，安裝 [IPFS Desktop](https://docs.ipfs.tech/install/ipfs-desktop/)，將 **IPFS Provider** 填成 `local`。

## 網站的網址

第一次發佈後可分享 **dweb.link** 的連結。只要內容有改動，新發佈就會有新網址；舊網址指向舊版本。

## 換網址或下架

使用本機時，電腦必須開機，IPFS 也必須保持執行。要停止 Pinata 保存網站，請刪除每次發佈的檔案。

## 使用前先知道

不能使用自己的網域，也不會有訂閱、表單、留言或流量統計。會員專屬頁面只顯示公開的部分。別人若保存了副本，你不能從自己的帳號刪掉它。

還有別的問題？[告訴我們](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=bug_report.yml&plugin=IPFS)。
