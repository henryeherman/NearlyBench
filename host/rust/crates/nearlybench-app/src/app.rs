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
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    for line in &self.bp_log {
                        ui.label(RichText::new(line).monospace());
                    }
                });
            });

            cols[1].group(|ui| {
                ui.heading("Built-In Self-Test (BIST) & Self-Calibration");
                ui.horizontal(|ui| {
                    if ui.button("Run Self-Test (<2s)").clicked() {
                        let _ = self.cmd_tx.send(AppCommand::RunBist { reply: None });
                    }
                    if ui.button("Run Self-Calibration").clicked() {
                        let _ = self.cmd_tx.send(AppCommand::RunSelfCal { reply: None });
                    }
                });

                if let Some(rep) = &self.last_bist {
                    let badge = if rep.all_passed {
                        RichText::new("ALL CHECKS PASSED")
                            .strong()
                            .color(Color32::LIGHT_GREEN)
                    } else {
                        RichText::new("FAULT DETECTED").strong().color(Color32::RED)
                    };
                    ui.label(badge);
                    egui::Grid::new("bist_grid").striped(true).show(ui, |ui| {
                        ui.strong("Check");
                        ui.strong("Status");
                        ui.strong("Measured");
                        ui.strong("Expected");
                        ui.end_row();
                        for c in &rep.checks {
                            ui.label(&c.name);
                            ui.label(if c.passed {
                                RichText::new("PASS").color(Color32::LIGHT_GREEN)
                            } else {
                                RichText::new("FAIL").color(Color32::RED)
                            });
                            ui.label(format!("{:.3} {}", c.measured, c.unit));
                            ui.label(format!("{:.3} ± {:.3}", c.expected, c.tolerance));
                            ui.end_row();
                        }
                    });
                }

                if let Some(cal) = &self.last_cal {
                    ui.separator();
                    ui.label(format!(
                        "Calibration CRC-32: {:#010x} (valid={}) | CH1 gain={:.4} | CH2 gain={:.4}",
                        cal.crc32, cal.valid, cal.ch1_gain_corr, cal.ch2_gain_corr
                    ));
                }

                ui.separator();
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
                    self.active_tab = ActiveTab::BusPirateBist;
                    self.shared.update(|s| s.active_tab = ActiveTab::BusPirateBist);
                    let _ = self.cmd_tx.send(AppCommand::RunBist { reply: None });
                }
                if ui
                    .button("Self-Cal")
                    .on_hover_text("Run zero-wire internal VREFINT + DAC->ADC self-calibration")
                    .clicked()
                {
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
                ui.selectable_value(&mut self.active_tab, ActiveTab::BusPirateBist, "Bus Pirate & BIST");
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
                ActiveTab::BusPirateBist => self.ui_bp_bist_tab(ui),
                ActiveTab::Dap => self.ui_dap_tab(ui),
                ActiveTab::SimBench => self.ui_sim_tab(ui),
            }
        });
    }
}
