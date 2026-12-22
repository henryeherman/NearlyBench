// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// AD9288BSTZ-40 Dual 8-Bit 40 MSPS Parallel Capture Driver
// targeting NXP MCX N947 FlexIO0 (`P2_0..P2_15`) + SmartDMA + SRAM ring buffer.

#pragma once

#include <cstddef>
#include <cstdint>

#include "lab_instrument.pb.h"

namespace nearlybench::drivers {

class Ad9288FlexIoCapture {
 public:
  static constexpr size_t kBurstDepth = 4096;  // Dual 8-bit interleaved (8 KB SRAM)
  static constexpr uint32_t kMaxBurstRateHz = 40000000;
  static constexpr uint32_t kMaxStreamRateHz = 15000000;

  bool Init();
  void Configure(const nearlybench_v1_ScopeConfig& cfg,
                 nearlybench_v1_ScopeStatus* status);
  void CaptureFrame(const nearlybench_v1_CaptureRequest& req,
                    nearlybench_v1_ScopeFrame* frame);

 private:
  bool hw_ready_ = false;
  uint32_t frame_counter_ = 0;
  nearlybench_v1_ScopeConfig cfg_ = nearlybench_v1_ScopeConfig_init_zero;

  // Aligned SRAM burst capture buffer (interleaved [CH1_byte, CH2_byte] = 16-bit word)
  alignas(32) uint16_t burst_sram_[kBurstDepth] = {};
};

}  // namespace nearlybench::drivers
