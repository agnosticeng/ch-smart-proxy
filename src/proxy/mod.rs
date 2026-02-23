use std::sync::Arc;

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
    middleware::map_request,
};
use axum_reverse_proxy::ReverseProxy;
use tower::ServiceBuilder;
use tracing::{debug, info};

use crate::rewrite::{self, RewriteRule};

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

pub fn create_proxy_router(config: &ProxyConfig, rules: Arc<Vec<Box<dyn RewriteRule>>>) -> Router {
    info!("Creating reverse proxy: {} -> {}", config.path, config.upstream);

    let proxy = ReverseProxy::new(&config.path, &config.upstream);
    let router: Router = proxy.into();
    let app = router.layer(ServiceBuilder::new()).layer(map_request(move |req: Request<Body>| {
        let rules = rules.clone();
        async move { rewrite_body(req, &rules).await }
    }));

    app
}

async fn rewrite_body(
    request: Request<Body>,
    rules: &[Box<dyn RewriteRule>],
) -> Result<Request<Body>, StatusCode> {
    let (mut parts, body) = request.into_parts();

    let original = axum::body::to_bytes(body, usize::MAX)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
        .map(|x| String::from_utf8(x.to_vec()))?
        .map_err(|_| StatusCode::BAD_REQUEST)?;

    let (rewritten, matched_rule) = rewrite::maybe_rewrite(&original, rules);

    match matched_rule {
        None => {
            debug!(sql = %original, "query forwarded unchanged");
            Ok(Request::from_parts(parts, Body::from(rewritten)))
        }
        Some(rule_name) => {
            info!(
                rule = rule_name,
                original_len = original.len(),
                rewritten_len = rewritten.len(),
                "query rewritten"
            );

            debug!(original = %original, rewritten = %rewritten, "rewritten query");

            if parts.headers.contains_key(header::CONTENT_LENGTH) {
                if let Ok(v) = rewritten.len().to_string().parse() {
                    parts.headers.insert(header::CONTENT_LENGTH, v);
                }
            }

            Ok(Request::from_parts(parts, Body::from(rewritten)))
        }
    }
}
