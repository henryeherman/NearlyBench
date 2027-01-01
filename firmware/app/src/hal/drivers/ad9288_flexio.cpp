// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

#include "hal/drivers/ad9288_flexio.h"

#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>

#include <algorithm>
#include <cmath>
#include <cstring>

// NXP MCUX SDK FlexIO0 driver (enabled by CONFIG_MCUX_FLEXIO=y)
#if IS_ENABLED(CONFIG_MCUX_FLEXIO)
#include <fsl_flexio.h>
#endif

LOG_MODULE_REGISTER(nb_ad9288_flexio, LOG_LEVEL_INF);

namespace nearlybench::drivers {

namespace {

void ComputeChannelStats(const int8_t* raw, size_t n, float v_per_lsb,
                         float offset_v, uint32_t sample_rate_hz,
                         nearlybench_v1_ChannelStats* stats) {
  if (n == 0) return;
  float vmin = static_cast<float>(raw[0]) * v_per_lsb + offset_v;
  float vmax = vmin;
  double sum = 0.0;
  double sum_sq = 0.0;
  for (size_t i = 0; i < n; ++i) {
    float v = static_cast<float>(raw[i]) * v_per_lsb + offset_v;
    vmin = std::min(vmin, v);
    vmax = std::max(vmax, v);
    sum += static_cast<double>(v);
    sum_sq += static_cast<double>(v) * static_cast<double>(v);
  }
  float mean = static_cast<float>(sum / static_cast<double>(n));
  float rms = static_cast<float>(std::sqrt(sum_sq / static_cast<double>(n)));

  // Zero/mean-crossing frequency estimate
  size_t crossings = 0, first_c = 0, last_c = 0;
  float hyst = (vmax - vmin) * 0.05f;
  bool below = (static_cast<float>(raw[0]) * v_per_lsb + offset_v) < (mean - hyst);
  for (size_t i = 1; i < n; ++i) {
    float v = static_cast<float>(raw[i]) * v_per_lsb + offset_v;
    if (below && v >= (mean + hyst)) {
      if (crossings == 0) first_c = i;
      last_c = i;
      ++crossings;
      below = false;
    } else if (!below && v < (mean - hyst)) {
      below = true;
    }
  }
  float freq_hz = 0.0f;
  if (crossings >= 2 && last_c > first_c) {
    double periods = static_cast<double>(crossings - 1);
    double dt = static_cast<double>(last_c - first_c) /
                static_cast<double>(std::max(sample_rate_hz, 1u));
    freq_hz = static_cast<float>(periods / dt);
  }

  stats->vmin_v = vmin;
  stats->vmax_v = vmax;
  stats->vpp_v = vmax - vmin;
  stats->vmean_v = mean;
  stats->vrms_v = rms;
  stats->freq_hz = freq_hz;
}

}  // namespace

bool Ad9288FlexIoCapture::Init() {
  cfg_.sample_rate_hz = 1000000;
  cfg_.record_length = 256;
  cfg_.mode = nearlybench_v1_AcquisitionMode_ACQ_MODE_BURST;
  cfg_.has_ch1 = true;
  cfg_.ch1.enabled = true;
  cfg_.ch1.vertical_scale_v_per_div = 1.0f;
  cfg_.has_ch2 = true;
  cfg_.ch2.enabled = true;
  cfg_.ch2.vertical_scale_v_per_div = 1.0f;

#if IS_ENABLED(CONFIG_MCUX_FLEXIO)
  // Verify FlexIO0 peripheral base exists in MCX N947 CMSIS map
  flexio_config_t flex_cfg;
  FLEXIO_GetDefaultConfig(&flex_cfg);
  flex_cfg.enableFlexio = true;
  flex_cfg.enableInDoze = false;
  flex_cfg.enableInDebug = true;
  FLEXIO_Init(FLEXIO0, &flex_cfg);

  // Configure Shifter 0 in 16-bit parallel receive mode (P2_0..P2_15 -> SHIFTBUF[0])
  // Hardware bring-up note: SmartDMA firmware image (`SMARTDMA_InitWithoutFirmware` /
  // `SMARTDMA_Boot`) will be loaded on FRDM-MCXN947 once the AD9288 breakout is wired.
  flexio_shifter_config_t sh_cfg{};
  sh_cfg.timerSelect = 0;
  sh_cfg.timerPolarity = kFLEXIO_ShifterTimerPolarityOnPositive;
  sh_cfg.pinConfig = kFLEXIO_PinConfigOutputDisabled;
  sh_cfg.pinSelect = 0;  // FLEXIO0_D0..D15
  sh_cfg.pinPolarity = kFLEXIO_PinActiveHigh;
  sh_cfg.shifterMode = kFLEXIO_ShifterModeReceive;
  sh_cfg.parallelWidth = 15;  // 16-bit parallel bus (width - 1)
  sh_cfg.inputSource = kFLEXIO_ShifterInputFromPin;
  sh_cfg.shifterStop = kFLEXIO_ShifterStopBitDisable;
  sh_cfg.shifterStart = kFLEXIO_ShifterStartBitDisabledLoadDataOnEnable;
  FLEXIO_SetShifterConfig(FLEXIO0, 0, &sh_cfg);

  hw_ready_ = true;
  LOG_INF("AD9288 FlexIO0 16-bit parallel capture initialized (burst=%u samples, base=%p)",
          static_cast<unsigned>(kBurstDepth), static_cast<void*>(FLEXIO0));
#else
  hw_ready_ = true;
  for (size_t i = 0; i < kBurstDepth; ++i) {
    burst_sram_[i] = 0x8080u;  // Midscale 0V offset-binary
  }
  LOG_INF("AD9288 virtual capture initialized (no FlexIO0 silicon)");
#endif
  return true;
}

void Ad9288FlexIoCapture::Configure(const nearlybench_v1_ScopeConfig& cfg,
                                    nearlybench_v1_ScopeStatus* status) {
  *status = nearlybench_v1_ScopeStatus_init_zero;
  uint32_t max_rate =
      (cfg.mode == nearlybench_v1_AcquisitionMode_ACQ_MODE_STREAM)
          ? kMaxStreamRateHz
          : kMaxBurstRateHz;
  cfg_ = cfg;
  cfg_.sample_rate_hz =
      std::clamp(cfg.sample_rate_hz ? cfg.sample_rate_hz : 1000000u, 100u, max_rate);
  cfg_.record_length = std::clamp(cfg.record_length ? cfg.record_length : 256u, 16u, 512u);

  status->ok = hw_ready_;
  status->actual_sample_rate_hz = cfg_.sample_rate_hz;
  status->actual_record_length = cfg_.record_length;
  status->mode = cfg_.mode;
  status->internal_loopback = cfg_.internal_loopback;
  std::strncpy(status->message,
               hw_ready_ ? "FlexIO0 configured" : "FlexIO0 not ready",
               sizeof(status->message) - 1);
}

void Ad9288FlexIoCapture::CaptureFrame(const nearlybench_v1_CaptureRequest& req,
                                       nearlybench_v1_ScopeFrame* frame) {
  *frame = nearlybench_v1_ScopeFrame_init_zero;
  const uint32_t n =
      std::clamp(req.num_samples ? req.num_samples : cfg_.record_length, 16u, 512u);
  const uint32_t mask = req.channel_mask ? (req.channel_mask & 0x3u) : 0x3u;

  // Polled bring-up snapshot from FLEXIO0 PIN register (replaced by SmartDMA burst
  // trigger into `burst_sram_` once AD9288 pixel clock & SmartDMA routine are loaded)
#if IS_ENABLED(CONFIG_MCUX_FLEXIO)
  if (hw_ready_) {
    for (uint32_t i = 0; i < n; ++i) {
      burst_sram_[i] = static_cast<uint16_t>(FLEXIO0->PIN & 0xFFFFu);
    }
  }
#endif

  frame->frame_id = ++frame_counter_;
  frame->timestamp_ms = static_cast<uint32_t>(k_uptime_get_32());
  frame->sample_rate_hz = cfg_.sample_rate_hz;
  frame->channel_mask = mask;
  frame->internal_loopback = cfg_.internal_loopback;
  frame->triggered = true;

  const float ch1_div = cfg_.ch1.vertical_scale_v_per_div > 0.01f
                            ? cfg_.ch1.vertical_scale_v_per_div
                            : 1.0f;
  const float ch2_div = cfg_.ch2.vertical_scale_v_per_div > 0.01f
                            ? cfg_.ch2.vertical_scale_v_per_div
                            : 1.0f;
  frame->ch1_volts_per_lsb = (ch1_div * 4.0f) / 127.0f;
  frame->ch1_offset_v = cfg_.ch1.vertical_offset_v;
  frame->ch2_volts_per_lsb = (ch2_div * 4.0f) / 127.0f;
  frame->ch2_offset_v = cfg_.ch2.vertical_offset_v;

  // AD9288 offset binary (0..255, midscale 128) -> signed int8 (-128..+127)
  int8_t ch1_i8[512];
  int8_t ch2_i8[512];
  for (uint32_t i = 0; i < n; ++i) {
    ch1_i8[i] = static_cast<int8_t>(static_cast<int>(burst_sram_[i] & 0xFFu) - 128);
    ch2_i8[i] =
        static_cast<int8_t>(static_cast<int>((burst_sram_[i] >> 8) & 0xFFu) - 128);
  }

  if (mask & 0x1u) {
    frame->ch1_samples.size = static_cast<pb_size_t>(n);
    std::memcpy(frame->ch1_samples.bytes, ch1_i8, n);
    frame->has_ch1_stats = true;
    ComputeChannelStats(ch1_i8, n, frame->ch1_volts_per_lsb, frame->ch1_offset_v,
                        frame->sample_rate_hz, &frame->ch1_stats);
  }
  if (mask & 0x2u) {
    frame->ch2_samples.size = static_cast<pb_size_t>(n);
    std::memcpy(frame->ch2_samples.bytes, ch2_i8, n);
    frame->has_ch2_stats = true;
    ComputeChannelStats(ch2_i8, n, frame->ch2_volts_per_lsb, frame->ch2_offset_v,
                        frame->sample_rate_hz, &frame->ch2_stats);
  }
}

}  // namespace nearlybench::drivers
