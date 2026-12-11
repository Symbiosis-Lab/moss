//! Consolidated dev/CI codegen CLI — ONE bin, N emitters.
//!
//! Usage:
//!     cargo run --bin generate-artifacts --features dev-tools -- <emitter>...
//!     cargo run --bin generate-artifacts --features dev-tools -- --all
//!
//! Emitters (this dispatch table IS the authoritative list of committed
//! generated artifacts; no second hand-maintained table exists):
//!   bindings        apps/desktop/app/bindings.ts (from #[specta::specta] commands)
//!   asset-registry  packages/moss-ui/src/ui/editor/asset-registry.generated.ts
//!                   + the supported-assets reference page
//!   contract-docs   the contract reference page (tokens + components + fields)
//!   i18n-keys       packages/moss-ui/src/ui/i18n/rust-keys.generated.json (Rust-declared
//!                   i18n keys the TS ui-strings registry must resolve)
//!   search-runtime  crates/moss-build/src/js-src/site/search.generated.ts
//!                   (Pagefind mount URL +
//!                   palette strings — the site search runtime's Rust-owned
//!                   constants, so the client never hand-mirrors them)
//!   shortcode-catalog
//!                   packages/moss-syntax/src/contract/shortcodes.generated.ts
//!                   + fixture copies under packages/moss-syntax/fixtures/
//!                   (authoring
//!                   catalog from `moss_core::contract::shortcodes` — names,
//!                   attrs, asset attrs, templates, authorable flags)
//!
//! `i18n-keys`, `search-runtime` and `shortcode-catalog` write into the engine's
//! crates and packages (packages/moss-ui, crates/moss-build, packages/moss-syntax).
//!
//! Used by:
//! - Developers: `pnpm run bindings` / `pnpm run gen:assets`, or invoke the
//!   emitter directly after changing the corresponding Rust source, then
//!   commit the diff (e.g. `chore(bindings): ...`).
//! - CI: each emitter pairs with `git diff --exit-code` on its outputs to
//!   fail builds on stale generated files (hand-edits, missed regenerations).
//!   CI-ONLY, never pre-commit — the bin recompiles the full moss lib
//!   (16–25s warm), blowing the <5s pre-commit budget.
//!
//! Only the `bindings` emitter needs the app lib (`moss::…`); the others
//! import `moss_core` only. `moss::generate_typescript_bindings` is
//! `#[cfg(feature = "dev-tools")]` (the feature this [[bin]] requires) —
//! release builds never write these files. The
//! [[bin]] is gated behind `dev-tools` in crates/moss-desktop/Cargo.toml AND the source
//! lives outside `src/bin/` so the Tauri bundler's disk-scan stage doesn't
//! pick it up. See the comment above the [[bin]] entry in Cargo.toml for the
//! full reasoning (and the upstream tauri-cli bug it works around).

#[cfg(not(debug_assertions))]
fn main() {
    eprintln!("generate-artifacts is debug-only; run with default cargo profile");
    std::process::exit(1);
}

#[cfg(debug_assertions)]
fn main() {
    const USAGE: &str = "usage: generate-artifacts <emitter>... | --all\n\
         emitters: bindings, asset-registry, contract-docs, i18n-keys, search-runtime, shortcode-catalog";

    // Canonical emitter order for --all. Adding an emitter = add its
    // (name, function) pair here — this table is the artifact list.
    let all: &[(&str, fn() -> Result<(), String>)] = &[
        ("bindings", run_bindings),
        ("asset-registry", run_asset_registry),
        ("contract-docs", run_contract_docs),
        ("i18n-keys", run_i18n_keys),
        ("search-runtime", run_search_runtime),
        ("shortcode-catalog", run_shortcode_catalog),
    ];

    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("{}", USAGE);
        std::process::exit(2);
    }

    let selected: Vec<&(&str, fn() -> Result<(), String>)> =
        if args.iter().any(|a| a == "--all") {
            all.iter().collect()
        } else {
            let mut sel = Vec::new();
            for arg in &args {
                match all.iter().find(|(name, _)| name == arg) {
                    Some(entry) => sel.push(entry),
                    None => {
                        eprintln!("unknown emitter `{}`\n{}", arg, USAGE);
                        std::process::exit(2);
                    }
                }
            }
            sel
        };

    for (name, run) in selected {
        if let Err(e) = run() {
            eprintln!("error ({}): {}", name, e);
            std::process::exit(1);
        }
    }
}

/// Workspace root = two up from crates/moss-desktop (CARGO_MANIFEST_DIR).
#[cfg(debug_assertions)]
fn workspace_root() -> std::path::PathBuf {
    let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent().and_then(std::path::Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

// ─── bindings ────────────────────────────────────────────────────────────────
// Regenerates `apps/desktop/app/bindings.ts` from Rust `#[specta::specta]`
// annotations. The one emitter that links the app lib.

#[cfg(debug_assertions)]
fn run_bindings() -> Result<(), String> {
    // `generate_typescript_bindings` reroutes the tauri-specta import block
    // through the platform seam itself (see `reroute_bindings_imports` in
    // src/lib.rs). It has to happen there, not here: debug app startup calls
    // the same export, and when the reroute lived in this binary that caller
    // silently reverted the seam.
    let path = moss::generate_typescript_bindings()?;
    println!("bindings.ts regenerated at {}", path.display());
    Ok(())
}

// ─── asset-registry ─────────────────────────────────────────────────────────
// Generates `packages/moss-ui/src/ui/editor/asset-registry.generated.ts` (+ the docs
// table) from the Rust `ASSET_REGISTRY` SSOT in
// `crates/moss-core/src/resolve/asset_registry.rs`.
//
// Why a dedicated emit and not `tauri-specta`: `tauri-specta` exports *types
// and command signatures*, not arbitrary const data. The editor needs the
// registry **synchronously** during a drop (cannot await an IPC round-trip).
// So we emit a TS const, CI-diff-guarded exactly like `bindings.ts`.

#[cfg(debug_assertions)]
fn run_asset_registry() -> Result<(), String> {
    use moss_core::resolve::asset_registry::all_assets;
    use moss_core::resolve::ext_kind::{is_transclusion_site_embed, is_typed_site_embed, ExtKind};

    let repo_root = workspace_root();

    // ── 1. Emit packages/moss-ui/src/ui/editor/asset-registry.generated.ts ────────────
    let mut out = String::new();
    out.push_str("// @generated by `pnpm run gen:assets` — DO NOT EDIT.\n");
    out.push_str("// Embed string construction is NOT in this registry — an inserted embed comes from\n");
    out.push_str("// `embedFor` (cm-drop.ts). `standardEmbed`: the engine renders `![](file)` of this\n");
    out.push_str("// kind as the embed itself (an image, `is_typed_site_embed`, or `is_transclusion_site_embed`), so the editor inserts that form.\n");
    out.push_str("export interface AssetInfo { ext:string; kind:string; mime:string; canEmbed:boolean; acceptOnDrop:boolean; standardEmbed:boolean; label:string; iconKey:string; }\n\n");
    out.push_str("export const ASSET_REGISTRY: readonly AssetInfo[] = [\n");
    for a in all_assets() {
        out.push_str(&format!(
            "  {{ ext:{:?}, kind:{:?}, mime:{:?}, canEmbed:{}, acceptOnDrop:{}, standardEmbed:{}, label:{:?}, iconKey:{:?} }},\n",
            a.ext,
            format!("{:?}", a.kind),
            a.mime,
            a.can_embed,
            a.accept_on_drop,
            a.kind == ExtKind::Image
                || is_typed_site_embed(&format!("x.{}", a.ext))
                || is_transclusion_site_embed(&format!("x.{}", a.ext)),
            a.label,
            a.icon_key,
        ));
    }
    out.push_str("];\n\n");
    out.push_str("const BY_EXT = new Map(ASSET_REGISTRY.map(a => [a.ext, a]));\n");
    out.push_str("function extOf(p: string): string { const i = p.lastIndexOf('.'); return i < 0 ? '' : p.slice(i + 1).toLowerCase(); }\n");
    out.push_str("export function lookupAsset(extOrPath: string): AssetInfo | undefined { return BY_EXT.get(extOrPath.toLowerCase()) ?? BY_EXT.get(extOf(extOrPath)); }\n");
    out.push_str("export function canEmbed(path: string): boolean { return lookupAsset(path)?.canEmbed ?? false; }\n");
    out.push_str("export function acceptOnDrop(path: string): boolean { return lookupAsset(path)?.acceptOnDrop ?? false; }\n");

    let ts_dest = workspace_root().join("packages/moss-ui/src/ui/editor/asset-registry.generated.ts");
    std::fs::write(&ts_dest, &out)
        .map_err(|e| format!("writing {}: {}", ts_dest.display(), e))?;
    println!("asset-registry.generated.ts regenerated at {}", ts_dest.display());

    // ── 2. Emit the supported-assets reference page ──────────────────────────
    emit_asset_docs_table(&repo_root)
}

/// Emit the supported-assets reference page from the registry SSOT.
/// The table is grouped by `kind` and documents embed + drop behaviour for
/// every extension moss knows about.
#[cfg(debug_assertions)]
fn emit_asset_docs_table(repo_root: &std::path::Path) -> Result<(), String> {
    use moss_core::resolve::asset_registry::all_assets;

    let mut md = String::new();
    md.push_str("<!-- @generated by `pnpm run gen:assets` — DO NOT EDIT.\n");
    md.push_str("     Source of truth: crates/moss-core/src/resolve/asset_registry.rs\n");
    md.push_str("     Re-generate:     pnpm run gen:assets -->\n\n");
    md.push_str("# Supported assets\n\n");
    md.push_str("All file types that moss recognises during drag-and-drop, paste, and build. ");
    md.push_str("This table is generated from\n");
    md.push_str("`crates/moss-core/src/resolve/asset_registry.rs` — the single source of truth.\n\n");
    md.push_str("**Embeds inline** — the file renders as `<img>`, `<video>`, `<audio>`, or similar in the build output.\n\n");
    md.push_str("**Accept on drop** — dropping the file onto the editor inserts an embed: `![](path)`, written from the page, for an image, video, audio file, PDF, HTML page or 3D model; `![[name]]` for a page, table or notebook.\n");
    md.push_str("Files where this column is `no` are still imported to the project folder but no embed is inserted.\n\n");

    // Collect distinct kinds in insertion order (preserve registry order).
    let assets = all_assets();
    let mut seen_kinds: Vec<String> = Vec::new();
    for a in assets {
        let k = format!("{:?}", a.kind);
        if !seen_kinds.contains(&k) {
            seen_kinds.push(k);
        }
    }

    for kind in &seen_kinds {
        // Section heading uses the kind name directly (Image, Video, Audio, …).
        md.push_str(&format!("## {kind}\n\n"));
        md.push_str("| Extension | MIME type | Embeds inline | Accept on drop | Notes |\n");
        md.push_str("|-----------|-----------|:---:|:---:|-------|\n");
        for a in assets.iter().filter(|a| format!("{:?}", a.kind) == *kind) {
            let embed_cell = if a.can_embed { "yes" } else { "no" };
            let drop_cell  = if a.accept_on_drop { "yes" } else { "no" };
            // Derive a short note from the label when it contains extra context
            // (e.g. "Video (not web-playable)") so the table stays informative.
            let note = if a.label.contains('(') {
                // Extract the parenthesised substring.
                a.label.split('(').nth(1).unwrap_or("").trim_end_matches(')').trim()
            } else {
                ""
            };
            md.push_str(&format!(
                "| `.{ext}` | `{mime}` | {embed} | {drop} | {note} |\n",
                ext   = a.ext,
                mime  = a.mime,
                embed = embed_cell,
                drop  = drop_cell,
                note  = note,
            ));
        }
        md.push('\n');
    }

    let docs_ref = repo_root.join("docs/reference");
    std::fs::create_dir_all(&docs_ref)
        .map_err(|e| format!("creating {}: {}", docs_ref.display(), e))?;
    let md_dest = docs_ref.join("supported-assets.md");
    std::fs::write(&md_dest, &md)
        .map_err(|e| format!("writing {}: {}", md_dest.display(), e))?;
    println!("supported-assets.md regenerated at {}", md_dest.display());
    Ok(())
}

// ─── contract-docs ──────────────────────────────────────────────────────────
// Regenerates the moss HTML/CSS contract reference from the federated sources
// in `crates/moss-core/src/contract/`.
//
// Token definitions are now generated at build time from tokens.json and
// prepended to site.css in `crates/moss-desktop/src/build/render/blocking.rs`.
// This emitter only writes the contract reference page listing every token,
// component, and frontmatter-field entry.

#[cfg(debug_assertions)]
fn run_contract_docs() -> Result<(), String> {
    use moss_core::contract::components::{Status, COMPONENTS};
    use moss_core::contract::custom_props::{CUSTOM_PROPS, SCOPE_ATTRS};
    use moss_core::contract::frontmatter::frontmatter_fields;
    use moss_core::contract::tokens::load_tokens;
    use std::fs;

    let tokens = load_tokens().map_err(|e| format!("load_tokens: {}", e))?;

    let mut md = String::new();
    md.push_str("# moss HTML/CSS contract reference\n\n");
    md.push_str("**Contract version:** 1\n\n");
    md.push_str(
        "> Generated by `cargo run --bin generate-artifacts --features dev-tools -- contract-docs`.\n",
    );
    md.push_str("> Do not edit by hand: changes are overwritten on regeneration.\n\n");
    md.push_str("Sources:\n");
    md.push_str("- Tokens: `crates/moss-core/src/contract/tokens.json`\n");
    md.push_str("- Components: `crates/moss-core/src/contract/components.rs`\n\n");

    md.push_str("## Tokens (CSS variables)\n\n");
    for group in &tokens.groups {
        let title = group
            .name
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_default()
            + &group.name[group.name.chars().next().map(|c| c.len_utf8()).unwrap_or(0)..];
        md.push_str(&format!("### {}\n\n", title));
        if let Some(desc) = &group.description {
            md.push_str(&format!("{}\n\n", desc));
        }
        md.push_str("| Variable | Light | Dark | Description |\n");
        md.push_str("|---|---|---|---|\n");
        for token in &group.entries {
            let dark_cell = token.dark_value.as_deref().unwrap_or("—");
            md.push_str(&format!(
                "| `--{}` | `{}` | {} | {} |\n",
                token.name,
                token.value,
                if token.dark_value.is_some() { format!("`{}`", dark_cell) } else { dark_cell.to_string() },
                token.description.as_deref().unwrap_or("")
            ));
        }
        md.push('\n');
    }

    md.push_str("## Custom properties (theming escape hatches)\n\n");
    md.push_str(
        "Properties moss's stylesheets read as `var(--moss-x, fallback)` and never \
declare. Unlike tokens, they have **no value until you set one**, and you set them \
on a component or a scope rather than in `:root {}` — which is what makes them the \
right tool for reconfiguring one component instead of restyling the site.\n\n",
    );
    md.push_str("| Property | Set on | Default | What it does |\n");
    md.push_str("|---|---|---|---|\n");
    for prop in CUSTOM_PROPS {
        md.push_str(&format!(
            "| `{}` | `{}` | `{}` | {} |\n",
            prop.name, prop.owner, prop.default, prop.description
        ));
    }
    md.push('\n');

    md.push_str("## Structural attributes\n\n");
    md.push_str(
        "`data-*` attributes moss emits on elements that carry no `moss-*` class. Scope \
page-level rules to these rather than to markup that merely happens to be unique \
today.\n\n",
    );
    md.push_str("| Selector | Attribute | Values | What it marks |\n");
    md.push_str("|---|---|---|---|\n");
    for attr in SCOPE_ATTRS {
        let values = if attr.values.is_empty() {
            "(free-form)".to_string()
        } else {
            attr.values.iter().map(|v| format!("`{}`", v)).collect::<Vec<_>>().join(", ")
        };
        md.push_str(&format!(
            "| `{}` | `{}` | {} | {} |\n",
            attr.selector, attr.name, values, attr.description
        ));
    }
    md.push('\n');

    md.push_str("## Components (HTML classes)\n\n");
    md.push_str(
        "Every `moss-*` class moss emits, with its kind, accepted attributes, and example usage.\n\n",
    );
    let public_components: Vec<_> = COMPONENTS.iter().collect();
    md.push_str(&format!("Total entries: **{}**.\n\n", public_components.len()));

    for entry in &public_components {
        md.push_str(&format!("### `.{}`\n\n", entry.class));
        let status_str = match entry.status {
            Status::Confirmed => "Confirmed",
            Status::Emerging => "Emerging",
        };
        md.push_str(&format!(
            "**Kind:** {} | **Status:** {} | **Since:** {}\n\n",
            entry.kind, status_str, entry.since
        ));
        if !entry.parent.is_empty() {
            md.push_str(&format!("**Parent:** `.{}`\n\n", entry.parent));
        }
        if !entry.description.is_empty() {
            md.push_str(&format!("{}\n\n", entry.description));
        }
        if !entry.data_attrs.is_empty() {
            md.push_str("**Attributes:**\n\n");
            md.push_str("| Attribute | Values | Default | Description |\n");
            md.push_str("|---|---|---|---|\n");
            for attr in entry.data_attrs {
                let values = if attr.values.is_empty() {
                    "(free-form)".to_string()
                } else {
                    attr.values
                        .iter()
                        .map(|v| format!("`{}`", v))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                md.push_str(&format!(
                    "| `{}` | {} | `{}` | {} |\n",
                    attr.name, values, attr.default, attr.description
                ));
            }
            md.push('\n');
        }
        if !entry.example_markdown.is_empty() {
            md.push_str("**Markdown:**\n\n```markdown\n");
            md.push_str(entry.example_markdown);
            md.push_str("\n```\n\n");
        }
        md.push_str("**HTML:**\n\n```html\n");
        md.push_str(entry.example_html);
        md.push_str("\n```\n\n");
    }

    // --- Frontmatter fields section ---
    md.push_str("## Frontmatter fields\n\n");
    md.push_str("All builtin frontmatter fields recognized by moss, derived from the SSOT in\n");
    md.push_str("`crates/moss-core/src/schema_fields.rs`.\n\n");
    md.push_str("> Fields marked **[internal]** are not exposed in the editor form.\n");
    md.push_str("> They exist for the build pipeline or are auto-generated.\n\n");

    // Collect fields and group them.
    let fm_fields = frontmatter_fields();
    let mut groups: std::collections::BTreeMap<&str, Vec<_>> = std::collections::BTreeMap::new();
    for f in &fm_fields {
        let group = if f.group.is_empty() { "[internal]" } else { f.group };
        groups.entry(group).or_default().push(f);
    }

    // Public groups first (non-empty group name), then [internal].
    let mut public_groups: Vec<&str> = groups.keys().copied().filter(|g| *g != "[internal]").collect();
    public_groups.sort();
    let mut ordered_groups: Vec<&str> = public_groups;
    if groups.contains_key("[internal]") {
        ordered_groups.push("[internal]");
    }

    for group_name in &ordered_groups {
        let fields = &groups[group_name];
        md.push_str(&format!("### {}\n\n", group_name));
        md.push_str("| Field | Type | Default | Allowed values | Description |\n");
        md.push_str("|---|---|---|---|---|\n");
        for f in fields {
            let default_cell = f.default.unwrap_or("—");
            let enum_cell = f.enum_values
                .map(|vals| vals.iter().map(|v| format!("`{}`", v)).collect::<Vec<_>>().join(", "))
                .unwrap_or_else(|| "—".to_string());
            let name_cell = if f.skip_schema {
                format!("`{}` [internal]", f.name)
            } else {
                format!("`{}`", f.name)
            };
            md.push_str(&format!(
                "| {} | `{}` | `{}` | {} | {} |\n",
                name_cell,
                f.field_type,
                default_cell,
                enum_cell,
                f.description.replace('|', "\\|"),
            ));
        }
        md.push('\n');
    }

    // Write the file.
    let out_path = workspace_root()
        .join("docs")
        .join("reference")
        .join("contract.md");
    fs::create_dir_all(out_path.parent().unwrap())
        .map_err(|e| format!("create {}: {}", out_path.parent().unwrap().display(), e))?;
    fs::write(&out_path, md).map_err(|e| format!("write contract.md: {}", e))?;
    println!("contract.md regenerated at {}", out_path.display());
    Ok(())
}

// ─── i18n-keys ──────────────────────────────────────────────────────────────
// Dumps the Rust-DECLARED i18n keys that the TypeScript ui-strings registry
// must resolve, for the cross-language key-set parity test (natively-emitted
// key dumps, never node-regex over Rust).
//
// Keyspace: `crates/moss-desktop/src/i18n/strings.rs` (site output,
// flat snake_case keys) and `packages/moss-ui/src/ui/i18n/ui-strings.ts` (webview UI,
// dotted keys) are documented-DISJOINT registries — ui-strings.ts line 3 says
// so explicitly, and infra/app_advisory.rs inventories the four separate
// string surfaces. No key crosses that pair. The one contract where a
// Rust-declared key IS resolved by the TS table: `BUILTIN_FIELDS.label_key`
// ("chip.<name>.label", crates/moss-core/src/schema_fields.rs) flows to the
// frontend via the schema and is looked up in UiStringMap (chipLabel() in
// packages/moss-ui/src/ui/i18n/index.ts warns-and-falls-back on a miss — runtime-only
// today). This dump makes that contract mechanically checkable:
// packages/moss-ui/src/ui/i18n/__tests__/rust-keys-parity.test.ts set-diffs it against
// the TS table in both directions.

#[cfg(debug_assertions)]
fn run_i18n_keys() -> Result<(), String> {
    use moss_core::schema_fields::BUILTIN_FIELDS;

    let mut keys: Vec<&str> = BUILTIN_FIELDS
        .iter()
        .map(|f| f.label_key)
        .filter(|k| !k.is_empty())
        .collect();
    keys.sort_unstable();
    keys.dedup();

    // Frontmatter hints ("fm_hint.<name>"): one per schema-exposed field. The
    // English text canonical in `description` is surfaced to the user through
    // the i18n table (chip tooltips), so every non-skip_schema field must resolve a hint string in
    // every locale. skip_schema fields never render as chips, so they carry
    // no hint. Derived from `name` here rather than a per-entry string in the
    // table: the format is fixed and a hand-typed copy could only drift.
    let mut hint_keys: Vec<String> = BUILTIN_FIELDS
        .iter()
        .filter(|f| !f.skip_schema)
        .map(|f| format!("fm_hint.{}", f.name))
        .collect();
    hint_keys.sort_unstable();
    hint_keys.dedup();

    // The bundled set is a seeded global, not a static: `get_bundled_plugin_names`
    // reads only what a binary seeded into moss-build, and this one is not the app
    // so nothing seeds it at startup. Without this the dump silently loses every
    // bundled channel and keeps only the built-in one — which is the omission this
    // file exists to make visible.
    moss::plugins::bundled_embed::seed();

    let mut channel_ids: Vec<String> = moss::plugins::registry::get_builtin_channel_ids()
        .iter()
        .map(|s| s.to_string())
        .chain(moss::plugins::bundled::get_bundled_plugin_names().iter().map(|s| s.to_string()))
        .collect();
    channel_ids.sort();
    channel_ids.dedup();

    // Keys are const identifiers ("chip.<name>.label"); anything needing JSON
    // escaping indicates table corruption — refuse rather than mis-emit.
    for k in keys.iter().copied().chain(hint_keys.iter().map(String::as_str)) {
        if k.contains('"') || k.contains('\\') || k.chars().any(|c| c.is_control()) {
            return Err(format!("i18n key {:?} needs JSON escaping — refusing to emit", k));
        }
    }

    let mut out = String::new();
    out.push_str("{\n");
    out.push_str(
        "  \"$comment\": \"@generated by the moss desktop app's artifact generator (i18n-keys) — DO NOT EDIT. Rust-declared i18n keys the TS registry (ui-strings.ts) must resolve. Source: crates/moss-core/src/schema_fields.rs (BUILTIN_FIELDS.label_key) and the desktop app's built-in channels. Parity test: __tests__/rust-keys-parity.test.ts.\",\n",
    );
    out.push_str("  \"chipLabelKeys\": [\n");
    for (i, k) in keys.iter().enumerate() {
        let comma = if i + 1 < keys.len() { "," } else { "" };
        out.push_str(&format!("    \"{}\"{}\n", k, comma));
    }
    out.push_str("  ],\n");
    // Every channel moss ships. The row takes its name from the locale alone,
    // so this dump is what makes a missing `channels.name.<id>` key a failing
    // test rather than a Title-Cased id in the UI.
    out.push_str("  \"channelNameKeys\": [\n");
    for (i, id) in channel_ids.iter().enumerate() {
        let comma = if i + 1 < channel_ids.len() { "," } else { "" };
        out.push_str(&format!("    \"channels.name.{}\"{}\n", id, comma));
    }
    out.push_str("  ],\n");
    out.push_str("  \"fmHintKeys\": [\n");
    for (i, k) in hint_keys.iter().enumerate() {
        let comma = if i + 1 < hint_keys.len() { "," } else { "" };
        out.push_str(&format!("    \"{}\"{}\n", k, comma));
    }
    out.push_str("  ]\n");
    out.push_str("}\n");

    let dest = workspace_root().join("packages/moss-ui/src/ui/i18n/rust-keys.generated.json");
    std::fs::write(&dest, &out).map_err(|e| format!("writing {}: {}", dest.display(), e))?;
    println!("rust-keys.generated.json regenerated at {}", dest.display());
    Ok(())
}

// The site search runtime's Rust-owned constants, lowered across the language
// boundary (the codegen rule) instead of hand-mirrored: the Pagefind
// mount URL (`ServedPath::search_mount_url`, which the client needs both to
// import the bundle and to pin Pagefind's `baseUrl`) and the palette strings
// (`i18n/strings.rs`, which also feed the server-emitted nav button).

#[cfg(debug_assertions)]
fn run_search_runtime() -> Result<(), String> {
    use moss::build::served_path::ServedPath;
    use moss::i18n::{t, Language};

    // Client tags follow `Language::from_bcp47`'s resolution of <html lang>.
    const LANGS: [(Language, &str); 4] = [
        (Language::En, "en"),
        (Language::De, "de"),
        (Language::ZhHans, "zh-hans"),
        (Language::ZhHant, "zh-hant"),
    ];
    // Totality guard: a new `Language` variant makes this match non-exhaustive
    // and fails compilation HERE, forcing a (variant, client-tag) entry above —
    // otherwise the artifact would silently ship without the new language.
    let _language_totality = |l: Language| match l {
        Language::En | Language::ZhHans | Language::ZhHant | Language::De => (),
    };
    const FIELDS: [(&str, &str); 4] = [
        ("label", "nav_search"),
        ("placeholder", "search_placeholder"),
        ("empty", "search_no_matches"),
        ("resultsLabel", "search_results_label"),
    ];

    let mut out = String::new();
    out.push_str(
        "// @generated by `cargo run --bin generate-artifacts --features dev-tools -- search-runtime`\n\
         // — DO NOT EDIT. Sources: crates/moss-build/src/build/served_path.rs (search_mount_url),\n\
         // crates/moss-build/src/i18n/strings.rs (nav_search, search_*).\n\n",
    );
    out.push_str(&format!(
        "/** Pagefind bundle mount, and the palette's pinned Pagefind `baseUrl` denominator. */\nexport const BUNDLE_PATH = {:?};\n\n",
        ServedPath::search_mount_url()
    ));
    out.push_str(
        "export interface SearchStrings {\n  label: string;\n  placeholder: string;\n  empty: string;\n  resultsLabel: string;\n}\n\n",
    );
    out.push_str("export const STRINGS: Record<\"en\" | \"de\" | \"zh-hans\" | \"zh-hant\", SearchStrings> = {\n");
    for (lang, tag) in LANGS {
        out.push_str(&format!("  {:?}: {{\n", tag));
        for (field, key) in FIELDS {
            let value = t(lang, key);
            if value == key {
                return Err(format!("i18n key {:?} missing for {:?}", key, tag));
            }
            out.push_str(&format!("    {}: {:?},\n", field, value));
        }
        out.push_str("  },\n");
    }
    out.push_str("};\n");

    let dest = workspace_root().join("crates/moss-build/src/js-src/site/search.generated.ts");
    std::fs::write(&dest, &out).map_err(|e| format!("writing {}: {}", dest.display(), e))?;
    println!("search.generated.ts regenerated at {}", dest.display());
    Ok(())
}

// ─── shortcode-catalog ──────────────────────────────────────────────────────
// Generates `packages/moss-syntax/src/contract/shortcodes.generated.ts` from
// the Rust catalog SSOT in `crates/moss-core/src/contract/shortcodes.rs`
// (emitted into `@symbiosis-lab/moss-syntax`): the editor's
// hand-written shortcode knowledge (`SHORTCODE_CATALOG` structure,
// `ASSET_ATTR_BY_SHORTCODE`) is a generated artifact so it can never drift
// from `ShortcodeKind` again.
//
// The same run copies the golden-vector fixtures the package's tests read
// into `packages/moss-syntax/fixtures/` (the split-out mirror ships
// only the package subtree, so out-of-tree `../../crates/…` fixture reads
// would break the mirror's CI; single source stays Rust — the copy is a
// build artifact, not a fork). Both the catalog and the copies are diff-gated
// in pr.yml's generated-artifacts step.

#[cfg(debug_assertions)]
fn run_shortcode_catalog() -> Result<(), String> {
    use moss_core::contract::shortcodes::catalog;

    let mut out = String::new();
    out.push_str(
        "// @generated by `cargo run --bin generate-artifacts --features dev-tools -- shortcode-catalog`\n\
         // — DO NOT EDIT. Source of truth: crates/moss-core/src/contract/shortcodes.rs\n\
         // (+ `ShortcodeKind` in crates/moss-core/src/ast/shortcode.rs).\n\
         // Structure only — labels, hints and translations are host overlays,\n\
         // kept out of this generated table so it stays host-agnostic.\n\n",
    );
    out.push_str("export interface ShortcodeAttrInfo {\n");
    out.push_str("  readonly name: string;\n");
    out.push_str("  /** Present when this attr's VALUE names an asset file; editors scope asset search to these kinds. */\n");
    out.push_str("  readonly assetKinds?: readonly string[];\n");
    out.push_str("  /** True for a bare keyword inserted WITHOUT `=` (e.g. `{scroll}`). Omitted (false) is an ordinary `key=value` attr. */\n");
    out.push_str("  readonly flag?: boolean;\n");
    out.push_str("  /** The whole numbers a `key=value` attr takes, `[min, max]`, when an editor can offer them as choices. */\n");
    out.push_str("  readonly range?: readonly [number, number];\n");
    out.push_str("  /** The words a `key=value` attr takes, when they are a closed set. */\n");
    out.push_str("  readonly values?: readonly string[];\n");
    out.push_str("  /** Flags in one group exclude each other; the parser keeps the last written. */\n");
    out.push_str("  readonly group?: string;\n");
    out.push_str("}\n\n");
    out.push_str("export interface ShortcodeInfo {\n");
    out.push_str("  /** Fence name: `:::name`. */\n");
    out.push_str("  readonly name: string;\n");
    out.push_str("  readonly attrs: readonly ShortcodeAttrInfo[];\n");
    out.push_str("  /** The opening-line attr that names this shortcode's asset (`hero` → `image`). */\n");
    out.push_str("  readonly assetAttr?: string;\n");
    out.push_str("  /** Canonical English insertion template, CM6 snippet syntax (`${n:placeholder}` tab stops). */\n");
    out.push_str("  readonly canonicalTemplate: string;\n");
    out.push_str("  /** False = parses and renders but is never offered to authors (e.g. `apply`). */\n");
    out.push_str("  readonly authorable: boolean;\n");
    out.push_str("  /** How the block reads a column count; absent when it takes none. */\n");
    out.push_str("  readonly count?: ShortcodeCountInfo;\n");
    out.push_str("}\n\n");
    out.push_str("export interface ShortcodeCountInfo {\n");
    out.push_str("  /** A ratio (`1:2`) counts as its parts; otherwise only a whole number is a count. */\n");
    out.push_str("  readonly ratio: boolean;\n");
    out.push_str("  /** Words that, written first, give the block its own layout and turn the count off. */\n");
    out.push_str("  readonly layoutWords: readonly string[];\n");
    out.push_str("}\n\n");
    out.push_str("/** Each width word an opening line takes, and the width it sets (`full` is `screen`; `body` is the default). */\n");
    out.push_str("export const WIDTH_TOKENS: readonly (readonly [string, string])[] = [\n");
    for (word, width) in moss_core::ast::attrs::WIDTH_TOKENS {
        out.push_str(&format!("  [{word:?}, {width:?}],\n"));
    }
    out.push_str("];\n\n");
    out.push_str("export const SHORTCODES: readonly ShortcodeInfo[] = [\n");
    for e in catalog() {
        out.push_str("  {\n");
        out.push_str(&format!("    name: {:?},\n", e.name));
        if e.attrs.is_empty() {
            out.push_str("    attrs: [],\n");
        } else {
            out.push_str("    attrs: [\n");
            for a in e.attrs {
                let mut fields = format!("name: {:?}", a.name);
                if !a.asset_kinds.is_empty() {
                    let kinds = a
                        .asset_kinds
                        .iter()
                        .map(|k| format!("{:?}", format!("{:?}", k)))
                        .collect::<Vec<_>>()
                        .join(", ");
                    fields.push_str(&format!(", assetKinds: [{}]", kinds));
                }
                if a.flag {
                    fields.push_str(", flag: true");
                }
                if let Some((min, max)) = a.range {
                    fields.push_str(&format!(", range: [{min}, {max}]"));
                }
                if !a.values.is_empty() {
                    let words = a.values.iter().map(|v| format!("{v:?}")).collect::<Vec<_>>().join(", ");
                    fields.push_str(&format!(", values: [{words}]"));
                }
                if let Some(group) = a.group {
                    fields.push_str(&format!(", group: {group:?}"));
                }
                out.push_str(&format!("      {{ {} }},\n", fields));
            }
            out.push_str("    ],\n");
        }
        if let Some(attr) = e.asset_attr {
            out.push_str(&format!("    assetAttr: {:?},\n", attr));
        }
        out.push_str(&format!("    canonicalTemplate: {:?},\n", e.canonical_template));
        out.push_str(&format!("    authorable: {},\n", e.authorable));
        if let Some(count) = e.count {
            let words = count.layout_words.iter().map(|w| format!("{w:?}")).collect::<Vec<_>>().join(", ");
            out.push_str(&format!("    count: {{ ratio: {}, layoutWords: [{words}] }},\n", count.ratio));
        }
        out.push_str("  },\n");
    }
    out.push_str("];\n");

    let dest = workspace_root().join("packages/moss-syntax/src/contract/shortcodes.generated.ts");
    std::fs::write(&dest, &out).map_err(|e| format!("writing {}: {}", dest.display(), e))?;
    println!("shortcodes.generated.ts regenerated at {}", dest.display());

    // Golden-vector fixture copies — sources stay the single
    // source of truth beside the Rust tests that also read them.
    const FIXTURE_COPIES: &[(&str, &str)] = &[
        (
            "crates/moss-core/tests/fixtures/attr-value.vectors.json",
            "packages/moss-syntax/fixtures/attr-value.vectors.json",
        ),
        (
            "crates/moss-core/tests/fixtures/math-delimiters.vectors.json",
            "packages/moss-syntax/fixtures/math-delimiters.vectors.json",
        ),
        (
            "crates/moss-core/tests/fixtures/shortcode_structure_corpus.json",
            "packages/moss-syntax/fixtures/shortcode_structure_corpus.json",
        ),
        (
            "crates/moss-core/tests/fixtures/folder-embed-params.vectors.json",
            "packages/moss-syntax/fixtures/folder-embed-params.vectors.json",
        ),
        (
            "crates/moss-core/tests/fixtures/fence-counts.vectors.json",
            "packages/moss-syntax/fixtures/fence-counts.vectors.json",
        ),
    ];
    let root = workspace_root();
    for (src, dst) in FIXTURE_COPIES {
        let (src, dst) = (root.join(src), root.join(dst));
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("creating {}: {}", parent.display(), e))?;
        }
        std::fs::copy(&src, &dst)
            .map_err(|e| format!("copying {} -> {}: {}", src.display(), dst.display(), e))?;
        println!("fixture copied to {}", dst.display());
    }
    Ok(())
}
