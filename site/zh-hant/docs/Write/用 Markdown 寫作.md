---
lang: zh-hant
order: 6
url: markdown
description: 純文字，加幾個符號。
uid: 4b8d2f6e
translationKey: docs-editors
builds_on: ["[[編輯器]]"]
goes_on_to: ["[[連結與嵌入]]", "[[頁面區塊]]"]
---

一個頁面就是一個純文字檔，幾個符號說明哪裡是標題、哪裡是列表。這就是 Markdown。[[編輯器]]裡的按鈕會替你寫好這些符號，任何能編輯純文字的軟體也都能開啟這個檔案。[^apps]

```markdown
## 一個標題

幾個**粗體**字，幾個*斜體*字，還有一個[連結](https://example.org)。

- 一個列表
> 一段引用
```

按兩下一個詞，再按**粗體**，詞的兩邊就出現星號。[▶](#scene=format-text)

空一行，就是新的一段。其他符號見 [Markdown 指南](https://www.markdownguide.org/basic-syntax/)（英文）。

## 青苔加了什麼

- `[^1]` 標出哪裡有註釋，註釋本身寫成 `[^1]: 你的話。`，單獨占一行。註釋顯示在頁邊，在手機上點一下才打開。
- `[[某個頁面]]` 按名稱連結一個頁面，`![[photo.jpg]]` 顯示一個檔案（[[連結與嵌入]]）。
- `:::` 是網格、相簿等區塊的開頭和結尾（[[頁面區塊]]）。
- 檔案最上面的幾行是[[頁面設定]]。

[^apps]: 例如 Obsidian 或 iA Writer。每次儲存，青苔的預覽都會跟著更新。

詳見[[Writing syntax|寫作語法]]（英文）
