# moss Markdown and Site Preview

The extension adds a CodeMirror source editor for Markdown plus two previews: a document preview that renders the current editor buffer, and a site preview for folders that already contain `.moss/`. The editor is optional; choose **moss Markdown** from a Markdown tab's editor picker or set it as that file type's default.

The preview engine is a native `moss` executable. A packaged macOS arm64 build is included when the VSIX is built with `MOSS_ENGINE_PATH=/path/to/moss`. Builds never download the executable implicitly. For local development, set `moss.enginePath` to an existing binary.

Run `npm install`, `npm run typecheck`, `npm test`, then `npm run package` from this directory. `MOSS_ENGINE_PATH` supplies the engine copied into `bin/moss`. Run `MOSS_ENGINE_PATH=/path/to/moss-cli npm run test:host` for the integrated browser and VS Code extension-host acceptance suite; it uses the installed VS Code application and isolated temporary profile directories.

**moss: Preview Folder** (the preview icon in a Markdown editor's title bar, or a folder's menu in the Explorer) shows the site in a panel beside the editor. A folder that is not a moss site yet is offered as one; previewing it adds a `.moss` folder. While a preview runs, the status bar names the folder; click it to show, stop or publish. **moss: Publish Folder…** hands the site to the moss app, which publishes every page in the site folder except those marked `draft: true`: to the site's address, or to mosspub.com the first time.

In a site's pages, typing `:::` offers moss's blocks and page settings complete from moss's own list. A line at the top of each page gives its address, its state since the last publish and its channels, and the Explorer marks drafts (D) and pages changed since the last publish (●). These read the last build, so a page shows them once a preview or build has made it.

The initial site preview disables plugins and serves the saved site tree. The document preview renders unsaved Markdown separately. The extension is an early integration: source preview currently depends on the `moss render --json` line protocol supplied by the paired engine build.
