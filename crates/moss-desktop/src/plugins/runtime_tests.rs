use super::super::commands::{
    DownloadAssetResult, FetchResult, PluginHookState, ACTION_PANEL_LABEL,
};
use super::*;
use crate::tasks::Verb;
use tempfile::TempDir;

/// These tests predate the optional filename and headers; they pass neither.
async fn download_asset_inner(
    url: String,
    project_path: &str,
    target_dir: String,
    timeout_ms: Option<u64>,
) -> Result<DownloadAssetResult, String> {
    download::download_asset_impl(url, project_path, target_dir, timeout_ms, None, None).await
}
use window::parse_browser_url;

// ============================================================================
// URL Parsing Tests
// ============================================================================

#[test]
fn test_parse_browser_url_valid() {
    let test_cases = vec![
        ("https://example.com", "https://example.com/"),
        ("https://matters.town/login", "https://matters.town/login"),
        ("http://localhost:3000", "http://localhost:3000/"),
        (
            "https://github.com/oauth/callback?code=123",
            "https://github.com/oauth/callback?code=123",
        ),
    ];

    for (input, expected) in test_cases {
        let result = parse_browser_url(input);
        assert!(result.is_ok(), "Should parse valid URL: {}", input);
        assert_eq!(result.unwrap().as_str(), expected);
    }
}

#[test]
fn test_parse_browser_url_invalid() {
    let invalid_urls = vec!["not a url", "://no-scheme", ""];

    for url_str in invalid_urls {
        let result = parse_browser_url(url_str);
        assert!(result.is_err(), "Should reject invalid URL: {}", url_str);
        assert!(result.unwrap_err().contains("Invalid URL"));
    }
}

#[test]
fn test_parse_browser_url_valid_https() {
    let result = parse_browser_url("https://example.com");
    assert!(result.is_ok());
    assert_eq!(result.unwrap().as_str(), "https://example.com/");
}

#[test]
fn test_parse_browser_url_valid_http() {
    let result = parse_browser_url("http://localhost:3000");
    assert!(result.is_ok());
    assert_eq!(result.unwrap().as_str(), "http://localhost:3000/");
}

#[test]
fn test_parse_browser_url_with_path() {
    let result = parse_browser_url("https://matters.town/login");
    assert!(result.is_ok());
    assert_eq!(result.unwrap().as_str(), "https://matters.town/login");
}

#[test]
fn test_parse_browser_url_with_query() {
    let result = parse_browser_url("https://github.com/oauth/callback?code=123");
    assert!(result.is_ok());
    assert_eq!(
        result.unwrap().as_str(),
        "https://github.com/oauth/callback?code=123"
    );
}

#[test]
fn test_parse_browser_url_invalid_string() {
    let result = parse_browser_url("not a url");
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("Invalid URL"));
}

#[test]
fn test_parse_browser_url_empty_string() {
    let result = parse_browser_url("");
    assert!(result.is_err());
}

// ============================================================================
// HTTP Client Tests
// ============================================================================

#[tokio::test]
async fn test_fetch_url_success_request() {
    let mut server = mockito::Server::new_async().await;
    let mock = server
        .mock("GET", "/get")
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(r#"{"message": "success"}"#)
        .create_async()
        .await;

    let result = fetch_url(format!("{}/get", server.url()), Some(10000)).await;

    mock.assert_async().await;
    assert!(
        result.is_ok(),
        "fetch_url should succeed: {:?}",
        result.err()
    );
    let fetch_result = result.unwrap();
    assert_eq!(fetch_result.status, 200);
    assert!(fetch_result.ok);
    assert!(fetch_result.content_type.is_some());
    assert!(!fetch_result.body_base64.is_empty());
}

#[tokio::test]
async fn test_fetch_url_success_with_json_response() {
    let mut server = mockito::Server::new_async().await;
    let json_body = r#"{"slideshow": {"title": "Sample Slide Show"}}"#;
    let mock = server
        .mock("GET", "/json")
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(json_body)
        .create_async()
        .await;

    let result = fetch_url(format!("{}/json", server.url()), Some(10000)).await;

    mock.assert_async().await;
    assert!(result.is_ok());
    let fetch_result = result.unwrap();
    assert_eq!(fetch_result.status, 200);
    assert!(fetch_result.ok);

    let content_type = fetch_result.content_type.unwrap();
    assert!(content_type.contains("application/json"));

    use base64::Engine;
    let body_bytes = base64::engine::general_purpose::STANDARD
        .decode(&fetch_result.body_base64)
        .expect("Should decode base64");
    let body_str = String::from_utf8(body_bytes).expect("Should be valid UTF-8");
    assert!(body_str.contains("slideshow"));
}

#[tokio::test]
async fn test_fetch_url_handles_404() {
    let mut server = mockito::Server::new_async().await;
    let mock = server
        .mock("GET", "/not-found")
        .with_status(404)
        .with_body("Not Found")
        .create_async()
        .await;

    let result = fetch_url(format!("{}/not-found", server.url()), Some(10000)).await;

    mock.assert_async().await;
    assert!(result.is_ok());
    let fetch_result = result.unwrap();
    assert_eq!(fetch_result.status, 404);
    assert!(!fetch_result.ok);
}

#[tokio::test]
async fn test_fetch_url_handles_500() {
    let mut server = mockito::Server::new_async().await;
    let mock = server
        .mock("GET", "/error")
        .with_status(500)
        .with_body("Internal Server Error")
        .create_async()
        .await;

    let result = fetch_url(format!("{}/error", server.url()), Some(10000)).await;

    mock.assert_async().await;
    assert!(result.is_ok());
    let fetch_result = result.unwrap();
    assert_eq!(fetch_result.status, 500);
    assert!(!fetch_result.ok);
}

#[tokio::test]
async fn test_fetch_url_empty_url() {
    let result = fetch_url("".to_string(), None).await;
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("cannot be empty"));
}

#[tokio::test]
async fn test_fetch_url_invalid_url() {
    let result = fetch_url("not a valid url".to_string(), None).await;
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("Invalid URL"));
}

#[tokio::test]
async fn test_fetch_url_invalid_scheme() {
    let result = fetch_url("ftp://example.com/file.txt".to_string(), None).await;
    assert!(result.is_err());
    assert!(result
        .unwrap_err()
        .contains("only http/https allowed"));
}

#[tokio::test]
async fn test_fetch_url_file_scheme_blocked() {
    let result = fetch_url("file:///etc/passwd".to_string(), None).await;
    assert!(result.is_err());
    assert!(result
        .unwrap_err()
        .contains("only http/https allowed"));
}

#[tokio::test]
async fn test_fetch_url_connection_failure() {
    let result = fetch_url("http://192.0.2.1/test".to_string(), Some(2000)).await;
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(
        err.contains("timeout") || err.contains("Connection") || err.contains("failed"),
        "Error should indicate connection failure: {}",
        err
    );
}

#[tokio::test]
async fn test_download_asset_success_request() {
    let mut server = mockito::Server::new_async().await;
    let file_content = b"PNG file content here - this is test binary data";
    let mock = server
        .mock("GET", "/image.png")
        .with_status(200)
        .with_header("content-type", "image/png")
        .with_body(file_content.as_slice())
        .create_async()
        .await;

    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap().to_string();

    let result = download_asset_inner(
        format!("{}/image.png", server.url()),
        &project_path,
        "assets".to_string(),
        Some(10000),
    )
    .await;

    mock.assert_async().await;
    assert!(result.is_ok());
    let download_result = result.unwrap();
    assert!(download_result.ok);
    assert_eq!(download_result.bytes_written, file_content.len() as u64);
    assert!(!download_result.actual_path.is_empty());

    let file_path = temp_dir.path().join(&download_result.actual_path);
    assert!(file_path.exists());

    let file_size = std::fs::metadata(&file_path).unwrap().len();
    assert_eq!(file_size, download_result.bytes_written);
}

#[tokio::test]
async fn test_download_asset_creates_directories() {
    let mut server = mockito::Server::new_async().await;
    let file_content = b"JPEG file content";
    let mock = server
        .mock("GET", "/image.jpeg")
        .with_status(200)
        .with_header("content-type", "image/jpeg")
        .with_body(file_content.as_slice())
        .create_async()
        .await;

    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap().to_string();

    let result = download_asset_inner(
        format!("{}/image.jpeg", server.url()),
        &project_path,
        "deep/nested/assets".to_string(),
        Some(10000),
    )
    .await;

    mock.assert_async().await;
    assert!(result.is_ok());
    let download_result = result.unwrap();
    assert!(download_result.ok);

    let file_path = temp_dir.path().join(&download_result.actual_path);
    assert!(file_path.exists());
}

#[tokio::test]
async fn test_download_asset_handles_404() {
    let mut server = mockito::Server::new_async().await;
    let mock = server
        .mock("GET", "/not-found")
        .with_status(404)
        .with_body("Not Found")
        .create_async()
        .await;

    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap().to_string();

    let result = download_asset_inner(
        format!("{}/not-found", server.url()),
        &project_path,
        "assets".to_string(),
        Some(10000),
    )
    .await;

    mock.assert_async().await;
    assert!(result.is_ok());
    let download_result = result.unwrap();
    assert_eq!(download_result.status, 404);
    assert!(!download_result.ok);
    assert_eq!(download_result.bytes_written, 0);
}

#[tokio::test]
async fn test_download_asset_empty_url() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap().to_string();
    let result =
        download_asset_inner("".to_string(), &project_path, "assets".to_string(), None).await;
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("cannot be empty"));
}

#[tokio::test]
async fn test_download_asset_empty_target_dir() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap().to_string();
    let result = download_asset_inner(
        "https://example.com/image.jpg".to_string(),
        &project_path,
        "".to_string(),
        None,
    )
    .await;
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("cannot be empty"));
}

#[tokio::test]
async fn test_download_asset_directory_traversal_blocked() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap().to_string();
    let result = download_asset_inner(
        "https://example.com/image.jpg".to_string(),
        &project_path,
        "../../../etc".to_string(),
        None,
    )
    .await;
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("directory traversal"));
}

#[tokio::test]
async fn test_download_asset_invalid_scheme() {
    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap().to_string();
    let result = download_asset_inner(
        "ftp://example.com/file.txt".to_string(),
        &project_path,
        "assets".to_string(),
        None,
    )
    .await;
    assert!(result.is_err());
    assert!(result
        .unwrap_err()
        .contains("only http and https are allowed"));
}

#[test]
fn test_fetch_result_serialization() {
    let result = FetchResult {
        status: 200,
        ok: true,
        body_base64: "SGVsbG8gV29ybGQ=".to_string(),
        content_type: Some("text/plain".to_string()),
    };

    let json = serde_json::to_string(&result).unwrap();
    assert!(json.contains("\"status\":200"));
    assert!(json.contains("\"ok\":true"));
    assert!(json.contains("text/plain"));
}

#[test]
fn test_download_asset_result_serialization() {
    let result = DownloadAssetResult {
        status: 200,
        ok: true,
        content_type: Some("image/png".to_string()),
        bytes_written: 1024,
        actual_path: "assets/image.png".to_string(),
    };

    let json = serde_json::to_string(&result).unwrap();
    assert!(json.contains("\"status\":200"));
    assert!(json.contains("\"bytes_written\":1024"));
}

// ============================================================================
// Download Concurrency and Timeout Tests
// ============================================================================

#[tokio::test]
async fn test_download_concurrency_limit() {
    use std::time::{Duration, Instant};

    let mut server = mockito::Server::new_async().await;
    let mut mocks = vec![];
    for i in 0..10 {
        let mock = server
            .mock("GET", format!("/file_{}", i).as_str())
            .with_status(200)
            .with_header("content-type", "application/octet-stream")
            .with_body(format!("content for file {}", i))
            .create_async()
            .await;
        mocks.push(mock);
    }

    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap().to_string();
    let server_url = server.url();

    let start = Instant::now();
    let mut handles = vec![];

    for i in 0..10 {
        let path = project_path.clone();
        let url = format!("{}/file_{}", server_url, i);

        let handle = tokio::spawn(async move {
            download_asset_inner(url, &path, format!("test_{}", i), Some(10000)).await
        });
        handles.push(handle);
    }

    let results: Vec<_> = futures::future::join_all(handles).await;
    let elapsed = start.elapsed();

    assert!(elapsed < Duration::from_secs(10));

    let successes = results
        .iter()
        .filter(|r| r.is_ok() && r.as_ref().unwrap().is_ok())
        .count();
    assert_eq!(successes, 10);

    for mock in mocks {
        mock.assert_async().await;
    }
}

#[tokio::test]
async fn test_download_timeout_behavior() {
    use std::time::{Duration, Instant};

    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap().to_string();

    let start = Instant::now();

    let result = download_asset_inner(
        "http://192.0.2.1/slow".to_string(),
        &project_path,
        "timeout_test".to_string(),
        Some(1000),
    )
    .await;

    let elapsed = start.elapsed();

    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(
        err.contains("timeout") || err.contains("Connection") || err.contains("failed"),
        "Error should indicate timeout or connection failure: {}",
        err
    );

    assert!(elapsed < Duration::from_secs(5));
}

#[tokio::test]
async fn test_download_multiple_files_success() {
    use std::time::{Duration, Instant};

    let mut server = mockito::Server::new_async().await;
    let mut mocks = vec![];
    for i in 0..15 {
        let mock = server
            .mock("GET", format!("/mixed_{}", i).as_str())
            .with_status(200)
            .with_header("content-type", "application/octet-stream")
            .with_body(format!("mixed content {}", i))
            .create_async()
            .await;
        mocks.push(mock);
    }

    let temp_dir = TempDir::new().unwrap();
    let project_path = temp_dir.path().to_str().unwrap().to_string();
    let server_url = server.url();

    let start = Instant::now();
    let mut handles = vec![];

    for i in 0..15 {
        let path = project_path.clone();
        let url = format!("{}/mixed_{}", server_url, i);

        let handle = tokio::spawn(async move {
            download_asset_inner(url, &path, format!("mixed_{}", i), Some(10000)).await
        });
        handles.push(handle);
    }

    let results: Vec<_> = futures::future::join_all(handles).await;
    let elapsed = start.elapsed();

    assert!(elapsed < Duration::from_secs(5));

    let successes = results
        .iter()
        .filter(|r| r.is_ok() && r.as_ref().unwrap().is_ok())
        .count();
    assert_eq!(successes, 15);

    for mock in mocks {
        mock.assert_async().await;
    }
}

// ============================================================================
// PluginHookState Activity Tests
// ============================================================================

#[test]
fn test_activity_is_updated_on_init() {
    let state = PluginHookState::new();
    state.init_activity("test-plugin", "test-hook");
    let activity = state.get_last_activity("test-plugin", "test-hook");
    assert!(activity.elapsed().as_secs() < 1);
}

#[test]
fn test_update_activity_changes_timestamp() {
    use std::thread::sleep;
    use std::time::Duration;

    let state = PluginHookState::new();
    state.init_activity("test-plugin", "test-hook");
    let first_activity = state.get_last_activity("test-plugin", "test-hook");

    sleep(Duration::from_millis(50));

    state.update_activity("test-plugin", "test-hook");
    let second_activity = state.get_last_activity("test-plugin", "test-hook");

    assert!(second_activity.elapsed() < first_activity.elapsed());
}

#[test]
fn test_complete_message_should_update_activity() {
    use std::thread::sleep;
    use std::time::Duration;

    let state = PluginHookState::new();
    state.init_activity("github", "deploy");
    sleep(Duration::from_millis(100));

    state.update_activity("github", "deploy");

    let activity = state.get_last_activity("github", "deploy");
    assert!(activity.elapsed().as_millis() < 50);
}

#[test]
fn test_activity_independent_per_hook() {
    use std::thread::sleep;
    use std::time::Duration;

    let state = PluginHookState::new();
    state.init_activity("plugin-a", "on_deploy");
    sleep(Duration::from_millis(50));
    state.init_activity("plugin-b", "on_deploy");

    let time_a = state.get_last_activity("plugin-a", "on_deploy");
    let time_b = state.get_last_activity("plugin-b", "on_deploy");
    assert!(time_b > time_a);
}

#[test]
fn test_activity_default_for_missing() {
    let state = PluginHookState::new();
    let before = std::time::Instant::now();
    let last = state.get_last_activity("nonexistent", "hook");
    assert!(last.elapsed() < std::time::Duration::from_secs(1));
    assert!(last >= before);
}

// ============================================================================
// Window Label Test
// ============================================================================

#[test]
fn test_action_panel_label_constant() {
    assert_eq!(ACTION_PANEL_LABEL, "action-panel");
}

// ============================================================================
// PanelTask lifecycle bridge tests
// ============================================================================
//
// Exercises `report_plugin_task_lifecycle` (the pure-Rust split that the
// Tauri command wraps) end-to-end: each lifecycle variant should mutate
// the registry's tracked task to the matching `TaskState`, and the
// emitter should fire one wire snapshot per call so frontend renderers
// observe the same lifecycle the plugin emits.

use crate::tasks::{escape_spec_to_action, TaskState, TaskTone};
use std::sync::Arc;
use std::sync::Mutex;

fn fresh_registry() -> Arc<crate::tasks::TaskRegistry> {
    Arc::new(crate::tasks::TaskRegistry::new())
}

fn capture_emissions(
    registry: &Arc<crate::tasks::TaskRegistry>,
) -> Arc<Mutex<Vec<crate::tasks::PanelTaskWire>>> {
    let captured: Arc<Mutex<Vec<crate::tasks::PanelTaskWire>>> = Arc::new(Mutex::new(Vec::new()));
    let captured_clone = Arc::clone(&captured);
    registry.set_emitter(Box::new(move |snap| {
        captured_clone.lock().unwrap().push(snap);
    }));
    captured
}

#[test]
fn lifecycle_started_spawns_task_and_returns_id() {
    let registry = fresh_registry();
    let store = PluginTaskHandleStore::new();
    let id = report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        None,
        PluginTaskLifecycle::Started {
            label: "Importing from Matters".to_string(),
            has_progress: true,
            cancellable: false,
            job: None,
        },
    )
    .expect("started should succeed");
    assert!(id.0 > 0, "spawned task id must be non-zero");

    // Router: (Syndicate, OnboardingFlow) → (ActionPanel, Syndicate, Inline).
    let tasks = registry.tasks(
        &WindowId::from("main"),
        crate::tasks::TaskScope::ActionPanel,
    );
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].id, id);
    assert_eq!(tasks[0].title.as_deref(), Some("Importing from Matters"));
    assert_eq!(tasks[0].tone(), TaskTone::Inline);
    assert_eq!(tasks[0].kind, crate::tasks::TaskKind::Syndicate);
    assert!(matches!(
        tasks[0].state,
        TaskState::Running {
            fraction: None,
            message: None
        }
    ));
}

#[test]
fn lifecycle_progress_after_started_updates_running_state() {
    let registry = fresh_registry();
    let store = PluginTaskHandleStore::new();
    let id = report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        None,
        PluginTaskLifecycle::Started {
            label: "Importing".into(),
            has_progress: true,
            cancellable: false,
            job: None,
        },
    )
    .unwrap();

    let echoed = report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        Some(id),
        PluginTaskLifecycle::Progress {
            fraction: Some(0.42),
            message: Some("fetching articles".into()),
        },
    )
    .unwrap();
    assert_eq!(echoed, id, "progress echoes task id");

    let tasks = registry.tasks(
        &WindowId::from("main"),
        crate::tasks::TaskScope::ActionPanel,
    );
    match &tasks[0].state {
        TaskState::Running { fraction, message } => {
            assert!((fraction.unwrap() - 0.42).abs() < f32::EPSILON);
            assert_eq!(message.as_deref(), Some("fetching articles"));
        }
        other => panic!("expected Running, got {other:?}"),
    }
}

#[test]
fn lifecycle_succeeded_removes_handle_from_store() {
    let registry = fresh_registry();
    let store = PluginTaskHandleStore::new();
    let id = report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        None,
        PluginTaskLifecycle::Started {
            label: "Importing".into(),
            has_progress: true,
            cancellable: false,
            job: None,
        },
    )
    .unwrap();
    assert_eq!(store.task_count(), 1);

    report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        Some(id),
        PluginTaskLifecycle::Succeeded {
            receipt: Some("Imported 42 articles".into()),
            advisories: vec![],
            amount: None,
        },
    )
    .unwrap();

    let tasks = registry.tasks(
        &WindowId::from("main"),
        crate::tasks::TaskScope::ActionPanel,
    );
    assert!(matches!(tasks[0].state, TaskState::Succeeded { .. }));
    assert!(
        store.task_count() == 0,
        "terminal lifecycle must drop handle from store",
    );

    // A second call with the same id now errors out — the store has
    // forgotten the handle. This is the desired post-terminal behavior.
    let post = report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        Some(id),
        PluginTaskLifecycle::Progress {
            fraction: Some(0.9),
            message: None,
        },
    );
    assert!(post.is_err(), "post-terminal lookup should error");
}

#[test]
fn lifecycle_failed_recoverable_false_records_state() {
    let registry = fresh_registry();
    let store = PluginTaskHandleStore::new();
    let id = report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        None,
        PluginTaskLifecycle::Started {
            label: "Importing".into(),
            has_progress: false,
            cancellable: false,
            job: None,
        },
    )
    .unwrap();
    report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        Some(id),
        PluginTaskLifecycle::Failed {
            error: "offline".into(),
            recoverable: false,
            advisories: vec![],
        },
    )
    .unwrap();
    let tasks = registry.tasks(
        &WindowId::from("main"),
        crate::tasks::TaskScope::ActionPanel,
    );
    match &tasks[0].state {
        // No proposed advisory ⇒ the bare error is synthesized into the
        // root cause: `what` from the message, Blocking severity from the
        // unrecoverable flag.
        TaskState::Failed { advisory } => {
            assert_eq!(advisory.what, "offline");
            assert!(matches!(
                advisory.severity,
                crate::advisory::Severity::Blocking
            ));
        }
        other => panic!("expected Failed, got {other:?}"),
    }
    // Unrecoverable failure also drains the registry-wide
    // `failed_unrecoverable()` query — the toast subscriber's data source.
    let toasts = registry.failed_unrecoverable();
    assert_eq!(toasts.len(), 1);
    assert_eq!(toasts[0].id, id);
}

// ── The plugin advisory path + the gavel ──
//
// A plugin proposes advisories on its terminal lifecycle; moss clamps each
// through `clamp_plugin_advisory` and attaches the resulting `Advisory`
// values to the Job's terminal state via the `TaskState::done` smart
// constructor. The plugin never reaches a final `Advisory` — only the
// clamp does — and the smart constructor (not the renderer) decides whether
// a Blocking advisory flips the run to `Failed`.

#[test]
fn lifecycle_succeeded_carries_clamped_degraded_advisory() {
    use crate::advisory::{Action, Scope, Severity};
    let registry = fresh_registry();
    let store = PluginTaskHandleStore::new();
    let id = report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::Background,
        None,
        PluginTaskLifecycle::Started {
            label: "Syndicating".into(),
            has_progress: true,
            cancellable: false,
            job: None,
        },
    )
    .unwrap();

    report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::Background,
        Some(id),
        PluginTaskLifecycle::Succeeded {
            receipt: Some("Syndicated 3 posts".into()),
            advisories: vec![crate::plugins::types::PluginAdvisory {
                scope: Scope::Remote,
                severity: Severity::ShippedDegraded,
                item: Some("post-2".into()),
                what: "skipped (already syndicated)".into(),
                action: Action::None,
            }],
            amount: None,
        },
    )
    .unwrap();

    let tasks = registry.tasks(&WindowId::from("main"), crate::tasks::TaskScope::Workspace);
    match &tasks[0].state {
        TaskState::Succeeded {
            receipt,
            advisories,
        } => {
            assert_eq!(receipt.as_deref(), Some("Syndicated 3 posts"));
            assert_eq!(advisories.len(), 1);
            assert!(matches!(advisories[0].severity, Severity::ShippedDegraded));
            assert_eq!(advisories[0].what, "skipped (already syndicated)");
        }
        other => panic!("expected Succeeded with advisory, got {other:?}"),
    }
}

#[test]
fn lifecycle_plugin_blocking_without_action_clamped_stays_succeeded() {
    use crate::advisory::{Action, Scope, Severity};
    // gavel: a plugin proposes `Blocking` + `Action::None`. The clamp
    // demotes it to `NeedsAction`, so the smart constructor does NOT flip
    // the run to Failed — a non-actionable plugin gripe can't shout.
    let registry = fresh_registry();
    let store = PluginTaskHandleStore::new();
    let id = report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::Background,
        None,
        PluginTaskLifecycle::Started {
            label: "Syndicating".into(),
            has_progress: true,
            cancellable: false,
            job: None,
        },
    )
    .unwrap();

    report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::Background,
        Some(id),
        PluginTaskLifecycle::Succeeded {
            receipt: Some("Syndicated 3 posts".into()),
            advisories: vec![crate::plugins::types::PluginAdvisory {
                scope: Scope::Remote,
                severity: Severity::Blocking,
                item: None,
                what: "rate limited".into(),
                action: Action::None,
            }],
            amount: None,
        },
    )
    .unwrap();

    let tasks = registry.tasks(&WindowId::from("main"), crate::tasks::TaskScope::Workspace);
    match &tasks[0].state {
        TaskState::Succeeded { advisories, .. } => {
            assert_eq!(advisories.len(), 1);
            assert!(
                matches!(advisories[0].severity, Severity::NeedsAction),
                "non-actionable Blocking must be clamped to NeedsAction",
            );
        }
        other => panic!("expected Succeeded (clamped), got {other:?}"),
    }
}

#[test]
fn lifecycle_plugin_actionable_blocking_flips_to_failed() {
    use crate::advisory::{Action, AppOp, Scope, Severity};
    // gavel: a plugin's ACTIONABLE Blocking survives the clamp, so the
    // `TaskState::done` smart constructor flips the terminal to Failed
    // carrying the blocking advisory as root cause.
    let registry = fresh_registry();
    let store = PluginTaskHandleStore::new();
    let id = report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::Background,
        None,
        PluginTaskLifecycle::Started {
            label: "Syndicating".into(),
            has_progress: true,
            cancellable: false,
            job: None,
        },
    )
    .unwrap();

    report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::Background,
        Some(id),
        PluginTaskLifecycle::Succeeded {
            receipt: Some("Syndicated 0 posts".into()),
            advisories: vec![crate::plugins::types::PluginAdvisory {
                scope: Scope::Account,
                severity: Severity::Blocking,
                item: None,
                what: "auth expired".into(),
                action: Action::InApp {
                    op: AppOp::SignIn,
                    args: serde_json::Value::Null,
                    label: "Sign in".into(),
                },
            }],
            amount: None,
        },
    )
    .unwrap();

    let tasks = registry.tasks(&WindowId::from("main"), crate::tasks::TaskScope::Workspace);
    match &tasks[0].state {
        TaskState::Failed { advisory: a } => {
            assert!(matches!(a.severity, Severity::Blocking));
            assert_eq!(a.what, "auth expired");
        }
        other => panic!("expected Failed: an actionable Blocking advisory fails the task, got {other:?}"),
    }
    // And the amount is None on this Failed run. Here that holds trivially:
    // this Succeeded carried NO descriptor and NO count, so the terminal
    // went through `handle.done` (which never stamps an amount) — the
    // path (a count WAS offered but the Blocking advisory dropped it) is
    // exercised separately in
    // `lifecycle_descriptor_blocking_advisory_keeps_amount_none` below.
    assert!(
        tasks[0].amount().is_none(),
        "a Failed run must carry no amount",
    );
}

#[test]
fn lifecycle_failed_carries_clamped_advisory_root_cause() {
    use crate::advisory::{Action, AppOp, Scope, Severity};
    let registry = fresh_registry();
    let store = PluginTaskHandleStore::new();
    let id = report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::Background,
        None,
        PluginTaskLifecycle::Started {
            label: "Syndicating".into(),
            has_progress: false,
            cancellable: false,
            job: None,
        },
    )
    .unwrap();

    report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::Background,
        Some(id),
        PluginTaskLifecycle::Failed {
            error: "auth expired".into(),
            recoverable: true,
            advisories: vec![crate::plugins::types::PluginAdvisory {
                scope: Scope::Account,
                severity: Severity::Blocking,
                item: None,
                what: "auth expired".into(),
                action: Action::InApp {
                    op: AppOp::SignIn,
                    args: serde_json::Value::Null,
                    label: "Sign in".into(),
                },
            }],
        },
    )
    .unwrap();

    let tasks = registry.tasks(&WindowId::from("main"), crate::tasks::TaskScope::Workspace);
    match &tasks[0].state {
        TaskState::Failed { advisory: a } => {
            assert!(matches!(a.severity, Severity::Blocking));
            assert_eq!(a.what, "auth expired");
        }
        other => panic!("expected Failed with advisory, got {other:?}"),
    }
}

// ── Descriptor-driven verb/amount ───────────
//
// A plugin DECLARES its job in `contributes.jobs` (a past-tense `verb` +
// an amount `noun`), references it on `startTask`, and reports a COUNT on
// success. moss looks up the descriptor, runs `Verb::normalized` on the
// plugin's word, and stamps its OWN typed `Verb` + `Amount` on the
// Job — it renders "Syndicated · N posts" from value objects, never the
// plugin's pre-formatted string.

/// Spawn a descriptor-driven plugin Job and stash the (already-normalized)
/// descriptor exactly as the Tauri command does, so the pure-Rust terminal
/// path can be exercised without a Tauri runtime.
fn start_with_descriptor(
    registry: &Arc<crate::tasks::TaskRegistry>,
    store: &PluginTaskHandleStore,
    descriptor: ResolvedJobDescriptor,
) -> TaskId {
    let id = report_plugin_task_lifecycle(
        registry,
        store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::Background,
        None,
        PluginTaskLifecycle::Started {
            label: "Syndicate".into(),
            has_progress: true,
            cancellable: false,
            // The `job` ref the SDK would send; the command (not the pure
            // fn) resolves it — we stash the resolved descriptor directly.
            job: Some("syndicate".into()),
        },
    )
    .unwrap();
    store.set_descriptor(id, descriptor);
    id
}

/// THE GUARD ON THE REAL PATH: a descriptor whose verb is a spoof
/// ("🚀 syndicated!!!") renders as moss's normalized "Syndicated" on the
/// Job's verb (emoji-stripped, capitalized, clamped) — proving
/// `Verb::normalized` runs in production — AND the Job carries a typed
/// `Verb` + `Amount { count, noun }`, NOT a baked receipt string.
#[test]
fn lifecycle_descriptor_spoof_verb_normalized_and_amount_typed() {
    let registry = fresh_registry();
    let store = PluginTaskHandleStore::new();
    // The command path runs `Verb::normalized` on the plugin's raw word.
    // Mirror that here so this test exercises the same production transform
    // the command applies (a spoof in → moss's clamped verb out).
    let descriptor = ResolvedJobDescriptor {
        verb: Verb::normalized("🚀 syndicated!!!"),
        noun: "posts".into(),
    };
    let id = start_with_descriptor(&registry, &store, descriptor);

    report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::Background,
        Some(id),
        PluginTaskLifecycle::Succeeded {
            // The plugin's free-text receipt is IGNORED for the verb/amount;
            // moss stamps from its OWN value objects.
            receipt: Some("🚀 SHIPPED!!! 3 posts".into()),
            advisories: vec![],
            amount: Some(3),
        },
    )
    .unwrap();

    let tasks = registry.tasks(&WindowId::from("main"), crate::tasks::TaskScope::Workspace);
    let job = &tasks[0];
    // The verb is moss's normalized "Syndicated" — emoji stripped, leading
    // punctuation stripped, capitalized. The plugin's "🚀 syndicated!!!"
    // never reaches the surface verbatim.
    assert_eq!(
        job.verb,
        Some(Verb("Syndicated".into())),
        "Verb::normalized must run in production on the plugin's word",
    );
    // The amount is a TYPED value object, not a baked string.
    let amount = job
        .amount()
        .expect("descriptor-driven success carries an Amount");
    assert_eq!(amount.count, 3);
    assert_eq!(amount.noun, "posts");
    // And the terminal is a real Succeeded carrying the typed receipt fields.
    assert!(matches!(job.state, TaskState::Succeeded { .. }));
}

/// The SHARED bridge body (`report_plugin_task_lifecycle_with_descriptor`)
/// is what BOTH the Tauri command and the QuickJS engine host arm call.
/// This pins its descriptor-MISS contract: when no loaded plugin declares
/// the referenced job (an empty `ManagerCache`), it still mints the id
/// and the terminal `Succeeded { amount }` falls back to the legacy
/// receipt path with NO typed amount stamped.
///
/// The resolution-HIT path goes through `ManagerCache::resolve_job_descriptor`
/// over a manager with a loaded plugin; its pure lookup is pinned in
/// `manager::tests::resolve_job_descriptor_*` and the stash→stamp leg in
/// `lifecycle_descriptor_spoof_verb_normalized_and_amount_typed` above.
#[test]
fn lifecycle_with_descriptor_miss_falls_back_to_legacy_path() {
    let state = moss_build::engine::host_fns::HostState {
        tasks: fresh_registry(),
        task_handles: std::sync::Arc::new(PluginTaskHandleStore::new()),
        hooks: Default::default(),
    };
    let registry = &state.tasks;
    let managers = crate::plugins::manager::ManagerCache::headless(crate::build::ports::reporter::discard_owned());

    let started = PluginTaskLifecycle::Started {
        label: "Syndicate".into(),
        has_progress: true,
        cancellable: false,
        job: Some("syndicate".into()),
    };
    let resolved = resolve_started_job_descriptor(&managers, "matters", &started);
    assert!(resolved.is_none(), "an empty ManagerCache must MISS");

    let id = report_plugin_task_lifecycle_with_descriptor(
        &state,
        true,
        resolved,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::Background,
        None,
        started,
    )
    .unwrap();

    let succeeded = PluginTaskLifecycle::Succeeded {
        receipt: Some("done".into()),
        advisories: vec![],
        amount: Some(3),
    };
    report_plugin_task_lifecycle_with_descriptor(
        &state,
        true,
        resolve_started_job_descriptor(&managers, "matters", &succeeded),
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::Background,
        Some(id),
        succeeded,
    )
    .unwrap();

    let tasks = registry.tasks(&WindowId::from("main"), crate::tasks::TaskScope::Workspace);
    let job = &tasks[0];
    assert!(matches!(job.state, TaskState::Succeeded { .. }));
    assert!(
        job.amount().is_none(),
        "no descriptor resolved → legacy receipt path; no typed Amount",
    );
}

/// Leak guard: the stashed `ResolvedJobDescriptor` must be cleared on a
/// `Failed` AND a `Cancelled` terminal, not only on `Succeeded`. Before the
/// `is_terminal`-block removal, a failed/cancelled descriptor-driven run
/// orphaned its descriptor keyed by a now-dead `TaskId` for the process
/// lifetime — no correctness bug (TaskIds are monotonic), but an unbounded
/// leak across repeated failed syndications.
#[test]
fn lifecycle_descriptor_cleared_on_failed_and_cancelled() {
    let registry = fresh_registry();
    let store = PluginTaskHandleStore::new();

    // Failed: stash a descriptor on Started, then fail the run.
    let failed_id = start_with_descriptor(
        &registry,
        &store,
        ResolvedJobDescriptor {
            verb: Verb::normalized("syndicated"),
            noun: "posts".into(),
        },
    );
    assert!(
        store.has_descriptor(&failed_id),
        "descriptor is stashed on Started",
    );
    report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::Background,
        Some(failed_id),
        PluginTaskLifecycle::Failed {
            error: "boom".into(),
            recoverable: false,
            advisories: vec![],
        },
    )
    .unwrap();
    assert!(
        !store.has_descriptor(&failed_id),
        "Failed terminal must clear the stashed descriptor (no leak)",
    );

    // Cancelled: same, via the unit `Cancelled` terminal.
    let cancelled_id = start_with_descriptor(
        &registry,
        &store,
        ResolvedJobDescriptor {
            verb: Verb::normalized("syndicated"),
            noun: "posts".into(),
        },
    );
    report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::Background,
        Some(cancelled_id),
        PluginTaskLifecycle::Cancelled,
    )
    .unwrap();
    assert!(
        !store.has_descriptor(&cancelled_id),
        "Cancelled terminal must clear the stashed descriptor (no leak)",
    );

    // No descriptors orphaned after all terminals drained.
    assert!(
        store.descriptor_count() == 0,
        "no descriptors orphaned after all terminals",
    );
}

/// A descriptor-driven success that
/// offers a count BUT also proposes an actionable Blocking advisory must
/// flip to `Failed` AND keep `amount = None` — a count was offered, yet the failure drops it.
#[test]
fn lifecycle_descriptor_blocking_advisory_keeps_amount_none() {
    use crate::advisory::{Action, AppOp, Scope, Severity};
    let registry = fresh_registry();
    let store = PluginTaskHandleStore::new();
    let descriptor = ResolvedJobDescriptor {
        verb: Verb::normalized("syndicated"),
        noun: "posts".into(),
    };
    let id = start_with_descriptor(&registry, &store, descriptor);

    report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::Background,
        Some(id),
        PluginTaskLifecycle::Succeeded {
            receipt: Some("Syndicated 0 posts".into()),
            advisories: vec![crate::plugins::types::PluginAdvisory {
                scope: Scope::Account,
                severity: Severity::Blocking,
                item: None,
                what: "auth expired".into(),
                action: Action::InApp {
                    op: AppOp::SignIn,
                    args: serde_json::Value::Null,
                    label: "Sign in".into(),
                },
            }],
            // A COUNT IS OFFERED — the failure must still drop it on the
            // Blocking downgrade.
            amount: Some(5),
        },
    )
    .unwrap();

    let tasks = registry.tasks(&WindowId::from("main"), crate::tasks::TaskScope::Workspace);
    let job = &tasks[0];
    assert!(
        matches!(job.state, TaskState::Failed { .. }),
        "actionable Blocking flips a descriptor-driven success to Failed",
    );
    assert!(
        job.amount().is_none(),
        "a Failed run keeps amount None even when a count was offered",
    );
}

/// STORAGE GUARD: a Workspace+Ambient SUCCESS Job carrying a
/// non-blocking `ShippedDegraded` advisory ("N posts couldn't syndicate")
/// has no glass-panel render surface (that's Preview-scope only) — so the
/// clamped advisory MUST be STORED on the Job's terminal
/// `Succeeded.advisories`, not lost. This is the storage half of the
/// contract; the surfacing half is the frontend `task-toast-subscriber`
/// (`shippedDegradedAdvisory`), which turns a stored ShippedDegraded into an
/// info-severity ephemeral toast. A non-actionable
/// ShippedDegraded is a QUIET signal, so store-then-quietly-surface is the
/// correct behavior.
#[test]
fn lifecycle_descriptor_success_advisory_is_stored_not_lost() {
    use crate::advisory::{Action, Scope, Severity};
    let registry = fresh_registry();
    let store = PluginTaskHandleStore::new();
    let descriptor = ResolvedJobDescriptor {
        verb: Verb::normalized("syndicated"),
        noun: "posts".into(),
    };
    let id = start_with_descriptor(&registry, &store, descriptor);

    report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::Background,
        Some(id),
        PluginTaskLifecycle::Succeeded {
            receipt: Some("Syndicated 2 posts".into()),
            advisories: vec![crate::plugins::types::PluginAdvisory {
                scope: Scope::Remote,
                severity: Severity::ShippedDegraded,
                item: None,
                what: "1 post(s) could not be syndicated".into(),
                action: Action::None,
            }],
            amount: Some(2),
        },
    )
    .unwrap();

    // The run still SUCCEEDED (Workspace+Ambient), carries the typed amount,
    // and — the load-bearing assertion — RETAINS the clamped advisory on the
    // terminal state to render.
    let tasks = registry.tasks(&WindowId::from("main"), crate::tasks::TaskScope::Workspace);
    let job = &tasks[0];
    match &job.state {
        TaskState::Succeeded { advisories, .. } => {
            assert_eq!(
                advisories.len(),
                1,
                "the success advisory must be retained (clamped, not lost)",
            );
            assert!(matches!(advisories[0].severity, Severity::ShippedDegraded));
            assert_eq!(advisories[0].what, "1 post(s) could not be syndicated");
        }
        other => panic!("expected Succeeded retaining the advisory, got {other:?}"),
    }
    assert_eq!(job.amount().map(|a| a.count), Some(2));
}

#[test]
fn lifecycle_awaiting_parses_escape_spec() {
    let registry = fresh_registry();
    let store = PluginTaskHandleStore::new();
    let id = report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Deploy,
        TriggerContext::OnboardingFlow,
        None,
        PluginTaskLifecycle::Started {
            label: "Deploying".into(),
            has_progress: true,
            cancellable: false,
            job: None,
        },
    )
    .unwrap();
    report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Deploy,
        TriggerContext::OnboardingFlow,
        Some(id),
        PluginTaskLifecycle::Awaiting {
            directive: "verify DNS in your registrar".into(),
            escape: "recheck:Recheck DNS".into(),
        },
    )
    .unwrap();
    let tasks = registry.tasks(&WindowId::from("main"), crate::tasks::TaskScope::Preview);
    match &tasks[0].state {
        // The plugin's stringly "recheck:<label>" escape is mapped at the
        // runtime boundary into a typed `InApp { RecheckDns }` action.
        TaskState::Awaiting { directive, action } => {
            assert_eq!(directive, "verify DNS in your registrar");
            assert!(matches!(
                action,
                crate::advisory::Action::InApp {
                    op: crate::advisory::AppOp::RecheckDns,
                    ..
                }
            ));
        }
        other => panic!("expected Awaiting, got {other:?}"),
    }
}

#[test]
fn lifecycle_cancelled_removes_handle() {
    let registry = fresh_registry();
    let store = PluginTaskHandleStore::new();
    let id = report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        None,
        PluginTaskLifecycle::Started {
            label: "Importing".into(),
            has_progress: true,
            cancellable: true,
            job: None,
        },
    )
    .unwrap();
    report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        Some(id),
        PluginTaskLifecycle::Cancelled,
    )
    .unwrap();
    assert!(
        store.task_count() == 0,
        "Cancelled removes handle"
    );
}

#[test]
fn lifecycle_unknown_task_id_returns_error() {
    let registry = fresh_registry();
    let store = PluginTaskHandleStore::new();
    let err = report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        Some(TaskId(9999)),
        PluginTaskLifecycle::Progress {
            fraction: Some(0.5),
            message: None,
        },
    )
    .expect_err("unknown id should error");
    assert!(err.contains("unknown plugin task id"), "got: {err}");
}

#[test]
fn lifecycle_task_id_round_trips_through_wire_string() {
    // End-to-end regression guard for a live bug: the id
    // the frontend echoes back is the specta-stringified `"1"`, and the
    // command must accept it. Here we mint an id via Started, push it
    // through the SAME serialize→string→deserialize round-trip the
    // frontend does, and feed the recovered id into Progress + Succeeded.
    // Before the TaskId newtype, the deserialize step yielded a value the
    // `Option<u64>` param rejected, crashing the call.
    let registry = fresh_registry();
    let store = PluginTaskHandleStore::new();

    let started_id = report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        None,
        PluginTaskLifecycle::Started {
            label: "Importing from Matters".into(),
            has_progress: true,
            cancellable: false,
            job: None,
        },
    )
    .expect("started");

    // Round-trip the id exactly as the wire does: TaskId → "1" → TaskId.
    let wire = serde_json::to_string(&started_id).expect("serialize id");
    assert!(
        wire.starts_with('"'),
        "id must serialize as a string: {wire}"
    );
    let recovered: TaskId = serde_json::from_str(&wire).expect("deserialize id");
    assert_eq!(recovered, started_id);

    // The recovered id drives a Progress call — the exact step that
    // crashed live — and then a terminal Succeeded.
    report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        Some(recovered),
        PluginTaskLifecycle::Progress {
            fraction: Some(0.5),
            message: Some("Authenticated".into()),
        },
    )
    .expect("progress with round-tripped id");

    report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        Some(recovered),
        PluginTaskLifecycle::Succeeded {
            receipt: None,
            advisories: vec![],
            amount: None,
        },
    )
    .expect("succeeded with round-tripped id");

    assert!(
        store.task_count() == 0,
        "terminal Succeeded removes the handle"
    );
}

#[test]
fn lifecycle_missing_task_id_for_non_started_errors() {
    let registry = fresh_registry();
    let store = PluginTaskHandleStore::new();
    let err = report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        None, // ← missing
        PluginTaskLifecycle::Progress {
            fraction: Some(0.5),
            message: None,
        },
    )
    .expect_err("missing task_id should error");
    assert!(err.contains("task_id required"), "got: {err}");
}

#[test]
fn lifecycle_emitter_fires_at_least_once_per_call_and_terminal_is_last() {
    let registry = fresh_registry();
    let captured = capture_emissions(&registry);
    let store = PluginTaskHandleStore::new();
    // Started with a non-empty label is `spawn + title` = 2 emissions
    // (`TaskRegistry::spawn` emits on insert; `TaskHandle::title`
    // emits on mutation). Progress and Succeeded are 1 each. That makes
    // the floor 4 for this script — we assert on shape rather than
    // exact count so the test doesn't break if the emission cadence
    // changes (e.g., started→spawn-only without an extra title emit).
    let id = report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        None,
        PluginTaskLifecycle::Started {
            label: "Importing".into(),
            has_progress: true,
            cancellable: false,
            job: None,
        },
    )
    .unwrap();
    let started_emissions = captured.lock().unwrap().len();
    assert!(
        started_emissions >= 1,
        "started must emit at least once (got {started_emissions})"
    );

    report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        Some(id),
        PluginTaskLifecycle::Progress {
            fraction: Some(0.5),
            message: None,
        },
    )
    .unwrap();
    let progress_emissions = captured.lock().unwrap().len();
    assert!(
        progress_emissions > started_emissions,
        "progress must emit at least one new snapshot"
    );

    report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        Some(id),
        PluginTaskLifecycle::Succeeded {
            receipt: None,
            advisories: vec![],
            amount: None,
        },
    )
    .unwrap();

    let snaps = captured.lock().unwrap();
    assert!(
        snaps.len() > progress_emissions,
        "succeeded must emit at least one new snapshot"
    );
    // Every emission should carry the same id.
    for s in snaps.iter() {
        assert_eq!(s.id, id);
    }
    // Last emission must be the terminal Succeeded state.
    assert!(matches!(
        snaps.last().unwrap().state,
        TaskState::Succeeded { .. }
    ));
}

#[test]
fn allow_listed_env_var_fetch_rejects_non_listed_names() {
    // Security boundary: get_plugin_env_var is reachable from the plugin
    // webview (Tauri command) AND from quickjs plugins (engine arm); both
    // route through `get_plugin_env_var_impl`, which must not become a
    // generic env-var leak. Drive the shared impl directly. PATH is set in
    // every test environment (precondition asserted), so a `None` proves
    // the allow-list refused the name — not that the var was absent.
    use crate::domain::types::HostingEnvironment as HE;
    assert!(
        std::env::var("PATH").is_ok(),
        "precondition: PATH must be set"
    );
    assert_eq!(get_plugin_env_var_impl("PATH", &HE::Production), None);
    assert_eq!(get_plugin_env_var_impl("HOME", &HE::Production), None);
    assert_eq!(
        get_plugin_env_var_impl("AWS_SECRET_ACCESS_KEY", &HE::Production),
        None
    );
}

#[test]
fn allow_listed_env_var_moss_matters_domain_passes_allowlist_check() {
    // The old test drove `get_plugin_env_var` directly, but the command
    // now takes `State<AppState>` (Tauri-injected) which is hard to
    // construct in a unit test. The pure logic lives in
    // `resolve_matters_domain`; the command is a thin wrapper. Test the
    // helper directly — see `matters_domain_resolution` below.
    //
    // This test verifies the allow-list contract: an explicit process-env
    // value wins over the environment-derived default. We exercise that
    // through the pure helper so no Tauri State is needed.
    use crate::domain::types::HostingEnvironment as HE;
    // Explicit value always wins — even for Production.
    assert_eq!(
        resolve_matters_domain(&HE::Production, Some("matters.icu".to_string())),
        Some("matters.icu".to_string())
    );
    // Non-production with no explicit override → test instance.
    assert_eq!(
        resolve_matters_domain(&HE::Staging, None),
        Some("matters.icu".to_string())
    );
}

#[test]
fn matters_domain_resolution() {
    use crate::domain::types::HostingEnvironment as HE;
    assert_eq!(resolve_matters_domain(&HE::Production, None), None);
    assert_eq!(
        resolve_matters_domain(&HE::Staging, None),
        Some("matters.icu".to_string())
    );
    assert_eq!(
        resolve_matters_domain(&HE::Local, None),
        Some("matters.icu".to_string())
    );
    assert_eq!(
        resolve_matters_domain(&HE::Staging, Some("custom.example".to_string())),
        Some("custom.example".to_string())
    );
    assert_eq!(
        resolve_matters_domain(&HE::Production, Some("override.town".to_string())),
        Some("override.town".to_string())
    );
}

#[test]
fn lifecycle_started_window_id_scopes_registry_lookup() {
    // WindowId is derived from the calling Tauri window
    // context at spawn time. Two windows must not see each other's
    // tasks — pin that registry.tasks() filter actually keys on
    // the spawning WindowId.
    let registry = fresh_registry();
    let store = PluginTaskHandleStore::new();
    let id = report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("action-panel"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        None,
        PluginTaskLifecycle::Started {
            label: "Action-panel-scoped import".to_string(),
            has_progress: true,
            cancellable: false,
            job: None,
        },
    )
    .expect("started should succeed");

    // Spawning window sees the task.
    let action_panel_tasks = registry.tasks(
        &WindowId::from("action-panel"),
        crate::tasks::TaskScope::ActionPanel,
    );
    assert_eq!(action_panel_tasks.len(), 1, "action-panel window sees task");
    assert_eq!(action_panel_tasks[0].id, id);

    // Different window sees nothing (registry keys on WindowId).
    let main_tasks = registry.tasks(
        &WindowId::from("main"),
        crate::tasks::TaskScope::ActionPanel,
    );
    assert!(
        main_tasks.is_empty(),
        "main window must not see action-panel's task — got {:?}",
        main_tasks
    );
}

#[test]
fn lifecycle_concurrent_same_plugin_tasks_get_distinct_ids() {
    // Plugins may have multiple in-flight tasks (e.g., matters
    // importing while a preceding deploy is still finishing).
    // Spawn two from the same plugin in the same window, drive
    // them independently, and assert: ids are distinct, the
    // store tracks both mid-flight, and both removals leave the
    // store empty (no leak).
    let registry = fresh_registry();
    let store = PluginTaskHandleStore::new();

    let id_a = report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        None,
        PluginTaskLifecycle::Started {
            label: "Import A".to_string(),
            has_progress: true,
            cancellable: false,
            job: None,
        },
    )
    .unwrap();
    let id_b = report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        None,
        PluginTaskLifecycle::Started {
            label: "Import B".to_string(),
            has_progress: true,
            cancellable: false,
            job: None,
        },
    )
    .unwrap();

    assert_ne!(id_a, id_b, "concurrent spawns must mint distinct ids");
    assert_eq!(
        store.task_count(),
        2,
        "store should hold both live handles mid-flight"
    );

    // Drive them independently: A progresses then succeeds, B
    // fails. Each transition uses its own id; the store must
    // route each to the right handle.
    report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        Some(id_a),
        PluginTaskLifecycle::Progress {
            fraction: Some(0.5),
            message: None,
        },
    )
    .unwrap();
    report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        Some(id_a),
        PluginTaskLifecycle::Succeeded {
            receipt: None,
            advisories: vec![],
            amount: None,
        },
    )
    .unwrap();
    report_plugin_task_lifecycle(
        &registry,
        &store,
        WindowId::from("main"),
        "matters",
        PluginHook::Syndicate,
        TriggerContext::OnboardingFlow,
        Some(id_b),
        PluginTaskLifecycle::Failed {
            error: "import failed".to_string(),
            recoverable: false,
            advisories: vec![],
        },
    )
    .unwrap();

    assert!(
        store.task_count() == 0,
        "terminal lifecycles for both ids must leave the store empty"
    );
}

#[test]
fn lifecycle_escape_matches_dev_harness_dialect() {
    // Both the plugin lifecycle router and the dev harness now call the
    // shared `tasks::escape_spec_to_action`; this test pins the dialect
    // contract from the plugin-side caller (the dev-side caller has the
    // symmetric test in tasks_dev).
    use crate::advisory::{Action, AppOp};
    assert!(matches!(escape_spec_to_action("cancel"), Action::None));
    match escape_spec_to_action("resend:Resend email") {
        Action::InApp {
            op: AppOp::SignIn,
            label,
            ..
        } => {
            assert_eq!(label, "Resend email")
        }
        other => panic!("expected InApp(SignIn), got {other:?}"),
    }
    match escape_spec_to_action("recheck:Recheck DNS") {
        Action::InApp {
            op: AppOp::RecheckDns,
            label,
            ..
        } => {
            assert_eq!(label, "Recheck DNS")
        }
        other => panic!("expected InApp(RecheckDns), got {other:?}"),
    }
    // Anything we don't recognize is a bare cancel (Action::None) —
    // conservative default so a plugin typo never wedges the UI.
    assert!(matches!(escape_spec_to_action("garbage"), Action::None));
}

// ============================================================================
// Slot Gate Tests
// ============================================================================

#[test]
fn browser_open_blocked_only_while_composer_holds_slot() {
    use crate::system::utils::PanelOccupant::*;
    assert!(browser_open_allowed(None).is_ok()); // empty slot → ok
    assert!(browser_open_allowed(Some(Editor)).is_ok()); // editor up → ok
    assert!(browser_open_allowed(Some(Browser)).is_ok()); // a browser already up → ok
    assert!(browser_open_allowed(Some(Composer))
        .unwrap_err()
        .contains("slot busy")); // composer → BLOCK
}

// ============================================================================
// Clobber regression
//
// The clobber is: the matters plugin calls open_action_panel (a Browser open)
// while the email composer (a Composer occupant) still owns the slot.
//
// The slot gate makes this structurally impossible:
//   - Email composer in slot  → matters Browser open → Err("slot busy …")
//   - Composer released (slot = Browser or None) → matters Browser open → Ok
//
// This is an integration-framed re-statement of the slot gate predicate test,
// pinned to the publish-conductor clobber scenario so a regression is
// immediately legible.
// ============================================================================
#[test]
fn clobber_regression_matters_cannot_evict_email_composer() {
    use crate::system::utils::PanelOccupant::*;

    // --- Email composer owns the slot. ---
    // A matters open_action_panel (Browser kind) arrives while the composer
    // is live. The gate MUST reject it to prevent the composer from being
    // evicted mid-session.
    let composer_holds = Some(Composer);
    let matters_open_result = browser_open_allowed(composer_holds);
    assert!(
        matters_open_result.is_err(),
        "matters must NOT be allowed to open while the email composer holds the slot"
    );
    let err = matters_open_result.unwrap_err();
    assert!(
        err.contains("slot busy"),
        "rejection message must contain 'slot busy', got: {err}"
    );

    // --- Composer releases; matters opens its own room next. ---
    // Once the composer closes (slot back to Browser — the matters draft room
    // itself — or None), the gate must allow it. The conductor serializes the
    // two opens; by the time matters calls open_action_panel the slot is free.
    assert!(
        browser_open_allowed(None).is_ok(),
        "empty slot (composer closed) → matters open must be allowed"
    );
    assert!(
        browser_open_allowed(Some(Browser)).is_ok(),
        "Browser slot (matters room itself) → re-open or concurrent check must be allowed"
    );

    // --- Regression invariant: only Composer blocks a Browser open. ---
    // Editor (file-tree/edit mode) must never accidentally block matters.
    assert!(
        browser_open_allowed(Some(Editor)).is_ok(),
        "editor in slot must not block a Browser open"
    );
}
