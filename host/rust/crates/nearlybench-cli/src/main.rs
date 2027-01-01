// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

use anyhow::{anyhow, Result};
use clap::{Parser, Subcommand};
use nearlybench_core::analysis::{
    compute_math_waveform, compute_waveform_stats, decode_samples_volts, top_spectral_peaks,
    MathConfig, MathOperation,
};
use nearlybench_core::sump::{bus_pirate_tcp_cmd, sump_probe_and_capture};
use nearlybench_core::{sim_v1, v1, AppRpcClient, NearlyBenchClient};
use serde_json::{json, Value};

#[derive(Parser)]
#[command(name = "nb", about = "NearlyBench Instrument & Live App CLI (QEMU & Hardware)")]
struct Cli {
    /// Direct Pigweed RPC target: TCP `host:port` (QEMU/nb-sim), `usb`/`usb://SERIAL` (WebUSB HW), or `serial:///dev/ttyACM1[@115200]` (nanoCH32H417)
    #[arg(long, default_value = "127.0.0.1:4441")]
    rpc: String,

    /// Live nb-app Control RPC URL (used by `nb app ...` commands; avoids USB contention)
    #[arg(long, default_value = "http://127.0.0.1:8090")]
    app_rpc: String,

    /// SUMP logic analyzer TCP address (QEMU UART2)
    #[arg(long, default_value = "127.0.0.1:4442")]
    sump: String,

    /// Bus Pirate VT100 CLI TCP address (QEMU UART3)
    #[arg(long, default_value = "127.0.0.1:4443")]
    bp_tcp: String,

    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum AppCmd {
    /// Dump the full live GUI & instrument state snapshot
    State,
    /// List all supported nb-app JSON-RPC 2.0 methods
    Methods,
    /// Switch the active tab in the open nb-app window
    Tab {
        /// scope | bode | awg | power_dmm | self_test | bus_pirate_bist | dap | sim_bench
        name: String,
    },
    /// Show (or clear) a live Teaching Banner and optional frequency marker on plots
    Teach {
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        message: Option<String>,
        #[arg(long, default_value = "info")]
        severity: String,
        #[arg(long)]
        step: Option<String>,
        #[arg(long)]
        marker_hz: Option<f64>,
        #[arg(long)]
        marker_label: Option<String>,
        #[arg(long)]
        clear: bool,
    },
    /// Run a live Bode sweep visible point-by-point inside nb-app
    Bode {
        #[arg(long, default_value_t = 100.0)]
        start: f64,
        #[arg(long, default_value_t = 20000.0)]
        stop: f64,
        #[arg(long, default_value_t = 16)]
        steps: usize,
        #[arg(long, default_value_t = 4.0)]
        vpp: f32,
    },
    /// Focus a Self-Test ('bist') or Self-Calibration ('cal') step live in nb-app with an optional AI explanation
    Step {
        /// bist | cal
        kind: String,
        /// 1-based step number or check key (e.g. 1..8, awg_ac_loopback_ok, vrefint, ch1_fit)
        step: String,
        /// Optional live explanation banner displayed above the highlighted step
        #[arg(long)]
        explain: Option<String>,
    },
    /// List all Self-Test & Self-Calibration steps with live measurements and explanations
    Steps,
    /// Configure Oscilloscope Math mode live in nb-app
    Math {
        /// Math op: add | subtract | subtract_rev | multiply | divide | abs_ch1 | abs_diff | derivative_ch1 | integral_ch1 | low_pass_ch1 | off
        op: String,
        #[arg(long, default_value_t = 1.0, allow_hyphen_values = true)]
        scale: f64,
        #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
        offset: f64,
        #[arg(long)]
        unit: Option<String>,
        #[arg(long)]
        reset_stats: bool,
    },
    /// Invoke any nb-app JSON-RPC 2.0 method directly (e.g. `nb app rpc app.set_awg --params '{...}'`)
    Rpc {
        method: String,
        #[arg(long, default_value = "{}")]
        params: String,
    },
}

#[derive(Subcommand)]
enum Cmd {
    /// Control & inspect a running nb-app desktop workbench live (teaching & shared USB access)
    App {
        #[command(subcommand)]
        sub: AppCmd,
    },
    /// Query firmware & device capabilities directly
    Info,
    /// Ping RPC endpoint directly
    Ping {
        #[arg(default_value_t = 1)]
        seq: u32,
    },
    /// Capture 2-channel oscilloscope frame (+ optional FFT peaks)
    Scope {
        #[arg(long, default_value_t = 100000)]
        rate: u32,
        #[arg(long, default_value_t = 256)]
        samples: u32,
        #[arg(long)]
        fft: bool,
        /// Route AWG1/2 -> Scope CH1/2 internally (PA4/PA5 on CH32H417, TMUX1108 on PCB, DUT bypass on sim)
        #[arg(long)]
        loopback: bool,
        /// Trigger mode: auto | normal | single
        #[arg(long, default_value = "auto")]
        trig_mode: String,
        /// Trigger edge: rising | falling | either
        #[arg(long, default_value = "rising")]
        trig_edge: String,
        /// Trigger source channel: ch1 (0) | ch2 (1)
        #[arg(long, default_value = "ch1")]
        trig_src: String,
        /// Trigger threshold level in Volts
        #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
        trig_level: f32,
        /// Pre-trigger position as percentage of record length (default 25%)
        #[arg(long, default_value_t = 25.0)]
        pre_trig: f32,
        /// Trigger holdoff quiet period in milliseconds
        #[arg(long, default_value_t = 0.0)]
        holdoff_ms: f32,
        /// Include decoded CH1/CH2 (and Math) voltage sample arrays in JSON output
        #[arg(long)]
        samples_out: bool,
        /// Optional Math channel operation: add | sub | sub_rev | mul | div | abs_ch1 | abs_diff | deriv_ch1 | integ_ch1 | lpf_ch1
        #[arg(long)]
        math: Option<String>,
        /// Post-operation Math gain multiplier (default 1.0, e.g. 1/R_shunt)
        #[arg(long, default_value_t = 1.0, allow_hyphen_values = true)]
        math_scale: f64,
        /// Post-operation Math DC offset (default 0.0)
        #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
        math_offset: f64,
        /// Optional custom engineering unit for Math stats (e.g. W, mA)
        #[arg(long)]
        math_unit: Option<String>,
        /// Include rich CH1/CH2 waveform statistics (Min, Max, AC-RMS, Median, Crest Factor, Duty, Rise/Fall)
        #[arg(long)]
        stats: bool,
    },
    /// Configure AWG channel
    Awg {
        #[arg(long, default_value_t = 0)]
        ch: u32,
        #[arg(long, default_value = "sine")]
        wave: String,
        #[arg(long, default_value_t = 1000.0)]
        freq: f32,
        #[arg(long, default_value_t = 2.0)]
        vpp: f32,
        #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
        offset: f32,
    },
    /// Set or inspect programmable power supplies (V+, V-, V_PWR)
    Psu {
        #[arg(long)]
        vplus: Option<f32>,
        #[arg(long, allow_hyphen_values = true)]
        vminus: Option<f32>,
        #[arg(long)]
        vpwr: Option<f32>,
        #[arg(long)]
        clear_faults: bool,
    },
    /// Measure with DMM (volts_dc, volts_ac, ohms, diode, continuity)
    Dmm {
        #[arg(long, default_value = "volts_dc")]
        mode: String,
    },
    /// Execute a Bus Pirate command via RPC (or --raw-tcp via UART3)
    Bp {
        command: String,
        #[arg(long)]
        raw_tcp: bool,
    },
    /// Probe SUMP logic analyzer on UART2 and capture 8-ch logic samples
    Sump {
        #[arg(long, default_value_t = 64)]
        samples: usize,
    },
    /// Run Built-In Self-Test (Section 9)
    Bist,
    /// Run Self-Calibration and display CRC-protected coefficients
    Cal,
    /// Configure QEMU virtual circuit DUT
    SimDut {
        dut: String,
        #[arg(long, default_value_t = 1000.0)]
        r_ohms: f32,
        #[arg(long, default_value_t = 100e-9)]
        c_farads: f32,
        #[arg(long, default_value_t = 45)]
        pd_w: u32,
    },
    /// Inject/clear faults on QEMU virtual bench
    SimFault {
        #[arg(long)]
        short_vplus: bool,
        #[arg(long)]
        short_vminus: bool,
        #[arg(long)]
        short_vpwr: bool,
        #[arg(long)]
        dmm_ov: bool,
        #[arg(long)]
        dio_ptc: bool,
    },
    /// Control CMSIS-DAP v2 SWD Target Programmer (enable/disable, probe, reset, flash)
    Dap {
        /// Action: status | enable | disable | probe | reset | halt | flash
        #[arg(default_value = "status")]
        action: String,
        #[arg(long, default_value_t = 1_000_000)]
        clock_hz: u32,
        #[arg(long, default_value = "3.3")]
        vref: String,
        /// Optional hex payload (<=256 bytes) for `flash` action
        #[arg(long, default_value = "0020002009010008")]
        data_hex: String,
    },
    /// Firmware OTA updates (MCUboot A/B over pw_rpc) & QSPI USB Mass Storage staging mode
    Fw {
        /// Action: info | update | confirm | msc
        #[arg(default_value = "info")]
        action: String,
        /// Path to signed firmware binary for `update` (if omitted, uses --data-hex)
        #[arg(long)]
        file: Option<String>,
        /// Hex payload for simulated/test `update` when --file is omitted
        #[arg(long, default_value = "3d4e424657303230deadbeefcafebabe")]
        data_hex: String,
        /// Target staging partition: slot1 | qspi
        #[arg(long, default_value = "slot1")]
        target: String,
        /// Target firmware version label
        #[arg(long, default_value = "0.2.0-ota")]
        version: String,
        /// Reboot immediately into MCUboot test swap after staging
        #[arg(long)]
        reboot: bool,
        /// Disable MSC mode (for `nb fw msc --disable`)
        #[arg(long)]
        disable: bool,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.cmd {
        Cmd::App { sub } => {
            let app = AppRpcClient::new(&cli.app_rpc);
            let res = match sub {
                AppCmd::State => app.call("app.get_state", json!({})).await?,
                AppCmd::Methods => app.call("app.list_methods", json!({})).await?,
                AppCmd::Tab { name } => app.call("app.set_tab", json!({ "tab": name })).await?,
                AppCmd::Teach {
                    title,
                    message,
                    severity,
                    step,
                    marker_hz,
                    marker_label,
                    clear,
                } => {
                    app.call(
                        "app.set_teaching_banner",
                        json!({
                            "clear": clear,
                            "title": title.unwrap_or_else(|| "Guided Lab Note".to_string()),
                            "message": message.unwrap_or_default(),
                            "severity": severity,
                            "step_badge": step,
                            "plot_marker_hz": marker_hz,
                            "plot_marker_label": marker_label,
                        }),
                    )
                    .await?
                }
                AppCmd::Bode {
                    start,
                    stop,
                    steps,
                    vpp,
                } => {
                    app.call(
                        "app.run_bode_sweep",
                        json!({
                            "f_start": start,
                            "f_stop": stop,
                            "steps": steps,
                            "vpp": vpp,
                            "switch_tab": true,
                        }),
                    )
                    .await?
                }
                AppCmd::Step {
                    kind,
                    step,
                    explain,
                } => {
                    app.call(
                        "app.inspect_self_test_step",
                        json!({
                            "kind": kind,
                            "step": step,
                            "switch_tab": true,
                            "teach_mode": true,
                            "explanation": explain,
                        }),
                    )
                    .await?
                }
                AppCmd::Steps => app.call("app.list_self_test_steps", json!({})).await?,
                AppCmd::Math {
                    op,
                    scale,
                    offset,
                    unit,
                    reset_stats,
                } => {
                    if op.eq_ignore_ascii_case("off") || op.eq_ignore_ascii_case("disable") {
                        app.call(
                            "app.configure_math",
                            json!({ "enabled": false, "reset_stats": reset_stats }),
                        )
                        .await?
                    } else {
                        app.call(
                            "app.configure_math",
                            json!({
                                "enabled": true,
                                "op": op,
                                "scale": scale,
                                "offset": offset,
                                "custom_unit": unit,
                                "reset_stats": reset_stats,
                            }),
                        )
                        .await?
                    }
                }
                AppCmd::Rpc { method, params } => {
                    let parsed: Value = serde_json::from_str(&params)?;
                    app.call(&method, parsed).await?
                }
            };
            println!("{}", serde_json::to_string_pretty(&res)?);
            return Ok(());
        }
        Cmd::Sump { samples } => {
            let res = sump_probe_and_capture(&cli.sump, samples).await?;
            println!("{}", serde_json::to_string_pretty(&res)?);
            return Ok(());
        }
        Cmd::Bp {
            command,
            raw_tcp: true,
        } => {
            let out = bus_pirate_tcp_cmd(&cli.bp_tcp, &command).await?;
            print!("{out}");
            return Ok(());
        }
        _ => {}
    }

    let client = NearlyBenchClient::connect_tcp(&cli.rpc).await?;

    match cli.cmd {
        Cmd::Info => println!(
            "{}",
            serde_json::to_string_pretty(&client.get_device_info().await?)?
        ),
        Cmd::Ping { seq } => println!(
            "{}",
            serde_json::to_string_pretty(&client.ping(seq).await?)?
        ),
        Cmd::Scope {
            rate,
            samples,
            fft,
            loopback,
            trig_mode,
            trig_edge,
            trig_src,
            trig_level,
            pre_trig,
            holdoff_ms,
            samples_out,
            math,
            math_scale,
            math_offset,
            math_unit,
            stats,
        } => {
            let math_cfg = if let Some(ref op_str) = math {
                let op = MathOperation::from_str_name(op_str).ok_or_else(|| {
                    anyhow!(
                        "unknown --math '{op_str}' (use add|sub|sub_rev|mul|div|abs_ch1|abs_diff|deriv_ch1|integ_ch1|lpf_ch1)"
                    )
                })?;
                Some(MathConfig {
                    enabled: true,
                    op,
                    scale: math_scale,
                    offset: math_offset,
                    show_in_fft: true,
                    custom_unit: math_unit,
                })
            } else {
                None
            };
            let t_mode = match trig_mode.to_ascii_lowercase().as_str() {
                "auto" => v1::TriggerMode::TriggerAuto,
                "normal" => v1::TriggerMode::TriggerNormal,
                "single" => v1::TriggerMode::TriggerSingle,
                other => return Err(anyhow!("unknown --trig-mode '{other}' (use auto|normal|single)")),
            };
            let t_edge = match trig_edge.to_ascii_lowercase().as_str() {
                "rising" | "rise" => v1::TriggerEdge::TriggerRising,
                "falling" | "fall" => v1::TriggerEdge::TriggerFalling,
                "either" | "both" => v1::TriggerEdge::TriggerEither,
                other => return Err(anyhow!("unknown --trig-edge '{other}' (use rising|falling|either)")),
            };
            let t_src = match trig_src.to_ascii_lowercase().as_str() {
                "ch1" | "0" => 0u32,
                "ch2" | "1" => 1u32,
                other => return Err(anyhow!("unknown --trig-src '{other}' (use ch1|ch2)")),
            };
            client
                .scope_configure(&v1::ScopeConfig {
                    sample_rate_hz: rate,
                    record_length: samples,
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
                    trigger: Some(v1::TriggerSettings {
                        source_channel: t_src,
                        edge: t_edge as i32,
                        mode: t_mode as i32,
                        level_v: trig_level,
                        holdoff_s: (holdoff_ms.max(0.0)) * 1e-3,
                        pre_trigger_percent: pre_trig,
                        hysteresis_v: 0.0,
                    }),
                    internal_loopback: loopback,
                })
                .await?;
            let frame = client
                .scope_capture(&v1::CaptureRequest {
                    channel_mask: 3,
                    num_samples: samples,
                })
                .await?;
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
            let mut out = json!({
                "frame_id": frame.frame_id,
                "sample_rate_hz": frame.sample_rate_hz,
                "num_samples": ch1_v.len().max(ch2_v.len()),
                "triggered": frame.triggered,
                "trigger_index": frame.trigger_index,
                "internal_loopback": frame.internal_loopback,
                "ch1_stats": frame.ch1_stats,
                "ch2_stats": frame.ch2_stats,
            });
            if stats {
                out["ch1_ext_stats"] =
                    serde_json::to_value(compute_waveform_stats(&ch1_v, frame.sample_rate_hz, "V"))?;
                out["ch2_ext_stats"] =
                    serde_json::to_value(compute_waveform_stats(&ch2_v, frame.sample_rate_hz, "V"))?;
            }
            if let Some(mcfg) = &math_cfg {
                let math_v = compute_math_waveform(&ch1_v, &ch2_v, frame.sample_rate_hz, mcfg);
                out["math_op"] = json!(mcfg.op.as_str());
                out["math_label"] = json!(mcfg.op.display_label());
                out["math_stats"] = serde_json::to_value(compute_waveform_stats(
                    &math_v,
                    frame.sample_rate_hz,
                    mcfg.effective_unit(),
                ))?;
                if fft {
                    out["math_fft_peaks"] = serde_json::to_value(top_spectral_peaks(
                        &math_v,
                        frame.sample_rate_hz,
                        5,
                    ))?;
                }
                if samples_out {
                    out["math_volts"] = json!(math_v);
                }
            }
            if fft {
                out["ch1_fft_peaks"] =
                    serde_json::to_value(top_spectral_peaks(&ch1_v, frame.sample_rate_hz, 5))?;
                out["ch2_fft_peaks"] =
                    serde_json::to_value(top_spectral_peaks(&ch2_v, frame.sample_rate_hz, 5))?;
            }
            if samples_out {
                out["ch1_volts"] = json!(ch1_v);
                out["ch2_volts"] = json!(ch2_v);
            }
            println!("{}", serde_json::to_string_pretty(&out)?);
        }
        Cmd::Awg {
            ch,
            wave,
            freq,
            vpp,
            offset,
        } => {
            let w = match wave.as_str() {
                "dc" => v1::WaveformType::WaveformDc,
                "sine" => v1::WaveformType::WaveformSine,
                "square" => v1::WaveformType::WaveformSquare,
                "triangle" => v1::WaveformType::WaveformTriangle,
                "ramp" => v1::WaveformType::WaveformRamp,
                "noise" => v1::WaveformType::WaveformNoise,
                "morse" => v1::WaveformType::WaveformMorse,
                other => return Err(anyhow!("unknown wave '{other}'")),
            };
            let st = client
                .awg_set_channel(&v1::AwgChannelConfig {
                    channel: ch,
                    enabled: true,
                    waveform: w as i32,
                    frequency_hz: freq,
                    amplitude_vpp: vpp,
                    offset_v: offset,
                    phase_deg: 0.0,
                    duty_cycle: 0.5,
                })
                .await?;
            println!("{}", serde_json::to_string_pretty(&st)?);
        }
        Cmd::Psu {
            vplus,
            vminus,
            vpwr,
            clear_faults,
        } => {
            let t = if vplus.is_some() || vminus.is_some() || vpwr.is_some() || clear_faults {
                client
                    .psu_set_rails(&v1::RailSetpoints {
                        v_plus: vplus.map(|v| v1::RailTarget {
                            enabled: true,
                            voltage_v: v,
                            current_limit_ma: 300.0,
                        }),
                        v_minus: vminus.map(|v| v1::RailTarget {
                            enabled: true,
                            voltage_v: v,
                            current_limit_ma: 300.0,
                        }),
                        v_pwr: vpwr.map(|v| v1::RailTarget {
                            enabled: true,
                            voltage_v: v,
                            current_limit_ma: 2500.0,
                        }),
                        clear_faults,
                    })
                    .await?
            } else {
                client.psu_get_telemetry().await?
            };
            println!("{}", serde_json::to_string_pretty(&t)?);
        }
        Cmd::Dmm { mode } => {
            let m = match mode.as_str() {
                "volts_dc" => v1::DmmMode::DmmVoltsDc,
                "volts_ac" => v1::DmmMode::DmmVoltsAc,
                "ohms" => v1::DmmMode::DmmOhms,
                "diode" => v1::DmmMode::DmmDiode,
                "continuity" => v1::DmmMode::DmmContinuity,
                other => return Err(anyhow!("unknown mode '{other}'")),
            };
            let r = client
                .dmm_configure(&v1::DmmConfig {
                    mode: m as i32,
                    auto_range: true,
                    manual_range_idx: 0,
                })
                .await?;
            println!("{}", serde_json::to_string_pretty(&r)?);
        }
        Cmd::Bp {
            command,
            raw_tcp: false,
        } => {
            let r = client.bus_pirate_exec(&command).await?;
            print!("{}", r.output);
        }
        Cmd::Bist => println!(
            "{}",
            serde_json::to_string_pretty(&client.run_self_test().await?)?
        ),
        Cmd::Cal => println!(
            "{}",
            serde_json::to_string_pretty(&client.run_self_calibration().await?)?
        ),
        Cmd::SimDut {
            dut,
            r_ohms,
            c_farads,
            pd_w,
        } => {
            let d = match dut.as_str() {
                "loopback" => sim_v1::VirtualDutType::DutLoopback,
                "rc_lowpass" => sim_v1::VirtualDutType::DutRcLowpass,
                "rlc_resonator" => sim_v1::VirtualDutType::DutRlcResonator,
                "morse_ir" => sim_v1::VirtualDutType::DutMorseIr,
                "diode_clipper" => sim_v1::VirtualDutType::DutDiodeClipper,
                "resistor_load" => sim_v1::VirtualDutType::DutResistorLoad,
                other => return Err(anyhow!("unknown DUT '{other}'")),
            };
            let st = client
                .sim_configure_bench(&sim_v1::SimBenchConfig {
                    dut: d as i32,
                    r_ohms,
                    c_farads,
                    l_henries: 10e-3,
                    noise_mv_rms: 5.0,
                    usb_pd_wattage_w: pd_w,
                    dmm_external_volts: 3.3,
                    dmm_external_ohms: 4700.0,
                    morse_text: "CQ NEARLYBENCH".to_string(),
                })
                .await?;
            println!("{}", serde_json::to_string_pretty(&st)?);
        }
        Cmd::SimFault {
            short_vplus,
            short_vminus,
            short_vpwr,
            dmm_ov,
            dio_ptc,
        } => {
            let st = client
                .sim_inject_fault(&sim_v1::FaultInjection {
                    short_v_plus: short_vplus,
                    short_v_minus: short_vminus,
                    short_v_pwr: short_vpwr,
                    dmm_overvoltage: dmm_ov,
                    dio_damaged_ptc: dio_ptc,
                    ..Default::default()
                })
                .await?;
            println!("{}", serde_json::to_string_pretty(&st)?);
        }
        Cmd::Dap {
            action,
            clock_hz,
            vref,
            data_hex,
        } => {
            let vref_lvl = match vref.as_str() {
                "1.8" | "1v8" => v1::VrefLevel::Vref1v8,
                "5.0" | "5" | "5v0" => v1::VrefLevel::Vref5v0,
                _ => v1::VrefLevel::Vref3v3,
            };
            match action.as_str() {
                "status" => println!("{}", serde_json::to_string_pretty(&client.dap_get_status().await?)?),
                "enable" | "disable" => {
                    let info = client
                        .dap_configure(&v1::DapConfig {
                            enabled: action == "enable",
                            swd_clock_hz: clock_hz,
                            vref: vref_lvl as i32,
                            target_uart_bridge: true,
                        })
                        .await?;
                    println!("{}", serde_json::to_string_pretty(&info)?);
                }
                "probe" => println!("{}", serde_json::to_string_pretty(&client.dap_probe_target().await?)?),
                "reset" | "halt" => {
                    let info = client
                        .dap_reset_target(&v1::DapResetRequest {
                            hold_in_reset: false,
                            halt_after_reset: action == "halt",
                        })
                        .await?;
                    println!("{}", serde_json::to_string_pretty(&info)?);
                }
                "flash" => {
                    let mut bytes = Vec::new();
                    for i in (0..data_hex.len()).step_by(2) {
                        bytes.push(u8::from_str_radix(&data_hex[i..i + 2], 16)?);
                    }
                    let resp = client
                        .dap_flash_chunk(&v1::DapFlashRequest {
                            address: 0x0800_0000,
                            data: bytes,
                            erase_first: true,
                            verify: true,
                        })
                        .await?;
                    println!("{}", serde_json::to_string_pretty(&resp)?);
                }
                other => return Err(anyhow!("unknown dap action '{other}'")),
            }
        }
        Cmd::Fw {
            action,
            file,
            data_hex,
            target,
            version,
            reboot,
            disable,
        } => match action.as_str() {
            "info" => println!(
                "{}",
                serde_json::to_string_pretty(&client.fw_get_info().await?)?
            ),
            "update" => {
                let bytes = if let Some(path) = file {
                    std::fs::read(&path)?
                } else {
                    let mut b = Vec::new();
                    for i in (0..data_hex.len()).step_by(2) {
                        b.push(u8::from_str_radix(&data_hex[i..i + 2], 16)?);
                    }
                    b
                };
                let staging = match target.as_str() {
                    "qspi" => v1::FirmwareStagingTarget::StagingQspiExt,
                    _ => v1::FirmwareStagingTarget::StagingInternalSlot1,
                };
                let st = client
                    .fw_stream_image(&bytes, &version, staging, reboot, true)
                    .await?;
                println!("{}", serde_json::to_string_pretty(&st)?);
            }
            "confirm" => println!(
                "{}",
                serde_json::to_string_pretty(&client.fw_confirm_image().await?)?
            ),
            "msc" => {
                let st = client
                    .fw_enter_msc(&v1::FirmwareMscRequest {
                        enable: !disable,
                        mount_readonly: false,
                    })
                    .await?;
                println!("{}", serde_json::to_string_pretty(&st)?);
            }
            other => return Err(anyhow!("unknown fw action '{other}'")),
        },
        Cmd::App { .. } | Cmd::Sump { .. } | Cmd::Bp { raw_tcp: true, .. } => unreachable!(),
    }

    Ok(())
}
