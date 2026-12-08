---
lang: zh-hans
order: 6
url: markdown
description: 纯文本，加几个符号。
uid: 3a1f7c20
translationKey: docs-editors
builds_on: ["[[编辑器]]"]
goes_on_to: ["[[链接与嵌入]]", "[[页面区块]]"]
---

一个页面就是一个纯文本文件，几个符号说明哪里是标题、哪里是列表。这就是 Markdown。[[编辑器]]里的按钮会替你写好这些符号，任何能编辑纯文本的软件也都能打开这个文件。[^apps]

```markdown
## 一个标题

几个**粗体**字，几个*斜体*字，还有一个[链接](https://example.org)。

- 一个列表
> 一段引用
```

双击一个词，点**加粗**，词的两边就出现星号。[▶](#scene=format-text)

空一行，就是新的一段。其他符号见 [Markdown 指南](https://www.markdownguide.org/basic-syntax/)（英文）。

## 青苔加了什么

- `[^1]` 标出哪里有注释，注释本身写成 `[^1]: 你的话。`，单独占一行。注释显示在页边，在手机上点一下才打开。
- `[[某个页面]]` 按名字链接一个页面，`![[photo.jpg]]` 显示一个文件（[[链接与嵌入]]）。
- `:::` 是网格、相册等区块的开头和结尾（[[页面区块]]）。
- 文件最上面的几行是[[页面设置]]。

[^apps]: 比如 Obsidian 或 iA Writer。每次保存，青苔的预览都会跟着更新。

详见[[Writing syntax|写作语法]]（英文）
