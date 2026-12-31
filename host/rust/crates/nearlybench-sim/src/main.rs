// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// QEMU Dual Cortex-M33 (mps2-an521) Launcher & Multi-Client Host Bridge.
//   - Launches QEMU with internal UART1 (pw_rpc) + external UART0 (console),
//     UART2 (SUMP), and UART3 (Bus Pirate).
//   - Runs a multi-client Pigweed HDLC/RPC multiplexer on `base_port + 1` (:4441)
//     so nb CLI, nb-agent --mcp, and the built-in HTTP API (:8080) can all talk
//     to the single QEMU Cortex-M33 UART1 concurrently without blocking.

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use clap::Parser;
use nearlybench_agent::http_api;
use nearlybench_core::NearlyBenchClient;
use nearlybench_proto::hdlc::{encode_ui_frame, HdlcDecoder, DEFAULT_RPC_ADDRESS};
use nearlybench_proto::pw_rpc_internal::{Packet, PacketType};
use prost::Message;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::Command;
use tokio::sync::Mutex;
use tracing::{info, warn};

#[derive(Parser)]
#[command(name = "nb-sim", about = "NearlyBench QEMU (ARM Cortex-M33 / RISC-V 32) Simulator Runner & Bridge")]
struct Args {
    /// Target QEMU architecture: "arm" (mps2-an521) or "riscv32" (virt)
    #[arg(long, default_value = "arm")]
    arch: String,

    /// Path to Zephyr zephyr.elf binary
    #[arg(long, default_value = "/workspace/firmware/build-qemu/zephyr/zephyr.elf")]
    elf: PathBuf,

    /// Base TCP port (+0 console, +1 muxed pw_rpc, +2 SUMP, +3 Bus Pirate)
    #[arg(long, default_value_t = 4440)]
    base_port: u16,

    /// HTTP API bind address (set empty "" to disable HTTP API)
    #[arg(long, default_value = "127.0.0.1:8080")]
    http_bind: String,
}

struct QemuRpcUpstream {
    stream: TcpStream,
    decoder: HdlcDecoder,
}

async fn handle_mux_client(
    mut client_stream: TcpStream,
    upstream: Arc<Mutex<QemuRpcUpstream>>,
) -> Result<()> {
    let _ = client_stream.set_nodelay(true);
    let mut client_dec = HdlcDecoder::new();
    let mut buf = [0u8; 2048];

    loop {
        let n = client_stream.read(&mut buf).await?;
        if n == 0 {
            return Ok(());
        }
        for decoded in client_dec.process_bytes(&buf[..n]) {
            let hdlc = match decoded {
                Ok(f) if f.address == DEFAULT_RPC_ADDRESS => f,
                _ => continue,
            };
            let req_pkt = match Packet::decode(hdlc.data.as_slice()) {
                Ok(p) => p,
                Err(_) => continue,
            };
            let wire = encode_ui_frame(DEFAULT_RPC_ADDRESS, &hdlc.data);

            // Serialize each RPC call/stream against QEMU's single UART1 socket
            let mut up = upstream.lock().await;
            up.stream.write_all(&wire).await?;
            up.stream.flush().await?;

            let mut up_buf = [0u8; 4096];
            let done = tokio::time::timeout(Duration::from_secs(5), async {
                loop {
                    let rn = up.stream.read(&mut up_buf).await?;
                    if rn == 0 {
                        bail!("QEMU UART1 upstream closed");
                    }
                    for resp_decoded in up.decoder.process_bytes(&up_buf[..rn]) {
                        let rf = match resp_decoded {
                            Ok(f) if f.address == DEFAULT_RPC_ADDRESS => f,
                            _ => continue,
                        };
                        let resp_wire = encode_ui_frame(DEFAULT_RPC_ADDRESS, &rf.data);
                        client_stream.write_all(&resp_wire).await?;
                        client_stream.flush().await?;

                        if let Ok(rp) = Packet::decode(rf.data.as_slice()) {
                            if rp.service_id == req_pkt.service_id
                                && rp.method_id == req_pkt.method_id
                                && (rp.r#type == PacketType::Response as i32
                                    || rp.r#type == PacketType::ServerError as i32)
                            {
                                return Ok::<(), anyhow::Error>(());
                            }
                        }
                    }
                }
            })
            .await;

            if done.is_err() {
                warn!("Upstream QEMU RPC timed out for service={:#x}", req_pkt.service_id);
            }
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt().with_env_filter("info").init();
    let args = Args::parse();

    if !args.elf.exists() {
        bail!(
            "QEMU firmware ELF not found at {}. Run `make fw-qemu` first.",
            args.elf.display()
        );
    }

    let p_console = args.base_port;
    let p_rpc_mux = args.base_port + 1;
    let p_sump = args.base_port + 2;
    let p_bp = args.base_port + 3;
    let p_rpc_qemu = args.base_port + 100; // Internal QEMU UART1 socket behind mux

    let mut child = if args.arch == "riscv32" {
        info!(
            "Launching QEMU virt (RISC-V 32): rpc_mux=:{p_rpc_mux} (uart0=:{p_rpc_qemu})"
        );
        Command::new("qemu-system-riscv32")
            .arg("-machine").arg("virt")
            .arg("-bios").arg("none")
            .arg("-m").arg("256")
            .arg("-cpu").arg("rv32")
            .arg("-nographic")
            .arg("-monitor").arg("none")
            .arg("-net").arg("none")
            .arg("-kernel").arg(&args.elf)
            .arg("-serial").arg(format!("tcp:127.0.0.1:{p_rpc_qemu},server=on,wait=off"))
            .stdin(Stdio::null())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()
            .context("failed to spawn qemu-system-riscv32")?
    } else {
        info!(
            "Launching QEMU mps2-an521 (Cortex-M33): console=:{p_console} rpc_mux=:{p_rpc_mux} sump=:{p_sump} bus_pirate=:{p_bp}"
        );
        Command::new("qemu-system-arm")
            .arg("-M").arg("mps2-an521")
            .arg("-cpu").arg("cortex-m33")
            .arg("-nographic")
            .arg("-kernel").arg(&args.elf)
            .arg("-serial").arg(format!("tcp:0.0.0.0:{p_console},server=on,wait=off"))
            .arg("-serial").arg(format!("tcp:127.0.0.1:{p_rpc_qemu},server=on,wait=off"))
            .arg("-serial").arg(format!("tcp:0.0.0.0:{p_sump},server=on,wait=off"))
            .arg("-serial").arg(format!("tcp:0.0.0.0:{p_bp},server=on,wait=off"))
            .stdin(Stdio::null())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()
            .context("failed to spawn qemu-system-arm")?
    };

    // Connect single upstream TCP socket to QEMU UART1
    let qemu_rpc_addr = format!("127.0.0.1:{p_rpc_qemu}");
    let mut up_stream = None;
    for _ in 0..40 {
        tokio::time::sleep(Duration::from_millis(150)).await;
        if let Ok(s) = TcpStream::connect(&qemu_rpc_addr).await {
            let _ = s.set_nodelay(true);
            up_stream = Some(s);
            break;
        }
    }
    let up_stream = match up_stream {
        Some(s) => s,
        None => {
            let _ = child.kill().await;
            bail!("Failed to connect to QEMU internal UART1 on {qemu_rpc_addr}");
        }
    };
    let upstream = Arc::new(Mutex::new(QemuRpcUpstream {
        stream: up_stream,
        decoder: HdlcDecoder::new(),
    }));

    // Start multi-client HDLC RPC multiplexer on 0.0.0.0:{p_rpc_mux}
    let mux_listener = TcpListener::bind(format!("0.0.0.0:{p_rpc_mux}")).await?;
    let mux_upstream = Arc::clone(&upstream);
    tokio::spawn(async move {
        loop {
            match mux_listener.accept().await {
                Ok((sock, _peer)) => {
                    let up = Arc::clone(&mux_upstream);
                    tokio::spawn(async move {
                        let _ = handle_mux_client(sock, up).await;
                    });
                }
                Err(e) => {
                    warn!("RPC mux accept error: {e}");
                    break;
                }
            }
        }
    });

    // Verify end-to-end Ping through the multiplexer
    let mux_addr = format!("127.0.0.1:{p_rpc_mux}");
    let mut client_opt = None;
    for attempt in 1..=30 {
        tokio::time::sleep(Duration::from_millis(150)).await;
        if let Ok(c) = NearlyBenchClient::connect_tcp(&mux_addr).await {
            if let Ok(pong) = c.ping(attempt).await {
                info!(
                    "QEMU Cortex-M33 firmware online! Ping seq={} uptime={}ms",
                    pong.sequence, pong.uptime_ms
                );
                client_opt = Some(c);
                break;
            }
        }
    }

    let client = match client_opt {
        Some(c) => Arc::new(c),
        None => {
            let _ = child.kill().await;
            bail!("Timed out waiting for QEMU Pigweed RPC server via mux {mux_addr}");
        }
    };

    if let Ok(info_msg) = client.get_device_info().await {
        info!(
            "Connected to {} ({}) fw={}",
            info_msg.mcu_name, info_msg.board_name, info_msg.firmware_version
        );
    }

    if !args.http_bind.is_empty() {
        let app = http_api::build_router(client);
        let listener = TcpListener::bind(&args.http_bind).await?;
        info!("AI-Agent HTTP API ready at http://{}/api/v1/tools", args.http_bind);
        tokio::select! {
            res = axum::serve(listener, app) => { res?; }
            _ = tokio::signal::ctrl_c() => {
                warn!("Shutting down QEMU simulator...");
            }
            status = child.wait() => {
                warn!("QEMU exited early: {:?}", status);
            }
        }
    } else {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                warn!("Shutting down QEMU simulator...");
            }
            status = child.wait() => {
                warn!("QEMU exited: {:?}", status);
            }
        }
    }

    let _ = child.kill().await;
    Ok(())
}
