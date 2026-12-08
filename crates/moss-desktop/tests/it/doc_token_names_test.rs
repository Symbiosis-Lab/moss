//! Guards the token names quoted in moss's user-facing guide.
//!
//! moss teaches `--moss-*` customization in `crates/moss-build/src/assets/skills/moss/`, the
//! agent skill, `include_dir!`-embedded and written into the project's agent config on every
//! build (`cli::agents::sync`).
//!
//! It is not canonical for token NAMES. `crates/moss-core/src/contract/tokens.json` is, and
//! `moss describe --json` and the contract reference are generated from it. Prose is
//! allowed to teach the model; it is not allowed to invent vocabulary.
//!
//! WHY THIS TEST EXISTS. Without it the two homes drift independently: the skill
//! teaches a token that is not in `tokens.json`, and an agent that follows it writes CSS that
//! silently does nothing. Prose is not compiled.
//!
//! The check is deliberately narrow: it asserts NAMES resolve, not that the prose is good.
//! Names are mechanical and this repo keeps mechanical rules; prose quality is review's job.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::open_crate;
use open_crate::open_crate_dir;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent().and_then(std::path::Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

/// Every `--moss-*` custom property defined in the tokens SSOT.
fn defined_tokens() -> BTreeSet<String> {
    let raw = std::fs::read_to_string(
        open_crate_dir("moss-core").join("src/contract/tokens.json"),
    )
    .expect("read tokens.json");
    let json: serde_json::Value = serde_json::from_str(&raw).expect("parse tokens.json");

    let mut out = BTreeSet::new();
    // Groups are objects whose non-`$`-prefixed keys are token names.
    fn walk(v: &serde_json::Value, out: &mut BTreeSet<String>) {
        if let Some(map) = v.as_object() {
            for (k, child) in map {
                if k.starts_with('$') {
                    continue;
                }
                // A token node carries `$value`; anything else is a group to recurse into.
                if child.get("$value").is_some() {
                    out.insert(format!("--{k}"));
                } else {
                    walk(child, out);
                }
            }
        }
    }
    walk(&json, &mut out);
    out
}

/// Every `--moss-*` name a component reads, from the second SSOT.
///
/// A `--moss-*` name is legal in prose if it is a site-wide token OR a declared
/// custom property. The two are different things — a token is set in `:root {}`
/// and cascades, a custom property is set on a component or a scope and
/// reconfigures it — but both are real vocabulary that `moss describe --json`
/// reports, and prose has to be able to teach both.
///
/// Before `CUSTOM_PROPS` existed, the only way to cite one of these was the
/// hand-maintained `INTENTIONALLY_UNDEFINED` list below. That list was the
/// symptom; this table is the cure.
fn defined_custom_props() -> BTreeSet<String> {
    moss_core::contract::custom_props::CUSTOM_PROPS
        .iter()
        .map(|p| p.name.to_string())
        .collect()
}

/// `--moss-*` names that are in neither SSOT and are cited anyway.
///
/// Empty, and meant to stay that way: `--moss-nav-width` lived here until it
/// became a declared custom property owned by `main-nav`. Anything that belongs
/// in prose belongs in one of the two tables — adding a name here means the
/// documentation can cite something `moss describe` will not report, which is
/// the exact failure this file exists to prevent. Kept as a seam so a genuine
/// one-off has somewhere to go WITH its reason, rather than silently widening
/// the regex.
const INTENTIONALLY_UNDEFINED: &[&str] = &[];

fn cited_tokens(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "md") {
                let Ok(text) = std::fs::read_to_string(&p) else {
                    continue;
                };
                for (idx, _) in text.match_indices("--moss-") {
                    let name: String = text[idx..]
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                        .collect();
                    // `--moss-*` in prose is a wildcard meaning "any moss token", and the
                    // trailing `*` is not name-legal, so it truncates to a bare `--moss-`.
                    // Skip that and any other incomplete stem rather than reporting the
                    // documentation's own shorthand as a fabricated token.
                    if name == "--moss-" || name.ends_with('-') {
                        continue;
                    }
                    found.push((p.clone(), name));
                }
            }
        }
    }
    found
}

fn assert_all_defined(label: &str, dir: PathBuf) {
    assert!(dir.is_dir(), "{label}: {} does not exist", dir.display());
    let defined = defined_tokens();
    assert!(
        defined.len() > 40,
        "token extraction looks broken — only {} tokens parsed from tokens.json",
        defined.len()
    );

    let props = defined_custom_props();
    assert!(
        !props.is_empty(),
        "custom-property extraction looks broken — CUSTOM_PROPS is empty"
    );

    let root = repo_root();
    let mut bad: Vec<String> = Vec::new();
    for (file, name) in cited_tokens(&dir) {
        if defined.contains(&name)
            || props.contains(&name)
            || INTENTIONALLY_UNDEFINED.contains(&name.as_str())
        {
            continue;
        }
        let rel = file.strip_prefix(&root).unwrap_or(&file).display();
        bad.push(format!("  {rel}: {name}"));
    }
    bad.sort();
    bad.dedup();

    assert!(
        bad.is_empty(),
        "{label} cites {} `--moss-*` name(s) that are in neither SSOT \
         (crates/moss-core/src/contract/tokens.json, crates/moss-core/src/contract/custom_props.rs):\n{}\n\n\
         Prose may teach the model, but it may not invent vocabulary. Use a name \
         `moss describe --json` reports — a site-wide token, or a component's declared \
         custom property. If a component really does read this name, add it to CUSTOM_PROPS \
         with its owner and default; that makes it discoverable, which citing it in prose alone \
         never does.",
        bad.len(),
        bad.join("\n")
    );
}

/// Every `moss-*` class moss actually emits, from the components SSOT.
fn defined_classes() -> BTreeSet<String> {
    moss_core::contract::components::COMPONENTS
        .iter()
        .map(|c| c.class.to_string())
        .collect()
}

/// `moss-*` strings in prose that are not class names at all.
///
/// The regex cannot tell a CSS class from an npm scope, so the few non-class
/// uses are listed here WITH what they are. Keep this list about identifiers
/// that merely start with `moss-`; a real class that moss emits belongs in
/// COMPONENTS, not here.
const NOT_CLASS_NAMES: &[&str] = &[
    // npm package: `@symbiosis-lab/moss-api`.
    "moss-api",
    // npm package prefix, cited as the shape `moss-plugin-<name>`.
    "moss-plugin",
    // GitHub repo: `Symbiosis-Lab/moss-registry`.
    "moss-registry",
    // directory: `.moss-email/welcome.<language>.json`.
    "moss-email",
    // DOM CustomEvent that `scroll-row` dispatches on a `:::grid {scroll}` row.
    "moss-scroll-position",
];

fn cited_classes(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "md") {
                let Ok(text) = std::fs::read_to_string(&p) else {
                    continue;
                };
                for (idx, _) in text.match_indices("moss-") {
                    // `--moss-foo` is a token/custom property, not a class —
                    // `cited_tokens` owns those. Skip anything preceded by a
                    // `-` so the two checks never report the same string.
                    if text[..idx].ends_with('-') {
                        continue;
                    }
                    let name: String = text[idx..]
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                        .collect();
                    // Trailing `-` means a stem or a wildcard (`moss-plugin-*`,
                    // `moss-`), not a complete name.
                    if name == "moss-" || name.ends_with('-') {
                        continue;
                    }
                    found.push((p.clone(), name));
                }
            }
        }
    }
    found
}

/// The shipped skill may not name a `moss-*` class that moss does not emit.
///
/// Sibling of [`shipped_skill_cites_only_real_tokens`], and it exists for the
/// same reason one layer over: a fabricated class is CSS an agent writes with
/// confidence that silently matches nothing. Tokens were gated
/// after `--moss-color-link` shipped; classes were left ungated until an
/// audit, which is also when the reverse failure surfaced — prose
/// listing 3 of the 5 real scope attributes and 5 of the 7 shortcodes.
///
/// This check catches invented names, not missing ones. Nothing mechanical can
/// notice an omission, because prose is not obliged to be exhaustive — which is
/// the argument for prose pointing at `moss describe --json` instead of
/// transcribing a list it can only get wrong.
#[test]
fn shipped_skill_cites_only_real_classes() {
    let defined = defined_classes();
    assert!(
        defined.len() > 40,
        "class extraction looks broken — only {} classes in COMPONENTS",
        defined.len()
    );

    let root = open_crate_dir("moss-build");
    let dir = root.join("src/assets/skills/moss");
    let mut bad: Vec<String> = Vec::new();
    for (file, name) in cited_classes(&dir) {
        if defined.contains(&name) || NOT_CLASS_NAMES.contains(&name.as_str()) {
            continue;
        }
        let rel = file.strip_prefix(&root).unwrap_or(&file).display();
        bad.push(format!("  {rel}: {name}"));
    }
    bad.sort();
    bad.dedup();

    assert!(
        bad.is_empty(),
        "the embedded agent skill names {} `moss-*` class(es) that moss does not emit \
         (SSOT: crates/moss-core/src/contract/components.rs):\n{}\n\n\
         A class an agent reads here becomes a CSS selector it writes. If moss really \
         emits this class, declare it in COMPONENTS — that is what makes it reachable \
         from `moss describe --json`, which citing it in prose alone never does. If it \
         is not a class at all (an npm package, a repo name), add it to NOT_CLASS_NAMES \
         with what it actually is.",
        bad.len(),
        bad.join("\n")
    );
}

#[test]
fn shipped_skill_cites_only_real_tokens() {
    // This one ships INSIDE the binary and is installed into users' AI tools, so a fabricated
    // name here becomes CSS an agent confidently writes that silently does nothing.
    assert_all_defined(
        "the embedded agent skill",
        open_crate_dir("moss-build").join("src/assets/skills/moss"),
    );
}
