// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Waveform decoding & FFT spectral analysis for CLI and AI-agent tools.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpectralPeak {
    pub freq_hz: f64,
    pub magnitude_v: f64,
    pub magnitude_dbv: f64,
}

/// Decodes raw signed 8-bit AD9288 samples into floating-point volts.
pub fn decode_samples_volts(raw: &[u8], volts_per_lsb: f32, offset_v: f32) -> Vec<f64> {
    raw.iter()
        .map(|&b| (b as i8 as f64) * (volts_per_lsb as f64) + (offset_v as f64))
        .collect()
}

/// Computes top spectral peaks via Hann-windowed DFT (power-of-two FFT or direct DFT).
pub fn top_spectral_peaks(samples: &[f64], sample_rate_hz: u32, top_k: usize) -> Vec<SpectralPeak> {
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
    let mut bins = Vec::with_capacity(half);
    for k in 1..half {
        let mut re = 0.0;
        let mut im = 0.0;
        let omega = 2.0 * PI * (k as f64) / (n as f64);
        for (i, &x) in windowed.iter().enumerate() {
            let angle = omega * (i as f64);
            re += x * angle.cos();
            im -= x * angle.sin();
        }
        // Coherent gain of Hann window is 0.5; single-sided factor is 2/N -> 4/N
        let mag_v = (re * re + im * im).sqrt() * (4.0 / n as f64);
        let mag_dbv = 20.0 * mag_v.max(1e-9).log10();
        let freq_hz = (k as f64) * (sample_rate_hz as f64) / (n as f64);
        bins.push(SpectralPeak {
            freq_hz,
            magnitude_v: mag_v,
            magnitude_dbv: mag_dbv,
        });
    }

    bins.sort_by(|a, b| b.magnitude_v.total_cmp(&a.magnitude_v));
    bins.truncate(top_k);
    bins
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
}
