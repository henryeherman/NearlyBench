// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import { computeSpectrumDbv, decodeMorseWave, findTopPeaks } from "./dsp";

describe("DSP: FFT spectrum & Guided IR Morse Decoder", () => {
  it("detects a 1 kHz sine fundamental within +/- 1 FFT bin", () => {
    const fs = 32_000;
    const n = 256;
    const freq = 1000;
    const samples = Array.from({ length: n }, (_, i) => 2.0 * Math.sin((2 * Math.PI * freq * i) / fs));
    const bins = computeSpectrumDbv(samples, fs);
    const peaks = findTopPeaks(bins, 1);
    expect(peaks.length).toBe(1);
    expect(Math.abs(peaks[0].freqHz - freq)).toBeLessThanOrEqual(fs / n);
    expect(peaks[0].dbv).toBeGreaterThan(0);
  });

  it("decodes an OOK IR Morse waveform for 'CQ NB'", () => {
    const dotSamples = 10;
    const fs = 1000; // 10 ms dot -> 120 WPM fast burst capture
    const push = (out: number[], high: boolean, units: number) => {
      for (let i = 0; i < units * dotSamples; i++) out.push(high ? 3.3 : 0.0);
    };

    const wave: number[] = [];
    push(wave, false, 3);
    // C = -.-.
    push(wave, true, 3); push(wave, false, 1);
    push(wave, true, 1); push(wave, false, 1);
    push(wave, true, 3); push(wave, false, 1);
    push(wave, true, 1); push(wave, false, 3);
    // Q = --.-
    push(wave, true, 3); push(wave, false, 1);
    push(wave, true, 3); push(wave, false, 1);
    push(wave, true, 1); push(wave, false, 1);
    push(wave, true, 3); push(wave, false, 7);
    // N = -.
    push(wave, true, 3); push(wave, false, 1);
    push(wave, true, 1); push(wave, false, 3);
    // B = -...
    push(wave, true, 3); push(wave, false, 1);
    push(wave, true, 1); push(wave, false, 1);
    push(wave, true, 1); push(wave, false, 1);
    push(wave, true, 1); push(wave, false, 3);

    const decoded = decodeMorseWave(wave, fs);
    expect(decoded.active).toBe(true);
    expect(decoded.text).toBe("CQ NB");
    expect(decoded.wpm).toBeGreaterThan(0);
  });
});
