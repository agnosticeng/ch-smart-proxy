use anyhow::Result;
use axum::{
    Router,
    extract::Request,
    middleware::{self, Next},
    response::Response,
    routing::get,
};
use sigterm::shutdown_signal;
use std::net::SocketAddr;
use tokio_util::sync::CancellationToken;
use tower_http::trace::TraceLayer;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ServerConfig {
    pub bind: String,
    #[serde(default)]
    pub enable_tracing: bool,
    #[serde(default)]
    pub enable_error_logging: bool,
}

impl Default for ServerConfig {
    fn default() -> Self {
        ServerConfig {
            bind: "0.0.0.0:8888".to_owned(),
            enable_tracing: false,
            enable_error_logging: true,
        }
    }
}

pub async fn run_server(
    cancel: CancellationToken,
    proxy_router: Router,
    config: ServerConfig,
) -> Result<(), std::io::Error> {
    let listener = tokio::net::TcpListener::bind(&config.bind).await?;

    let mut app = router(proxy_router);

    if config.enable_error_logging {
        app = app.layer(middleware::from_fn(log_errors));
    }

    if config.enable_tracing {
        app = app.layer(TraceLayer::new_for_http());
    }

    let server = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async {
            shutdown_signal(cancel).await;
            tracing::info!("Shutdown signal received");
        })
        .into_future();

    tracing::info!("Server listening on {}", &config.bind);
    Ok(server.await?)
}

fn router(proxy_router: Router) -> Router {
    Router::new().route("/health", get(|| async { "OK" })).merge(proxy_router)
}

async fn log_errors(req: Request, next: Next) -> Response {
    let resp = next.run(req).await;
    if resp.status().is_server_error() {
        tracing::error!(status = %resp.status(), "request failed");
    }
    resp
}
