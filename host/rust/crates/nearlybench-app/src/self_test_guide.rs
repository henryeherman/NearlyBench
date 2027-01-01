// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Shared educational curriculum & structured JSON metadata for Self-Test (BIST)
// and Self-Calibration steps. Used by both the egui GUI (`app.rs`) and the
// AI-driven JSON-RPC / MCP control interface (`control_rpc.rs`).

use nearlybench_core::v1;
use serde_json::{json, Value};

use crate::state::LiveAppSnapshot;

#[derive(Debug, Clone, Copy)]
pub struct StepLesson {
    pub key: &'static str,
    pub title: &'static str,
    pub signal_path: &'static str,
    pub how_it_works: &'static str,
    pub why_it_matters: &'static str,
    pub if_it_fails: &'static str,
}

/// Default CH32H417 BIST check order shown before the first BIST run completes.
pub const PREVIEW_BIST_KEYS: &[&str] = &[
    "v5f_480mhz_boot",
    "gpio_leds_ready",
    "cal_crc_ok",
    "vrefint_1v2_ok",
    "dac1_adc4_loopback_ok",
    "dac2_adc5_loopback_ok",
    "awg_ac_loopback_ok",
    "hsadc_20msps_ok",
    "dio_pupd_ok",
    "dio_walking_bridge_ok",
    "ext_probe_pins_ok",
];

pub const CAL_STEP_KEYS: &[&str] = &["vrefint", "ch1_fit", "ch2_fit", "crc32"];

pub fn bist_lesson(raw: &str) -> StepLesson {
    match raw {
        "v5f_480mhz_boot" => StepLesson {
            key: "v5f_480mhz_boot",
            title: "MCU Core Clock (480 MHz)",
            signal_path: "25 MHz XTAL -> USBHS PLL (480 MHz) -> QingKe V5F Core / 120 MHz HCLK",
            how_it_works: "Reads the RCC clock tree & PLL lock registers to verify the V5F core and peripheral timers are running at exact nominal frequency.",
            why_it_matters: "Every oscilloscope sample rate, FFT frequency bin, AWG tone frequency, and UART baud rate is divided directly from this master clock.",
            if_it_fails: "Check crystal oscillator / PLL lock, or reset the board (WCH-LinkE debug attach can temporarily drop clock to 400 MHz until reset).",
        },
        "gpio_leds_ready" => StepLesson {
            key: "gpio_leds_ready",
            title: "Board Status LEDs & GPIO Bus",
            signal_path: "GPIO Port C (PC2 Green, PC3 Blue) via Zephyr GPIO driver",
            how_it_works: "Verifies the GPIO peripheral clocks and pin-mux controller initialized cleanly and can toggle on-board status indicators.",
            why_it_matters: "Confirms the low-level digital I/O subsystem and devicetree pin bindings are healthy before driving external headers.",
            if_it_fails: "Verify board devicetree overlay and GPIO peripheral clock enable bits.",
        },
        "cal_crc_ok" => StepLesson {
            key: "cal_crc_ok",
            title: "Calibration Integrity (CRC-32)",
            signal_path: "CalibrationData struct -> IEEE 802.3 CRC-32 checksum",
            how_it_works: "Recomputes the 32-bit CRC over all gain/offset calibration floats and verifies the table is marked valid.",
            why_it_matters: "A single flipped bit in flash calibration could silently scale every voltage measurement by a garbage factor; CRC-32 guarantees safe fallback.",
            if_it_fails: "Click 'Run Self-Calibration' to generate and checksum a fresh calibration table.",
        },
        "vrefint_1v2_ok" => StepLesson {
            key: "vrefint_1v2_ok",
            title: "Internal Bandgap Reference (VREFINT)",
            signal_path: "On-chip 1.20 V Bandgap -> ADC1_CH17 (16-sample average)",
            how_it_works: "Samples the MCU's temperature-stabilized silicon bandgap (~1.20 V) against VDDA to verify ADC reference health and actual supply voltage.",
            why_it_matters: "An ADC only measures voltages as a ratio of VDDA. Measuring a known internal bandgap lets us detect sagging USB power and calibrate the DMM.",
            if_it_fails: "Check 3.3 V LDO / VDDA rail voltage and VREFP decoupling capacitor; sagging USB power shifts VREFINT readings.",
        },
        "dac1_adc4_loopback_ok" => StepLesson {
            key: "dac1_adc4_loopback_ok",
            title: "AWG1 -> Scope CH1 DC Linearity",
            signal_path: "DAC1 (12-bit, PA4) -> internal silicon pad -> ADC1_CH4",
            how_it_works: "Drives 3 static DC codes (25%, 50%, 75% of 3.3 V) on DAC1 and reads each point back on ADC1, checking worst-case absolute error.",
            why_it_matters: "Verifies DAC output buffer drive, midscale virtual ground (1.65 V), and ADC1 linearity across the full dynamic range with zero external wires.",
            if_it_fails: "Check that nothing external is shorting or heavily loading PA4 (J10 pin 3), and re-run Self-Calibration.",
        },
        "dac2_adc5_loopback_ok" => StepLesson {
            key: "dac2_adc5_loopback_ok",
            title: "AWG2 -> Scope CH2 DC Linearity",
            signal_path: "DAC2 (12-bit, PA5) -> internal silicon pad -> ADC2_CH5",
            how_it_works: "Drives 3 static DC codes (25%, 50%, 75% of 3.3 V) on DAC2 and reads each point back on ADC2, verifying independent CH2 accuracy.",
            why_it_matters: "Confirms the second channel matches CH1 — critical for accurate two-channel phase and gain-ratio Bode plots.",
            if_it_fails: "Check that nothing external is shorting or heavily loading PA5 (J10 pin 4), and re-run Self-Calibration.",
        },
        "awg_ac_loopback_ok" => StepLesson {
            key: "awg_ac_loopback_ok",
            title: "Dynamic AC Waveform Loopback",
            signal_path: "TIM4 + DMA2 -> DAC1 (2.5 kHz Sine) -> TIM3 + DMA1 -> ADC1/ADC2 (200 kSPS)",
            how_it_works: "Synthesizes a real 2.5 kHz sine wave via timer-paced DMA and simultaneously captures 512 samples at 200 kSPS, checking frequency & amplitude.",
            why_it_matters: "Static DC tests can pass even if DMA, timers, or shared SRAM buffers are broken. This end-to-end AC test proves real-time waveform timing.",
            if_it_fails: "Verify TIM3/TIM4/TIM7 triggers, DMAMUX routing, and that DMA buffers sit in shared AXI SRAM (not CPU-local DTCM).",
        },
        "hsadc_20msps_ok" => StepLesson {
            key: "hsadc_20msps_ok",
            title: "20 MSPS HSADC Burst & Settled Floor",
            signal_path: "USBHSPLL (480 MHz / 24) -> 10-bit HSADC0 (PC0) -> Burst DMA",
            how_it_works: "Captures a 256-sample burst at 20 MSPS after discarding initial pipeline settling cycles, verifying DMA completion and clean peak-to-peak floor.",
            why_it_matters: "High-speed ADCs suffer startup reference transients if sampled too early. Checking settled Vpp guarantees clean sample-0 capture on fast edges.",
            if_it_fails: "Verify PC0 has no large floating noise source attached and USBHSPLL 480 MHz clock is locked.",
        },
        "dio_pupd_ok" => StepLesson {
            key: "dio_pupd_ok",
            title: "DIO 0-7 Pull-Up / Pull-Down Rail Short Check",
            signal_path: "GPIOD PD0..PD7 (Internal ~40 kOhm Pull-Up -> 0xFF, Pull-Down -> 0x00)",
            how_it_works: "Enables each pin's internal ~40 kOhm pull-up (verifying all 8 read HIGH = 0xFF) then switches to internal pull-down (verifying all 8 read LOW = 0x00).",
            why_it_matters: "Instantly catches any pin shorted to GND, shorted to 3.3 V, or a blown ESD clamp diode with zero external jumper wires.",
            if_it_fails: "Disconnect breadboard jumpers from PD0..PD7 (J9/J5) or inspect for solder shorts to GND/3.3V and damaged ESD diodes.",
        },
        "dio_walking_bridge_ok" => StepLesson {
            key: "dio_walking_bridge_ok",
            title: "DIO 0-7 Walking-1/0 Solder-Bridge & Tri-State Scan",
            signal_path: "GPIOD PD0..PD7 (Output HIGH/LOW vs Neighbor Pull-Down/Up + Floating Hold)",
            how_it_works: "Drives one pin at a time HIGH while the other 7 hold Pull-Down (Walking-1), repeats inverted (Walking-0), then verifies Tri-State charge-hold and pull-down RC decay.",
            why_it_matters: "Standard boundary-scan EOL test: pinpoints adjacent-pin solder bridges, accidental breadboard shorts, or heavy capacitive/leaky loads automatically.",
            if_it_fails: "Check adjacent pins on header J9/J5 for solder bridges or remove external wires tying two DIO pins together.",
        },
        "ext_probe_pins_ok" => StepLesson {
            key: "ext_probe_pins_ok",
            title: "External Probe Pads PU/PD & Bridge Check",
            signal_path: "PA3 (DMM), PA6/PA7 (External Scope J10.5/6), PC0 (HSADC0) -> Restored to Analog",
            how_it_works: "Briefly tests all 4 external analog/probe pads through Pull-Up, Pull-Down, Walking-1/0 bridge scan, and Tri-State hold/decay, then returns them to high-Z Analog mode.",
            why_it_matters: "Verifies the external BNC/header probe inputs are free of rail shorts, pin-to-pin bridges, or accidental live connections before analog measurements.",
            if_it_fails: "Disconnect any external test leads or jumpers from J10 (PA3/PA6/PA7) and P2 (PC0), then re-run Self-Test.",
        },
        "scope_offset_ok" => StepLesson {
            key: "scope_offset_ok",
            title: "Scope Zero Offset",
            signal_path: "GND_ISO -> TMUX1108 Calibration Mux -> AFE -> AD9288",
            how_it_works: "Shorts the oscilloscope AFE input to isolated ground internally and verifies residual DC offset is within millivolts of 0.000 V.",
            why_it_matters: "Op-amp input offset voltage gets multiplied by AFE gain; verifying and trimming zero offset keeps DC measurements accurate.",
            if_it_fails: "Run Self-Calibration to re-trim zero offset, or inspect AFE op-amp bias and analog mux leakage.",
        },
        "ref_2v5_ok" => StepLesson {
            key: "ref_2v5_ok",
            title: "Precision 2.500 V Reference (REF3025)",
            signal_path: "REF3025 (2.500 V) -> TMUX1108 -> Scope AFE / DMM ADC",
            how_it_works: "Routes the precision 0.2% 2.500 V board reference into the measurement front-end and checks measured voltage against 2.500 V.",
            why_it_matters: "Acts as the traceable on-board voltage standard that anchors every Scope, AWG, and DMM gain correction factor.",
            if_it_fails: "Check REF3025 output pin voltage with a handheld multimeter and verify analog rail decoupling.",
        },
        "psu_plus_ok" => StepLesson {
            key: "psu_plus_ok",
            title: "V+ Programmable Power Rail",
            signal_path: "V+ DAC Setpoint -> Buck/LDO -> INA219 Sense -> BIST Mux",
            how_it_works: "Commands V+ to a known test voltage and reads back voltage & current telemetry to verify closed-loop regulation and no short circuit.",
            why_it_matters: "Catches blown pass transistors, tripped 300 mA foldback breakers, or breadboard shorts before powering a student's circuit.",
            if_it_fails: "Disconnect external breadboard loads from V+ (Red jack) and click 'Clear Faults' in Power & DMM.",
        },
        "psu_minus_ok" => StepLesson {
            key: "psu_minus_ok",
            title: "V- Programmable Power Rail",
            signal_path: "V- Inverting Stage -> INA219 Sense -> BIST Mux",
            how_it_works: "Commands V- to a known negative test voltage and verifies regulation and current-limit breaker health.",
            why_it_matters: "Split-supply op-amp labs rely on clean symmetric ±V rails; a shorted V- rail will clip or latch analog circuits.",
            if_it_fails: "Disconnect external breadboard loads from V- (Blue jack) and clear electronic breaker faults.",
        },
        "dio_loopback_ok" => StepLesson {
            key: "dio_loopback_ok",
            title: "DIO Protection & PTC Polyfuse Check",
            signal_path: "DIO0 -> 1 kOhm Loopback -> DIO1 (through 0603 PTC Polyfuses)",
            how_it_works: "Drives logic high/low patterns on DIO0 and verifies DIO1 reads them back through the series protection polyfuses and level shifters.",
            why_it_matters: "Detects an open or damaged PTC polyfuse (e.g., after an accidental 12 V touch on a logic pin) before debugging SPI/I2C/SWD.",
            if_it_fails: "Inspect the DIO protection PTCs / level shifter (SN74LVC4T245) or clear the simulated DIO fault in QEMU Virtual Bench.",
        },
        "awg_loopback_ok" => StepLesson {
            key: "awg_loopback_ok",
            title: "AWG -> Scope Loopback Path",
            signal_path: "AWG1/AWG2 -> TMUX1108 Loopback Mux -> Scope CH1/CH2",
            how_it_works: "Internally routes the AWG outputs directly into the oscilloscope inputs and verifies amplitude and frequency end-to-end.",
            why_it_matters: "Proves both signal generation and acquisition work together — isolating instrument problems from breadboard wiring bugs.",
            if_it_fails: "Check TMUX1108 control GPIOs, AWG output stage (LMH6643), and AFE mux selection.",
        },
        _ => StepLesson {
            key: "generic_check",
            title: "Hardware Subsystem Check",
            signal_path: "Internal BIST Diagnostic Path",
            how_it_works: "Measures the subsystem against factory nominal limits and checks if the error falls inside tolerance.",
            why_it_matters: "Automated built-in self-tests build confidence that measurements reflect your circuit, not a broken lab tool.",
            if_it_fails: "Inspect the measured vs. expected value above and check board connections.",
        },
    }
}

pub fn cal_lesson(step_idx: usize) -> StepLesson {
    match step_idx {
        0 => StepLesson {
            key: "vrefint",
            title: "Measure On-Chip Bandgap (VREFINT)",
            signal_path: "1.200 V Silicon Bandgap -> ADC1_CH17 (32-sample avg)",
            how_it_works: "Reads the temperature-stabilized internal 1.200 V bandgap against VDDA and computes dmm_v_gain_corr = 1.200 / VREF_meas.",
            why_it_matters: "ADCs measure voltages relative to VDDA (3.3 V). If USB power sags to 3.24 V, every reading drifts unless scaled against VREFINT.",
            if_it_fails: "Verify the 3.3 V analog supply (VDDA) and VREFP decoupling capacitor.",
        },
        1 => StepLesson {
            key: "ch1_fit",
            title: "Scope CH1 Zero-Wire 3-Point Linear Fit",
            signal_path: "DAC1 (PA4) codes 1024 / 2048 / 3072 -> ADC1_CH4 (32-sample avg)",
            how_it_works: "Steps DAC1 across -0.825 V, 0.000 V, and +0.825 V around 1.65 V midscale, solving V_true = (V_meas - offset) * gain.",
            why_it_matters: "Removes both DC zero offset (op-amp/buffer bias) and slope error so Scope CH1 reads accurate millivolts across the full range.",
            if_it_fails: "Ensure nothing external is shorting PA4 (J10 pin 3) and re-run Self-Calibration.",
        },
        2 => StepLesson {
            key: "ch2_fit",
            title: "Scope CH2 Zero-Wire 3-Point Linear Fit",
            signal_path: "DAC2 (PA5) codes 1024 / 2048 / 3072 -> ADC2_CH5 (32-sample avg)",
            how_it_works: "Independently sweeps DAC2 -> ADC2 across the same 3 points and computes CH2's own gain & offset, then restores running AWG DMA.",
            why_it_matters: "Two-channel measurements like Bode plots compute 20*log10(CH2/CH1); matching CH2 to CH1 prevents fake dB gain tilt.",
            if_it_fails: "Ensure nothing external is shorting PA5 (J10 pin 4) and re-run Self-Calibration.",
        },
        _ => StepLesson {
            key: "crc32",
            title: "Seal with IEEE CRC-32 & Apply Live",
            signal_path: "CalibrationData (13 floats) -> IEEE 802.3 CRC-32 -> Active Scope/DMM",
            how_it_works: "Computes a 32-bit CRC checksum over all calibration floats, sets valid=true, and immediately applies corrections to every capture.",
            why_it_matters: "If power fails mid-write or flash flips a bit, CRC verification catches it and safely falls back to unity (1.0x, 0 mV) instead of corrupt data.",
            if_it_fails: "Re-run Self-Calibration to regenerate a fresh valid CRC-32 table.",
        },
    }
}

pub fn cal_live_summary(step_idx: usize, cal: Option<&v1::CalibrationData>) -> String {
    let Some(c) = cal else {
        return "Not run yet — click 'Run Self-Calibration'".to_string();
    };
    match step_idx {
        0 => format!(
            "Live result: DMM Gain = {:.5}x (est. VREFINT ≈ {:.4} V)",
            c.dmm_v_gain_corr,
            if c.dmm_v_gain_corr > 0.1 {
                1.20 / c.dmm_v_gain_corr
            } else {
                0.0
            }
        ),
        1 => format!(
            "Live result: CH1 Gain = {:.5}x, Offset = {:+.2} mV",
            c.ch1_gain_corr,
            c.ch1_offset_v * 1000.0
        ),
        2 => format!(
            "Live result: CH2 Gain = {:.5}x, Offset = {:+.2} mV",
            c.ch2_gain_corr,
            c.ch2_offset_v * 1000.0
        ),
        _ => format!("Live result: valid={} | CRC-32 = {:#010x}", c.valid, c.crc32),
    }
}

pub fn resolve_bist_step_index(snap: &LiveAppSnapshot, step_param: &Value) -> usize {
    let keys: Vec<String> = snap
        .last_bist
        .as_ref()
        .map(|r| r.checks.iter().map(|c| c.name.clone()).collect())
        .unwrap_or_else(|| PREVIEW_BIST_KEYS.iter().map(|s| s.to_string()).collect());
    let total = keys.len().max(1);
    if let Some(n) = step_param.as_u64() {
        // 1-based human step number (accept 0 as step 1 too)
        return (n.saturating_sub(1) as usize).min(total - 1);
    }
    if let Some(s) = step_param.as_str() {
        let lower = s.trim().to_ascii_lowercase();
        if let Ok(n) = lower.parse::<usize>() {
            return n.saturating_sub(1).min(total - 1);
        }
        if let Some(pos) = keys
            .iter()
            .position(|k| k.to_ascii_lowercase() == lower || k.to_ascii_lowercase().contains(&lower))
        {
            return pos;
        }
    }
    0
}

pub fn resolve_cal_step_index(step_param: &Value) -> usize {
    if let Some(n) = step_param.as_u64() {
        return (n.saturating_sub(1) as usize).min(CAL_STEP_KEYS.len() - 1);
    }
    if let Some(s) = step_param.as_str() {
        let lower = s.trim().to_ascii_lowercase();
        if let Ok(n) = lower.parse::<usize>() {
            return n.saturating_sub(1).min(CAL_STEP_KEYS.len() - 1);
        }
        if lower.contains("vref") || lower.contains("bandgap") || lower.contains("dmm") {
            return 0;
        }
        if lower.contains("ch1") || lower.contains("dac1") || lower.contains("pa4") {
            return 1;
        }
        if lower.contains("ch2") || lower.contains("dac2") || lower.contains("pa5") {
            return 2;
        }
        if lower.contains("crc") || lower.contains("seal") {
            return 3;
        }
    }
    0
}

pub fn build_bist_step_json(snap: &LiveAppSnapshot, idx: usize) -> Value {
    let total = snap
        .last_bist
        .as_ref()
        .map(|r| r.checks.len())
        .unwrap_or(PREVIEW_BIST_KEYS.len())
        .max(1);
    let clamped = idx.min(total - 1);
    let active_check = snap
        .last_bist
        .as_ref()
        .and_then(|r| r.checks.get(clamped));
    let key = active_check
        .map(|c| c.name.as_str())
        .unwrap_or_else(|| PREVIEW_BIST_KEYS[clamped.min(PREVIEW_BIST_KEYS.len() - 1)]);
    let lesson = bist_lesson(key);
    json!({
        "kind": "bist",
        "step_number": clamped + 1,
        "step_index": clamped,
        "total_steps": total,
        "check_key": key,
        "title": lesson.title,
        "signal_path": lesson.signal_path,
        "how_it_works": lesson.how_it_works,
        "why_it_matters": lesson.why_it_matters,
        "if_it_fails": lesson.if_it_fails,
        "measurement": active_check.map(|c| json!({
            "passed": c.passed,
            "measured": c.measured,
            "expected": c.expected,
            "tolerance": c.tolerance,
            "unit": c.unit,
        })),
    })
}

pub fn build_cal_step_json(snap: &LiveAppSnapshot, idx: usize) -> Value {
    let clamped = idx.min(CAL_STEP_KEYS.len() - 1);
    let lesson = cal_lesson(clamped);
    let live_summary = cal_live_summary(clamped, snap.last_cal.as_ref());
    let measurement = snap.last_cal.as_ref().map(|c| match clamped {
        0 => json!({
            "dmm_v_gain_corr": c.dmm_v_gain_corr,
            "est_vrefint_v": if c.dmm_v_gain_corr > 0.1 { 1.20 / c.dmm_v_gain_corr } else { 0.0 },
        }),
        1 => json!({
            "ch1_gain_corr": c.ch1_gain_corr,
            "ch1_offset_v": c.ch1_offset_v,
            "ch1_offset_mv": c.ch1_offset_v * 1000.0,
        }),
        2 => json!({
            "ch2_gain_corr": c.ch2_gain_corr,
            "ch2_offset_v": c.ch2_offset_v,
            "ch2_offset_mv": c.ch2_offset_v * 1000.0,
        }),
        _ => json!({
            "valid": c.valid,
            "crc32": c.crc32,
            "crc32_hex": format!("{:#010x}", c.crc32),
        }),
    });
    json!({
        "kind": "cal",
        "step_number": clamped + 1,
        "step_index": clamped,
        "total_steps": CAL_STEP_KEYS.len(),
        "check_key": lesson.key,
        "title": lesson.title,
        "signal_path": lesson.signal_path,
        "how_it_works": lesson.how_it_works,
        "why_it_matters": lesson.why_it_matters,
        "if_it_fails": lesson.if_it_fails,
        "live_summary": live_summary,
        "measurement": measurement,
    })
}

pub fn build_all_steps_json(snap: &LiveAppSnapshot) -> Value {
    let bist_total = snap
        .last_bist
        .as_ref()
        .map(|r| r.checks.len())
        .unwrap_or(PREVIEW_BIST_KEYS.len());
    let bist_steps: Vec<Value> = (0..bist_total)
        .map(|i| build_bist_step_json(snap, i))
        .collect();
    let cal_steps: Vec<Value> = (0..CAL_STEP_KEYS.len())
        .map(|i| build_cal_step_json(snap, i))
        .collect();
    json!({
        "active_bist_step": snap.self_test_selected_idx + 1,
        "active_cal_step": snap.cal_step_idx + 1,
        "teach_mode": snap.self_test_teach_mode,
        "bist_ran": snap.last_bist.is_some(),
        "bist_all_passed": snap.last_bist.as_ref().map(|r| r.all_passed),
        "cal_valid": snap.last_cal.as_ref().map(|c| c.valid),
        "cal_steps": cal_steps,
        "bist_steps": bist_steps,
    })
}
