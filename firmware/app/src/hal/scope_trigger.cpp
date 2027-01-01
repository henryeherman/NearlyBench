// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

#include "hal/scope_trigger.h"

#include <algorithm>
#include <cmath>

namespace nearlybench::hal {

namespace {

constexpr float kDefaultPreTriggerPercent = 25.0f;
constexpr float kDefaultHysteresisVolts = 0.030f;

uint32_t ResolvePreTriggerSamples(uint32_t out_samples,
                                  const nearlybench_v1_TriggerSettings& cfg) {
  if (out_samples < 4u) return 0u;
  const float pct = (cfg.pre_trigger_percent > 0.0f)
                        ? std::clamp(cfg.pre_trigger_percent, 0.0f, 90.0f)
                        : kDefaultPreTriggerPercent;
  const uint32_t pre = static_cast<uint32_t>(
      std::lround(static_cast<double>(out_samples) * static_cast<double>(pct) / 100.0));
  return std::min(pre, out_samples - 2u);
}

uint32_t ResolveHoldoffSamples(uint32_t sample_rate_hz,
                               const nearlybench_v1_TriggerSettings& cfg) {
  if (cfg.holdoff_s <= 0.0f || sample_rate_hz == 0u) return 0u;
  const double raw = static_cast<double>(cfg.holdoff_s) * static_cast<double>(sample_rate_hz);
  if (raw <= 0.5) return 0u;
  if (raw > 16384.0) return 16384u;
  return static_cast<uint32_t>(std::lround(raw));
}

}  // namespace

uint32_t ComputeTriggerCaptureLength(uint32_t out_samples,
                                     uint32_t sample_rate_hz,
                                     const nearlybench_v1_TriggerSettings& cfg,
                                     uint32_t max_buf) {
  if (max_buf == 0u) return 0u;
  const uint32_t out = std::min(out_samples, max_buf);
  const uint32_t holdoff = ResolveHoldoffSamples(sample_rate_hz, cfg);
  // Capture at least 3x output length (or out + 512 + holdoff) so typical periodic
  // signals and burst packets always contain a full pre+post trigger window.
  const uint32_t desired = std::max(out * 3u, out + 512u + holdoff);
  return std::clamp(desired, out, max_buf);
}

TriggerResult EvaluateScopeTrigger(const float* raw_src,
                                   uint32_t raw_len,
                                   uint32_t out_samples,
                                   uint32_t sample_rate_hz,
                                   const nearlybench_v1_TriggerSettings& cfg,
                                   bool* single_armed) {
  TriggerResult res{};
  const auto mode = cfg.mode;

  // Disarmed SINGLE mode emits no new samples until re-armed via ScopeConfigure.
  if (mode == nearlybench_v1_TriggerMode_TRIGGER_SINGLE &&
      single_armed != nullptr && !(*single_armed)) {
    res.triggered = false;
    res.emit_samples = false;
    return res;
  }

  if (raw_src == nullptr || out_samples == 0u || raw_len < out_samples) {
    res.triggered = false;
    res.emit_samples = (mode == nearlybench_v1_TriggerMode_TRIGGER_AUTO);
    return res;
  }

  const uint32_t pre_samples = ResolvePreTriggerSamples(out_samples, cfg);
  const uint32_t post_samples = out_samples - pre_samples;
  const uint32_t max_trig_idx = (raw_len >= post_samples) ? (raw_len - post_samples) : 0u;

  const float level = cfg.level_v;
  const float hyst = (cfg.hysteresis_v > 0.0f)
                         ? std::clamp(cfg.hysteresis_v, 0.001f, 2.0f)
                         : kDefaultHysteresisVolts;
  const float arm_low = level - hyst;
  const float arm_high = level + hyst;
  const uint32_t holdoff = ResolveHoldoffSamples(sample_rate_hz, cfg);

  bool armed_rise = (raw_src[0] <= arm_low);
  bool armed_fall = (raw_src[0] >= arm_high);
  int64_t last_edge_idx = -1;
  bool found = false;
  uint32_t found_idx = 0u;

  for (uint32_t i = 1u; i <= max_trig_idx; ++i) {
    const float prev = raw_src[i - 1u];
    const float curr = raw_src[i];

    // Update Schmitt arming from the previous sample (so a clean jump from <=arm_low
    // directly to >=level on adjacent samples arms and fires on the exact crossing).
    if (prev <= arm_low) {
      armed_rise = true;
    }
    if (prev >= arm_high) {
      armed_fall = true;
    }

    const bool rising_cross = armed_rise && (prev < level) && (curr >= level);
    const bool falling_cross = armed_fall && (prev > level) && (curr <= level);

    bool edge_matched = false;
    switch (cfg.edge) {
      case nearlybench_v1_TriggerEdge_TRIGGER_RISING:
        edge_matched = rising_cross;
        break;
      case nearlybench_v1_TriggerEdge_TRIGGER_FALLING:
        edge_matched = falling_cross;
        break;
      case nearlybench_v1_TriggerEdge_TRIGGER_EITHER:
        edge_matched = rising_cross || falling_cross;
        break;
      default:
        edge_matched = rising_cross;
        break;
    }

    if (rising_cross) {
      armed_rise = false;
    }
    if (falling_cross) {
      armed_fall = false;
    }

    if (edge_matched) {
      const int64_t quiet_gap = (last_edge_idx < 0)
                                    ? static_cast<int64_t>(i)
                                    : (static_cast<int64_t>(i) - last_edge_idx);
      const bool holdoff_ok = (holdoff == 0u) ||
                              (quiet_gap >= static_cast<int64_t>(holdoff));
      last_edge_idx = static_cast<int64_t>(i);

      if (i >= pre_samples && holdoff_ok) {
        found = true;
        found_idx = i;
        break;
      }
    }

    // Also allow curr itself to arm for subsequent samples
    if (curr <= arm_low) {
      armed_rise = true;
    }
    if (curr >= arm_high) {
      armed_fall = true;
    }
  }

  if (found) {
    res.triggered = true;
    res.emit_samples = true;
    res.slice_start = found_idx - pre_samples;
    res.trigger_index = pre_samples;
    if (mode == nearlybench_v1_TriggerMode_TRIGGER_SINGLE && single_armed != nullptr) {
      *single_armed = false;
    }
    return res;
  }

  // No trigger crossing found within raw capture window
  res.triggered = false;
  res.slice_start = 0u;
  res.trigger_index = 0u;
  res.emit_samples = (mode == nearlybench_v1_TriggerMode_TRIGGER_AUTO);
  return res;
}

}  // namespace nearlybench::hal
