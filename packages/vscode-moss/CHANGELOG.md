# Changelog

## Unreleased

### Added

- A page in a moss site shows a line at its top with its address, whether it is a draft, unpublished or changed since the last publish, and the channels its copies went to; click the address to preview it or a channel to open its copy. The Explorer marks drafts with D and changed pages with a dot.
- Typing `:::` offers moss's blocks, each with a one-line description; picking one inserts it ready to fill in. Page settings complete and explain themselves, values a page inherits from its folders show in grey, `:::` blocks are coloured and fold, and an image's menu offers Use as Cover.

### Fixed

- The site and document previews take content only from the extension. A previewed page could post a message to the preview and have it load an address or HTML of its choosing.
- A site preview's server stops when VS Code quits or the extension host restarts (macOS and Linux). It used to keep running and hold the folder, so the moss app could not open it.

## 0.1.0 — 2026-10-13

- Add an optional CodeMirror Markdown source editor with VS Code-owned save and undo.
- Add live previews for unsaved Markdown buffers and saved moss sites with plugins disabled.
- Package the native renderer for macOS arm64; configure `moss.enginePath` for other hosts.
