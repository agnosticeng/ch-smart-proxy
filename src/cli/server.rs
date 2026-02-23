use std::sync::Arc;

use crate::proxy;
use crate::rewrite::{RewriteRule, rules::RuleKind};
use crate::server;
use anyhow::Result;
use clap::Args;
use figment::providers::Format;
use figment::{
    Figment,
    providers::{Env, Serialized, Yaml},
};

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Config {
    server: server::ServerConfig,
    proxy: proxy::ProxyConfig,
    rules: Vec<RuleKind>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            server: server::ServerConfig::default(),
            proxy: proxy::ProxyConfig::default(),
            rules: Vec::new(),
        }
    }
}

#[derive(Debug, Args)]
pub struct ServerCommand {
    config_file_path: Option<String>,
}

impl ServerCommand {
    pub async fn run(&self) -> Result<()> {
        let conf: Config = Figment::new()
            .merge(Serialized::from(Config::default(), "default"))
            .merge(Yaml::file(self.config_file_path.as_ref().unwrap_or(&"".to_owned())))
            .merge(Env::prefixed("CH_SMART_PROXY__").split("__"))
            .extract()?;

        tracing::info!(rules = ?conf.rules, "Loaded rewrite rules");

        let cancel = CancellationToken::new();

        let rules: Arc<Vec<Box<dyn RewriteRule>>> =
            Arc::new(conf.rules.into_iter().map(RuleKind::into_rule).collect());

        let p = proxy::create_proxy_router(&conf.proxy, rules);
        Ok(server::run_server(cancel, p, conf.server).await?)
    }
}
