use axum::{
    body::Body,
    http::{header, StatusCode, Uri},
    response::Response,
};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "$CARGO_MANIFEST_DIR/../../web/dist"]
struct Assets;

/// Serve the embedded SPA; unknown paths fall back to index.html (client-side routing).
pub async fn static_handler(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let (file, name) = match Assets::get(path) {
        Some(f) if !path.is_empty() => (Some(f), path.to_string()),
        _ => (Assets::get("index.html"), "index.html".to_string()),
    };
    match file {
        Some(f) => {
            let mime = mime_guess::from_path(&name).first_or_octet_stream();
            let cache = if name == "index.html" { "no-cache" } else { "public, max-age=31536000, immutable" };
            Response::builder()
                .header(header::CONTENT_TYPE, mime.as_ref())
                .header(header::CACHE_CONTROL, cache)
                .body(Body::from(f.data.into_owned()))
                .unwrap()
        }
        None => Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Body::from("Web UI not built. Run `npm run build` in web/."))
            .unwrap(),
    }
}
