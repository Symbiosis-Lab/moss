---
lang: zh-hant
title: 用 AI 助理建置
url: agents
uid: a8bf9ae7
weight: 23
description: 把你的資料夾和一段提示詞交給程式助理。
translationKey: docs-agents
builds_on: ["[[How moss works]]"]
goes_on_to: ["[[主題]]", "[[When moss changes]]", "[[Command line]]"]
---

在 Claude Code、Codex 或 Cursor 這樣的程式助理裡開啟你的資料夾，貼上：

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

在 Linux 上，請先安裝 [.deb](https://github.com/Symbiosis-Lab/moss/releases/latest/download/moss-linux.deb)（Ubuntu 22.04 或更新版本），它會附帶 `moss` 指令。

最後你得到一個可以自己繼續編輯的 Markdown 頁面資料夾，和一個可以看的網站。以後想再看，在資料夾裡執行 `moss build . --serve`，開啟它印出的網址；Ctrl-C 停止。

[下載青苔](/zh-hant/#downloads)

## 文字和程式碼分開

助理把你的頁面寫成樸素的 Markdown，把樣子寫成 `.moss/theme/` 裡的 CSS。把頁面建置成網站，是青苔的事。這樣分開，有幾個好處：

- 重新設計不會碰你的文字，修改頁面也不會碰樣子。
- 頁面用任何編輯器都能開啟，放進 git 也合適，原樣就能搬到別的工具裡。
- 青苔更新時，建置會告訴你主題裡哪些地方要改（[[When moss changes|青苔更新時]]，英文），而不是留下一堆越來越過期的產生碼。

## 助理可以寫哪裡

你和助理可以寫 `.moss/` 之外的頁面、圖片和資料夾，以及 `.moss/` 裡的這些：

- `.moss/theme/`，樣子（[[主題]]）；
- `.moss/config.toml`，設定（[[Configuration|設定]]，英文）；
- `.moss/templates/`，`moss new` 用來起一個頁面的範本；
- `.moss/places.toml`，你的頁面提到的地點；
- `.moss/assets/`；
- `.moss/AGENTS.md`，這個網站自己的慣例。

`.moss/` 的其餘部分屬於青苔，只透過它的指令來改，例如 `moss build`、`moss deploy`、`moss history` 和 `moss plugin`。`moss describe --json` 在 `paths` 下列出每個路徑以及誰來寫它，助理寫之前可以查一查。

## `moss guide`：助理的手冊

`moss guide` 印出青苔寫給助理的說明：資料夾怎麼組織，怎麼設樣式，要遵守哪些規則，以及怎樣檢驗一次修改有沒有成功。`moss guide --list` 列出各個主題，`moss guide all` 全部印出。這份指南是你所裝青苔的一部分，所以描述的正是那個版本，不需要連網。

`moss describe --json` 按名稱列出每個變數、類、頁面設定、設定項和指令，助理需要確切拼法時用得著。[[Theme reference|主題參考]]、[[Plugin reference|外掛參考]]、[[Configuration|設定]]和[[Command line|命令列]]這幾頁是同樣的清單，給你自己看的（均為英文）。

## `moss agents init`

上面的提示詞讓助理去讀 `moss guide`。想讓它每次都能自己找到指南，不用再叮嚀，在資料夾裡執行一次：

```sh
moss agents init
```

它會寫入：

- 給 Claude Code 的 `.claude/skills/moss/SKILL.md`，和給 Cursor 的 `.cursor/rules/moss.mdc`，前提是資料夾或你的家目錄裡設定了那個工具；
- `.moss/agents/SKILL.md`，給其他任何助理；
- 資料夾頂層的 `AGENTS.md`，一個簡短的指引，Codex、Gemini CLI、GitHub Copilot 等會先讀它；資料夾裡已有的話就不寫；
- `.moss/AGENTS.md`，留給你網站自己的慣例。

這些指引檔只寫一句「去讀 `moss guide`」。建置會寫 `.moss/agents/SKILL.md`，並讓其他已存在的檔案保持最新，但從不建立 Claude Code、Cursor 或 `AGENTS.md` 那幾個；`moss agents sync` 會更新它們，不碰你的 `.moss/AGENTS.md`。

## 看看助理做了什麼

助理改過的一切，都是你資料夾裡的檔案：看預覽，資料夾在 git 裡的話，再看 `git diff`。大改之前，先存一個版本：

```sh
moss history --save "重新設計之前"
```

`moss history` 列出已存的版本，`moss history --restore --at <版本> --yes` 把資料夾還原成那時的樣子。
