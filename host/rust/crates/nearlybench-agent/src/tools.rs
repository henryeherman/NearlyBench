// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Shared AI-Agent tool definitions & dispatchers (used by both MCP and HTTP API).

use std::sync::Arc;

use anyhow::{anyhow, Result};
use nearlybench_core::analysis::{decode_samples_volts, top_spectral_peaks};
use nearlybench_core::{sim_v1, v1, NearlyBenchClient};
use serde_json::{json, Value};

/// Returns JSON-Schema tool definitions compatible with MCP `tools/list` and OpenAI/Gemini tools.
pub fn tool_definitions() -> Value {
    json!([
        {
            "name": "nb_get_device_info",
            "description": "Query NearlyBench firmware version, MCU/board identity, uptime, and capabilities.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "nb_configure_awg",
            "description": "Configure AWG1 (ch 0) or AWG2 (ch 1) waveform generator (sine, square, triangle, ramp, dc, noise, morse).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "channel": { "type": "integer", "enum": [0, 1], "default": 0 },
                    "enabled": { "type": "boolean", "default": true },
                    "waveform": { "type": "string", "enum": ["dc","sine","square","triangle","ramp","noise","arbitrary","morse"], "default": "sine" },
                    "frequency_hz": { "type": "number", "default": 1000.0 },
                    "amplitude_vpp": { "type": "number", "default": 2.0 },
                    "offset_v": { "type": "number", "default": 0.0 },
                    "duty_cycle": { "type": "number", "default": 0.5 }
                }
            }
        },
        {
            "name": "nb_capture_scope",
            "description": "Configure sample rate/record length (optional) and capture a 2-channel oscilloscope frame with hardware stats and top FFT spectral peaks.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sample_rate_hz": { "type": "integer", "default": 100000 },
                    "num_samples": { "type": "integer", "default": 256 },
                    "channel_mask": { "type": "integer", "default": 3 },
                    "include_samples": { "type": "boolean", "default": false }
                }
            }
        },
        {
            "name": "nb_set_power_rails",
            "description": "Enable/set V+ (0..10V, 300mA), V- (-10..0V, 300mA), and V_PWR (0.8..18V, PD/brick budgeted) power supplies, or clear foldback breaker faults.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "v_plus_enabled": { "type": "boolean" },
                    "v_plus_v": { "type": "number" },
                    "v_plus_limit_ma": { "type": "number" },
                    "v_minus_enabled": { "type": "boolean" },
                    "v_minus_v": { "type": "number" },
                    "v_minus_limit_ma": { "type": "number" },
                    "v_pwr_enabled": { "type": "boolean" },
                    "v_pwr_v": { "type": "number" },
                    "v_pwr_limit_ma": { "type": "number" },
                    "clear_faults": { "type": "boolean", "default": false }
                }
            }
        },
        {
            "name": "nb_get_power_telemetry",
            "description": "Read instantaneous voltage, current, power, fault flags, and USB-C PD + 30W isolated brick power budget.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "nb_measure_dmm",
            "description": "Configure DMM mode (volts_dc, volts_ac, ohms, diode, continuity) and take a reading.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "mode": { "type": "string", "enum": ["volts_dc","volts_ac","ohms","diode","continuity"], "default": "volts_dc" }
                }
            }
        },
        {
            "name": "nb_run_bist",
            "description": "Run Built-In Self-Test (Section 9) checking scope offset, 2.500V ref, PSU rails, DIO loopback, AWG loopback, and 10k reference resistor.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "nb_run_self_calibration",
            "description": "Run full zero/gain/AWG/PSU/DMM self-calibration and return CRC-32 protected coefficients.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "nb_bus_pirate",
            "description": "Execute a Bus Pirate command (e.g. 'i', 'v', 'm i2c', '[0x08 r:2]', 'vref 3.3').",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "command": { "type": "string" }
                },
                "required": ["command"]
            }
        },
        {
            "name": "nb_dap_configure",
            "description": "Enable or disable CMSIS-DAP v2 SWD debug probe mode on DIO0-2 (with VREF 1.8V/3.3V/5.0V and SWCLK frequency).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "enabled": { "type": "boolean", "default": true },
                    "swd_clock_hz": { "type": "integer", "default": 1000000 },
                    "vref": { "type": "string", "enum": ["1.8","3.3","5.0"], "default": "3.3" },
                    "target_uart_bridge": { "type": "boolean", "default": true }
                }
            }
        },
        {
            "name": "nb_dap_probe",
            "description": "Probe the connected SWD target MCU via CMSIS-DAP and return DPIDR, core name, flash/SRAM sizes, and halt state.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "nb_dap_reset",
            "description": "Reset, halt, or hold the connected SWD target MCU in nRESET.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "hold_in_reset": { "type": "boolean", "default": false },
                    "halt_after_reset": { "type": "boolean", "default": false }
                }
            }
        },
        {
            "name": "nb_sim_configure_dut",
            "description": "Configure the QEMU virtual circuit plant DUT topology (loopback, rc_lowpass, rlc_resonator, morse_ir, diode_clipper, resistor_load) and component values.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "dut": { "type": "string", "enum": ["loopback","rc_lowpass","rlc_resonator","morse_ir","diode_clipper","resistor_load"] },
                    "r_ohms": { "type": "number", "default": 1000.0 },
                    "c_farads": { "type": "number", "default": 1e-7 },
                    "l_henries": { "type": "number", "default": 1e-2 },
                    "usb_pd_wattage_w": { "type": "integer", "default": 45 },
                    "dmm_external_volts": { "type": "number", "default": 3.3 },
                    "dmm_external_ohms": { "type": "number", "default": 4700.0 },
                    "morse_text": { "type": "string", "default": "CQ NEARLYBENCH" }
                },
                "required": ["dut"]
            }
        },
        {
            "name": "nb_sim_inject_fault",
            "description": "Inject or clear classroom fault scenarios in the QEMU simulator (rail shorts, DMM overvoltage PTC trip, damaged DIO PTC).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "short_v_plus": { "type": "boolean", "default": false },
                    "short_v_minus": { "type": "boolean", "default": false },
                    "short_v_pwr": { "type": "boolean", "default": false },
                    "dmm_overvoltage": { "type": "boolean", "default": false },
                    "dio_damaged_ptc": { "type": "boolean", "default": false }
                }
            }
        }
    ])
}

pub async fn dispatch_tool(
    client: &Arc<NearlyBenchClient>,
    name: &str,
    args: &Value,
) -> Result<Value> {
    match name {
        "nb_get_device_info" => Ok(serde_json::to_value(client.get_device_info().await?)?),
        "nb_configure_awg" => {
            let wave = match args.get("waveform").and_then(|v| v.as_str()).unwrap_or("sine") {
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
                channel: args.get("channel").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                enabled: args.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true),
                waveform: wave as i32,
                frequency_hz: args.get("frequency_hz").and_then(|v| v.as_f64()).unwrap_or(1000.0) as f32,
                amplitude_vpp: args.get("amplitude_vpp").and_then(|v| v.as_f64()).unwrap_or(2.0) as f32,
                offset_v: args.get("offset_v").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                phase_deg: args.get("phase_deg").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                duty_cycle: args.get("duty_cycle").and_then(|v| v.as_f64()).unwrap_or(0.5) as f32,
            };
            Ok(serde_json::to_value(client.awg_set_channel(&cfg).await?)?)
        }
        "nb_capture_scope" => {
            if args.get("sample_rate_hz").is_some() || args.get("internal_loopback").is_some() {
                let rate = args
                    .get("sample_rate_hz")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(100_000) as u32;
                let len = args.get("num_samples").and_then(|v| v.as_u64()).unwrap_or(256) as u32;
                let loopback = args
                    .get("internal_loopback")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let cfg = v1::ScopeConfig {
                    sample_rate_hz: rate,
                    record_length: len,
                    mode: v1::AcquisitionMode::AcqModeBurst as i32,
                    ch1: Some(v1::ScopeChannelConfig {
                        enabled: true,
                        vertical_scale_v_per_div: 1.0,
                        ..Default::default()
                    }),
                    ch2: Some(v1::ScopeChannelConfig {
                        enabled: true,
                        vertical_scale_v_per_div: 1.0,
                        ..Default::default()
                    }),
                    trigger: None,
                    internal_loopback: loopback,
                };
                client.scope_configure(&cfg).await?;
            }
            let req = v1::CaptureRequest {
                channel_mask: args.get("channel_mask").and_then(|v| v.as_u64()).unwrap_or(3) as u32,
                num_samples: args.get("num_samples").and_then(|v| v.as_u64()).unwrap_or(256) as u32,
            };
            let frame = client.scope_capture(&req).await?;
            let ch1_v = decode_samples_volts(
                &frame.ch1_samples,
                frame.ch1_volts_per_lsb,
                frame.ch1_offset_v,
            );
            let ch2_v = decode_samples_volts(
                &frame.ch2_samples,
                frame.ch2_volts_per_lsb,
                frame.ch2_offset_v,
            );
            let ch1_peaks = top_spectral_peaks(&ch1_v, frame.sample_rate_hz, 3);
            let ch2_peaks = top_spectral_peaks(&ch2_v, frame.sample_rate_hz, 3);
            let include_samples = args
                .get("include_samples")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let mut resp = json!({
                "frame_id": frame.frame_id,
                "timestamp_ms": frame.timestamp_ms,
                "sample_rate_hz": frame.sample_rate_hz,
                "num_samples_ch1": ch1_v.len(),
                "num_samples_ch2": ch2_v.len(),
                "ch1_stats": frame.ch1_stats,
                "ch2_stats": frame.ch2_stats,
                "ch1_fft_peaks": ch1_peaks,
                "ch2_fft_peaks": ch2_peaks,
            });
            if include_samples {
                resp["ch1_volts"] = json!(ch1_v);
                resp["ch2_volts"] = json!(ch2_v);
            }
            Ok(resp)
        }
        "nb_set_power_rails" => {
            let v_plus = if args.get("v_plus_enabled").is_some() || args.get("v_plus_v").is_some() {
                Some(v1::RailTarget {
                    enabled: args.get("v_plus_enabled").and_then(|v| v.as_bool()).unwrap_or(true),
                    voltage_v: args.get("v_plus_v").and_then(|v| v.as_f64()).unwrap_or(5.0) as f32,
                    current_limit_ma: args.get("v_plus_limit_ma").and_then(|v| v.as_f64()).unwrap_or(300.0) as f32,
                })
            } else {
                None
            };
            let v_minus = if args.get("v_minus_enabled").is_some() || args.get("v_minus_v").is_some() {
                Some(v1::RailTarget {
                    enabled: args.get("v_minus_enabled").and_then(|v| v.as_bool()).unwrap_or(true),
                    voltage_v: args.get("v_minus_v").and_then(|v| v.as_f64()).unwrap_or(-5.0) as f32,
                    current_limit_ma: args.get("v_minus_limit_ma").and_then(|v| v.as_f64()).unwrap_or(300.0) as f32,
                })
            } else {
                None
            };
            let v_pwr = if args.get("v_pwr_enabled").is_some() || args.get("v_pwr_v").is_some() {
                Some(v1::RailTarget {
                    enabled: args.get("v_pwr_enabled").and_then(|v| v.as_bool()).unwrap_or(true),
                    voltage_v: args.get("v_pwr_v").and_then(|v| v.as_f64()).unwrap_or(5.0) as f32,
                    current_limit_ma: args.get("v_pwr_limit_ma").and_then(|v| v.as_f64()).unwrap_or(2000.0) as f32,
                })
            } else {
                None
            };
            let sp = v1::RailSetpoints {
                v_plus,
                v_minus,
                v_pwr,
                clear_faults: args.get("clear_faults").and_then(|v| v.as_bool()).unwrap_or(false),
            };
            Ok(serde_json::to_value(client.psu_set_rails(&sp).await?)?)
        }
        "nb_get_power_telemetry" => Ok(serde_json::to_value(client.psu_get_telemetry().await?)?),
        "nb_measure_dmm" => {
            let mode = match args.get("mode").and_then(|v| v.as_str()).unwrap_or("volts_dc") {
                "volts_dc" => v1::DmmMode::DmmVoltsDc,
                "volts_ac" => v1::DmmMode::DmmVoltsAc,
                "ohms" => v1::DmmMode::DmmOhms,
                "diode" => v1::DmmMode::DmmDiode,
                "continuity" => v1::DmmMode::DmmContinuity,
                other => return Err(anyhow!("unknown DMM mode '{other}'")),
            };
            let r = client
                .dmm_configure(&v1::DmmConfig {
                    mode: mode as i32,
                    auto_range: true,
                    manual_range_idx: 0,
                })
                .await?;
            Ok(serde_json::to_value(r)?)
        }
        "nb_run_bist" => Ok(serde_json::to_value(client.run_self_test().await?)?),
        "nb_run_self_calibration" => Ok(serde_json::to_value(client.run_self_calibration().await?)?),
        "nb_bus_pirate" => {
            let cmd = args
                .get("command")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing 'command'"))?;
            Ok(serde_json::to_value(client.bus_pirate_exec(cmd).await?)?)
        }
        "nb_dap_configure" => {
            let vref = match args.get("vref").and_then(|v| v.as_str()).unwrap_or("3.3") {
                "1.8" | "1v8" => v1::VrefLevel::Vref1v8,
                "5.0" | "5" | "5v0" => v1::VrefLevel::Vref5v0,
                _ => v1::VrefLevel::Vref3v3,
            };
            let cfg = v1::DapConfig {
                enabled: args.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true),
                swd_clock_hz: args
                    .get("swd_clock_hz")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1_000_000) as u32,
                vref: vref as i32,
                target_uart_bridge: args
                    .get("target_uart_bridge")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true),
            };
            Ok(serde_json::to_value(client.dap_configure(&cfg).await?)?)
        }
        "nb_dap_probe" => Ok(serde_json::to_value(client.dap_probe_target().await?)?),
        "nb_dap_reset" => {
            let req = v1::DapResetRequest {
                hold_in_reset: args
                    .get("hold_in_reset")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                halt_after_reset: args
                    .get("halt_after_reset")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
            };
            Ok(serde_json::to_value(client.dap_reset_target(&req).await?)?)
        }
        "nb_sim_configure_dut" => {
            let dut = match args.get("dut").and_then(|v| v.as_str()).unwrap_or("rc_lowpass") {
                "loopback" => sim_v1::VirtualDutType::DutLoopback,
                "rc_lowpass" => sim_v1::VirtualDutType::DutRcLowpass,
                "rlc_resonator" => sim_v1::VirtualDutType::DutRlcResonator,
                "morse_ir" => sim_v1::VirtualDutType::DutMorseIr,
                "diode_clipper" => sim_v1::VirtualDutType::DutDiodeClipper,
                "resistor_load" => sim_v1::VirtualDutType::DutResistorLoad,
                other => return Err(anyhow!("unknown virtual DUT '{other}'")),
            };
            let cfg = sim_v1::SimBenchConfig {
                dut: dut as i32,
                r_ohms: args.get("r_ohms").and_then(|v| v.as_f64()).unwrap_or(1000.0) as f32,
                c_farads: args.get("c_farads").and_then(|v| v.as_f64()).unwrap_or(100e-9) as f32,
                l_henries: args.get("l_henries").and_then(|v| v.as_f64()).unwrap_or(10e-3) as f32,
                noise_mv_rms: args.get("noise_mv_rms").and_then(|v| v.as_f64()).unwrap_or(5.0) as f32,
                usb_pd_wattage_w: args.get("usb_pd_wattage_w").and_then(|v| v.as_u64()).unwrap_or(45) as u32,
                dmm_external_volts: args.get("dmm_external_volts").and_then(|v| v.as_f64()).unwrap_or(3.3) as f32,
                dmm_external_ohms: args.get("dmm_external_ohms").and_then(|v| v.as_f64()).unwrap_or(4700.0) as f32,
                morse_text: args
                    .get("morse_text")
                    .and_then(|v| v.as_str())
                    .unwrap_or("CQ NEARLYBENCH")
                    .to_string(),
            };
            Ok(serde_json::to_value(client.sim_configure_bench(&cfg).await?)?)
        }
        "nb_sim_inject_fault" => {
            let faults = sim_v1::FaultInjection {
                short_v_plus: args.get("short_v_plus").and_then(|v| v.as_bool()).unwrap_or(false),
                short_v_minus: args.get("short_v_minus").and_then(|v| v.as_bool()).unwrap_or(false),
                short_v_pwr: args.get("short_v_pwr").and_then(|v| v.as_bool()).unwrap_or(false),
                dmm_overvoltage: args.get("dmm_overvoltage").and_then(|v| v.as_bool()).unwrap_or(false),
                dio_damaged_ptc: args.get("dio_damaged_ptc").and_then(|v| v.as_bool()).unwrap_or(false),
                load_v_plus_ohms: args.get("load_v_plus_ohms").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                load_v_minus_ohms: args.get("load_v_minus_ohms").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                load_v_pwr_ohms: args.get("load_v_pwr_ohms").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
            };
            Ok(serde_json::to_value(client.sim_inject_fault(&faults).await?)?)
        }
        _ => Err(anyhow!("unknown tool '{name}'")),
    }
}
