[@symbiosis-lab/moss-api](../../README.md) / [index](../README.md) / EditorFillControl

# Interface: EditorFillControl

An editor's own control that takes one picture: moss clicks `open` as the
person would, gives `field` (an `input[type=file]`) the picture, clicks
`confirm` if given, and waits for one more `done` than before. Each is a CSS
selector or `text:<words>`, a button or link whose text or label is those
words and which a click would reach; an open dialog's own comes before the page's.

## Properties

### confirm?

```ts
optional confirm?: string;
```

***

### done

```ts
done: string;
```

***

### field

```ts
field: string;
```

***

### open

```ts
open: string;
```
