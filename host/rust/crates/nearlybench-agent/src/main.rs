// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

use std::sync::Arc;

use anyhow::Result;
use clap::Parser;
use nearlybench_agent::{http_api, mcp};
use nearlybench_core::NearlyBenchClient;
use tracing::info;

#[derive(Parser)]
#[command(name = "nb-agent", about = "NearlyBench AI-Agent HTTP & MCP Server")]
struct Args {
    /// NearlyBench Pigweed RPC TCP address (QEMU UART1)
    #[arg(long, default_value = "127.0.0.1:4441")]
    rpc: String,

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
    let client = Arc::new(NearlyBenchClient::connect_tcp(&args.rpc).await?);

    if args.mcp {
        mcp::run_mcp_stdio(client).await?;
    } else {
        let app = http_api::build_router(client);
        let listener = tokio::net::TcpListener::bind(&args.http).await?;
        info!("NearlyBench AI-Agent HTTP API listening on http://{}", args.http);
        axum::serve(listener, app).await?;
    }
    Ok(())
}
