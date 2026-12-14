//! Validation helpers — schema composition and diagnostic generation.
//!
//! `compose_schema` resolves the editor's schema; `diagnose` is the whole body of `validate_content`, which
//! keeps only the read and the schema resolution.

pub use moss_core::validation::EditorDiagnostic;

/// What a site's config declares that the editor's schema carries: its
/// name-list fields and its `[fields.<name>]` tables. An unreadable config
/// declares nothing, since the schema is an editor hint and the build reports
/// the broken config itself. The editor reads it when it opens, so a hand edit
/// to the config shows after a reload.
#[derive(Debug, Default)]
pub struct SiteDeclarations {
    pub name_lists: Vec<String>,
    /// The values a name list publishes with `of`.
    pub name_values: moss_core::fields::FieldValues,
    pub fields: Vec<(String, moss_core::schema::FieldDefinition)>,
    /// The names of the site's usable lists (`.moss/lists/<name>.csv`), which `access` may name.
    pub lists: Vec<String>,
}

impl SiteDeclarations {
    pub fn read(root: &std::path::Path) -> Self {
        let declared = crate::build::site_config::read_project_config(&root.to_string_lossy()).map_or_else(|_| Self::default(), |cfg| Self::from_config(&cfg));
        let lists = crate::config::lists::read_each(root).into_iter().filter(|(_, read)| read.is_ok()).map(|(name, _)| name).collect();
        Self { lists, ..declared }
    }

    pub fn from_config(cfg: &crate::config::ConfigFile) -> Self {
        Self {
            name_lists: crate::build::terms::declared_name_list_fields(cfg),
            name_values: cfg.field_labels(&cfg.terms_kinds()).1,
            fields: cfg.field_decls().0.iter().filter_map(|d| Some((d.name.clone(), d.definition()?))).collect(),
            lists: Vec::new(),
        }
    }
}

/// The schema for `root` from what is on disk: the built-in fields, the
/// installed plugins' fields and what the site config declares.
pub fn schema_on_disk(root: &std::path::Path) -> moss_core::schema::ContentSchema {
    let plugins = crate::plugins::discovery::discover_installed_plugins(&root.to_string_lossy()).unwrap_or_default();
    compose_schema(&plugins, &SiteDeclarations::read(root))
}

/// The effective schema from the installed plugins and the site's
/// declarations; the merge rules are [`moss_core::schema::compose_schema`]'s.
pub fn compose_schema(
    plugins: &[crate::plugins::types::Plugin],
    declared: &SiteDeclarations,
) -> moss_core::schema::ContentSchema {
    let contributions: Vec<_> = plugins
        .iter()
        .map(|plugin| moss_core::schema::PluginSchema {
            name: &plugin.manifest.name,
            fields: plugin.manifest.contributes.as_ref().and_then(|c| c.frontmatter.as_ref()).map(|fm| &fm.fields),
        })
        .collect();
    let plan = crate::plugins::contributions::listing_style::listing_style_plan(plugins);
    let styles: Vec<String> = plan.ids().map(str::to_string).collect();
    let (schema, ignored) = moss_core::schema::compose_schema(&declared.name_lists, &declared.name_values, &declared.fields, &contributions, &styles);
    for message in ignored {
        log::warn!("{message}");
    }
    offer_lists_as_audiences(schema, &declared.lists)
}

/// `access` also offers each of the site's lists, which only the site knows.
fn offer_lists_as_audiences(mut schema: moss_core::schema::ContentSchema, lists: &[String]) -> moss_core::schema::ContentSchema {
    if let Some(field) = schema.frontmatter.fields.get_mut("access") {
        field.enum_values.get_or_insert_with(Vec::new).extend(lists.iter().cloned());
    }
    schema
}

/// Every diagnostic the editor shows for one file: the schema's verdict on
/// the fields that parsed, plus the one thing the schema cannot see — whether
/// this file's `url:` collides with another file's. Corpus knowledge, so that
/// half comes from the last build rather than from the document; moss-core
/// stays pure and sees only what it is handed.
///
/// Malformed YAML is deliberately absent: that surface is the frontmatter
/// banner driven by `ParsedFrontmatter.frontmatter_error` (`parse_frontmatter`
/// + `loadFile` in editor-main.ts). A block that failed to parse yields zero
/// fields, and a schema complaint about each missing one would bury the syntax
/// error that caused them.
pub fn diagnose(
    project_root: Option<&std::path::Path>,
    source: &std::path::Path,
    frontmatter: &std::collections::HashMap<String, serde_yaml::Value>,
    schema: &moss_core::schema::ContentSchema,
) -> Vec<EditorDiagnostic> {
    let mut diags: Vec<EditorDiagnostic> =
        moss_core::validation::validate_frontmatter(frontmatter, schema)
            .into_iter()
            .map(EditorDiagnostic::from)
            .collect();
    if let Some(root) = project_root {
        diags.extend(url_collision_diagnostic(root, source));
    }
    diags
}

/// The `url:` collision recorded for this file by the last build, if any.
///
/// Reads `ArticleMap.url_collisions`, which the scan phase fills from
/// `resolve_duplicate_slugs_with_lang`. Silent when there is no map yet (a
/// vault that has never been built) — an absent record is "not known", never
/// "no collision", and inventing a clean verdict is how a stale surface
/// becomes worse than no surface.
pub(crate) fn url_collision_diagnostic(project_root: &std::path::Path, file_path: &std::path::Path) -> Vec<EditorDiagnostic> {
    let Ok(relative) = file_path.strip_prefix(project_root) else {
        return Vec::new();
    };
    let key = crate::build::scan::path_collision::logical_path(relative);
    let map = match crate::build::scan::article_map::ArticleMap::load(
        &project_root.join(".moss"),
    ) {
        Ok(map) => map,
        Err(_) => return Vec::new(),
    };
    let Some(c) = map.url_collisions.get(&key) else {
        return Vec::new();
    };
    vec![EditorDiagnostic {
        // Warning, not Error: the page IS published and reachable, just not at
        // the address its author asked for.
        severity: 2,
        message: crate::infra::app_advisory::fmt(
            "url_taken",
            &[("keeper", &c.keeper), ("moved_to", &c.moved_to)],
        ),
        // Addresses the `url` chip. The whole point of this surface is that
        // the complaint sits on the field the author has to retype.
        path: Some("url".to_string()),
        line: None,
        column: None,
    }]
}

#[cfg(test)]
mod url_collision_tests {
    use crate::moss_paths::MossPaths;
    use crate::build::scan::article_map::ArticleMap;
    use crate::build::scan::slug::UrlCollision;

    /// A vault whose last build recorded one collision, keyed the way the
    /// build keys it: by `ParsedDocument.source_path`, which is vault-relative.
    fn vault_with_collision() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let moss = dir.path().join(".moss");
        std::fs::create_dir_all(MossPaths::from_moss_dir(moss.to_path_buf()).build_dir()).unwrap();
        let mut map = ArticleMap::new();
        map.url_collisions.insert(
            "年鑑/散文組/散文組.md".to_string(),
            UrlCollision {
                loser: "年鑑/散文組/散文組.md".to_string(),
                keeper: "年鑑/繪本組/繪本組.md".to_string(),
                wanted: "annals/crafts/".to_string(),
                moved_to: "annals/crafts-2/".to_string(),
            },
        );
        map.save_linked(&moss).unwrap();
        dir
    }

    /// The seam this test exists for: the map is keyed by a VAULT-RELATIVE
    /// source path and the editor asks with an ABSOLUTE one. Nothing else in
    /// the build proves those two agree, and if they stop agreeing the chip
    /// simply never lights up — a silent regression with no red anywhere.
    #[test]
    fn an_absolute_editor_path_finds_the_relative_map_key() {
        let dir = vault_with_collision();
        let file = dir.path().join("年鑑/散文組/散文組.md");

        let diags = super::url_collision_diagnostic(dir.path(), &file);

        assert_eq!(diags.len(), 1);
        // Addressed at the field the author has to retype, not at the file.
        assert_eq!(diags[0].path.as_deref(), Some("url"));
        // Warning, not error: the page is published, just not where she asked.
        assert_eq!(diags[0].severity, 2);
        assert!(diags[0].message.contains("繪本組"), "{}", diags[0].message);
        assert!(diags[0].message.contains("annals/crafts-2/"), "{}", diags[0].message);
    }

    #[test]
    fn a_page_the_disk_spells_decomposed_finds_its_composed_map_key() {
        let dir = vault_with_collision();
        let mut map = ArticleMap::load(&dir.path().join(".moss")).unwrap();
        let collision = map.url_collisions.remove("年鑑/散文組/散文組.md").unwrap();
        map.url_collisions.insert("caf\u{e9}/menu.md".to_string(), collision);
        map.save_linked(&dir.path().join(".moss")).unwrap();
        let file = dir.path().join("cafe\u{301}/menu.md");
        assert_eq!(super::url_collision_diagnostic(dir.path(), &file).len(), 1);
    }

    #[test]
    fn a_file_with_no_recorded_collision_is_silent() {
        let dir = vault_with_collision();
        let file = dir.path().join("年鑑/繪本組/繪本組.md");
        assert!(super::url_collision_diagnostic(dir.path(), &file).is_empty());
    }

    /// A vault that has never been built has no map. Absence is "not known",
    /// never "no collision" — but it must also not invent a complaint.
    #[test]
    fn an_unbuilt_vault_reports_nothing_rather_than_failing() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.md");
        assert!(super::url_collision_diagnostic(dir.path(), &file).is_empty());
    }

    /// A path outside the vault cannot be keyed at all; it must not panic on
    /// the failed `strip_prefix`.
    #[test]
    fn a_path_outside_the_vault_is_silent() {
        let dir = vault_with_collision();
        let outside = std::path::Path::new("/somewhere/else/散文組.md");
        assert!(super::url_collision_diagnostic(dir.path(), outside).is_empty());
    }

    #[test]
    fn the_sites_lists_are_offered_as_who_can_read() {
        let root = tempfile::tempdir().unwrap();
        let lists = root.path().join(".moss/lists");
        std::fs::create_dir_all(&lists).unwrap();
        std::fs::write(lists.join("friends.csv"), "email\nada@example.org\n").unwrap();
        std::fs::write(lists.join("Bad Name.csv"), "email\n").unwrap();
        let schema = super::schema_on_disk(root.path());
        let access = &schema.frontmatter.fields["access"];
        assert_eq!(access.enum_values.as_deref(), Some(&["everyone".to_string(), "subscribers".to_string(), "friends".to_string()][..]));
        assert_eq!(access.enum_labels.as_ref().unwrap()["everyone"]["zh-hant"], "所有人");
    }

    #[test]
    fn a_name_list_with_of_is_a_menu_of_its_values_with_their_labels() {
        let cfg = crate::config::ConfigFile::parse(
            "[terms.stages]\nfields = [\"stage\"]\n\n[fields.stage]\nof = { Open = { en = \"Open for entries\", de = \"Offen\" }, Announced = \"Announced\" }\n",
        )
        .unwrap();
        let schema = super::compose_schema(&[], &super::SiteDeclarations::from_config(&cfg));
        let stage = &schema.frontmatter.fields["stage"];
        assert_eq!(stage.enum_values.as_deref(), Some(&["Open".to_string(), "Announced".to_string()][..]));
        let open = &stage.enum_labels.as_ref().expect("each value carries its labels")["Open"];
        assert_eq!(open.get("de").map(String::as_str), Some("Offen"));
    }

    #[test]
    fn a_site_declared_name_list_field_is_not_an_unknown_field() {
        let frontmatter: std::collections::HashMap<String, serde_yaml::Value> = serde_yaml::from_str(
            "conductor: Ada Example\nsoloist:\n  - Ben Sample\n",
        )
        .unwrap();
        let undeclared = super::compose_schema(&[], &super::SiteDeclarations::default());
        let cfg = crate::config::ConfigFile::parse("[terms.performers]\nfields = [\"conductor\", \"soloist\"]\n")
            .unwrap();
        let name_lists = crate::build::terms::declared_name_list_fields(&cfg);
        let declared = super::compose_schema(&[], &super::SiteDeclarations { name_lists, ..Default::default() });
        let unknown = |schema| {
            moss_core::validation::validate_frontmatter(&frontmatter, &schema)
                .into_iter()
                .filter(|d| d.path.as_deref().is_some_and(|p| p == "conductor" || p == "soloist"))
                .count()
        };
        assert_eq!(unknown(undeclared), 2, "undeclared, both are unknown-field hints");
        assert_eq!(unknown(declared), 0, "declared, neither is reported");
    }

    #[test]
    fn a_site_declared_field_is_offered_and_not_an_unknown_field() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".moss")).unwrap();
        std::fs::write(dir.path().join(".moss/config.toml"), "[fields.venue]\ntype = \"page\"\nplace = \"facts\"\n").unwrap();
        let schema = super::schema_on_disk(dir.path());
        let frontmatter: std::collections::HashMap<String, serde_yaml::Value> = serde_yaml::from_str("venue: \"[[Hall]]\"\n").unwrap();
        let hints = moss_core::validation::validate_frontmatter(&frontmatter, &schema);
        assert!(hints.iter().all(|d| d.path.as_deref() != Some("venue")), "{hints:?}");
        assert_eq!(schema.frontmatter.fields["venue"].widget, Some(moss_core::schema::Widget::WikilinkPicker));
    }

    #[test]
    fn a_choice_reaches_the_editor_with_its_labels_and_its_folders() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".moss")).unwrap();
        let config = "[fields.\"階段\"]\ntype = \"choice\"\nlabel = \"階段\"\nin = [\"獎項\"]\nplace = \"facts\"\n\
            of = [\"徵件預告\", \"開放徵件\"]\n\
            [fields.state]\ntype = \"choice\"\nlabel = { zh-hant = \"狀態\" }\n\
            of = { open = { zh-hant = \"開放徵件\", en = \"Open\" } }\n";
        std::fs::write(dir.path().join(".moss/config.toml"), config).unwrap();
        let fields = serde_json::to_value(super::schema_on_disk(dir.path()).frontmatter.fields).unwrap();
        let stage = &fields["階段"];
        assert_eq!(stage["widget"], "select");
        assert_eq!(stage["enum_values"], serde_json::json!(["徵件預告", "開放徵件"]));
        assert_eq!(stage["applies_when"], serde_json::json!([{ "in": "獎項" }]));
        assert_eq!(fields["state"]["labels"], serde_json::json!({ "zh-hant": "狀態" }));
        assert_eq!(fields["state"]["enum_labels"], serde_json::json!({ "open": { "en": "Open", "zh-hant": "開放徵件" } }));
    }

    #[test]
    fn children_style_accepts_the_styles_installed_plugins_contribute() {
        use crate::plugins::contributions::{listing_style::ListingStyleContribution, PluginContributes};
        use crate::plugins::types::{Plugin, PluginManifest};
        let frontmatter: std::collections::HashMap<String, serde_yaml::Value> =
            serde_yaml::from_str("children_style: board\n").unwrap();
        let styles = std::collections::BTreeMap::from([("board".to_string(), ListingStyleContribution::default())]);
        let manifest = PluginManifest {
            name: "boardview".into(),
            contributes: Some(PluginContributes { listing_styles: Some(styles), ..Default::default() }),
            ..Default::default()
        };
        let installed = [Plugin { manifest, path: "boardview".into() }];
        let flagged = |schema| {
            moss_core::validation::validate_frontmatter(&frontmatter, &schema)
                .into_iter()
                .filter(|d| d.path.as_deref() == Some("children_style"))
                .count()
        };
        assert_eq!(flagged(super::compose_schema(&[], &super::SiteDeclarations::default())), 1, "no plugin: the value is unknown");
        assert_eq!(flagged(super::compose_schema(&installed, &super::SiteDeclarations::default())), 0, "the plugin's style is valid");
    }

    /// The app's editor reads the config with the build's parser; a host with only the page engine reads the
    /// site bundle. A site's own fields must reach both, as the same schema.
    #[test]
    fn the_site_bundle_composes_the_schema_the_editor_reads() {
        let config = "[terms.performers]\nfields = [\"conductor\"]\n\
            [fields.venue]\ntype = \"page\"\n\
            [fields.isbn]\ntype = \"text\"\nlabel = \"ISBN\"\n\
            [fields.status]\ntype = \"choice\"\nof = [\"draft\", \"done\"]\n\
            [fields.medium]\ntype = \"choice\"\nof = { oil = \"Oil\", paper = { en = \"Paper\", de = \"Papier\" } }\nin = [\"Works\"]\n\
            [fields.credits]\ntype = \"group\"\nof = [\"venue\"]\n\
            [fields.title]\ntype = \"number\"\n";
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".moss")).unwrap();
        std::fs::write(dir.path().join(".moss/config.toml"), config).unwrap();
        let editor = super::schema_on_disk(dir.path());
        let (bundle, _) = moss_core::page::site_bundle(moss_core::page::SiteSources {
            config_toml: Some(config.to_string()),
            ..Default::default()
        });
        let page_engine = bundle.inputs().schema;
        assert!(editor.frontmatter.fields.contains_key("venue"));
        assert_eq!(
            serde_json::to_value(&page_engine.frontmatter.fields).unwrap(),
            serde_json::to_value(&editor.frontmatter.fields).unwrap()
        );
    }
}
