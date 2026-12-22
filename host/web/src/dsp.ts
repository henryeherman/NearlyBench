// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Browser-side DSP utilities:
//   - Hann-windowed radix-2 FFT magnitude spectrum (dBV)
//   - Guided IR Morse Code Decoder (ITU-R M.1677) for DUT_MORSE_IR & IR receiver labs

export interface SpectrumBin {
  freqHz: number;
  dbv: number;
}

export interface MorseDecodeResult {
  text: string;
  elements: string;
  wpm: number;
  active: boolean;
}

const MORSE_TABLE: Record<string, string> = {
  ".-": "A",
  "-...": "B",
  "-.-.": "C",
  "-..": "D",
  ".": "E",
  "..-.": "F",
  "--.": "G",
  "....": "H",
  "..": "I",
  ".---": "J",
  "-.-": "K",
  ".-..": "L",
  "--": "M",
  "-.": "N",
  "---": "O",
  ".--.": "P",
  "--.-": "Q",
  ".-.": "R",
  "...": "S",
  "-": "T",
  "..-": "U",
  "...-": "V",
  ".--": "W",
  "-..-": "X",
  "-.--": "Y",
  "--..": "Z",
  "-----": "0",
  ".----": "1",
  "..---": "2",
  "...--": "3",
  "....-": "4",
  ".....": "5",
  "-....": "6",
  "--...": "7",
  "---..": "8",
  "----.": "9",
};

/** In-place iterative Cooley-Tukey radix-2 FFT. */
function fftRadix2(re: Float64Array, im: Float64Array): void {
  const n = re.length;
  let j = 0;
  for (let i = 1; i < n; i++) {
    let bit = n >>> 1;
    while ((j & bit) !== 0) {
      j ^= bit;
      bit >>>= 1;
    }
    j ^= bit;
    if (i < j) {
      [re[i], re[j]] = [re[j], re[i]];
      [im[i], im[j]] = [im[j], im[i]];
    }
  }
  for (let len = 2; len <= n; len <<= 1) {
    const half = len >>> 1;
    const ang = (-2 * Math.PI) / len;
    const wRe = Math.cos(ang);
    const wIm = Math.sin(ang);
    for (let i = 0; i < n; i += len) {
      let curRe = 1;
      let curIm = 0;
      for (let k = 0; k < half; k++) {
        const uRe = re[i + k];
        const uIm = im[i + k];
        const vRe = re[i + k + half] * curRe - im[i + k + half] * curIm;
        const vIm = re[i + k + half] * curIm + im[i + k + half] * curRe;
        re[i + k] = uRe + vRe;
        im[i + k] = uIm + vIm;
        re[i + k + half] = uRe - vRe;
        im[i + k + half] = uIm - vIm;
        const nextRe = curRe * wRe - curIm * wIm;
        curIm = curRe * wIm + curIm * wRe;
        curRe = nextRe;
      }
    }
  }
}

export function computeSpectrumDbv(samples: number[], sampleRateHz: number): SpectrumBin[] {
  if (samples.length < 16 || sampleRateHz <= 0) return [];
  let n = 1;
  while ((n << 1) <= samples.length) n <<= 1;

  let mean = 0;
  for (let i = 0; i < n; i++) mean += samples[i];
  mean /= n;

  const re = new Float64Array(n);
  const im = new Float64Array(n);
  let winSum = 0;
  for (let i = 0; i < n; i++) {
    const w = 0.5 * (1 - Math.cos((2 * Math.PI * i) / (n - 1)));
    winSum += w;
    re[i] = (samples[i] - mean) * w;
  }

  fftRadix2(re, im);
  const bins: SpectrumBin[] = [];
  const half = n >>> 1;
  const norm = Math.max(winSum * 0.5, 1e-9);
  for (let k = 1; k < half; k++) {
    const mag = Math.hypot(re[k], im[k]) / norm;
    const dbv = 20 * Math.log10(Math.max(mag, 1e-6));
    bins.push({ freqHz: (k * sampleRateHz) / n, dbv });
  }
  return bins;
}

export function findTopPeaks(bins: SpectrumBin[], count = 3): SpectrumBin[] {
  if (bins.length === 0) return [];
  const peaks: SpectrumBin[] = [];
  for (let i = 1; i < bins.length - 1; i++) {
    if (bins[i].dbv >= bins[i - 1].dbv && bins[i].dbv >= bins[i + 1].dbv) {
      peaks.push(bins[i]);
    }
  }
  peaks.sort((a, b) => b.dbv - a.dbv);
  return peaks.slice(0, count);
}

/**
 * Decodes an OOK / baseband Morse pulse waveform (such as CH2 on `DUT_MORSE_IR`)
 * into dots/dashes and ASCII text.
 */
export function decodeMorseWave(samples: number[], sampleRateHz: number): MorseDecodeResult {
  if (samples.length < 16 || sampleRateHz <= 0) {
    return { text: "", elements: "", wpm: 0, active: false };
  }

  let minV = Infinity;
  let maxV = -Infinity;
  for (const v of samples) {
    if (v < minV) minV = v;
    if (v > maxV) maxV = v;
  }
  const span = maxV - minV;
  if (span < 0.25) {
    return { text: "", elements: "", wpm: 0, active: false };
  }

  const thresh = minV + span * 0.5;
  const runs: Array<{ high: boolean; len: number }> = [];
  let curHigh = samples[0] > thresh;
  let curLen = 1;
  for (let i = 1; i < samples.length; i++) {
    const h = samples[i] > thresh;
    if (h === curHigh) {
      curLen++;
    } else {
      runs.push({ high: curHigh, len: curLen });
      curHigh = h;
      curLen = 1;
    }
  }
  runs.push({ high: curHigh, len: curLen });

  const highLens = runs.filter((r) => r.high && r.len >= 2).map((r) => r.len);
  if (highLens.length === 0) {
    return { text: "", elements: "", wpm: 0, active: false };
  }

  // Estimate dot unit width as the 25th-percentile pulse length (robust to dashes)
  const sortedHigh = [...highLens].sort((a, b) => a - b);
  const dotSamples = Math.max(1, sortedHigh[Math.floor(sortedHigh.length * 0.2)]);
  const dotMs = (dotSamples / sampleRateHz) * 1000;
  const wpm = dotMs > 0 ? Math.round(1200 / dotMs) : 0;

  let currentChar = "";
  const chars: string[] = [];
  const elemTokens: string[] = [];

  for (let i = 0; i < runs.length; i++) {
    const r = runs[i];
    if (r.high) {
      const sym = r.len >= dotSamples * 2.1 ? "-" : ".";
      currentChar += sym;
      elemTokens.push(sym);
    } else {
      // Ignore leading silence
      if (currentChar.length === 0 && chars.length === 0) continue;
      if (r.len >= dotSamples * 5.0) {
        if (currentChar) {
          chars.push(MORSE_TABLE[currentChar] ?? "?");
          currentChar = "";
        }
        chars.push(" ");
        elemTokens.push(" / ");
      } else if (r.len >= dotSamples * 2.1) {
        if (currentChar) {
          chars.push(MORSE_TABLE[currentChar] ?? "?");
          currentChar = "";
        }
        elemTokens.push(" ");
      }
    }
  }
  if (currentChar) {
    chars.push(MORSE_TABLE[currentChar] ?? "?");
  }

  return {
    text: chars.join("").trim(),
    elements: elemTokens.join("").trim(),
    wpm,
    active: true,
  };
}
