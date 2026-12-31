---
lang: zh-hant
order: 6
url: markdown
description: 純文字，加幾個符號。
uid: 4b8d2f6e
translationKey: docs-editors
builds_on: ["[[編輯器]]"]
goes_on_to: ["[[連結與嵌入]]", "[[頁面區塊]]"]
cover: false
---

一個頁面就是一個純文字檔，幾個符號替文字排出樣子。這就是 Markdown。[[編輯器]]裡的按鈕會替你寫好這些符號；任何能編輯純文字的軟體，例如 Obsidian，也都能開啟這個檔案。

```markdown
## 一個標題

幾個**粗體**字，幾個*斜體*字，還有一個[連結](https://example.org)。

- 一個列表
> 一段引用
```

按兩下一個詞，再按**粗體**：星號就出現在它兩邊。

空一行，就是新的一段。其他符號見 [Markdown 指南](https://www.markdownguide.org/basic-syntax/)（英文）。

## 青苔加了什麼

- `[[某個頁面]]` 按名稱連結一個頁面，`![[photo.jpg]]` 顯示一個檔案（[[連結與嵌入]]）。要重用另一頁的文字，見[[嵌入與重用]]。
- `:::` 是網格、相簿等區塊的開頭和結尾（[[頁面區塊]]）。
- 在空行按 **+**，清單裡有**代碼塊**和**公式塊**；**行內公式**把公式放進句子裡。標上 `mermaid` 的代碼塊會變成圖表。
- 檔案最上面的幾行是[[編輯器#標題和設定|頁面屬性]]。

## 註腳

大多數讀者可以略過的出處或旁註，就放進註腳。在該加註的地方輸入 `[^1]`，再另起一行寫 `[^1]: 你的話。`[^names]

註腳會顯示在頁邊，和那一行並排。沒有位置的地方，例如在手機上，按數字就會打開。

[^names]: 用一個詞代替數字也可以，例如 `[^港口]`。讀者看到的一律是數字，按註腳出現的先後排，所以在中間加一條，其他的都不用動。

## 用 Obsidian 寫作

在青苔和 Obsidian 裡開啟同一個資料夾。儲存筆記時，預覽就會更新。只想發佈部分筆記，可以在青苔裡開啟它們所在的子資料夾。

<!-- row:obsidian -->
<ul class="providers">
<li data-state="building"><img src="/assets/providers/obsidian.svg" alt="" width="20" height="20"><a href="https://github.com/Symbiosis-Lab/moss/tree/develop/packages/obsidian-moss">青苔 Obsidian 插件</a><span class="state">開發中</span></li>
</ul>
<!-- /row -->
