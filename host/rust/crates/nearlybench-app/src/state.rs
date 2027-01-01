// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Shared live application state synchronized between the egui UI thread,
// background Pigweed RPC worker, and the nb-app HTTP JSON-RPC 2.0 control server.

use std::sync::{Arc, RwLock};

use nearlybench_core::analysis::{
    BodePoint, ChannelRollingStats, MathConfig, SpectralPeak, WaveformStats,
};
use nearlybench_core::{sim_v1, v1};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActiveTab {
    Scope,
    Bode,
    Awg,
    PowerDmm,
    SelfTest,
    BusPirateBist,
    Dap,
    SimBench,
}

impl ActiveTab {
    pub fn from_str_name(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "scope" | "oscilloscope" | "fft" => Some(Self::Scope),
            "bode" | "network" | "bode_plotter" => Some(Self::Bode),
            "awg" | "gen" | "generator" => Some(Self::Awg),
            "power_dmm" | "power" | "psu" | "dmm" => Some(Self::PowerDmm),
            "self_test" | "selftest" | "bist" | "cal" | "calibration" => Some(Self::SelfTest),
            "bus_pirate_bist" | "bus_pirate" | "bp" | "fw" | "firmware" => {
                Some(Self::BusPirateBist)
            }
            "dap" | "cmsis_dap" | "swd" | "probe" | "programmer" => Some(Self::Dap),
            "sim_bench" | "sim" | "virtual_bench" | "dut" => Some(Self::SimBench),
            _ => None,
        }
    }
}

/// Interactive teaching callout rendered directly inside nb-app for live guided labs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeachingBanner {
    pub title: String,
    pub message: String,
    /// "info", "tip", "warning", or "challenge"
    #[serde(default = "default_severity")]
    pub severity: String,
    #[serde(default)]
    pub step_badge: Option<String>,
    /// Optional vertical frequency reference line shown on FFT and Bode plots.
    #[serde(default)]
    pub plot_marker_hz: Option<f64>,
    #[serde(default)]
    pub plot_marker_label: Option<String>,
}

fn default_severity() -> String {
    "info".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScopeSummary {
    pub frame_id: u32,
    pub timestamp_ms: u32,
    pub sample_rate_hz: u32,
    pub num_samples: usize,
    pub triggered: bool,
    pub trigger_index: u32,
    pub internal_loopback: bool,
    pub ch1_stats: Option<v1::ChannelStats>,
    pub ch2_stats: Option<v1::ChannelStats>,
    pub ch1_ext_stats: Option<WaveformStats>,
    pub ch2_ext_stats: Option<WaveformStats>,
    pub math_enabled: bool,
    pub math_op: String,
    pub math_stats: Option<WaveformStats>,
    pub ch1_rolling: Option<ChannelRollingStats>,
    pub ch2_rolling: Option<ChannelRollingStats>,
    pub math_rolling: Option<ChannelRollingStats>,
    pub ch1_fft_peaks: Vec<SpectralPeak>,
    pub ch2_fft_peaks: Vec<SpectralPeak>,
    pub math_fft_peaks: Vec<SpectralPeak>,
}

/// Complete live snapshot of the desktop application state, readable via `app.get_state`
/// and streamed over SSE (`GET /api/v1/events`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveAppSnapshot {
    pub connected: bool,
    pub rpc_addr: String,
    pub device_info: Option<v1::DeviceInfo>,
    pub active_tab: ActiveTab,
    pub running: bool,
    pub show_fft: bool,
    pub scope_rate_hz: u32,
    pub scope_samples: u32,
    pub scope_loopback: bool,
    pub trigger_mode: String,
    pub trigger_edge: String,
    pub trigger_source: u32,
    pub trigger_level_v: f32,
    pub pre_trigger_percent: f32,
    pub trigger_holdoff_ms: f32,
    pub last_triggered: bool,
    pub ch1_enabled: bool,
    pub ch2_enabled: bool,
    pub ch1_ac: bool,
    pub ch2_ac: bool,
    pub math: MathConfig,
    pub show_stats_table: bool,
    pub stats_frames: u64,
    pub last_scope: Option<ScopeSummary>,
    pub bode_running: bool,
    pub bode_progress: (usize, usize),
    pub bode_points: Vec<BodePoint>,
    pub bode_estimated_fc_hz: Option<f64>,
    pub awg: [v1::AwgChannelConfig; 2],
    pub psu_telemetry: Option<v1::PowerTelemetry>,
    pub dmm_mode: String,
    pub dmm_reading: Option<v1::DmmReading>,
    pub last_bist: Option<v1::SelfTestReport>,
    pub last_cal: Option<v1::CalibrationData>,
    pub self_test_selected_idx: usize,
    pub cal_step_idx: usize,
    pub self_test_teach_mode: bool,
    pub bp_recent_log: Vec<String>,
    pub dap_status: Option<v1::DapTargetInfo>,
    pub fw_info: Option<v1::FirmwareInfo>,
    pub sim_state: Option<sim_v1::SimBenchState>,
    pub teaching_banner: Option<TeachingBanner>,
    pub remote_activity: Vec<String>,
    pub status_line: String,
}

impl LiveAppSnapshot {
    pub fn initial(rpc_addr: String) -> Self {
        Self {
            connected: false,
            rpc_addr,
            device_info: None,
            active_tab: ActiveTab::Scope,
            running: true,
            show_fft: true,
            scope_rate_hz: 100_000,
            scope_samples: 256,
            scope_loopback: false,
            trigger_mode: "auto".to_string(),
            trigger_edge: "rising".to_string(),
            trigger_source: 0,
            trigger_level_v: 0.0,
            pre_trigger_percent: 25.0,
            trigger_holdoff_ms: 0.0,
            last_triggered: false,
            ch1_enabled: true,
            ch2_enabled: true,
            ch1_ac: false,
            ch2_ac: false,
            math: MathConfig::default(),
            show_stats_table: true,
            stats_frames: 0,
            last_scope: None,
            bode_running: false,
            bode_progress: (0, 0),
            bode_points: Vec::new(),
            bode_estimated_fc_hz: None,
            awg: [
                v1::AwgChannelConfig {
                    channel: 0,
                    enabled: true,
                    waveform: v1::WaveformType::WaveformSine as i32,
                    frequency_hz: 1000.0,
                    amplitude_vpp: 4.0,
                    offset_v: 0.0,
                    phase_deg: 0.0,
                    duty_cycle: 0.5,
                },
                v1::AwgChannelConfig {
                    channel: 1,
                    enabled: true,
                    waveform: v1::WaveformType::WaveformTriangle as i32,
                    frequency_hz: 2000.0,
                    amplitude_vpp: 1.0,
                    offset_v: 0.0,
                    phase_deg: 0.0,
                    duty_cycle: 0.5,
                },
            ],
            psu_telemetry: None,
            dmm_mode: "volts_dc".to_string(),
            dmm_reading: None,
            last_bist: None,
            last_cal: None,
            self_test_selected_idx: 0,
            cal_step_idx: 0,
            self_test_teach_mode: true,
            bp_recent_log: Vec::new(),
            dap_status: None,
            fw_info: None,
            sim_state: None,
            teaching_banner: None,
            remote_activity: Vec::new(),
            status_line: "Connecting...".to_string(),
        }
    }
}

#[derive(Clone)]
pub struct SharedState {
    inner: Arc<RwLock<LiveAppSnapshot>>,
    tx: broadcast::Sender<LiveAppSnapshot>,
}

impl SharedState {
    pub fn new(initial: LiveAppSnapshot) -> Self {
        let (tx, _) = broadcast::channel(32);
        Self {
            inner: Arc::new(RwLock::new(initial)),
            tx,
        }
    }

    pub fn snapshot(&self) -> LiveAppSnapshot {
        self.inner.read().unwrap().clone()
    }

    pub fn update(&self, f: impl FnOnce(&mut LiveAppSnapshot)) {
        let snap = {
            let mut guard = self.inner.write().unwrap();
            f(&mut guard);
            guard.clone()
        };
        let _ = self.tx.send(snap);
    }

    pub fn push_remote_activity(&self, note: String) {
        self.update(|s| {
            s.remote_activity.push(note);
            if s.remote_activity.len() > 20 {
                let drop_n = s.remote_activity.len() - 20;
                s.remote_activity.drain(0..drop_n);
            }
        });
    }

    pub fn subscribe(&self) -> broadcast::Receiver<LiveAppSnapshot> {
        self.tx.subscribe()
    }
}
