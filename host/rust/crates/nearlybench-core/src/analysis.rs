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
}
