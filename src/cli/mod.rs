mod server;

use anyhow::Result;
use clap::{Parser, Subcommand};
use server::ServerCommand;
use tokio::runtime::Builder;
use tracing_subscriber::filter::EnvFilter;

#[derive(Debug, Subcommand)]
pub enum Command {
    Server(ServerCommand),
}

#[derive(Parser)]
pub struct Cli {
    #[command(subcommand)]
    pub cmd: Command,
}

impl Cli {
    pub fn run(&self) -> Result<()> {
        Builder::new_multi_thread().enable_time().enable_io().build()?.block_on(async {
            tracing_subscriber::fmt().with_env_filter(EnvFilter::from_default_env()).init();

            match &self.cmd {
                Command::Server(cmd) => cmd.run().await,
            }
        })
    }
}
