use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::Result;
use axum::Router;
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse};
use tower_http::services::{ServeDir, ServeFile};

pub async fn serve(dir: PathBuf, port: u16, base: String) -> Result<()> {
    let norm_base = {
        let trimmed = base.trim_matches('/');
        if trimmed.is_empty() {
            "/".to_string()
        } else {
            format!("/{trimmed}")
        }
    };

    let not_found_file = dir.join("404.html");
    let serve_dir = ServeDir::new(&dir).not_found_service(ServeFile::new(&not_found_file));

    let app = if norm_base == "/" {
        Router::new().fallback_service(serve_dir)
    } else {
        let nf = not_found_file.clone();
        Router::new()
            .nest_service(&norm_base, serve_dir)
            .fallback(move || {
                let nf = nf.clone();
                async move {
                    match tokio::fs::read_to_string(&nf).await {
                        Ok(html) => (StatusCode::NOT_FOUND, Html(html)).into_response(),
                        Err(_) => (StatusCode::NOT_FOUND, "Not found").into_response(),
                    }
                }
            })
    };

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let display_base = if norm_base == "/" {
        "/".to_string()
    } else {
        format!("{norm_base}/")
    };
    println!(
        "Serving {} at http://localhost:{port}{display_base}",
        dir.display()
    );
    axum::serve(listener, app).await?;
    Ok(())
}
