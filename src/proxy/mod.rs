use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
    middleware::map_request,
};
use axum_reverse_proxy::ReverseProxy;
use tower::ServiceBuilder;
use tracing::info;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProxyConfig {
    pub upstream: String,
    #[serde(default = "default_proxy_path")]
    pub path: String,
}

fn default_proxy_path() -> String {
    "/".to_owned()
}

impl Default for ProxyConfig {
    fn default() -> Self {
        ProxyConfig { upstream: "http://localhost:8123".to_owned(), path: "/".to_owned() }
    }
}

pub fn create_proxy_router(config: &ProxyConfig) -> Router {
    info!("Creating reverse proxy: {} -> {}", config.path, config.upstream);

    let proxy = ReverseProxy::new(&config.path, &config.upstream);
    let router: Router = proxy.into();
    let app = router.layer(ServiceBuilder::new()).layer(map_request(rewrite_body));

    app
}

async fn rewrite_body(request: Request<Body>) -> Result<Request<Body>, StatusCode> {
    let (parts, body) = request.into_parts();

    let query_str = axum::body::to_bytes(body, usize::MAX)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
        .map(|x| String::from_utf8(x.to_vec()))?
        .map_err(|_| StatusCode::BAD_REQUEST)?;

    tracing::debug!("{query_str}");

    let request = Request::from_parts(parts, Body::from(query_str));
    Ok(request)
}
