mod cli;
mod proxy;
mod rewrite;
mod server;

use anyhow::Result;
use clap::Parser;

fn main() -> Result<()> {
    cli::Cli::parse().run()
}
