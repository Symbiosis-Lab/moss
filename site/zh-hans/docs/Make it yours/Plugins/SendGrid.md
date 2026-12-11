---
title: SendGrid
lang: zh-hans
url: sendgrid
description: 用你自己的 SendGrid 账号寄电子报。
translationKey: docs-plugin-sendgrid
builds_on: ["[[订阅者]]"]
cover: false
---

电子报从你自己的 SendGrid 账号寄出，不再由青苔寄。

## 先在 SendGrid 准备好

你需要一个能寄电子报的 [SendGrid](https://sendgrid.com) 账号，费用由 SendGrid 向你收取。在 SendGrid 里点 **Settings**，再点 **Sender Authentication**，验证你寄信用的地址，或者你的域名。

## 开始使用

SendGrid 还在预览中。要在青苔里看到它，先点齿轮 <img class="app-ico on-light" src="/assets/app/channel-bar-ico-settings.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-settings.dark.png" alt="" width="36" height="36">，再点**应用设置**，打开**预览功能**。

1. 还没有名单的话，先建一份（[[订阅者#建一份名单|订阅者]]）。
2. 点齿轮，再点**订阅者**。在**电子报服务**里选**更多服务…**，点 **SendGrid**。
3. 回到**订阅者**，在**电子报服务**里选 **SendGrid**。
4. 点**在 SendGrid 打开 API Keys**。在那里点 **Create API Key**，命名为 `moss`，保留 **Full Access**，再点 **Create & View**。
5. 复制密钥，粘贴到青苔的 **API 密钥**里，点**连接**。
6. 选一份 SendGrid 里的**名单**，或者选**新名单**。再在**发件人**里选你的地址。

青苔会另建一把权限更小的密钥自己用，并删掉名为 `moss` 的那一把。

## 哪些会到 SendGrid，哪些留在文件夹里

SendGrid 会收到读者的邮箱地址、他们在订阅框里填写的回答，以及寄给他们的每一封信：电子报、确认订阅的链接、欢迎信和登录链接。

名单留在你的文件夹里。有人通过 SendGrid 退订，青苔也会在名单里记下来。

## 不再使用时

点齿轮，再点**订阅者**，点**断开**，然后在**电子报服务**里选青苔。名单还在，信又由青苔来寄。

SendGrid 那边还留着一份。要到那里删掉名单，再到 **API Keys** 里删掉名为 `moss delivery` 的密钥。

还有别的问题？[告诉我们](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=bug_report.yml&plugin=SendGrid)。
