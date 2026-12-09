---
title: GitHub Pages
url: github-pages
description: "Your site on your own GitHub account."
translationKey: docs-plugin-github
builds_on: ["[[Hosting]]"]
cover: false
---

moss puts your site on GitHub Pages, in your own GitHub account.

## Turn it on

GitHub Pages is in preview. To see it in moss, press the gear <img class="app-ico on-light" src="/assets/app/channel-bar-ico-settings.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-settings.dark.png" alt="" width="36" height="36">, then **App Settings**, and turn on **Preview features**.

You need a [GitHub account](https://github.com/signup). Publishing from Windows doesn't work yet.

Press the gear, open **Host** under **Publishing**, press **Add a host…**, then **GitHub**. Press **Publish** <img class="app-ico on-light" src="/assets/app/channel-bar-ico-publish.light.png" alt="" width="36" height="36"><img class="app-ico on-dark" src="/assets/app/channel-bar-ico-publish.dark.png" alt="" width="36" height="36">, then **Sign in to GitHub**. moss shows a code, and GitHub opens in your browser: type the code there and approve moss. GitHub asks for access to all your repositories; moss writes only to the one your site is in.

If moss says Git is needed, press **Download**.

## Your address

Your site is at `yourname.github.io`, in a public repository of that name that moss makes for you.

If you already have that repository, moss asks where the site should go. **Deploy to yourname.github.io** replaces the site that is there. Or type a name and press **Create & Deploy**: your site is then at `yourname.github.io/name`.

If your folder is already a repository on GitHub, the site goes into it, on the branch `gh-pages`.

To use your own domain, open the repository on GitHub, then **Settings**, then **Pages**, and fill in **Custom domain**. GitHub says [which records to add](https://docs.github.com/en/pages/configuring-a-custom-domain-for-your-github-pages-site) where you bought it. Then press **Publish** again.

## What to know

- What works on a host other than moss is under [[Hosting#Change the host|Hosting]].
- At an address such as `yourname.github.io/name`, everyone sees only the public part of a [[Members-only pages|members-only page]].
- A page you delete leaves your site, but anyone can still find it in the repository's history.
- A site with a file over 100 MB can't be published.

## When you stop using it

Your site stays on GitHub. To take it down, open the repository's **Settings**, then **Pages**, press the three dots beside the address and choose **Unpublish site**. The files stay in the repository until you delete them.

Something else doesn't work? [Tell us](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=bug_report.yml&plugin=GitHub%20Pages).
