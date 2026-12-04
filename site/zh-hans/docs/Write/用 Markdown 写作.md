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

一个页面就是一个纯文本文件，几个符号说明哪里是标题、哪里是列表。这就是 Markdown。[[编辑器]]里的按钮会替你写好这些符号，任何能编辑纯文本的软件，比如 Obsidian，也都能打开这个文件。

```markdown
## 一个标题

几个**粗体**字，几个*斜体*字，还有一个[链接](https://example.org)。

- 一个列表
> 一段引用
```

双击一个词，点**加粗**，词的两边就出现星号。[▶](#scene=format-text)

空一行，就是新的一段。其他符号见 [Markdown 指南](https://www.markdownguide.org/basic-syntax/)（英文）。

## 青苔加了什么

- `[[某个页面]]` 按名字链接一个页面，`![[photo.jpg]]` 显示一个文件（[[链接与嵌入]]）。
- `:::` 是网格、相册等区块的开头和结尾（[[页面区块]]）。
- 在空行上点 **+**，列表里有**代码块**和**公式块**；**行内公式**写在句子中间。代码块标上 `mermaid`，就变成图表。
- 文件最上面的几行是[[页面属性]]。

## 脚注

出处，或者多数读者可以跳过的补充，放进脚注。在要加注的地方输入 `[^1]`，再另起一行写 `[^1]: 你的话。`[^names]

脚注显示在页边，和那一行并排。页边没有位置的时候，比如在手机上，点数字就会打开。

[^names]: 不用数字，用一个词也行，比如 `[^港口]`。读者看到的总是数字，按脚注出现的先后排，所以在中间加一条，后面的不用改。

## 用 Obsidian 写

在青苔里打开你的仓库，或者仓库里的一个文件夹。这个文件夹里的每篇笔记都是一个页面，草稿除外（[[文件夹与页面]]）。

写作还在 Obsidian 里，笔记一保存，青苔的预览就跟着变。链接、`![[…]]`、标注、脚注、公式和 Mermaid 图表，两边写法一样；笔记的属性就是[[页面属性]]。[[页面区块]]的 `:::`，在 Obsidian 里只显示成普通文字。

<!-- row:obsidian -->
<ul class="providers">
<li data-state="building"><span class="mark" aria-hidden="true">O</span><a href="https://github.com/Symbiosis-Lab/moss/tree/develop/packages/obsidian-moss">青苔 Obsidian 插件</a><span class="state">开发中</span></li>
</ul>
<!-- /row -->

详见[[Writing syntax|写作语法]]（英文）
