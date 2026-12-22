// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

use std::sync::Arc;

use anyhow::Result;
use clap::Parser;
use nearlybench_agent::mcp::{run_mcp_with_backend, McpBackend};
use nearlybench_agent::http_api;
use nearlybench_core::{AppRpcClient, NearlyBenchClient};
use tracing::info;

#[derive(Parser)]
#[command(name = "nb-agent", about = "NearlyBench AI-Agent HTTP & MCP Server")]
struct Args {
    /// Direct NearlyBench Pigweed RPC target: TCP `host:port` (QEMU) or `usb` / `usb://SERIAL` (MCX N947 HW)
    #[arg(long, default_value = "127.0.0.1:4441")]
    rpc: String,

    /// Route MCP tool calls through a running `nb-app` Control RPC URL
    /// (e.g. http://127.0.0.1:8090) so AI & human share the live GUI and single USB bus!
    #[arg(long)]
    app_rpc: Option<String>,

    /// Run as Model Context Protocol (MCP) JSON-RPC stdio server
    #[arg(long)]
    mcp: bool,

    /// HTTP REST/JSON bind address (used when --mcp is not set)
    #[arg(long, default_value = "127.0.0.1:8080")]
    http: String,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter("info")
        .init();

    let args = Args::parse();

    if args.mcp {
        if let Some(app_url) = args.app_rpc {
            info!("Starting MCP server co-piloting live nb-app at {app_url}");
            let app = Arc::new(AppRpcClient::new(&app_url));
            return run_mcp_with_backend(McpBackend::ViaApp(app)).await;
        }
        let client = Arc::new(NearlyBenchClient::connect(&args.rpc).await?);
        return run_mcp_with_backend(McpBackend::Direct(client)).await;
    }

    let client = Arc::new(NearlyBenchClient::connect(&args.rpc).await?);
    let app = http_api::build_router(client);
    let listener = tokio::net::TcpListener::bind(&args.http).await?;
    info!("NearlyBench AI-Agent HTTP API listening on http://{}", args.http);
    axum::serve(listener, app).await?;
    Ok(())
}
