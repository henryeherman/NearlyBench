// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// NearlyBench Desktop Instrument Workbench (eframe / egui + egui_plot)
// with embedded live JSON-RPC 2.0 Control Server & Teaching Banner overlays.

use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui::{self, Color32, RichText};
use egui_plot::{Legend, Line, Plot, PlotPoints, VLine};
use nearlybench_core::analysis::BodePoint;
use nearlybench_core::{sim_v1, v1};

use crate::state::{ActiveTab, LiveAppSnapshot, SharedState, TeachingBanner};
use crate::worker::{
    estimate_cutoff_3db_hz, spawn_worker, AppCommand, AppEvent, ScopeSnapshot,
};

const COLOR_CH1: Color32 = Color32::from_rgb(255, 213, 79);   // Bench Scope Yellow
const COLOR_CH2: Color32 = Color32::from_rgb(77, 208, 225);   // Bench Scope Cyan
const COLOR_VPLUS: Color32 = Color32::from_rgb(239, 83, 80);  // Red Banana Jack
const COLOR_VMINUS: Color32 = Color32::from_rgb(66, 165, 245); // Blue Banana Jack
const COLOR_VPWR: Color32 = Color32::from_rgb(255, 167, 38);  // Orange Banana Jack

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct EthLinkInfo {
    link_up: bool,
    speed_mbps: u32,
    rx_packets: u32,
    tx_packets: u32,
}

/// Parses live Ethernet PHY link state embedded in `FirmwareInfo.status_message`
/// (e.g. `"H417 480MHz/120MHz BRR=1042 VREF=1.21V ETH=UP:100M(17/16)"`).
fn parse_eth_status(status_msg: &str) -> Option<EthLinkInfo> {
    let idx = status_msg.find("ETH=")?;
    let rest = &status_msg[idx + 4..];
    let token = rest.split_whitespace().next()?;
    let (link_up, after_state) = if let Some(s) = token.strip_prefix("UP:") {
        (true, s)
    } else {
        (false, token.strip_prefix("DN:")?)
    };
    let (speed_str, after_m) = after_state.split_once('M')?;
    let speed_mbps = speed_str.parse::<u32>().ok()?;
    let (rx_packets, tx_packets) = after_m
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .and_then(|s| s.split_once('/'))
        .and_then(|(rx, tx)| Some((rx.parse::<u32>().ok()?, tx.parse::<u32>().ok()?)))
        .unwrap_or((0, 0));
    Some(EthLinkInfo {
        link_up,
        speed_mbps,
        rx_packets,
        tx_packets,
    })
}

pub struct NearlyBenchApp {
    cmd_tx: Sender<AppCommand>,
    evt_rx: Receiver<AppEvent>,
    shared: SharedState,
    control_bind: String,

    // Connection & global state
    rpc_addr: String,
    connected_info: Option<v1::DeviceInfo>,
    status_line: String,
    last_remote_note: String,
    active_tab: ActiveTab,
    running: bool,

    // Teaching overlay (live-controlled by AI tutor or instructor script)
    teaching_banner: Option<TeachingBanner>,

    // Scope & FFT
    scope_rate_hz: u32,
    scope_samples: u32,
    scope_loopback: bool,
    ch1_enabled: bool,
    ch2_enabled: bool,
    ch1_ac: bool,
    ch2_ac: bool,
    show_fft: bool,
    last_scope: Option<ScopeSnapshot>,

    // Bode Plotter
    bode_start_hz: f64,
    bode_stop_hz: f64,
    bode_steps: usize,
    bode_vpp: f32,
    bode_running: bool,
    bode_progress: (usize, usize),
    bode_points: Vec<BodePoint>,

    // AWG (2 channels)
    awg_cfg: [v1::AwgChannelConfig; 2],

    // PSU & DMM
    psu_vplus_en: bool,
    psu_vplus_v: f32,
    psu_vplus_ma: f32,
    psu_vminus_en: bool,
    psu_vminus_v: f32,
    psu_vminus_ma: f32,
    psu_vpwr_en: bool,
    psu_vpwr_v: f32,
    psu_vpwr_ma: f32,
    last_psu: Option<v1::PowerTelemetry>,
    dmm_mode: v1::DmmMode,
    last_dmm: Option<v1::DmmReading>,

    // Bus Pirate & BIST / Cal
    bp_input: String,
    bp_log: Vec<String>,
    last_bist: Option<v1::SelfTestReport>,
    last_cal: Option<v1::CalibrationData>,
    self_test_selected_idx: usize,
    self_test_teach_mode: bool,
    cal_step_idx: usize,

    // CMSIS-DAP v2 Target Programmer / Debugger
    dap_enabled: bool,
    dap_clock_hz: u32,
    dap_vref: v1::VrefLevel,
    dap_uart_bridge: bool,
    last_dap: Option<v1::DapTargetInfo>,

    // Firmware OTA & QSPI USB Mass Storage Mode
    last_fw: Option<v1::FirmwareInfo>,

    // QEMU Virtual Bench & Fault Injection
    sim_dut: sim_v1::VirtualDutType,
    sim_r_ohms: f32,
    sim_c_nf: f32,
    sim_l_mh: f32,
    sim_pd_w: u32,
    sim_morse: String,
    fault_short_vp: bool,
    fault_short_vm: bool,
    fault_short_vpwr: bool,
    fault_dmm_ov: bool,
    fault_dio_ptc: bool,
}

impl NearlyBenchApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        initial_addr: String,
        control_bind: String,
    ) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let shared = SharedState::new(LiveAppSnapshot::initial(initial_addr.clone()));

        let ctx_clone = cc.egui_ctx.clone();
        spawn_worker(
            initial_addr.clone(),
            control_bind.clone(),
            shared.clone(),
            cmd_tx.clone(),
            cmd_rx,
            evt_tx,
            Box::new(move || ctx_clone.request_repaint()),
        );

        Self {
            cmd_tx,
            evt_rx,
            shared,
            control_bind,
            rpc_addr: initial_addr,
            connected_info: None,
            status_line: "Connecting to NearlyBench...".to_string(),
            last_remote_note: String::new(),
            active_tab: ActiveTab::Scope,
            running: true,
            teaching_banner: None,

            scope_rate_hz: 100_000,
            scope_samples: 256,
            scope_loopback: false,
            ch1_enabled: true,
            ch2_enabled: true,
            ch1_ac: false,
            ch2_ac: false,
            show_fft: true,
            last_scope: None,

            bode_start_hz: 100.0,
            bode_stop_hz: 20_000.0,
            bode_steps: 18,
            bode_vpp: 4.0,
            bode_running: false,
            bode_progress: (0, 0),
            bode_points: Vec::new(),

            awg_cfg: [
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

            psu_vplus_en: false,
            psu_vplus_v: 5.0,
            psu_vplus_ma: 300.0,
            psu_vminus_en: false,
            psu_vminus_v: -5.0,
            psu_vminus_ma: 300.0,
            psu_vpwr_en: false,
            psu_vpwr_v: 12.0,
            psu_vpwr_ma: 1500.0,
            last_psu: None,
            dmm_mode: v1::DmmMode::DmmVoltsDc,
            last_dmm: None,

            bp_input: String::new(),
            bp_log: vec!["Type '?' or click a preset below to run Bus Pirate commands.".into()],
            last_bist: None,
            last_cal: None,
            self_test_selected_idx: 0,
            self_test_teach_mode: true,
            cal_step_idx: 0,

            dap_enabled: false,
            dap_clock_hz: 1_000_000,
            dap_vref: v1::VrefLevel::Vref3v3,
            dap_uart_bridge: true,
            last_dap: None,
            last_fw: None,

            sim_dut: sim_v1::VirtualDutType::DutRcLowpass,
            sim_r_ohms: 1000.0,
            sim_c_nf: 100.0,
            sim_l_mh: 10.0,
            sim_pd_w: 45,
            sim_morse: "CQ NEARLYBENCH".to_string(),
            fault_short_vp: false,
            fault_short_vm: false,
            fault_short_vpwr: false,
            fault_dmm_ov: false,
            fault_dio_ptc: false,
        }
    }

    fn drain_events(&mut self) {
        while let Ok(evt) = self.evt_rx.try_recv() {
            match evt {
                AppEvent::Connected { addr, info } => {
                    self.status_line = format!(
                        "Connected to {} ({}) @ {}",
                        info.serial_number, info.board_name, addr
                    );
                    self.connected_info = Some(info);
                }
                AppEvent::Disconnected(msg) => {
                    self.connected_info = None;
                    self.status_line = msg;
                }
                AppEvent::SyncTab(tab) => {
                    self.active_tab = tab;
                }
                AppEvent::SyncRunning { running, show_fft } => {
                    self.running = running;
                    if let Some(f) = show_fft {
                        self.show_fft = f;
                    }
                }
                AppEvent::SyncScopeConfig(cfg) => {
                    self.scope_rate_hz = cfg.sample_rate_hz;
                    self.scope_samples = cfg.record_length;
                    self.scope_loopback = cfg.internal_loopback;
                    if let Some(ch1) = cfg.ch1 {
                        self.ch1_enabled = ch1.enabled;
                        self.ch1_ac = ch1.coupling == v1::Coupling::Ac as i32;
                    }
                    if let Some(ch2) = cfg.ch2 {
                        self.ch2_enabled = ch2.enabled;
                        self.ch2_ac = ch2.coupling == v1::Coupling::Ac as i32;
                    }
                }
                AppEvent::ScopeData(snap) => {
                    if snap.frame.sample_rate_hz > 0 {
                        self.scope_rate_hz = snap.frame.sample_rate_hz;
                    }
                    self.scope_loopback = snap.frame.internal_loopback;
                    self.last_scope = Some(snap);
                }
                AppEvent::AwgState(st) => {
                    if let Some(c1) = st.ch1 {
                        self.awg_cfg[0] = c1;
                    }
                    if let Some(c2) = st.ch2 {
                        self.awg_cfg[1] = c2;
                    }
                }
                AppEvent::SyncPsuSetpoints(sp) => {
                    if let Some(r) = sp.v_plus {
                        self.psu_vplus_en = r.enabled;
                        self.psu_vplus_v = r.voltage_v;
                        self.psu_vplus_ma = r.current_limit_ma;
                    }
                    if let Some(r) = sp.v_minus {
                        self.psu_vminus_en = r.enabled;
                        self.psu_vminus_v = r.voltage_v;
                        self.psu_vminus_ma = r.current_limit_ma;
                    }
                    if let Some(r) = sp.v_pwr {
                        self.psu_vpwr_en = r.enabled;
                        self.psu_vpwr_v = r.voltage_v;
                        self.psu_vpwr_ma = r.current_limit_ma;
                    }
                }
                AppEvent::PsuTelemetry(t) => {
                    self.last_psu = Some(t);
                }
                AppEvent::DmmReading(r) => {
                    if let Ok(m) = v1::DmmMode::try_from(r.mode) {
                        self.dmm_mode = m;
                    }
                    self.last_dmm = Some(r);
                }
                AppEvent::BistReport(rep) => {
                    // Auto-focus the first failing check (if any) so students immediately see how to debug it
                    if let Some(fail_idx) = rep.checks.iter().position(|c| !c.passed) {
                        self.self_test_selected_idx = fail_idx;
                    } else if self.self_test_selected_idx >= rep.checks.len() {
                        self.self_test_selected_idx = 0;
                    }
                    self.status_line = if rep.all_passed {
                        format!(
                            "BIST PASSED ({} checks, {} ms)",
                            rep.checks.len(),
                            rep.duration_ms
                        )
                    } else {
                        format!("BIST FAILED (mask={:#04x})", rep.pass_bitmask)
                    };
                    self.last_bist = Some(rep);
                }
                AppEvent::CalData(cal) => {
                    self.status_line =
                        format!("Calibration valid={} CRC={:#010x}", cal.valid, cal.crc32);
                    self.last_cal = Some(cal);
                }
                AppEvent::BusPirateReply { cmd, output } => {
                    self.bp_log.push(format!("> {cmd}"));
                    for line in output.lines() {
                        self.bp_log.push(line.to_string());
                    }
                    if self.bp_log.len() > 200 {
                        let drop_n = self.bp_log.len() - 200;
                        self.bp_log.drain(0..drop_n);
                    }
                }
                AppEvent::BodeStarted {
                    f_start,
                    f_stop,
                    steps,
                    vpp,
                } => {
                    self.bode_start_hz = f_start;
                    self.bode_stop_hz = f_stop;
                    self.bode_steps = steps;
                    self.bode_vpp = vpp;
                    self.bode_running = true;
                    self.bode_progress = (0, steps);
                    self.bode_points.clear();
                }
                AppEvent::BodePoint {
                    index,
                    total,
                    point,
                } => {
                    self.bode_progress = (index, total);
                    if index == 1 {
                        self.bode_points.clear();
                    }
                    self.bode_points.push(point);
                }
                AppEvent::BodeDone(pts) => {
                    self.bode_running = false;
                    self.bode_points = pts;
                    if let Some(fc) = estimate_cutoff_3db_hz(&self.bode_points) {
                        self.status_line =
                            format!("Bode sweep complete — est. -3 dB fc = {fc:.1} Hz");
                    } else {
                        self.status_line = "Bode sweep complete".to_string();
                    }
                }
                AppEvent::DapStatus(info) => {
                    self.dap_enabled = info.enabled;
                    self.dap_clock_hz = info.swd_clock_hz.max(100_000);
                    if let Ok(v) = v1::VrefLevel::try_from(info.vref) {
                        self.dap_vref = v;
                    }
                    self.dap_uart_bridge = info.target_uart_bridge;
                    self.last_dap = Some(info);
                }
                AppEvent::FwInfo(info) => {
                    self.last_fw = Some(info);
                }
                AppEvent::SimState(st) => {
                    if let Some(cfg) = st.config {
                        self.sim_dut = sim_v1::VirtualDutType::try_from(cfg.dut)
                            .unwrap_or(sim_v1::VirtualDutType::DutRcLowpass);
                        self.sim_r_ohms = cfg.r_ohms;
                        self.sim_c_nf = cfg.c_farads * 1e9;
                        self.sim_l_mh = cfg.l_henries * 1e3;
                        self.sim_pd_w = cfg.usb_pd_wattage_w;
                        self.sim_morse = cfg.morse_text;
                    }
                    if let Some(f) = st.faults {
                        self.fault_short_vp = f.short_v_plus;
                        self.fault_short_vm = f.short_v_minus;
                        self.fault_short_vpwr = f.short_v_pwr;
                        self.fault_dmm_ov = f.dmm_overvoltage;
                        self.fault_dio_ptc = f.dio_damaged_ptc;
                    }
                }
                AppEvent::TeachingBanner(b) => {
                    self.teaching_banner = b;
                }
                AppEvent::RemoteActivity(note) => {
                    self.last_remote_note = note;
                }
                AppEvent::Status(s) => {
                    self.status_line = s;
                }
            }
        }
    }

    fn send_scope_config(&self) {
        let _ = self.cmd_tx.send(AppCommand::ConfigureScope {
            cfg: v1::ScopeConfig {
                sample_rate_hz: self.scope_rate_hz,
                record_length: self.scope_samples,
                mode: v1::AcquisitionMode::AcqModeBurst as i32,
                ch1: Some(v1::ScopeChannelConfig {
                    enabled: self.ch1_enabled,
                    coupling: if self.ch1_ac {
                        v1::Coupling::Ac as i32
                    } else {
                        v1::Coupling::Dc as i32
                    },
                    vertical_scale_v_per_div: 1.0,
                    ..Default::default()
                }),
                ch2: Some(v1::ScopeChannelConfig {
                    enabled: self.ch2_enabled,
                    coupling: if self.ch2_ac {
                        v1::Coupling::Ac as i32
                    } else {
                        v1::Coupling::Dc as i32
                    },
                    vertical_scale_v_per_div: 1.0,
                    ..Default::default()
                }),
                trigger: None,
                internal_loopback: self.scope_loopback,
            },
            reply: None,
        });
    }

    fn start_loopback_demo(&mut self) {
        self.active_tab = ActiveTab::Scope;
        self.shared.update(|s| s.active_tab = ActiveTab::Scope);
        self.scope_rate_hz = 100_000;
        self.scope_samples = 256;
        self.scope_loopback = true;
        self.ch1_enabled = true;
        self.ch2_enabled = true;
        self.ch1_ac = false;
        self.ch2_ac = false;
        self.show_fft = true;
        self.running = true;

        self.awg_cfg[0] = v1::AwgChannelConfig {
            channel: 0,
            enabled: true,
            waveform: v1::WaveformType::WaveformSine as i32,
            frequency_hz: 1000.0,
            amplitude_vpp: 2.0,
            offset_v: 0.0,
            phase_deg: 0.0,
            duty_cycle: 0.5,
        };
        self.awg_cfg[1] = v1::AwgChannelConfig {
            channel: 1,
            enabled: true,
            waveform: v1::WaveformType::WaveformTriangle as i32,
            frequency_hz: 2000.0,
            amplitude_vpp: 1.0,
            offset_v: 0.0,
            phase_deg: 0.0,
            duty_cycle: 0.5,
        };
        let _ = self.cmd_tx.send(AppCommand::SetAwg {
            cfg: self.awg_cfg[0],
            reply: None,
        });
        let _ = self.cmd_tx.send(AppCommand::SetAwg {
            cfg: self.awg_cfg[1],
            reply: None,
        });
        self.send_scope_config();
        let _ = self.cmd_tx.send(AppCommand::SetRunning(true));
        self.status_line =
            "Demo mode: Internal Loopback ON (AWG1 1 kHz Sine + AWG2 2 kHz Triangle @ 100 kSPS)"
                .to_string();
    }

    fn send_psu_setpoints(&self, clear_faults: bool) {
        let _ = self.cmd_tx.send(AppCommand::SetPsu {
            sp: v1::RailSetpoints {
                v_plus: Some(v1::RailTarget {
                    enabled: self.psu_vplus_en,
                    voltage_v: self.psu_vplus_v,
                    current_limit_ma: self.psu_vplus_ma,
                }),
                v_minus: Some(v1::RailTarget {
                    enabled: self.psu_vminus_en,
                    voltage_v: self.psu_vminus_v,
                    current_limit_ma: self.psu_vminus_ma,
                }),
                v_pwr: Some(v1::RailTarget {
                    enabled: self.psu_vpwr_en,
                    voltage_v: self.psu_vpwr_v,
                    current_limit_ma: self.psu_vpwr_ma,
                }),
                clear_faults,
            },
            reply: None,
        });
    }

    fn send_dap_config(&self) {
        let _ = self.cmd_tx.send(AppCommand::DapConfigure {
            cfg: v1::DapConfig {
                enabled: self.dap_enabled,
                swd_clock_hz: self.dap_clock_hz,
                vref: self.dap_vref as i32,
                target_uart_bridge: self.dap_uart_bridge,
            },
            reply: None,
        });
    }

    fn ui_dap_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("CMSIS-DAP v2 Target Programmer & Debugger (1.5 kV Isolated SWD)");
        ui.label("Reuses DIO0–4 on the front 2×6 header (SN74LVC4T245 direction-controlled 1.8V/3.3V/5.0V): DIO0=SWCLK, DIO1=SWDIO, DIO2=nRESET, DIO3/4=Target UART.");
        ui.add_space(6.0);

        ui.columns(2, |cols| {
            cols[0].group(|ui| {
                ui.heading("Probe Configuration");
                let mut chg = ui
                    .checkbox(&mut self.dap_enabled, "Enable CMSIS-DAP SWD Mode (claims DIO0–2)")
                    .changed();
                ui.horizontal(|ui| {
                    ui.label("SWCLK Speed:");
                    for &hz in &[500_000u32, 1_000_000, 2_000_000, 4_000_000] {
                        let lbl = if hz >= 1_000_000 {
                            format!("{} MHz", hz / 1_000_000)
                        } else {
                            format!("{} kHz", hz / 1_000)
                        };
                        if ui.selectable_value(&mut self.dap_clock_hz, hz, lbl).clicked() {
                            chg = true;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Target VREF_OUT:");
                    if ui.selectable_value(&mut self.dap_vref, v1::VrefLevel::Vref1v8, "1.8V").clicked() {
                        chg = true;
                    }
                    if ui.selectable_value(&mut self.dap_vref, v1::VrefLevel::Vref3v3, "3.3V").clicked() {
                        chg = true;
                    }
                    if ui.selectable_value(&mut self.dap_vref, v1::VrefLevel::Vref5v0, "5.0V").clicked() {
                        chg = true;
                    }
                });
                chg |= ui
                    .checkbox(&mut self.dap_uart_bridge, "Bridge Target UART (DIO3/4 -> CDC-ACM #2)")
                    .changed();
                if chg {
                    self.send_dap_config();
                }

                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Probe Target (SWD)").clicked() {
                        let _ = self.cmd_tx.send(AppCommand::DapProbe { reply: None });
                    }
                    if ui.button("Reset & Run").clicked() {
                        let _ = self.cmd_tx.send(AppCommand::DapReset {
                            req: v1::DapResetRequest {
                                hold_in_reset: false,
                                halt_after_reset: false,
                            },
                            reply: None,
                        });
                    }
                    if ui.button("Reset & Halt").clicked() {
                        let _ = self.cmd_tx.send(AppCommand::DapReset {
                            req: v1::DapResetRequest {
                                hold_in_reset: false,
                                halt_after_reset: true,
                            },
                            reply: None,
                        });
                    }
                    if ui.button("Flash Verify Test Chunk").clicked() {
                        let _ = self.cmd_tx.send(AppCommand::DapFlash {
                            req: v1::DapFlashRequest {
                                address: 0x0800_0000,
                                data: vec![0x00, 0x20, 0x00, 0x20, 0x09, 0x01, 0x00, 0x08],
                                erase_first: true,
                                verify: true,
                            },
                            reply: None,
                        });
                    }
                });
            });

            cols[1].group(|ui| {
                ui.heading("Connected Target Status");
                if let Some(info) = &self.last_dap {
                    let badge = if info.connected {
                        RichText::new("● TARGET CONNECTED").color(Color32::LIGHT_GREEN)
                    } else if info.enabled {
                        RichText::new("● PROBE ARMED (NO TARGET)").color(Color32::YELLOW)
                    } else {
                        RichText::new("● IDLE (LOGIC / BUS PIRATE MODE)").color(Color32::GRAY)
                    };
                    ui.label(badge);
                    ui.label(format!("Status: {}", info.status_message));
                    if info.connected {
                        ui.separator();
                        ui.label(format!("Target MCU: {}", info.target_name));
                        ui.label(format!("SW-DP DPIDR: {:#010x}", info.dpidr));
                        ui.label(format!(
                            "Memory: {} KB Flash / {} KB SRAM",
                            info.flash_size_kb, info.sram_size_kb
                        ));
                        ui.label(format!(
                            "Core State: {}",
                            if info.in_reset {
                                "HELD IN nRESET"
                            } else if info.halted {
                                "HALTED"
                            } else {
                                "RUNNING"
                            }
                        ));
                        if info.last_flash_bytes > 0 {
                            ui.label(format!(
                                "Last Flash: {} bytes (CRC-32 {:#010x})",
                                info.last_flash_bytes, info.last_flash_crc32
                            ));
                        }
                    }
                } else {
                    ui.label("Enable CMSIS-DAP and click Probe Target (or connect OpenOCD / probe-rs / pyOCD via USB Interface 5).");
                }
            });
        });
    }

    fn send_sim_dut(&self) {
        let _ = self.cmd_tx.send(AppCommand::SimConfigureDut {
            cfg: sim_v1::SimBenchConfig {
                dut: self.sim_dut as i32,
                r_ohms: self.sim_r_ohms,
                c_farads: self.sim_c_nf * 1e-9,
                l_henries: self.sim_l_mh * 1e-3,
                noise_mv_rms: 5.0,
                usb_pd_wattage_w: self.sim_pd_w,
                dmm_external_volts: 3.3,
                dmm_external_ohms: 4700.0,
                morse_text: self.sim_morse.clone(),
            },
            reply: None,
        });
    }

    fn send_sim_faults(&self) {
        let _ = self.cmd_tx.send(AppCommand::SimInjectFault {
            faults: sim_v1::FaultInjection {
                short_v_plus: self.fault_short_vp,
                short_v_minus: self.fault_short_vm,
                short_v_pwr: self.fault_short_vpwr,
                dmm_overvoltage: self.fault_dmm_ov,
                dio_damaged_ptc: self.fault_dio_ptc,
                ..Default::default()
            },
            reply: None,
        });
    }

    fn ui_teaching_banner(&mut self, ui: &mut egui::Ui) {
        let Some(banner) = self.teaching_banner.clone() else {
            return;
        };
        let (fill, accent) = match banner.severity.as_str() {
            "tip" => (Color32::from_rgb(20, 52, 36), Color32::from_rgb(102, 230, 145)),
            "warning" => (Color32::from_rgb(64, 34, 18), Color32::from_rgb(255, 183, 77)),
            "challenge" => (Color32::from_rgb(48, 24, 64), Color32::from_rgb(206, 147, 216)),
            _ => (Color32::from_rgb(20, 42, 68), Color32::from_rgb(100, 181, 246)),
        };

        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.5_f32, accent))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(step) = &banner.step_badge {
                        ui.label(RichText::new(format!("[{step}]")).strong().color(accent));
                    }
                    ui.label(RichText::new(&banner.title).size(15.0).strong().color(accent));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Dismiss").clicked() {
                            self.teaching_banner = None;
                            let _ = self.cmd_tx.send(AppCommand::SetTeachingBanner {
                                banner: None,
                                reply: None,
                            });
                        }
                    });
                });
                if !banner.message.is_empty() {
                    ui.label(RichText::new(&banner.message).color(Color32::from_gray(235)));
                }
            });
        ui.add_space(6.0);
    }

    fn format_sample_rate(hz: u32) -> String {
        if hz >= 1_000_000 && hz.is_multiple_of(1_000_000) {
            format!("{} MSPS", hz / 1_000_000)
        } else if hz >= 1_000_000 {
            format!("{:.2} MSPS", (hz as f64) / 1_000_000.0)
        } else if hz >= 1_000 {
            format!("{} kSPS", hz / 1_000)
        } else {
            format!("{hz} SPS")
        }
    }

    fn ui_scope_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Sample Rate:");
            egui::ComboBox::from_id_salt("scope_rate")
                .selected_text(Self::format_sample_rate(self.scope_rate_hz))
                .show_ui(ui, |ui| {
                    for &r in &[
                        10_000u32,
                        50_000,
                        100_000,
                        250_000,
                        1_000_000,
                        10_000_000,
                        20_000_000,
                    ] {
                        if ui
                            .selectable_value(
                                &mut self.scope_rate_hz,
                                r,
                                Self::format_sample_rate(r),
                            )
                            .clicked()
                        {
                            self.send_scope_config();
                        }
                    }
                });
            ui.separator();
            if ui
                .checkbox(&mut self.ch1_enabled, RichText::new("CH1").color(COLOR_CH1))
                .changed()
            {
                self.send_scope_config();
            }
            if ui.checkbox(&mut self.ch1_ac, "AC").changed() {
                self.send_scope_config();
            }
            ui.separator();
            if ui
                .checkbox(&mut self.ch2_enabled, RichText::new("CH2").color(COLOR_CH2))
                .changed()
            {
                self.send_scope_config();
            }
            if ui.checkbox(&mut self.ch2_ac, "AC").changed() {
                self.send_scope_config();
            }
            ui.separator();
            if ui.checkbox(&mut self.show_fft, "Show FFT Spectrum").changed() {
                let show_fft = self.show_fft;
                self.shared.update(|s| s.show_fft = show_fft);
            }
            ui.separator();
            let lb_btn = if self.scope_loopback {
                egui::Button::new(
                    RichText::new("LOOPBACK: AWG->Scope")
                        .strong()
                        .color(Color32::BLACK),
                )
                .fill(Color32::from_rgb(255, 193, 7))
            } else {
                egui::Button::new(
                    RichText::new("Input: External Probe").color(Color32::from_gray(220)),
                )
            };
            if ui
                .add(lb_btn)
                .on_hover_text(
                    "Toggle internal AWG1/2 -> Scope CH1/2 loopback.\n\
                     • CH32H417: PA4/PA5 internal pads vs PA6/PA7 external inputs on J10\n\
                     • NearlyBench PCB: TMUX1108 internal calibration/loopback mux\n\
                     • QEMU Simulator: bypasses virtual DUT directly to AWG1/2",
                )
                .clicked()
            {
                self.scope_loopback = !self.scope_loopback;
                self.send_scope_config();
            }
        });

        if let Some(snap) = &self.last_scope {
            ui.horizontal_wrapped(|ui| {
                if let Some(s) = &snap.frame.ch1_stats {
                    ui.group(|ui| {
                        ui.label(RichText::new("CH1").strong().color(COLOR_CH1));
                        ui.label(format!(
                            "Vpp: {:.3} V | Vrms: {:.3} V | Mean: {:.3} V | Freq: {:.1} Hz",
                            s.vpp_v, s.vrms_v, s.vmean_v, s.freq_hz
                        ));
                    });
                }
                if let Some(s) = &snap.frame.ch2_stats {
                    ui.group(|ui| {
                        ui.label(RichText::new("CH2").strong().color(COLOR_CH2));
                        ui.label(format!(
                            "Vpp: {:.3} V | Vrms: {:.3} V | Mean: {:.3} V | Freq: {:.1} Hz",
                            s.vpp_v, s.vrms_v, s.vmean_v, s.freq_hz
                        ));
                    });
                }
            });
        }

        let avail_h = ui.available_height();
        let scope_h = if self.show_fft { avail_h * 0.58 } else { avail_h - 8.0 };

        Plot::new("scope_time_plot")
            .height(scope_h.max(180.0))
            .legend(Legend::default())
            .x_axis_label("Time (ms)")
            .y_axis_label("Voltage (V)")
            .show(ui, |plot_ui| {
                if let Some(snap) = &self.last_scope {
                    if self.ch1_enabled {
                        plot_ui.line(
                            Line::new(PlotPoints::from(snap.ch1_time_ms.clone()))
                                .name("CH1")
                                .color(COLOR_CH1)
                                .width(2.0_f32),
                        );
                    }
                    if self.ch2_enabled {
                        plot_ui.line(
                            Line::new(PlotPoints::from(snap.ch2_time_ms.clone()))
                                .name("CH2")
                                .color(COLOR_CH2)
                                .width(2.0_f32),
                        );
                    }
                }
            });

        if self.show_fft {
            ui.add_space(4.0);
            let marker = self
                .teaching_banner
                .as_ref()
                .and_then(|b| b.plot_marker_hz.map(|hz| (hz, b.plot_marker_label.clone())));
            Plot::new("scope_fft_plot")
                .height((avail_h * 0.36).max(120.0))
                .legend(Legend::default())
                .x_axis_label("Frequency (Hz)")
                .y_axis_label("Magnitude (dBV)")
                .show(ui, |plot_ui| {
                    if let Some(snap) = &self.last_scope {
                        if self.ch1_enabled {
                            plot_ui.line(
                                Line::new(PlotPoints::from(snap.ch1_fft_dbv.clone()))
                                    .name("CH1 FFT")
                                    .color(COLOR_CH1),
                            );
                        }
                        if self.ch2_enabled {
                            plot_ui.line(
                                Line::new(PlotPoints::from(snap.ch2_fft_dbv.clone()))
                                    .name("CH2 FFT")
                                    .color(COLOR_CH2),
                            );
                        }
                    }
                    if let Some((hz, label)) = marker {
                        plot_ui.vline(
                            VLine::new(hz)
                                .name(label.unwrap_or_else(|| format!("{hz:.0} Hz")))
                                .color(Color32::LIGHT_GREEN),
                        );
                    }
                });
        }
    }

    fn ui_bode_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Start (Hz):");
            ui.add(egui::DragValue::new(&mut self.bode_start_hz).range(10.0..=100_000.0));
            ui.label("Stop (Hz):");
            ui.add(egui::DragValue::new(&mut self.bode_stop_hz).range(100.0..=500_000.0));
            ui.label("Points:");
            ui.add(egui::DragValue::new(&mut self.bode_steps).range(5..=60));
            ui.label("AWG1 Vpp:");
            ui.add(egui::DragValue::new(&mut self.bode_vpp).speed(0.1).range(0.5..=8.0));

            let btn = ui.add_enabled(!self.bode_running, egui::Button::new("Run Bode Sweep"));
            if btn.clicked() {
                self.bode_running = true;
                self.bode_progress = (0, self.bode_steps);
                let _ = self.cmd_tx.send(AppCommand::RunBodeSweep {
                    f_start: self.bode_start_hz,
                    f_stop: self.bode_stop_hz,
                    steps: self.bode_steps,
                    vpp: self.bode_vpp,
                    reply: None,
                });
            }

            if self.bode_running {
                ui.label(format!(
                    "Sweeping {}/{}...",
                    self.bode_progress.0, self.bode_progress.1
                ));
            } else if let Some(fc) = estimate_cutoff_3db_hz(&self.bode_points) {
                ui.label(
                    RichText::new(format!("Estimated -3 dB Cutoff: {fc:.1} Hz"))
                        .strong()
                        .color(Color32::LIGHT_GREEN),
                );
            }
        });

        let mag_pts: Vec<[f64; 2]> = self
            .bode_points
            .iter()
            .map(|p| [p.freq_hz.log10(), p.gain_db])
            .collect();
        let phase_pts: Vec<[f64; 2]> = self
            .bode_points
            .iter()
            .map(|p| [p.freq_hz.log10(), p.phase_deg])
            .collect();
        let marker = self
            .teaching_banner
            .as_ref()
            .and_then(|b| b.plot_marker_hz.map(|hz| (hz, b.plot_marker_label.clone())));

        let h = (ui.available_height() - 16.0).max(240.0);
        Plot::new("bode_mag")
            .height(h * 0.54)
            .legend(Legend::default())
            .x_axis_label("log10(Frequency Hz)  [e.g. 2=100Hz, 3=1kHz, 4=10kHz]")
            .y_axis_label("Gain 20*log10(CH2/CH1) (dB)")
            .show(ui, |plot_ui| {
                plot_ui.line(
                    Line::new(PlotPoints::from(mag_pts))
                        .name("|H(f)| dB")
                        .color(COLOR_CH2)
                        .width(2.5_f32),
                );
                if let Some((hz, ref label)) = marker {
                    if hz > 0.0 {
                        plot_ui.vline(
                            VLine::new(hz.log10())
                                .name(label.clone().unwrap_or_else(|| format!("{hz:.0} Hz")))
                                .color(Color32::LIGHT_GREEN),
                        );
                    }
                }
            });

        Plot::new("bode_phase")
            .height(h * 0.42)
            .legend(Legend::default())
            .x_axis_label("log10(Frequency Hz)")
            .y_axis_label("Phase (deg)")
            .show(ui, |plot_ui| {
                plot_ui.line(
                    Line::new(PlotPoints::from(phase_pts))
                        .name("Phase (deg)")
                        .color(COLOR_CH1)
                        .width(2.0_f32),
                );
                if let Some((hz, label)) = marker {
                    if hz > 0.0 {
                        plot_ui.vline(
                            VLine::new(hz.log10())
                                .name(label.unwrap_or_else(|| format!("{hz:.0} Hz")))
                                .color(Color32::LIGHT_GREEN),
                        );
                    }
                }
            });
    }

    fn ui_awg_tab(&mut self, ui: &mut egui::Ui) {
        ui.columns(2, |cols| {
            for ch in 0..2 {
                let ui = &mut cols[ch];
                ui.group(|ui| {
                    let color = if ch == 0 { COLOR_CH1 } else { COLOR_CH2 };
                    ui.heading(RichText::new(format!("AWG {} (50 Ohm)", ch + 1)).color(color));
                    let mut changed = false;
                    let cfg = &mut self.awg_cfg[ch];
                    changed |= ui.checkbox(&mut cfg.enabled, "Output Enabled").changed();

                    let mut wave = v1::WaveformType::try_from(cfg.waveform)
                        .unwrap_or(v1::WaveformType::WaveformSine);
                    egui::ComboBox::from_id_salt(format!("awg_wave_{ch}"))
                        .selected_text(format!("{wave:?}"))
                        .show_ui(ui, |ui| {
                            for w in [
                                v1::WaveformType::WaveformSine,
                                v1::WaveformType::WaveformSquare,
                                v1::WaveformType::WaveformTriangle,
                                v1::WaveformType::WaveformRamp,
                                v1::WaveformType::WaveformDc,
                                v1::WaveformType::WaveformNoise,
                                v1::WaveformType::WaveformMorse,
                            ] {
                                if ui.selectable_value(&mut wave, w, format!("{w:?}")).clicked() {
                                    cfg.waveform = w as i32;
                                    changed = true;
                                }
                            }
                        });

                    changed |= ui
                        .add(
                            egui::Slider::new(&mut cfg.frequency_hz, 1.0..=100_000.0)
                                .logarithmic(true)
                                .text("Frequency (Hz)"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut cfg.amplitude_vpp, 0.0..=10.0)
                                .text("Amplitude (Vpp Hi-Z)"),
                        )
                        .changed();
                    changed |= ui
                        .add(egui::Slider::new(&mut cfg.offset_v, -5.0..=5.0).text("DC Offset (V)"))
                        .changed();
                    changed |= ui
                        .add(egui::Slider::new(&mut cfg.duty_cycle, 0.05..=0.95).text("Duty Cycle"))
                        .changed();

                    if changed || ui.button("Apply").clicked() {
                        let _ = self.cmd_tx.send(AppCommand::SetAwg {
                            cfg: *cfg,
                            reply: None,
                        });
                    }
                });
            }
        });
    }

    fn ui_power_dmm_tab(&mut self, ui: &mut egui::Ui) {
        if let Some(psu) = &self.last_psu {
            if let Some(pd) = &psu.usb_pd {
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("USB-C PD & Isolated Power Budget:").strong());
                        ui.label(format!(
                            "PD Contract: {:.1} V / {:.2} A ({:.1} W)  |  30W Isolated Brick Cap: {:.1} W  |  Effective V_PWR Budget: {:.1} W",
                            pd.negotiated_voltage_mv as f32 / 1000.0,
                            pd.max_current_ma as f32 / 1000.0,
                            pd.negotiated_power_mw as f32 / 1000.0,
                            pd.isolated_brick_budget_mw as f32 / 1000.0,
                            pd.effective_vpwr_budget_mw as f32 / 1000.0,
                        ));
                    });
                    if pd.high_power_rails_locked {
                        ui.label(
                            RichText::new(format!(
                                "⚠ 5V USB REDUCED-POWER MODE: {} — Connect USB-C PD (>=12V) to unlock V+, V-, V_PWR & ±5V AWG.",
                                pd.power_mode_reason
                            ))
                            .strong()
                            .color(Color32::YELLOW),
                        );
                    }
                });
            }
        }

        ui.columns(3, |cols| {
            cols[0].group(|ui| {
                ui.heading(RichText::new("V+ Positive (Red)").color(COLOR_VPLUS));
                let mut chg = ui.checkbox(&mut self.psu_vplus_en, "Enable V+").changed();
                chg |= ui.add(egui::Slider::new(&mut self.psu_vplus_v, 0.0..=10.0).text("V")).changed();
                chg |= ui.add(egui::Slider::new(&mut self.psu_vplus_ma, 10.0..=300.0).text("Limit mA")).changed();
                if let Some(r) = self.last_psu.as_ref().and_then(|p| p.v_plus.as_ref()) {
                    ui.label(format!(
                        "Measured: {:.3} V | {:.1} mA | {:.0} mW",
                        r.measured_v, r.measured_ma, r.power_mw
                    ));
                    if r.fault_overcurrent {
                        ui.label(RichText::new("FOLDBACK BREAKER TRIPPED!").strong().color(Color32::RED));
                    }
                }
                if chg {
                    self.send_psu_setpoints(false);
                }
            });

            cols[1].group(|ui| {
                ui.heading(RichText::new("V- Negative (Blue)").color(COLOR_VMINUS));
                let mut chg = ui.checkbox(&mut self.psu_vminus_en, "Enable V-").changed();
                chg |= ui.add(egui::Slider::new(&mut self.psu_vminus_v, -10.0..=0.0).text("V")).changed();
                chg |= ui.add(egui::Slider::new(&mut self.psu_vminus_ma, 10.0..=300.0).text("Limit mA")).changed();
                if let Some(r) = self.last_psu.as_ref().and_then(|p| p.v_minus.as_ref()) {
                    ui.label(format!(
                        "Measured: {:.3} V | {:.1} mA | {:.0} mW",
                        r.measured_v, r.measured_ma, r.power_mw
                    ));
                    if r.fault_overcurrent {
                        ui.label(RichText::new("FOLDBACK BREAKER TRIPPED!").strong().color(Color32::RED));
                    }
                }
                if chg {
                    self.send_psu_setpoints(false);
                }
            });

            cols[2].group(|ui| {
                ui.heading(RichText::new("V_PWR High-Power (Orange)").color(COLOR_VPWR));
                let mut chg = ui.checkbox(&mut self.psu_vpwr_en, "Enable V_PWR").changed();
                chg |= ui.add(egui::Slider::new(&mut self.psu_vpwr_v, 0.8..=18.0).text("V")).changed();
                chg |= ui.add(egui::Slider::new(&mut self.psu_vpwr_ma, 50.0..=2500.0).text("Limit mA")).changed();
                if let Some(r) = self.last_psu.as_ref().and_then(|p| p.v_pwr.as_ref()) {
                    ui.label(format!(
                        "Measured: {:.3} V | {:.1} mA | {:.0} mW",
                        r.measured_v, r.measured_ma, r.power_mw
                    ));
                    if r.fault_overcurrent {
                        ui.label(RichText::new("FOLDBACK BREAKER TRIPPED!").strong().color(Color32::RED));
                    }
                }
                if chg {
                    self.send_psu_setpoints(false);
                }
            });
        });

        ui.horizontal(|ui| {
            if ui.button("Apply Power Setpoints").clicked() {
                self.send_psu_setpoints(false);
            }
            if ui.button("Clear Faults / Reset Electronic Breakers").clicked() {
                self.send_psu_setpoints(true);
            }
        });

        ui.add_space(12.0);
        ui.group(|ui| {
            ui.heading(
                RichText::new("Digital Multimeter (Yellow Banana Jack, ±30V Protected)")
                    .color(Color32::YELLOW),
            );
            ui.horizontal(|ui| {
                for (label, m) in [
                    ("Volts DC", v1::DmmMode::DmmVoltsDc),
                    ("Volts AC", v1::DmmMode::DmmVoltsAc),
                    ("Ohms", v1::DmmMode::DmmOhms),
                    ("Diode", v1::DmmMode::DmmDiode),
                    ("Continuity", v1::DmmMode::DmmContinuity),
                ] {
                    if ui.selectable_label(self.dmm_mode == m, label).clicked() {
                        self.dmm_mode = m;
                        let _ = self.cmd_tx.send(AppCommand::SetDmmMode {
                            mode: m,
                            reply: None,
                        });
                    }
                }
            });
            if let Some(d) = &self.last_dmm {
                if d.protection_tripped {
                    ui.label(
                        RichText::new(
                            "PTC POLY-FUSE PROTECTION TRIPPED (±30V Fault in Ohms/Diode Mode)",
                        )
                        .size(20.0)
                        .strong()
                        .color(Color32::RED),
                    );
                } else {
                    ui.label(
                        RichText::new(format!("{:.4} {}", d.value, d.unit))
                            .size(32.0)
                            .monospace()
                            .strong(),
                    );
                }
            }
        });
    }

    fn self_test_lesson(raw: &str) -> (&'static str, &'static str, &'static str, &'static str, &'static str) {
        // Returns: (title, signal_path, how_it_works, why_it_matters, if_it_fails)
        match raw {
            "v5f_480mhz_boot" => (
                "MCU Core Clock (480 MHz)",
                "25 MHz XTAL -> USBHS PLL (480 MHz) -> QingKe V5F Core / 120 MHz HCLK",
                "Reads the RCC clock tree & PLL lock registers to verify the V5F core and peripheral timers are running at exact nominal frequency.",
                "Every oscilloscope sample rate, FFT frequency bin, AWG tone frequency, and UART baud rate is divided directly from this master clock.",
                "Check crystal oscillator / PLL lock, or reset the board (WCH-LinkE debug attach can temporarily drop clock to 400 MHz until reset).",
            ),
            "gpio_leds_ready" => (
                "Board Status LEDs & GPIO Bus",
                "GPIO Port C (PC2 Green, PC3 Blue) via Zephyr GPIO driver",
                "Verifies the GPIO peripheral clocks and pin-mux controller initialized cleanly and can toggle on-board status indicators.",
                "Confirms the low-level digital I/O subsystem and devicetree pin bindings are healthy before driving external headers.",
                "Verify board devicetree overlay and GPIO peripheral clock enable bits.",
            ),
            "cal_crc_ok" => (
                "Calibration Integrity (CRC-32)",
                "CalibrationData struct -> IEEE 802.3 CRC-32 checksum",
                "Recomputes the 32-bit CRC over all gain/offset calibration floats and verifies the table is marked valid.",
                "A single flipped bit in flash calibration could silently scale every voltage measurement by a garbage factor; CRC-32 guarantees safe fallback.",
                "Click 'Run Self-Calibration' to generate and checksum a fresh calibration table.",
            ),
            "vrefint_1v2_ok" => (
                "Internal Bandgap Reference (VREFINT)",
                "On-chip 1.20 V Bandgap -> ADC1_CH17 (16-sample average)",
                "Samples the MCU's temperature-stabilized silicon bandgap (~1.20 V) against VDDA to verify ADC reference health and actual supply voltage.",
                "An ADC only measures voltages as a ratio of VDDA. Measuring a known internal bandgap lets us detect sagging USB power and calibrate the DMM.",
                "Check 3.3 V LDO / VDDA rail voltage and VREFP decoupling capacitor; sagging USB power shifts VREFINT readings.",
            ),
            "dac1_adc4_loopback_ok" => (
                "AWG1 -> Scope CH1 DC Linearity",
                "DAC1 (12-bit, PA4) -> internal silicon pad -> ADC1_CH4",
                "Drives 3 static DC codes (25%, 50%, 75% of 3.3 V) on DAC1 and reads each point back on ADC1, checking worst-case absolute error.",
                "Verifies DAC output buffer drive, midscale virtual ground (1.65 V), and ADC1 linearity across the full dynamic range with zero external wires.",
                "Check that nothing external is shorting or heavily loading PA4 (J10 pin 3), and re-run Self-Calibration.",
            ),
            "dac2_adc5_loopback_ok" => (
                "AWG2 -> Scope CH2 DC Linearity",
                "DAC2 (12-bit, PA5) -> internal silicon pad -> ADC2_CH5",
                "Drives 3 static DC codes (25%, 50%, 75% of 3.3 V) on DAC2 and reads each point back on ADC2, verifying independent CH2 accuracy.",
                "Confirms the second channel matches CH1 — critical for accurate two-channel phase and gain-ratio Bode plots.",
                "Check that nothing external is shorting or heavily loading PA5 (J10 pin 4), and re-run Self-Calibration.",
            ),
            "awg_ac_loopback_ok" => (
                "Dynamic AC Waveform Loopback",
                "TIM4 + DMA2 -> DAC1 (2.5 kHz Sine) -> TIM3 + DMA1 -> ADC1/ADC2 (200 kSPS)",
                "Synthesizes a real 2.5 kHz sine wave via timer-paced DMA and simultaneously captures 512 samples at 200 kSPS, checking frequency & amplitude.",
                "Static DC tests can pass even if DMA, timers, or shared SRAM buffers are broken. This end-to-end AC test proves real-time waveform timing.",
                "Verify TIM3/TIM4/TIM7 triggers, DMAMUX routing, and that DMA buffers sit in shared AXI SRAM (not CPU-local DTCM).",
            ),
            "hsadc_20msps_ok" => (
                "20 MSPS HSADC Burst & Settled Floor",
                "USBHSPLL (480 MHz / 24) -> 10-bit HSADC0 (PC0) -> Burst DMA",
                "Captures a 256-sample burst at 20 MSPS after discarding initial pipeline settling cycles, verifying DMA completion and clean peak-to-peak floor.",
                "High-speed ADCs suffer startup reference transients if sampled too early. Checking settled Vpp guarantees clean sample-0 capture on fast edges.",
                "Verify PC0 has no large floating noise source attached and USBHSPLL 480 MHz clock is locked.",
            ),
            "scope_offset_ok" => (
                "Scope Zero Offset",
                "GND_ISO -> TMUX1108 Calibration Mux -> AFE -> AD9288",
                "Shorts the oscilloscope AFE input to isolated ground internally and verifies residual DC offset is within millivolts of 0.000 V.",
                "Op-amp input offset voltage gets multiplied by AFE gain; verifying and trimming zero offset keeps DC measurements accurate.",
                "Run Self-Calibration to re-trim zero offset, or inspect AFE op-amp bias and analog mux leakage.",
            ),
            "ref_2v5_ok" => (
                "Precision 2.500 V Reference (REF3025)",
                "REF3025 (2.500 V) -> TMUX1108 -> Scope AFE / DMM ADC",
                "Routes the precision 0.2% 2.500 V board reference into the measurement front-end and checks measured voltage against 2.500 V.",
                "Acts as the traceable on-board voltage standard that anchors every Scope, AWG, and DMM gain correction factor.",
                "Check REF3025 output pin voltage with a handheld multimeter and verify analog rail decoupling.",
            ),
            "psu_plus_ok" => (
                "V+ Programmable Power Rail",
                "V+ DAC Setpoint -> Buck/LDO -> INA219 Sense -> BIST Mux",
                "Commands V+ to a known test voltage and reads back voltage & current telemetry to verify closed-loop regulation and no short circuit.",
                "Catches blown pass transistors, tripped 300 mA foldback breakers, or breadboard shorts before powering a student's circuit.",
                "Disconnect external breadboard loads from V+ (Red jack) and click 'Clear Faults' in Power & DMM.",
            ),
            "psu_minus_ok" => (
                "V- Programmable Power Rail",
                "V- Inverting Stage -> INA219 Sense -> BIST Mux",
                "Commands V- to a known negative test voltage and verifies regulation and current-limit breaker health.",
                "Split-supply op-amp labs rely on clean symmetric ±V rails; a shorted V- rail will clip or latch analog circuits.",
                "Disconnect external breadboard loads from V- (Blue jack) and clear electronic breaker faults.",
            ),
            "dio_loopback_ok" => (
                "DIO Protection & PTC Polyfuse Check",
                "DIO0 -> 1 kOhm Loopback -> DIO1 (through 0603 PTC Polyfuses)",
                "Drives logic high/low patterns on DIO0 and verifies DIO1 reads them back through the series protection polyfuses and level shifters.",
                "Detects an open or damaged PTC polyfuse (e.g., after an accidental 12 V touch on a logic pin) before debugging SPI/I2C/SWD.",
                "Inspect the DIO protection PTCs / level shifter (SN74LVC4T245) or clear the simulated DIO fault in QEMU Virtual Bench.",
            ),
            "awg_loopback_ok" => (
                "AWG -> Scope Loopback Path",
                "AWG1/AWG2 -> TMUX1108 Loopback Mux -> Scope CH1/CH2",
                "Internally routes the AWG outputs directly into the oscilloscope inputs and verifies amplitude and frequency end-to-end.",
                "Proves both signal generation and acquisition work together — isolating instrument problems from breadboard wiring bugs.",
                "Check TMUX1108 control GPIOs, AWG output stage (LMH6643), and AFE mux selection.",
            ),
            _ => (
                "Hardware Subsystem Check",
                "Internal BIST Diagnostic Path",
                "Measures the subsystem against factory nominal limits and checks if the error falls inside tolerance.",
                "Automated built-in self-tests build confidence that measurements reflect your circuit, not a broken lab tool.",
                "Inspect the measured vs. expected value above and check board connections.",
            ),
        }
    }

    fn ui_self_test_tab(&mut self, ui: &mut egui::Ui) {
        // Prusa-style full-width health status banner
        let (banner_bg, banner_stroke, title_color, hero_title, hero_sub) = match &self.last_bist {
            Some(rep) if rep.all_passed => (
                Color32::from_rgb(20, 56, 32),
                Color32::from_rgb(66, 184, 102),
                Color32::LIGHT_GREEN,
                format!("ALL SELF-TESTS PASSED ({}/{})", rep.checks.len(), rep.checks.len()),
                format!(
                    "Completed in {} ms — hardware verified with zero external wires.",
                    rep.duration_ms
                ),
            ),
            Some(rep) => {
                let passed = rep.checks.iter().filter(|c| c.passed).count();
                (
                    Color32::from_rgb(72, 22, 22),
                    Color32::from_rgb(220, 72, 72),
                    Color32::from_rgb(255, 130, 130),
                    format!("SELF-TEST FAULT DETECTED ({passed}/{} PASSED)", rep.checks.len()),
                    format!(
                        "Completed in {} ms — inspect highlighted subsystem checks below.",
                        rep.duration_ms
                    ),
                )
            }
            None => (
                Color32::from_rgb(32, 42, 58),
                Color32::from_rgb(90, 140, 210),
                Color32::from_rgb(160, 205, 255),
                "READY FOR SELF-TEST & CALIBRATION".to_string(),
                "Zero-wire internal diagnostics (clocks, bandgap reference, DAC->ADC loopback, AC waveform, 20 MSPS HSADC).".to_string(),
            ),
        };

        egui::Frame::group(ui.style())
            .fill(banner_bg)
            .stroke(egui::Stroke::new(1.5_f32, banner_stroke))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(hero_title).size(18.0).strong().color(title_color));
                        ui.label(RichText::new(hero_sub).color(Color32::from_gray(225)));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Some(info) = &self.connected_info {
                            ui.label(
                                RichText::new(format!(
                                    "{} | {} | FW {}",
                                    info.board_name, info.mcu_name, info.firmware_version
                                ))
                                .monospace()
                                .small()
                                .color(Color32::from_gray(210)),
                            );
                        }
                    });
                });
            });

        ui.add_space(6.0);

        // One-click Prusa-style Wizard & Diagnostics Action Bar
        ui.horizontal_wrapped(|ui| {
            let wizard_btn = egui::Button::new(
                RichText::new("Run Full Wizard (Self-Cal -> Self-Test)")
                    .strong()
                    .color(Color32::BLACK),
            )
            .fill(Color32::from_rgb(110, 220, 145));
            if ui
                .add(wizard_btn)
                .on_hover_text(
                    "Runs zero-wire Self-Calibration followed immediately by Full Hardware BIST",
                )
                .clicked()
            {
                let _ = self.cmd_tx.send(AppCommand::RunSelfCal { reply: None });
                let _ = self.cmd_tx.send(AppCommand::RunBist { reply: None });
                self.status_line = "Running Full Calibration + Self-Test Wizard...".to_string();
            }
            if ui.button("Run Self-Test (BIST)").clicked() {
                let _ = self.cmd_tx.send(AppCommand::RunBist { reply: None });
            }
            if ui.button("Run Self-Calibration").clicked() {
                let _ = self.cmd_tx.send(AppCommand::RunSelfCal { reply: None });
            }
            ui.separator();
            if ui
                .button("Launch Zero-Wire Loopback Demo")
                .on_hover_text("Switches to Oscilloscope in Internal Loopback with 1 kHz Sine + 2 kHz Triangle")
                .clicked()
            {
                self.start_loopback_demo();
            }
            ui.separator();
            ui.checkbox(
                &mut self.self_test_teach_mode,
                "Explain Each Step (Teaching Mode)",
            );
        });

        ui.add_space(6.0);

        // Default preview check keys before BIST has been run
        const PREVIEW_KEYS: &[&str] = &[
            "v5f_480mhz_boot",
            "gpio_leds_ready",
            "cal_crc_ok",
            "vrefint_1v2_ok",
            "dac1_adc4_loopback_ok",
            "dac2_adc5_loopback_ok",
            "awg_ac_loopback_ok",
            "hsadc_20msps_ok",
        ];

        ui.columns(2, |cols| {
            // Left column: Prusa-style interactive checklist + Step-by-Step Educational Inspector
            cols[0].vertical(|ui| {
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.heading("Hardware Subsystem Self-Test Checklist");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new("Click any step to learn how & why")
                                    .small()
                                    .color(Color32::from_gray(165)),
                            );
                        });
                    });

                    if let Some(rep) = self.last_bist.clone() {
                        let total = rep.checks.len();
                        if total > 0 && self.self_test_selected_idx >= total {
                            self.self_test_selected_idx = 0;
                        }
                        let passed_cnt = rep.checks.iter().filter(|c| c.passed).count();
                        let frac = if total == 0 {
                            0.0
                        } else {
                            passed_cnt as f32 / total as f32
                        };
                        ui.add(
                            egui::ProgressBar::new(frac)
                                .text(format!("{passed_cnt} / {total} checks passed"))
                                .fill(if rep.all_passed {
                                    Color32::from_rgb(56, 168, 92)
                                } else {
                                    Color32::from_rgb(200, 65, 65)
                                }),
                        );
                        ui.add_space(6.0);

                        egui::ScrollArea::vertical().max_height(250.0).show(ui, |ui| {
                            egui::Grid::new("selftest_grid")
                                .striped(true)
                                .spacing([10.0, 5.0])
                                .show(ui, |ui| {
                                    ui.strong("#");
                                    ui.strong("Status");
                                    ui.strong("Subsystem Check");
                                    ui.strong("Measured");
                                    ui.strong("Target ± Tol");
                                    ui.strong("Margin");
                                    ui.end_row();

                                    for (idx, c) in rep.checks.iter().enumerate() {
                                        let (label, _, _, _, _) = Self::self_test_lesson(&c.name);
                                        let selected = idx == self.self_test_selected_idx;
                                        ui.label(
                                            RichText::new(format!("{}", idx + 1))
                                                .monospace()
                                                .color(Color32::GRAY),
                                        );
                                        if c.passed {
                                            ui.label(
                                                RichText::new("PASS")
                                                    .strong()
                                                    .color(Color32::LIGHT_GREEN),
                                            );
                                        } else {
                                            ui.label(
                                                RichText::new("FAIL").strong().color(Color32::RED),
                                            );
                                        }
                                        if ui.selectable_label(selected, label).clicked() {
                                            self.self_test_selected_idx = idx;
                                        }
                                        ui.label(
                                            RichText::new(format!("{:.4} {}", c.measured, c.unit))
                                                .monospace(),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "{:.3} ± {:.3}",
                                                c.expected, c.tolerance
                                            ))
                                            .monospace(),
                                        );

                                        let err = (c.measured - c.expected).abs();
                                        let margin = if c.tolerance > 1e-6 {
                                            (1.0 - (err / c.tolerance)).clamp(0.0, 1.0)
                                        } else if c.passed {
                                            1.0
                                        } else {
                                            0.0
                                        };
                                        let bar_color = if !c.passed {
                                            Color32::from_rgb(210, 60, 60)
                                        } else if margin > 0.5 {
                                            Color32::from_rgb(66, 184, 102)
                                        } else {
                                            Color32::from_rgb(230, 175, 45)
                                        };
                                        ui.add(
                                            egui::ProgressBar::new(margin)
                                                .desired_width(64.0)
                                                .fill(bar_color),
                                        );
                                        ui.end_row();
                                    }
                                });
                        });
                    } else {
                        if self.self_test_selected_idx >= PREVIEW_KEYS.len() {
                            self.self_test_selected_idx = 0;
                        }
                        ui.label(
                            "Click 'Run Full Wizard' above to test live silicon, or click any step below to explore what it verifies:",
                        );
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                            for (idx, key) in PREVIEW_KEYS.iter().enumerate() {
                                let (title, _, _, _, _) = Self::self_test_lesson(key);
                                let selected = idx == self.self_test_selected_idx;
                                if ui
                                    .selectable_label(selected, format!("Step {}: {title}", idx + 1))
                                    .clicked()
                                {
                                    self.self_test_selected_idx = idx;
                                }
                            }
                        });
                    }
                });

                // Interactive Step-by-Step Educational Lesson Panel
                if self.self_test_teach_mode {
                    ui.add_space(8.0);
                    let total_steps = self
                        .last_bist
                        .as_ref()
                        .map(|r| r.checks.len())
                        .unwrap_or(PREVIEW_KEYS.len())
                        .max(1);
                    let idx = self.self_test_selected_idx.min(total_steps - 1);
                    let active_key: String = self
                        .last_bist
                        .as_ref()
                        .and_then(|r| r.checks.get(idx).map(|c| c.name.clone()))
                        .unwrap_or_else(|| PREVIEW_KEYS[idx.min(PREVIEW_KEYS.len() - 1)].to_string());
                    let active_check = self
                        .last_bist
                        .as_ref()
                        .and_then(|r| r.checks.get(idx))
                        .cloned();
                    let (title, path, how, why, fail_tip) = Self::self_test_lesson(&active_key);

                    egui::Frame::group(ui.style())
                        .fill(Color32::from_rgb(24, 34, 48))
                        .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(75, 130, 195)))
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "Step {}/{total_steps}: {title}",
                                        idx + 1
                                    ))
                                    .size(15.0)
                                    .strong()
                                    .color(Color32::from_rgb(130, 200, 255)),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("Next >").clicked() {
                                            self.self_test_selected_idx = (idx + 1) % total_steps;
                                        }
                                        if ui.small_button("< Prev").clicked() {
                                            self.self_test_selected_idx =
                                                (idx + total_steps - 1) % total_steps;
                                        }
                                    },
                                );
                            });

                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new("Signal Path:").strong());
                                ui.label(
                                    RichText::new(path)
                                        .monospace()
                                        .color(Color32::from_rgb(255, 213, 79)),
                                );
                            });
                            if let Some(c) = active_check {
                                let status_txt = if c.passed {
                                    RichText::new(format!(
                                        "PASS — Measured {:.4} {} (spec {:.3} ± {:.3})",
                                        c.measured, c.unit, c.expected, c.tolerance
                                    ))
                                    .color(Color32::LIGHT_GREEN)
                                } else {
                                    RichText::new(format!(
                                        "FAIL — Measured {:.4} {} (spec {:.3} ± {:.3})",
                                        c.measured, c.unit, c.expected, c.tolerance
                                    ))
                                    .color(Color32::RED)
                                };
                                ui.label(status_txt.strong());
                            }
                            ui.add_space(4.0);
                            ui.label(RichText::new("How We Test It:").strong());
                            ui.label(RichText::new(how).color(Color32::from_gray(230)));
                            ui.add_space(3.0);
                            ui.label(RichText::new("Why Engineers Test This:").strong());
                            ui.label(RichText::new(why).color(Color32::from_gray(230)));
                            ui.add_space(3.0);
                            ui.label(
                                RichText::new("If This Fails (How to Debug):")
                                    .strong()
                                    .color(Color32::from_rgb(255, 195, 110)),
                            );
                            ui.label(RichText::new(fail_tip).color(Color32::from_gray(220)));
                        });
                }
            });

            // Right column: Calibration coefficients table + Interactive Calibration Stepper + Link Health
            cols[1].vertical(|ui| {
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.heading("Calibration Coefficients (CRC-32 Protected)");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new("Click a step below to walk through")
                                    .small()
                                    .color(Color32::from_gray(165)),
                            );
                        });
                    });
                    if let Some(cal) = self.last_cal {
                        let badge = if cal.valid {
                            RichText::new(format!("VALID  |  CRC-32: {:#010x}", cal.crc32))
                                .strong()
                                .color(Color32::LIGHT_GREEN)
                        } else {
                            RichText::new(format!("UNCALIBRATED  |  CRC-32: {:#010x}", cal.crc32))
                                .strong()
                                .color(Color32::YELLOW)
                        };
                        if ui
                            .selectable_label(self.cal_step_idx == 3, badge)
                            .on_hover_text("Click to inspect Step 4: IEEE CRC-32 Seal")
                            .clicked()
                        {
                            self.cal_step_idx = 3;
                        }
                        ui.add_space(4.0);

                        egui::Grid::new("cal_coeff_grid")
                            .striped(true)
                            .spacing([14.0, 4.0])
                            .show(ui, |ui| {
                                ui.strong("Channel / Path");
                                ui.strong("Gain Corr");
                                ui.strong("Zero Offset");
                                ui.end_row();

                                let rows: [(&str, f32, Option<f32>, Option<usize>); 9] = [
                                    ("Scope CH1", cal.ch1_gain_corr, Some(cal.ch1_offset_v), Some(1)),
                                    ("Scope CH2", cal.ch2_gain_corr, Some(cal.ch2_offset_v), Some(2)),
                                    ("AWG1 Out", cal.awg1_gain_corr, Some(cal.awg1_offset_v), Some(1)),
                                    ("AWG2 Out", cal.awg2_gain_corr, Some(cal.awg2_offset_v), Some(2)),
                                    ("DMM Volts", cal.dmm_v_gain_corr, None, Some(0)),
                                    ("DMM Ohms Ref", cal.dmm_ohm_ref_corr, None, None),
                                    ("PSU V+ Rail", cal.v_plus_gain_corr, None, None),
                                    ("PSU V- Rail", cal.v_minus_gain_corr, None, None),
                                    ("PSU V_PWR", cal.v_pwr_gain_corr, None, None),
                                ];
                                for (name, gain, off, step_link) in rows {
                                    if let Some(target_step) = step_link {
                                        let is_sel = self.cal_step_idx == target_step;
                                        if ui.selectable_label(is_sel, name).clicked() {
                                            self.cal_step_idx = target_step;
                                        }
                                    } else {
                                        ui.label(name);
                                    }
                                    ui.label(RichText::new(format!("{gain:.5}x")).monospace());
                                    if let Some(o) = off {
                                        ui.label(
                                            RichText::new(format!("{:+.2} mV", o * 1000.0))
                                                .monospace(),
                                        );
                                    } else {
                                        ui.label(RichText::new("—").color(Color32::GRAY));
                                    }
                                    ui.end_row();
                                }
                            });
                    } else {
                        ui.label("No calibration data received yet. Click 'Run Self-Calibration'.");
                    }

                    if self.self_test_teach_mode {
                        ui.add_space(6.0);
                        const CAL_STEPS: usize = 4;
                        let step = self.cal_step_idx.min(CAL_STEPS - 1);
                        let (step_title, step_path, step_how, step_why, step_live) = match step {
                            0 => (
                                "Measure On-Chip Bandgap (VREFINT)",
                                "1.200 V Silicon Bandgap -> ADC1_CH17 (32-sample avg)",
                                "Reads the temperature-stabilized internal 1.200 V bandgap against VDDA and computes dmm_v_gain_corr = 1.200 / VREF_meas.",
                                "ADCs measure voltages relative to VDDA (3.3 V). If USB power sags to 3.24 V, every reading drifts unless scaled against VREFINT.",
                                self.last_cal
                                    .map(|c| {
                                        format!(
                                            "Live result: DMM Gain = {:.5}x (est. VREFINT ≈ {:.4} V)",
                                            c.dmm_v_gain_corr,
                                            if c.dmm_v_gain_corr > 0.1 {
                                                1.20 / c.dmm_v_gain_corr
                                            } else {
                                                0.0
                                            }
                                        )
                                    })
                                    .unwrap_or_else(|| "Not run yet — click 'Run Self-Calibration'".to_string()),
                            ),
                            1 => (
                                "Scope CH1 Zero-Wire 3-Point Linear Fit",
                                "DAC1 (PA4) codes 1024 / 2048 / 3072 -> ADC1_CH4 (32-sample avg)",
                                "Steps DAC1 across -0.825 V, 0.000 V, and +0.825 V around 1.65 V midscale, solving V_true = (V_meas - offset) * gain.",
                                "Removes both DC zero offset (op-amp/buffer bias) and slope error so Scope CH1 reads accurate millivolts across the full range.",
                                self.last_cal
                                    .map(|c| {
                                        format!(
                                            "Live result: CH1 Gain = {:.5}x, Offset = {:+.2} mV",
                                            c.ch1_gain_corr,
                                            c.ch1_offset_v * 1000.0
                                        )
                                    })
                                    .unwrap_or_else(|| "Not run yet — click 'Run Self-Calibration'".to_string()),
                            ),
                            2 => (
                                "Scope CH2 Zero-Wire 3-Point Linear Fit",
                                "DAC2 (PA5) codes 1024 / 2048 / 3072 -> ADC2_CH5 (32-sample avg)",
                                "Independently sweeps DAC2 -> ADC2 across the same 3 points and computes CH2's own gain & offset, then restores running AWG DMA.",
                                "Two-channel measurements like Bode plots compute 20*log10(CH2/CH1); matching CH2 to CH1 prevents fake dB gain tilt.",
                                self.last_cal
                                    .map(|c| {
                                        format!(
                                            "Live result: CH2 Gain = {:.5}x, Offset = {:+.2} mV",
                                            c.ch2_gain_corr,
                                            c.ch2_offset_v * 1000.0
                                        )
                                    })
                                    .unwrap_or_else(|| "Not run yet — click 'Run Self-Calibration'".to_string()),
                            ),
                            _ => (
                                "Seal with IEEE CRC-32 & Apply Live",
                                "CalibrationData (13 floats) -> IEEE 802.3 CRC-32 -> Active Scope/DMM",
                                "Computes a 32-bit CRC checksum over all calibration floats, sets valid=true, and immediately applies corrections to every capture.",
                                "If power fails mid-write or flash flips a bit, CRC verification catches it and safely falls back to unity (1.0x, 0 mV) instead of corrupt data.",
                                self.last_cal
                                    .map(|c| {
                                        format!(
                                            "Live result: valid={} | CRC-32 = {:#010x}",
                                            c.valid, c.crc32
                                        )
                                    })
                                    .unwrap_or_else(|| "Not run yet — click 'Run Self-Calibration'".to_string()),
                            ),
                        };

                        egui::Frame::group(ui.style())
                            .fill(Color32::from_rgb(24, 40, 30))
                            .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(70, 155, 100)))
                            .inner_margin(egui::Margin::same(10))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "Cal Step {}/{CAL_STEPS}: {step_title}",
                                            step + 1
                                        ))
                                        .size(14.5)
                                        .strong()
                                        .color(Color32::from_rgb(145, 235, 170)),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.small_button("Next >").clicked() {
                                                self.cal_step_idx = (step + 1) % CAL_STEPS;
                                            }
                                            if ui.small_button("< Prev").clicked() {
                                                self.cal_step_idx =
                                                    (step + CAL_STEPS - 1) % CAL_STEPS;
                                            }
                                        },
                                    );
                                });
                                ui.add_space(3.0);
                                ui.horizontal_wrapped(|ui| {
                                    for i in 0..CAL_STEPS {
                                        let lbl = match i {
                                            0 => "1. VREFINT",
                                            1 => "2. CH1 Fit",
                                            2 => "3. CH2 Fit",
                                            _ => "4. CRC-32",
                                        };
                                        if ui.selectable_label(step == i, lbl).clicked() {
                                            self.cal_step_idx = i;
                                        }
                                    }
                                });
                                ui.add_space(3.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new("Path:").strong());
                                    ui.label(
                                        RichText::new(step_path)
                                            .monospace()
                                            .small()
                                            .color(Color32::from_rgb(255, 213, 79)),
                                    );
                                });
                                ui.label(
                                    RichText::new(step_live)
                                        .strong()
                                        .color(Color32::LIGHT_GREEN),
                                );
                                ui.add_space(3.0);
                                ui.label(RichText::new("How:").strong());
                                ui.label(
                                    RichText::new(step_how)
                                        .small()
                                        .color(Color32::from_gray(230)),
                                );
                                ui.add_space(2.0);
                                ui.label(RichText::new("Why:").strong());
                                ui.label(
                                    RichText::new(step_why)
                                        .small()
                                        .color(Color32::from_gray(225)),
                                );
                            });
                    }
                });

                ui.add_space(8.0);
                ui.group(|ui| {
                    ui.heading("Live Board & Link Health");
                    if let Some(fw) = &self.last_fw {
                        if let Some(eth) = parse_eth_status(&fw.status_message) {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new("Ethernet PHY (J11):").strong());
                                if eth.link_up {
                                    ui.label(
                                        RichText::new(format!(
                                            "● LINK UP ({} Mbps)",
                                            eth.speed_mbps
                                        ))
                                        .strong()
                                        .color(Color32::LIGHT_GREEN),
                                    );
                                } else {
                                    ui.label(
                                        RichText::new("○ LINK DOWN (No Cable / Auto-Neg)")
                                            .strong()
                                            .color(Color32::from_rgb(255, 193, 7)),
                                    );
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "| RX: {} pkts  TX: {} pkts",
                                        eth.rx_packets, eth.tx_packets
                                    ))
                                    .monospace()
                                    .color(Color32::from_gray(215)),
                                );
                            });
                        }
                        ui.label(
                            RichText::new(&fw.status_message)
                                .monospace()
                                .color(Color32::from_rgb(150, 215, 255)),
                        );
                        ui.label(format!(
                            "Active FW: {} | Confirmed: {} | Flash Slot: {} KB",
                            fw.active_version, fw.image_confirmed, fw.slot_size_kb
                        ));
                    } else {
                        ui.label("Connect to a device to inspect clock, VREFINT, and Ethernet link health.");
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Refresh Hardware Info").clicked() {
                            let _ = self.cmd_tx.send(AppCommand::FwGetInfo { reply: None });
                        }
                        if ui.button("Open Bus Pirate & FW Tab").clicked() {
                            self.active_tab = ActiveTab::BusPirateBist;
                            self.shared.update(|s| s.active_tab = ActiveTab::BusPirateBist);
                        }
                    });
                });
            });
        });
    }

    fn ui_bp_bist_tab(&mut self, ui: &mut egui::Ui) {
        ui.columns(2, |cols| {
            cols[0].group(|ui| {
                ui.heading("Bus Pirate Interactive CLI");
                ui.horizontal_wrapped(|ui| {
                    for preset in ["?", "i", "v", "m i2c", "[0x08 r:2]", "[0x40 r:2]", "vref 3.3"] {
                        if ui.button(preset).clicked() {
                            let _ = self.cmd_tx.send(AppCommand::BusPirateCmd {
                                cmd: preset.to_string(),
                                reply: None,
                            });
                        }
                    }
                });
                ui.horizontal(|ui| {
                    let resp = ui.text_edit_singleline(&mut self.bp_input);
                    if (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                        || ui.button("Send").clicked()
                    {
                        let cmd = self.bp_input.trim().to_string();
                        if !cmd.is_empty() {
                            let _ = self.cmd_tx.send(AppCommand::BusPirateCmd {
                                cmd,
                                reply: None,
                            });
                            self.bp_input.clear();
                        }
                    }
                });
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for line in &self.bp_log {
                        ui.label(RichText::new(line).monospace());
                    }
                });
            });

            cols[1].group(|ui| {
                ui.heading("Firmware OTA (MCUboot) & 8 MB QSPI USB Drive");
                if let Some(fw) = &self.last_fw {
                    ui.label(format!(
                        "Active: {} | Confirmed: {} | QSPI: {} KB | MSC: {}",
                        fw.active_version,
                        fw.image_confirmed,
                        fw.qspi_size_kb,
                        if fw.msc_mode_active { "ACTIVE" } else { "off" }
                    ));
                    ui.label(RichText::new(&fw.status_message).small());
                    let msc_active = fw.msc_mode_active;
                    ui.horizontal(|ui| {
                        if ui.button("Refresh FW Info").clicked() {
                            let _ = self.cmd_tx.send(AppCommand::FwGetInfo { reply: None });
                        }
                        if ui.button("Confirm Active Image").clicked() {
                            let _ = self.cmd_tx.send(AppCommand::FwConfirm { reply: None });
                        }
                        let msc_label = if msc_active {
                            "Exit QSPI USB Drive (MSC)"
                        } else {
                            "Mount QSPI USB Drive (MSC)"
                        };
                        if ui.button(msc_label).clicked() {
                            let _ = self.cmd_tx.send(AppCommand::FwEnterMsc {
                                req: v1::FirmwareMscRequest {
                                    enable: !msc_active,
                                    mount_readonly: false,
                                },
                                reply: None,
                            });
                        }
                    });
                } else if ui.button("Query Firmware Info").clicked() {
                    let _ = self.cmd_tx.send(AppCommand::FwGetInfo { reply: None });
                }

                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Looking for BIST & Calibration?");
                    if ui.button("Open Self-Test & Cal Tab").clicked() {
                        self.active_tab = ActiveTab::SelfTest;
                        self.shared.update(|s| s.active_tab = ActiveTab::SelfTest);
                    }
                });
            });
        });
    }

    fn ui_sim_tab(&mut self, ui: &mut egui::Ui) {
        ui.columns(2, |cols| {
            cols[0].group(|ui| {
                ui.heading("Virtual Circuit Under Test (QEMU Plant)");
                let mut changed = false;
                for (label, d) in [
                    ("RC Low-Pass Filter (AWG1 -> CH2)", sim_v1::VirtualDutType::DutRcLowpass),
                    ("RLC Bandpass Resonator", sim_v1::VirtualDutType::DutRlcResonator),
                    ("Direct Loopback (AWG1->CH1, AWG2->CH2)", sim_v1::VirtualDutType::DutLoopback),
                    ("IR LED Morse Code Beacon", sim_v1::VirtualDutType::DutMorseIr),
                    ("Silicon Diode Clipper (0.68V)", sim_v1::VirtualDutType::DutDiodeClipper),
                    ("Resistor Divider Load", sim_v1::VirtualDutType::DutResistorLoad),
                ] {
                    if ui.radio_value(&mut self.sim_dut, d, label).clicked() {
                        changed = true;
                    }
                }
                changed |= ui
                    .add(
                        egui::Slider::new(&mut self.sim_r_ohms, 100.0..=100_000.0)
                            .logarithmic(true)
                            .text("R (Ohm)"),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut self.sim_c_nf, 1.0..=10_000.0)
                            .logarithmic(true)
                            .text("C (nF)"),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut self.sim_l_mh, 0.1..=100.0)
                            .logarithmic(true)
                            .text("L (mH)"),
                    )
                    .changed();
                ui.horizontal(|ui| {
                    ui.label("Simulated USB-C PD Charger:");
                    for &w in &[15u32, 30, 45, 65] {
                        if ui.selectable_value(&mut self.sim_pd_w, w, format!("{w}W")).clicked() {
                            changed = true;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Morse Text:");
                    if ui.text_edit_singleline(&mut self.sim_morse).lost_focus() {
                        changed = true;
                    }
                });
                if changed || ui.button("Apply Virtual Bench").clicked() {
                    self.send_sim_dut();
                }
            });

            cols[1].group(|ui| {
                ui.heading("Classroom Fault Injection");
                let mut chg = false;
                chg |= ui
                    .checkbox(&mut self.fault_short_vp, "Short V+ to GND (trips 300 mA foldback)")
                    .changed();
                chg |= ui
                    .checkbox(&mut self.fault_short_vm, "Short V- to GND (trips 300 mA foldback)")
                    .changed();
                chg |= ui
                    .checkbox(&mut self.fault_short_vpwr, "Short V_PWR to GND (trips PD breaker)")
                    .changed();
                chg |= ui
                    .checkbox(&mut self.fault_dmm_ov, "Inject +24V onto DMM (trips 220R PTC in Ohms)")
                    .changed();
                chg |= ui
                    .checkbox(&mut self.fault_dio_ptc, "Open DIO2 PTC polyfuse (BIST detects)")
                    .changed();
                if ui.button("Clear All Simulated Faults").clicked() {
                    self.fault_short_vp = false;
                    self.fault_short_vm = false;
                    self.fault_short_vpwr = false;
                    self.fault_dmm_ov = false;
                    self.fault_dio_ptc = false;
                    chg = true;
                }
                if chg {
                    self.send_sim_faults();
                }
            });
        });
    }
}

impl eframe::App for NearlyBenchApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_events();
        ctx.request_repaint_after(std::time::Duration::from_millis(60));

        egui::TopBottomPanel::top("top_toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading(RichText::new("NearlyBench").strong());
                ui.separator();
                ui.label("Device:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.rpc_addr)
                        .desired_width(135.0)
                        .hint_text("127.0.0.1:4441 or usb"),
                );
                if ui.button("Connect").clicked() {
                    let _ = self.cmd_tx.send(AppCommand::Connect(self.rpc_addr.clone()));
                }

                let conn_badge = if self.connected_info.is_some() {
                    RichText::new("● ONLINE").color(Color32::LIGHT_GREEN)
                } else {
                    RichText::new("● OFFLINE").color(Color32::RED)
                };
                ui.label(conn_badge);

                if let Some(eth) = self
                    .last_fw
                    .as_ref()
                    .and_then(|fw| parse_eth_status(&fw.status_message))
                {
                    let (eth_text, eth_tip) = if eth.link_up {
                        (
                            RichText::new(format!("● ETH {}M", eth.speed_mbps))
                                .strong()
                                .color(Color32::from_rgb(90, 225, 145)),
                            format!(
                                "On-board 10/100M Ethernet UP ({} Mbps)\nRX: {} packets | TX: {} packets\nClick to inspect Board & Link Health.",
                                eth.speed_mbps, eth.rx_packets, eth.tx_packets
                            ),
                        )
                    } else {
                        (
                            RichText::new("○ ETH DOWN")
                                .strong()
                                .color(Color32::from_rgb(255, 193, 7)),
                            format!(
                                "On-board Ethernet Link DOWN (0 Mbps)\nRX: {} packets | TX: {} packets\nPlug RJ45 cable into J11 or inspect Link Health.",
                                eth.rx_packets, eth.tx_packets
                            ),
                        )
                    };
                    if ui
                        .add(egui::Label::new(eth_text).sense(egui::Sense::click()))
                        .on_hover_text(eth_tip)
                        .clicked()
                    {
                        self.active_tab = ActiveTab::SelfTest;
                        self.shared.update(|s| s.active_tab = ActiveTab::SelfTest);
                    }
                }

                ui.separator();
                let run_label = if self.running { "⏸ STOP" } else { "▶ RUN" };
                if ui.button(run_label).clicked() {
                    self.running = !self.running;
                    let _ = self.cmd_tx.send(AppCommand::SetRunning(self.running));
                }
                if ui.button("SINGLE").clicked() {
                    self.running = false;
                    let _ = self.cmd_tx.send(AppCommand::SetRunning(false));
                    let _ = self.cmd_tx.send(AppCommand::SingleCapture {
                        include_samples: false,
                        reply: None,
                    });
                }
                if ui.button("BIST").clicked() {
                    self.active_tab = ActiveTab::SelfTest;
                    self.shared.update(|s| s.active_tab = ActiveTab::SelfTest);
                    let _ = self.cmd_tx.send(AppCommand::RunBist { reply: None });
                }
                if ui
                    .button("Self-Cal")
                    .on_hover_text("Run zero-wire internal VREFINT + DAC->ADC self-calibration")
                    .clicked()
                {
                    self.active_tab = ActiveTab::SelfTest;
                    self.shared.update(|s| s.active_tab = ActiveTab::SelfTest);
                    let _ = self.cmd_tx.send(AppCommand::RunSelfCal { reply: None });
                }
                if ui
                    .button("Demo")
                    .on_hover_text(
                        "One-click zero-wire demo: Internal Loopback ON + 1 kHz Sine & 2 kHz Triangle",
                    )
                    .clicked()
                {
                    self.start_loopback_demo();
                }

                if !self.control_bind.is_empty() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("App RPC: http://{}/rpc", self.control_bind))
                                .small()
                                .color(Color32::from_rgb(130, 190, 255)),
                        );
                    });
                }
            });

            ui.separator();
            ui.horizontal(|ui| {
                let prev = self.active_tab;
                ui.selectable_value(&mut self.active_tab, ActiveTab::Scope, "Oscilloscope & FFT");
                ui.selectable_value(&mut self.active_tab, ActiveTab::Bode, "Bode Plotter");
                ui.selectable_value(&mut self.active_tab, ActiveTab::Awg, "AWG (Gen 1/2)");
                ui.selectable_value(&mut self.active_tab, ActiveTab::PowerDmm, "Power & DMM");
                ui.selectable_value(&mut self.active_tab, ActiveTab::SelfTest, "Self-Test & Cal");
                ui.selectable_value(&mut self.active_tab, ActiveTab::BusPirateBist, "Bus Pirate & FW");
                ui.selectable_value(&mut self.active_tab, ActiveTab::Dap, "CMSIS-DAP Probe");
                if self.connected_info.as_ref().map(|i| i.is_simulator).unwrap_or(true) {
                    ui.selectable_value(&mut self.active_tab, ActiveTab::SimBench, "QEMU Virtual Bench");
                }
                if self.active_tab != prev {
                    let tab = self.active_tab;
                    self.shared.update(|s| s.active_tab = tab);
                }
            });
        });

        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status_line);
                if !self.last_remote_note.is_empty() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(&self.last_remote_note)
                                .small()
                                .color(Color32::from_rgb(180, 225, 160)),
                        );
                    });
                }
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            self.ui_teaching_banner(ui);
            match self.active_tab {
                ActiveTab::Scope => self.ui_scope_tab(ui),
                ActiveTab::Bode => self.ui_bode_tab(ui),
                ActiveTab::Awg => self.ui_awg_tab(ui),
                ActiveTab::PowerDmm => self.ui_power_dmm_tab(ui),
                ActiveTab::SelfTest => self.ui_self_test_tab(ui),
                ActiveTab::BusPirateBist => self.ui_bp_bist_tab(ui),
                ActiveTab::Dap => self.ui_dap_tab(ui),
                ActiveTab::SimBench => self.ui_sim_tab(ui),
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ch32h417_eth_link_status() {
        assert_eq!(
            parse_eth_status("H417 480MHz/120MHz BRR=1042 VREF=1.21V ETH=UP:100M(17/16)"),
            Some(EthLinkInfo {
                link_up: true,
                speed_mbps: 100,
                rx_packets: 17,
                tx_packets: 16,
            })
        );
        assert_eq!(
            parse_eth_status("H417 480MHz/120MHz BRR=1042 VREF=1.21V ETH=DN:0M(0/0)"),
            Some(EthLinkInfo {
                link_up: false,
                speed_mbps: 0,
                rx_packets: 0,
                tx_packets: 0,
            })
        );
        assert_eq!(parse_eth_status("QEMU simulator ready"), None);
    }
}
