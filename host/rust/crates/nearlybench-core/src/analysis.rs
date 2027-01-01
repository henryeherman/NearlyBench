// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Waveform decoding, Hann-windowed FFT spectral analysis, and coherent
// Bode (magnitude/phase) transfer-function estimation for CLI, AI agents, and GUI.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpectralPeak {
    pub freq_hz: f64,
    pub magnitude_v: f64,
    pub magnitude_dbv: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BodePoint {
    pub freq_hz: f64,
    pub gain_db: f64,
    pub phase_deg: f64,
    pub ch1_vpp: f64,
    pub ch2_vpp: f64,
}

/// Supported oscilloscope math channel operations computed over CH1 and CH2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MathOperation {
    Add,
    #[default]
    Subtract,
    SubtractRev,
    Multiply,
    Divide,
    AbsCh1,
    AbsDiff,
    DerivativeCh1,
    IntegralCh1,
    LowPassCh1,
}

impl MathOperation {
    pub const ALL: &'static [MathOperation] = &[
        MathOperation::Add,
        MathOperation::Subtract,
        MathOperation::SubtractRev,
        MathOperation::Multiply,
        MathOperation::Divide,
        MathOperation::AbsCh1,
        MathOperation::AbsDiff,
        MathOperation::DerivativeCh1,
        MathOperation::IntegralCh1,
        MathOperation::LowPassCh1,
    ];

    pub fn from_str_name(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "add" | "sum" | "ch1+ch2" | "plus" => Some(Self::Add),
            "sub" | "subtract" | "diff" | "ch1-ch2" | "minus" => Some(Self::Subtract),
            "sub_rev" | "subtract_rev" | "ch2-ch1" => Some(Self::SubtractRev),
            "mul" | "multiply" | "prod" | "power" | "ch1*ch2" => Some(Self::Multiply),
            "div" | "divide" | "ratio" | "ch1/ch2" => Some(Self::Divide),
            "abs" | "abs_ch1" | "|ch1|" => Some(Self::AbsCh1),
            "abs_diff" | "|ch1-ch2|" => Some(Self::AbsDiff),
            "deriv" | "deriv_ch1" | "derivative" | "derivative_ch1" | "dch1/dt" => {
                Some(Self::DerivativeCh1)
            }
            "integ" | "integ_ch1" | "integral" | "integral_ch1" | "int_ch1" => {
                Some(Self::IntegralCh1)
            }
            "lpf" | "lpf_ch1" | "low_pass" | "low_pass_ch1" | "smooth" => Some(Self::LowPassCh1),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Subtract => "subtract",
            Self::SubtractRev => "subtract_rev",
            Self::Multiply => "multiply",
            Self::Divide => "divide",
            Self::AbsCh1 => "abs_ch1",
            Self::AbsDiff => "abs_diff",
            Self::DerivativeCh1 => "derivative_ch1",
            Self::IntegralCh1 => "integral_ch1",
            Self::LowPassCh1 => "low_pass_ch1",
        }
    }

    pub fn display_label(self) -> &'static str {
        match self {
            Self::Add => "CH1 + CH2",
            Self::Subtract => "CH1 - CH2",
            Self::SubtractRev => "CH2 - CH1",
            Self::Multiply => "CH1 * CH2",
            Self::Divide => "CH1 / CH2",
            Self::AbsCh1 => "|CH1|",
            Self::AbsDiff => "|CH1 - CH2|",
            Self::DerivativeCh1 => "d(CH1)/dt",
            Self::IntegralCh1 => "∫CH1 dt",
            Self::LowPassCh1 => "LPF(CH1)",
        }
    }

    pub fn default_unit(self) -> &'static str {
        match self {
            Self::Add
            | Self::Subtract
            | Self::SubtractRev
            | Self::AbsCh1
            | Self::AbsDiff
            | Self::LowPassCh1 => "V",
            Self::Multiply => "V²",
            Self::Divide => "V/V",
            Self::DerivativeCh1 => "V/ms",
            Self::IntegralCh1 => "V·ms",
        }
    }
}

/// Live configuration for the oscilloscope Math trace.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MathConfig {
    pub enabled: bool,
    pub op: MathOperation,
    /// Post-operation multiplicative gain (e.g. `1/R_shunt` to read Watts on `CH1 * CH2`).
    pub scale: f64,
    /// Post-operation additive DC offset.
    pub offset: f64,
    /// Overlay Math FFT spectrum on the FFT plot when both Math and FFT are visible.
    pub show_in_fft: bool,
    /// Optional custom engineering unit label (overrides operation default, e.g. `"W"` or `"mA"`).
    #[serde(default)]
    pub custom_unit: Option<String>,
}

impl Default for MathConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            op: MathOperation::Subtract,
            scale: 1.0,
            offset: 0.0,
            show_in_fft: true,
            custom_unit: None,
        }
    }
}

impl MathConfig {
    pub fn effective_unit(&self) -> &str {
        self.custom_unit
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| self.op.default_unit())
    }
}

/// Comprehensive single-frame waveform statistics (CH1, CH2, or Math).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaveformStats {
    pub count: usize,
    pub min: f64,
    pub max: f64,
    pub vpp: f64,
    pub mean: f64,
    pub rms: f64,
    pub ac_rms: f64,
    pub median: f64,
    pub crest_factor: f64,
    pub freq_hz: f64,
    pub period_ms: f64,
    pub duty_cycle_pct: f64,
    pub rise_time_ms: Option<f64>,
    pub fall_time_ms: Option<f64>,
    pub unit: String,
}

/// Online multi-frame rolling statistics for one scalar measurement (Welford algorithm).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MetricSummary {
    pub frames: u64,
    pub current: f64,
    pub min: f64,
    pub max: f64,
    pub mean: f64,
    pub std_dev: f64,
}

#[derive(Debug, Clone, Default)]
struct OnlineMetric {
    frames: u64,
    current: f64,
    min: f64,
    max: f64,
    mean: f64,
    m2: f64,
}

impl OnlineMetric {
    fn push(&mut self, value: f64) {
        if !value.is_finite() {
            return;
        }
        self.frames += 1;
        self.current = value;
        if self.frames == 1 {
            self.min = value;
            self.max = value;
            self.mean = value;
            self.m2 = 0.0;
        } else {
            if value < self.min {
                self.min = value;
            }
            if value > self.max {
                self.max = value;
            }
            let delta = value - self.mean;
            self.mean += delta / (self.frames as f64);
            let delta2 = value - self.mean;
            self.m2 += delta * delta2;
        }
    }

    fn summary(&self) -> MetricSummary {
        let std_dev = if self.frames > 1 {
            (self.m2 / ((self.frames - 1) as f64)).max(0.0).sqrt()
        } else {
            0.0
        };
        MetricSummary {
            frames: self.frames,
            current: self.current,
            min: self.min,
            max: self.max,
            mean: self.mean,
            std_dev,
        }
    }
}

/// Multi-frame rolling oscilloscope statistics for a channel (CH1, CH2, or Math).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChannelRollingStats {
    pub frames: u64,
    pub vpp: MetricSummary,
    pub mean: MetricSummary,
    pub rms: MetricSummary,
    pub freq_hz: MetricSummary,
}

/// Accumulates multi-frame rolling statistics (Min / Max / Mean / StdDev) across scope captures.
#[derive(Debug, Clone, Default)]
pub struct RollingStatsTracker {
    vpp: OnlineMetric,
    mean: OnlineMetric,
    rms: OnlineMetric,
    freq_hz: OnlineMetric,
}

impl RollingStatsTracker {
    pub fn push(&mut self, stats: &WaveformStats) {
        if stats.count == 0 {
            return;
        }
        self.vpp.push(stats.vpp);
        self.mean.push(stats.mean);
        self.rms.push(stats.rms);
        if stats.freq_hz > 0.0 {
            self.freq_hz.push(stats.freq_hz);
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn frames(&self) -> u64 {
        self.vpp.frames
    }

    pub fn summary(&self) -> Option<ChannelRollingStats> {
        if self.vpp.frames == 0 {
            return None;
        }
        Some(ChannelRollingStats {
            frames: self.vpp.frames,
            vpp: self.vpp.summary(),
            mean: self.mean.summary(),
            rms: self.rms.summary(),
            freq_hz: self.freq_hz.summary(),
        })
    }
}

/// Computes the Math trace sample array from CH1 and CH2 decoded voltage arrays.
pub fn compute_math_waveform(
    ch1: &[f64],
    ch2: &[f64],
    sample_rate_hz: u32,
    cfg: &MathConfig,
) -> Vec<f64> {
    let n = match cfg.op {
        MathOperation::AbsCh1
        | MathOperation::DerivativeCh1
        | MathOperation::IntegralCh1
        | MathOperation::LowPassCh1 => ch1.len(),
        _ => ch1.len().min(ch2.len()),
    };
    if n == 0 {
        return Vec::new();
    }

    let dt_ms = 1000.0 / (sample_rate_hz.max(1) as f64);
    let mut raw = Vec::with_capacity(n);

    match cfg.op {
        MathOperation::Add => {
            for i in 0..n {
                raw.push(ch1[i] + ch2[i]);
            }
        }
        MathOperation::Subtract => {
            for i in 0..n {
                raw.push(ch1[i] - ch2[i]);
            }
        }
        MathOperation::SubtractRev => {
            for i in 0..n {
                raw.push(ch2[i] - ch1[i]);
            }
        }
        MathOperation::Multiply => {
            for i in 0..n {
                raw.push(ch1[i] * ch2[i]);
            }
        }
        MathOperation::Divide => {
            for i in 0..n {
                let denom = ch2[i];
                if denom.abs() < 1e-3 {
                    raw.push(0.0);
                } else {
                    raw.push((ch1[i] / denom).clamp(-1e4, 1e4));
                }
            }
        }
        MathOperation::AbsCh1 => {
            for &v in &ch1[..n] {
                raw.push(v.abs());
            }
        }
        MathOperation::AbsDiff => {
            for i in 0..n {
                raw.push((ch1[i] - ch2[i]).abs());
            }
        }
        MathOperation::DerivativeCh1 => {
            if n == 1 {
                raw.push(0.0);
            } else {
                raw.push((ch1[1] - ch1[0]) / dt_ms);
                for i in 1..(n - 1) {
                    raw.push((ch1[i + 1] - ch1[i - 1]) / (2.0 * dt_ms));
                }
                raw.push((ch1[n - 1] - ch1[n - 2]) / dt_ms);
            }
        }
        MathOperation::IntegralCh1 => {
            // Remove DC mean before trapezoidal integration so steady AC waves do not drift linearly,
            // then subtract the output mean (arbitrary constant of integration C) so the integral
            // stays zero-centered regardless of initial trigger phase.
            let mean = ch1[..n].iter().sum::<f64>() / (n as f64);
            let mut acc = 0.0;
            raw.push(0.0);
            for i in 1..n {
                let a = ch1[i - 1] - mean;
                let b = ch1[i] - mean;
                acc += 0.5 * (a + b) * dt_ms;
                raw.push(acc);
            }
            let out_mean = raw.iter().sum::<f64>() / (n as f64);
            for v in &mut raw {
                *v -= out_mean;
            }
        }
        MathOperation::LowPassCh1 => {
            // Forward-backward 1st-order EMA (zero phase distortion, alpha = 0.25).
            const ALPHA: f64 = 0.25;
            let mut fwd = vec![0.0; n];
            fwd[0] = ch1[0];
            for i in 1..n {
                fwd[i] = ALPHA * ch1[i] + (1.0 - ALPHA) * fwd[i - 1];
            }
            let mut bwd = vec![0.0; n];
            bwd[n - 1] = fwd[n - 1];
            for i in (0..(n - 1)).rev() {
                bwd[i] = ALPHA * fwd[i] + (1.0 - ALPHA) * bwd[i + 1];
            }
            raw = bwd;
        }
    }

    let scale = if cfg.scale.is_finite() { cfg.scale } else { 1.0 };
    let offset = if cfg.offset.is_finite() {
        cfg.offset
    } else {
        0.0
    };
    if (scale - 1.0).abs() > 1e-12 || offset.abs() > 1e-12 {
        for v in &mut raw {
            *v = (*v) * scale + offset;
        }
    }
    raw
}

/// Computes comprehensive single-frame waveform statistics (amplitude, RMS/AC-RMS,
/// median, crest factor, frequency, period, duty cycle, and 10–90% rise/fall times).
pub fn compute_waveform_stats(samples: &[f64], sample_rate_hz: u32, unit: &str) -> WaveformStats {
    let n = samples.len();
    if n == 0 {
        return WaveformStats {
            count: 0,
            min: 0.0,
            max: 0.0,
            vpp: 0.0,
            mean: 0.0,
            rms: 0.0,
            ac_rms: 0.0,
            median: 0.0,
            crest_factor: 0.0,
            freq_hz: 0.0,
            period_ms: 0.0,
            duty_cycle_pct: 0.0,
            rise_time_ms: None,
            fall_time_ms: None,
            unit: unit.to_string(),
        };
    }

    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    let mut sum = 0.0;
    let mut sum_sq = 0.0;
    for &v in samples {
        if v < min {
            min = v;
        }
        if v > max {
            max = v;
        }
        sum += v;
        sum_sq += v * v;
    }

    let n_f = n as f64;
    let vpp = max - min;
    let mean = sum / n_f;
    let rms = (sum_sq / n_f).max(0.0).sqrt();
    let ac_var = samples
        .iter()
        .map(|&v| {
            let d = v - mean;
            d * d
        })
        .sum::<f64>()
        / n_f;
    let ac_rms = ac_var.max(0.0).sqrt();

    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let median = if n.is_multiple_of(2) {
        0.5 * (sorted[n / 2 - 1] + sorted[n / 2])
    } else {
        sorted[n / 2]
    };

    let peak_abs = min.abs().max(max.abs());
    let crest_factor = if rms > 1e-9 { peak_abs / rms } else { 0.0 };

    let mid = 0.5 * (min + max);
    let high_count = samples.iter().filter(|&&v| v >= mid).count();
    let duty_cycle_pct = if vpp > 1e-6 {
        100.0 * (high_count as f64) / n_f
    } else {
        0.0
    };

    // Hysteresis rising-edge crossings with linear interpolation for accurate frequency
    let mut freq_hz = 0.0;
    let mut rise_time_ms = None;
    let mut fall_time_ms = None;

    if vpp > 1e-4 && sample_rate_hz > 0 && n >= 4 {
        let dt_ms = 1000.0 / (sample_rate_hz as f64);
        let lo = mid - 0.10 * vpp;
        let hi = mid + 0.10 * vpp;
        let mut armed = samples[0] < lo;
        let mut crossings: Vec<f64> = Vec::new();
        for i in 1..n {
            let curr = samples[i];
            if !armed && curr < lo {
                armed = true;
            } else if armed && curr >= hi {
                // Backtrack to find fractional crossing of `mid`
                let mut pos = i as f64;
                let mut j = i;
                while j > 0 && samples[j] >= mid {
                    if samples[j - 1] < mid {
                        let denom = samples[j] - samples[j - 1];
                        let frac = if denom.abs() > 1e-12 {
                            (mid - samples[j - 1]) / denom
                        } else {
                            0.0
                        };
                        pos = (j - 1) as f64 + frac.clamp(0.0, 1.0);
                        break;
                    }
                    j -= 1;
                }
                crossings.push(pos);
                armed = false;
            }
        }
        if crossings.len() >= 2 {
            let span = crossings.last().unwrap() - crossings.first().unwrap();
            if span > 0.0 {
                freq_hz = (sample_rate_hz as f64) * ((crossings.len() - 1) as f64) / span;
            }
        }

        // 10% -> 90% rise time and 90% -> 10% fall time (first clean edge)
        let lvl10 = min + 0.10 * vpp;
        let lvl90 = min + 0.90 * vpp;
        let interp = |i: usize, level: f64| -> f64 {
            let a = samples[i - 1];
            let b = samples[i];
            let denom = b - a;
            let frac = if denom.abs() > 1e-12 {
                ((level - a) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (i - 1) as f64 + frac
        };

        let mut t10_rise: Option<f64> = None;
        for i in 1..n {
            if samples[i - 1] < lvl10 && samples[i] >= lvl10 {
                t10_rise = Some(interp(i, lvl10));
            } else if let Some(t10) = t10_rise {
                if samples[i - 1] < lvl90 && samples[i] >= lvl90 {
                    let t90 = interp(i, lvl90);
                    if t90 > t10 {
                        rise_time_ms = Some((t90 - t10) * dt_ms);
                        break;
                    }
                } else if samples[i] < lvl10 {
                    t10_rise = None;
                }
            }
        }

        let mut t90_fall: Option<f64> = None;
        for i in 1..n {
            if samples[i - 1] > lvl90 && samples[i] <= lvl90 {
                t90_fall = Some(interp(i, lvl90));
            } else if let Some(t90) = t90_fall {
                if samples[i - 1] > lvl10 && samples[i] <= lvl10 {
                    let t10 = interp(i, lvl10);
                    if t10 > t90 {
                        fall_time_ms = Some((t10 - t90) * dt_ms);
                        break;
                    }
                } else if samples[i] > lvl90 {
                    t90_fall = None;
                }
            }
        }
    }

    let period_ms = if freq_hz > 1e-6 {
        1000.0 / freq_hz
    } else {
        0.0
    };

    WaveformStats {
        count: n,
        min,
        max,
        vpp,
        mean,
        rms,
        ac_rms,
        median,
        crest_factor,
        freq_hz,
        period_ms,
        duty_cycle_pct,
        rise_time_ms,
        fall_time_ms,
        unit: unit.to_string(),
    }
}

/// Decodes raw signed 8-bit AD9288 samples into floating-point volts.
pub fn decode_samples_volts(raw: &[u8], volts_per_lsb: f32, offset_v: f32) -> Vec<f64> {
    raw.iter()
        .map(|&b| (b as i8 as f64) * (volts_per_lsb as f64) + (offset_v as f64))
        .collect()
}

/// Computes full single-sided Hann-windowed magnitude spectrum as `[freq_hz, mag_dbv]` pairs.
pub fn compute_spectrum_dbv(samples: &[f64], sample_rate_hz: u32) -> Vec<[f64; 2]> {
    let n = samples.len();
    if n < 8 || sample_rate_hz == 0 {
        return Vec::new();
    }
    let mean = samples.iter().sum::<f64>() / (n as f64);
    let windowed: Vec<f64> = samples
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let w = 0.5 * (1.0 - (2.0 * PI * i as f64 / n as f64).cos());
            (v - mean) * w
        })
        .collect();

    let half = n / 2;
    let mut curve = Vec::with_capacity(half.saturating_sub(1));
    for k in 1..half {
        let mut re = 0.0;
        let mut im = 0.0;
        let omega = 2.0 * PI * (k as f64) / (n as f64);
        for (i, &x) in windowed.iter().enumerate() {
            let angle = omega * (i as f64);
            re += x * angle.cos();
            im -= x * angle.sin();
        }
        let mag_v = (re * re + im * im).sqrt() * (4.0 / n as f64);
        let mag_dbv = 20.0 * mag_v.max(1e-6).log10();
        let freq_hz = (k as f64) * (sample_rate_hz as f64) / (n as f64);
        curve.push([freq_hz, mag_dbv]);
    }
    curve
}

/// Computes top distinct spectral peaks (local maxima) via Hann-windowed DFT.
/// Picking local maxima avoids returning adjacent Hann main-lobe shoulder bins
/// as separate "peaks", so fundamental + 2nd/3rd/5th harmonics are cleanly resolved.
pub fn top_spectral_peaks(samples: &[f64], sample_rate_hz: u32, top_k: usize) -> Vec<SpectralPeak> {
    let spectrum = compute_spectrum_dbv(samples, sample_rate_hz);
    let mut peaks: Vec<SpectralPeak> = Vec::new();
    for i in 0..spectrum.len() {
        let [freq_hz, mag_dbv] = spectrum[i];
        let left_ok = i == 0 || mag_dbv >= spectrum[i - 1][1];
        let right_ok = i + 1 == spectrum.len() || mag_dbv > spectrum[i + 1][1];
        if left_ok && right_ok {
            peaks.push(SpectralPeak {
                freq_hz,
                magnitude_v: 10f64.powf(mag_dbv / 20.0),
                magnitude_dbv: mag_dbv,
            });
        }
    }
    peaks.sort_by(|a, b| b.magnitude_v.total_cmp(&a.magnitude_v));
    peaks.truncate(top_k);
    peaks
}

/// Evaluates the complex phasor (magnitude, phase_rad) of `samples` at exact `tone_hz`
/// using a Hann-windowed single-frequency DFT (coherent demodulation).
fn tone_phasor(samples: &[f64], sample_rate_hz: u32, tone_hz: f64) -> (f64, f64) {
    let n = samples.len();
    if n < 4 || sample_rate_hz == 0 || tone_hz <= 0.0 {
        return (0.0, 0.0);
    }
    let mean = samples.iter().sum::<f64>() / (n as f64);
    let omega = 2.0 * PI * tone_hz / (sample_rate_hz as f64);
    let mut re = 0.0;
    let mut im = 0.0;
    for (i, &v) in samples.iter().enumerate() {
        let w = 0.5 * (1.0 - (2.0 * PI * i as f64 / n as f64).cos());
        let x = (v - mean) * w;
        let angle = omega * (i as f64);
        re += x * angle.cos();
        im -= x * angle.sin();
    }
    let mag = (re * re + im * im).sqrt() * (4.0 / n as f64);
    let phase = im.atan2(re);
    (mag, phase)
}

/// Estimates transfer function H(f) = V_ch2(f) / V_ch1(f) in dB and degrees at `tone_hz`.
pub fn estimate_bode_point(
    ch1: &[f64],
    ch2: &[f64],
    sample_rate_hz: u32,
    tone_hz: f64,
) -> BodePoint {
    let (m1, p1) = tone_phasor(ch1, sample_rate_hz, tone_hz);
    let (m2, p2) = tone_phasor(ch2, sample_rate_hz, tone_hz);
    let ratio = if m1 > 1e-6 { m2 / m1 } else { 1e-6 };
    let gain_db = 20.0 * ratio.max(1e-6).log10();

    // Wrap phase difference to [-180, +180] degrees
    let mut diff_deg = (p2 - p1).to_degrees();
    while diff_deg > 180.0 {
        diff_deg -= 360.0;
    }
    while diff_deg < -180.0 {
        diff_deg += 360.0;
    }

    BodePoint {
        freq_hz: tone_hz,
        gain_db,
        phase_deg: diff_deg,
        ch1_vpp: m1 * 2.0,
        ch2_vpp: m2 * 2.0,
    }
}

/// Generates `steps` logarithmically spaced frequencies from `f_start` to `f_stop`.
pub fn logspace_hz(f_start: f64, f_stop: f64, steps: usize) -> Vec<f64> {
    if steps <= 1 || f_start <= 0.0 || f_stop <= f_start {
        return vec![f_start.max(1.0)];
    }
    let log_a = f_start.log10();
    let log_b = f_stop.log10();
    (0..steps)
        .map(|i| {
            let frac = i as f64 / (steps - 1) as f64;
            10f64.powf(log_a + frac * (log_b - log_a))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_1khz_sine_peak() {
        let fs = 32_000u32;
        let n = 256usize;
        let samples: Vec<f64> = (0..n)
            .map(|i| (2.0 * PI * 1000.0 * (i as f64) / (fs as f64)).sin())
            .collect();
        let peaks = top_spectral_peaks(&samples, fs, 3);
        assert!(!peaks.is_empty());
        assert!((peaks[0].freq_hz - 1000.0).abs() < 130.0);
        assert!((peaks[0].magnitude_v - 1.0).abs() < 0.15);
    }

    #[test]
    fn distinguishes_square_and_ramp_harmonics() {
        let fs = 204_800u32;
        let n = 512usize;
        let f0 = 2_400.0; // Exact bin k = 6 (df = 400 Hz)
        let sq: Vec<f64> = (0..n)
            .map(|i| {
                let phase = (f0 * (i as f64) / (fs as f64)).fract();
                if phase < 0.5 { 1.0 } else { -1.0 }
            })
            .collect();
        let sq_peaks = top_spectral_peaks(&sq, fs, 4);
        assert!((sq_peaks[0].freq_hz - f0).abs() < 450.0, "sq f0={:?}", sq_peaks);
        assert!(
            (sq_peaks[1].freq_hz - 3.0 * f0).abs() < 450.0,
            "square 2nd strongest peak must be 3rd harmonic: {:?}",
            sq_peaks
        );
        let rel_3rd = sq_peaks[1].magnitude_dbv - sq_peaks[0].magnitude_dbv;
        assert!(
            (-11.5..=-7.5).contains(&rel_3rd),
            "square 3rd harmonic should be ~-9.5 dB, got {rel_3rd:.2} dB"
        );

        let ramp: Vec<f64> = (0..n)
            .map(|i| 2.0 * (f0 * (i as f64) / (fs as f64)).fract() - 1.0)
            .collect();
        let ramp_peaks = top_spectral_peaks(&ramp, fs, 4);
        assert!((ramp_peaks[0].freq_hz - f0).abs() < 450.0);
        assert!(
            (ramp_peaks[1].freq_hz - 2.0 * f0).abs() < 450.0,
            "ramp 2nd strongest peak must be 2nd even harmonic: {:?}",
            ramp_peaks
        );
        let rel_2nd = ramp_peaks[1].magnitude_dbv - ramp_peaks[0].magnitude_dbv;
        assert!(
            (-8.0..=-4.0).contains(&rel_2nd),
            "ramp 2nd harmonic should be ~-6.0 dB, got {rel_2nd:.2} dB"
        );
    }

    #[test]
    fn estimates_rc_cutoff_gain_and_phase() {
        let fs = 50_000u32;
        let n = 512usize;
        let f = 1591.5494;
        // Exact RC low-pass at f = fc: |H| = 1/sqrt(2) (-3.01 dB), phase = -45 deg
        let ch1: Vec<f64> = (0..n)
            .map(|i| 2.0 * (2.0 * PI * f * (i as f64) / (fs as f64)).sin())
            .collect();
        let ch2: Vec<f64> = (0..n)
            .map(|i| {
                (2.0 / 2.0f64.sqrt())
                    * (2.0 * PI * f * (i as f64) / (fs as f64) - PI / 4.0).sin()
            })
            .collect();
        let pt = estimate_bode_point(&ch1, &ch2, fs, f);
        assert!((pt.gain_db - (-3.01)).abs() < 0.15, "gain={}", pt.gain_db);
        assert!((pt.phase_deg - (-45.0)).abs() < 2.0, "phase={}", pt.phase_deg);
    }

    #[test]
    fn math_operations_and_spectral_identities() {
        let fs = 100_000u32;
        let n = 500usize; // 5 ms -> exact 5 cycles of 1 kHz
        let f0 = 1_000.0;
        let ch1: Vec<f64> = (0..n)
            .map(|i| 2.0 * (2.0 * PI * f0 * (i as f64) / (fs as f64)).sin())
            .collect();
        let ch2: Vec<f64> = (0..n)
            .map(|i| 2.0 * (2.0 * PI * f0 * (i as f64) / (fs as f64)).cos())
            .collect();

        // Add & Subtract: 2*sin - 2*sin = 0, 2*sin + 2*sin = 4*sin
        let sub_self = compute_math_waveform(
            &ch1,
            &ch1,
            fs,
            &MathConfig {
                enabled: true,
                op: MathOperation::Subtract,
                ..Default::default()
            },
        );
        assert!(sub_self.iter().all(|&v| v.abs() < 1e-12));

        let add_self = compute_math_waveform(
            &ch1,
            &ch1,
            fs,
            &MathConfig {
                enabled: true,
                op: MathOperation::Add,
                scale: 0.5,
                offset: 1.0,
                ..Default::default()
            },
        );
        let add_stats = compute_waveform_stats(&add_self, fs, "V");
        assert!((add_stats.vpp - 4.0).abs() < 0.05, "vpp={}", add_stats.vpp);
        assert!((add_stats.mean - 1.0).abs() < 0.05, "mean={}", add_stats.mean);

        // Multiply identity: (2*sin(wt)) * (2*cos(wt)) = 2*sin(2*wt) -> 2 kHz peak in Math FFT!
        let mul = compute_math_waveform(
            &ch1,
            &ch2,
            fs,
            &MathConfig {
                enabled: true,
                op: MathOperation::Multiply,
                ..Default::default()
            },
        );
        let mul_stats = compute_waveform_stats(&mul, fs, "V²");
        assert!((mul_stats.vpp - 4.0).abs() < 0.05, "mul vpp={}", mul_stats.vpp);
        assert!((mul_stats.freq_hz - 2_000.0).abs() < 50.0, "mul freq={}", mul_stats.freq_hz);
        let mul_peaks = top_spectral_peaks(&mul, fs, 2);
        assert!((mul_peaks[0].freq_hz - 2_000.0).abs() < 250.0, "mul peaks={mul_peaks:?}");

        // Derivative of 2*sin(2*pi*1kHz*t) = 2*(2*pi*1) cos(wt) = 4*pi V/ms (~12.566 V/ms peak)
        let deriv = compute_math_waveform(
            &ch1,
            &ch2,
            fs,
            &MathConfig {
                enabled: true,
                op: MathOperation::DerivativeCh1,
                ..Default::default()
            },
        );
        let deriv_stats = compute_waveform_stats(&deriv, fs, "V/ms");
        let expected_vpp = 2.0 * (4.0 * PI);
        assert!(
            (deriv_stats.vpp - expected_vpp).abs() < 0.5,
            "deriv vpp={} expected~{}",
            deriv_stats.vpp,
            expected_vpp
        );

        // Integral & LPF & Abs & Divide sanity
        let integ = compute_math_waveform(
            &ch1,
            &ch2,
            fs,
            &MathConfig {
                enabled: true,
                op: MathOperation::IntegralCh1,
                ..Default::default()
            },
        );
        let integ_stats = compute_waveform_stats(&integ, fs, "V·ms");
        assert!(integ_stats.vpp > 0.5 && integ_stats.vpp < 0.8, "integ={}", integ_stats.vpp);

        let abs_v = compute_math_waveform(
            &ch1,
            &ch2,
            fs,
            &MathConfig {
                enabled: true,
                op: MathOperation::AbsCh1,
                ..Default::default()
            },
        );
        assert!(abs_v.iter().all(|&v| v >= 0.0));

        let div_v = compute_math_waveform(
            &ch1,
            &vec![2.0; n],
            fs,
            &MathConfig {
                enabled: true,
                op: MathOperation::Divide,
                ..Default::default()
            },
        );
        assert!((compute_waveform_stats(&div_v, fs, "V/V").vpp - 2.0).abs() < 0.05);

        let lpf_v = compute_math_waveform(
            &ch1,
            &ch2,
            fs,
            &MathConfig {
                enabled: true,
                op: MathOperation::LowPassCh1,
                ..Default::default()
            },
        );
        assert_eq!(lpf_v.len(), n);
    }

    #[test]
    fn waveform_stats_and_rolling_tracker() {
        let fs = 100_000u32;
        let n = 400usize;
        // 1 kHz pure sine, amplitude 2.0 V (Vpp = 4.0 V, RMS = sqrt(2), crest = sqrt(2))
        let sine: Vec<f64> = (0..n)
            .map(|i| 2.0 * (2.0 * PI * 1_000.0 * (i as f64) / (fs as f64)).sin())
            .collect();
        let st = compute_waveform_stats(&sine, fs, "V");
        assert!((st.vpp - 4.0).abs() < 0.05);
        assert!((st.rms - 2.0f64.sqrt()).abs() < 0.03);
        assert!((st.ac_rms - 2.0f64.sqrt()).abs() < 0.03);
        assert!((st.crest_factor - 2.0f64.sqrt()).abs() < 0.05);
        assert!((st.freq_hz - 1_000.0).abs() < 15.0);
        assert!((st.period_ms - 1.0).abs() < 0.02);
        assert!((st.duty_cycle_pct - 50.0).abs() < 2.0);
        assert!(st.rise_time_ms.is_some());
        assert!(st.fall_time_ms.is_some());

        // Rolling stats tracker Welford min/max/mean/stddev + reset
        let mut tracker = RollingStatsTracker::default();
        for amp in [1.0, 2.0, 3.0] {
            let w: Vec<f64> = (0..n)
                .map(|i| amp * (2.0 * PI * 1_000.0 * (i as f64) / (fs as f64)).sin())
                .collect();
            tracker.push(&compute_waveform_stats(&w, fs, "V"));
        }
        let roll = tracker.summary().unwrap();
        assert_eq!(roll.frames, 3);
        assert!((roll.vpp.min - 2.0).abs() < 0.05);
        assert!((roll.vpp.max - 6.0).abs() < 0.05);
        assert!((roll.vpp.mean - 4.0).abs() < 0.05);
        assert!((roll.vpp.std_dev - 2.0).abs() < 0.05);

        tracker.reset();
        assert_eq!(tracker.frames(), 0);
        assert!(tracker.summary().is_none());
    }
}
