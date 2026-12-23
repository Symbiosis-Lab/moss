[@symbiosis-lab/moss-api](../../README.md) / [index](../README.md) / EditorFill

# Interface: EditorFill

What [fillEditor](../README.md#filleditor) puts where: the editor's elements on the network's
page, the article in parts, and which of moss's reshapings the editor needs.

## Properties

### cover?

```ts
optional cover?: EditorFillControl & object;
```

The article's cover, placed before the body through the editor's own
control: moss clicks `open` as the person would, gives `field` (an
`input[type=file]`) the picture, clicks `confirm` if given, and waits for
`done`. A control is a CSS selector or `text:<words>`, a button or link
whose text or label is those words and which a click would reach; an
open dialog's own comes before the page's. A draft that shows `done`
already keeps its cover.

#### Type Declaration

##### picture

```ts
picture: object;
```

###### picture.base64

```ts
base64: string;
```

###### picture.name

```ts
name: string;
```

###### picture.type

```ts
type: string;
```

###### picture.url

```ts
url: string;
```

***

### editor

```ts
editor: object;
```

#### at?

```ts
optional at?: string[];
```

What the editor's addresses begin with, as `https://example.com/write/`:
the new article's and the draft's. On any other page the fill finds no
editor, writes nothing and answers `no-editor`, since a public page's
comment field can match `body`. Without it, every page of the plugin's
domains is taken for the editor's.

#### body

```ts
body: string;
```

The editable body.

#### picture?

```ts
optional picture?: EditorFillControl;
```

The editor's own control for a picture at the caret, for an editor that
only previews a pasted picture and never uploads it. Each picture goes
in through it where its place in the article is; an app without it
pastes them.

#### ready?

```ts
optional ready?: string;
```

Present once the editor has loaded; `body` when absent.

#### rehosts?

```ts
optional rehosts?: boolean;
```

The network keeps pasted pictures at addresses of its own, so one left at
the site's address is answered as `missing`.

#### title?

```ts
optional title?: string;
```

The title field, an input, a textarea or an editable element.

#### upload?

```ts
optional upload?: string;
```

A file field (`input[type=file]`) for a network whose post starts from
pictures: they are given to it first, as many as it allows and of the
kinds it accepts, then the editor is filled once it appears. Picture parts go
to the field, not the editor. No such field answers `no-editor`; a field
that takes none of them, or an editor that never appears after them,
`refused`.

***

### more?

```ts
optional more?: boolean;
```

Another fill follows, so a panel opened with `reveal: "after-fill"` stays out of sight for it.

***

### parts

```ts
parts: EditorFillPart[];
```

***

### picture\_ms?

```ts
optional picture_ms?: number;
```

How long each picture may take to appear once the editor shows it began. Default 15 s.

***

### rules?

```ts
optional rules?: object;
```

#### code?

```ts
optional code?: "paragraphs";
```

One paragraph per line of code.

#### headings?

```ts
optional headings?: "two-levels";
```

The article's top heading level becomes h1, every deeper one h2.

#### tables?

```ts
optional tables?: "rows";
```

One paragraph per table row, cells joined by " · ".

***

### timeout\_ms?

```ts
optional timeout_ms?: number;
```

How long to wait for the editor. Default 20 s.

***

### title?

```ts
optional title?: string;
```
