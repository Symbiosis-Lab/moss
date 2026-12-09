---
title: IPFS
lang: zh-hans
url: ipfs
description: 把网站放到一个人人都能保存副本的网络上。
translationKey: docs-plugin-ipfs
builds_on: ["[[托管]]"]
cover: false
---

青苔把你的网站放到 IPFS 上。在这个网络里，谁都可以保存一份你的网站，再传给别人。

## 开始使用

IPFS 还在预览中。要在青苔里看到它，先点齿轮 <img class="app-ico on-light" src="/assets/app/channel-bar-ico-settings.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-settings.dark.png" alt="" width="36" height="36">，再点**应用设置**，打开**预览功能**。

你需要一个 [Pinata](https://pinata.cloud) 账号，由它让网站一直在线。

点齿轮，在**发布**里打开**托管**，点**添加托管…**，再点 **IPFS**。点**发布** <img class="app-ico on-light" src="/assets/app/channel-bar-ico-publish.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-publish.dark.png" alt="" width="36" height="36">，青苔会要一把密钥：在 Pinata 打开 **API Keys**，点 **New Key**，复制 JWT，粘贴到青苔里，点 **Save & Deploy**。

## 改用自己的电脑

安装 [IPFS Desktop](https://docs.ipfs.tech/install/ipfs-desktop/) 并打开。在青苔里点齿轮，在**托管**下面的 **IPFS Provider** 里填 `local`。这样，只有电脑开着、IPFS 也在运行时，别人才能看到你的网站。

## 你的网址

第一次发布以后，青苔会列出网站的几个链接。把 **dweb.link** 的那个发给别人。

每次发布了改动，网址都会变。旧网址上还是旧的版本。

IPFS 上还不能用自己的域名。

## 在那里用不了的

- [[订阅者|订阅]]、[[表单]]、[[评论]]和[[流量统计|访问统计]]。
- [[会员专属页面]]：只显示所有人都能读到的部分。

## 不再使用时

网站还留在 IPFS 上。要到 Pinata 去删文件，每发布过一次就有一份。如果别人保存了副本，那一份还会在网上。

还有别的问题？[告诉我们](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=bug_report.yml&plugin=IPFS)。
