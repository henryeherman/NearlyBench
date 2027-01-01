// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Shared zero-allocation oscilloscope trigger engine used by QEMU simulator,
// WCH CH32H417 silicon, and NXP MCX N947 HALs.
//
// Implements:
//   - TriggerMode: AUTO (free-run fallback), NORMAL (hold on miss), SINGLE (one-shot latch)
//   - TriggerEdge: RISING, FALLING, EITHER with Schmitt hysteresis noise rejection
//   - Pre-trigger window alignment (default 25% of record length)
//   - Holdoff quiet-interval filtering (locks to burst start on PWM / Morse packets)

#pragma once

#include <cstdint>

#include "lab_instrument.pb.h"

namespace nearlybench::hal {

struct TriggerResult {
  bool triggered = false;     // True if a genuine edge crossing satisfied trigger conditions
  bool emit_samples = true;   // False for NORMAL/SINGLE misses (host holds previous trace)
  uint32_t slice_start = 0;   // Start index inside raw capture buffer
  uint32_t trigger_index = 0; // Index inside output slice corresponding to t = 0
};

/// Returns the recommended raw capture length (samples) needed to search for a
/// trigger crossing with pre-trigger and holdoff headroom, clamped to `max_buf`.
uint32_t ComputeTriggerCaptureLength(uint32_t out_samples,
                                     uint32_t sample_rate_hz,
                                     const nearlybench_v1_TriggerSettings& cfg,
                                     uint32_t max_buf);

/// Evaluates Schmitt-hysteresis trigger detection over `raw_src[0..raw_len)` and
/// applies `AUTO` / `NORMAL` / `SINGLE` semantics.
///
/// `single_armed` is consulted and cleared on a successful `TRIGGER_SINGLE` lock;
/// callers should set `*single_armed = true` whenever `ScopeConfigure` selects
/// `TRIGGER_SINGLE`.
TriggerResult EvaluateScopeTrigger(const float* raw_src,
                                   uint32_t raw_len,
                                   uint32_t out_samples,
                                   uint32_t sample_rate_hz,
                                   const nearlybench_v1_TriggerSettings& cfg,
                                   bool* single_armed);

}  // namespace nearlybench::hal
