# OS drag-in manual verification checklist

**Status: DEFERRED** — Finder-to-app drag requires a human with desktop access;
cannot be automated. Run before merging to main.

**Fixture site:** `tests/fixtures/batch-selection-fixture/`

**Setup:** Start moss pointing at the fixture site, open the editor panel.

---

## Scenarios

### 1. Drag single file from Finder onto a folder row
- Open Finder and navigate to any folder with test files (e.g., Desktop)
- In the moss tree, ensure `notes/` folder is visible
- Drag one file from Finder onto the `notes/` row in the tree
- Expected: file appears in `notes/` directory; tree refreshes automatically
- Result: [ ] pass / [ ] fail

### 2. Drag 3 files onto a collapsed folder (spring-load test)
- Ensure `drafts/` folder is collapsed in the tree
- Begin dragging 3 files from Finder, hover over the `drafts/` row for ~600ms
- Expected: `drafts/` expands (spring-load fires), you can see inside it
- Continue holding, drop the files into `drafts/`
- Expected: all 3 files appear in `drafts/`; tree refreshes
- Result: [ ] pass / [ ] fail

### 3. Collision suffixing
- Drag a file whose name already exists in the target folder
  (e.g., drag `index.md` onto the root, which already has `index.md`)
- Expected: file appears as `index-2.md` (not overwriting the original)
- Expected: original `index.md` is unchanged
- Result: [ ] pass / [ ] fail

### 4. Drop on empty tree area (imports to site root)
- Drag a file and drop it on an empty space below all tree rows (no folder highlighted)
- Expected: file appears in the project root
- Result: [ ] pass / [ ] fail

### 5. Drop highlight feedback during hover
- Drag a file from Finder over the tree
- Expected: the folder row under the cursor gets a blue/highlighted border
  (`.moss-tree-row--drop-target` class applied)
- Move the cursor off the folder row
- Expected: highlight disappears
- Result: [ ] pass / [ ] fail

### 6. Drag from Photos.app (if available on macOS)
- Select an image in Photos.app and drag it onto a folder row
- Expected: image file (JPEG/HEIC) appears in the target folder
- Note: if the image is iCloud-evicted, the import may fail with an error;
  this is expected behavior
- Result: [ ] pass / [ ] fail / [ ] N/A

### 7. Multi-file drag with directories mixed in
- Drag a mix of files AND one folder from Finder onto the tree
- Expected: files are imported; the directory is silently skipped
  (folder drag-in is out of scope)
- Result: [ ] pass / [ ] fail

### 8. Windows — in-app drag still works after OS drag-in
- (Windows only) Perform an OS drag-in, then verify HTML5 in-app drag
  (drag a file row within the tree to reorder) still works
- Expected: `application/x-moss-entries` MIME drag is unaffected
- Result: [ ] pass / [ ] fail / [ ] N/A (macOS only)

---

## Known limitations (out of scope)

- **Folder drag-in**: dragging a folder from Finder is silently skipped.
  Implement recursive directory copy in a follow-up.
- **Windows mutual-exclusion**: `dragDropEnabled: true` (for OS drops) and
  `dataTransfer.files` (HTML5) cannot coexist on Windows. The handler deliberately
  uses `onDragDropEvent` only; HTML5 `dataTransfer.files` is NOT used for OS
  paths. In-app drag uses custom MIME `application/x-moss-entries` which is
  unaffected. Verify scenario 8 on Windows.
- **iCloud-evicted files**: dragging an evicted file will error at `fs::copy`.
  The error is logged to console; no user-visible toast yet. Follow-up.
- **Mid-drag tree re-render**: if a file-watcher event fires while dragging,
  the tree re-renders and row positions change. `getFolderAtPosition` always
  re-queries `getBoundingClientRect()` so it self-corrects; rare in practice.
