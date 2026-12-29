[@symbiosis-lab/moss-api](../../README.md) / [index](../README.md) / CopyOutcome

# Interface: CopyOutcome

A copy hook's answer, in [HookResult.copy](HookResult.md#copy): the copy's id and address;
or, with `success: false`, why the network refused; or a hand-off, a copy
the author posts by hand (`text` to paste at `open_url`) or a draft on the
network for the author to publish (empty `text`, the draft's `id`).

`find_copy` answers the copy, a hand-off still waiting, or `absent: true`.
Any other answer, an empty one included, leaves whether the copy exists
unknown, and only `absent` lets moss send it again. `update_copy` may also
answer `absent: true`: moss forgets the copy, takes its link off the
page and turns the channel off for it. An edit the
network will not take (past its edit window or revision limit) is
`success: false` with `refused.cause: "locked"`, said only on the network's
explicit refusal; the copy then stays as posted.

## Properties

### absent?

```ts
optional absent?: boolean;
```

`find_copy` or `update_copy`: the network says there is no such copy.

***

### account?

```ts
optional account?: string;
```

`copy_account` only: the account the channel is signed in to, as an id that stays the same while it is that account.

***

### draft?

```ts
optional draft?: boolean;
```

`find_copy` only, beside `handoff`: the network was asked for the draft by the id in `previous`, and called it
a draft, neither published nor scheduled. For a copy in an `editor` form, moss calls `update_copy` only after
this answer, from a channel whose manifest declares `finds_drafts`, or where its `signals` can tell.

***

### handoff?

```ts
optional handoff?: object;
```

#### id?

```ts
optional id?: string;
```

#### open\_url?

```ts
optional open_url?: string;
```

#### text

```ts
text: string;
```

***

### id?

```ts
optional id?: string;
```

What the copy is edited by. An id equal to `url` says it can't be: moss leaves such a posted copy as it is.

***

### name?

```ts
optional name?: string;
```

`copy_account` only: the account as a person knows it (`@ada`), for display; never compared.

***

### no\_session?

```ts
optional no_session?: boolean;
```

`copy_account` only: nobody is signed in, and a stored credential, such as an access token, sends the copies without a session.

***

### parts?

```ts
optional parts?: CopyRef[];
```

A thread's later parts, in order.

***

### refused?

```ts
optional refused?: object;
```

`cut`: the network's editor left out part of the text; its `cut` is about how many characters, from `EditorFillAnswer.cut`.

#### cause

```ts
cause: "auth" | "content" | "rate" | "network" | "locked" | "cut" | "unknown";
```

#### cut?

```ts
optional cut?: number;
```

#### message?

```ts
optional message?: string;
```

***

### signed\_out?

```ts
optional signed_out?: boolean;
```

`copy_account` only: a definite answer that the channel has no usable session or
credential (it was read and holds none, or the service refused authentication).
A read that failed, or is not available on this host, is `success: false` instead.

***

### url?

```ts
optional url?: string;
```

***

### verify?

```ts
optional verify?: object;
```

What the site should carry so the network can tie this copy back to it. moss
reads it on every build: `page_link` goes in the head of the copied page and
`site_file` is written under `.well-known/`. Only `site.standard.document`
(an `at:` href) and `.well-known/site.standard.publication` are accepted.

#### page\_link?

```ts
optional page_link?: object;
```

##### page\_link.href

```ts
href: string;
```

##### page\_link.rel

```ts
rel: string;
```

#### site\_file?

```ts
optional site_file?: object;
```

##### site\_file.body

```ts
body: string;
```

##### site\_file.path

```ts
path: string;
```
