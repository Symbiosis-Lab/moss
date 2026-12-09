---
title: GitHub Pages
lang: zh-hans
url: github-pages
description: 网站放在你自己的 GitHub 账号里。
translationKey: docs-plugin-github
builds_on: ["[[托管]]"]
cover: false
---

青苔把你的网站放到 GitHub Pages 上，用的是你自己的 GitHub 账号。

## 开始使用

GitHub Pages 还在预览中。要在青苔里看到它，先点齿轮 <img class="app-ico on-light" src="/assets/app/channel-bar-ico-settings.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-settings.dark.png" alt="" width="36" height="36">，再点**应用设置**，打开**预览功能**。

你需要一个 [GitHub 账号](https://github.com/signup)。在 Windows 上还不能发布。

点齿轮，在**发布**里打开**托管**，点**添加托管…**，再点 **GitHub**。点**发布** <img class="app-ico on-light" src="/assets/app/channel-bar-ico-publish.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-publish.dark.png" alt="" width="36" height="36">，再点 **Sign in to GitHub**。青苔会显示一个验证码，浏览器会打开 GitHub，在那里输入验证码，同意授权。GitHub 会要求访问你的所有仓库，青苔只写入放网站的那一个。

如果青苔提示需要 Git，点下载按钮。

## 你的网址

网址是 `yourname.github.io`。青苔会为你建一个同名的公开仓库，网站就放在里面。

如果你已经有这个仓库，青苔会问网站放在哪里。点 **Deploy to yourname.github.io**，会换掉那里现在的网站。也可以另起一个名字，点 **Create & Deploy**，网址就是 `yourname.github.io/name`。

如果你的文件夹本来就是 GitHub 上的仓库，网站会放进这个仓库的 `gh-pages` 分支。

想用自己的域名，就在 GitHub 上打开这个仓库，点 **Settings**，再点 **Pages**，填 **Custom domain**。要在买域名的地方添加哪些记录，见 [GitHub 的说明](https://docs.github.com/zh/pages/configuring-a-custom-domain-for-your-github-pages-site)。然后再点一次**发布**。

## 要知道的事

- 不用青苔托管时哪些功能能用，见[[托管#换一家托管|托管]]。
- 网址如果是 `yourname.github.io/name` 这样的，[[会员专属页面]]只会显示所有人都能读到的部分。
- 删掉的页面会从网站上消失，但别人还能在仓库的历史记录里找到。
- 网站里有超过 100 MB 的文件，就发布不了。

## 不再使用时

网站还留在 GitHub 上。要撤下来，就打开仓库的 **Settings**，点 **Pages**，点网址旁边的三个点，选 **Unpublish site**。文件还在仓库里，要你自己去删。

还有别的问题？[告诉我们](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=bug_report.yml&plugin=GitHub%20Pages)。
