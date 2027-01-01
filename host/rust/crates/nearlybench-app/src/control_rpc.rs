// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Embedded Live Control RPC Server inside nb-app:
//   - POST /rpc           -> JSON-RPC 2.0 (full app + instrument + teaching control)
//   - GET  /api/v1/health -> health check
//   - GET  /api/v1/state  -> current LiveAppSnapshot JSON
//   - GET  /api/v1/methods-> self-describing JSON-RPC method catalog
//   - GET  /api/v1/events -> Server-Sent Events (SSE) live state stream

use std::convert::Infallible;
use std::sync::mpsc::Sender;
use std::time::Duration;

use anyhow::{anyhow, Result};
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use nearlybench_core::analysis::{MathConfig, MathOperation};
use nearlybench_core::{sim_v1, v1};
use serde_json::{json, Value};
use tokio::sync::oneshot;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;

use crate::state::{ActiveTab, SharedState, TeachingBanner};
use crate::worker::AppCommand;

#[derive(Clone)]
pub struct ControlCtx {
    pub shared: SharedState,
    pub cmd_tx: Sender<AppCommand>,
}

pub fn method_catalog() -> Value {
    json!([
        {
            "name": "app.get_state",
            "description": "Return the full live GUI & instrument state snapshot (what the human currently sees).",
            "params": {}
        },
        {
            "name": "app.set_tab",
            "description": "Switch the active workbench tab in the live nb-app window.",
            "params": { "tab": "scope | bode | awg | power_dmm | self_test | bus_pirate_bist | dap | sim_bench" }
        },
        {
            "name": "app.set_running",
            "description": "Start or pause live oscilloscope acquisition and optionally toggle FFT visibility.",
            "params": { "running": "bool", "show_fft": "optional bool" }
        },
        {
            "name": "app.configure_scope",
            "description": "Configure oscilloscope sample rate, record length, internal loopback, channel enables, and AC/DC coupling.",
            "params": {
                "sample_rate_hz": "u32",
                "record_length": "u32 (16..512)",
                "internal_loopback": "optional bool (route AWG1/2 -> Scope CH1/2 internally)",
                "ch1_enabled": "optional bool",
                "ch2_enabled": "optional bool",
                "ch1_ac": "optional bool",
                "ch2_ac": "optional bool"
            }
        },
        {
            "name": "app.capture_scope",
            "description": "Capture a fresh 2-channel scope frame, update the GUI plot, and return stats + FFT peaks (plus optional voltage arrays).",
            "params": { "include_samples": "optional bool (include ch1_volts & ch2_volts arrays)" }
        },
        {
            "name": "app.set_awg",
            "description": "Configure AWG1 (ch 0) or AWG2 (ch 1) and live-update the GUI AWG sliders.",
            "params": {
                "channel": "0 or 1",
                "enabled": "bool",
                "waveform": "dc | sine | square | triangle | ramp | noise | morse",
                "frequency_hz": "f32",
                "amplitude_vpp": "f32",
                "offset_v": "f32",
                "duty_cycle": "f32"
            }
        },
        {
            "name": "app.set_psu",
            "description": "Control V+, V-, V_PWR rails or clear foldback breaker faults, live-updating Power & DMM UI.",
            "params": {
                "v_plus_enabled": "optional bool",
                "v_plus_v": "optional f32",
                "v_plus_limit_ma": "optional f32",
                "v_minus_enabled": "optional bool",
                "v_minus_v": "optional f32",
                "v_minus_limit_ma": "optional f32",
                "v_pwr_enabled": "optional bool",
                "v_pwr_v": "optional f32",
                "v_pwr_limit_ma": "optional f32",
                "clear_faults": "optional bool"
            }
        },
        {
            "name": "app.set_dmm",
            "description": "Switch DMM mode (volts_dc, volts_ac, ohms, diode, continuity) and take a reading.",
            "params": { "mode": "string" }
        },
        {
            "name": "app.run_bode_sweep",
            "description": "Switch to Bode Plotter (optional) and run a live logarithmic Bode sweep visible point-by-point in the GUI.",
            "params": {
                "f_start": "f64 (default 100)",
                "f_stop": "f64 (default 20000)",
                "steps": "usize (default 16)",
                "vpp": "f32 (default 4.0)",
                "switch_tab": "optional bool (default true)"
            }
        },
        {
            "name": "app.run_bist",
            "description": "Run Section 9 Built-In Self-Test and update the GUI BIST grid.",
            "params": { "switch_tab": "optional bool" }
        },
        {
            "name": "app.run_self_cal",
            "description": "Run Self-Calibration and update the GUI calibration panel.",
            "params": {}
        },
        {
            "name": "app.bus_pirate",
            "description": "Execute a Bus Pirate command and append output live to the GUI terminal.",
            "params": { "command": "string" }
        },
        {
            "name": "app.sim_configure_dut",
            "description": "Configure the QEMU virtual circuit DUT (rc_lowpass, rlc_resonator, loopback, morse_ir, diode_clipper, resistor_load).",
            "params": {
                "dut": "string",
                "r_ohms": "optional f32",
                "c_farads": "optional f32",
                "l_henries": "optional f32",
                "usb_pd_wattage_w": "optional u32",
                "morse_text": "optional string"
            }
        },
        {
            "name": "app.sim_inject_fault",
            "description": "Inject or clear classroom faults in the QEMU simulator.",
            "params": {
                "short_v_plus": "optional bool",
                "short_v_minus": "optional bool",
                "short_v_pwr": "optional bool",
                "dmm_overvoltage": "optional bool",
                "dio_damaged_ptc": "optional bool"
            }
        },
        {
            "name": "app.dap_configure",
            "description": "Enable/disable CMSIS-DAP v2 SWD probe mode on DIO0-2 (with VREF and SWD clock).",
            "params": {
                "enabled": "bool",
                "swd_clock_hz": "optional u32 (default 1000000)",
                "vref": "optional 1.8 | 3.3 | 5.0",
                "target_uart_bridge": "optional bool (default true)",
                "switch_tab": "optional bool"
            }
        },
        {
            "name": "app.dap_probe",
            "description": "Probe the connected SWD target MCU and return DPIDR, core/flash/SRAM info.",
            "params": {}
        },
        {
            "name": "app.dap_reset",
            "description": "Reset, halt, or hold the connected SWD target MCU in nRESET.",
            "params": { "hold_in_reset": "optional bool", "halt_after_reset": "optional bool" }
        },
        {
            "name": "app.dap_flash",
            "description": "Flash & CRC-32 verify a hex-encoded chunk (up to 256 B) to the connected SWD target.",
            "params": { "address": "u32", "data_hex": "string", "erase_first": "optional bool", "verify": "optional bool" }
        },
        {
            "name": "app.fw_info",
            "description": "Query MCUboot active/staged firmware versions, 8 MB W25Q64 QSPI presence, and MSC status.",
            "params": {}
        },
        {
            "name": "app.fw_update",
            "description": "Stream a signed firmware image over existing WebUSB pw_rpc into Bank 1 slot1 or W25Q64 QSPI.",
            "params": {
                "data_hex": "hex-encoded firmware bytes",
                "target_version": "optional string",
                "target": "optional slot1 | qspi (default slot1)",
                "reboot_immediately": "optional bool (default true)",
                "test_upgrade": "optional bool (default true)"
            }
        },
        {
            "name": "app.fw_confirm",
            "description": "Confirm the currently booted MCUboot image (disarms automatic rollback).",
            "params": {}
        },
        {
            "name": "app.fw_msc",
            "description": "Toggle standalone USB Mass Storage (MSC) staging drive on the 8 MB W25Q64 QSPI flash.",
            "params": { "enable": "bool", "mount_readonly": "optional bool" }
        },
        {
            "name": "app.configure_math",
            "description": "Enable/disable oscilloscope Math mode (add, subtract, subtract_rev, multiply, divide, abs_ch1, abs_diff, derivative_ch1, integral_ch1, low_pass_ch1), scale/offset/unit, and Math FFT overlay.",
            "params": {
                "enabled": "optional bool (defaults to true when op is provided)",
                "op": "optional string (add | subtract | subtract_rev | multiply | divide | abs_ch1 | abs_diff | derivative_ch1 | integral_ch1 | low_pass_ch1)",
                "scale": "optional f64 (default 1.0, e.g. 1/R_shunt for power/current)",
                "offset": "optional f64 (default 0.0)",
                "show_in_fft": "optional bool (default true)",
                "custom_unit": "optional string (e.g. 'W' or 'mA')",
                "reset_stats": "optional bool (default false)"
            }
        },
        {
            "name": "app.reset_scope_stats",
            "description": "Reset multi-frame rolling oscilloscope statistics (Min/Max/Mean/StdDev) for CH1, CH2, and Math.",
            "params": {}
        },
        {
            "name": "app.set_teaching_banner",
            "description": "Display (or clear when clear=true) a live guided teaching callout banner and optional frequency marker on plots.",
            "params": {
                "clear": "optional bool",
                "title": "string",
                "message": "string",
                "severity": "info | tip | warning | challenge",
                "step_badge": "optional string (e.g. 'Step 2/5')",
                "plot_marker_hz": "optional f64",
                "plot_marker_label": "optional string"
            }
        },
        {
            "name": "app.list_self_test_steps",
            "description": "Return all Self-Test (BIST) and Self-Calibration steps with live hardware measurements, signal paths, and engineering explanations for AI-guided walkthroughs.",
            "params": {}
        },
        {
            "name": "app.inspect_self_test_step",
            "description": "Focus a specific Self-Test ('bist') or Self-Calibration ('cal') step live in nb-app, optionally showing a tailored AI teaching banner, and return its live measurement and curriculum metadata.",
            "params": {
                "kind": "bist | cal (default bist)",
                "step": "1-based step number or key (e.g. 1..8, 'awg_ac_loopback_ok', 'vrefint', 'ch1_fit', 'ch2_fit', 'crc32')",
                "switch_tab": "optional bool (default true)",
                "teach_mode": "optional bool (default true)",
                "explanation": "optional string (live Teaching Banner message shown above the highlighted step)"
            }
        }
    ])
}

async fn send_and_wait(
    cmd_tx: &Sender<AppCommand>,
    make_cmd: impl FnOnce(oneshot::Sender<Result<Value>>) -> AppCommand,
    timeout_secs: u64,
) -> Result<Value> {
    let (reply_tx, reply_rx) = oneshot::channel();
    cmd_tx
        .send(make_cmd(reply_tx))
        .map_err(|_| anyhow!("nb-app worker channel closed"))?;
    tokio::time::timeout(Duration::from_secs(timeout_secs), reply_rx)
        .await
        .map_err(|_| anyhow!("nb-app RPC timed out"))??
}

async fn dispatch_jsonrpc(ctx: &ControlCtx, method: &str, params: &Value) -> Result<Value> {
    match method {
        "app.list_methods" => Ok(method_catalog()),
        "app.get_state" => Ok(serde_json::to_value(ctx.shared.snapshot())?),

        "app.set_tab" => {
            let tab_str = params
                .get("tab")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing 'tab' parameter"))?;
            let tab = ActiveTab::from_str_name(tab_str)
                .ok_or_else(|| anyhow!("unknown tab '{tab_str}'"))?;
            send_and_wait(&ctx.cmd_tx, |tx| AppCommand::SetTab { tab, reply: Some(tx) }, 5).await
        }

        "app.set_running" => {
            let running = params
                .get("running")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let show_fft = params.get("show_fft").and_then(|v| v.as_bool());
            send_and_wait(
                &ctx.cmd_tx,
                |tx| AppCommand::SetRunningRemote {
                    running,
                    show_fft,
                    reply: Some(tx),
                },
                5,
            )
            .await
        }

        "app.configure_scope" => {
            let snap = ctx.shared.snapshot();
            let rate = params
                .get("sample_rate_hz")
                .and_then(|v| v.as_u64())
                .map(|v| v as u32)
                .unwrap_or(snap.scope_rate_hz);
            let len = params
                .get("record_length")
                .and_then(|v| v.as_u64())
                .map(|v| v as u32)
                .unwrap_or(snap.scope_samples);
            let ch1_en = params
                .get("ch1_enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(snap.ch1_enabled);
            let ch2_en = params
                .get("ch2_enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(snap.ch2_enabled);
            let ch1_ac = params
                .get("ch1_ac")
                .and_then(|v| v.as_bool())
                .unwrap_or(snap.ch1_ac);
            let ch2_ac = params
                .get("ch2_ac")
                .and_then(|v| v.as_bool())
                .unwrap_or(snap.ch2_ac);
            let loopback = params
                .get("internal_loopback")
                .and_then(|v| v.as_bool())
                .unwrap_or(snap.scope_loopback);
            let trig_mode_str = params
                .get("trigger_mode")
                .and_then(|v| v.as_str())
                .unwrap_or(&snap.trigger_mode);
            let trig_mode = match trig_mode_str.to_ascii_lowercase().as_str() {
                "normal" => v1::TriggerMode::TriggerNormal,
                "single" => v1::TriggerMode::TriggerSingle,
                _ => v1::TriggerMode::TriggerAuto,
            };
            let trig_edge_str = params
                .get("trigger_edge")
                .and_then(|v| v.as_str())
                .unwrap_or(&snap.trigger_edge);
            let trig_edge = match trig_edge_str.to_ascii_lowercase().as_str() {
                "falling" | "fall" => v1::TriggerEdge::TriggerFalling,
                "either" | "both" => v1::TriggerEdge::TriggerEither,
                _ => v1::TriggerEdge::TriggerRising,
            };
            let trig_src = params
                .get("trigger_source")
                .and_then(|v| v.as_u64())
                .map(|v| (v as u32).min(1))
                .unwrap_or(snap.trigger_source);
            let trig_level = params
                .get("trigger_level_v")
                .and_then(|v| v.as_f64())
                .map(|v| v as f32)
                .unwrap_or(snap.trigger_level_v);
            let pre_trig_pct = params
                .get("pre_trigger_percent")
                .and_then(|v| v.as_f64())
                .map(|v| v as f32)
                .unwrap_or(snap.pre_trigger_percent);
            let holdoff_ms = params
                .get("holdoff_ms")
                .and_then(|v| v.as_f64())
                .map(|v| v as f32)
                .unwrap_or(snap.trigger_holdoff_ms);
            let hyst_v = params
                .get("hysteresis_v")
                .and_then(|v| v.as_f64())
                .map(|v| v as f32)
                .unwrap_or(0.0);

            let cfg = v1::ScopeConfig {
                sample_rate_hz: rate,
                record_length: len,
                mode: v1::AcquisitionMode::AcqModeBurst as i32,
                ch1: Some(v1::ScopeChannelConfig {
                    enabled: ch1_en,
                    coupling: if ch1_ac {
                        v1::Coupling::Ac as i32
                    } else {
                        v1::Coupling::Dc as i32
                    },
                    vertical_scale_v_per_div: 1.0,
                    ..Default::default()
                }),
                ch2: Some(v1::ScopeChannelConfig {
                    enabled: ch2_en,
                    coupling: if ch2_ac {
                        v1::Coupling::Ac as i32
                    } else {
                        v1::Coupling::Dc as i32
                    },
                    vertical_scale_v_per_div: 1.0,
                    ..Default::default()
                }),
                trigger: Some(v1::TriggerSettings {
                    source_channel: trig_src,
                    edge: trig_edge as i32,
                    mode: trig_mode as i32,
                    level_v: trig_level,
                    holdoff_s: holdoff_ms.max(0.0) * 1e-3,
                    pre_trigger_percent: pre_trig_pct,
                    hysteresis_v: hyst_v,
                }),
                internal_loopback: loopback,
            };
            send_and_wait(
                &ctx.cmd_tx,
                |tx| AppCommand::ConfigureScope {
                    cfg,
                    reply: Some(tx),
                },
                5,
            )
            .await
        }

        "app.capture_scope" => {
            let include_samples = params
                .get("include_samples")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            send_and_wait(
                &ctx.cmd_tx,
                |tx| AppCommand::SingleCapture {
                    include_samples,
                    reply: Some(tx),
                },
                5,
            )
            .await
        }

        "app.configure_math" => {
            let snap = ctx.shared.snapshot();
            let mut cfg: MathConfig = snap.math;
            let mut op_changed = false;
            if let Some(op_str) = params.get("op").and_then(|v| v.as_str()) {
                let new_op = MathOperation::from_str_name(op_str)
                    .ok_or_else(|| anyhow!("unknown math op '{op_str}'"))?;
                op_changed = new_op != cfg.op;
                cfg.op = new_op;
                if params.get("enabled").is_none() {
                    cfg.enabled = true;
                }
            }
            if let Some(en) = params.get("enabled").and_then(|v| v.as_bool()) {
                cfg.enabled = en;
            }
            if let Some(sc) = params.get("scale").and_then(|v| v.as_f64()) {
                cfg.scale = sc;
            }
            if let Some(off) = params.get("offset").and_then(|v| v.as_f64()) {
                cfg.offset = off;
            }
            if let Some(fft) = params.get("show_in_fft").and_then(|v| v.as_bool()) {
                cfg.show_in_fft = fft;
            }
            if let Some(u) = params.get("custom_unit") {
                cfg.custom_unit = u
                    .as_str()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            } else if op_changed {
                cfg.custom_unit = None;
            }
            let reset_stats = params
                .get("reset_stats")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            send_and_wait(
                &ctx.cmd_tx,
                |tx| AppCommand::ConfigureMath {
                    cfg,
                    reset_stats,
                    reply: Some(tx),
                },
                5,
            )
            .await
        }

        "app.reset_scope_stats" => {
            send_and_wait(&ctx.cmd_tx, |tx| AppCommand::ResetScopeStats { reply: Some(tx) }, 5)
                .await
        }

        "app.set_awg" => {
            let ch = params.get("channel").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let wave = match params
                .get("waveform")
                .and_then(|v| v.as_str())
                .unwrap_or("sine")
            {
                "dc" => v1::WaveformType::WaveformDc,
                "sine" => v1::WaveformType::WaveformSine,
                "square" => v1::WaveformType::WaveformSquare,
                "triangle" => v1::WaveformType::WaveformTriangle,
                "ramp" => v1::WaveformType::WaveformRamp,
                "noise" => v1::WaveformType::WaveformNoise,
                "arbitrary" => v1::WaveformType::WaveformArbitrary,
                "morse" => v1::WaveformType::WaveformMorse,
                other => return Err(anyhow!("unknown waveform '{other}'")),
            };
            let cfg = v1::AwgChannelConfig {
                channel: ch,
                enabled: params.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true),
                waveform: wave as i32,
                frequency_hz: params
                    .get("frequency_hz")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1000.0) as f32,
                amplitude_vpp: params
                    .get("amplitude_vpp")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(2.0) as f32,
                offset_v: params
                    .get("offset_v")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0) as f32,
                phase_deg: params
                    .get("phase_deg")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0) as f32,
                duty_cycle: params
                    .get("duty_cycle")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.5) as f32,
            };
            send_and_wait(
                &ctx.cmd_tx,
                |tx| AppCommand::SetAwg {
                    cfg,
                    reply: Some(tx),
                },
                5,
            )
            .await
        }

        "app.set_psu" => {
            let v_plus = if params.get("v_plus_enabled").is_some() || params.get("v_plus_v").is_some() {
                Some(v1::RailTarget {
                    enabled: params.get("v_plus_enabled").and_then(|v| v.as_bool()).unwrap_or(true),
                    voltage_v: params.get("v_plus_v").and_then(|v| v.as_f64()).unwrap_or(5.0) as f32,
                    current_limit_ma: params.get("v_plus_limit_ma").and_then(|v| v.as_f64()).unwrap_or(300.0) as f32,
                })
            } else {
                None
            };
            let v_minus = if params.get("v_minus_enabled").is_some() || params.get("v_minus_v").is_some() {
                Some(v1::RailTarget {
                    enabled: params.get("v_minus_enabled").and_then(|v| v.as_bool()).unwrap_or(true),
                    voltage_v: params.get("v_minus_v").and_then(|v| v.as_f64()).unwrap_or(-5.0) as f32,
                    current_limit_ma: params.get("v_minus_limit_ma").and_then(|v| v.as_f64()).unwrap_or(300.0) as f32,
                })
            } else {
                None
            };
            let v_pwr = if params.get("v_pwr_enabled").is_some() || params.get("v_pwr_v").is_some() {
                Some(v1::RailTarget {
                    enabled: params.get("v_pwr_enabled").and_then(|v| v.as_bool()).unwrap_or(true),
                    voltage_v: params.get("v_pwr_v").and_then(|v| v.as_f64()).unwrap_or(12.0) as f32,
                    current_limit_ma: params.get("v_pwr_limit_ma").and_then(|v| v.as_f64()).unwrap_or(2000.0) as f32,
                })
            } else {
                None
            };
            let sp = v1::RailSetpoints {
                v_plus,
                v_minus,
                v_pwr,
                clear_faults: params
                    .get("clear_faults")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
            };
            send_and_wait(
                &ctx.cmd_tx,
                |tx| AppCommand::SetPsu {
                    sp,
                    reply: Some(tx),
                },
                5,
            )
            .await
        }

        "app.set_dmm" => {
            let mode = match params
                .get("mode")
                .and_then(|v| v.as_str())
                .unwrap_or("volts_dc")
            {
                "volts_dc" => v1::DmmMode::DmmVoltsDc,
                "volts_ac" => v1::DmmMode::DmmVoltsAc,
                "ohms" => v1::DmmMode::DmmOhms,
                "diode" => v1::DmmMode::DmmDiode,
                "continuity" => v1::DmmMode::DmmContinuity,
                other => return Err(anyhow!("unknown DMM mode '{other}'")),
            };
            send_and_wait(
                &ctx.cmd_tx,
                |tx| AppCommand::SetDmmMode {
                    mode,
                    reply: Some(tx),
                },
                5,
            )
            .await
        }

        "app.run_bode_sweep" => {
            let f_start = params.get("f_start").and_then(|v| v.as_f64()).unwrap_or(100.0);
            let f_stop = params.get("f_stop").and_then(|v| v.as_f64()).unwrap_or(20_000.0);
            let steps = params.get("steps").and_then(|v| v.as_u64()).unwrap_or(16) as usize;
            let vpp = params.get("vpp").and_then(|v| v.as_f64()).unwrap_or(4.0) as f32;
            if params
                .get("switch_tab")
                .and_then(|v| v.as_bool())
                .unwrap_or(true)
            {
                let _ = send_and_wait(
                    &ctx.cmd_tx,
                    |tx| AppCommand::SetTab {
                        tab: ActiveTab::Bode,
                        reply: Some(tx),
                    },
                    5,
                )
                .await;
            }
            send_and_wait(
                &ctx.cmd_tx,
                |tx| AppCommand::RunBodeSweep {
                    f_start,
                    f_stop,
                    steps,
                    vpp,
                    reply: Some(tx),
                },
                30,
            )
            .await
        }

        "app.run_bist" => {
            if params
                .get("switch_tab")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
            {
                let _ = send_and_wait(
                    &ctx.cmd_tx,
                    |tx| AppCommand::SetTab {
                        tab: ActiveTab::SelfTest,
                        reply: Some(tx),
                    },
                    5,
                )
                .await;
            }
            send_and_wait(&ctx.cmd_tx, |tx| AppCommand::RunBist { reply: Some(tx) }, 10).await
        }

        "app.run_self_cal" => {
            send_and_wait(&ctx.cmd_tx, |tx| AppCommand::RunSelfCal { reply: Some(tx) }, 10).await
        }

        "app.bus_pirate" => {
            let cmd = params
                .get("command")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing 'command'"))?
                .to_string();
            send_and_wait(
                &ctx.cmd_tx,
                |tx| AppCommand::BusPirateCmd {
                    cmd,
                    reply: Some(tx),
                },
                5,
            )
            .await
        }

        "app.sim_configure_dut" => {
            let dut = match params
                .get("dut")
                .and_then(|v| v.as_str())
                .unwrap_or("rc_lowpass")
            {
                "loopback" => sim_v1::VirtualDutType::DutLoopback,
                "rc_lowpass" => sim_v1::VirtualDutType::DutRcLowpass,
                "rlc_resonator" => sim_v1::VirtualDutType::DutRlcResonator,
                "morse_ir" => sim_v1::VirtualDutType::DutMorseIr,
                "diode_clipper" => sim_v1::VirtualDutType::DutDiodeClipper,
                "resistor_load" => sim_v1::VirtualDutType::DutResistorLoad,
                other => return Err(anyhow!("unknown DUT '{other}'")),
            };
            let cfg = sim_v1::SimBenchConfig {
                dut: dut as i32,
                r_ohms: params.get("r_ohms").and_then(|v| v.as_f64()).unwrap_or(1000.0) as f32,
                c_farads: params.get("c_farads").and_then(|v| v.as_f64()).unwrap_or(100e-9) as f32,
                l_henries: params.get("l_henries").and_then(|v| v.as_f64()).unwrap_or(10e-3) as f32,
                noise_mv_rms: params.get("noise_mv_rms").and_then(|v| v.as_f64()).unwrap_or(5.0) as f32,
                usb_pd_wattage_w: params.get("usb_pd_wattage_w").and_then(|v| v.as_u64()).unwrap_or(45) as u32,
                dmm_external_volts: params.get("dmm_external_volts").and_then(|v| v.as_f64()).unwrap_or(3.3) as f32,
                dmm_external_ohms: params.get("dmm_external_ohms").and_then(|v| v.as_f64()).unwrap_or(4700.0) as f32,
                morse_text: params
                    .get("morse_text")
                    .and_then(|v| v.as_str())
                    .unwrap_or("CQ NEARLYBENCH")
                    .to_string(),
            };
            send_and_wait(
                &ctx.cmd_tx,
                |tx| AppCommand::SimConfigureDut {
                    cfg,
                    reply: Some(tx),
                },
                5,
            )
            .await
        }

        "app.sim_inject_fault" => {
            let faults = sim_v1::FaultInjection {
                short_v_plus: params.get("short_v_plus").and_then(|v| v.as_bool()).unwrap_or(false),
                short_v_minus: params.get("short_v_minus").and_then(|v| v.as_bool()).unwrap_or(false),
                short_v_pwr: params.get("short_v_pwr").and_then(|v| v.as_bool()).unwrap_or(false),
                dmm_overvoltage: params.get("dmm_overvoltage").and_then(|v| v.as_bool()).unwrap_or(false),
                dio_damaged_ptc: params.get("dio_damaged_ptc").and_then(|v| v.as_bool()).unwrap_or(false),
                ..Default::default()
            };
            send_and_wait(
                &ctx.cmd_tx,
                |tx| AppCommand::SimInjectFault {
                    faults,
                    reply: Some(tx),
                },
                5,
            )
            .await
        }

        "app.dap_configure" => {
            if params
                .get("switch_tab")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
            {
                let _ = send_and_wait(
                    &ctx.cmd_tx,
                    |tx| AppCommand::SetTab {
                        tab: ActiveTab::Dap,
                        reply: Some(tx),
                    },
                    5,
                )
                .await;
            }
            let vref = match params.get("vref").and_then(|v| v.as_str()).unwrap_or("3.3") {
                "1.8" | "1v8" => v1::VrefLevel::Vref1v8,
                "5.0" | "5" | "5v0" => v1::VrefLevel::Vref5v0,
                _ => v1::VrefLevel::Vref3v3,
            };
            let cfg = v1::DapConfig {
                enabled: params.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true),
                swd_clock_hz: params
                    .get("swd_clock_hz")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1_000_000) as u32,
                vref: vref as i32,
                target_uart_bridge: params
                    .get("target_uart_bridge")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true),
            };
            send_and_wait(
                &ctx.cmd_tx,
                |tx| AppCommand::DapConfigure {
                    cfg,
                    reply: Some(tx),
                },
                5,
            )
            .await
        }

        "app.dap_probe" => {
            send_and_wait(&ctx.cmd_tx, |tx| AppCommand::DapProbe { reply: Some(tx) }, 5).await
        }

        "app.dap_reset" => {
            let req = v1::DapResetRequest {
                hold_in_reset: params
                    .get("hold_in_reset")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                halt_after_reset: params
                    .get("halt_after_reset")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
            };
            send_and_wait(
                &ctx.cmd_tx,
                |tx| AppCommand::DapReset {
                    req,
                    reply: Some(tx),
                },
                5,
            )
            .await
        }

        "app.dap_flash" => {
            let hex = params
                .get("data_hex")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing 'data_hex'"))?;
            if !hex.len().is_multiple_of(2) || hex.len() > 512 {
                return Err(anyhow!("invalid data_hex length (must be even, <= 256 bytes)"));
            }
            let mut data = Vec::with_capacity(hex.len() / 2);
            for i in (0..hex.len()).step_by(2) {
                let byte = u8::from_str_radix(&hex[i..i + 2], 16)
                    .map_err(|_| anyhow!("invalid hex byte at offset {i}"))?;
                data.push(byte);
            }
            let req = v1::DapFlashRequest {
                address: params
                    .get("address")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0x0800_0000) as u32,
                data,
                erase_first: params
                    .get("erase_first")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true),
                verify: params
                    .get("verify")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true),
            };
            send_and_wait(
                &ctx.cmd_tx,
                |tx| AppCommand::DapFlash {
                    req,
                    reply: Some(tx),
                },
                5,
            )
            .await
        }

        "app.set_teaching_banner" => {
            let clear = params.get("clear").and_then(|v| v.as_bool()).unwrap_or(false);
            let banner = if clear {
                None
            } else {
                Some(TeachingBanner {
                    title: params
                        .get("title")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Guided Lab Note")
                        .to_string(),
                    message: params
                        .get("message")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    severity: params
                        .get("severity")
                        .and_then(|v| v.as_str())
                        .unwrap_or("info")
                        .to_string(),
                    step_badge: params
                        .get("step_badge")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    plot_marker_hz: params.get("plot_marker_hz").and_then(|v| v.as_f64()),
                    plot_marker_label: params
                        .get("plot_marker_label")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                })
            };
            send_and_wait(
                &ctx.cmd_tx,
                |tx| AppCommand::SetTeachingBanner {
                    banner,
                    reply: Some(tx),
                },
                5,
            )
            .await
        }

        "app.fw_info" => {
            send_and_wait(&ctx.cmd_tx, |tx| AppCommand::FwGetInfo { reply: Some(tx) }, 5).await
        }

        "app.fw_update" => {
            let hex_s = params
                .get("data_hex")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing 'data_hex'"))?
                .trim();
            if hex_s.is_empty() || !hex_s.len().is_multiple_of(2) {
                return Err(anyhow!("'data_hex' must be non-empty even-length hex"));
            }
            let mut image = Vec::with_capacity(hex_s.len() / 2);
            for i in (0..hex_s.len()).step_by(2) {
                image.push(u8::from_str_radix(&hex_s[i..i + 2], 16)?);
            }
            let target_version = params
                .get("target_version")
                .and_then(|v| v.as_str())
                .unwrap_or("0.2.0-ota")
                .to_string();
            let target = match params
                .get("target")
                .and_then(|v| v.as_str())
                .unwrap_or("slot1")
            {
                "qspi" => v1::FirmwareStagingTarget::StagingQspiExt,
                _ => v1::FirmwareStagingTarget::StagingInternalSlot1,
            };
            let reboot_immediately = params
                .get("reboot_immediately")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let test_upgrade = params
                .get("test_upgrade")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            send_and_wait(
                &ctx.cmd_tx,
                |tx| AppCommand::FwUpdate {
                    image,
                    target_version,
                    target,
                    reboot_immediately,
                    test_upgrade,
                    reply: Some(tx),
                },
                30,
            )
            .await
        }

        "app.fw_confirm" => {
            send_and_wait(&ctx.cmd_tx, |tx| AppCommand::FwConfirm { reply: Some(tx) }, 5).await
        }

        "app.fw_msc" => {
            let req = v1::FirmwareMscRequest {
                enable: params
                    .get("enable")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true),
                mount_readonly: params
                    .get("mount_readonly")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
            };
            send_and_wait(
                &ctx.cmd_tx,
                |tx| AppCommand::FwEnterMsc {
                    req,
                    reply: Some(tx),
                },
                5,
            )
            .await
        }

        "app.list_self_test_steps" => {
            let snap = ctx.shared.snapshot();
            Ok(crate::self_test_guide::build_all_steps_json(&snap))
        }

        "app.inspect_self_test_step" => {
            let snap = ctx.shared.snapshot();
            let raw_kind = params
                .get("kind")
                .and_then(|v| v.as_str())
                .unwrap_or("bist")
                .trim()
                .to_ascii_lowercase();
            let kind = match raw_kind.as_str() {
                "cal" | "calibration" | "self_cal" => "cal".to_string(),
                _ => "bist".to_string(),
            };
            let step_val = params.get("step").cloned().unwrap_or_else(|| json!(1));
            let step_index = if kind == "cal" {
                crate::self_test_guide::resolve_cal_step_index(&step_val)
            } else {
                crate::self_test_guide::resolve_bist_step_index(&snap, &step_val)
            };
            let switch_tab = params
                .get("switch_tab")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let teach_mode = params.get("teach_mode").and_then(|v| v.as_bool()).or(Some(true));

            let banner = params
                .get("explanation")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(|msg| {
                    let preview = if kind == "cal" {
                        crate::self_test_guide::build_cal_step_json(&snap, step_index)
                    } else {
                        crate::self_test_guide::build_bist_step_json(&snap, step_index)
                    };
                    let title = preview["title"].as_str().unwrap_or("Self-Test Step").to_string();
                    let badge = format!(
                        "{} Step {}/{}",
                        if kind == "cal" { "Cal" } else { "BIST" },
                        preview["step_number"].as_u64().unwrap_or(1),
                        preview["total_steps"].as_u64().unwrap_or(1),
                    );
                    TeachingBanner {
                        title,
                        message: msg.to_string(),
                        severity: params
                            .get("severity")
                            .and_then(|v| v.as_str())
                            .unwrap_or("tip")
                            .to_string(),
                        step_badge: Some(badge),
                        plot_marker_hz: None,
                        plot_marker_label: None,
                    }
                });

            send_and_wait(
                &ctx.cmd_tx,
                |tx| AppCommand::FocusSelfTestStep {
                    kind,
                    step_index,
                    switch_tab,
                    teach_mode,
                    banner,
                    reply: Some(tx),
                },
                5,
            )
            .await
        }

        _ => Err(anyhow!("Method not found: {method}")),
    }
}

async fn handle_rpc(State(ctx): State<ControlCtx>, Json(req): Json<Value>) -> Json<Value> {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    match dispatch_jsonrpc(&ctx, method, &params).await {
        Ok(result) => Json(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": result,
        })),
        Err(e) => Json(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {
                "code": -32000,
                "message": format!("{e:#}"),
            }
        })),
    }
}

async fn handle_health() -> Json<Value> {
    Json(json!({ "ok": true, "service": "nearlybench-app-rpc" }))
}

async fn handle_state(State(ctx): State<ControlCtx>) -> Json<Value> {
    Json(serde_json::to_value(ctx.shared.snapshot()).unwrap_or_else(|_| json!({})))
}

async fn handle_methods() -> Json<Value> {
    Json(json!({ "methods": method_catalog() }))
}

async fn handle_events(
    State(ctx): State<ControlCtx>,
) -> Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>> {
    let rx = ctx.shared.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|item| match item {
        Ok(snap) => serde_json::to_string(&snap)
            .ok()
            .map(|data| Ok(Event::default().event("state").data(data))),
        Err(_) => None,
    });
    Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(10)))
}

async fn cors_middleware(req: Request, next: Next) -> Response {
    let mut resp = if req.method() == Method::OPTIONS {
        StatusCode::NO_CONTENT.into_response()
    } else {
        next.run(req).await
    };
    let headers = resp.headers_mut();
    headers.insert(
        axum::http::header::ACCESS_CONTROL_ALLOW_ORIGIN,
        HeaderValue::from_static("*"),
    );
    headers.insert(
        axum::http::header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, OPTIONS"),
    );
    headers.insert(
        axum::http::header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("content-type"),
    );
    resp
}

async fn handle_options() -> StatusCode {
    StatusCode::NO_CONTENT
}

pub fn build_control_router(ctx: ControlCtx) -> Router {
    Router::new()
        .route("/rpc", post(handle_rpc).options(handle_options))
        .route("/api/v1/health", get(handle_health).options(handle_options))
        .route("/api/v1/state", get(handle_state).options(handle_options))
        .route("/api/v1/methods", get(handle_methods).options(handle_options))
        .route("/api/v1/events", get(handle_events).options(handle_options))
        .layer(middleware::from_fn(cors_middleware))
        .with_state(ctx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::LiveAppSnapshot;
    use std::collections::HashSet;
    use std::sync::mpsc;

    #[test]
    fn method_catalog_has_unique_entries_and_active_tab_parses() {
        let cat = method_catalog();
        let arr = cat.as_array().unwrap();
        assert!(arr.len() >= 14);
        let mut seen = HashSet::new();
        for entry in arr {
            let name = entry["name"].as_str().unwrap();
            assert!(name.starts_with("app."));
            assert!(seen.insert(name.to_string()), "duplicate method {name}");
        }
        assert_eq!(ActiveTab::from_str_name("scope"), Some(ActiveTab::Scope));
        assert_eq!(ActiveTab::from_str_name("bode_plotter"), Some(ActiveTab::Bode));
        assert_eq!(ActiveTab::from_str_name("self_test"), Some(ActiveTab::SelfTest));
        assert_eq!(ActiveTab::from_str_name("bist"), Some(ActiveTab::SelfTest));
        assert_eq!(ActiveTab::from_str_name("cal"), Some(ActiveTab::SelfTest));
        assert_eq!(ActiveTab::from_str_name("bus_pirate_bist"), Some(ActiveTab::BusPirateBist));
        assert_eq!(ActiveTab::from_str_name("not_a_tab"), None);
    }

    #[tokio::test]
    async fn control_router_handles_cors_state_and_unknown_rpc_error() {
        use nearlybench_core::AppRpcClient;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let (cmd_tx, _cmd_rx) = mpsc::channel();
        let shared = SharedState::new(LiveAppSnapshot::initial("127.0.0.1:4441".to_string()));
        let app = build_control_router(ControlCtx { shared, cmd_tx });

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        // Raw OPTIONS preflight check (zero extra HTTP dev-deps)
        let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
        stream
            .write_all(
                format!("OPTIONS /rpc HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            )
            .await
            .unwrap();
        let mut resp_bytes = Vec::new();
        stream.read_to_end(&mut resp_bytes).await.unwrap();
        let resp_str = String::from_utf8_lossy(&resp_bytes);
        assert!(resp_str.contains("204 No Content"), "unexpected: {resp_str}");
        assert!(
            resp_str
                .to_ascii_lowercase()
                .contains("access-control-allow-origin: *"),
            "missing CORS header: {resp_str}"
        );

        let rpc = AppRpcClient::new(&format!("http://{addr}"));
        let state = rpc.call("app.get_state", json!({})).await.unwrap();
        assert_eq!(state["rpc_addr"], "127.0.0.1:4441");

        let steps = rpc.call("app.list_self_test_steps", json!({})).await.unwrap();
        assert_eq!(steps["cal_steps"].as_array().unwrap().len(), 4);
        assert_eq!(steps["bist_steps"].as_array().unwrap().len(), 11);

        let err = rpc.call("app.does_not_exist", json!({})).await.unwrap_err();
        assert!(err.to_string().contains("Method not found"));
    }
}
