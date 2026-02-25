use std::sync::Arc;

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
    middleware::map_request,
};
use axum_reverse_proxy::ReverseProxy;
use serde_inline_default::serde_inline_default;
use tower::ServiceBuilder;
use tracing::{Level, debug, enabled, info, trace};

use crate::rewrite::{self, RewriteRule};

#[serde_inline_default]
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ProxyConfig {
    #[serde_inline_default("http://localhost:8123".to_owned())]
    pub upstream: String,
    #[serde_inline_default("/".to_owned())]
    pub path: String,
}

pub fn create_proxy_router(config: &ProxyConfig, rules: Arc<Vec<Box<dyn RewriteRule>>>) -> Router {
    info!("Creating reverse proxy: {} -> {}", config.path, config.upstream);

    let proxy = ReverseProxy::new(&config.path, &config.upstream);
    let router: Router = proxy.into();
    router.layer(ServiceBuilder::new()).layer(map_request(move |req: Request<Body>| {
        let rules = rules.clone();
        async move { rewrite_body(req, &rules).await }
    }))
}

async fn rewrite_body(
    request: Request<Body>,
    rules: &[Box<dyn RewriteRule>],
) -> Result<Request<Body>, StatusCode> {
    debug!("headers={:?}", request.headers());
    debug!("uri={:?}", request.uri());

    let (mut parts, body) = request.into_parts();

    let original = axum::body::to_bytes(body, usize::MAX)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
        .map(|x| String::from_utf8(x.to_vec()))?
        .map_err(|_| StatusCode::BAD_REQUEST)?;

    let (rewritten, matched_rule) = rewrite::maybe_rewrite(&original, rules);

    match matched_rule {
        None => {
            trace!(sql = %original, "query forwarded unchanged");
            Ok(Request::from_parts(parts, Body::from(rewritten)))
        }
        Some(rule_name) => {
            if enabled!(Level::DEBUG) {
                debug!(rule = rule_name,original = %original, rewritten = %rewritten, "rewritten query");
            } else {
                info!(
                    rule = rule_name,
                    original_len = original.len(),
                    rewritten_len = rewritten.len(),
                    "query rewritten"
                );
            }

            if parts.headers.contains_key(header::CONTENT_LENGTH)
                && let Ok(v) = rewritten.len().to_string().parse()
            {
                parts.headers.insert(header::CONTENT_LENGTH, v);
            }

            Ok(Request::from_parts(parts, Body::from(rewritten)))
        }
    }
}
