---
title: Mastodon
lang: zh-hant
url: mastodon
translationKey: docs-plugin-mastodon
description: "把選定的文章發到 Mastodon，並附上回到原文的連結。"
builds_on: ["[[管道]]"]
---

把選定的文章發到 Mastodon，並附上回到原文的連結。

## 開啟

在管道欄按 **+**，選 **Mastodon**，再到 Mastodon 登入並授權。

## 發出去的樣子

標題、文字和連結合計不超過 500 字元時，青苔會送出全文；超過時會送出標題、摘要和連結。你也可以把文章寫成串文。

<!-- figure:mastodon-posts -->
<figure class="fan-out" data-width>
<div class="fan-out__posts"><svg viewBox="0 0 342 298" role="img" aria-label="標題和連結合計 500 字元以內：送出全文"><rect x=".6" y=".6" width="340.8" height="276.8" rx="14"/><circle cx="29" cy="25" r="10"/><path class="b" d="M48 21h70"/><path class="t" d="M48 31h48"/><text x="18" y="62">The Sick Rose</text><text x="18" y="80">O Rose thou art sick.</text><text x="18" y="98">The invisible worm,</text><text x="18" y="116">That flies in the night</text><text x="18" y="134">In the howling storm:</text><text x="18" y="170">Has found out thy bed</text><text x="18" y="188">Of crimson joy:</text><text x="18" y="206">And his dark secret love</text><text x="18" y="224">Does thy life destroy.</text><text class="link" style="font-size:11px" x="18" y="260">williamblake.art/…/the-sick-rose</text><text class="name" x="1" y="293">標題和連結合計 500 字元以內：送出全文</text></svg><svg viewBox="0 0 342 190" role="img" aria-label="超過 500 字元：送出標題、摘要和連結"><rect x=".6" y=".6" width="340.8" height="168.8" rx="14"/><circle cx="29" cy="25" r="10"/><path class="b" d="M48 21h70"/><path class="t" d="M48 31h48"/><text x="18" y="62">The Tyger</text><text x="18" y="98">Tyger Tyger, burning bright, / In the forests</text><text x="18" y="116">of the night.</text><text class="link" style="font-size:11px" x="18" y="152">williamblake.art/…/the-tyger</text><text class="name" x="1" y="185">超過 500 字元：送出標題、摘要和連結</text></svg></div>
</figure>
<!-- /figure -->

## 修改或刪除原文

改完再發佈會更新副本，但短文超過 500 字元，或串文的則數不同時，舊副本會保留。刪除原文不會刪除 Mastodon 的副本。

## 使用前先知道

不傳送圖片，也不會把留言帶回網站。送出的副本一律公開。

還有別的問題？[告訴我們](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=bug_report.yml&plugin=Mastodon)。
