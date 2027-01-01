// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

mod app;
mod control_rpc;
mod self_test_guide;
mod state;
mod worker;

use std::sync::mpsc;

use anyhow::Result;
use clap::Parser;
use nearlybench_core::NearlyBenchClient;
use state::{LiveAppSnapshot, SharedState};

#[derive(Parser)]
#[command(
    name = "nb-app",
    about = "NearlyBench Desktop Instrument Workbench (egui) with Live Control RPC Server"
)]
struct Args {
    /// NearlyBench Pigweed RPC target: TCP `host:port` (QEMU/nb-sim) or `usb` / `usb://SERIAL` (MCX N947 HW)
    #[arg(long, default_value = "127.0.0.1:4441")]
    rpc: String,

    /// Bind address for the embedded nb-app Live Control JSON-RPC 2.0 / REST / SSE server
    /// (set empty "" to disable remote scripting/AI-tutor control)
    #[arg(long, default_value = "127.0.0.1:8090")]
    control_http: String,

    /// Run headless without opening a GUI window (serves the Live Control RPC server + worker;
    /// useful for CI, remote classrooms, and automated E2E verification)
    #[arg(long)]
    headless: bool,

    /// Run a one-shot headless Bode sweep against the device and exit
    #[arg(long)]
    bode_smoke: bool,
}

fn main() -> Result<()> {
    tracing_subscriber::fmt().with_env_filter("info").init();
    let args = Args::parse();

    if args.bode_smoke {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        return rt.block_on(async move {
            let client = NearlyBenchClient::connect(&args.rpc).await?;
            let pts =
                worker::run_bode_sweep(&client, 100.0, 20_000.0, 12, 4.0, |_, _, _| {}).await?;
            let fc = worker::estimate_cutoff_3db_hz(&pts);
            let out = serde_json::json!({
                "points": pts.len(),
                "estimated_fc_hz": fc,
                "first": pts.first(),
                "last": pts.last(),
            });
            println!("{}", serde_json::to_string_pretty(&out)?);
            Ok(())
        });
    }

    if args.headless {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?;
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let shared = SharedState::new(LiveAppSnapshot::initial(args.rpc.clone()));
        return rt.block_on(async move {
            tokio::select! {
                _ = worker::run_worker_async(
                    args.rpc,
                    args.control_http,
                    shared,
                    cmd_tx,
                    cmd_rx,
                    None,
                    None,
                ) => {},
                _ = tokio::signal::ctrl_c() => {},
            }
            Ok(())
        });
    }

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("NearlyBench — Open-Source USB Lab Instrument")
            .with_inner_size([1320.0, 860.0]),
        ..Default::default()
    };

    eframe::run_native(
        "NearlyBench",
        options,
        Box::new(move |cc| {
            Ok(Box::new(app::NearlyBenchApp::new(
                cc,
                args.rpc,
                args.control_http,
            )))
        }),
    )
    .map_err(|e| anyhow::anyhow!("eframe error: {e}"))
}
