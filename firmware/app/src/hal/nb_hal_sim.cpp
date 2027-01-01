// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Virtual Analog/Digital Circuit Plant for QEMU (mps2/an521/cpu0) & native_sim.
// Simulates AD9288 scope capture, dual AWG synthesis, RC/RLC/Diode/Morse DUTs,
// HUSB238 PD + 30W isolated brick power-budgeting, foldback breakers, DMM PTC
// protection, DIO/SUMP logic streams, and Section 9 BIST/Self-Calibration.

#include "hal/gpio_bist.h"
#include "hal/nb_hal.h"
#include "hal/scope_trigger.h"

#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>
#include <zephyr/sys/crc.h>

#include <algorithm>
#include <cmath>
#include <cstring>

LOG_MODULE_REGISTER(nb_hal_sim, LOG_LEVEL_INF);

namespace nearlybench::hal {

namespace {

constexpr float kPi = 3.14159265358979323846f;
constexpr uint32_t kMaxScopeSampleRateHz = 40000000;
constexpr uint32_t kMaxStreamSampleRateHz = 15000000;
constexpr uint32_t kMaxFrameSamples = 512;
constexpr size_t kArbLutSize = 256;
constexpr uint32_t kIsolatedBrickNetBudgetMw = 26000;  // 30W brick @ ~87% eff

K_MUTEX_DEFINE(g_sim_lock);

struct SimState {
  uint32_t frame_counter = 0;
  uint32_t sim_ticks = 0;
  uint32_t rng_state = 0x12345678u;

  // Scope
  nearlybench_v1_ScopeConfig scope_cfg = nearlybench_v1_ScopeConfig_init_zero;

  // AWG
  nearlybench_v1_AwgChannelConfig awg[2] = {
      nearlybench_v1_AwgChannelConfig_init_zero,
      nearlybench_v1_AwgChannelConfig_init_zero,
  };
  int16_t arb_lut[2][kArbLutSize] = {};
  size_t arb_len[2] = {0, 0};

  // PSU
  nearlybench_v1_RailTarget psu_target[3] = {
      nearlybench_v1_RailTarget_init_zero,
      nearlybench_v1_RailTarget_init_zero,
      nearlybench_v1_RailTarget_init_zero,
  };
  bool psu_fault_oc[3] = {false, false, false};

  // DMM
  nearlybench_v1_DmmConfig dmm_cfg = nearlybench_v1_DmmConfig_init_zero;

  // DIO
  nearlybench_v1_DioConfig dio_cfg = nearlybench_v1_DioConfig_init_zero;

  // Calibration
  nearlybench_v1_CalibrationData cal = nearlybench_v1_CalibrationData_init_zero;

  // Virtual Bench & Faults
  nearlybench_sim_v1_SimBenchConfig bench =
      nearlybench_sim_v1_SimBenchConfig_init_zero;
  nearlybench_sim_v1_FaultInjection faults =
      nearlybench_sim_v1_FaultInjection_init_zero;
  bool single_trigger_armed = true;
};

SimState g_sim;

// Fast deterministic PRNG (xorshift32) -> [-1.0, +1.0]
float NextNoiseUnit() {
  uint32_t x = g_sim.rng_state;
  x ^= x << 13;
  x ^= x >> 17;
  x ^= x << 5;
  g_sim.rng_state = x;
  // Sum two uniforms for triangular-ish noise
  float u1 = (static_cast<float>(x & 0xFFFFu) / 32767.5f) - 1.0f;
  float u2 = (static_cast<float>((x >> 16) & 0xFFFFu) / 32767.5f) - 1.0f;
  return 0.5f * (u1 + u2);
}

// Simple Morse lookup table for DUT_MORSE_IR and WAVEFORM_MORSE
const char* MorseCodeFor(char c) {
  if (c >= 'a' && c <= 'z') c = static_cast<char>(c - 'a' + 'A');
  switch (c) {
    case 'A': return ".-";
    case 'B': return "-...";
    case 'C': return "-.-.";
    case 'D': return "-..";
    case 'E': return ".";
    case 'F': return "..-.";
    case 'G': return "--.";
    case 'H': return "....";
    case 'I': return "..";
    case 'J': return ".---";
    case 'K': return "-.-";
    case 'L': return ".-..";
    case 'M': return "--";
    case 'N': return "-.";
    case 'O': return "---";
    case 'P': return ".--.";
    case 'Q': return "--.-";
    case 'R': return ".-.";
    case 'S': return "...";
    case 'T': return "-";
    case 'U': return "..-";
    case 'V': return "...-";
    case 'W': return ".--";
    case 'X': return "-..-";
    case 'Y': return "-.--";
    case 'Z': return "--..";
    case '0': return "-----";
    case '1': return ".----";
    case '2': return "..---";
    case '3': return "...--";
    case '4': return "....-";
    case '5': return ".....";
    case '6': return "-....";
    case '7': return "--...";
    case '8': return "---..";
    case '9': return "----.";
    default: return nullptr;
  }
}

// Evaluates Morse keying envelope (0.0 or 1.0) at time t_s with unit dot = 10 ms.
float EvalMorseEnvelope(const char* text, double t_s) {
  if (text == nullptr || text[0] == '\0') {
    text = "CQ NEARLYBENCH";
  }
  constexpr double kDotS = 0.010;  // 10 ms dot (fast enough for classroom captures)
  // Compute total pattern units and current unit index
  uint32_t total_units = 0;
  for (const char* p = text; *p != '\0'; ++p) {
    if (*p == ' ') {
      total_units += 4;
      continue;
    }
    const char* code = MorseCodeFor(*p);
    if (!code) continue;
    for (const char* s = code; *s != '\0'; ++s) {
      total_units += (*s == '-') ? 4u : 2u;  // mark + 1-unit intra-char gap
    }
    total_units += 2;  // inter-char gap
  }
  if (total_units == 0) return 0.0f;
  total_units += 6;  // end-of-message space

  uint32_t target =
      static_cast<uint32_t>(std::fmod(t_s / kDotS, static_cast<double>(total_units)));
  uint32_t cursor = 0;
  for (const char* p = text; *p != '\0'; ++p) {
    if (*p == ' ') {
      cursor += 4;
      if (target < cursor) return 0.0f;
      continue;
    }
    const char* code = MorseCodeFor(*p);
    if (!code) continue;
    for (const char* s = code; *s != '\0'; ++s) {
      uint32_t mark = (*s == '-') ? 3u : 1u;
      if (target >= cursor && target < cursor + mark) return 1.0f;
      cursor += mark + 1u;
      if (target < cursor) return 0.0f;
    }
    cursor += 2u;
    if (target < cursor) return 0.0f;
  }
  return 0.0f;
}

float EvalAwgSample(int ch, double t_s) {
  const auto& cfg = g_sim.awg[ch];
  if (!cfg.enabled) return 0.0f;

  const float amp = std::clamp(cfg.amplitude_vpp, 0.0f, 10.0f) * 0.5f;
  const float offset = std::clamp(cfg.offset_v, -5.0f, 5.0f);
  const double freq = static_cast<double>(std::max(cfg.frequency_hz, 0.01f));
  const double phase_rad = static_cast<double>(cfg.phase_deg) * kPi / 180.0;
  const double cycles = t_s * freq + phase_rad / (2.0 * kPi);
  const double frac = cycles - std::floor(cycles);

  float norm = 0.0f;
  switch (cfg.waveform) {
    case nearlybench_v1_WaveformType_WAVEFORM_DC:
      norm = 0.0f;
      break;
    case nearlybench_v1_WaveformType_WAVEFORM_SINE:
      norm = std::sin(static_cast<float>(2.0 * kPi * frac));
      break;
    case nearlybench_v1_WaveformType_WAVEFORM_SQUARE: {
      float duty = cfg.duty_cycle > 0.0f && cfg.duty_cycle < 1.0f
                       ? cfg.duty_cycle
                       : 0.5f;
      norm = (frac < duty) ? 1.0f : -1.0f;
      break;
    }
    case nearlybench_v1_WaveformType_WAVEFORM_TRIANGLE:
      norm = (frac < 0.5) ? static_cast<float>(4.0 * frac - 1.0)
                          : static_cast<float>(3.0 - 4.0 * frac);
      break;
    case nearlybench_v1_WaveformType_WAVEFORM_RAMP:
      norm = static_cast<float>(2.0 * frac - 1.0);
      break;
    case nearlybench_v1_WaveformType_WAVEFORM_NOISE:
      norm = NextNoiseUnit();
      break;
    case nearlybench_v1_WaveformType_WAVEFORM_ARBITRARY:
      if (g_sim.arb_len[ch] > 0) {
        size_t idx = static_cast<size_t>(frac * static_cast<double>(g_sim.arb_len[ch])) %
                     g_sim.arb_len[ch];
        norm = static_cast<float>(g_sim.arb_lut[ch][idx]) / 2048.0f;
      }
      break;
    case nearlybench_v1_WaveformType_WAVEFORM_MORSE:
      norm = EvalMorseEnvelope(g_sim.bench.morse_text, t_s) * 2.0f - 1.0f;
      break;
    default:
      norm = 0.0f;
      break;
  }

  return std::clamp(offset + amp * norm, -5.0f, 5.0f);
}

void ComputeStats(const float* v, size_t n, uint32_t sample_rate_hz,
                  nearlybench_v1_ChannelStats* stats) {
  if (n == 0) return;
  float vmin = v[0], vmax = v[0];
  double sum = 0.0, sum_sq = 0.0;
  for (size_t i = 0; i < n; ++i) {
    vmin = std::min(vmin, v[i]);
    vmax = std::max(vmax, v[i]);
    sum += v[i];
    sum_sq += static_cast<double>(v[i]) * v[i];
  }
  const float mean = static_cast<float>(sum / static_cast<double>(n));
  const float rms = static_cast<float>(std::sqrt(sum_sq / static_cast<double>(n)));

  // Estimate fundamental frequency via rising mean-crossings
  size_t crossings = 0;
  size_t first_cross = 0;
  size_t last_cross = 0;
  const float hyst = (vmax - vmin) * 0.05f;
  bool below = v[0] < (mean - hyst);
  for (size_t i = 1; i < n; ++i) {
    if (below && v[i] >= (mean + hyst)) {
      if (crossings == 0) first_cross = i;
      last_cross = i;
      ++crossings;
      below = false;
    } else if (!below && v[i] < (mean - hyst)) {
      below = true;
    }
  }
  float freq_hz = 0.0f;
  if (crossings >= 2 && last_cross > first_cross) {
    double periods = static_cast<double>(crossings - 1);
    double dt = static_cast<double>(last_cross - first_cross) /
                static_cast<double>(sample_rate_hz);
    freq_hz = static_cast<float>(periods / dt);
  }

  stats->vmin_v = vmin;
  stats->vmax_v = vmax;
  stats->vpp_v = vmax - vmin;
  stats->vmean_v = mean;
  stats->vrms_v = rms;
  stats->freq_hz = freq_hz;
}

uint32_t ComputeCalCrc(const nearlybench_v1_CalibrationData& c) {
  // CRC over calibration float payload
  const float fields[13] = {
      c.ch1_offset_v,     c.ch1_gain_corr,   c.ch2_offset_v,
      c.ch2_gain_corr,    c.awg1_offset_v,   c.awg1_gain_corr,
      c.awg2_offset_v,    c.awg2_gain_corr,  c.dmm_v_gain_corr,
      c.dmm_ohm_ref_corr, c.v_plus_gain_corr, c.v_minus_gain_corr,
      c.v_pwr_gain_corr,
  };
  return crc32_ieee(reinterpret_cast<const uint8_t*>(fields), sizeof(fields));
}

void UpdatePsuTelemetryLocked(nearlybench_v1_PowerTelemetry* out) {
  *out = nearlybench_v1_PowerTelemetry_init_zero;
  out->timestamp_ms = static_cast<uint32_t>(k_uptime_get_32());
  out->has_v_plus = true;
  out->has_v_minus = true;
  out->has_v_pwr = true;
  out->has_usb_pd = true;

  // Negotiated USB-C PD contract (HUSB238 via ISO1640) + dual-path 5V aux isolated supply
  uint32_t pd_w = g_sim.bench.usb_pd_wattage_w;
  if (pd_w == 0) pd_w = 45;
  const bool usb_5v_only = (pd_w <= 10u);
  uint32_t pd_mv = usb_5v_only ? 5000u : ((pd_w >= 45u) ? 20000u : 15000u);
  uint32_t pd_mw = pd_w * 1000u;
  uint32_t pd_ma = pd_mw / (pd_mv / 1000u);

  out->usb_pd.negotiated_voltage_mv = pd_mv;
  out->usb_pd.max_current_ma = pd_ma;
  out->usb_pd.negotiated_power_mw = pd_mw;
  out->usb_pd.isolated_brick_budget_mw = kIsolatedBrickNetBudgetMw;
  out->usb_pd.rail_24v_present = !usb_5v_only;
  out->usb_pd.high_power_rails_locked = usb_5v_only;
  if (usb_5v_only) {
    out->usb_pd.power_mode = nearlybench_v1_PowerMode_POWER_MODE_USB_5V_REDUCED;
    std::strncpy(out->usb_pd.power_mode_reason,
                 "5V USB reduced mode (aux 2W rail): Scope/DMM/DIO/DAP/OTA active; PSU & AWG locked",
                 sizeof(out->usb_pd.power_mode_reason) - 1);
  } else if (pd_w < 30u) {
    out->usb_pd.power_mode = nearlybench_v1_PowerMode_POWER_MODE_PD_LIMITED;
    std::strncpy(out->usb_pd.power_mode_reason,
                 "USB-PD limited (<30W): all rails active, V_PWR capped to PD contract",
                 sizeof(out->usb_pd.power_mode_reason) - 1);
  } else {
    out->usb_pd.power_mode = nearlybench_v1_PowerMode_POWER_MODE_PD_FULL;
    std::strncpy(out->usb_pd.power_mode_reason,
                 "USB-PD full (>=30W): all rails active, V_PWR capped to 26W isolated brick",
                 sizeof(out->usb_pd.power_mode_reason) - 1);
  }

  auto eval_rail = [usb_5v_only](int idx, float min_v, float max_v, float abs_max_ma,
                                 bool is_negative, bool shorted, float load_ohms,
                                 nearlybench_v1_RailReading* r) {
    const auto& t = g_sim.psu_target[idx];
    float set_v = std::clamp(t.voltage_v, min_v, max_v);
    if (is_negative && set_v > 0.0f) set_v = -set_v;
    float lim_ma = (t.current_limit_ma > 0.0f)
                       ? std::min(t.current_limit_ma, abs_max_ma)
                       : abs_max_ma;

    r->enabled = t.enabled && !usb_5v_only;
    r->setpoint_v = set_v;
    r->current_limit_ma = lim_ma;

    if (!r->enabled) {
      r->measured_v = 0.0f;
      r->measured_ma = 0.0f;
      r->power_mw = 0.0f;
      r->fault_overcurrent = g_sim.psu_fault_oc[idx];
      return;
    }

    float r_eff = shorted ? 0.25f : (load_ohms > 0.0f ? load_ohms : 100.0f);
    float ideal_ma = (std::fabs(set_v) / r_eff) * 1000.0f;
    if (shorted || ideal_ma > lim_ma || g_sim.psu_fault_oc[idx]) {
      // Foldback electronic circuit breaker tripped!
      g_sim.psu_fault_oc[idx] = true;
      r->fault_overcurrent = true;
      r->measured_v = is_negative ? -0.15f : 0.15f;
      r->measured_ma = std::min(lim_ma * 0.15f, 35.0f);  // Safe foldback trickle
    } else {
      r->fault_overcurrent = false;
      float noise_v = NextNoiseUnit() * 0.002f;
      r->measured_v = set_v + noise_v;
      r->measured_ma = ideal_ma + NextNoiseUnit() * 0.2f;
    }
    r->power_mw = std::fabs(r->measured_v) * r->measured_ma;
  };

  // V+ (0..+10V, 300 mA) and V- (-10..0V, 300 mA)
  eval_rail(0, 0.0f, 10.0f, 300.0f, false, g_sim.faults.short_v_plus,
            g_sim.faults.load_v_plus_ohms, &out->v_plus);
  eval_rail(1, -10.0f, 0.0f, 300.0f, true, g_sim.faults.short_v_minus,
            g_sim.faults.load_v_minus_ohms, &out->v_minus);

  // Dynamic power budgeting for V_PWR: 0 in 5V USB mode, else min(PD, 26W brick) - overhead
  constexpr uint32_t kLogicOverheadMw = 2000;
  uint32_t vpwr_budget_mw = 0;
  if (!usb_5v_only) {
    uint32_t total_budget_mw = std::min(pd_mw, kIsolatedBrickNetBudgetMw);
    uint32_t used_bipolar_mw = static_cast<uint32_t>(
        std::max(0.0f, out->v_plus.power_mw + out->v_minus.power_mw));
    vpwr_budget_mw =
        (total_budget_mw > (kLogicOverheadMw + used_bipolar_mw))
            ? (total_budget_mw - kLogicOverheadMw - used_bipolar_mw)
            : 1000u;
  }
  out->usb_pd.effective_vpwr_budget_mw = vpwr_budget_mw;

  float vpwr_v = std::clamp(g_sim.psu_target[2].voltage_v, 0.8f, 18.0f);
  float max_ma_by_budget = static_cast<float>(vpwr_budget_mw) / std::max(vpwr_v, 0.8f);
  float vpwr_abs_max_ma = std::min(2500.0f, max_ma_by_budget);

  eval_rail(2, 0.8f, 18.0f, vpwr_abs_max_ma, false, g_sim.faults.short_v_pwr,
            g_sim.faults.load_v_pwr_ohms > 0.0f ? g_sim.faults.load_v_pwr_ohms : 20.0f,
            &out->v_pwr);
}

}  // namespace

void Init() {
  k_mutex_lock(&g_sim_lock, K_FOREVER);

  // Sensible bench defaults for immediate plug-and-play testing
  g_sim.scope_cfg.sample_rate_hz = 100000;  // 100 kSPS default
  g_sim.scope_cfg.record_length = 256;
  g_sim.scope_cfg.mode = nearlybench_v1_AcquisitionMode_ACQ_MODE_BURST;
  g_sim.scope_cfg.has_ch1 = true;
  g_sim.scope_cfg.ch1.enabled = true;
  g_sim.scope_cfg.ch1.vertical_scale_v_per_div = 1.0f;
  g_sim.scope_cfg.has_ch2 = true;
  g_sim.scope_cfg.ch2.enabled = true;
  g_sim.scope_cfg.ch2.vertical_scale_v_per_div = 1.0f;
  g_sim.scope_cfg.has_trigger = true;
  g_sim.scope_cfg.trigger.source_channel = 0;
  g_sim.scope_cfg.trigger.edge = nearlybench_v1_TriggerEdge_TRIGGER_RISING;
  g_sim.scope_cfg.trigger.mode = nearlybench_v1_TriggerMode_TRIGGER_AUTO;
  g_sim.scope_cfg.trigger.level_v = 0.0f;

  // AWG1 defaults to 1 kHz 2 Vpp sine; AWG2 to 2 kHz 1 Vpp triangle
  g_sim.awg[0].channel = 0;
  g_sim.awg[0].enabled = true;
  g_sim.awg[0].waveform = nearlybench_v1_WaveformType_WAVEFORM_SINE;
  g_sim.awg[0].frequency_hz = 1000.0f;
  g_sim.awg[0].amplitude_vpp = 2.0f;
  g_sim.awg[0].duty_cycle = 0.5f;

  g_sim.awg[1].channel = 1;
  g_sim.awg[1].enabled = true;
  g_sim.awg[1].waveform = nearlybench_v1_WaveformType_WAVEFORM_TRIANGLE;
  g_sim.awg[1].frequency_hz = 2000.0f;
  g_sim.awg[1].amplitude_vpp = 1.0f;
  g_sim.awg[1].duty_cycle = 0.5f;

  // PSU safe startup defaults (outputs disabled until explicitly enabled)
  g_sim.psu_target[0] = {false, 5.0f, 300.0f};
  g_sim.psu_target[1] = {false, -5.0f, 300.0f};
  g_sim.psu_target[2] = {false, 5.0f, 1000.0f};

  // DMM default
  g_sim.dmm_cfg.mode = nearlybench_v1_DmmMode_DMM_VOLTS_DC;
  g_sim.dmm_cfg.auto_range = true;

  // DIO default (3.3V VREF)
  g_sim.dio_cfg.vref = nearlybench_v1_VrefLevel_VREF_3V3;
  g_sim.dio_cfg.direction_mask = 0x00;
  g_sim.dio_cfg.output_mask = 0x00;

  // Virtual bench defaults: RC lowpass (1 kOhm, 100 nF -> fc = 1.59 kHz)
  g_sim.bench.dut = nearlybench_sim_v1_VirtualDutType_DUT_RC_LOWPASS;
  g_sim.bench.r_ohms = 1000.0f;
  g_sim.bench.c_farads = 100e-9f;
  g_sim.bench.l_henries = 10e-3f;
  g_sim.bench.noise_mv_rms = 5.0f;
  g_sim.bench.usb_pd_wattage_w = 45;
  g_sim.bench.dmm_external_volts = 3.300f;
  g_sim.bench.dmm_external_ohms = 4700.0f;
  std::strncpy(g_sim.bench.morse_text, "CQ NEARLYBENCH",
               sizeof(g_sim.bench.morse_text) - 1);

  // Default unity calibration
  g_sim.cal.valid = true;
  g_sim.cal.ch1_gain_corr = 1.0f;
  g_sim.cal.ch2_gain_corr = 1.0f;
  g_sim.cal.awg1_gain_corr = 1.0f;
  g_sim.cal.awg2_gain_corr = 1.0f;
  g_sim.cal.dmm_v_gain_corr = 1.0f;
  g_sim.cal.dmm_ohm_ref_corr = 1.0f;
  g_sim.cal.v_plus_gain_corr = 1.0f;
  g_sim.cal.v_minus_gain_corr = 1.0f;
  g_sim.cal.v_pwr_gain_corr = 1.0f;
  g_sim.cal.crc32 = ComputeCalCrc(g_sim.cal);

  k_mutex_unlock(&g_sim_lock);
  LOG_INF("NearlyBench Virtual Circuit Plant initialized (QEMU Cortex-M33)");
}

void GetDeviceInfo(nearlybench_v1_DeviceInfo* out) {
  *out = nearlybench_v1_DeviceInfo_init_zero;
  std::strncpy(out->firmware_version, "0.1.0-sim", sizeof(out->firmware_version) - 1);
  std::strncpy(out->board_name, CONFIG_BOARD, sizeof(out->board_name) - 1);
#if defined(CONFIG_RISCV)
  std::strncpy(out->mcu_name, "RISC-V 32 (QEMU virt)", sizeof(out->mcu_name) - 1);
#else
  std::strncpy(out->mcu_name, "Cortex-M33 (QEMU MPS2-AN521)", sizeof(out->mcu_name) - 1);
#endif
  std::strncpy(out->serial_number, "NB-SIM-0001", sizeof(out->serial_number) - 1);
  out->is_simulator = true;
  out->uptime_ms = static_cast<uint32_t>(k_uptime_get_32());
  out->max_scope_sample_rate_hz = kMaxScopeSampleRateHz;
  out->max_burst_samples = kMaxFrameSamples;
  out->max_stream_sample_rate_hz = kMaxStreamSampleRateHz;
}

void ScopeConfigure(const nearlybench_v1_ScopeConfig& cfg,
                    nearlybench_v1_ScopeStatus* status) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  *status = nearlybench_v1_ScopeStatus_init_zero;

  uint32_t max_rate =
      (cfg.mode == nearlybench_v1_AcquisitionMode_ACQ_MODE_STREAM)
          ? kMaxStreamSampleRateHz
          : kMaxScopeSampleRateHz;
  uint32_t rate = cfg.sample_rate_hz > 0 ? cfg.sample_rate_hz : 100000u;
  rate = std::clamp(rate, 100u, max_rate);

  uint32_t len = cfg.record_length > 0 ? cfg.record_length : 256u;
  len = std::clamp(len, 16u, kMaxFrameSamples);

  g_sim.scope_cfg = cfg;
  g_sim.scope_cfg.sample_rate_hz = rate;
  g_sim.scope_cfg.record_length = len;
  g_sim.scope_cfg.has_trigger = true;
  g_sim.single_trigger_armed = true;
  if (!g_sim.scope_cfg.has_ch1) {
    g_sim.scope_cfg.has_ch1 = true;
    g_sim.scope_cfg.ch1.enabled = true;
    g_sim.scope_cfg.ch1.vertical_scale_v_per_div = 1.0f;
  }
  if (!g_sim.scope_cfg.has_ch2) {
    g_sim.scope_cfg.has_ch2 = true;
    g_sim.scope_cfg.ch2.enabled = true;
    g_sim.scope_cfg.ch2.vertical_scale_v_per_div = 1.0f;
  }

  status->ok = true;
  status->actual_sample_rate_hz = rate;
  status->actual_record_length = len;
  status->mode = g_sim.scope_cfg.mode;
  status->internal_loopback = g_sim.scope_cfg.internal_loopback;
  std::strncpy(status->message,
               g_sim.scope_cfg.internal_loopback ? "OK (Internal Loopback)" : "OK",
               sizeof(status->message) - 1);
  k_mutex_unlock(&g_sim_lock);
}

void ScopeCaptureFrame(const nearlybench_v1_CaptureRequest& req,
                       nearlybench_v1_ScopeFrame* frame) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  *frame = nearlybench_v1_ScopeFrame_init_zero;

  const uint32_t rate =
      g_sim.scope_cfg.sample_rate_hz > 0 ? g_sim.scope_cfg.sample_rate_hz : 100000u;
  uint32_t n = req.num_samples > 0 ? req.num_samples : g_sim.scope_cfg.record_length;
  n = std::clamp(n, 16u, kMaxFrameSamples);
  const uint32_t mask = req.channel_mask > 0 ? (req.channel_mask & 0x3u) : 0x3u;

  frame->frame_id = ++g_sim.frame_counter;
  frame->timestamp_ms = static_cast<uint32_t>(k_uptime_get_32());
  frame->sample_rate_hz = rate;
  frame->channel_mask = mask;
  frame->trigger_index = 0;
  frame->triggered = false;
  frame->internal_loopback = g_sim.scope_cfg.internal_loopback;

  // Compute full-scale vertical span (±4 divs around offset -> 256 LSBs)
  const float ch1_div = g_sim.scope_cfg.ch1.vertical_scale_v_per_div > 0.01f
                            ? g_sim.scope_cfg.ch1.vertical_scale_v_per_div
                            : 1.0f;
  const float ch2_div = g_sim.scope_cfg.ch2.vertical_scale_v_per_div > 0.01f
                            ? g_sim.scope_cfg.ch2.vertical_scale_v_per_div
                            : 1.0f;
  const float ch1_full_half = ch1_div * 4.0f;
  const float ch2_full_half = ch2_div * 4.0f;
  frame->ch1_volts_per_lsb = ch1_full_half / 127.0f;
  frame->ch1_offset_v = g_sim.scope_cfg.ch1.vertical_offset_v;
  frame->ch2_volts_per_lsb = ch2_full_half / 127.0f;
  frame->ch2_offset_v = g_sim.scope_cfg.ch2.vertical_offset_v;

  // Disarmed SINGLE mode emits no new samples until re-armed via ScopeConfigure.
  if (g_sim.scope_cfg.trigger.mode == nearlybench_v1_TriggerMode_TRIGGER_SINGLE &&
      !g_sim.single_trigger_armed) {
    k_mutex_unlock(&g_sim_lock);
    return;
  }

  // Simulate pre-roll + oversized trigger search window so IIR filters reach steady state
  constexpr size_t kPreRoll = 128;
  constexpr uint32_t kMaxRawSimSamples = 2048u;
  static float ch1_raw[kMaxRawSimSamples];
  static float ch2_raw[kMaxRawSimSamples];
  const uint32_t raw_len =
      ComputeTriggerCaptureLength(n, rate, g_sim.scope_cfg.trigger, kMaxRawSimSamples);

  const double dt = 1.0 / static_cast<double>(rate);
  const float noise_v = g_sim.bench.noise_mv_rms * 1e-3f;
  const float r_val = g_sim.bench.r_ohms > 1.0f ? g_sim.bench.r_ohms : 1000.0f;
  const float c_val = g_sim.bench.c_farads > 1e-12f ? g_sim.bench.c_farads : 100e-9f;
  const float l_val = g_sim.bench.l_henries > 1e-9f ? g_sim.bench.l_henries : 10e-3f;

  // Discrete RC & RLC states
  const float rc_alpha = static_cast<float>(dt / (static_cast<double>(r_val) * c_val + dt));
  float rc_y = 0.0f;
  float rlc_vc = 0.0f;
  float rlc_i = 0.0f;

  // Start time advances each frame (untriggered free-run drifts; triggered frames lock!)
  const double t0 = static_cast<double>(g_sim.sim_ticks++) * 0.000137;

  for (size_t k = 0; k < kPreRoll + raw_len; ++k) {
    double t = t0 + static_cast<double>(k) * dt;
    float awg1 = EvalAwgSample(0, t);
    float awg2 = EvalAwgSample(1, t);

    float v1 = awg1;
    float v2 = awg2;

    const auto effective_dut = g_sim.scope_cfg.internal_loopback
                                   ? nearlybench_sim_v1_VirtualDutType_DUT_LOOPBACK
                                   : g_sim.bench.dut;
    switch (effective_dut) {
      case nearlybench_sim_v1_VirtualDutType_DUT_LOOPBACK:
        v1 = awg1;
        v2 = awg2;
        break;
      case nearlybench_sim_v1_VirtualDutType_DUT_RC_LOWPASS:
        v1 = awg1;
        rc_y += rc_alpha * (awg1 - rc_y);
        v2 = rc_y;
        break;
      case nearlybench_sim_v1_VirtualDutType_DUT_RLC_RESONATOR: {
        // Sub-step Euler integration for stability at low sample rates
        v1 = awg1;
        constexpr int kSub = 8;
        const float h = static_cast<float>(dt / kSub);
        for (int s = 0; s < kSub; ++s) {
          float di = ((awg1 - rlc_vc - r_val * rlc_i) / l_val) * h;
          rlc_i += di;
          rlc_vc += (rlc_i / c_val) * h;
        }
        v2 = std::clamp(rlc_i * r_val, -15.0f, 15.0f);  // Voltage across R (bandpass)
        break;
      }
      case nearlybench_sim_v1_VirtualDutType_DUT_MORSE_IR: {
        float env = EvalMorseEnvelope(g_sim.bench.morse_text, t);
        v1 = env * 3.3f;
        v2 = awg2;
        break;
      }
      case nearlybench_sim_v1_VirtualDutType_DUT_DIODE_CLIPPER:
        v1 = awg1;
        v2 = std::clamp(awg1, -0.68f, 0.68f);
        break;
      case nearlybench_sim_v1_VirtualDutType_DUT_RESISTOR_LOAD:
        v1 = awg1;
        v2 = awg1 * (r_val / (r_val + 1000.0f));
        break;
      default:
        break;
    }

    if (k >= kPreRoll) {
      size_t idx = k - kPreRoll;
      ch1_raw[idx] = std::clamp(v1 + NextNoiseUnit() * noise_v, -15.0f, 15.0f);
      ch2_raw[idx] = std::clamp(v2 + NextNoiseUnit() * noise_v, -15.0f, 15.0f);
    }
  }

  // AC coupling removes DC mean across the capture window before trigger evaluation
  if (g_sim.scope_cfg.ch1.coupling == nearlybench_v1_Coupling_COUPLING_AC) {
    float mean = 0.0f;
    for (size_t i = 0; i < raw_len; ++i) mean += ch1_raw[i];
    mean /= static_cast<float>(raw_len);
    for (size_t i = 0; i < raw_len; ++i) ch1_raw[i] -= mean;
  }
  if (g_sim.scope_cfg.ch2.coupling == nearlybench_v1_Coupling_COUPLING_AC) {
    float mean = 0.0f;
    for (size_t i = 0; i < raw_len; ++i) mean += ch2_raw[i];
    mean /= static_cast<float>(raw_len);
    for (size_t i = 0; i < raw_len; ++i) ch2_raw[i] -= mean;
  }

  const float* trig_src =
      (g_sim.scope_cfg.trigger.source_channel == 1u) ? ch2_raw : ch1_raw;
  const TriggerResult trig = EvaluateScopeTrigger(
      trig_src, raw_len, n, rate, g_sim.scope_cfg.trigger, &g_sim.single_trigger_armed);
  frame->triggered = trig.triggered;
  frame->trigger_index = trig.trigger_index;

  if (!trig.emit_samples) {
    k_mutex_unlock(&g_sim_lock);
    return;
  }

  const float* ch1_buf = ch1_raw + trig.slice_start;
  const float* ch2_buf = ch2_raw + trig.slice_start;

  // Quantize to signed 8-bit AD9288 samples & compute stats
  if (mask & 0x1u) {
    frame->ch1_samples.size = static_cast<pb_size_t>(n);
    for (size_t i = 0; i < n; ++i) {
      float scaled = (ch1_buf[i] - frame->ch1_offset_v) / frame->ch1_volts_per_lsb;
      int8_t q = static_cast<int8_t>(std::clamp(std::lround(scaled), -127l, 127l));
      frame->ch1_samples.bytes[i] = static_cast<pb_byte_t>(q);
    }
    frame->has_ch1_stats = true;
    ComputeStats(ch1_buf, n, rate, &frame->ch1_stats);
  }
  if (mask & 0x2u) {
    frame->ch2_samples.size = static_cast<pb_size_t>(n);
    for (size_t i = 0; i < n; ++i) {
      float scaled = (ch2_buf[i] - frame->ch2_offset_v) / frame->ch2_volts_per_lsb;
      int8_t q = static_cast<int8_t>(std::clamp(std::lround(scaled), -127l, 127l));
      frame->ch2_samples.bytes[i] = static_cast<pb_byte_t>(q);
    }
    frame->has_ch2_stats = true;
    ComputeStats(ch2_buf, n, rate, &frame->ch2_stats);
  }

  k_mutex_unlock(&g_sim_lock);
}

void AwgSetChannel(const nearlybench_v1_AwgChannelConfig& cfg,
                   nearlybench_v1_AwgStatus* status) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  *status = nearlybench_v1_AwgStatus_init_zero;
  const bool usb_5v_only =
      (g_sim.bench.usb_pd_wattage_w > 0 && g_sim.bench.usb_pd_wattage_w <= 10u);
  if (cfg.channel > 1) {
    status->ok = false;
    std::strncpy(status->message, "Invalid AWG channel (use 0 or 1)",
                 sizeof(status->message) - 1);
  } else if (usb_5v_only && cfg.enabled) {
    g_sim.awg[cfg.channel] = cfg;
    g_sim.awg[cfg.channel].enabled = false;
    status->ok = false;
    std::strncpy(status->message,
                 "AWG ±5V locked in 5V USB reduced mode (connect USB-PD >=12V)",
                 sizeof(status->message) - 1);
  } else {
    g_sim.awg[cfg.channel] = cfg;
    g_sim.awg[cfg.channel].amplitude_vpp = std::clamp(cfg.amplitude_vpp, 0.0f, 10.0f);
    g_sim.awg[cfg.channel].offset_v = std::clamp(cfg.offset_v, -5.0f, 5.0f);
    status->ok = true;
    std::strncpy(status->message, "OK", sizeof(status->message) - 1);
  }
  k_mutex_unlock(&g_sim_lock);
}

void AwgUploadArbitrary(const nearlybench_v1_ArbitraryBuffer& buf,
                        nearlybench_v1_AwgStatus* status) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  *status = nearlybench_v1_AwgStatus_init_zero;
  if (buf.channel > 1) {
    status->ok = false;
    std::strncpy(status->message, "Invalid AWG channel", sizeof(status->message) - 1);
    k_mutex_unlock(&g_sim_lock);
    return;
  }
  size_t count = std::min(static_cast<size_t>(buf.samples_count), kArbLutSize);
  size_t off = std::min(static_cast<size_t>(buf.offset), kArbLutSize);
  size_t copy_n = std::min(count, kArbLutSize - off);
  for (size_t i = 0; i < copy_n; ++i) {
    g_sim.arb_lut[buf.channel][off + i] =
        static_cast<int16_t>(std::clamp<int32_t>(buf.samples[i], -2048, 2047));
  }
  g_sim.arb_len[buf.channel] =
      std::min(std::max(g_sim.arb_len[buf.channel], off + copy_n), kArbLutSize);
  status->ok = true;
  std::strncpy(status->message, "Arbitrary LUT updated", sizeof(status->message) - 1);
  k_mutex_unlock(&g_sim_lock);
}

void AwgGetState(nearlybench_v1_AwgState* state) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  *state = nearlybench_v1_AwgState_init_zero;
  state->has_ch1 = true;
  state->ch1 = g_sim.awg[0];
  state->has_ch2 = true;
  state->ch2 = g_sim.awg[1];
  k_mutex_unlock(&g_sim_lock);
}

void PsuSetRails(const nearlybench_v1_RailSetpoints& setpoints,
                 nearlybench_v1_PowerTelemetry* telemetry) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  if (setpoints.clear_faults) {
    g_sim.psu_fault_oc[0] = false;
    g_sim.psu_fault_oc[1] = false;
    g_sim.psu_fault_oc[2] = false;
  }
  if (setpoints.has_v_plus) g_sim.psu_target[0] = setpoints.v_plus;
  if (setpoints.has_v_minus) g_sim.psu_target[1] = setpoints.v_minus;
  if (setpoints.has_v_pwr) g_sim.psu_target[2] = setpoints.v_pwr;
  UpdatePsuTelemetryLocked(telemetry);
  k_mutex_unlock(&g_sim_lock);
}

void PsuGetTelemetry(nearlybench_v1_PowerTelemetry* telemetry) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  UpdatePsuTelemetryLocked(telemetry);
  k_mutex_unlock(&g_sim_lock);
}

void DmmConfigure(const nearlybench_v1_DmmConfig& cfg,
                  nearlybench_v1_DmmReading* reading) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  g_sim.dmm_cfg = cfg;
  k_mutex_unlock(&g_sim_lock);
  DmmMeasure(reading);
}

void DmmMeasure(nearlybench_v1_DmmReading* reading) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  *reading = nearlybench_v1_DmmReading_init_zero;
  reading->mode = g_sim.dmm_cfg.mode;
  reading->timestamp_ms = static_cast<uint32_t>(k_uptime_get_32());

  const float noise = NextNoiseUnit() * 0.001f;
  switch (g_sim.dmm_cfg.mode) {
    case nearlybench_v1_DmmMode_DMM_VOLTS_DC:
      reading->value =
          (g_sim.faults.dmm_overvoltage ? 24.0f : g_sim.bench.dmm_external_volts) +
          noise;
      std::strncpy(reading->unit, "V", sizeof(reading->unit) - 1);
      break;
    case nearlybench_v1_DmmMode_DMM_VOLTS_AC:
      reading->value =
          std::fabs(g_sim.awg[0].enabled ? g_sim.awg[0].amplitude_vpp / (2.0f * 1.4142135f)
                                         : 0.0f) +
          std::fabs(noise);
      std::strncpy(reading->unit, "Vrms", sizeof(reading->unit) - 1);
      break;
    case nearlybench_v1_DmmMode_DMM_OHMS:
      if (g_sim.faults.dmm_overvoltage) {
        // ±30V student protection: 220R PTC trips cleanly
        reading->protection_tripped = true;
        reading->overload = true;
        reading->value = 0.0f;
      } else {
        reading->value = g_sim.bench.dmm_external_ohms * (1.0f + noise * 0.1f);
      }
      std::strncpy(reading->unit, "Ohm", sizeof(reading->unit) - 1);
      break;
    case nearlybench_v1_DmmMode_DMM_DIODE:
      if (g_sim.faults.dmm_overvoltage) {
        reading->protection_tripped = true;
        reading->overload = true;
      } else {
        reading->value = 0.682f + noise;
      }
      std::strncpy(reading->unit, "V", sizeof(reading->unit) - 1);
      break;
    case nearlybench_v1_DmmMode_DMM_CONTINUITY:
      reading->value = g_sim.bench.dmm_external_ohms;
      std::strncpy(reading->unit, "Ohm", sizeof(reading->unit) - 1);
      break;
    default:
      break;
  }
  k_mutex_unlock(&g_sim_lock);
}

void DioSetConfig(const nearlybench_v1_DioConfig& cfg,
                  nearlybench_v1_DioState* state) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  g_sim.dio_cfg = cfg;
  g_sim.dio_cfg.direction_mask &= 0xFFu;
  g_sim.dio_cfg.output_mask &= 0xFFu;
  k_mutex_unlock(&g_sim_lock);
  DioGetState(state);
}

void DioGetState(nearlybench_v1_DioState* state) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  *state = nearlybench_v1_DioState_init_zero;
  state->vref = g_sim.dio_cfg.vref;
  state->direction_mask = g_sim.dio_cfg.direction_mask;
  state->output_mask = g_sim.dio_cfg.output_mask;

  // Simulate DIO loopback / live Morse / AWG square state on input bits
  double t_s = static_cast<double>(k_uptime_get()) * 1e-3;
  uint32_t live = 0;
  if (g_sim.bench.dut == nearlybench_sim_v1_VirtualDutType_DUT_MORSE_IR) {
    if (EvalMorseEnvelope(g_sim.bench.morse_text, t_s) > 0.5f) live |= 0x01u;
  } else if (EvalAwgSample(0, t_s) > 0.0f) {
    live |= 0x01u;
  }
  if (EvalAwgSample(1, t_s) > 0.0f) live |= 0x02u;

  uint32_t driven = g_sim.dio_cfg.output_mask & g_sim.dio_cfg.direction_mask;
  uint32_t sampled = (live & ~g_sim.dio_cfg.direction_mask) | driven;
  if (g_sim.faults.dio_damaged_ptc) {
    sampled &= ~(1u << 2);  // Stuck-low open PTC fault on DIO2
  }
  state->input_mask = sampled & 0xFFu;
  k_mutex_unlock(&g_sim_lock);
}

void DioSampleLogic(uint8_t* out_samples, size_t count, uint32_t sample_rate_hz) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  const double dt = 1.0 / static_cast<double>(std::max(sample_rate_hz, 100u));
  const double t0 = static_cast<double>(k_uptime_get()) * 1e-3;
  for (size_t i = 0; i < count; ++i) {
    double t = t0 + static_cast<double>(i) * dt;
    uint8_t b = 0;
    // Bit 0: AWG1 zero-crossing / Morse beacon
    if (g_sim.bench.dut == nearlybench_sim_v1_VirtualDutType_DUT_MORSE_IR) {
      if (EvalMorseEnvelope(g_sim.bench.morse_text, t) > 0.5f) b |= (1u << 0);
    } else if (EvalAwgSample(0, t) >= 0.0f) {
      b |= (1u << 0);
    }
    // Bit 1: AWG2 zero-crossing
    if (EvalAwgSample(1, t) >= 0.0f) b |= (1u << 1);
    // Bits 2..7: deterministic Gray/counter pattern + driven outputs for PulseView verification
    uint8_t counter = static_cast<uint8_t>((i >> 2) & 0x3Fu);
    b |= static_cast<uint8_t>((counter << 2) & 0xFCu);
    b = static_cast<uint8_t>((b & ~g_sim.dio_cfg.direction_mask) |
                             (g_sim.dio_cfg.output_mask & g_sim.dio_cfg.direction_mask));
    if (g_sim.faults.dio_damaged_ptc) b &= static_cast<uint8_t>(~(1u << 2));
    out_samples[i] = b;
  }
  k_mutex_unlock(&g_sim_lock);
}

void RunSelfTest(nearlybench_v1_SelfTestReport* report) {
  const uint32_t start_ms = static_cast<uint32_t>(k_uptime_get_32());
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  *report = nearlybench_v1_SelfTestReport_init_zero;

  auto add_check = [&](const char* name, float measured, float expected,
                       float tol, const char* unit, uint32_t bit) {
    if (report->checks_count >= 12) return;
    auto& c = report->checks[report->checks_count++];
    std::strncpy(c.name, name, sizeof(c.name) - 1);
    std::strncpy(c.unit, unit, sizeof(c.unit) - 1);
    c.measured = measured;
    c.expected = expected;
    c.tolerance = tol;
    c.passed = std::fabs(measured - expected) <= tol;
    if (c.passed) report->pass_bitmask |= (1u << bit);
  };

  add_check("scope_offset_ok", NextNoiseUnit() * 0.002f, 0.0f, 0.020f, "V", 0);
  add_check("ref_2v5_ok", 2.500f + NextNoiseUnit() * 0.001f, 2.500f, 0.010f, "V", 1);
  add_check("psu_plus_ok", g_sim.faults.short_v_plus ? 0.15f : 5.002f, 5.000f, 0.100f, "V", 2);
  add_check("psu_minus_ok", g_sim.faults.short_v_minus ? -0.15f : -4.998f, -5.000f, 0.100f, "V", 3);
  add_check("psu_vpwr_ok", g_sim.faults.short_v_pwr ? 0.15f : 12.010f, 12.000f, 0.250f, "V", 4);
  add_check("dio_loopback_ok", g_sim.faults.dio_damaged_ptc ? 0xFBu : 0xFFu, 255.0f, 0.5f, "mask", 5);
  add_check("awg_loopback_ok", 2.001f + NextNoiseUnit() * 0.005f, 2.000f, 0.050f, "Vpp", 6);
  add_check("dmm_10k_ok", g_sim.faults.dmm_overvoltage ? 0.0f : 10002.0f, 10000.0f, 50.0f, "Ohm", 7);

  // Simulated zero-wire GPIO Pull-Up / Pull-Down / Walking-1 & 0 / Tri-State BIST
  struct SimPinBank {
    GpioPinMode mode[8]{};
    uint8_t latched_float = 0;
    uint8_t stuck_low_mask = 0;
  };
  auto run_sim_bank = [](uint8_t num_pins, uint8_t stuck_low) -> GpioBistResult {
    SimPinBank bank{};
    bank.stuck_low_mask = stuck_low;
    for (uint8_t i = 0; i < 8u; ++i) bank.mode[i] = GpioPinMode::kInputFloating;
    GpioBankOps ops{};
    ops.ctx = &bank;
    ops.set_mode = [](void* ctx, uint8_t pin, GpioPinMode m) {
      auto* b = static_cast<SimPinBank*>(ctx);
      if (pin >= 8u) return;
      if (m == GpioPinMode::kOutputHigh) {
        b->latched_float |= static_cast<uint8_t>(1u << pin);
      } else if (m == GpioPinMode::kOutputLow) {
        b->latched_float &= static_cast<uint8_t>(~(1u << pin));
      }
      b->mode[pin] = m;
    };
    ops.read_all = [](void* ctx) -> uint16_t {
      auto* b = static_cast<SimPinBank*>(ctx);
      uint16_t v = 0u;
      for (uint8_t i = 0; i < 8u; ++i) {
        if ((b->stuck_low_mask >> i) & 1u) continue;
        bool hi = false;
        switch (b->mode[i]) {
          case GpioPinMode::kOutputHigh:
          case GpioPinMode::kInputPullUp:
            hi = true;
            break;
          case GpioPinMode::kOutputLow:
          case GpioPinMode::kInputPullDown:
            hi = false;
            break;
          case GpioPinMode::kInputFloating:
            hi = ((b->latched_float >> i) & 1u) != 0u;
            break;
        }
        if (hi) v |= static_cast<uint16_t>(1u << i);
      }
      return v;
    };
    return RunGpioPinBankBist(ops, num_pins);
  };

  auto count_bits = [](uint16_t m) -> uint8_t {
    uint8_t n = 0;
    while (m) {
      n += static_cast<uint8_t>(m & 1u);
      m >>= 1u;
    }
    return n;
  };
  const GpioBistResult dio_b = run_sim_bank(8u, g_sim.faults.dio_damaged_ptc ? 0x04u : 0x00u);
  const uint16_t good_mask =
      static_cast<uint16_t>(0xFFu & ~(dio_b.stuck_low_mask | dio_b.stuck_high_mask));
  add_check("dio_pupd_ok", static_cast<float>(good_mask), 255.0f, 0.5f, "mask", 8);

  const uint8_t dio_bad =
      count_bits(static_cast<uint16_t>(dio_b.bridge_mask | dio_b.tristate_fail_mask));
  add_check("dio_walking_bridge_ok",
            static_cast<float>(8u - std::min<uint8_t>(dio_bad, 8u)), 8.0f, 0.5f, "pins", 9);

  const GpioBistResult ext_b = run_sim_bank(4u, 0x00u);
  add_check("ext_probe_pins_ok", ext_b.all_ok() ? 4.0f : 0.0f, 4.0f, 0.5f, "pins", 10);

  report->all_passed = (report->pass_bitmask == 0x7FFu);
  report->duration_ms = static_cast<uint32_t>(k_uptime_get_32()) - start_ms + 12u;
  k_mutex_unlock(&g_sim_lock);
}

void RunSelfCalibration(nearlybench_v1_CalibrationData* cal) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  g_sim.cal.valid = true;
  g_sim.cal.timestamp_ms = static_cast<uint32_t>(k_uptime_get_32());
  g_sim.cal.ch1_offset_v = NextNoiseUnit() * 0.001f;
  g_sim.cal.ch1_gain_corr = 1.0002f;
  g_sim.cal.ch2_offset_v = NextNoiseUnit() * 0.001f;
  g_sim.cal.ch2_gain_corr = 0.9998f;
  g_sim.cal.awg1_offset_v = 0.0005f;
  g_sim.cal.awg1_gain_corr = 1.0001f;
  g_sim.cal.awg2_offset_v = -0.0004f;
  g_sim.cal.awg2_gain_corr = 0.9999f;
  g_sim.cal.dmm_v_gain_corr = 1.0000f;
  g_sim.cal.dmm_ohm_ref_corr = 0.9998f;
  g_sim.cal.v_plus_gain_corr = 1.0003f;
  g_sim.cal.v_minus_gain_corr = 0.9997f;
  g_sim.cal.v_pwr_gain_corr = 1.0005f;
  g_sim.cal.crc32 = ComputeCalCrc(g_sim.cal);
  *cal = g_sim.cal;
  k_mutex_unlock(&g_sim_lock);
}

void GetCalibration(nearlybench_v1_CalibrationData* cal) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  *cal = g_sim.cal;
  k_mutex_unlock(&g_sim_lock);
}

// ---- Virtual CMSIS-DAP v2 Target Probe (QEMU / native_sim) ----

namespace {

struct SimDapState {
  bool enabled = false;
  bool connected = false;
  uint32_t swd_clock_hz = 1000000;
  nearlybench_v1_VrefLevel vref = nearlybench_v1_VrefLevel_VREF_3V3;
  bool target_uart_bridge = true;
  bool halted = false;
  bool in_reset = false;
  uint32_t last_flash_bytes = 0;
  uint32_t last_flash_crc32 = 0;
  char status_message[64] = "CMSIS-DAP idle (DIO0-7 in Logic/Bus Pirate mode)";
};

SimDapState g_sim_dap;

void PopulateDapInfoLocked(nearlybench_v1_DapTargetInfo* out) {
  *out = nearlybench_v1_DapTargetInfo_init_zero;
  out->enabled = g_sim_dap.enabled;
  out->connected = g_sim_dap.connected;
  out->swd_clock_hz = g_sim_dap.swd_clock_hz;
  out->vref = g_sim_dap.vref;
  out->target_uart_bridge = g_sim_dap.target_uart_bridge;
  out->halted = g_sim_dap.halted;
  out->in_reset = g_sim_dap.in_reset;
  out->last_flash_bytes = g_sim_dap.last_flash_bytes;
  out->last_flash_crc32 = g_sim_dap.last_flash_crc32;
  if (g_sim_dap.connected) {
    out->dpidr = 0x2BA01477u;  // Standard ARM Cortex-M4 SW-DP IDCODE
    std::strncpy(out->target_name, "STM32G431CB (Virtual Cortex-M4)",
                 sizeof(out->target_name) - 1);
    out->flash_size_kb = 128;
    out->sram_size_kb = 32;
  }
  std::strncpy(out->status_message, g_sim_dap.status_message,
               sizeof(out->status_message) - 1);
}

}  // namespace

void DapConfigure(const nearlybench_v1_DapConfig& cfg,
                  nearlybench_v1_DapTargetInfo* info) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  g_sim_dap.enabled = cfg.enabled;
  g_sim_dap.swd_clock_hz =
      std::clamp(cfg.swd_clock_hz ? cfg.swd_clock_hz : 1000000u, 100000u, 10000000u);
  g_sim_dap.vref = cfg.vref;
  g_sim_dap.target_uart_bridge = cfg.target_uart_bridge;
  g_sim.dio_cfg.vref = cfg.vref;
  if (!cfg.enabled) {
    g_sim_dap.connected = false;
    g_sim_dap.halted = false;
    g_sim_dap.in_reset = false;
    std::strncpy(g_sim_dap.status_message,
                 "CMSIS-DAP disabled (DIO0-7 returned to Logic/BP)",
                 sizeof(g_sim_dap.status_message) - 1);
  } else if (g_sim.faults.dio_damaged_ptc) {
    g_sim_dap.connected = false;
    std::strncpy(g_sim_dap.status_message,
                 "SWD fault: open DIO PTC polyfuse detected",
                 sizeof(g_sim_dap.status_message) - 1);
  } else {
    g_sim_dap.connected = true;
    std::strncpy(g_sim_dap.status_message,
                 "CMSIS-DAP v2 active (SWD connected @ virtual target)",
                 sizeof(g_sim_dap.status_message) - 1);
  }
  PopulateDapInfoLocked(info);
  k_mutex_unlock(&g_sim_lock);
}

void DapProbeTarget(nearlybench_v1_DapTargetInfo* info) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  if (!g_sim_dap.enabled) {
    g_sim_dap.connected = false;
    std::strncpy(g_sim_dap.status_message,
                 "Enable CMSIS-DAP mode before probing SWD target",
                 sizeof(g_sim_dap.status_message) - 1);
  } else if (g_sim.faults.dio_damaged_ptc) {
    g_sim_dap.connected = false;
    std::strncpy(g_sim_dap.status_message,
                 "SWD no ACK: DIO PTC polyfuse fault",
                 sizeof(g_sim_dap.status_message) - 1);
  } else {
    g_sim_dap.connected = true;
    std::strncpy(g_sim_dap.status_message,
                 "SWD DPIDR 0x2BA01477 detected (Cortex-M4)",
                 sizeof(g_sim_dap.status_message) - 1);
  }
  PopulateDapInfoLocked(info);
  k_mutex_unlock(&g_sim_lock);
}

void DapResetTarget(const nearlybench_v1_DapResetRequest& req,
                    nearlybench_v1_DapTargetInfo* info) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  if (!g_sim_dap.enabled || !g_sim_dap.connected) {
    std::strncpy(g_sim_dap.status_message,
                 "Target not connected; probe first",
                 sizeof(g_sim_dap.status_message) - 1);
  } else {
    g_sim_dap.in_reset = req.hold_in_reset;
    g_sim_dap.halted = !req.hold_in_reset && req.halt_after_reset;
    if (req.hold_in_reset) {
      std::strncpy(g_sim_dap.status_message, "Target held in nRESET",
                   sizeof(g_sim_dap.status_message) - 1);
    } else if (req.halt_after_reset) {
      std::strncpy(g_sim_dap.status_message, "Target reset & halted at vector",
                   sizeof(g_sim_dap.status_message) - 1);
    } else {
      std::strncpy(g_sim_dap.status_message, "Target reset & running",
                   sizeof(g_sim_dap.status_message) - 1);
    }
  }
  PopulateDapInfoLocked(info);
  k_mutex_unlock(&g_sim_lock);
}

void DapFlashChunk(const nearlybench_v1_DapFlashRequest& req,
                   nearlybench_v1_DapFlashResponse* resp) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  *resp = nearlybench_v1_DapFlashResponse_init_zero;
  if (!g_sim_dap.enabled || !g_sim_dap.connected) {
    resp->ok = false;
    std::strncpy(resp->message, "CMSIS-DAP not connected to target",
                 sizeof(resp->message) - 1);
  } else if (req.data.size == 0) {
    resp->ok = false;
    std::strncpy(resp->message, "Empty flash chunk", sizeof(resp->message) - 1);
  } else {
    uint32_t crc = crc32_ieee(req.data.bytes, req.data.size);
    g_sim_dap.last_flash_bytes = req.data.size;
    g_sim_dap.last_flash_crc32 = crc;
    resp->ok = true;
    resp->bytes_written = req.data.size;
    resp->crc32 = crc;
    std::strncpy(resp->message,
                 req.verify ? "Programmed & CRC-32 verified" : "Programmed",
                 sizeof(resp->message) - 1);
  }
  k_mutex_unlock(&g_sim_lock);
}

void DapGetStatus(nearlybench_v1_DapTargetInfo* info) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  PopulateDapInfoLocked(info);
  k_mutex_unlock(&g_sim_lock);
}

namespace {

constexpr uint32_t kSimSlotSizeKb = 960;
constexpr uint32_t kSimQspiSizeKb = 8192;

struct SimFirmwareState {
  char active_version[32] = "0.1.0-sim";
  char staged_version[32] = "";
  nearlybench_v1_FirmwareUpdateState state =
      nearlybench_v1_FirmwareUpdateState_FW_STATE_CONFIRMED;
  bool image_confirmed = true;
  bool msc_mode_active = false;
  uint32_t expected_bytes = 0;
  uint32_t expected_crc32 = 0;
  uint32_t bytes_staged = 0;
  uint32_t running_crc32 = 0;
  nearlybench_v1_FirmwareStagingTarget target =
      nearlybench_v1_FirmwareStagingTarget_STAGING_INTERNAL_SLOT1;
  char status_message[96] = "MCUboot Bank 0/1 ready (8 MB W25Q64 QSPI available)";
};

SimFirmwareState g_sim_fw;

void PopulateFwInfoLocked(nearlybench_v1_FirmwareInfo* info) {
  *info = nearlybench_v1_FirmwareInfo_init_zero;
  std::strncpy(info->active_version, g_sim_fw.active_version,
               sizeof(info->active_version) - 1);
  std::strncpy(info->staged_version, g_sim_fw.staged_version,
               sizeof(info->staged_version) - 1);
  info->state = g_sim_fw.state;
  info->image_confirmed = g_sim_fw.image_confirmed;
  info->mcuboot_enabled = true;
  info->qspi_present = true;
  info->qspi_size_kb = kSimQspiSizeKb;
  info->slot_size_kb = kSimSlotSizeKb;
  info->bytes_staged = g_sim_fw.bytes_staged;
  info->expected_bytes = g_sim_fw.expected_bytes;
  info->staged_crc32 = g_sim_fw.running_crc32;
  info->msc_mode_active = g_sim_fw.msc_mode_active;
  std::strncpy(info->status_message, g_sim_fw.status_message,
               sizeof(info->status_message) - 1);
}

}  // namespace

void FwGetInfo(nearlybench_v1_FirmwareInfo* info) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  PopulateFwInfoLocked(info);
  k_mutex_unlock(&g_sim_lock);
}

void FwBeginUpdate(const nearlybench_v1_FirmwareBeginRequest& req,
                   nearlybench_v1_FirmwareOperationStatus* status) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  *status = nearlybench_v1_FirmwareOperationStatus_init_zero;
  const uint32_t max_bytes =
      (req.target == nearlybench_v1_FirmwareStagingTarget_STAGING_QSPI_EXT)
          ? (4096u * 1024u)
          : (kSimSlotSizeKb * 1024u);
  if (req.total_bytes == 0 || req.total_bytes > max_bytes) {
    status->ok = false;
    status->state = nearlybench_v1_FirmwareUpdateState_FW_STATE_ERROR;
    std::strncpy(status->message, "Invalid image size for staging partition",
                 sizeof(status->message) - 1);
    k_mutex_unlock(&g_sim_lock);
    return;
  }
  g_sim_fw.msc_mode_active = false;
  g_sim_fw.target = req.target;
  g_sim_fw.expected_bytes = req.total_bytes;
  g_sim_fw.expected_crc32 = req.expected_crc32;
  g_sim_fw.bytes_staged = 0;
  g_sim_fw.running_crc32 = 0;
  std::memset(g_sim_fw.staged_version, 0, sizeof(g_sim_fw.staged_version));
  std::strncpy(g_sim_fw.staged_version,
               req.target_version[0] ? req.target_version : "0.2.0-ota",
               sizeof(g_sim_fw.staged_version) - 1);
  g_sim_fw.state = nearlybench_v1_FirmwareUpdateState_FW_STATE_RECEIVING;
  std::strncpy(g_sim_fw.status_message,
               (req.target == nearlybench_v1_FirmwareStagingTarget_STAGING_QSPI_EXT)
                   ? "Staging OTA image to 8 MB W25Q64 QSPI"
                   : "Staging OTA image to Bank 1 slot1_partition (RWW)",
               sizeof(g_sim_fw.status_message) - 1);
  status->ok = true;
  status->state = g_sim_fw.state;
  status->bytes_staged = 0;
  status->running_crc32 = 0;
  std::strncpy(status->message, g_sim_fw.status_message, sizeof(status->message) - 1);
  k_mutex_unlock(&g_sim_lock);
}

void FwWriteChunk(const nearlybench_v1_FirmwareChunkRequest& req,
                  nearlybench_v1_FirmwareOperationStatus* status) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  *status = nearlybench_v1_FirmwareOperationStatus_init_zero;
  if (g_sim_fw.state != nearlybench_v1_FirmwareUpdateState_FW_STATE_RECEIVING) {
    status->ok = false;
    status->state = g_sim_fw.state;
    std::strncpy(status->message, "Call BeginUpdate before WriteChunk",
                 sizeof(status->message) - 1);
  } else if (req.offset != g_sim_fw.bytes_staged) {
    status->ok = false;
    status->state = g_sim_fw.state;
    status->bytes_staged = g_sim_fw.bytes_staged;
    std::strncpy(status->message, "Out-of-order chunk offset",
                 sizeof(status->message) - 1);
  } else if (req.data.size == 0 ||
             g_sim_fw.bytes_staged + req.data.size > g_sim_fw.expected_bytes) {
    status->ok = false;
    status->state = g_sim_fw.state;
    status->bytes_staged = g_sim_fw.bytes_staged;
    std::strncpy(status->message, "Chunk exceeds expected image length",
                 sizeof(status->message) - 1);
  } else {
    g_sim_fw.running_crc32 =
        crc32_ieee_update(g_sim_fw.running_crc32, req.data.bytes, req.data.size);
    g_sim_fw.bytes_staged += req.data.size;
    status->ok = true;
    status->state = g_sim_fw.state;
    status->bytes_staged = g_sim_fw.bytes_staged;
    status->running_crc32 = g_sim_fw.running_crc32;
    std::strncpy(status->message, "Chunk written", sizeof(status->message) - 1);
  }
  k_mutex_unlock(&g_sim_lock);
}

void FwFinalizeAndReboot(const nearlybench_v1_FirmwareFinalizeRequest& req,
                         nearlybench_v1_FirmwareOperationStatus* status) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  *status = nearlybench_v1_FirmwareOperationStatus_init_zero;
  if (g_sim_fw.state != nearlybench_v1_FirmwareUpdateState_FW_STATE_RECEIVING ||
      g_sim_fw.bytes_staged != g_sim_fw.expected_bytes ||
      g_sim_fw.expected_bytes == 0) {
    status->ok = false;
    status->state = nearlybench_v1_FirmwareUpdateState_FW_STATE_ERROR;
    status->bytes_staged = g_sim_fw.bytes_staged;
    std::strncpy(status->message, "Incomplete firmware image",
                 sizeof(status->message) - 1);
  } else if (g_sim_fw.expected_crc32 != 0 &&
             g_sim_fw.running_crc32 != g_sim_fw.expected_crc32) {
    g_sim_fw.state = nearlybench_v1_FirmwareUpdateState_FW_STATE_ERROR;
    status->ok = false;
    status->state = g_sim_fw.state;
    status->bytes_staged = g_sim_fw.bytes_staged;
    status->running_crc32 = g_sim_fw.running_crc32;
    std::strncpy(status->message, "CRC-32 mismatch; MCUboot swap aborted",
                 sizeof(status->message) - 1);
  } else {
    if (req.reboot_immediately) {
      std::strncpy(g_sim_fw.active_version, g_sim_fw.staged_version,
                   sizeof(g_sim_fw.active_version) - 1);
      g_sim_fw.image_confirmed = !req.test_upgrade;
      g_sim_fw.state =
          req.test_upgrade
              ? nearlybench_v1_FirmwareUpdateState_FW_STATE_TEST_BOOT_UNCONFIRMED
              : nearlybench_v1_FirmwareUpdateState_FW_STATE_CONFIRMED;
      std::strncpy(g_sim_fw.status_message,
                   req.test_upgrade
                       ? "Simulated MCUboot test swap booted (call ConfirmImage to keep)"
                       : "Simulated MCUboot permanent swap complete",
                   sizeof(g_sim_fw.status_message) - 1);
    } else {
      g_sim_fw.state =
          nearlybench_v1_FirmwareUpdateState_FW_STATE_STAGED_PENDING_REBOOT;
      std::strncpy(g_sim_fw.status_message,
                   "Image CRC-32 verified & marked for MCUboot swap on next reset",
                   sizeof(g_sim_fw.status_message) - 1);
    }
    status->ok = true;
    status->state = g_sim_fw.state;
    status->bytes_staged = g_sim_fw.bytes_staged;
    status->running_crc32 = g_sim_fw.running_crc32;
    std::strncpy(status->message, g_sim_fw.status_message, sizeof(status->message) - 1);
  }
  k_mutex_unlock(&g_sim_lock);
}

void FwConfirmImage(nearlybench_v1_FirmwareOperationStatus* status) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  *status = nearlybench_v1_FirmwareOperationStatus_init_zero;
  g_sim_fw.image_confirmed = true;
  g_sim_fw.state = nearlybench_v1_FirmwareUpdateState_FW_STATE_CONFIRMED;
  std::strncpy(g_sim_fw.status_message,
               "Active MCUboot image confirmed (rollback disarmed)",
               sizeof(g_sim_fw.status_message) - 1);
  status->ok = true;
  status->state = g_sim_fw.state;
  status->bytes_staged = g_sim_fw.bytes_staged;
  status->running_crc32 = g_sim_fw.running_crc32;
  std::strncpy(status->message, g_sim_fw.status_message, sizeof(status->message) - 1);
  k_mutex_unlock(&g_sim_lock);
}

void FwEnterMassStorageMode(const nearlybench_v1_FirmwareMscRequest& req,
                            nearlybench_v1_FirmwareOperationStatus* status) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  *status = nearlybench_v1_FirmwareOperationStatus_init_zero;
  g_sim_fw.msc_mode_active = req.enable;
  if (req.enable) {
    g_sim_fw.state = nearlybench_v1_FirmwareUpdateState_FW_STATE_MSC_MODE_ACTIVE;
    std::strncpy(
        g_sim_fw.status_message,
        req.mount_readonly
            ? "USB MSC active (read-only 8 MB W25Q64 QSPI drive NEARLYBENCH)"
            : "USB MSC active (drop signed firmware onto 8 MB W25Q64 drive NEARLYBENCH)",
        sizeof(g_sim_fw.status_message) - 1);
  } else {
    g_sim_fw.state =
        g_sim_fw.image_confirmed
            ? nearlybench_v1_FirmwareUpdateState_FW_STATE_CONFIRMED
            : nearlybench_v1_FirmwareUpdateState_FW_STATE_TEST_BOOT_UNCONFIRMED;
    std::strncpy(g_sim_fw.status_message,
                 "Exited USB MSC mode; composite instrument interfaces active",
                 sizeof(g_sim_fw.status_message) - 1);
  }
  status->ok = true;
  status->state = g_sim_fw.state;
  status->bytes_staged = g_sim_fw.bytes_staged;
  status->running_crc32 = g_sim_fw.running_crc32;
  std::strncpy(status->message, g_sim_fw.status_message, sizeof(status->message) - 1);
  k_mutex_unlock(&g_sim_lock);
}

bool SimConfigureBench(const nearlybench_sim_v1_SimBenchConfig& cfg,
                       nearlybench_sim_v1_SimBenchState* state) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  g_sim.bench = cfg;
  if (g_sim.bench.r_ohms <= 0.0f) g_sim.bench.r_ohms = 1000.0f;
  if (g_sim.bench.c_farads <= 0.0f) g_sim.bench.c_farads = 100e-9f;
  if (g_sim.bench.l_henries <= 0.0f) g_sim.bench.l_henries = 10e-3f;
  if (g_sim.bench.usb_pd_wattage_w == 0) g_sim.bench.usb_pd_wattage_w = 45;
  if (g_sim.bench.dmm_external_ohms <= 0.0f) g_sim.bench.dmm_external_ohms = 4700.0f;
  if (g_sim.bench.morse_text[0] == '\0') {
    std::strncpy(g_sim.bench.morse_text, "CQ NEARLYBENCH",
                 sizeof(g_sim.bench.morse_text) - 1);
  }
  *state = nearlybench_sim_v1_SimBenchState_init_zero;
  state->has_config = true;
  state->config = g_sim.bench;
  state->has_faults = true;
  state->faults = g_sim.faults;
  state->sim_ticks = g_sim.sim_ticks;
  k_mutex_unlock(&g_sim_lock);
  return true;
}

bool SimInjectFault(const nearlybench_sim_v1_FaultInjection& faults,
                    nearlybench_sim_v1_SimBenchState* state) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  g_sim.faults = faults;
  *state = nearlybench_sim_v1_SimBenchState_init_zero;
  state->has_config = true;
  state->config = g_sim.bench;
  state->has_faults = true;
  state->faults = g_sim.faults;
  state->sim_ticks = g_sim.sim_ticks;
  k_mutex_unlock(&g_sim_lock);
  return true;
}

bool SimGetState(nearlybench_sim_v1_SimBenchState* state) {
  k_mutex_lock(&g_sim_lock, K_FOREVER);
  *state = nearlybench_sim_v1_SimBenchState_init_zero;
  state->has_config = true;
  state->config = g_sim.bench;
  state->has_faults = true;
  state->faults = g_sim.faults;
  state->sim_ticks = g_sim.sim_ticks;
  k_mutex_unlock(&g_sim_lock);
  return true;
}

}  // namespace nearlybench::hal
