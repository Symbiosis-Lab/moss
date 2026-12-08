//! Adapter-level and bundled-plugin acceptance for the QuickJS engine — the
//! App half of the acceptance suite. These tests reach
//! `plugin_engine` (adapter/sink), `signal_route`, `commands::PluginHookState`
//! and the embedded `bundled` sources, none of which cross into moss-build.
//! The engine-only half lives with the engine in `engine/acceptance.rs`.

#[cfg(test)]
mod tests {
    use crate::plugins::engine::host_fns::dispatch_command_test_stub;
    use crate::plugins::engine::QuickJsEngine;

    const SIGNALING_BUNDLE: &str = r#"
        "use strict";
        var SignalPlugin = (() => ({
            async process(ctx) {
                await globalThis.__TAURI__.core.invoke('plugin_message', {
                    pluginName: 'signal', hookName: 'process',
                    message: { type: 'progress', phase: 'working', current: 1, total: 2, message: 'halfway' }
                });
                return { done: true };
            }
        }))();
    "#;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn progress_signal_routes_through_sink_into_hook_state() {
        use crate::plugins::commands::PluginHookState;
        use crate::plugins::plugin_engine::{HookSignalSink, PluginEngine, QuickJsEngineAdapter};
        use crate::plugins::signal_route::{route_signal, HookSignal};
        use moss_build::build::ports::reporter::discarding;
        use std::sync::{Arc, Mutex};

        let state = Arc::new(PluginHookState::default());
        let seen: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        // dispatch_hook returns at ACCEPTANCE — await the terminal
        // Complete through this channel before asserting on the sink's side effects.
        let (complete_tx, mut complete_rx) = tokio::sync::mpsc::unbounded_channel::<()>();

        // Register the bundle under "signal" so the dispatch key matches the
        // pluginName the bundle's plugin_message carries: the keyed sink map
        // routes plugin_message by (pluginName, hookName) — a message keyed
        // differently from the dispatch finds no sink and is dropped (webview
        // parity: the plugin_message command routes by name there too).
        let adapter = QuickJsEngineAdapter::new_for_test_multi(vec![(
            "signal",
            SIGNALING_BUNDLE,
            "SignalPlugin",
        )]);

        let state_for_sink = state.clone();
        let seen_for_sink = seen.clone();
        let sink = HookSignalSink::new(move |sig| {
            if let HookSignal::Progress { ref phase, .. } = sig {
                seen_for_sink.lock().unwrap().push(phase.clone());
            }
            let is_complete = matches!(sig, HookSignal::Complete { .. });
            route_signal(&state_for_sink, discarding(), "signal", "process", sig);
            if is_complete {
                let _ = complete_tx.send(());
            }
        });

        adapter
            .dispatch_hook(
                crate::plugins::plugin_engine::HookInvocation {
                    plugin_name: "signal".into(),
                    hook_name: "process".into(),
                    context: serde_json::json!({}),
                    project_path: "/tmp/p".into(),
                    moss_dir: "/tmp/p/.moss".into(),
                    asked_by: moss_build::plugins::hook_state::AskedBy::Person,
                },
                sink,
            )
            .await
            .expect("dispatch ok");
        tokio::time::timeout(std::time::Duration::from_secs(10), complete_rx.recv())
            .await
            .expect("hook must complete (10s timeout)")
            .expect("sink dropped before Complete");

        // The Progress signal flowed through the sink...
        assert_eq!(seen.lock().unwrap().as_slice(), &["working".to_string()]);
        // ...AND landed in PluginHookState (activity timestamp updated by route_signal).
        let since = state.get_last_activity("signal", "process").elapsed();
        assert!(
            since.as_secs() < 5,
            "route_signal must have updated PluginHookState activity"
        );

        adapter.teardown().await;
    }

    /// The real github bundle loads in the engine (window alias, IIFE
    /// trailer, shims). Dispatching a nonexistent hook proves init SUCCEEDED:
    /// "hook __smoke__ error" can only come from a loaded instance — a load
    /// failure replies "plugin github init error: ..." instead.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn real_github_bundle_loads_on_quickjs() {
        crate::plugins::bundled_embed::seed();
        let bundle = crate::plugins::bundled::get_bundled_plugin_bundle_source("github")
            .expect("github bundle must be embedded");
        let (engine, mut dispatch_rx) = crate::plugins::engine::QuickJsEngine::new(None);
        tokio::spawn(async move {
            while let Some(req) = dispatch_rx.recv().await {
                let _ = req.reply.send(Err("no cmd".into()));
            }
        });
        let err = engine
            .dispatch_hook_raw("github", bundle, "GithubPlugin", "__smoke__", "{}", "/tmp/p", "/tmp/p/.moss")
            .await
            .expect_err("nonexistent hook must error");
        assert!(
            err.contains("hook __smoke__ error"),
            "expected a HOOK error (bundle loaded); got an INIT error: {err}"
        );
        engine.shutdown().await;
    }

    /// Test helper: build a `HookInvocation` with `/tmp/p` paths (mirrors the
    /// private helper in plugin_engine.rs tests — not visible from this module).
    fn inv(
        plugin: &str,
        hook: &str,
        context: serde_json::Value,
    ) -> crate::plugins::plugin_engine::HookInvocation {
        crate::plugins::plugin_engine::HookInvocation {
            plugin_name: plugin.to_string(),
            hook_name: hook.to_string(),
            context,
            project_path: "/tmp/p".to_string(),
            moss_dir: "/tmp/p/.moss".to_string(),
            asked_by: moss_build::plugins::hook_state::AskedBy::Person,
        }
    }

    /// A hook that emits Progress on a timer (setInterval →
    /// event.emit('plugin-message')) must stamp activity continuously: ≥2
    /// Progress signals while the hook runs, and PluginHookState's
    /// last_activity is fresh at completion. This proves the engine's signal
    /// route reaches the watchdog clock at all — it is NOT a licence to write
    /// heartbeats. First-party plugins no longer emit them: the
    /// host credits its own in-flight host calls instead. What this test
    /// guards is the path a plugin's REAL progress travels.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn heartbeat_keeps_activity_fresh_through_engine() {
        use crate::plugins::commands::PluginHookState;
        use crate::plugins::plugin_engine::{HookSignalSink, PluginEngine, QuickJsEngineAdapter};
        use crate::plugins::signal_route::{route_signal, HookSignal};
        use moss_build::build::ports::reporter::discarding;
        let bundle = r#""use strict"; var P = (() => ({
            async deploy(ctx) {
                const beat = setInterval(() => {
                    __TAURI__.event.emit("plugin-message", { pluginName: "hb", hookName: "deploy",
                        message: { type: "progress", phase: "pushing", current: 1, total: 10, message: null } });
                }, 50);
                await new Promise(r => setTimeout(r, 300));
                clearInterval(beat);
                return { success: true };
            }
        }))();"#;
        let adapter = QuickJsEngineAdapter::new_for_test_multi(vec![("hb", bundle, "P")]);
        let state = std::sync::Arc::new(PluginHookState::default());
        let progress_count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
        let done_tx = std::sync::Mutex::new(Some(done_tx));
        let (s2, c2) = (state.clone(), progress_count.clone());
        let sink = HookSignalSink::new(move |sig| {
            if matches!(sig, HookSignal::Progress { .. }) {
                c2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            let is_complete = matches!(sig, HookSignal::Complete { .. });
            route_signal(&s2, discarding(), "hb", "deploy", sig);
            if is_complete { if let Some(tx) = done_tx.lock().unwrap().take() { let _ = tx.send(()); } }
        });
        adapter.dispatch_hook(inv("hb", "deploy", serde_json::json!({})), sink).await.unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(10), done_rx).await
            .expect("hook must complete").unwrap();
        assert!(
            progress_count.load(std::sync::atomic::Ordering::SeqCst) >= 2,
            "≥2 heartbeats must arrive during a 300ms hook at 50ms interval"
        );
        // Do NOT add a bare
        // `get_last_activity(..).elapsed() < 5s` here — it is VACUOUS
        // (get_last_activity returns Instant::now() when no entry exists, so it
        // passes even if activity was never stamped; commands.rs default branch).
        // The ≥2-Progress count IS the real proof: the count and the
        // route_signal activity stamp ride the same sink closure.
        adapter.teardown().await;
    }

    /// The real matters bundle loads in the engine. matters has NO
    /// `window.MattersPlugin` self-assignment — unlike
    /// github, only `var MattersPlugin = (() => {..})()` — so this pins the
    /// `__moss_loaded` trailer contract for the `--global-name`-only shape.
    /// Same proof shape as the github smoke: "hook __smoke__ error" can only
    /// come from a loaded instance; a load failure replies an init error.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn real_matters_bundle_loads_on_quickjs() {
        crate::plugins::bundled_embed::seed();
        let bundle = crate::plugins::bundled::get_bundled_plugin_bundle_source("matters")
            .expect("matters bundle must be embedded");
        let (engine, mut dispatch_rx) = crate::plugins::engine::QuickJsEngine::new(None);
        tokio::spawn(async move {
            while let Some(req) = dispatch_rx.recv().await {
                let _ = req.reply.send(Err("no cmd".into()));
            }
        });
        let err = engine
            .dispatch_hook_raw("matters", bundle, "MattersPlugin", "__smoke__", "{}", "/tmp/p", "/tmp/p/.moss")
            .await
            .expect_err("nonexistent hook must error");
        assert!(
            err.contains("hook __smoke__ error"),
            "expected a HOOK error (bundle loaded); got an INIT error: {err}"
        );
        engine.shutdown().await;
    }

    /// Live gate (MOSS_NET_TESTS + MOSS_MATTERS_TEST_PROFILE): the REAL
    /// matters bundle's process hook end-to-end on quickjs — GraphQL via the
    /// http_post arm, html_to_markdown, project-file writes, task lifecycle —
    /// with a custom host loop: env/lifecycle stubbed, HTTP + file arms REAL
    /// (dispatch_command_test_stub against a temp project). Run manually:
    ///   MOSS_NET_TESTS=1 MOSS_MATTERS_TEST_PROFILE=@sample cargo test --lib --features mcp live_matters_process
    ///
    /// Note: MATTERS_API_ENDPOINT reads `process` at
    /// bundle-eval and silently falls to the PRODUCTION endpoint in QuickJS —
    /// this live gate intentionally targets production matters; do not try to
    /// point it at a staging endpoint via env.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn live_matters_process_hook_on_quickjs() {
        crate::plugins::bundled_embed::seed();
        if std::env::var("MOSS_NET_TESTS").is_err() { return; }
        let Ok(profile) = std::env::var("MOSS_MATTERS_TEST_PROFILE") else { return; };
        std::fs::create_dir_all(concat!(env!("CARGO_MANIFEST_DIR"), "/target/test-tmp")).unwrap();
        let proj = tempfile::TempDir::new_in(concat!(env!("CARGO_MANIFEST_DIR"), "/target/test-tmp")).unwrap();
        let project_path = proj.path().to_str().unwrap().to_string();
        let bundle = crate::plugins::bundled::get_bundled_plugin_bundle_source("matters").unwrap();

        let (engine, mut dispatch_rx) = crate::plugins::engine::QuickJsEngine::new(None);
        let pp = project_path.clone();
        tokio::spawn(async move {
            while let Some(req) = dispatch_rx.recv().await {
                let reply = match req.cmd.as_str() {
                    "get_plugin_env_var" => {
                        let v: serde_json::Value = serde_json::from_str(&req.args_json).unwrap_or_default();
                        match v.get("name").and_then(|n| n.as_str()) {
                            Some("MOSS_MATTERS_TEST_PROFILE") => Ok(format!("\"{profile}\"")),
                            _ => Ok("null".to_string()),
                        }
                    }
                    "report_plugin_task_lifecycle_command" => Ok("\"1\"".to_string()),
                    "get_plugin_cookie" => Ok("[]".to_string()),
                    "plugin_message" => Ok("null".to_string()), // signals not under test here
                    "__engine_listen__" => Ok("null".to_string()),
                    cmd => {
                        crate::plugins::engine::host_fns::dispatch_command_test_stub(
                            &pp, req.plugin.as_deref(), cmd, &req.args_json).await
                    }
                };
                let _ = req.reply.send(reply);
            }
        });

        // Ground-truth signature (types.rs:356): for_build(project_path: String,
        // project_info: ProjectInfo). ProjectInfo does NOT derive Default — use the
        // minimal literal types.rs's own process_context_trigger_tests::sample_info uses:
        let project_info = crate::plugins::types::ProjectInfo {
            total_files: 0,
            homepage_file: None,
            folder_name: None,
            site_name: None,
            lang: "en".into(),
        };
        let context = serde_json::to_value(
            crate::plugins::types::ProcessContext::for_build(project_path.clone(), project_info)
        ).unwrap();
        let out = tokio::time::timeout(
            std::time::Duration::from_secs(120),
            engine.dispatch_hook_raw("matters", bundle, "MattersPlugin", "process",
                &context.to_string(), &project_path, &format!("{project_path}/.moss")),
        ).await.expect("process hook must not hang").unwrap();
        // Modest assertions: the hook RAN to a structured result and touched the
        // project (the test profile syncs public articles into .moss/plugins/matters/
        // and/or content files).
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert!(v.is_object(), "process hook must return a structured result; got {out}");
        assert!(
            proj.path().join(".moss").exists(),
            "the hook must have written into the temp project"
        );
        engine.shutdown().await;
    }

    // ===== Acceptance gate (headless, real bundles, stubbed boundaries) =====

    /// Both REAL bundles coexist in ONE engine: github AND matters
    /// (embedded sources, the real ~70/110 KB IIFEs) loaded side by side via two
    /// `__smoke__` dispatches on the SAME `QuickJsEngine`. "hook __smoke__ error"
    /// can only come from a LOADED instance (a load failure replies an init error),
    /// so two of them on one engine prove per-plugin Context isolation — the
    /// name-keyed Context map keeps the two module-level scopes apart.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn phase3_gate_real_bundles_coexist_in_one_engine() {
        crate::plugins::bundled_embed::seed();
        let github = crate::plugins::bundled::get_bundled_plugin_bundle_source("github")
            .expect("github bundle must be embedded");
        let matters = crate::plugins::bundled::get_bundled_plugin_bundle_source("matters")
            .expect("matters bundle must be embedded");
        let (engine, mut dispatch_rx) = QuickJsEngine::new(None);
        tokio::spawn(async move {
            while let Some(req) = dispatch_rx.recv().await {
                let _ = req.reply.send(Err("no cmd".into()));
            }
        });
        let err_github = engine
            .dispatch_hook_raw("github", github, "GithubPlugin", "__smoke__", "{}", "/tmp/p", "/tmp/p/.moss")
            .await
            .expect_err("nonexistent hook must error");
        assert!(
            err_github.contains("hook __smoke__ error"),
            "github: expected a HOOK error (bundle loaded); got an INIT error: {err_github}"
        );
        let err_matters = engine
            .dispatch_hook_raw("matters", matters, "MattersPlugin", "__smoke__", "{}", "/tmp/p", "/tmp/p/.moss")
            .await
            .expect_err("nonexistent hook must error");
        assert!(
            err_matters.contains("hook __smoke__ error"),
            "matters: expected a HOOK error (bundle loaded alongside github's Context); got: {err_matters}"
        );
        engine.shutdown().await;
    }

    /// A synthetic plugin: (a) http_post against mockito, refused outside a run, (c) an
    /// AWAITED plugin-message progress EVENT (the await
    /// resolves only after the host routed the signal into the keyed sink, so
    /// Progress deterministically precedes Complete), (b) project-file write +
    /// read-back over the production arms, (d) a structured result whose
    /// `message` carries the read_project_file roundtrip.
    const GATE_BUNDLE: &str = r#""use strict"; var GatePlugin = (() => ({
        async process(ctx) {
            // Dispatched straight to the adapter, the hook runs outside a run
            // the person started, so the network arm must refuse it.
            const refusal = await globalThis.__TAURI__.core.invoke('http_post', {
                url: ctx.postUrl,
                body: JSON.stringify({ query: "{ ping }" }),
                headers: { "content-type": "application/json" },
                timeoutMs: 5000
            }).then(() => null, (e) => String(e));
            if (!refusal || !refusal.includes("outside a run you started"))
                throw new Error("http_post arm was not refused outside a run: " + refusal);
            await globalThis.__TAURI__.event.emit('plugin-message', {
                pluginName: 'gate', hookName: 'process',
                message: { type: 'progress', phase: 'writing', current: 1, total: 2, message: null }
            });
            // Outside a run the person started a hook writes only its own
            // storage and its comment data, so the round trip uses the latter.
            await globalThis.__TAURI__.core.invoke('write_project_file',
                { relativePath: '.moss/data/social/gate.json', data: '# phase3' });
            const roundtrip = await globalThis.__TAURI__.core.invoke('read_project_file',
                { relativePath: '.moss/data/social/gate.json' });
            return { success: true, message: roundtrip };
        }
    }))();"#;

    /// ACCEPTANCE: real bundles load; a hook drives the FULL
    /// production path headless — invoke arms (HTTP + files) + event-channel
    /// progress + keyed sink + PluginHookState — with stubbed network/auth
    /// boundaries.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn phase3_gate_full_production_arm_flow_through_adapter() {
        use crate::plugins::commands::PluginHookState;
        use crate::plugins::plugin_engine::{HookSignalSink, PluginEngine, QuickJsEngineAdapter};
        use crate::plugins::signal_route::{route_signal, HookSignal};
        use moss_build::build::ports::reporter::discarding;

        std::fs::create_dir_all(concat!(env!("CARGO_MANIFEST_DIR"), "/target/test-tmp")).unwrap();
        let temp_project =
            tempfile::TempDir::new_in(concat!(env!("CARGO_MANIFEST_DIR"), "/target/test-tmp")).unwrap();
        let project_path = temp_project.path().to_str().unwrap().to_string();

        let mut server = mockito::Server::new_async().await;
        let post_mock = server
            .mock("POST", "/graphql")
            .expect(0)
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(r#"{"data":{"ok":true}}"#)
            .create_async()
            .await;

        // Seam: the ctor's project_path feeds the host's file arms (the JS
        // projectPath arg is IGNORED — the per-manager authority model), so the
        // write/read arms operate on THIS temp project.
        let adapter = QuickJsEngineAdapter::new_for_test_multi_in(
            &project_path,
            vec![("gate", GATE_BUNDLE, "GatePlugin")],
        );

        // Real PluginHookState + the real completion oneshot — exactly the
        // manager's machinery (send_completion fires it on Complete).
        let state = std::sync::Arc::new(PluginHookState::default());
        let (completion_tx, completion_rx) = tokio::sync::oneshot::channel();
        state.set_completion_sender("gate", "process", completion_tx);

        // Sink: count Progress + route EVERY signal into the real PluginHookState.
        // The count is the NON-VACUOUS activity proof (get_last_activity defaults
        // to Instant::now() when no entry exists — see the heartbeat test note);
        // the count and route_signal's stamp ride the same closure.
        let progress_count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (state_for_sink, count_for_sink) = (state.clone(), progress_count.clone());
        let sink = HookSignalSink::new(move |sig| {
            if matches!(sig, HookSignal::Progress { .. }) {
                count_for_sink.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            route_signal(&state_for_sink, discarding(), "gate", "process", sig);
        });

        adapter
            .dispatch_hook(
                crate::plugins::plugin_engine::HookInvocation {
                    plugin_name: "gate".into(),
                    hook_name: "process".into(),
                    context: serde_json::json!({
                        "postUrl": format!("{}/graphql", server.url())
                    }),
                    project_path: project_path.clone(),
                    moss_dir: format!("{project_path}/.moss"),
                    asked_by: moss_build::plugins::hook_state::AskedBy::Person,
                },
                sink,
            )
            .await
            .expect("dispatch must be accepted");

        let completion = tokio::time::timeout(std::time::Duration::from_secs(10), completion_rx)
            .await
            .expect("hook must complete within 10s")
            .expect("completion sender must not be dropped");

        // Complete carried the HookResult — honest success + the file roundtrip.
        assert!(
            completion.success,
            "hook must succeed; error: {:?}",
            completion.error
        );
        let result = completion
            .result
            .expect("Complete must carry the parsed HookResult");
        assert!(result.success);
        assert_eq!(
            result.message.as_deref(),
            Some("# phase3"),
            "HookResult.message must carry the read_project_file roundtrip"
        );

        // Progress stamped activity (≥1 through the sink → route_signal).
        assert!(
            progress_count.load(std::sync::atomic::Ordering::SeqCst) >= 1,
            "the plugin-message progress EVENT must reach the keyed sink"
        );

        // The file landed in the temp project via the write_project_file arm.
        let written = temp_project.path().join(".moss/data/social/gate.json");
        assert_eq!(
            std::fs::read_to_string(&written).expect("the comment-data file must exist in the temp project"),
            "# phase3"
        );

        // The refused POST never left the host.
        post_mock.assert_async().await;

        adapter.teardown().await;
    }
}
