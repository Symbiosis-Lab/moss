# Cross-platform drag-out checklist

> Status: DEFERRED MANUAL — requires physical macOS, Windows, and Linux machines.
> Automated unit tests (file-tree.test.ts) cover the JS dispatch logic.
> This checklist documents the scenarios a human tester should verify.

---

## Setup

1. Build moss in dev mode: `./scripts/moss-test.sh <any-project-folder>`
2. Open a project with at least 3 files in a subfolder.
3. Select two or more files using Cmd+click (macOS) or Ctrl+click (Windows).

---

## macOS scenarios

### M1. Single-file drag to Desktop

- [ ] Drag one file from the moss file tree to the macOS Desktop.
- [ ] Expected: file appears as a copy on the Desktop (original unchanged in project).
- [ ] Pass / Fail: ____  Notes: ____

### M2. Multi-file drag to Desktop

- [ ] Select 3 files via Cmd+click.
- [ ] Drag any one of the selected files to the Desktop.
- [ ] Expected: all 3 files appear as copies on the Desktop.
- [ ] Pass / Fail: ____  Notes: ____

### M3. Folder drag to Desktop

- [ ] Drag a folder from the file tree to the Desktop.
- [ ] Expected: the folder (and its contents) appears as a copy on the Desktop.
- [ ] Pass / Fail: ____  Notes: ____

### M4. In-app drag still works

- [ ] Drag a file from one folder to another in the tree (no Option key).
- [ ] Expected: file moves to the target folder; tree refreshes.
- [ ] Pass / Fail: ____  Notes: ____
- Note: in-app move (wireDropTarget) and OS drag (wireDragOut) run as
  orthogonal systems. In-app drops should still work because the browser
  DnD `drop` handler fires for drops on tree rows; OS drag fires for drops
  outside moss (Finder, Desktop, other apps).

### M5. Drag to Finder window

- [ ] Open a Finder window pointing at ~/Downloads.
- [ ] Drag a file from moss to the Finder window.
- [ ] Expected: file copies to ~/Downloads.
- [ ] Pass / Fail: ____  Notes: ____

---

## Windows scenarios

### W1. Single-file drag to Desktop

- [ ] Drag one file from the moss file tree to the Windows Desktop.
- [ ] Expected: file appears as a copy on the Desktop.
- [ ] Pass / Fail: ____  Notes: ____

### W2. Multi-file drag to Desktop

- [ ] Select 3 files via Ctrl+click.
- [ ] Drag any one to the Desktop.
- [ ] Expected: all 3 appear as copies on the Desktop.
- [ ] Pass / Fail: ____  Notes: ____

### W3. Folder drag to Desktop

- [ ] Drag a folder to the Desktop.
- [ ] Expected: folder and contents copy to Desktop.
- [ ] Pass / Fail: ____  Notes: ____

### W4. Known cosmetic: brief window flash during drag

Per the tauri-plugin-drag upstream tracker, Windows drag-out may show a brief
windowed flash. This is a known cosmetic issue; treat as acceptable for v1.

- [ ] Observed? Yes / No  Notes: ____

---

## Linux scenarios

> drag-out is NOT supported on Linux (tauri-plugin-drag has no GTK backend).
> Linux users should use the context menu to open the file manager.

### L1. Context menu "Open in File Manager"

- [ ] Right-click any file in the moss file tree.
- [ ] Expected: context menu shows "Open in File Manager".
- [ ] Click it. Expected: your default file manager opens at the file's parent
  directory.
- [ ] Pass / Fail: ____  Notes: ____

### L2. Plain drag does not crash

- [ ] Drag a file row; drag ends without dropping on another row.
- [ ] Expected: no error dialog; tree stays stable. startDrag silently fails
  (plugin not supported on GTK) and the error is swallowed.
- [ ] Pass / Fail: ____  Notes: ____

### L3. "Open in File Manager" on folder

- [ ] Right-click a folder.
- [ ] Expected: context menu shows "Open in File Manager".
- [ ] Click it. Expected: file manager opens at the folder's parent.
- [ ] Pass / Fail: ____  Notes: ____

---

## Known limitations (v1)

- **Drag icon**: OS drag shows no preview thumbnail (icon: ''). The OS
  supplies its own file glyph on macOS. On Windows, no icon may appear.
  Follow-up: expose drag-single.png / drag-stack.png paths via a Tauri
  command and wire them into startDrag({ icon: path }).

- **Windows flash**: cosmetic. Tracked upstream by CrabNebula.

- **Linux toast**: Linux shows no toast explaining that drag-out is unsupported;
  the context menu is the documented escape hatch.

---

## Automated coverage

The following scenarios are covered by Vitest unit tests (no physical machine
needed):

- `dragstart` on a single file calls `startDrag` with `[entry.path]`.
- `dragstart` with 2 Cmd+clicked files calls `startDrag` with both paths.
- Linux platform (`navigator.platform.includes('linux')`) causes wireDragOut
  to skip registration entirely (no listener added).
