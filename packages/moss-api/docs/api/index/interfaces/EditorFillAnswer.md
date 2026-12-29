[@symbiosis-lab/moss-api](../../README.md) / [index](../README.md) / EditorFillAnswer

# Interface: EditorFillAnswer

How a fill went. `refused`: the editor's content did not change after the
first paste. `no-editor`: the editor did not appear in time, or the panel
shows a sign-in or a challenge (answered at once). `missing` names each
picture, and the title, that the editor did not take; `url` is where the
panel is now.

## Properties

### cover?

```ts
optional cover?: "placed" | "missing";
```

Whether the draft shows the fill's `cover`, or one it had; absent when the fill had none or the app predates covers.

***

### cover\_kept?

```ts
optional cover_kept?: true;
```

The draft showed a cover before moss did anything, and it was left alone. Absent in an app before this field, which answers `placed` alone.

***

### cut?

```ts
optional cut?: number;
```

With `refused`: the editor left out part of the text, about this many characters, so its draft is cut short.

***

### missing

```ts
missing: string[];
```

***

### placed

```ts
placed: number;
```

***

### result

```ts
result: "filled" | "no-editor" | "refused";
```

***

### url

```ts
url: string;
```
