//! Block openers in an older form (`:::grid {.summary}`, `{cols=2}`), written
//! in the form the parser already reads them as: [`old_forms`].

use super::FileChange;
use moss_core::ast::shortcode_extract::old_forms;

/// Each page with its old openers rewritten. `pages` holds site-relative paths
/// and file texts.
pub fn plan(pages: &[(String, String)]) -> Vec<FileChange> {
    pages
        .iter()
        .filter_map(|(rel, text)| {
            let body = moss_core::frontmatter::body(text);
            let clean = old_forms::clean_openers(body)?;
            let after = format!("{}{clean}", text.strip_suffix(body)?);
            Some(FileChange { path: rel.clone(), before: text.clone(), after })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_openers_are_rewritten_below_the_front_matter_and_a_second_run_finds_none() {
        let text = "---\ntitle: t\ndescription: |\n  :::grid {.summary}\n---\n\n:::grid {.summary}\n[[a]]\n+++\n[[b]]\n:::\n";
        let changes = plan(&[("index.md".to_string(), text.to_string()), ("b.md".to_string(), "No grid.\n".to_string())]);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].after, "---\ntitle: t\ndescription: |\n  :::grid {.summary}\n---\n\n:::grid 1\n[[a]]\n+++\n[[b]]\n:::\n");
        assert!(plan(&[("index.md".to_string(), changes[0].after.clone())]).is_empty());
    }
}
