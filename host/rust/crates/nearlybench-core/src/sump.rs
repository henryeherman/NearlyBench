// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// SUMP (PulseView / sigrok) & Bus Pirate TCP/serial helper clients for UART2 & UART3.

use std::time::Duration;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SumpProbeResult {
    pub id: String,
    pub device_name: String,
    pub firmware_version: String,
    pub sample_memory_bytes: u32,
    pub max_sample_rate_hz: u32,
    pub num_probes: u8,
    pub protocol_version: u8,
    pub sample_preview_hex: Vec<String>,
}

/// Probes a SUMP logic analyzer endpoint (QEMU UART2 `:4442`) and performs a capture.
pub async fn sump_probe_and_capture(addr: &str, capture_samples: usize) -> Result<SumpProbeResult> {
    let mut stream = TcpStream::connect(addr)
        .await
        .with_context(|| format!("failed to connect to SUMP endpoint {addr}"))?;

    // 5x Reset (0x00) then Identify (0x02)
    stream.write_all(&[0, 0, 0, 0, 0, 0x02]).await?;
    stream.flush().await?;

    let mut id_bytes = [0u8; 4];
    tokio::time::timeout(Duration::from_secs(3), stream.read_exact(&mut id_bytes)).await??;
    let id = String::from_utf8_lossy(&id_bytes).to_string();

    // Get Metadata (0x04)
    stream.write_all(&[0x04]).await?;
    stream.flush().await?;

    let mut device_name = String::new();
    let mut firmware_version = String::new();
    let mut sample_memory_bytes = 0u32;
    let mut max_sample_rate_hz = 0u32;
    let mut num_probes = 0u8;
    let mut protocol_version = 0u8;

    loop {
        let mut tag = [0u8; 1];
        tokio::time::timeout(Duration::from_secs(3), stream.read_exact(&mut tag)).await??;
        match tag[0] {
            0x00 => break,
            0x01 | 0x02 => {
                let mut s = Vec::new();
                loop {
                    let mut b = [0u8; 1];
                    stream.read_exact(&mut b).await?;
                    if b[0] == 0 {
                        break;
                    }
                    s.push(b[0]);
                }
                let text = String::from_utf8_lossy(&s).to_string();
                if tag[0] == 0x01 {
                    device_name = text;
                } else {
                    firmware_version = text;
                }
            }
            0x21 | 0x23 => {
                let mut b = [0u8; 4];
                stream.read_exact(&mut b).await?;
                let val = u32::from_be_bytes(b);
                if tag[0] == 0x21 {
                    sample_memory_bytes = val;
                } else {
                    max_sample_rate_hz = val;
                }
            }
            0x40 => {
                let mut b = [0u8; 1];
                stream.read_exact(&mut b).await?;
                num_probes = b[0];
            }
            0x41 => {
                let mut b = [0u8; 1];
                stream.read_exact(&mut b).await?;
                protocol_version = b[0];
            }
            _ => break,
        }
    }

    // Configure read count = capture_samples (units of 4) and run (0x01)
    let count_aligned = capture_samples.clamp(4, 1024) & !3;
    let rc_arg = ((count_aligned / 4) - 1) as u16;
    let rc_cmd = [0x81, (rc_arg & 0xFF) as u8, (rc_arg >> 8) as u8, 0, 0, 0x01];
    stream.write_all(&rc_cmd).await?;
    stream.flush().await?;

    let mut samples = vec![0u8; count_aligned];
    tokio::time::timeout(Duration::from_secs(3), stream.read_exact(&mut samples)).await??;
    let preview: Vec<String> = samples
        .iter()
        .take(16)
        .map(|b| format!("0x{b:02X}"))
        .collect();

    Ok(SumpProbeResult {
        id,
        device_name,
        firmware_version,
        sample_memory_bytes,
        max_sample_rate_hz,
        num_probes,
        protocol_version,
        sample_preview_hex: preview,
    })
}

/// Sends a line to the Bus Pirate VT100 CLI TCP endpoint (QEMU UART3 `:4443`) and reads reply.
pub async fn bus_pirate_tcp_cmd(addr: &str, cmd: &str) -> Result<String> {
    let mut stream = TcpStream::connect(addr)
        .await
        .with_context(|| format!("failed to connect to Bus Pirate CLI at {addr}"))?;
    stream.write_all(format!("{cmd}\r\n").as_bytes()).await?;
    stream.flush().await?;

    let mut out = Vec::new();
    let mut chunk = [0u8; 512];
    let deadline = tokio::time::Instant::now() + Duration::from_millis(400);
    while tokio::time::Instant::now() < deadline {
        match tokio::time::timeout(Duration::from_millis(120), stream.read(&mut chunk)).await {
            Ok(Ok(0)) => break,
            Ok(Ok(n)) => {
                out.extend_from_slice(&chunk[..n]);
                if out.ends_with(b"> ") {
                    break;
                }
            }
            _ => break,
        }
    }
    Ok(String::from_utf8_lossy(&out).to_string())
}
