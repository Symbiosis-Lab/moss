---
lang: zh-hans
title: 用 AI 助手构建
url: agents
uid: 275b3f41
weight: 23
description: 把你的文件夹和一段提示词交给编程助手。
translationKey: docs-agents
builds_on: ["[[How moss works]]"]
goes_on_to: ["[[主题]]", "[[When moss changes]]", "[[Command line]]"]
---

在 Claude Code、Codex 或 Cursor 这样的编程助手里打开你的文件夹，粘贴：

```text
Install moss if it is missing:
`npm install -g @symbiosis-lab/moss`
Read moss guide and moss describe --json. Help me make
a website in this folder. Ask what the site is for and
what content I want, then create plain Markdown pages
and keep styling in .moss/theme/. Follow the guide for
any settings. Run moss build . --strict and fix any
problems. Run moss build . --serve and give me the
preview URL it prints so I can review the site. When I
am ready to publish, help me use moss deploy . following
the guide. Ask me for the site name and email if needed,
and let me complete verification before publishing.
```

在 Linux 上，请先安装 [.deb](https://github.com/Symbiosis-Lab/moss/releases/latest/download/moss-linux.deb)（Ubuntu 22.04 或更新），它会带上 `moss` 命令。

最后你得到一个可以自己继续编辑的 Markdown 页面文件夹，和一个可以看的网站。以后想再看，在文件夹里运行 `moss build . --serve`，打开它打印出的地址；Ctrl-C 停止。

[下载青苔](/zh-hans/#downloads)

## 文字和代码分开

助手把你的页面写成朴素的 Markdown，把样子写成 `.moss/theme/` 里的 CSS。把页面构建成网站，是青苔的事。这样分开，有几个好处：

- 重新设计不会碰你的文字，修改页面也不会碰样子。
- 页面用任何编辑器都能打开，放进 git 也合适，原样就能搬到别的工具里。
- 青苔更新时，构建会告诉你主题里哪些地方要改（[[When moss changes|青苔更新时]]，英文），而不是留下一堆越来越过期的生成代码。

## 助手可以写哪里

你和助手可以写 `.moss/` 之外的页面、图片和文件夹，以及 `.moss/` 里的这些：

- `.moss/theme/`，样子（[[主题]]）；
- `.moss/config.toml`，设置（[[Configuration|配置]]，英文）；
- `.moss/templates/`，`moss new` 用来起一个页面的模板；
- `.moss/places.toml`，你的页面提到的地点；
- `.moss/assets/`；
- `.moss/AGENTS.md`，这个网站自己的约定。

`.moss/` 的其余部分属于青苔，只通过它的命令来改，比如 `moss build`、`moss deploy`、`moss history` 和 `moss plugin`。`moss describe --json` 在 `paths` 下列出每个路径以及谁来写它，助手写之前可以查一查。

## `moss guide`：助手的手册

`moss guide` 打印青苔写给助手的说明：文件夹怎么组织，怎么设样式，要遵守哪些规则，以及怎样检验一次修改有没有成功。`moss guide --list` 列出各个主题，`moss guide all` 全部打印。这份指南是你所装青苔的一部分，所以描述的正是那个版本，不需要联网。

`moss describe --json` 按名字列出每个变量、类、页面设置、配置项和命令，助手需要确切拼写时用得着。[[Theme reference|主题参考]]、[[Plugin reference|插件参考]]、[[Configuration|配置]]和[[Command line|命令行]]这几页是同样的清单，给你自己看的（均为英文）。

## `moss agents init`

上面的提示词让助手去读 `moss guide`。想让它每次都能自己找到指南，不用再叮嘱，在文件夹里运行一次：

```sh
moss agents init
```

它会写入：

- 给 Claude Code 的 `.claude/skills/moss/SKILL.md`，和给 Cursor 的 `.cursor/rules/moss.mdc`，前提是文件夹或你的主目录里配置了那个工具；
- `.moss/agents/SKILL.md`，给其他任何助手；
- 文件夹顶层的 `AGENTS.md`，一个简短的指引，Codex、Gemini CLI、GitHub Copilot 等会先读它；文件夹里已有的话就不写；
- `.moss/AGENTS.md`，留给你网站自己的约定。

这些指引文件只写一句“去读 `moss guide`”。构建会写 `.moss/agents/SKILL.md`，并让其他已存在的文件保持最新，但从不创建 Claude Code、Cursor 或 `AGENTS.md` 那几个；`moss agents sync` 会刷新它们，不碰你的 `.moss/AGENTS.md`。

## 看看助手做了什么

助手改过的一切，都是你文件夹里的文件：看预览，文件夹在 git 里的话，再看 `git diff`。大改之前，先存一个版本：

```sh
moss history --save "重新设计之前"
```

`moss history` 列出已存的版本，`moss history --restore --at <版本> --yes` 把文件夹恢复成那时的样子。
