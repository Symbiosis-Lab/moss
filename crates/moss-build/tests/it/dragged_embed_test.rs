//! A page, folder or table dragged into a page is written as the engine's
//! embed, and the built page shows that entry even where another file has the
//! same name.

use moss_build::editor::completions::asset_ref_in;
use moss_build::editor::resolve::asset_resolver::EditorScope;
use moss_build::moss_paths::MossPaths;
use std::fs;
use std::path::Path;

fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

#[test]
fn each_dragged_entry_renders_itself_and_not_a_namesake() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, ".moss/config.toml", "schema_version = 6\n\n[site]\nlang = \"en\"\n");
    write(root, "index.md", "---\ntitle: Home\n---\n\nHome.\n");
    write(root, "Essays/intro.md", "---\ntitle: Essay Intro\n---\n\nThe essay namesake.\n");
    write(root, "Notes/intro.md", "---\ntitle: Notes Intro\n---\n\nDragged page text.\n");
    write(root, "Essays/Opera/aria.md", "---\ntitle: Namesake Aria\n---\n\nWrong folder.\n");
    write(root, "Opera/overture.md", "---\ntitle: Dragged Overture\n---\n\nRight folder.\n");
    write(root, "Essays/data.csv", "col\nnamesake cell\n");
    write(root, "tables/data.csv", "col\ndragged cell\n");
    write(root, "Essays/x.md", "---\ntitle: Host\n---\n\nHost.\n");

    let from = root.join("Essays/x.md");
    let embeds: Vec<String> = ["Notes/intro.md", "Opera", "tables/data.csv"]
        .iter()
        .map(|rel| asset_ref_in(root, &root.join(rel).to_string_lossy(), &from.to_string_lossy(), EditorScope::Site).unwrap().embed)
        .collect();
    assert!(embeds.iter().all(|e| e.starts_with("![[")), "{embeds:?}");
    write(root, "Essays/x.md", &format!("---\ntitle: Host\n---\n\n{}\n", embeds.join("\n\n")));

    crate::site::build_full(&root.to_string_lossy()).unwrap();
    let page = fs::read_to_string(MossPaths::new(root).staging_dir().join("essays/x/index.html")).unwrap();
    for (want, not) in [("Dragged page text.", "The essay namesake."), ("Dragged Overture", "Namesake Aria"), ("dragged cell", "namesake cell")] {
        assert!(page.contains(want) && !page.contains(not), "{embeds:?}: wanted {want}, not {not}");
    }
}
