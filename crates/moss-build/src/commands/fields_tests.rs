use super::super::dispatch;
use super::super::tests::{pages, TestHost};
use serde_json::json;

/// A declared setting answers with the schema that has it, which the editor takes in place of the one it opened with.
#[tokio::test]
async fn declare_field_answers_with_a_schema_that_has_the_field() {
    let (_d, root) = pages();
    let host = TestHost::site(&root);
    let out = dispatch(&host, "declare_field", json!({ "name": "Venue", "kind": "page" })).await;
    let Some(Ok(answer)) = out else { panic!("got {out:?}") };
    assert_eq!(answer["key"], "venue");
    assert_eq!(answer["schema"]["frontmatter"]["fields"]["venue"]["widget"], "wikilink-picker");
}
