//! The `moss-source://` Tauri scheme mount over the source-asset core.
//!
//! The whole behaviour — containment, secret-denial, cloud-wait read — lives in
//! the tauri-free sibling [`super::source_asset`]; this file is the desktop
//! adapter only. It resolves a project root from `AppState` at request time and
//! dresses the shared answer in Tauri's response type, exactly as the preview
//! server's `/__moss/source/*path` route dresses the same answer in axum's.

pub use super::source_asset::{resolve_scoped, serve_source_asset, SourceAssetResponse};

/// Percent-decode a URL path (handles non-ASCII source folder names like 图片).
fn percent_decode(s: &str) -> String {
    percent_encoding::percent_decode_str(s).decode_utf8_lossy().into_owned()
}

/// Register the `moss-source://` async URI scheme. Reads the project root from
/// AppState at request time (the editor only renders once a folder is open) and
/// streams scoped source bytes off the async runtime (mirrors moss-plugin).
pub fn register<R: tauri::Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {
    builder.register_asynchronous_uri_scheme_protocol("moss-source", |ctx, request, responder| {
        use tauri::Manager;
        let app_handle = ctx.app_handle().clone();
        let request_path = percent_decode(request.uri().path());
        let query = request.uri().query().map(str::to_owned);
        tauri::async_runtime::spawn(async move {
            // Adapter only: resolve the project root from AppState (the editor
            // renders once a folder is open), then hand off to the shared core
            // and dress its answer in Tauri's response type.
            let respond_404 = |responder: tauri::UriSchemeResponder| responder.respond(dress(SourceAssetResponse::not_found()));
            let state = match app_handle.try_state::<crate::infra::state::AppState>() {
                Some(s) => s,
                None => { respond_404(responder); return; }
            };
            let project_root = match state.require_editor_root() {
                Ok(p) => p,
                Err(_) => { respond_404(responder); return; }
            };
            responder.respond(dress(serve_source_asset(&project_root, &request_path, query.as_deref()).await));
        });
    })
}

/// The shared answer in Tauri's response type, with every header the core names.
fn dress(r: SourceAssetResponse) -> tauri::http::Response<Vec<u8>> {
    let mut builder = tauri::http::Response::builder().status(r.status);
    for (name, value) in r.headers() {
        builder = builder.header(name, value);
    }
    builder.body(r.body).expect("status and headers come from the core and are valid")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scheme_sends_the_headers_the_core_names() {
        let svg = SourceAssetResponse { status: 200, content_type: "image/svg+xml".to_string(), body: Vec::new() };
        let expected: Vec<(String, String)> = svg.headers().into_iter().map(|(n, v)| (n.to_ascii_lowercase(), v.to_string())).collect();

        let response = dress(svg);

        let sent: Vec<(String, String)> = response.headers().iter().map(|(n, v)| (n.to_string(), v.to_str().unwrap().to_string())).collect();
        assert_eq!(sent, expected);
    }
}
