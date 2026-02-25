use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
    middleware::map_request,
};
use axum_reverse_proxy::ReverseProxy;
use http::{Uri, uri::PathAndQuery};
use serde_inline_default::serde_inline_default;
use std::sync::Arc;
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
    #[serde_inline_default(Vec::new())]
    pub query_params_to_drop: Vec<String>,
}

pub fn create_proxy_router(config: &ProxyConfig, rules: Arc<Vec<Box<dyn RewriteRule>>>) -> Router {
    info!("Creating reverse proxy: {} -> {}", config.path, config.upstream);

    let proxy = ReverseProxy::new(&config.path, &config.upstream);
    let router: Router = proxy.into();
    let config = Arc::new(config.clone());

    router.layer(ServiceBuilder::new()).layer(map_request(move |req: Request<Body>| {
        let rules = rules.clone();
        let config = config.clone();
        async move { rewrite(req, &rules, config).await }
    }))
}

async fn rewrite(
    request: Request<Body>,
    rules: &[Box<dyn RewriteRule>],
    config: Arc<ProxyConfig>,
) -> Result<Request<Body>, StatusCode> {
    let (mut request_parts, body) = request.into_parts();
    let mut uri_parts = request_parts.uri.clone().into_parts();

    if let Some(pq) = &uri_parts.path_and_query
        && let Some(q) = pq.query()
    {
        let params: Vec<(String, String)> = form_urlencoded::parse(q.as_bytes())
            .filter(|(k, _)| !config.query_params_to_drop.contains(&k.to_string()))
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();

        let q = form_urlencoded::Serializer::new(String::new()).extend_pairs(&params).finish();
        let path_and_query: PathAndQuery = format!("{}?{}", pq.path(), q).parse().unwrap();
        uri_parts.path_and_query = Some(path_and_query)
    }

    let uri = Uri::from_parts(uri_parts).unwrap();
    request_parts.uri = uri;

    let original = axum::body::to_bytes(body, usize::MAX)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
        .map(|x| String::from_utf8(x.to_vec()))?
        .map_err(|_| StatusCode::BAD_REQUEST)?;

    let (rewritten, matched_rule) = rewrite::maybe_rewrite(&original, rules);

    match matched_rule {
        None => {
            if enabled!(Level::TRACE) {
                trace!(uri = request_parts.uri.to_string(), sql = %original, "query forwarded unchanged");
            }
            Ok(Request::from_parts(request_parts, Body::from(rewritten)))
        }
        Some(rule_name) => {
            if enabled!(Level::DEBUG) {
                debug!(uri = request_parts.uri.to_string(),rule = rule_name, original = %original, rewritten = %rewritten, "rewritten query");
            } else {
                info!(
                    uri = request_parts.uri.to_string(),
                    rule = rule_name,
                    original_len = original.len(),
                    rewritten_len = rewritten.len(),
                    "query rewritten"
                );
            }

            if request_parts.headers.contains_key(header::CONTENT_LENGTH)
                && let Ok(v) = rewritten.len().to_string().parse()
            {
                request_parts.headers.insert(header::CONTENT_LENGTH, v);
            }

            Ok(Request::from_parts(request_parts, Body::from(rewritten)))
        }
    }
}
