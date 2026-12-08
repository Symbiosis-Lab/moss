//! The plugin's own readiness probe — the half of the publish setup gate that
//! runs plugin code, and therefore the half that stays with the app.
//!
//! What a manifest declares is answered without an engine, below both
//! binaries, in [`moss_build::deploy::publish_setup`]: which
//! credentials this user's settings select, whether the store holds them, and
//! the refusal a publish gets when it does not. It is in moss-build
//! because a headless publish needs the same refusal a click does.
//!
//! What is left here needs what only the app has. [`run_publish_setup_check`]
//! dispatches `check_setup` into the plugin engine for readiness a declaration
//! cannot express — a daemon that must be up, an account that must be linked —
//! and it runs only when the manifest said `check: true` or declared `needs`.
//! [`check_publish_setup`] is the declared half's IPC door and nothing else.
//! The host-evaluated `needs` live in moss-build: a PATH lookup and
//! a manifest read are not app-only, and the one thing here that is — probing
//! moss's own publishing stack — is injected.
//!
//! Writing what the user answers is [`super::secrets`]'s job.

use moss_build::identity::keystore::Scope;
use moss_build::identity::secrets::SecretStore;
use moss_build::deploy::publish_setup::{
    deploy_target_setup, unmet_needs_blockers, PublishSetupNeeds,
};
use moss_build::plugins::setup::{SetupContext, SetupVerdict};

/// Is the active deploy target set up, and if not, what is missing?
///
/// The whole point of the manifest's `setup` block is that this costs nothing:
/// resolve the target, read its declared needs, filter by its resolved config,
/// ask the credential store. No plugin code runs, so a publish that is already
/// set up is not slowed down by the check that proves it.
///
/// `None` = nothing to gate on: moss's own hosting, no deploy plugin, or a
/// plugin that declares no setup. A resolution failure is also `None` rather
/// than an error — a broken manifest must not become an unpublishable site,
/// and the publish itself will report the real problem.
#[tauri::command]
#[specta::specta]
pub fn check_publish_setup(folder_path: String) -> Result<Option<PublishSetupNeeds>, String> {
    moss_build::deploy::publish_setup::needs_from_store(&folder_path)
}

/// Route each submitted value that matches a declared setting to its home:
/// `(key, value)` pairs for the keystore, a map for the plugin's config file.
/// An undeclared key routes NOWHERE — plugin-derived facts belong to the
/// plugin's own state file, which the hook writes itself.
///
/// Separated from the stores so a test never touches the developer's real
/// keystore: everything worth proving is which value goes where.
fn split_submitted_values(
    declared: &[moss_build::plugins::contributions::Field],
    values: &std::collections::HashMap<String, serde_json::Value>,
) -> (Vec<(String, String)>, std::collections::HashMap<String, serde_json::Value>) {
    use moss_build::plugins::contributions::FieldType;
    let mut secrets = Vec::new();
    let mut plain = std::collections::HashMap::new();
    for (key, value) in values {
        let Some(field) = declared.iter().find(|f| &f.key == key) else { continue };
        if field.field_type == FieldType::Secret {
            let text =
                value.as_str().map(str::to_string).unwrap_or_else(|| value.to_string());
            secrets.push((key.clone(), text));
        } else {
            plain.insert(key.clone(), value.clone());
        }
    }
    (secrets, plain)
}

/// Run the deploy plugin's own readiness probe, or re-run it with the blocker
/// form the user just submitted.
///
/// The wait is indefinite by design: a submit can be "start the daemon", and a
/// deadline here would report a failure the plugin is still working on. Cancel
/// is the escape, and it is the modal's, not this command's.
///
/// `Ok(None)` = nothing to probe: no deploy plugin, or one that does not
/// implement `check_setup`. A plugin that implements it and fails is an error —
/// this gates a publish, so a swallowed failure would publish into exactly the
/// problem the probe was about to name.
///
/// On any answering verdict that is not a `field_errors` re-ask of the
/// submitted blocker, moss persists each submitted value whose key matches a
/// declared setting — a `secret` into the keystore, anything else into the
/// plugin's config. The form submit IS a settings-page edit: staged by the
/// plugin, written by moss, custody unchanged.
#[tauri::command]
#[specta::specta]
pub async fn run_publish_setup_check(
    app: tauri::AppHandle,
    folder_path: String,
    action: Option<String>,
    values: Option<std::collections::HashMap<String, serde_json::Value>>,
) -> Result<Option<SetupVerdict>, String> {

    // A failed precondition short-circuits: the engine is never spawned to
    // learn what the host already knows, and the failure arrives pre-publish
    // as a blocker with a fix attached instead of mid-publish as a broken call.
    let gate = deploy_target_setup(&folder_path);
    if let Some(gate) = &gate {
        let blockers = unmet_needs_blockers(&gate.needs, &|| {
            crate::system::stack_install::serving_probe().running
        });
        if !blockers.is_empty() {
            return Ok(Some(SetupVerdict::Blocked { blockers }));
        }
    }

    let manager = crate::plugins::tauri_app_host::managers(&app).get_or_create(&folder_path)?;

    let verdict = manager
        .execute_check_setup(&SetupContext {
            project_path: folder_path.clone(),
            // Filled by the dispatcher from the plugin it resolves.
            settings: Default::default(),
            config: Default::default(),
            action: action.clone(),
            values: values.clone().unwrap_or_default(),
        })
        .await?;

    if let (Some(action), Some(values), Some(verdict), Some(gate)) =
        (&action, &values, &verdict, &gate)
    {
        if !verdict.reasks_with_field_errors(action) {
            let (secrets, plain) = split_submitted_values(&gate.settings, values);
            if !secrets.is_empty() {
                let store = SecretStore::require("the setup form")?;
                let scope = Scope::plugin(&gate.plugin).map_err(|e| format!("secrets: {e:?}"))?;
                for (key, value) in &secrets {
                    store
                        .set(&scope, key, value)
                        .map_err(|e| format!("secrets: {e:?}"))?;
                }
            }
            if !plain.is_empty() {
                moss_build::plugins::discovery::merge_plugin_config_values(
                    &folder_path,
                    &gate.plugin,
                    &plain,
                )?;
            }
        }
    }

    Ok(verdict)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(json: serde_json::Value) -> moss_build::plugins::contributions::Field {
        serde_json::from_value(json).unwrap()
    }

    /// Submitted values route by the DECLARED field's type — a secret to the
    /// keystore list, a plain value to config — and an undeclared key routes
    /// nowhere: plugin-derived facts belong to the plugin's own state file.
    #[test]
    fn submitted_values_route_home_by_declared_type() {
        let declared = vec![
            field(serde_json::json!({"key":"api_token","type":"secret","label":"Token"})),
            field(serde_json::json!({"key":"region","type":"string","label":"Region"})),
        ];
        let values: std::collections::HashMap<String, serde_json::Value> = [
            ("api_token".to_string(), serde_json::json!("s3cret")),
            ("region".to_string(), serde_json::json!("eu-west")),
            ("derived_site_ref".to_string(), serde_json::json!("abc123")),
        ]
        .into();

        let (secrets, plain) = split_submitted_values(&declared, &values);
        assert_eq!(secrets, vec![("api_token".to_string(), "s3cret".to_string())]);
        assert_eq!(plain.len(), 1);
        assert_eq!(plain["region"], serde_json::json!("eu-west"));
    }
}
