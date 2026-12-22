// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Background Tokio RPC worker thread keeping the egui render loop 100% non-blocking.

use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use anyhow::Result;
use nearlybench_core::analysis::{
    compute_spectrum_dbv, decode_samples_volts, estimate_bode_point, logspace_hz, BodePoint,
};
use nearlybench_core::{sim_v1, v1, NearlyBenchClient};

#[derive(Debug, Clone)]
pub enum AppCommand {
    Connect(String),
    SetRunning(bool),
    SingleCapture,
    ConfigureScope(v1::ScopeConfig),
    SetAwg(v1::AwgChannelConfig),
    SetPsu(v1::RailSetpoints),
    SetDmmMode(v1::DmmMode),
    RunBist,
    RunSelfCal,
    BusPirateCmd(String),
    RunBodeSweep {
        f_start: f64,
        f_stop: f64,
        steps: usize,
        vpp: f32,
    },
    SimConfigureDut(sim_v1::SimBenchConfig),
    SimInjectFault(sim_v1::FaultInjection),
}

#[derive(Debug, Clone)]
pub struct ScopeSnapshot {
    pub frame: v1::ScopeFrame,
    pub ch1_time_ms: Vec<[f64; 2]>,
    pub ch2_time_ms: Vec<[f64; 2]>,
    pub ch1_fft_dbv: Vec<[f64; 2]>,
    pub ch2_fft_dbv: Vec<[f64; 2]>,
}

#[derive(Debug, Clone)]
pub enum AppEvent {
    Connected {
        addr: String,
        info: v1::DeviceInfo,
    },
    Disconnected(String),
    ScopeData(ScopeSnapshot),
    AwgState(v1::AwgState),
    PsuTelemetry(v1::PowerTelemetry),
    DmmReading(v1::DmmReading),
    BistReport(v1::SelfTestReport),
    CalData(v1::CalibrationData),
    BusPirateReply {
        cmd: String,
        output: String,
    },
    BodePoint {
        index: usize,
        total: usize,
        point: BodePoint,
    },
    BodeDone(Vec<BodePoint>),
    SimState(sim_v1::SimBenchState),
    Status(String),
}

fn build_scope_snapshot(frame: v1::ScopeFrame) -> ScopeSnapshot {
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
    let dt_ms = 1000.0 / (frame.sample_rate_hz.max(1) as f64);
    let ch1_time_ms = ch1_v
        .iter()
        .enumerate()
        .map(|(i, &v)| [i as f64 * dt_ms, v])
        .collect();
    let ch2_time_ms = ch2_v
        .iter()
        .enumerate()
        .map(|(i, &v)| [i as f64 * dt_ms, v])
        .collect();
    let ch1_fft_dbv = compute_spectrum_dbv(&ch1_v, frame.sample_rate_hz);
    let ch2_fft_dbv = compute_spectrum_dbv(&ch2_v, frame.sample_rate_hz);

    ScopeSnapshot {
        frame,
        ch1_time_ms,
        ch2_time_ms,
        ch1_fft_dbv,
        ch2_fft_dbv,
    }
}

/// Runs a logarithmic Bode frequency sweep on AWG1 -> CH1 (ref) / CH2 (DUT output).
pub async fn run_bode_sweep(
    client: &NearlyBenchClient,
    f_start: f64,
    f_stop: f64,
    steps: usize,
    vpp: f32,
    mut on_point: impl FnMut(usize, usize, BodePoint),
) -> Result<Vec<BodePoint>> {
    let freqs = logspace_hz(f_start, f_stop, steps);
    let total = freqs.len();
    let mut results = Vec::with_capacity(total);

    for (idx, freq) in freqs.into_iter().enumerate() {
        // Choose sample rate so 256 samples capture ~6 full sine cycles at `freq`
        let target_rate = (freq * 42.0).clamp(5_000.0, 4_000_000.0) as u32;
        client
            .awg_set_channel(&v1::AwgChannelConfig {
                channel: 0,
                enabled: true,
                waveform: v1::WaveformType::WaveformSine as i32,
                frequency_hz: freq as f32,
                amplitude_vpp: vpp,
                offset_v: 0.0,
                phase_deg: 0.0,
                duty_cycle: 0.5,
            })
            .await?;

        client
            .scope_configure(&v1::ScopeConfig {
                sample_rate_hz: target_rate,
                record_length: 256,
                mode: v1::AcquisitionMode::AcqModeBurst as i32,
                ch1: Some(v1::ScopeChannelConfig {
                    enabled: true,
                    vertical_scale_v_per_div: (vpp * 0.25).max(0.5),
                    ..Default::default()
                }),
                ch2: Some(v1::ScopeChannelConfig {
                    enabled: true,
                    vertical_scale_v_per_div: (vpp * 0.25).max(0.5),
                    ..Default::default()
                }),
                trigger: None,
            })
            .await?;

        let frame = client
            .scope_capture(&v1::CaptureRequest {
                channel_mask: 3,
                num_samples: 256,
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
        let pt = estimate_bode_point(&ch1_v, &ch2_v, frame.sample_rate_hz, freq);
        on_point(idx + 1, total, pt.clone());
        results.push(pt);
    }

    Ok(results)
}

/// Estimates the -3 dB cutoff frequency from a low-pass Bode sweep (linear interpolation).
pub fn estimate_cutoff_3db_hz(points: &[BodePoint]) -> Option<f64> {
    if points.len() < 2 {
        return None;
    }
    let ref_db = points[0].gain_db;
    let target_db = ref_db - 3.0103;
    for w in points.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        if a.gain_db >= target_db && b.gain_db <= target_db {
            let denom = b.gain_db - a.gain_db;
            if denom.abs() < 1e-9 {
                return Some(a.freq_hz);
            }
            let t = (target_db - a.gain_db) / denom;
            let log_f = a.freq_hz.log10() + t * (b.freq_hz.log10() - a.freq_hz.log10());
            return Some(10f64.powf(log_f));
        }
    }
    None
}

/// Spawns the dedicated background Tokio worker handling all Pigweed RPC calls.
pub fn spawn_worker(
    initial_addr: String,
    cmd_rx: Receiver<AppCommand>,
    evt_tx: Sender<AppEvent>,
) {
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");

        rt.block_on(async move {
            let mut client: Option<NearlyBenchClient> = None;
            let mut running = true;
            let mut record_len = 256u32;
            let mut poll_tick = 0u32;

            // Attempt initial connection automatically
            try_connect(&initial_addr, &mut client, &evt_tx).await;

            loop {
                // Drain all pending UI commands first
                while let Ok(cmd) = cmd_rx.try_recv() {
                    match cmd {
                        AppCommand::Connect(addr) => {
                            try_connect(&addr, &mut client, &evt_tx).await;
                        }
                        AppCommand::SetRunning(r) => {
                            running = r;
                        }
                        AppCommand::SingleCapture => {
                            if let Some(c) = &client {
                                if let Ok(f) = c
                                    .scope_capture(&v1::CaptureRequest {
                                        channel_mask: 3,
                                        num_samples: record_len,
                                    })
                                    .await
                                {
                                    let _ = evt_tx.send(AppEvent::ScopeData(build_scope_snapshot(f)));
                                }
                            }
                        }
                        AppCommand::ConfigureScope(cfg) => {
                            record_len = cfg.record_length.clamp(32, 512);
                            if let Some(c) = &client {
                                match c.scope_configure(&cfg).await {
                                    Ok(st) => {
                                        let _ = evt_tx.send(AppEvent::Status(format!(
                                            "Scope: {} Hz, {} samples ({})",
                                            st.actual_sample_rate_hz,
                                            st.actual_record_length,
                                            st.message
                                        )));
                                    }
                                    Err(e) => {
                                        let _ = evt_tx.send(AppEvent::Status(format!("Scope err: {e}")));
                                    }
                                }
                            }
                        }
                        AppCommand::SetAwg(cfg) => {
                            if let Some(c) = &client {
                                match c.awg_set_channel(&cfg).await {
                                    Ok(_) => {
                                        if let Ok(st) = c.awg_get_state().await {
                                            let _ = evt_tx.send(AppEvent::AwgState(st));
                                        }
                                    }
                                    Err(e) => {
                                        let _ = evt_tx.send(AppEvent::Status(format!("AWG err: {e}")));
                                    }
                                }
                            }
                        }
                        AppCommand::SetPsu(sp) => {
                            if let Some(c) = &client {
                                match c.psu_set_rails(&sp).await {
                                    Ok(t) => {
                                        let _ = evt_tx.send(AppEvent::PsuTelemetry(t));
                                    }
                                    Err(e) => {
                                        let _ = evt_tx.send(AppEvent::Status(format!("PSU err: {e}")));
                                    }
                                }
                            }
                        }
                        AppCommand::SetDmmMode(mode) => {
                            if let Some(c) = &client {
                                if let Ok(r) = c
                                    .dmm_configure(&v1::DmmConfig {
                                        mode: mode as i32,
                                        auto_range: true,
                                        manual_range_idx: 0,
                                    })
                                    .await
                                {
                                    let _ = evt_tx.send(AppEvent::DmmReading(r));
                                }
                            }
                        }
                        AppCommand::RunBist => {
                            if let Some(c) = &client {
                                match c.run_self_test().await {
                                    Ok(rep) => {
                                        let _ = evt_tx.send(AppEvent::BistReport(rep));
                                    }
                                    Err(e) => {
                                        let _ = evt_tx.send(AppEvent::Status(format!("BIST err: {e}")));
                                    }
                                }
                            }
                        }
                        AppCommand::RunSelfCal => {
                            if let Some(c) = &client {
                                match c.run_self_calibration().await {
                                    Ok(cal) => {
                                        let _ = evt_tx.send(AppEvent::CalData(cal));
                                    }
                                    Err(e) => {
                                        let _ = evt_tx.send(AppEvent::Status(format!("Cal err: {e}")));
                                    }
                                }
                            }
                        }
                        AppCommand::BusPirateCmd(line) => {
                            if let Some(c) = &client {
                                match c.bus_pirate_exec(&line).await {
                                    Ok(r) => {
                                        let _ = evt_tx.send(AppEvent::BusPirateReply {
                                            cmd: line,
                                            output: r.output,
                                        });
                                    }
                                    Err(e) => {
                                        let _ = evt_tx.send(AppEvent::Status(format!("BP err: {e}")));
                                    }
                                }
                            }
                        }
                        AppCommand::RunBodeSweep {
                            f_start,
                            f_stop,
                            steps,
                            vpp,
                        } => {
                            if let Some(c) = &client {
                                let _ = evt_tx.send(AppEvent::Status(format!(
                                    "Running Bode sweep {f_start:.0} Hz -> {f_stop:.0} Hz ({steps} pts)..."
                                )));
                                match run_bode_sweep(c, f_start, f_stop, steps, vpp, |i, n, pt| {
                                    let _ = evt_tx.send(AppEvent::BodePoint {
                                        index: i,
                                        total: n,
                                        point: pt,
                                    });
                                })
                                .await
                                {
                                    Ok(pts) => {
                                        let _ = evt_tx.send(AppEvent::BodeDone(pts));
                                    }
                                    Err(e) => {
                                        let _ = evt_tx.send(AppEvent::Status(format!("Bode err: {e}")));
                                    }
                                }
                            }
                        }
                        AppCommand::SimConfigureDut(cfg) => {
                            if let Some(c) = &client {
                                if let Ok(st) = c.sim_configure_bench(&cfg).await {
                                    let _ = evt_tx.send(AppEvent::SimState(st));
                                }
                            }
                        }
                        AppCommand::SimInjectFault(faults) => {
                            if let Some(c) = &client {
                                if let Ok(st) = c.sim_inject_fault(&faults).await {
                                    let _ = evt_tx.send(AppEvent::SimState(st));
                                }
                            }
                        }
                    }
                }

                // Periodic live capture & telemetry refresh
                if let Some(c) = &client {
                    if running {
                        match c
                            .scope_capture(&v1::CaptureRequest {
                                channel_mask: 3,
                                num_samples: record_len,
                            })
                            .await
                        {
                            Ok(frame) => {
                                let _ = evt_tx
                                    .send(AppEvent::ScopeData(build_scope_snapshot(frame)));
                            }
                            Err(e) => {
                                client = None;
                                let _ = evt_tx.send(AppEvent::Disconnected(format!("{e}")));
                                continue;
                            }
                        }
                    }

                    // Refresh PSU + DMM every 4th tick (~3 Hz)
                    poll_tick = poll_tick.wrapping_add(1);
                    if poll_tick % 4 == 0 {
                        if let Ok(t) = c.psu_get_telemetry().await {
                            let _ = evt_tx.send(AppEvent::PsuTelemetry(t));
                        }
                        if let Ok(d) = c.dmm_measure().await {
                            let _ = evt_tx.send(AppEvent::DmmReading(d));
                        }
                    }
                }

                tokio::time::sleep(Duration::from_millis(80)).await;
            }
        });
    });
}

async fn try_connect(
    addr: &str,
    client_slot: &mut Option<NearlyBenchClient>,
    evt_tx: &Sender<AppEvent>,
) {
    match NearlyBenchClient::connect_tcp(addr).await {
        Ok(c) => match c.get_device_info().await {
            Ok(info) => {
                let _ = evt_tx.send(AppEvent::Connected {
                    addr: addr.to_string(),
                    info: info.clone(),
                });
                if let Ok(awg) = c.awg_get_state().await {
                    let _ = evt_tx.send(AppEvent::AwgState(awg));
                }
                if let Ok(psu) = c.psu_get_telemetry().await {
                    let _ = evt_tx.send(AppEvent::PsuTelemetry(psu));
                }
                if let Ok(cal) = c.get_calibration().await {
                    let _ = evt_tx.send(AppEvent::CalData(cal));
                }
                if info.is_simulator {
                    if let Ok(sim) = c.sim_get_state().await {
                        let _ = evt_tx.send(AppEvent::SimState(sim));
                    }
                }
                *client_slot = Some(c);
            }
            Err(e) => {
                *client_slot = None;
                let _ = evt_tx.send(AppEvent::Disconnected(format!("RPC handshake failed: {e}")));
            }
        },
        Err(e) => {
            *client_slot = None;
            let _ = evt_tx.send(AppEvent::Disconnected(format!("Connect failed: {e}")));
        }
    }
}
