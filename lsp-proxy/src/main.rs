use anyhow::Result;
use clap::Parser;
use tracing::{error, info};

mod cache;
mod proxy;
mod setup;

use cache::DiagnosticCache;
use proxy::LspProxy;

#[derive(Parser, Debug)]
#[command(name = "lsp-proxy")]
#[command(about = "LSP proxy that captures diagnostics for Claude Code integration")]
#[command(version)]
enum Cli {
    /// Generate .zed/settings.json to proxy all Zed-managed LSP servers
    Setup {
        /// Project directory (defaults to current directory)
        #[arg(short, long, default_value = ".")]
        project_dir: String,
    },
    /// Run as an LSP proxy (default mode when called with LSP command)
    #[command(external_subcommand)]
    Proxy(Vec<String>),
}

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize tracing
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive(tracing::Level::INFO.into()),
        )
        .init();

    let cli = Cli::parse();

    match cli {
        Cli::Setup { project_dir } => {
            setup::generate_zed_config(&project_dir)?;
        }
        Cli::Proxy(args) => {
            if args.is_empty() {
                error!("LSP command required. Usage: lsp-proxy <lsp-command> [args...]");
                std::process::exit(1);
            }

            let lsp_command = args[0].clone();
            let lsp_args = args[1..].to_vec();

            info!(
                "Starting LSP proxy for: {} {}",
                lsp_command,
                lsp_args.join(" ")
            );

            // Create diagnostic cache
            let cache = DiagnosticCache::new()?;

            // Create and run the proxy
            let mut proxy = LspProxy::new(lsp_command, lsp_args, cache)?;

            if let Err(e) = proxy.run().await {
                error!("Proxy error: {}", e);
                std::process::exit(1);
            }
        }
    }

    Ok(())
}
