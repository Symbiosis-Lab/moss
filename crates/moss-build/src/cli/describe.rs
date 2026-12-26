//! `moss describe` CLI subcommand. Emits the moss contract surface in
//! human-readable or JSON form. Both binaries call it; every input is already
//! in moss-core or moss-build, and the one thing that is not — which binary
//! is answering — comes in as `binary_version`.

use moss_core::contract::describe::{
    ConfigTableInfo, DescribePayload, ManifestFieldInfo, PluginHookInfo, SlotInfo,
};
use moss_core::contract::tokens::load_tokens;

use super::commands::cli_commands;
use crate::config::site_settings::SITE_SETTINGS;

pub mod css_query;

/// Returns an exit code.
///
/// `binary_version` is the caller's `env!("CARGO_PKG_VERSION")`: the number has
/// to describe the binary that printed it, and an `env!` here would expand to
/// moss-build's. See `DescribePayload::with_binary_version`.
pub fn run(args: &[String], binary_version: &'static str) -> i32 {
    // `--css <selector>` answers a different question from the contract dump:
    // not "what vocabulary exists" but "what defaults am I overriding".
    // Handled first because it needs none of the payload below.
    if let Some(i) = args.iter().position(|a| a == "--css") {
        return match args.get(i + 1) {
            Some(needle) => css_query::run(needle),
            None => {
                eprintln!("error: --css requires a selector, e.g. `moss describe --css .moss-hero`");
                1
            }
        };
    }

    let json = args.iter().any(|a| a == "--json");

    let tokens = match load_tokens() {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: {}", e);
            return 1;
        }
    };
    let payload = full_payload(&tokens, binary_version);

    if json {
        match serde_json::to_string_pretty(&payload) {
            Ok(s) => {
                println!("{}", s);
                0
            }
            Err(e) => {
                eprintln!("error: {}", e);
                1
            }
        }
    } else {
        print_human(&payload);
        0
    }
}

/// Plugin hook table — one entry per `Capability` variant in
/// `plugins/types.rs` that is independently dispatched to a plugin's own
/// export.
///
/// Arity rules:
/// - "single": at most one plugin may be active for this hook per project
///   (deploy — two plugins publishing the same site would conflict).
/// - "multiple": many plugins may coexist for this hook (process, the copy
///   hooks and login are additive / independent).
fn plugin_hooks() -> Vec<PluginHookInfo> {
    vec![
        PluginHookInfo {
            name: "process",
            description: "Pre-process source files before generation (e.g. download remote assets, transform markdown).",
            arity: "multiple",
            context: "ProcessContext",
            capability: "contributes.processor",
        },
        PluginHookInfo {
            name: "deploy",
            description: "Deploy the built site to a hosting platform (e.g. GitHub Pages, Netlify).",
            arity: "single",
            context: "DeployContext",
            capability: "contributes.deploy_target",
        },
        PluginHookInfo {
            name: "publish_copy",
            description: "Post one copy of a post to a channel's network once its page is live (contributes.channel.syndication); returns the copy's id and address.",
            arity: "multiple",
            context: "CopyJob",
            capability: "contributes.channel.syndication",
        },
        PluginHookInfo {
            name: "update_copy",
            description: "Edit a posted copy after its post's source changed; optional, absent means the network cannot edit a copy.",
            arity: "multiple",
            context: "CopyJob",
            capability: "contributes.channel.syndication",
        },
        PluginHookInfo {
            name: "find_copy",
            description: "Look a copy up after a send whose outcome is unknown, or one handed off to the author; optional. Answers the copy, a `handoff` still waiting (with `draft: true` where the network called it a draft), or `absent: true`; anything else leaves it unknown, and only `absent` lets moss send again.",
            arity: "multiple",
            context: "CopyJob",
            capability: "contributes.channel.syndication",
        },
        PluginHookInfo {
            name: "copy_account",
            description: "Say which account a channel is signed in to, as `copy.account` (and `copy.name`, shown to the person), or `copy.signed_out: true` (or a refusal with cause `auth`) when its session or credential was read and holds none or the service refused it, or `copy.no_session: true` when a stored access token still sends its copies and nobody is signed in; optional. An empty `copy` is a live session that does not say whose it is, shown as signed in. Asked once per run before a channel's copies are worked on; a copy sent from another account is left alone until that account is signed in again, and a signed-out channel's copies wait for a sign-in. A read that failed or is not available on this host is a failed call, never `signed_out`.",
            arity: "multiple",
            context: "AccountQuery",
            capability: "contributes.channel.syndication",
        },
        PluginHookInfo {
            name: "listing",
            description: "Draw a folder's listing in a style the plugin contributes (contributes.listing_styles); runs after render, once per folder home page whose children_style names one of the plugin's styles.",
            arity: "multiple",
            context: "ListingContext",
            capability: "contributes.listing_styles",
        },
        PluginHookInfo {
            name: "login",
            description: "Sign the person in to a channel's account (contributes.channel.login: true) when they press Sign in, never during a build. Answers a `LoginResult`: `completed` with the account's stable `id` (and `name`, shown), which moss records as the folder's account in `.moss/state.toml`, `cancelled`, or `failed` with a `message`. A `login` that answers nothing is read from its own config, as before.",
            arity: "multiple",
            context: "BaseContext",
            capability: "contributes.channel.login",
        },
    ]
}

/// Manifest field table — mirrors `PluginManifest` in
/// `plugins/types.rs` field by field.
fn manifest_fields() -> Vec<ManifestFieldInfo> {
    let mut fields = vec![
        ManifestFieldInfo {
            name: "name",
            r#type: "string",
            required: true,
            description: "Plugin identifier (e.g. \"matters\"). Must match the plugin directory name.",
        },
        ManifestFieldInfo {
            name: "version",
            r#type: "string",
            required: true,
            description: "Plugin version in semver format (e.g. \"1.0.0\").",
        },
        ManifestFieldInfo {
            name: "entry",
            r#type: "string",
            required: false,
            description: "Entry point JavaScript file path, relative to the plugin directory. Required unless the plugin declares only contributes.derivations (a pinned binary) or contributes.blocks (custom elements moss places) or contributes.public_data or contributes.site_settings, which need no script.",
        },
        ManifestFieldInfo {
            name: "capabilities",
            r#type: "string[]",
            required: false,
            description: "Capability names: `process`, `deploy`, `syndicate`, `login`.",
        },
        ManifestFieldInfo {
            name: "description",
            r#type: "string",
            required: false,
            description: "Human-readable description of what the plugin does.",
        },
        ManifestFieldInfo {
            name: "author",
            r#type: "string",
            required: false,
            description: "Plugin author name or contact.",
        },
        ManifestFieldInfo {
            name: "global_name",
            r#type: "string",
            required: false,
            description: "Global JavaScript variable name the plugin exports. Defaults to PascalCase(name) + \"Plugin\".",
        },
        ManifestFieldInfo {
            name: "display_name",
            r#type: "string",
            required: false,
            description: "Human-readable name shown in the moss Settings UI section title (e.g. \"Comments\").",
        },
        ManifestFieldInfo {
            name: "icon",
            r#type: "string",
            required: false,
            description: "Path to the plugin icon file, relative to the plugin directory. Falls back to icon.svg / icon.png / logo.svg / logo.png.",
        },
        ManifestFieldInfo {
            name: "domain",
            r#type: "string",
            required: false,
            description: "Primary domain for cookie access (e.g. \"matters.town\"). Required for plugins using cookie-based authentication.",
        },
        ManifestFieldInfo {
            name: "domains",
            r#type: "string[]",
            required: false,
            description: "Full set of domains the plugin operates on (e.g. prod + staging). Used for scope-wide cookie clearing on force-fresh login.",
        },
        ManifestFieldInfo {
            name: "config",
            r#type: "object",
            required: false,
            description: "Plugin-specific configuration key-value pairs (e.g. login_url, api_endpoint). Merged with .moss/config.toml at runtime.",
        },
        ManifestFieldInfo {
            name: "config_schema",
            r#type: "object",
            required: false,
            description: "Legacy alias: field name -> type string, folded at parse into the contribution's setup.settings[]. New manifests declare settings[] directly.",
        },
        ManifestFieldInfo {
            name: "config_labels",
            r#type: "object",
            required: false,
            description: "Legacy alias: field name -> label, folded into settings[].label. A dotted \"<field>.<value>\" key labels one enum option.",
        },
        ManifestFieldInfo {
            name: "config_descriptions",
            r#type: "object",
            required: false,
            description: "Legacy alias: field name -> help text, folded into settings[].description.",
        },
        ManifestFieldInfo {
            name: "config_options",
            r#type: "object",
            required: false,
            description: "Legacy alias: field name -> allowed values, folded into settings[].options on a string field.",
        },
        ManifestFieldInfo {
            name: "config_placeholders",
            r#type: "object",
            required: false,
            description: "Legacy alias: field name -> placeholder text, folded into settings[].placeholder.",
        },
        ManifestFieldInfo {
            name: "contributes",
            r#type: "object",
            required: false,
            description: "Contributions (deploy targets, frontmatter fields, embed renderers, job descriptors, stack declarations, derivations, blocks, public data, site settings, identity proofs, listing styles), VS Code style. Each contribution may carry a setup block — needs (host-checked preconditions like \"stack\"), settings (fields moss draws, the Field vocabulary), credentials, and check (the plugin implements the check_setup hook). A stack contribution carries its own artifact pin (id, version, sources) instead of a setup block. A derivation (contributes.derivations[id]) names the file extensions it accepts, the fragments it produces, and a pinned one-shot binary that turns a file into markdown fragments an author embeds as ![[file.ext#fragment]]. A listing style (contributes.listing_styles[id] = {label, description, content_width}) is a way of listing a folder that the plugin's `listing` export draws; authors choose it with `children_style: <id>` on the folder's home page.",
        },
    ];
    fields.extend(syndication_fields());
    fields.extend([
        ManifestFieldInfo {
            name: "min_moss_version",
            r#type: "string",
            required: false,
            description: "Minimum moss version this plugin supports (semver). The registry client checks it at install and load; older moss ignores the field.",
        },
        ManifestFieldInfo {
            name: "repository",
            r#type: "string",
            required: false,
            description: "Source repository URL. Display and provenance only.",
        },
        ManifestFieldInfo {
            name: "homepage",
            r#type: "string",
            required: false,
            description: "Homepage URL. Display only.",
        },
        ManifestFieldInfo {
            name: "requires_stack",
            r#type: "boolean",
            required: false,
            description: "Legacy alias: parses as needs: [\"stack\"] on every contribution. New manifests declare the need inside the contribution's setup block.",
        },
        ManifestFieldInfo {
            name: "requires",
            r#type: "array",
            required: false,
            description: "Declared host-capability requirements, named per binary: \"execute_binary:<basename>\" grants exactly one executable (e.g. \"execute_binary:git\"). The bare \"execute_binary\" blanket is a deprecated alias that still grants every binary, with a warning per run.",
        },
    ]);
    fields.extend(network_fields());
    fields
}

fn syndication_fields() -> Vec<ManifestFieldInfo> {
    vec![
        ManifestFieldInfo {
            name: "contributes.channel.syndication.forms",
            r#type: "string[]",
            required: false,
            description: "The shapes of copy the network takes: \"short\" (the whole text), \"thread\" (parts, each a reply to the one before), \"long\" (the whole article) and \"teaser\" (title, description and link). moss takes the first that fits in that order, whatever order the list is in.",
        },
        ManifestFieldInfo {
            name: "contributes.channel.syndication.max_chars",
            r#type: "integer",
            required: false,
            description: "The longest short post or thread part, counted as `counting` says. A post that does not fit goes in the next form that does.",
        },
        ManifestFieldInfo {
            name: "contributes.channel.syndication.counting",
            r#type: "string",
            required: false,
            description: "How the network counts length: \"graphemes\" (the default), \"chars\", \"utf16\" (a JavaScript string's length) or \"weighted\" (Latin one, everything else two, each link `link_chars`).",
        },
        ManifestFieldInfo {
            name: "contributes.channel.syndication.link_chars",
            r#type: "integer",
            required: false,
            description: "What every address counts as, where the network counts it so (23 on X and Mastodon). Weighted counting assumes 23.",
        },
        ManifestFieldInfo {
            name: "contributes.channel.syndication.images",
            r#type: "object",
            required: false,
            description: "`{max, alt}`: how many pictures a short post may attach, and whether the network shows alt text, so moss sends it.",
        },
        ManifestFieldInfo {
            name: "contributes.channel.syndication.idempotent",
            r#type: "boolean",
            required: false,
            description: "The plugin passes the job's idempotency key to its network, so a retry after an interrupted send cannot make a second copy.",
        },
        ManifestFieldInfo {
            name: "contributes.channel.syndication.host_setting",
            r#type: "string",
            required: false,
            description: "The name of the setting holding the author's own server (a Mastodon instance), whose host the copies live on.",
        },
        ManifestFieldInfo {
            name: "contributes.channel.syndication.long_setting",
            r#type: "string",
            required: false,
            description: "The name of the on/off setting without which the channel does not take \"long\", for a network whose article format only some accounts have.",
        },
        ManifestFieldInfo {
            name: "contributes.channel.syndication.max_article_chars",
            r#type: "integer",
            required: false,
            description: "The longest article the \"long\" form holds, as plain text counted as `counting` says; a longer page goes as a teaser, where the channel takes one.",
        },
        ManifestFieldInfo {
            name: "contributes.channel.syndication.editor",
            r#type: "string[]",
            required: false,
            description: "The forms whose copy opens the network's editor in the panel for the author to finish. moss opens these one after another, in the order of their ids. A copy of such a form whose page is shut before the plugin filled it or sent any request but GET and HEAD is sent again by the next publish. An older moss refuses the key: set `min_moss_version`.",
        },
        ManifestFieldInfo {
            name: "contributes.channel.syndication.finds_drafts",
            r#type: "boolean",
            required: false,
            description: "`find_copy` asks the network for a waiting draft by its id, and answers `draft: true` beside its `handoff` where it is still one, neither published nor scheduled. moss asks it while the editor waits for its author, and `signals` can tell too, so a draft the author published or scheduled is recorded as such. moss never writes into a draft. An older moss refuses the key: set `min_moss_version`.",
        },
        ManifestFieldInfo {
            name: "contributes.channel.syndication.signals",
            r#type: "object",
            required: false,
            description: "How the network's editor page says where an article stands: `address` (the editor's, with `{id}` for the draft's id and `{host}` for the host in `host_setting`), and optionally `answers` (which of the page's own answers to read, each with `on` as \"load\" for a draft's opening or \"publish\" for the author's press, its method, its path and the JSON paths of `id`, `state` and `url`) and `states` (the network's words for draft, published and scheduled). The address alone tells moss which draft it filled: when the author presses Publish, or the page leaves that address, moss asks the channel's `find_copy` where the draft stands, and only an answer of published or scheduled records the copy and goes on with the next channel. A \"publish\" answer with `request` is the request the network sends for a press; it only makes moss ask. `answers` are in force only where the plugin's `recordings.json` proves it can tell the cases apart.",
        },
    ]
}

fn network_fields() -> [ManifestFieldInfo; 3] {
    [
        ManifestFieldInfo {
            name: "network.hosts",
            r#type: "array",
            required: false,
            description: "Hosts the plugin's code may reach: exact, or \"*.domain\", each optionally \":<port>\"; a loopback host needs its port. Without network, every request is refused.",
        },
        ManifestFieldInfo {
            name: "network.setting_hosts",
            r#type: "array",
            required: false,
            description: "Settings whose value is an address the person typed; its host may be reached.",
        },
        ManifestFieldInfo {
            name: "network.site",
            r#type: "boolean",
            required: false,
            description: "Allows the site's own address: [site] url, or the one seta gave it.",
        },
    ]
}

/// Slot table, derived from the `Slot` enum in `build/slots.rs`.
///
/// It used to be a third hand-written copy of the same seven strings — one here,
/// one as `SLOT_NAMES` in the enhance module, one as the enum — each with a
/// comment saying it mirrored the others. `Slot::ALL` is the list now, and
/// `Slot::position()` carries this prose, so a slot cannot be documented here
/// and unknown to the injector.
fn slots() -> Vec<SlotInfo> {
    crate::build::slots::Slot::ALL
        .into_iter()
        .map(|slot| SlotInfo {
            name: slot.as_str(),
            position: slot.position(),
            authorable: slot.is_authorable(),
        })
        .collect()
}

/// Everything `moss describe` answers with.
fn full_payload(tokens: &moss_core::contract::tokens::Tokens, binary_version: &'static str) -> DescribePayload {
    DescribePayload::new(tokens)
        .with_binary_version(binary_version)
        .with_plugin_contract(plugin_hooks(), manifest_fields(), slots(), cli_commands())
        .with_site_settings(SITE_SETTINGS.to_vec())
        .with_config_tables(config_tables())
        .with_paths(paths())
}

/// The config tables describe documents beyond `[site]`. Not every table yet:
/// the guide covers the rest. Each table's rules are owned by the code that
/// applies them.
/// Who may write each path, from the one table of paths moss knows.
fn paths() -> moss_core::contract::describe::PathsJson {
    use crate::moss_paths::{Writer, MOSS_PATH_RULES};
    moss_core::contract::describe::PathsJson {
        default_outside_moss: "author",
        default_inside_moss: "moss",
        rules: MOSS_PATH_RULES
            .iter()
            .map(|rule| {
                let (writer, changed_by) = match rule.writer {
                    Writer::Author => ("author", None),
                    Writer::Moss { changed_by } => ("moss", changed_by),
                };
                moss_core::contract::describe::PathRuleJson { path: rule.rel, writer, changed_by }
            })
            .collect(),
    }
}

fn config_tables() -> Vec<ConfigTableInfo> {
    vec![ConfigTableInfo {
        name: "redirects",
        entry: "\"/old-post/\" = \"/writings/new-post/\"",
        description: "Keep an old address answering after a move: old address = new address, both site-absolute. Once the site has been published, a page renamed under the same uid is redirected without an entry.",
        rules: crate::build::feeds::redirect_table::RULES.to_vec(),
    },
    ConfigTableInfo {
        name: "properties.stage",
        entry: "type = \"choice\"\nof = [\"Open\", \"Closed\"]",
        description: "Declare a property by its frontmatter key. A choice gives the editor a menu. A named type collects pages by value.",
        rules: vec![
            "Use a built-in type or the key of a table under `[types]`.",
            "`of` accepts a list of values or a table mapping stored values to labels.",
            "Existing `[fields]` declarations still work. A property with the same key takes precedence.",
        ],
    },
    ConfigTableInfo {
        name: "types.people",
        entry: "properties = [\"author\", \"editor\"]",
        description: "Collect pages by name at `/people/<name>/`. A name shared by several properties gets a single page with a section per role.",
        rules: vec![
            "`properties` gives the roles in display order. Omit it to use the order of properties with `type = \"people\"`.",
            "The display settings below for `[terms.<key>]` also apply here. Use `properties` in place of `fields`.",
        ],
    },
    ConfigTableInfo {
        name: "terms.<key>",
        entry: "fields = [\"author\", \"editor\"]",
        description: "One term kind: a namespace of generated pages (`/<key>/<name>/`) fed by frontmatter name-list fields. `[terms.tags]` and `[terms.authors]` adjust the two built-in kinds; `[terms] tags = false` turns one off.",
        rules: moss_core::terms::config::KIND_KEY_RULES.to_vec(),
    },
    ConfigTableInfo {
        name: "forms.<name>",
        entry: "publish_fields = [\"organisation\", \"description\"]\ninbox = \"Inbox\"\ntitle = \"organisation\"",
        description: "One request form, by its ID. Only the listed answers can enter new Markdown pages. The complete response stays in the private archive.",
        rules: vec![
            "Use stable field IDs. Never reuse an ID for a different question.",
            "An absent, empty or invalid list creates no page. Missing or changed field types keep the response in the archive. Email, telephone and Other text boxes stay private.",
            "The inbox stays unpublished. Review each page before moving it out. Changing the selection leaves existing pages untouched.",
        ],
    },
    ConfigTableInfo {
        name: "services.forms",
        entry: "endpoint = \"https://forms.example/f\"",
        description: "Where the site's `:::form` blocks post: a form named `booking` posts to `<endpoint>/booking`. With no endpoint the build notes it (a note, so `--strict` still passes), published pages do not show the forms, and the preview shows them with sending simulated.",
        rules: vec![
            "A post is application/x-www-form-urlencoded, with `_next` (the form's next= path).",
            "The build writes the site's forms to /_moss/commerce.json whenever the site has a form or this table.",
            "`enabled = false` turns the table off.",
        ],
    },
    ConfigTableInfo {
        name: "members",
        entry: "join = \"open\"",
        description: "Who may subscribe, which is what opens members pages. Published at /_moss/members.json for the host.",
        rules: vec![
            "`join` is open (default) or invite. Invalid values stop the build.",
            "`reply_to` is where readers' replies to the site's mail go; unset, the owner's sign-in email. One plain address, or the build stops. Kept beside the build output, never in it, and sent to moss alone; never in members.json.",
            "Members pages publish only the preview before <!--members-only-->; without a marker no body is public. Paid pages remain restricted.",
            "`access:` also takes the name of a list kept in `.moss/lists/<name>.csv` (an `email` column, at most 5,000 rows and 512 KB). The file is sent to the host and never published; a page naming a list with no file stops the build.",
        ],
    },
    ConfigTableInfo {
        name: "services.booking",
        entry: "timezone = \"America/Los_Angeles\"",
        description: "What the site offers for booking, published as the `booking` object of /_moss/commerce.json for a booking service to read: `endpoint`, `timezone`, `currency`, `services.<id>` (hourly: `per_hour`, `hours.min`, `hours.max`; fixed: `minutes`, `price`; then `fields`, `labels` and an optional `deposit` of `percent`, `hold_hours` and `balance_days_before`), `open.<day>` start windows, `start_every`, `notice_hours`, `horizon_days`, `cancel.full_before_hours`, `cancel.late_percent`, and `pages.book`, `pages.done`, `pages.manage`, with `pages.desk` when a service takes a deposit.",
        rules: vec![
            "Amounts are integer cents in `currency`, a lowercase ISO code.",
            "A key moss does not know, or an offer that breaks a rule, is a build problem, and the offer is left out of commerce.json until it is fixed; the site's forms and other services are not affected.",
            "Each page is a path on the site, starting with a single `/`, that the build must write.",
            "When an installed plugin named `booking` declares `public_data`, the table is the plugin's: moss writes no `booking` object and checks none of these rules.",
            "`enabled = false` turns the table off.",
        ],
    },
    ConfigTableInfo {
        name: "channels.email",
        entry: "provider = \"sendgrid\"",
        description: "The newsletter. `provider` names a mailing-list service the site's subscribers and their answers to the subscribe form also go to, published as `subscribe.newsletter` of /_moss/commerce.json for seta to deliver; unset or empty, subscribers go to no other service.",
        rules: vec![
            "A name with no plugin in the folder warns with `moss plugin install <name>`. A value that is not a name, a plugin that is not a newsletter provider, or the line on a site seta does not serve, is a build problem. Each is left out of commerce.json until it is fixed, and the build goes on; only --strict fails it.",
            "The service's API key never goes in the folder: it is given to seta.",
        ],
    }]
}

fn print_human(payload: &DescribePayload) {
    println!("moss describe");
    println!("  describe_schema_version: {}", payload.describe_schema_version);
    println!("  moss_html_version: {}", payload.moss_html_version);
    println!("  moss_binary_version: {}", payload.moss_binary_version);
    println!();
    println!("Tokens:");
    for (group, tokens) in &payload.tokens {
        println!("  {}", group);
        for t in tokens {
            println!("    --{}: {}", t.name, t.value);
        }
    }
    println!();
    println!("Components ({}):", payload.components.len());
    for c in &payload.components {
        let mut suffix = String::new();
        if c.authorable {
            suffix.push_str(" [block]");
        }
        println!("  .{} ({}){}", c.class, c.kind, suffix);
    }
    println!();
    // Custom properties and scope attributes belong in the CHEAP form, not just
    // `--json`. They are the theming API in practice — the two most customized
    // moss sites set six of the former and zero design tokens between them — and
    // the whole complaint this surface answers is that the thorough form is too
    // much context to read. Printing them only in the 116 KB payload would have
    // left `moss describe` showing exactly the surface that was already there.
    println!("Custom properties ({}) — each set where its owner reads it:", payload.custom_properties.len());
    for p in &payload.custom_properties {
        println!("  {}", custom_property_line(&p.name, &p.owner, &p.default));
    }
    println!();
    println!("Scope attributes ({}) — what to scope a structural override to:", payload.scope_attributes.len());
    for a in &payload.scope_attributes {
        let vals = if a.values.is_empty() {
            String::new()
        } else {
            format!(" [{}]", a.values.join("|"))
        };
        println!("  {}[{}]{}", a.selector, a.name, vals);
    }
    println!();
    let public_fm: Vec<_> = payload.frontmatter.iter().filter(|f| !f.skip_schema).collect();
    println!("Frontmatter fields ({} public, {} internal):", public_fm.len(), payload.frontmatter.len() - public_fm.len());
    for f in &public_fm {
        let enum_hint = f.enum_values
            .map(|vals| format!(" [{}]", vals.join("|")))
            .unwrap_or_default();
        println!("  {}: {}{}", f.name, f.field_type, enum_hint);
    }
    println!();
    println!("Plugin hooks ({}):", payload.plugin_hooks.len());
    for h in &payload.plugin_hooks {
        println!("  {} ({}, on {}) — {}", h.name, h.arity, h.capability, h.description);
    }
    println!();
    println!("Config tables documented here ({}; the guide has the others):", payload.config_tables.len());
    for t in &payload.config_tables {
        println!("  [{}] {} — {}", t.name, t.entry, t.description);
    }
    println!();
    println!("Template slots ({}):", payload.slots.len());
    for s in &payload.slots {
        let auth = if s.authorable { " [authorable]" } else { "" };
        println!("  {}{} — {}", s.name, auth, s.position);
    }
    println!();
    println!("CLI commands ({}):", payload.cli_commands.len());
    for cmd in &payload.cli_commands {
        println!("  moss {} {} — {}", cmd.name, cmd.args, cmd.description);
    }
    println!();
    // No URL here. This used to print landing.mosspub.com/contract/v1/reference.md,
    // which 404s — and any URL would be a second source of truth that can
    // go stale between releases, which is the whole reason this command exists.
    // Point at the flags of this same binary instead.
    println!("Everything above in full: moss describe --json");
    println!("The CSS behind a class or property: moss describe --css <selector>");
}

/// One custom property as `moss describe` lists it: an owner that is a moss
/// class is written as a class selector, any other (`:root`, `body`) as it is.
fn custom_property_line(name: &str, owner: &str, default: &str) -> String {
    let owner = if owner.starts_with("moss-") { format!(".{owner}") } else { owner.to_string() };
    format!("{name} on {owner} (default: {default})")
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_custom_property_s_owner_is_a_class_only_when_it_is_one() {
        assert_eq!(super::custom_property_line("--moss-font-body-han", ":root", "x"), "--moss-font-body-han on :root (default: x)");
        assert_eq!(super::custom_property_line("--moss-font-cjk", "moss-quote", "y"), "--moss-font-cjk on .moss-quote (default: y)");
    }

    use super::*;

    /// Every `[site]` key the build reads must be listed in `SITE_SETTINGS`,
    /// or an author has no way to learn that the setting exists. The scan is
    /// textual: it matches a helper call with a literal key on one line.
    #[test]
    fn every_site_key_read_in_code_is_listed_in_site_settings() {
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).expect("read source directory") {
                let path = entry.expect("directory entry").path();
                if path.is_dir() {
                    walk(&path, out);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    out.push(path);
                }
            }
        }
        const HELPERS: [&str; 6] = ["site_bool", "site_str", "site_string", "site_table", "site_value", "get_site_bool_field"];

        let mut files = Vec::new();
        walk(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &mut files);
        // The union the unknown-key note reads: a retired key such as `domain` is still read.
        let retired = moss_core::contract::retired::RETIRED.iter().filter(|r| r.kind == moss_core::contract::retired::RetiredKind::ConfigKey);
        let listed: Vec<String> = crate::config::site_settings::config_keys().chain(retired.map(|r| r.name.to_string())).collect();
        let listed: Vec<&str> = listed.iter().filter_map(|k| k.strip_prefix("site.")).collect();

        let mut missing = Vec::new();
        for file in &files {
            let text = std::fs::read_to_string(file).expect("read source file");
            for (n, line) in text.lines().enumerate() {
                for helper in HELPERS {
                    for (at, _) in line.match_indices(&format!("{helper}(")) {
                        let args = line[at + helper.len() + 1..].split(')').next().unwrap_or_default();
                        let Some(open) = args.find('"') else { continue };
                        let rest = &args[open + 1..];
                        let Some(end) = rest.find('"') else { continue };
                        let key = &rest[..end];
                        if !key.is_empty()
                            && key.chars().all(|c| c.is_ascii_lowercase() || c == '_')
                            && !listed.contains(&key)
                        {
                            missing.push(format!("`{key}` at {}:{}", file.display(), n + 1));
                        }
                    }
                }
            }
        }
        assert!(
            missing.is_empty(),
            "[site] keys read in code but missing from SITE_SETTINGS: {}",
            missing.join(", ")
        );
    }

    /// An agent reads `describe --json` before the guide, so the `[redirects]`
    /// table and its folder rule have to be in it.
    #[test]
    fn describe_json_says_who_may_write_each_path() {
        let tokens = load_tokens().unwrap();
        let json = serde_json::to_value(full_payload(&tokens, "test")).unwrap();
        let paths = &json["paths"];
        assert_eq!((paths["default_outside_moss"].as_str(), paths["default_inside_moss"].as_str()), (Some("author"), Some("moss")));
        let rule = |path: &str| {
            paths["rules"].as_array().unwrap().iter().find(|r| r["path"] == path).unwrap_or_else(|| panic!("no {path}: {paths}")).clone()
        };
        assert_eq!(rule(".moss/theme/"), serde_json::json!({ "path": ".moss/theme/", "writer": "author", "changed_by": null }));
        assert_eq!(rule(".moss/history/")["changed_by"], "moss versions");
        assert_eq!(rule(".moss/build.nosync/"), serde_json::json!({ "path": ".moss/build.nosync/", "writer": "moss", "changed_by": null }));
        assert_eq!(rule(".claude/skills/moss/")["writer"], "moss");
    }

    #[test]
    fn describe_json_lists_the_redirects_table_and_its_folder_rule() {
        let tokens = load_tokens().unwrap();
        let json = serde_json::to_value(full_payload(&tokens, "test")).unwrap();
        let redirects = json["config_tables"]
            .as_array()
            .and_then(|tables| tables.iter().find(|t| t["name"] == "redirects"))
            .unwrap_or_else(|| panic!("no [redirects] entry: {}", json["config_tables"]));
        let rules: Vec<&str> = redirects["rules"].as_array().unwrap().iter().filter_map(|r| r.as_str()).collect();
        assert!(rules.iter().any(|r| r.contains("moves everything under the old folder") && r.contains("site root")), "{rules:?}");
    }

    #[test]
    fn describe_json_lists_the_term_kind_keys() {
        let tokens = load_tokens().unwrap();
        let json = serde_json::to_value(full_payload(&tokens, "test")).unwrap();
        let terms = json["config_tables"]
            .as_array()
            .and_then(|tables| tables.iter().find(|t| t["name"] == "terms.<key>"))
            .unwrap_or_else(|| panic!("no [terms.<key>] entry: {}", json["config_tables"]));
        let rules = terms["rules"].to_string();
        for key in ["fields", "title", "count", "type", "explorer", "line", "cards", "nav", "order", "landscape", "sort"] {
            assert!(rules.contains(&format!("`{key}`")), "{key} is missing: {rules}");
        }
    }

    /// The `moss describe` manifest table mirrors `PluginManifest` field by
    /// field (a plugin-author discovery contract). Guard the registry fields
    /// against silent drift — they were added to the struct in the plugin-
    /// registry work but the mirror is enforced only by convention.
    #[test]
    fn manifest_fields_include_registry_fields() {
        let names: Vec<&str> = manifest_fields().iter().map(|f| f.name).collect();
        for expected in ["min_moss_version", "repository", "homepage", "requires"] {
            assert!(
                names.contains(&expected),
                "manifest_fields() is missing '{expected}' — it drifted from PluginManifest in plugins/types.rs"
            );
        }
    }

    /// A channel author reads the syndication block from describe, so every
    /// field `ChannelSpec` reads is listed there.
    #[test]
    fn manifest_fields_list_every_channel_spec_field() {
        let listed: Vec<&str> = manifest_fields().iter().map(|f| f.name).collect();
        let fields = crate::plugins::contributions::field_names_of::<crate::syndication::channel::ChannelSpec>();
        assert!(!fields.is_empty());
        for field in fields {
            let name = format!("contributes.channel.syndication.{field}");
            assert!(listed.contains(&name.as_str()), "manifest_fields() is missing {name}");
        }
    }

    #[test]
    fn manifest_fields_list_every_network_field() {
        let listed: Vec<&str> = manifest_fields().iter().map(|f| f.name).collect();
        let fields = crate::plugins::contributions::field_names_of::<crate::plugins::types::NetworkDecl>();
        assert!(!fields.is_empty());
        for field in fields {
            let name = format!("network.{field}");
            assert!(listed.contains(&name.as_str()), "manifest_fields() is missing {name}");
        }
    }

    /// `site/docs/reference/Plugin reference.md`'s `<!-- auto:start:hooks -->` table is
    /// generated from `plugin_hooks()` by `scripts/sync-reference.mjs`, which
    /// needs a built binary and so can drift unseen: its first column must name
    /// exactly the hooks the code has.
    #[test]
    fn hooks_doc_matches_plugin_hooks() {
        let doc_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../site/docs/reference/Plugin reference.md");
        let doc = std::fs::read_to_string(&doc_path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", doc_path.display()));

        let region = doc
            .split("<!-- auto:start:hooks -->")
            .nth(1)
            .and_then(|s| s.split("<!-- auto:end:hooks -->").next())
            .expect("hooks.md is missing its auto:start:hooks/auto:end:hooks region");

        let doc_names: std::collections::BTreeSet<String> = region
            .lines()
            .filter(|line| line.starts_with('|') && !line.starts_with("|---"))
            .skip(1) // header row ("| Hook | Arity | Context | Turned on by | Description |")
            .filter_map(|line| line.split('|').nth(1))
            .map(|cell| cell.trim().trim_matches('`').to_string())
            .collect();

        let code_names: std::collections::BTreeSet<String> =
            plugin_hooks().iter().map(|h| h.name.to_string()).collect();

        assert_eq!(
            doc_names, code_names,
            "site/docs/reference/Plugin reference.md's hook table has drifted from plugin_hooks() — \
             regenerate with `node scripts/sync-reference.mjs --write` (needs a built `moss` \
             on PATH) or hand-edit the table to match"
        );
    }
}
