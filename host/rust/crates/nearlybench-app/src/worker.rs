// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Background Tokio worker owning the single hardware/QEMU RPC connection
// (eliminating USB bus contention) AND hosting the nb-app live control RPC server.

use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use anyhow::{anyhow, Result};
use nearlybench_core::analysis::{
    compute_math_waveform, compute_spectrum_dbv, compute_waveform_stats, decode_samples_volts,
    estimate_bode_point, logspace_hz, top_spectral_peaks, BodePoint, MathConfig,
    RollingStatsTracker,
};
use nearlybench_core::{sim_v1, v1, NearlyBenchClient};
use serde_json::{json, Value};
use tokio::sync::oneshot;
use tracing::{info, warn};

use crate::control_rpc::{build_control_router, ControlCtx};
use crate::state::{ActiveTab, ScopeSummary, SharedState, TeachingBanner};

pub type RpcReply = Option<oneshot::Sender<Result<Value>>>;

#[derive(Debug)]
pub enum AppCommand {
    Connect(String),
    SetTab {
        tab: ActiveTab,
        reply: RpcReply,
    },
    SetRunning(bool),
    SetRunningRemote {
        running: bool,
        show_fft: Option<bool>,
        reply: RpcReply,
    },
    SingleCapture {
        include_samples: bool,
        reply: RpcReply,
    },
    ConfigureScope {
        cfg: v1::ScopeConfig,
        reply: RpcReply,
    },
    ConfigureMath {
        cfg: MathConfig,
        reset_stats: bool,
        reply: RpcReply,
    },
    ResetScopeStats {
        reply: RpcReply,
    },
    SetAwg {
        cfg: v1::AwgChannelConfig,
        reply: RpcReply,
    },
    SetPsu {
        sp: v1::RailSetpoints,
        reply: RpcReply,
    },
    SetDmmMode {
        mode: v1::DmmMode,
        reply: RpcReply,
    },
    RunBist {
        reply: RpcReply,
    },
    RunSelfCal {
        reply: RpcReply,
    },
    BusPirateCmd {
        cmd: String,
        reply: RpcReply,
    },
    RunBodeSweep {
        f_start: f64,
        f_stop: f64,
        steps: usize,
        vpp: f32,
        reply: RpcReply,
    },
    SimConfigureDut {
        cfg: sim_v1::SimBenchConfig,
        reply: RpcReply,
    },
    SimInjectFault {
        faults: sim_v1::FaultInjection,
        reply: RpcReply,
    },
    DapConfigure {
        cfg: v1::DapConfig,
        reply: RpcReply,
    },
    DapProbe {
        reply: RpcReply,
    },
    DapReset {
        req: v1::DapResetRequest,
        reply: RpcReply,
    },
    DapFlash {
        req: v1::DapFlashRequest,
        reply: RpcReply,
    },
    FwGetInfo {
        reply: RpcReply,
    },
    FwUpdate {
        image: Vec<u8>,
        target_version: String,
        target: v1::FirmwareStagingTarget,
        reboot_immediately: bool,
        test_upgrade: bool,
        reply: RpcReply,
    },
    FwConfirm {
        reply: RpcReply,
    },
    FwEnterMsc {
        req: v1::FirmwareMscRequest,
        reply: RpcReply,
    },
    SetTeachingBanner {
        banner: Option<TeachingBanner>,
        reply: RpcReply,
    },
    FocusSelfTestStep {
        kind: String,
        step_index: usize,
        switch_tab: bool,
        teach_mode: Option<bool>,
        banner: Option<TeachingBanner>,
        reply: RpcReply,
    },
}

#[derive(Debug, Clone)]
pub struct ScopeSnapshot {
    pub frame: v1::ScopeFrame,
    pub summary: ScopeSummary,
    pub ch1_time_ms: Vec<[f64; 2]>,
    pub ch2_time_ms: Vec<[f64; 2]>,
    pub math_time_ms: Vec<[f64; 2]>,
    pub ch1_fft_dbv: Vec<[f64; 2]>,
    pub ch2_fft_dbv: Vec<[f64; 2]>,
    pub math_fft_dbv: Vec<[f64; 2]>,
}

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum AppEvent {
    Connected {
        addr: String,
        info: v1::DeviceInfo,
    },
    Disconnected(String),
    SyncTab(ActiveTab),
    SyncRunning {
        running: bool,
        show_fft: Option<bool>,
    },
    SyncScopeConfig(v1::ScopeConfig),
    SyncMathConfig(MathConfig),
    ScopeData(ScopeSnapshot),
    AwgState(v1::AwgState),
    SyncPsuSetpoints(v1::RailSetpoints),
    PsuTelemetry(v1::PowerTelemetry),
    DmmReading(v1::DmmReading),
    BistReport(v1::SelfTestReport),
    CalData(v1::CalibrationData),
    BusPirateReply {
        cmd: String,
        output: String,
    },
    BodeStarted {
        f_start: f64,
        f_stop: f64,
        steps: usize,
        vpp: f32,
    },
    BodePoint {
        index: usize,
        total: usize,
        point: BodePoint,
    },
    BodeDone(Vec<BodePoint>),
    DapStatus(v1::DapTargetInfo),
    FwInfo(v1::FirmwareInfo),
    SimState(sim_v1::SimBenchState),
    TeachingBanner(Option<TeachingBanner>),
    SyncSelfTestFocus {
        kind: String,
        step_index: usize,
        teach_mode: Option<bool>,
    },
    RemoteActivity(String),
    Status(String),
}

struct ScopeStatsTrackers {
    ch1: RollingStatsTracker,
    ch2: RollingStatsTracker,
    math: RollingStatsTracker,
}

impl ScopeStatsTrackers {
    fn new() -> Self {
        Self {
            ch1: RollingStatsTracker::default(),
            ch2: RollingStatsTracker::default(),
            math: RollingStatsTracker::default(),
        }
    }

    fn reset_all(&mut self) {
        self.ch1.reset();
        self.ch2.reset();
        self.math.reset();
    }
}

fn build_scope_snapshot(
    frame: v1::ScopeFrame,
    math_cfg: &MathConfig,
    trackers: &mut ScopeStatsTrackers,
    record_rolling: bool,
) -> ScopeSnapshot {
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
    let trig_offset = if frame.triggered {
        frame.trigger_index as f64
    } else {
        0.0
    };
    let ch1_time_ms = ch1_v
        .iter()
        .enumerate()
        .map(|(i, &v)| [(i as f64 - trig_offset) * dt_ms, v])
        .collect();
    let ch2_time_ms = ch2_v
        .iter()
        .enumerate()
        .map(|(i, &v)| [(i as f64 - trig_offset) * dt_ms, v])
        .collect();
    let ch1_fft_dbv = compute_spectrum_dbv(&ch1_v, frame.sample_rate_hz);
    let ch2_fft_dbv = compute_spectrum_dbv(&ch2_v, frame.sample_rate_hz);

    let ch1_ext_stats = (!ch1_v.is_empty())
        .then(|| compute_waveform_stats(&ch1_v, frame.sample_rate_hz, "V"));
    let ch2_ext_stats = (!ch2_v.is_empty())
        .then(|| compute_waveform_stats(&ch2_v, frame.sample_rate_hz, "V"));

    let (math_time_ms, math_fft_dbv, math_stats, math_fft_peaks) = if math_cfg.enabled {
        let math_v = compute_math_waveform(&ch1_v, &ch2_v, frame.sample_rate_hz, math_cfg);
        let m_time: Vec<[f64; 2]> = math_v
            .iter()
            .enumerate()
            .map(|(i, &v)| [(i as f64 - trig_offset) * dt_ms, v])
            .collect();
        let m_fft = compute_spectrum_dbv(&math_v, frame.sample_rate_hz);
        let m_peaks = top_spectral_peaks(&math_v, frame.sample_rate_hz, 3);
        let m_stats = (!math_v.is_empty()).then(|| {
            compute_waveform_stats(&math_v, frame.sample_rate_hz, math_cfg.effective_unit())
        });
        (m_time, m_fft, m_stats, m_peaks)
    } else {
        (Vec::new(), Vec::new(), None, Vec::new())
    };

    if record_rolling {
        if let Some(st) = &ch1_ext_stats {
            trackers.ch1.push(st);
        }
        if let Some(st) = &ch2_ext_stats {
            trackers.ch2.push(st);
        }
        if let Some(st) = &math_stats {
            trackers.math.push(st);
        }
    }

    let summary = ScopeSummary {
        frame_id: frame.frame_id,
        timestamp_ms: frame.timestamp_ms,
        sample_rate_hz: frame.sample_rate_hz,
        num_samples: ch1_v.len().max(ch2_v.len()),
        triggered: frame.triggered,
        trigger_index: frame.trigger_index,
        internal_loopback: frame.internal_loopback,
        ch1_stats: frame.ch1_stats,
        ch2_stats: frame.ch2_stats,
        ch1_ext_stats,
        ch2_ext_stats,
        math_enabled: math_cfg.enabled,
        math_op: math_cfg.op.as_str().to_string(),
        math_stats,
        ch1_rolling: trackers.ch1.summary(),
        ch2_rolling: trackers.ch2.summary(),
        math_rolling: if math_cfg.enabled {
            trackers.math.summary()
        } else {
            None
        },
        ch1_fft_peaks: top_spectral_peaks(&ch1_v, frame.sample_rate_hz, 3),
        ch2_fft_peaks: top_spectral_peaks(&ch2_v, frame.sample_rate_hz, 3),
        math_fft_peaks,
    };

    ScopeSnapshot {
        frame,
        summary,
        ch1_time_ms,
        ch2_time_ms,
        math_time_ms,
        ch1_fft_dbv,
        ch2_fft_dbv,
        math_fft_dbv,
    }
}

fn dmm_mode_name(m: i32) -> &'static str {
    match v1::DmmMode::try_from(m) {
        Ok(v1::DmmMode::DmmVoltsDc) => "volts_dc",
        Ok(v1::DmmMode::DmmVoltsAc) => "volts_ac",
        Ok(v1::DmmMode::DmmOhms) => "ohms",
        Ok(v1::DmmMode::DmmDiode) => "diode",
        Ok(v1::DmmMode::DmmContinuity) => "continuity",
        Err(_) => "volts_dc",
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
                internal_loopback: false,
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

/// Estimates the -3 dB cutoff frequency from a low-pass Bode sweep.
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

fn reply_ok(reply: RpcReply, val: Value) {
    if let Some(tx) = reply {
        let _ = tx.send(Ok(val));
    }
}

fn reply_err(reply: RpcReply, err: anyhow::Error) {
    if let Some(tx) = reply {
        let _ = tx.send(Err(err));
    }
}

/// Runs the worker loop (and embedded Axum control RPC server if `control_bind` is non-empty).
pub async fn run_worker_async(
    initial_addr: String,
    control_bind: String,
    shared: SharedState,
    cmd_tx_for_rpc: Sender<AppCommand>,
    cmd_rx: Receiver<AppCommand>,
    evt_tx: Option<Sender<AppEvent>>,
    repaint_cb: Option<Box<dyn Fn() + Send + Sync>>,
) {
    let emit = |evt: AppEvent| {
        if let Some(tx) = &evt_tx {
            let _ = tx.send(evt);
        }
        if let Some(cb) = &repaint_cb {
            cb();
        }
    };

    if !control_bind.is_empty() {
        let ctx = ControlCtx {
            shared: shared.clone(),
            cmd_tx: cmd_tx_for_rpc,
        };
        let app = build_control_router(ctx);
        match tokio::net::TcpListener::bind(&control_bind).await {
            Ok(listener) => {
                info!(
                    "nb-app Live Control RPC listening on http://{control_bind}/rpc (state: /api/v1/state, SSE: /api/v1/events)"
                );
                tokio::spawn(async move {
                    if let Err(e) = axum::serve(listener, app).await {
                        warn!("nb-app control HTTP server error: {e}");
                    }
                });
            }
            Err(e) => {
                warn!("Could not bind nb-app control RPC on {control_bind}: {e}");
            }
        }
    }

    let mut client: Option<NearlyBenchClient> = None;
    let mut running = true;
    let mut record_len = 256u32;
    let mut trig_mode = v1::TriggerMode::TriggerAuto;
    let mut math_cfg = MathConfig::default();
    let mut stats_trackers = ScopeStatsTrackers::new();
    let mut last_raw_frame: Option<v1::ScopeFrame> = None;
    let mut poll_tick = 0u32;

    try_connect(&initial_addr, &mut client, &shared, &emit).await;

    loop {
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                AppCommand::Connect(addr) => {
                    try_connect(&addr, &mut client, &shared, &emit).await;
                }
                AppCommand::SetTab { tab, reply } => {
                    shared.update(|s| s.active_tab = tab);
                    if reply.is_some() {
                        let note = format!("[RPC] Switched view -> {tab:?}");
                        shared.push_remote_activity(note.clone());
                        emit(AppEvent::RemoteActivity(note));
                    }
                    emit(AppEvent::SyncTab(tab));
                    reply_ok(reply, json!({ "active_tab": tab }));
                }
                AppCommand::SetRunning(r) => {
                    running = r;
                    shared.update(|s| s.running = r);
                }
                AppCommand::SetRunningRemote {
                    running: r,
                    show_fft,
                    reply,
                } => {
                    running = r;
                    shared.update(|s| {
                        s.running = r;
                        if let Some(f) = show_fft {
                            s.show_fft = f;
                        }
                    });
                    let note = format!("[RPC] Scope {}", if r { "RUN" } else { "STOP" });
                    shared.push_remote_activity(note.clone());
                    emit(AppEvent::RemoteActivity(note));
                    emit(AppEvent::SyncRunning {
                        running: r,
                        show_fft,
                    });
                    reply_ok(reply, json!({ "running": r, "show_fft": show_fft }));
                }
                AppCommand::SingleCapture {
                    include_samples,
                    reply,
                } => {
                    let Some(c) = &client else {
                        reply_err(reply, anyhow!("Not connected to NearlyBench"));
                        continue;
                    };
                    match c
                        .scope_capture(&v1::CaptureRequest {
                            channel_mask: 3,
                            num_samples: record_len,
                        })
                        .await
                    {
                        Ok(f) => {
                            last_raw_frame = Some(f.clone());
                            let snap =
                                build_scope_snapshot(f, &math_cfg, &mut stats_trackers, true);
                            let mut summary_val =
                                serde_json::to_value(&snap.summary).unwrap_or_else(|_| json!({}));
                            if include_samples {
                                if let Some(obj) = summary_val.as_object_mut() {
                                    let ch1_v: Vec<f64> =
                                        snap.ch1_time_ms.iter().map(|p| p[1]).collect();
                                    let ch2_v: Vec<f64> =
                                        snap.ch2_time_ms.iter().map(|p| p[1]).collect();
                                    obj.insert("ch1_volts".to_string(), json!(ch1_v));
                                    obj.insert("ch2_volts".to_string(), json!(ch2_v));
                                    if !snap.math_time_ms.is_empty() {
                                        let math_v: Vec<f64> =
                                            snap.math_time_ms.iter().map(|p| p[1]).collect();
                                        obj.insert("math_volts".to_string(), json!(math_v));
                                    }
                                }
                            }
                            shared.update(|s| {
                                if snap.summary.sample_rate_hz > 0 {
                                    s.scope_rate_hz = snap.summary.sample_rate_hz;
                                }
                                s.scope_loopback = snap.summary.internal_loopback;
                                s.last_triggered = snap.summary.triggered;
                                s.stats_frames = stats_trackers.ch1.frames();
                                if snap.summary.num_samples > 0 {
                                    s.last_scope = Some(snap.summary.clone());
                                }
                            });
                            emit(AppEvent::ScopeData(snap));
                            reply_ok(reply, summary_val);
                        }
                        Err(e) => reply_err(reply, e),
                    }
                }
                AppCommand::ConfigureScope { cfg, reply } => {
                    record_len = cfg.record_length.clamp(16, 512);
                    if let Some(t) = &cfg.trigger {
                        if let Ok(m) = v1::TriggerMode::try_from(t.mode) {
                            trig_mode = m;
                        }
                    }
                    let is_remote = reply.is_some();
                    let Some(c) = &client else {
                        reply_err(reply, anyhow!("Not connected to NearlyBench"));
                        continue;
                    };
                    match c.scope_configure(&cfg).await {
                        Ok(st) => {
                            shared.update(|s| {
                                s.scope_rate_hz = st.actual_sample_rate_hz;
                                s.scope_samples = st.actual_record_length;
                                s.scope_loopback = st.internal_loopback;
                                if let Some(ch1) = &cfg.ch1 {
                                    s.ch1_enabled = ch1.enabled;
                                    s.ch1_ac = ch1.coupling == v1::Coupling::Ac as i32;
                                }
                                if let Some(ch2) = &cfg.ch2 {
                                    s.ch2_enabled = ch2.enabled;
                                    s.ch2_ac = ch2.coupling == v1::Coupling::Ac as i32;
                                }
                                if let Some(t) = &cfg.trigger {
                                    s.trigger_source = t.source_channel.min(1);
                                    s.trigger_level_v = t.level_v;
                                    if t.pre_trigger_percent > 0.0 {
                                        s.pre_trigger_percent = t.pre_trigger_percent;
                                    }
                                    s.trigger_holdoff_ms = (t.holdoff_s * 1000.0).max(0.0);
                                    s.trigger_mode = match v1::TriggerMode::try_from(t.mode) {
                                        Ok(v1::TriggerMode::TriggerNormal) => "normal",
                                        Ok(v1::TriggerMode::TriggerSingle) => "single",
                                        _ => "auto",
                                    }
                                    .to_string();
                                    s.trigger_edge = match v1::TriggerEdge::try_from(t.edge) {
                                        Ok(v1::TriggerEdge::TriggerFalling) => "falling",
                                        Ok(v1::TriggerEdge::TriggerEither) => "either",
                                        _ => "rising",
                                    }
                                    .to_string();
                                }
                            });
                            if is_remote {
                                let note = format!(
                                    "[RPC] Scope {} Hz, {} pts",
                                    st.actual_sample_rate_hz, st.actual_record_length
                                );
                                shared.push_remote_activity(note.clone());
                                emit(AppEvent::RemoteActivity(note));
                                emit(AppEvent::SyncScopeConfig(cfg));
                            }
                            emit(AppEvent::Status(format!(
                                "Scope: {} Hz, {} samples ({})",
                                st.actual_sample_rate_hz, st.actual_record_length, st.message
                            )));
                            reply_ok(reply, serde_json::to_value(st).unwrap_or_default());
                        }
                        Err(e) => {
                            emit(AppEvent::Status(format!("Scope err: {e}")));
                            reply_err(reply, e);
                        }
                    }
                }
                AppCommand::ConfigureMath {
                    cfg,
                    reset_stats,
                    reply,
                } => {
                    let op_changed = cfg.op != math_cfg.op
                        || (cfg.scale - math_cfg.scale).abs() > 1e-12
                        || (cfg.offset - math_cfg.offset).abs() > 1e-12;
                    math_cfg = cfg.clone();
                    if reset_stats {
                        stats_trackers.reset_all();
                    } else if op_changed {
                        stats_trackers.math.reset();
                    }
                    let is_remote = reply.is_some();
                    let recomputed = last_raw_frame.clone().map(|f| {
                        build_scope_snapshot(f, &math_cfg, &mut stats_trackers, false)
                    });
                    shared.update(|s| {
                        s.math = math_cfg.clone();
                        s.stats_frames = stats_trackers.ch1.frames();
                        if let Some(snap) = &recomputed {
                            s.last_scope = Some(snap.summary.clone());
                        }
                    });
                    if let Some(snap) = recomputed {
                        emit(AppEvent::ScopeData(snap));
                    }
                    if is_remote {
                        let note = format!(
                            "[RPC] Math {} ({})",
                            if math_cfg.enabled { "ON" } else { "OFF" },
                            math_cfg.op.display_label()
                        );
                        shared.push_remote_activity(note.clone());
                        emit(AppEvent::RemoteActivity(note));
                        emit(AppEvent::SyncMathConfig(math_cfg.clone()));
                    }
                    reply_ok(
                        reply,
                        json!({
                            "math": math_cfg,
                            "stats_frames": stats_trackers.ch1.frames(),
                        }),
                    );
                }
                AppCommand::ResetScopeStats { reply } => {
                    stats_trackers.reset_all();
                    let recomputed = last_raw_frame.clone().map(|f| {
                        build_scope_snapshot(f, &math_cfg, &mut stats_trackers, false)
                    });
                    shared.update(|s| {
                        s.stats_frames = 0;
                        if let Some(snap) = &recomputed {
                            s.last_scope = Some(snap.summary.clone());
                        }
                    });
                    if let Some(snap) = recomputed {
                        emit(AppEvent::ScopeData(snap));
                    }
                    if reply.is_some() {
                        let note = "[RPC] Reset oscilloscope rolling statistics".to_string();
                        shared.push_remote_activity(note.clone());
                        emit(AppEvent::RemoteActivity(note));
                    }
                    reply_ok(reply, json!({ "stats_frames": 0 }));
                }
                AppCommand::SetAwg { cfg, reply } => {
                    let is_remote = reply.is_some();
                    let Some(c) = &client else {
                        reply_err(reply, anyhow!("Not connected to NearlyBench"));
                        continue;
                    };
                    match c.awg_set_channel(&cfg).await {
                        Ok(status) => {
                            if let Ok(st) = c.awg_get_state().await {
                                shared.update(|s| {
                                    if let Some(c1) = &st.ch1 {
                                        s.awg[0] = *c1;
                                    }
                                    if let Some(c2) = &st.ch2 {
                                        s.awg[1] = *c2;
                                    }
                                });
                                emit(AppEvent::AwgState(st));
                            }
                            if is_remote {
                                let note = format!(
                                    "[RPC] AWG{} -> {:.1} Hz, {:.2} Vpp",
                                    cfg.channel + 1,
                                    cfg.frequency_hz,
                                    cfg.amplitude_vpp
                                );
                                shared.push_remote_activity(note.clone());
                                emit(AppEvent::RemoteActivity(note));
                            }
                            reply_ok(reply, serde_json::to_value(status).unwrap_or_default());
                        }
                        Err(e) => {
                            emit(AppEvent::Status(format!("AWG err: {e}")));
                            reply_err(reply, e);
                        }
                    }
                }
                AppCommand::SetPsu { sp, reply } => {
                    let is_remote = reply.is_some();
                    let Some(c) = &client else {
                        reply_err(reply, anyhow!("Not connected to NearlyBench"));
                        continue;
                    };
                    match c.psu_set_rails(&sp).await {
                        Ok(t) => {
                            shared.update(|s| s.psu_telemetry = Some(t.clone()));
                            if is_remote {
                                let note = if sp.clear_faults {
                                    "[RPC] PSU rails updated & faults cleared".to_string()
                                } else {
                                    "[RPC] PSU rails updated".to_string()
                                };
                                shared.push_remote_activity(note.clone());
                                emit(AppEvent::RemoteActivity(note));
                                emit(AppEvent::SyncPsuSetpoints(sp));
                            }
                            emit(AppEvent::PsuTelemetry(t.clone()));
                            reply_ok(reply, serde_json::to_value(t).unwrap_or_default());
                        }
                        Err(e) => {
                            emit(AppEvent::Status(format!("PSU err: {e}")));
                            reply_err(reply, e);
                        }
                    }
                }
                AppCommand::SetDmmMode { mode, reply } => {
                    let is_remote = reply.is_some();
                    let Some(c) = &client else {
                        reply_err(reply, anyhow!("Not connected to NearlyBench"));
                        continue;
                    };
                    match c
                        .dmm_configure(&v1::DmmConfig {
                            mode: mode as i32,
                            auto_range: true,
                            manual_range_idx: 0,
                        })
                        .await
                    {
                        Ok(r) => {
                            shared.update(|s| {
                                s.dmm_mode = dmm_mode_name(r.mode).to_string();
                                s.dmm_reading = Some(r.clone());
                            });
                            if is_remote {
                                let note = format!("[RPC] DMM -> {}", dmm_mode_name(r.mode));
                                shared.push_remote_activity(note.clone());
                                emit(AppEvent::RemoteActivity(note));
                            }
                            emit(AppEvent::DmmReading(r.clone()));
                            reply_ok(reply, serde_json::to_value(r).unwrap_or_default());
                        }
                        Err(e) => reply_err(reply, e),
                    }
                }
                AppCommand::RunBist { reply } => {
                    let is_remote = reply.is_some();
                    let Some(c) = &client else {
                        reply_err(reply, anyhow!("Not connected to NearlyBench"));
                        continue;
                    };
                    match c.run_self_test().await {
                        Ok(rep) => {
                            shared.update(|s| s.last_bist = Some(rep.clone()));
                            if is_remote {
                                let note = format!(
                                    "[RPC] BIST -> {}",
                                    if rep.all_passed { "PASS" } else { "FAIL" }
                                );
                                shared.push_remote_activity(note.clone());
                                emit(AppEvent::RemoteActivity(note));
                            }
                            emit(AppEvent::BistReport(rep.clone()));
                            reply_ok(reply, serde_json::to_value(rep).unwrap_or_default());
                        }
                        Err(e) => {
                            emit(AppEvent::Status(format!("BIST err: {e}")));
                            reply_err(reply, e);
                        }
                    }
                }
                AppCommand::RunSelfCal { reply } => {
                    let Some(c) = &client else {
                        reply_err(reply, anyhow!("Not connected to NearlyBench"));
                        continue;
                    };
                    match c.run_self_calibration().await {
                        Ok(cal) => {
                            shared.update(|s| s.last_cal = Some(cal));
                            emit(AppEvent::CalData(cal));
                            reply_ok(reply, serde_json::to_value(cal).unwrap_or_default());
                        }
                        Err(e) => {
                            emit(AppEvent::Status(format!("Cal err: {e}")));
                            reply_err(reply, e);
                        }
                    }
                }
                AppCommand::BusPirateCmd { cmd: line, reply } => {
                    let is_remote = reply.is_some();
                    let Some(c) = &client else {
                        reply_err(reply, anyhow!("Not connected to NearlyBench"));
                        continue;
                    };
                    match c.bus_pirate_exec(&line).await {
                        Ok(r) => {
                            shared.update(|s| {
                                s.bp_recent_log.push(format!("> {line}"));
                                for l in r.output.lines() {
                                    s.bp_recent_log.push(l.to_string());
                                }
                                if s.bp_recent_log.len() > 60 {
                                    let drop_n = s.bp_recent_log.len() - 60;
                                    s.bp_recent_log.drain(0..drop_n);
                                }
                            });
                            if is_remote {
                                let note = format!("[RPC] Bus Pirate: {line}");
                                shared.push_remote_activity(note.clone());
                                emit(AppEvent::RemoteActivity(note));
                            }
                            emit(AppEvent::BusPirateReply {
                                cmd: line,
                                output: r.output.clone(),
                            });
                            reply_ok(reply, serde_json::to_value(r).unwrap_or_default());
                        }
                        Err(e) => {
                            emit(AppEvent::Status(format!("BP err: {e}")));
                            reply_err(reply, e);
                        }
                    }
                }
                AppCommand::RunBodeSweep {
                    f_start,
                    f_stop,
                    steps,
                    vpp,
                    reply,
                } => {
                    let is_remote = reply.is_some();
                    let Some(c) = &client else {
                        reply_err(reply, anyhow!("Not connected to NearlyBench"));
                        continue;
                    };
                    shared.update(|s| {
                        s.bode_running = true;
                        s.bode_progress = (0, steps);
                        s.bode_points.clear();
                        s.bode_estimated_fc_hz = None;
                    });
                    emit(AppEvent::BodeStarted {
                        f_start,
                        f_stop,
                        steps,
                        vpp,
                    });
                    if is_remote {
                        let note = format!("[RPC] Bode sweep {f_start:.0}..{f_stop:.0} Hz");
                        shared.push_remote_activity(note.clone());
                        emit(AppEvent::RemoteActivity(note));
                    }
                    emit(AppEvent::Status(format!(
                        "Running Bode sweep {f_start:.0} Hz -> {f_stop:.0} Hz ({steps} pts)..."
                    )));
                    match run_bode_sweep(c, f_start, f_stop, steps, vpp, |i, n, pt| {
                        shared.update(|s| {
                            s.bode_progress = (i, n);
                            s.bode_points.push(pt.clone());
                        });
                        emit(AppEvent::BodePoint {
                            index: i,
                            total: n,
                            point: pt,
                        });
                    })
                    .await
                    {
                        Ok(pts) => {
                            let fc = estimate_cutoff_3db_hz(&pts);
                            shared.update(|s| {
                                s.bode_running = false;
                                s.bode_points = pts.clone();
                                s.bode_estimated_fc_hz = fc;
                            });
                            emit(AppEvent::BodeDone(pts.clone()));
                            reply_ok(
                                reply,
                                json!({
                                    "points_count": pts.len(),
                                    "estimated_fc_hz": fc,
                                    "points": pts,
                                }),
                            );
                        }
                        Err(e) => {
                            shared.update(|s| s.bode_running = false);
                            emit(AppEvent::Status(format!("Bode err: {e}")));
                            reply_err(reply, e);
                        }
                    }
                }
                AppCommand::SimConfigureDut { cfg, reply } => {
                    let is_remote = reply.is_some();
                    let Some(c) = &client else {
                        reply_err(reply, anyhow!("Not connected to NearlyBench"));
                        continue;
                    };
                    match c.sim_configure_bench(&cfg).await {
                        Ok(st) => {
                            shared.update(|s| s.sim_state = Some(st.clone()));
                            if is_remote {
                                let note = format!("[RPC] Virtual DUT updated (id={})", cfg.dut);
                                shared.push_remote_activity(note.clone());
                                emit(AppEvent::RemoteActivity(note));
                            }
                            emit(AppEvent::SimState(st.clone()));
                            reply_ok(reply, serde_json::to_value(st).unwrap_or_default());
                        }
                        Err(e) => reply_err(reply, e),
                    }
                }
                AppCommand::SimInjectFault { faults, reply } => {
                    let is_remote = reply.is_some();
                    let Some(c) = &client else {
                        reply_err(reply, anyhow!("Not connected to NearlyBench"));
                        continue;
                    };
                    match c.sim_inject_fault(&faults).await {
                        Ok(st) => {
                            shared.update(|s| s.sim_state = Some(st.clone()));
                            if is_remote {
                                let note = "[RPC] Updated virtual bench faults".to_string();
                                shared.push_remote_activity(note.clone());
                                emit(AppEvent::RemoteActivity(note));
                            }
                            emit(AppEvent::SimState(st.clone()));
                            reply_ok(reply, serde_json::to_value(st).unwrap_or_default());
                        }
                        Err(e) => reply_err(reply, e),
                    }
                }
                AppCommand::DapConfigure { cfg, reply } => {
                    let is_remote = reply.is_some();
                    let Some(c) = &client else {
                        reply_err(reply, anyhow!("Not connected to NearlyBench"));
                        continue;
                    };
                    match c.dap_configure(&cfg).await {
                        Ok(info) => {
                            shared.update(|s| s.dap_status = Some(info.clone()));
                            if is_remote {
                                let note = format!(
                                    "[RPC] CMSIS-DAP {} ({} kHz)",
                                    if cfg.enabled { "ON" } else { "OFF" },
                                    info.swd_clock_hz / 1000
                                );
                                shared.push_remote_activity(note.clone());
                                emit(AppEvent::RemoteActivity(note));
                            }
                            emit(AppEvent::DapStatus(info.clone()));
                            reply_ok(reply, serde_json::to_value(info).unwrap_or_default());
                        }
                        Err(e) => reply_err(reply, e),
                    }
                }
                AppCommand::DapProbe { reply } => {
                    let is_remote = reply.is_some();
                    let Some(c) = &client else {
                        reply_err(reply, anyhow!("Not connected to NearlyBench"));
                        continue;
                    };
                    match c.dap_probe_target().await {
                        Ok(info) => {
                            shared.update(|s| s.dap_status = Some(info.clone()));
                            if is_remote {
                                let note = format!(
                                    "[RPC] CMSIS-DAP Probe -> {}",
                                    if info.connected {
                                        format!("DPIDR {:#010x}", info.dpidr)
                                    } else {
                                        "No target".to_string()
                                    }
                                );
                                shared.push_remote_activity(note.clone());
                                emit(AppEvent::RemoteActivity(note));
                            }
                            emit(AppEvent::DapStatus(info.clone()));
                            reply_ok(reply, serde_json::to_value(info).unwrap_or_default());
                        }
                        Err(e) => reply_err(reply, e),
                    }
                }
                AppCommand::DapReset { req, reply } => {
                    let is_remote = reply.is_some();
                    let Some(c) = &client else {
                        reply_err(reply, anyhow!("Not connected to NearlyBench"));
                        continue;
                    };
                    match c.dap_reset_target(&req).await {
                        Ok(info) => {
                            shared.update(|s| s.dap_status = Some(info.clone()));
                            if is_remote {
                                let note = format!("[RPC] CMSIS-DAP Reset: {}", info.status_message);
                                shared.push_remote_activity(note.clone());
                                emit(AppEvent::RemoteActivity(note));
                            }
                            emit(AppEvent::DapStatus(info.clone()));
                            reply_ok(reply, serde_json::to_value(info).unwrap_or_default());
                        }
                        Err(e) => reply_err(reply, e),
                    }
                }
                AppCommand::DapFlash { req, reply } => {
                    let is_remote = reply.is_some();
                    let Some(c) = &client else {
                        reply_err(reply, anyhow!("Not connected to NearlyBench"));
                        continue;
                    };
                    match c.dap_flash_chunk(&req).await {
                        Ok(resp) => {
                            if let Ok(info) = c.dap_get_status().await {
                                shared.update(|s| s.dap_status = Some(info.clone()));
                                emit(AppEvent::DapStatus(info));
                            }
                            if is_remote {
                                let note = format!(
                                    "[RPC] CMSIS-DAP Flash {} B (CRC={:#010x})",
                                    resp.bytes_written, resp.crc32
                                );
                                shared.push_remote_activity(note.clone());
                                emit(AppEvent::RemoteActivity(note));
                            }
                            emit(AppEvent::Status(format!(
                                "CMSIS-DAP Flash: {} ({} B, CRC={:#010x})",
                                resp.message, resp.bytes_written, resp.crc32
                            )));
                            reply_ok(reply, serde_json::to_value(resp).unwrap_or_default());
                        }
                        Err(e) => reply_err(reply, e),
                    }
                }
                AppCommand::FwGetInfo { reply } => {
                    let Some(c) = &client else {
                        reply_err(reply, anyhow!("Not connected to NearlyBench"));
                        continue;
                    };
                    match c.fw_get_info().await {
                        Ok(info) => {
                            shared.update(|s| s.fw_info = Some(info.clone()));
                            emit(AppEvent::FwInfo(info.clone()));
                            reply_ok(reply, serde_json::to_value(info).unwrap_or_default());
                        }
                        Err(e) => reply_err(reply, e),
                    }
                }
                AppCommand::FwUpdate {
                    image,
                    target_version,
                    target,
                    reboot_immediately,
                    test_upgrade,
                    reply,
                } => {
                    let is_remote = reply.is_some();
                    let Some(c) = &client else {
                        reply_err(reply, anyhow!("Not connected to NearlyBench"));
                        continue;
                    };
                    match c
                        .fw_stream_image(
                            &image,
                            &target_version,
                            target,
                            reboot_immediately,
                            test_upgrade,
                        )
                        .await
                    {
                        Ok(st) => {
                            if let Ok(info) = c.fw_get_info().await {
                                shared.update(|s| s.fw_info = Some(info.clone()));
                                emit(AppEvent::FwInfo(info));
                            }
                            if is_remote {
                                let note = format!(
                                    "[RPC] FW OTA {} ({} B, CRC={:#010x})",
                                    target_version, st.bytes_staged, st.running_crc32
                                );
                                shared.push_remote_activity(note.clone());
                                emit(AppEvent::RemoteActivity(note));
                            }
                            emit(AppEvent::Status(format!("Firmware OTA: {}", st.message)));
                            reply_ok(reply, serde_json::to_value(st).unwrap_or_default());
                        }
                        Err(e) => reply_err(reply, e),
                    }
                }
                AppCommand::FwConfirm { reply } => {
                    let is_remote = reply.is_some();
                    let Some(c) = &client else {
                        reply_err(reply, anyhow!("Not connected to NearlyBench"));
                        continue;
                    };
                    match c.fw_confirm_image().await {
                        Ok(st) => {
                            if let Ok(info) = c.fw_get_info().await {
                                shared.update(|s| s.fw_info = Some(info.clone()));
                                emit(AppEvent::FwInfo(info));
                            }
                            if is_remote {
                                let note = format!("[RPC] FW Confirm: {}", st.message);
                                shared.push_remote_activity(note.clone());
                                emit(AppEvent::RemoteActivity(note));
                            }
                            emit(AppEvent::Status(format!("Firmware: {}", st.message)));
                            reply_ok(reply, serde_json::to_value(st).unwrap_or_default());
                        }
                        Err(e) => reply_err(reply, e),
                    }
                }
                AppCommand::FwEnterMsc { req, reply } => {
                    let is_remote = reply.is_some();
                    let Some(c) = &client else {
                        reply_err(reply, anyhow!("Not connected to NearlyBench"));
                        continue;
                    };
                    match c.fw_enter_msc(&req).await {
                        Ok(st) => {
                            if let Ok(info) = c.fw_get_info().await {
                                shared.update(|s| s.fw_info = Some(info.clone()));
                                emit(AppEvent::FwInfo(info));
                            }
                            if is_remote {
                                let note = format!(
                                    "[RPC] QSPI USB MSC {}",
                                    if req.enable { "ENABLED" } else { "DISABLED" }
                                );
                                shared.push_remote_activity(note.clone());
                                emit(AppEvent::RemoteActivity(note));
                            }
                            emit(AppEvent::Status(format!("QSPI MSC: {}", st.message)));
                            reply_ok(reply, serde_json::to_value(st).unwrap_or_default());
                        }
                        Err(e) => reply_err(reply, e),
                    }
                }
                AppCommand::SetTeachingBanner { banner, reply } => {
                    shared.update(|s| s.teaching_banner = banner.clone());
                    let note = match &banner {
                        Some(b) => format!("[Lesson] {}", b.title),
                        None => "[Lesson] Banner cleared".to_string(),
                    };
                    shared.push_remote_activity(note.clone());
                    emit(AppEvent::RemoteActivity(note));
                    emit(AppEvent::TeachingBanner(banner.clone()));
                    reply_ok(reply, json!({ "teaching_banner": banner }));
                }
                AppCommand::FocusSelfTestStep {
                    kind,
                    step_index,
                    switch_tab,
                    teach_mode,
                    banner,
                    reply,
                } => {
                    let is_cal = kind == "cal";
                    shared.update(|s| {
                        if switch_tab {
                            s.active_tab = ActiveTab::SelfTest;
                        }
                        if is_cal {
                            s.cal_step_idx = step_index;
                        } else {
                            s.self_test_selected_idx = step_index;
                        }
                        if let Some(tm) = teach_mode {
                            s.self_test_teach_mode = tm;
                        }
                        if let Some(b) = &banner {
                            s.teaching_banner = Some(b.clone());
                        }
                    });
                    if switch_tab {
                        emit(AppEvent::SyncTab(ActiveTab::SelfTest));
                    }
                    emit(AppEvent::SyncSelfTestFocus {
                        kind: kind.clone(),
                        step_index,
                        teach_mode,
                    });
                    if let Some(b) = banner {
                        emit(AppEvent::TeachingBanner(Some(b)));
                    }
                    let snap = shared.snapshot();
                    let step_json = if is_cal {
                        crate::self_test_guide::build_cal_step_json(&snap, step_index)
                    } else {
                        crate::self_test_guide::build_bist_step_json(&snap, step_index)
                    };
                    let note = format!(
                        "[AI Tutor] Explaining {} step {}: {}",
                        if is_cal { "Cal" } else { "BIST" },
                        step_index + 1,
                        step_json["title"].as_str().unwrap_or("")
                    );
                    shared.push_remote_activity(note.clone());
                    emit(AppEvent::RemoteActivity(note));
                    reply_ok(reply, step_json);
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
                        last_raw_frame = Some(frame.clone());
                        let snap =
                            build_scope_snapshot(frame, &math_cfg, &mut stats_trackers, true);
                        let captured_single =
                            trig_mode == v1::TriggerMode::TriggerSingle && snap.summary.triggered;
                        shared.update(|s| {
                            if snap.summary.sample_rate_hz > 0 {
                                s.scope_rate_hz = snap.summary.sample_rate_hz;
                            }
                            s.scope_loopback = snap.summary.internal_loopback;
                            s.last_triggered = snap.summary.triggered;
                            s.stats_frames = stats_trackers.ch1.frames();
                            if snap.summary.num_samples > 0 {
                                s.last_scope = Some(snap.summary.clone());
                            }
                            if captured_single {
                                s.running = false;
                            }
                        });
                        emit(AppEvent::ScopeData(snap));
                        if captured_single {
                            running = false;
                            emit(AppEvent::SyncRunning {
                                running: false,
                                show_fft: None,
                            });
                        }
                    }
                    Err(e) => {
                        client = None;
                        let msg = format!("{e}");
                        shared.update(|s| {
                            s.connected = false;
                            s.status_line = msg.clone();
                        });
                        emit(AppEvent::Disconnected(msg));
                        continue;
                    }
                }
            }

            poll_tick = poll_tick.wrapping_add(1);
            if poll_tick.is_multiple_of(4) {
                if let Ok(t) = c.psu_get_telemetry().await {
                    shared.update(|s| s.psu_telemetry = Some(t.clone()));
                    emit(AppEvent::PsuTelemetry(t));
                }
                if let Ok(d) = c.dmm_measure().await {
                    shared.update(|s| {
                        s.dmm_mode = dmm_mode_name(d.mode).to_string();
                        s.dmm_reading = Some(d.clone());
                    });
                    emit(AppEvent::DmmReading(d));
                }
            }
            if poll_tick.is_multiple_of(16) {
                if let Ok(fw) = c.fw_get_info().await {
                    shared.update(|s| s.fw_info = Some(fw.clone()));
                    emit(AppEvent::FwInfo(fw));
                }
            }
        }

        tokio::time::sleep(Duration::from_millis(80)).await;
    }
}

pub fn spawn_worker(
    initial_addr: String,
    control_bind: String,
    shared: SharedState,
    cmd_tx_for_rpc: Sender<AppCommand>,
    cmd_rx: Receiver<AppCommand>,
    evt_tx: Sender<AppEvent>,
    repaint_cb: Box<dyn Fn() + Send + Sync>,
) {
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio runtime");

        rt.block_on(run_worker_async(
            initial_addr,
            control_bind,
            shared,
            cmd_tx_for_rpc,
            cmd_rx,
            Some(evt_tx),
            Some(repaint_cb),
        ));
    });
}

async fn try_connect(
    addr: &str,
    client_slot: &mut Option<NearlyBenchClient>,
    shared: &SharedState,
    emit: &impl Fn(AppEvent),
) {
    let resolved_addr = if addr.trim().eq_ignore_ascii_case("auto")
        || addr.trim().eq_ignore_ascii_case("ipv6")
    {
        match nearlybench_core::transport::discover_ipv6_nearlybench(4441).await {
            Ok(found) => found,
            Err(e) => {
                *client_slot = None;
                let msg = format!("IPv6 discovery failed: {e}");
                shared.update(|s| {
                    s.connected = false;
                    s.status_line = msg.clone();
                });
                emit(AppEvent::Disconnected(msg));
                return;
            }
        }
    } else {
        addr.to_string()
    };

    match NearlyBenchClient::connect(&resolved_addr).await {
        Ok(c) => match c.get_device_info().await {
            Ok(info) => {
                shared.update(|s| {
                    s.connected = true;
                    s.rpc_addr = resolved_addr.clone();
                    s.device_info = Some(info.clone());
                    s.status_line = format!(
                        "Connected to {} ({}) @ {}",
                        info.serial_number, info.board_name, resolved_addr
                    );
                });
                emit(AppEvent::Connected {
                    addr: resolved_addr.clone(),
                    info: info.clone(),
                });
                if let Ok(awg) = c.awg_get_state().await {
                    shared.update(|s| {
                        if let Some(c1) = &awg.ch1 {
                            s.awg[0] = *c1;
                        }
                        if let Some(c2) = &awg.ch2 {
                            s.awg[1] = *c2;
                        }
                    });
                    emit(AppEvent::AwgState(awg));
                }
                if let Ok(psu) = c.psu_get_telemetry().await {
                    shared.update(|s| s.psu_telemetry = Some(psu.clone()));
                    emit(AppEvent::PsuTelemetry(psu));
                }
                if let Ok(cal) = c.get_calibration().await {
                    shared.update(|s| s.last_cal = Some(cal));
                    emit(AppEvent::CalData(cal));
                }
                if let Ok(dap) = c.dap_get_status().await {
                    shared.update(|s| s.dap_status = Some(dap.clone()));
                    emit(AppEvent::DapStatus(dap));
                }
                if let Ok(fw) = c.fw_get_info().await {
                    shared.update(|s| s.fw_info = Some(fw.clone()));
                    emit(AppEvent::FwInfo(fw));
                }
                if info.is_simulator {
                    if let Ok(sim) = c.sim_get_state().await {
                        shared.update(|s| s.sim_state = Some(sim.clone()));
                        emit(AppEvent::SimState(sim));
                    }
                }
                *client_slot = Some(c);
            }
            Err(e) => {
                *client_slot = None;
                let msg = format!("RPC handshake failed: {e}");
                shared.update(|s| {
                    s.connected = false;
                    s.status_line = msg.clone();
                });
                emit(AppEvent::Disconnected(msg));
            }
        },
        Err(e) => {
            *client_slot = None;
            let msg = format!("Connect failed: {e}");
            shared.update(|s| {
                s.connected = false;
                s.status_line = msg.clone();
            });
            emit(AppEvent::Disconnected(msg));
        }
    }
}
