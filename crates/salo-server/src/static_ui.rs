//! Serves the compiled Svelte PWA embedded directly inside the `salo-server` binary.

use axum::http::{header, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use rust_embed::Embed;

#[derive(Embed)]
#[folder = "../../web/dist"]
struct EmbeddedUiAssets;

/// Serves an exact static asset from `web/dist`, falling back to `index.html` for SPA routes.
pub async fn serve_embedded_ui(uri: Uri) -> Response {
    let raw_path = uri.path().trim_start_matches('/');
    let path = if raw_path.is_empty() {
        "index.html"
    } else {
        raw_path
    };

    if let Some(file) = EmbeddedUiAssets::get(path) {
        return asset_response(path, file.data.into_owned());
    }

    // SPA fallback for client routes (e.g., /recipes, /progress)
    if let Some(index) = EmbeddedUiAssets::get("index.html") {
        return asset_response("index.html", index.data.into_owned());
    }

    (StatusCode::NOT_FOUND, "UI assets not found").into_response()
}

fn asset_response(path: &str, bytes: Vec<u8>) -> Response {
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, mime.as_ref().to_string())],
        bytes,
    )
        .into_response()
}
