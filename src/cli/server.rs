use crate::proxy;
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Config {
    server: server::ServerConfig,
    proxy: proxy::ProxyConfig,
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

        let cancel = CancellationToken::new();

        let p = proxy::create_proxy_router(&conf.proxy);
        Ok(server::run_server(cancel, p, conf.server).await?)
    }
}
