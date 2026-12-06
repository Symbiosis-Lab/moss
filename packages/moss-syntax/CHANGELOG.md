# Changelog

All notable changes to this package are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- `childrenNamed` (`cm6`): the direct children of a syntax node with a given name, in order, as the footnote extension reads a footnote's label and marks.
- `parseWikilinkPhase` (`completion-core`) gains a `'width'` `CompletionPhase` variant: a `|` typed inside an OPEN embed target (`![[cover.png|5`) is a width percentage, not free-text alias. A non-embed wikilink's `|alias` is unaffected — aliases stay the `wikilink` phase.
- The CSS style aid (`cm6/cm-colour`): `styleAid()` draws a swatch before every colour value in CSS (hex, `rgb()`, `hsl()`, `oklch()`, a colour name where the property takes a colour, and a `var()` that resolves to one in the same file), opens the platform colour picker on a click or `openStyleAid` at the caret, and writes the pick back in the value's own syntax as one `input.instrument` edit. A rule whose text colour is under 4.5:1 against its own opaque background gets a ratio mark. `collectColourValues`, `collectContrastMarks` and `colourValueAtCaret` expose what it finds.
- Under the custom property declaration that holds the caret, `styleAid()` shows a widget for its kind, with choices only from the same file: a colour gets the aid's swatch and picker; a font stack gets every face the file declares; a `var()` to a size or spacing step (a family such as `--space-1`, `--space-2` or `--text-sm`, `--text-lg`), or a value equal to one, gets a slider over that scale; anything else, a step's own value included, gets a plain value field. A choice is written as `var(--name)` when the line already names a token and as the value otherwise, as one `input.instrument` edit of that line's value. `openStyleAid` moves into the widget where there is no colour at the caret, and Escape returns. The `onScrub` option reports a token line's value, with the view and the value's position, while the picker or slider is still moving, then the value written at its end, or `null` when the gesture ends without a write (Escape during a slider drag, or a pick back on the starting colour).
- Under a colour value on a rule line (not a custom property's own), `styleAid()` leads with the palette: the `tokenTable` option's `--moss-color-*` tokens and every colour the file defines, as swatches. A choice writes `var(--name)` in place of the value as one `input.instrument` edit, and the swatch on a literal colour there opens the palette instead of the system picker. A `var()` to a table colour the file does not define now resolves to the table's default. `colourPalette` (`style-tokens`) is the palette view of the table, beside the spacing steps.
- `styleAid({ tokenTable })`: the build's token table by group (name and value). Its `spacing` group, ordered by size, is the spacing scale: a `var()` to one of its steps, or a value equal to one, gets the step slider over that scale even when the file declares none; the file's declaration of a step replaces its value.
- Colour values (`colour`): `parseColour`, `formatColour` (write a colour in another literal's syntax), `toHex`, `inSrgbGamut`, `rgbToOklch`, `oklchToRgb`, `relativeLuminance` and `contrastRatio` (WCAG 2).

### Removed

- `EditorReferenceResolution` (`cm6`) loses `folder`: moss no longer sends a folder embed's counts.
- Link validation (`cm6`): `runLinkLintSource`, the `@codemirror/lint` linter and the `cm-link-unresolved-dim` decoration. Whether a link is broken, moved or mismatched is the host's to report, with its own wording and fixes. `linkValidationExtension(opts)` becomes `linkClickableExtension()`, which only marks where a Cmd/Ctrl-click can follow and takes no cache; `buildLinkDecorations(state)` no longer takes one either. `@codemirror/lint` is no longer a peer dependency. The module is renamed `cm-link-clickable`; `EditorReferenceResolution` and `ReferenceCacheRead` are still exported from it.
- Document-wide "source mode" and the editor-focus reveal-suspension state (`cm6`): `isSourceMode`, `setSourceModeEffect`, `sourceModeField`, `sourceModeChanged`, `revealInputsChanged`, `revealInputsChangedIn`, `editorFocusField`, `setEditorFocusedEffect`, `isRevealSuspended`, `revealSuspensionChanged`, and `cm-active-lines`'s `getActiveLines`/`isNodeActive`/`spanOnActiveLine`. Presentation no longer depends on the caret at all; `nodeTouchesSelection` is the one predicate left, and it now gates only a host's colour-only feedback, never rendering.
- The shortcode-block resting/active split and its micro-tag rendering (`cm6/cm-shortcode-block`): `ResolveShortcodeAsset`, `ShortcodeAsset`, `classListLabel`, `tagParams`, and the `resolveAsset` option on `shortcodeBlockExtension`. A `:::name {attrs}` fence now always renders as token-highlighted text with its delimiters in the margin, never as a one-line collapsed tag — there is no icon slot left for a resolved thumbnail to fill.
- `cm-footnote`'s `footnoteDecorations` no longer takes an `activeLines` parameter — it never reads the selection.

### Changed

- A footnote reference (`[^1]`) and a shortcode fence's delimiters now render identically regardless of caret position; previously both revealed their raw source characters while the caret was inside them.
- A shortcode fence's `:::` characters and a `+++` cell divider are no longer tagged `cm-hang`/`cm-hung`: they stay in the text column, muted by `cm-sc-delim`. Only a heading's or quote's marker hangs into the margin, and the consumer's CSS no longer needs an override to undo it.

### Fixed

- Two footnote definitions on adjacent lines (`[^1]: a` then `[^b]: b`, no blank line) are two notes, as in the build. The second line was folded into the first as lazy paragraph continuation, so `[^b]` had no definition and its references were left unstyled.
