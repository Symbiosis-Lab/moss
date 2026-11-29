---
title: Sites in several languages
url: languages
uid: 4f1b2e9d
weight: 4
description: "One folder per language, switched by moss."
builds_on: ["[[Folders and pages]]"]
goes_on_to: ["[[Links and embeds]]", "[[Page settings]]"]
translationKey: docs-multilingual
---

Write each language in its own folder, named by its code (`fr`, `ja`, `zh-hans`, and about fifty more), and moss adds a language switch to the header. One language is the site default; the others sit behind the switch. The words moss itself puts on the page come in English, German, Simplified Chinese (`zh-hans` or `zh-cn`) and Traditional Chinese (`zh-hant` or `zh-tw`).

## One folder per language

Put each language in its own top-level folder, named by language code:

```
my-site/
├── index.md            ← English homepage (site default)
├── about.md
├── posts/
│   └── hello.md
├── zh-hans/
│   ├── index.md        ← 中文简体 homepage
│   ├── about.md
│   └── posts/
│       └── hello.md
└── zh-hant/
    ├── index.md
    └── about.md
```

Each language tree mirrors the site structure. URLs follow the same pattern: `/`, `/about/`, `/posts/hello/` for the default language; `/zh-hans/`, `/zh-hans/about/`, etc. for others.

## A suffix on each file

moss also accepts per-file language suffixes `.zh-hans.md`, `.zh-hant.md`, `.en.md`:

```
my-site/
├── index.md
├── index.zh-hans.md    ← Simplified Chinese homepage
├── about.md
└── about.zh-hans.md
```

This works for small sites. Mixing it with folder-per-language in the same folder is ambiguous — stick to one style per site.

Bare `.zh` is accepted as shorthand for `.zh-hans`: `about.zh.md` resolves exactly like `about.zh-hans.md` (URL `/zh-hans/about/`, `lang="zh-hans"`). Use whichever form you prefer; `.zh-hant` / `.zh-tw` remain distinct for Traditional Chinese.

## Using both

If a single language uses **both** styles, say `zh-hans/index.md` (folder-per-language) and `index.zh-hans.md` (sibling suffix), moss warns when you build: "Mixed multilingual structure detected for language 'zh-hans'".

Both styles still build. To clear the warning, pick one style per language and move the other files over.

## Different filenames

| Field | Type | Purpose |
|-------|------|---------|
| `lang` | string | Explicit language code (`"en"`, `"zh-hans"`, `"zh-hant"`). Overrides filename/content detection. |
| `translationKey` | string | Links files as translations of each other when filenames differ. |

Use `translationKey` when translated versions have different filenames (e.g., `posts/hello.md` and `posts/ni-hao.md`):

```yaml
# posts/hello.md
---
translationKey: post-hello
---

# zh-hans/posts/ni-hao.md
---
translationKey: post-hello
lang: zh-hans
---
```

## How moss tells the language

For each file, moss determines the language by checking (in order):

1. The `lang` frontmatter field
2. The filename suffix (`.zh-hans.md`)
3. Content auto-detection (script and character analysis)
4. The site default language

The first step that yields a recognized language wins.

## Setting the site default

To publish another language at `/`, set `lang` in the root `index.md`.

```yaml
---
title: 我的网站
lang: zh-hans
---
```

## The language switch

When two or more language versions of a page are linked (via matching paths in folder-per-language, matching filenames in sibling-suffix, or matching `translationKey`), moss emits a language toggle in the site header. The toggle shows the current language and links to each available translation. It appears automatically as soon as a second language file exists.

## A shared footer or other part

You can extract shared markdown (like a footer) into a file and transclude it into pages across languages:

```markdown
# zh-hans/about.md
Some about copy.

![[footer]]
```

moss resolves `![[footer]]` by looking in the current page's language tree first (so `zh-hans/footer.md` wins from inside `zh-hans/`), then falling back to the root. Each language can keep its own partial where needed, falling back to a shared one.
