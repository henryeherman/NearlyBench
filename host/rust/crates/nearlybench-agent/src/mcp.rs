// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Model Context Protocol (MCP) JSON-RPC 2.0 server over stdio.
// Supports two backends:
//   1. Direct hardware/QEMU Pigweed RPC (`NearlyBenchClient`)
//   2. Live `nb-app` Control RPC (`AppRpcClient`) — co-pilots the student's live GUI
//      window AND eliminates USB bus contention when human & AI share one device!

use std::sync::Arc;

use anyhow::{anyhow, Result};
use nearlybench_core::{AppRpcClient, NearlyBenchClient};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::tools::{dispatch_tool, tool_definitions};

pub enum McpBackend {
    Direct(Arc<NearlyBenchClient>),
    ViaApp(Arc<AppRpcClient>),
}

fn app_mode_tools() -> Value {
    let mut base = tool_definitions().as_array().cloned().unwrap_or_default();
    base.extend([
        json!({
            "name": "nb_app_get_state",
            "description": "Read the full live desktop GUI state (active tab, waveforms, Bode sweep, PSU telemetry, teaching banner) so the AI tutor sees what the student sees.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "nb_app_set_tab",
            "description": "Switch the active workbench tab in the student's live nb-app window.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tab": { "type": "string", "enum": ["scope","bode","awg","power_dmm","self_test","bus_pirate_bist","dap","sim_bench"] }
                },
                "required": ["tab"]
            }
        }),
        json!({
            "name": "nb_app_set_teaching_banner",
            "description": "Show (or clear) a live teaching callout banner and optional vertical frequency marker directly on the student's Scope FFT and Bode plots.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "clear": { "type": "boolean", "default": false },
                    "title": { "type": "string" },
                    "message": { "type": "string" },
                    "severity": { "type": "string", "enum": ["info","tip","warning","challenge"], "default": "info" },
                    "step_badge": { "type": "string" },
                    "plot_marker_hz": { "type": "number" },
                    "plot_marker_label": { "type": "string" }
                }
            }
        }),
        json!({
            "name": "nb_app_run_bode_sweep",
            "description": "Switch nb-app to the Bode Plotter tab and run a live logarithmic frequency sweep visible point-by-point to the student.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "f_start": { "type": "number", "default": 100.0 },
                    "f_stop": { "type": "number", "default": 20000.0 },
                    "steps": { "type": "integer", "default": 16 },
                    "vpp": { "type": "number", "default": 4.0 }
                }
            }
        }),
        json!({
            "name": "nb_app_configure_math",
            "description": "Enable/configure oscilloscope Math mode (add, subtract, subtract_rev, multiply, divide, abs_ch1, abs_diff, derivative_ch1, integral_ch1, low_pass_ch1) with scale, offset, unit, and Math FFT overlay in nb-app.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "enabled": { "type": "boolean" },
                    "op": { "type": "string", "enum": ["add","subtract","subtract_rev","multiply","divide","abs_ch1","abs_diff","derivative_ch1","integral_ch1","low_pass_ch1"] },
                    "scale": { "type": "number", "default": 1.0 },
                    "offset": { "type": "number", "default": 0.0 },
                    "show_in_fft": { "type": "boolean", "default": true },
                    "custom_unit": { "type": "string" },
                    "reset_stats": { "type": "boolean", "default": false }
                }
            }
        }),
        json!({
            "name": "nb_app_reset_scope_stats",
            "description": "Reset multi-frame rolling oscilloscope statistics (Min/Max/Mean/StdDev) for CH1, CH2, and Math.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "nb_app_list_self_test_steps",
            "description": "Return all Self-Test (BIST) and Self-Calibration steps with live measured hardware values, signal paths, and engineering explanations so the AI tutor can guide the student step-by-step.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "nb_app_inspect_self_test_step",
            "description": "Highlight a specific Self-Test (kind='bist') or Self-Calibration (kind='cal') step live in the student's Self-Test & Cal tab, optionally showing a custom AI teaching banner, and return the step's live measurement and lesson context.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "kind": { "type": "string", "enum": ["bist", "cal"], "default": "bist" },
                    "step": { "description": "1-based step number (e.g. 1..8 for bist, 1..4 for cal) or key name (e.g. 'awg_ac_loopback_ok', 'vrefint', 'ch1_fit', 'ch2_fit', 'crc32')" },
                    "switch_tab": { "type": "boolean", "default": true },
                    "teach_mode": { "type": "boolean", "default": true },
                    "explanation": { "type": "string", "description": "Optional custom AI tutor explanation shown live in the Teaching Banner above the highlighted step" }
                },
                "required": ["step"]
            }
        }),
    ]);
    Value::Array(base)
}

async fn dispatch_via_app(app: &AppRpcClient, name: &str, args: &Value) -> Result<Value> {
    match name {
        "nb_app_get_state" => app.call("app.get_state", json!({})).await,
        "nb_app_set_tab" => app.call("app.set_tab", args.clone()).await,
        "nb_app_set_teaching_banner" => app.call("app.set_teaching_banner", args.clone()).await,
        "nb_app_run_bode_sweep" => app.call("app.run_bode_sweep", args.clone()).await,
        "nb_app_configure_math" => app.call("app.configure_math", args.clone()).await,
        "nb_app_reset_scope_stats" => app.call("app.reset_scope_stats", json!({})).await,
        "nb_app_list_self_test_steps" => app.call("app.list_self_test_steps", json!({})).await,
        "nb_app_inspect_self_test_step" => {
            app.call("app.inspect_self_test_step", args.clone()).await
        }
        "nb_get_device_info" => {
            let st = app.call("app.get_state", json!({})).await?;
            Ok(st.get("device_info").cloned().unwrap_or(st))
        }
        "nb_configure_awg" => app.call("app.set_awg", args.clone()).await,
        "nb_capture_scope" => {
            if args.get("sample_rate_hz").is_some() || args.get("num_samples").is_some() {
                let _ = app
                    .call(
                        "app.configure_scope",
                        json!({
                            "sample_rate_hz": args.get("sample_rate_hz").and_then(|v| v.as_u64()).unwrap_or(100000),
                            "record_length": args.get("num_samples").and_then(|v| v.as_u64()).unwrap_or(256),
                        }),
                    )
                    .await;
            }
            app.call("app.capture_scope", json!({})).await
        }
        "nb_set_power_rails" => app.call("app.set_psu", args.clone()).await,
        "nb_get_power_telemetry" => {
            let st = app.call("app.get_state", json!({})).await?;
            Ok(st.get("psu_telemetry").cloned().unwrap_or(st))
        }
        "nb_measure_dmm" => app.call("app.set_dmm", args.clone()).await,
        "nb_run_bist" => app.call("app.run_bist", json!({ "switch_tab": true })).await,
        "nb_run_self_calibration" => app.call("app.run_self_cal", json!({})).await,
        "nb_bus_pirate" => app.call("app.bus_pirate", args.clone()).await,
        "nb_dap_configure" => app.call("app.dap_configure", args.clone()).await,
        "nb_dap_probe" => app.call("app.dap_probe", json!({})).await,
        "nb_dap_reset" => app.call("app.dap_reset", args.clone()).await,
        "nb_sim_configure_dut" => app.call("app.sim_configure_dut", args.clone()).await,
        "nb_sim_inject_fault" => app.call("app.sim_inject_fault", args.clone()).await,
        _ => Err(anyhow!("unknown tool '{name}'")),
    }
}

pub async fn run_mcp_stdio(client: Arc<NearlyBenchClient>) -> Result<()> {
    run_mcp_with_backend(McpBackend::Direct(client)).await
}

pub async fn run_mcp_with_backend(backend: McpBackend) -> Result<()> {
    let stdin = BufReader::new(tokio::io::stdin());
    let mut lines = stdin.lines();
    let mut stdout = tokio::io::stdout();

    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                let err = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("Parse error: {e}") }
                });
                stdout.write_all(format!("{err}\n").as_bytes()).await?;
                stdout.flush().await?;
                continue;
            }
        };

        let id = req.get("id").cloned().unwrap_or(Value::Null);
        let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

        if req.get("id").is_none() {
            continue;
        }

        let response = match method {
            "initialize" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": {} },
                    "serverInfo": {
                        "name": "nearlybench-mcp",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }
            }),
            "tools/list" => {
                let tools = match &backend {
                    McpBackend::Direct(_) => tool_definitions(),
                    McpBackend::ViaApp(_) => app_mode_tools(),
                };
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": { "tools": tools }
                })
            }
            "tools/call" => {
                let tool_name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let tool_args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                let res = match &backend {
                    McpBackend::Direct(c) => dispatch_tool(c, tool_name, &tool_args).await,
                    McpBackend::ViaApp(app) => dispatch_via_app(app, tool_name, &tool_args).await,
                };
                match res {
                    Ok(val) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": serde_json::to_string_pretty(&val)? }]
                        }
                    }),
                    Err(e) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "isError": true,
                            "content": [{ "type": "text", "text": format!("{e:#}") }]
                        }
                    }),
                }
            }
            _ => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("Method not found: {method}") }
            }),
        };

        stdout.write_all(format!("{response}\n").as_bytes()).await?;
        stdout.flush().await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn tool_schemas_are_unique_and_well_formed() {
        let direct = tool_definitions();
        let arr = direct.as_array().expect("tool_definitions must be an array");
        assert!(arr.len() >= 10);
        let mut names = HashSet::new();
        for t in arr {
            let name = t["name"].as_str().expect("tool name");
            assert!(!name.is_empty());
            assert!(t["description"].as_str().map(|s| !s.is_empty()).unwrap_or(false));
            assert_eq!(t["inputSchema"]["type"].as_str(), Some("object"));
            assert!(names.insert(name.to_string()), "duplicate tool {name}");
        }

        let app_tools = app_mode_tools();
        let app_arr = app_tools.as_array().expect("app_mode_tools must be an array");
        assert_eq!(app_arr.len(), arr.len() + 8);
        let mut app_names = HashSet::new();
        for t in app_arr {
            let name = t["name"].as_str().unwrap();
            assert!(app_names.insert(name.to_string()), "duplicate app tool {name}");
        }
        assert!(app_names.contains("nb_app_get_state"));
        assert!(app_names.contains("nb_app_set_teaching_banner"));
        assert!(app_names.contains("nb_app_configure_math"));
        assert!(app_names.contains("nb_app_reset_scope_stats"));
        assert!(app_names.contains("nb_app_list_self_test_steps"));
        assert!(app_names.contains("nb_app_inspect_self_test_step"));
    }

    #[tokio::test]
    async fn dispatch_via_app_routes_rpc_and_rejects_unknown_tools() {
        use axum::{routing::post, Json, Router};

        let mock = Router::new().route(
            "/rpc",
            post(|Json(req): Json<Value>| async move {
                let method = req["method"].as_str().unwrap_or("");
                Json(json!({
                    "jsonrpc": "2.0",
                    "id": req["id"],
                    "result": { "echo_method": method, "echo_params": req["params"] }
                }))
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, mock).await;
        });

        let client = AppRpcClient::new(&format!("http://{addr}"));
        let res = dispatch_via_app(&client, "nb_app_set_tab", &json!({ "tab": "bode" }))
            .await
            .unwrap();
        assert_eq!(res["echo_method"], "app.set_tab");
        assert_eq!(res["echo_params"]["tab"], "bode");

        let step_res = dispatch_via_app(
            &client,
            "nb_app_inspect_self_test_step",
            &json!({ "kind": "cal", "step": "ch1_fit" }),
        )
        .await
        .unwrap();
        assert_eq!(step_res["echo_method"], "app.inspect_self_test_step");
        assert_eq!(step_res["echo_params"]["kind"], "cal");

        let err = dispatch_via_app(&client, "nb_nonexistent_tool", &json!({}))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("unknown tool"));
    }
}
