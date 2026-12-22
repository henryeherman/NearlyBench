// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

mod app;
mod worker;

use anyhow::Result;
use clap::Parser;
use nearlybench_core::NearlyBenchClient;

#[derive(Parser)]
#[command(name = "nb-app", about = "NearlyBench Desktop Instrument Workbench (egui)")]
struct Args {
    /// NearlyBench Pigweed RPC TCP address (QEMU UART1 / nb-sim mux)
    #[arg(long, default_value = "127.0.0.1:4441")]
    rpc: String,

    /// Run headless Bode sweep verification against live QEMU/hardware and exit (no GUI window)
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
            let client = NearlyBenchClient::connect_tcp(&args.rpc).await?;
            let pts = worker::run_bode_sweep(&client, 100.0, 20_000.0, 12, 4.0, |_, _, _| {})
                .await?;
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

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("NearlyBench — Open-Source USB Lab Instrument")
            .with_inner_size([1280.0, 820.0]),
        ..Default::default()
    };

    eframe::run_native(
        "NearlyBench",
        options,
        Box::new(move |cc| Ok(Box::new(app::NearlyBenchApp::new(cc, args.rpc)))),
    )
    .map_err(|e| anyhow::anyhow!("eframe error: {e}"))
}
