// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Lightweight JSON-RPC 2.0 client for controlling a live `nb-app` instance.
// Allows CLI scripts, teaching utilities, and AI agents (via MCP) to share the
// single hardware/USB connection owned by `nb-app` with zero bus contention.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

pub struct AppRpcClient {
    host_port: String,
    path: String,
    next_id: AtomicU64,
    timeout: Duration,
}

impl AppRpcClient {
    /// Creates a client targeting `nb-app`'s control server (e.g. `"http://127.0.0.1:8090"` or `"127.0.0.1:8090"`).
    pub fn new(url: &str) -> Self {
        let stripped = url
            .trim()
            .strip_prefix("http://")
            .unwrap_or_else(|| url.trim());
        let (host_port, path) = match stripped.find('/') {
            Some(idx) => {
                let p = &stripped[idx..];
                let p = if p == "/" { "/rpc" } else { p };
                (stripped[..idx].to_string(), p.to_string())
            }
            None => (stripped.to_string(), "/rpc".to_string()),
        };
        Self {
            host_port,
            path,
            next_id: AtomicU64::new(1),
            timeout: Duration::from_secs(35),
        }
    }

    /// Invokes any JSON-RPC 2.0 method on `nb-app` (e.g. `"app.get_state"`, `"app.set_awg"`).
    pub async fn call(&self, method: &str, params: Value) -> Result<Value> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let body = serde_json::to_vec(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        }))?;

        let raw_resp = tokio::time::timeout(self.timeout, async {
            let mut stream = TcpStream::connect(&self.host_port)
                .await
                .with_context(|| format!("failed to connect to nb-app control RPC at {}", self.host_port))?;
            let req = format!(
                "POST {} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                self.path,
                self.host_port,
                body.len()
            );
            stream.write_all(req.as_bytes()).await?;
            stream.write_all(&body).await?;
            stream.flush().await?;

            let mut buf = Vec::new();
            stream.read_to_end(&mut buf).await?;
            Ok::<Vec<u8>, anyhow::Error>(buf)
        })
        .await
        .map_err(|_| anyhow!("nb-app RPC timeout calling {method}"))??;

        let sep = raw_resp
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .ok_or_else(|| anyhow!("malformed HTTP response from nb-app"))?;
        let resp_body = &raw_resp[sep + 4..];
        let v: Value = serde_json::from_slice(resp_body)
            .with_context(|| format!("invalid JSON response from nb-app: {}", String::from_utf8_lossy(resp_body)))?;

        if let Some(err) = v.get("error") {
            let msg = err
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("unknown RPC error");
            bail!("nb-app RPC error on {method}: {msg}");
        }
        Ok(v.get("result").cloned().unwrap_or(Value::Null))
    }
}
