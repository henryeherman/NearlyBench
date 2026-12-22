// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

use anyhow::{anyhow, Result};
use clap::{Parser, Subcommand};
use nearlybench_core::analysis::{decode_samples_volts, top_spectral_peaks};
use nearlybench_core::sump::{bus_pirate_tcp_cmd, sump_probe_and_capture};
use nearlybench_core::{sim_v1, v1, NearlyBenchClient};

#[derive(Parser)]
#[command(name = "nb", about = "NearlyBench Instrument CLI (QEMU & Hardware)")]
struct Cli {
    /// Pigweed RPC TCP address (QEMU UART1)
    #[arg(long, default_value = "127.0.0.1:4441")]
    rpc: String,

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
enum Cmd {
    /// Query firmware & device capabilities
    Info,
    /// Ping RPC endpoint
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
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.cmd {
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
        Cmd::Info => println!("{}", serde_json::to_string_pretty(&client.get_device_info().await?)?),
        Cmd::Ping { seq } => println!("{}", serde_json::to_string_pretty(&client.ping(seq).await?)?),
        Cmd::Scope { rate, samples, fft } => {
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
                    trigger: None,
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
            let mut out = serde_json::json!({
                "frame_id": frame.frame_id,
                "sample_rate_hz": frame.sample_rate_hz,
                "ch1_stats": frame.ch1_stats,
                "ch2_stats": frame.ch2_stats,
            });
            if fft {
                out["ch1_fft_peaks"] =
                    serde_json::to_value(top_spectral_peaks(&ch1_v, frame.sample_rate_hz, 3))?;
                out["ch2_fft_peaks"] =
                    serde_json::to_value(top_spectral_peaks(&ch2_v, frame.sample_rate_hz, 3))?;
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
        Cmd::Bist => println!("{}", serde_json::to_string_pretty(&client.run_self_test().await?)?),
        Cmd::Cal => println!("{}", serde_json::to_string_pretty(&client.run_self_calibration().await?)?),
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
        Cmd::Sump { .. } | Cmd::Bp { raw_tcp: true, .. } => unreachable!(),
    }

    Ok(())
}
