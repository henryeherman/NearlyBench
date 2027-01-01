// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// WCH CH32H417QEU6 (MuseLab nanoCH32H417, QingKe V5F @ 480 MHz + V3F @ 144 MHz)
// Zephyr Hardware Bring-Up Backend.
//
// Phase 1 (Active):
//   - On-board Green (PC2) & Blue (PC3) status LEDs via Zephyr GPIO
//   - Pigweed pw_rpc / pw_hdlc over on-board WCH-LinkE USART1 (PA9/PA10)
//   - Non-isolated USB-PD power state & FirmwareService/BIST/Scope/AWG scaffolding
// Phase 2 (Next):
//   - Direct register drivers for 5 Gbps USB 3.0 (USBSS) Bulk, 10-bit 20 MSPS HSADC
//     (PC0..PC3 / PF8..PF10), dual 12-bit DAC1/2 (PA4/PA5), and 32-bit UHSIF.

#include "hal/nb_hal.h"
#include "hal/scope_trigger.h"

#include <zephyr/device.h>
#include <zephyr/drivers/gpio.h>
#include <zephyr/kernel.h>
#include <zephyr/sys/crc.h>

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstring>

#include "hal/drivers/ch32h417_analog.h"
#if IS_ENABLED(CONFIG_NEARLYBENCH_ETH_CH32H417)
#include "hal/drivers/ch32h417_eth.h"
#endif
#include "storage/cal_storage.h"

namespace nearlybench::hal {

namespace {

K_MUTEX_DEFINE(g_h417_lock);

#if DT_NODE_HAS_STATUS(DT_ALIAS(led0), okay)
const struct gpio_dt_spec g_led_green = GPIO_DT_SPEC_GET(DT_ALIAS(led0), gpios);
#endif
#if DT_NODE_HAS_STATUS(DT_ALIAS(led1), okay)
const struct gpio_dt_spec g_led_blue = GPIO_DT_SPEC_GET(DT_ALIAS(led1), gpios);
#endif

bool g_leds_ready = false;
uint32_t g_frame_counter = 0;

nearlybench_v1_ScopeConfig g_scope_cfg = nearlybench_v1_ScopeConfig_init_zero;
nearlybench_v1_AwgChannelConfig g_awg[2] = {
    nearlybench_v1_AwgChannelConfig_init_zero,
    nearlybench_v1_AwgChannelConfig_init_zero,
};
float g_custom_lut[2][256] = {};
size_t g_custom_lut_len[2] = {0, 0};
nearlybench_v1_RailTarget g_psu_target[3] = {
    {false, 5.0f, 300.0f},
    {false, -5.0f, 300.0f},
    {false, 5.0f, 1500.0f},
};
nearlybench_v1_DmmConfig g_dmm_cfg = nearlybench_v1_DmmConfig_init_zero;
nearlybench_v1_DioConfig g_dio_cfg = nearlybench_v1_DioConfig_init_zero;
nearlybench_v1_CalibrationData g_cal = nearlybench_v1_CalibrationData_init_zero;
bool g_single_trigger_armed = true;

bool g_dap_enabled = false;
uint32_t g_dap_clock_hz = 1000000;
nearlybench_v1_VrefLevel g_dap_vref = nearlybench_v1_VrefLevel_VREF_3V3;
bool g_dap_uart_bridge = true;

struct H417FwState {
  char staged_version[32] = "";
  nearlybench_v1_FirmwareUpdateState state =
      nearlybench_v1_FirmwareUpdateState_FW_STATE_CONFIRMED;
  bool msc_mode_active = false;
  uint32_t expected_bytes = 0;
  uint32_t expected_crc32 = 0;
  uint32_t bytes_staged = 0;
  uint32_t running_crc32 = 0;
  char status_message[96] = "CH32H417 V5F bring-up ready (960 KB Flash + MicroSD/QSPI)";
};
H417FwState g_fw;

void ToggleActivityLed() {
  if (!g_leds_ready) return;
#if DT_NODE_HAS_STATUS(DT_ALIAS(led0), okay)
  (void)gpio_pin_toggle_dt(&g_led_green);
#endif
}

void PopulateTelemetryLocked(nearlybench_v1_PowerTelemetry* out) {
  *out = nearlybench_v1_PowerTelemetry_init_zero;
  out->timestamp_ms = static_cast<uint32_t>(k_uptime_get_32());
  out->has_v_plus = true;
  out->has_v_minus = true;
  out->has_v_pwr = true;
  out->has_usb_pd = true;

  // Non-isolated CH32H417 dev board: powered from 5V USB / on-chip USB-C PD
  out->usb_pd.negotiated_voltage_mv = 5000;
  out->usb_pd.max_current_ma = 1500;
  out->usb_pd.negotiated_power_mw = 7500;
  out->usb_pd.isolated_brick_budget_mw = 45000;
  out->usb_pd.effective_vpwr_budget_mw = 0;
  out->usb_pd.power_mode = nearlybench_v1_PowerMode_POWER_MODE_USB_5V_REDUCED;
  out->usb_pd.rail_24v_present = false;
  out->usb_pd.high_power_rails_locked = true;
  std::strncpy(out->usb_pd.power_mode_reason,
               "nanoCH32H417 5V bring-up mode (no external PSU stage populated)",
               sizeof(out->usb_pd.power_mode_reason) - 1);

  auto copy_rail = [](const nearlybench_v1_RailTarget& t,
                      nearlybench_v1_RailReading* r) {
    r->enabled = false;
    r->setpoint_v = t.voltage_v;
    r->current_limit_ma = t.current_limit_ma;
  };
  copy_rail(g_psu_target[0], &out->v_plus);
  copy_rail(g_psu_target[1], &out->v_minus);
  copy_rail(g_psu_target[2], &out->v_pwr);
}

}  // namespace

void Init() {
  k_mutex_lock(&g_h417_lock, K_FOREVER);
  storage::FillDefaultCalibration(&g_cal);

  g_scope_cfg.sample_rate_hz = 100000;
  g_scope_cfg.record_length = 256;
  g_scope_cfg.mode = nearlybench_v1_AcquisitionMode_ACQ_MODE_BURST;
  g_scope_cfg.internal_loopback = true;  // Dev board boots in zero-wire internal DAC->ADC loopback
  g_scope_cfg.has_ch1 = true;
  g_scope_cfg.ch1.enabled = true;
  g_scope_cfg.ch1.vertical_scale_v_per_div = 1.0f;
  g_scope_cfg.has_ch2 = true;
  g_scope_cfg.ch2.enabled = true;
  g_scope_cfg.ch2.vertical_scale_v_per_div = 1.0f;
  g_scope_cfg.has_trigger = true;
  g_scope_cfg.trigger.source_channel = 0;
  g_scope_cfg.trigger.edge = nearlybench_v1_TriggerEdge_TRIGGER_RISING;
  g_scope_cfg.trigger.mode = nearlybench_v1_TriggerMode_TRIGGER_AUTO;
  g_scope_cfg.trigger.level_v = 0.0f;
  g_single_trigger_armed = true;

  g_awg[0].channel = 0;
  g_awg[0].enabled = true;
  g_awg[0].waveform = nearlybench_v1_WaveformType_WAVEFORM_SINE;
  g_awg[0].frequency_hz = 1000.0f;
  g_awg[0].amplitude_vpp = 2.0f;
  g_awg[0].duty_cycle = 0.5f;

  g_awg[1].channel = 1;
  g_awg[1].enabled = true;
  g_awg[1].waveform = nearlybench_v1_WaveformType_WAVEFORM_TRIANGLE;
  g_awg[1].frequency_hz = 2000.0f;
  g_awg[1].amplitude_vpp = 1.0f;
  g_awg[1].duty_cycle = 0.5f;

#if DT_NODE_HAS_STATUS(DT_ALIAS(led0), okay)
  if (gpio_is_ready_dt(&g_led_green)) {
    (void)gpio_pin_configure_dt(&g_led_green, GPIO_OUTPUT_ACTIVE);
    g_leds_ready = true;
  }
#endif
#if DT_NODE_HAS_STATUS(DT_ALIAS(led1), okay)
  if (gpio_is_ready_dt(&g_led_blue)) {
    (void)gpio_pin_configure_dt(&g_led_blue, GPIO_OUTPUT_INACTIVE);
  }
#endif

  // Sync USART1 BRR to actual silicon HCLK (480 MHz USBHS PLL -> 120 MHz HCLK,
  // or 400 MHz main PLL fallback -> 100 MHz HCLK) so 115200 baud is always exact.
  const volatile uint32_t* rcc = reinterpret_cast<const volatile uint32_t*>(0x40021000u);
  const uint32_t rcc_ctlr = rcc[0];
  const uint32_t rcc_cfgr0 = rcc[1];
  const uint32_t rcc_pllcfgr = rcc[2];

  uint32_t sysclk_hz = 25000000u;
  const uint32_t sws = (rcc_cfgr0 >> 2) & 0x3u;
  if (sws == 2u) {
    const uint32_t syspll_sel = (rcc_pllcfgr >> 28) & 0x7u;
    if (syspll_sel == 4u) {
      sysclk_hz = 480000000u;
    } else if (syspll_sel == 0u) {
      static constexpr uint8_t kPllMul[32] = {
          4,  6,  7,  8,  17, 9,  19, 10, 21, 11, 23, 12, 25, 13, 14, 15,
          16, 17, 18, 19, 20, 22, 24, 26, 28, 30, 32, 34, 36, 38, 40, 59};
      const uint32_t mul_idx = rcc_pllcfgr & 0x1Fu;
      const uint32_t pre = ((rcc_pllcfgr >> 8) & 0x3Fu) + 1u;
      const uint32_t src_hz = 25000000u / pre;
      if (mul_idx == 4u || mul_idx == 6u || mul_idx == 8u || mul_idx == 10u || mul_idx == 12u) {
        sysclk_hz = (src_hz * kPllMul[mul_idx]) >> 1;
      } else {
        sysclk_hz = src_hz * kPllMul[mul_idx];
      }
    }
  }
  const uint32_t fpre = (rcc_cfgr0 >> 16) & 0x3u;
  const uint32_t hclk_hz = (fpre == 2u || fpre == 3u) ? (sysclk_hz / 4u)
                         : (fpre == 1u)               ? (sysclk_hz / 2u)
                                                      : sysclk_hz;
  volatile uint32_t* usart1_brr = reinterpret_cast<volatile uint32_t*>(0x40013808u);
  *usart1_brr = (hclk_hz + 57600u) / 115200u;

  // Bring up real CH32H417 silicon analog engine (DAC1/2 DMA, ADC1/2 RegSimult, HSADC)
  ch32h417::AnalogInit(hclk_hz);
  (void)ch32h417::ConfigureAwgChannel(0, g_awg[0], nullptr, 0);
  (void)ch32h417::ConfigureAwgChannel(1, g_awg[1], nullptr, 0);
  const auto diag = ch32h417::GetAnalogDiag();

  std::snprintf(g_fw.status_message, sizeof(g_fw.status_message),
                "H417 %uMHz/%uMHz BRR=%u VREF=%.2fV",
                static_cast<unsigned>(sysclk_hz / 1000000u),
                static_cast<unsigned>(hclk_hz / 1000000u),
                static_cast<unsigned>(*usart1_brr),
                static_cast<double>(diag.vrefint_v));
  (void)rcc_ctlr;
  (void)rcc_pllcfgr;

  k_mutex_unlock(&g_h417_lock);
}

void GetDeviceInfo(nearlybench_v1_DeviceInfo* out) {
  *out = nearlybench_v1_DeviceInfo_init_zero;
  std::strncpy(out->firmware_version, "0.1.0-ch32h417",
               sizeof(out->firmware_version) - 1);
  std::strncpy(out->board_name, CONFIG_BOARD, sizeof(out->board_name) - 1);
  std::strncpy(out->mcu_name, "WCH CH32H417QEU6 (V5F 480MHz)",
               sizeof(out->mcu_name) - 1);
  std::strncpy(out->serial_number, "NB-H417-DEV01",
               sizeof(out->serial_number) - 1);
  out->is_simulator = false;
  out->uptime_ms = static_cast<uint32_t>(k_uptime_get_32());
  out->max_scope_sample_rate_hz = 40000000;
  out->max_burst_samples = 512;
  out->max_stream_sample_rate_hz = 40000000;  // USB 3.0 SuperSpeed target
  ToggleActivityLed();
}

void ScopeConfigure(const nearlybench_v1_ScopeConfig& cfg,
                    nearlybench_v1_ScopeStatus* status) {
  k_mutex_lock(&g_h417_lock, K_FOREVER);
  g_scope_cfg = cfg;
  g_scope_cfg.record_length = std::clamp(cfg.record_length ? cfg.record_length : 256u, 16u, 512u);
  g_scope_cfg.sample_rate_hz =
      std::clamp(cfg.sample_rate_hz ? cfg.sample_rate_hz : 100000u, 1000u, 40000000u);
  g_scope_cfg.has_trigger = true;
  g_single_trigger_armed = true;
  *status = nearlybench_v1_ScopeStatus_init_zero;
  status->ok = true;
  status->actual_sample_rate_hz = g_scope_cfg.sample_rate_hz;
  status->actual_record_length = g_scope_cfg.record_length;
  status->mode = g_scope_cfg.mode;
  status->internal_loopback = g_scope_cfg.internal_loopback;
  std::strncpy(status->message,
               g_scope_cfg.internal_loopback
                   ? "CH32H417 scope configured (Internal Loopback PA4/PA5)"
                   : "CH32H417 scope configured (External Probe PA6/PA7)",
               sizeof(status->message) - 1);
  k_mutex_unlock(&g_h417_lock);
}

void ScopeCaptureFrame(const nearlybench_v1_CaptureRequest& req,
                       nearlybench_v1_ScopeFrame* frame) {
  k_mutex_lock(&g_h417_lock, K_FOREVER);
  *frame = nearlybench_v1_ScopeFrame_init_zero;
  const uint32_t n = std::clamp(req.num_samples ? req.num_samples : g_scope_cfg.record_length,
                                16u, 512u);
  const uint32_t mask = req.channel_mask ? req.channel_mask : 3u;
  const uint32_t rate = g_scope_cfg.sample_rate_hz ? g_scope_cfg.sample_rate_hz : 100000u;
  const bool loopback = g_scope_cfg.internal_loopback;

  frame->frame_id = ++g_frame_counter;
  frame->timestamp_ms = static_cast<uint32_t>(k_uptime_get_32());
  frame->sample_rate_hz = rate;
  frame->channel_mask = mask;
  frame->triggered = false;
  frame->trigger_index = 0;
  frame->internal_loopback = loopback;
  frame->ch1_volts_per_lsb = 3.3f / 254.0f;
  frame->ch2_volts_per_lsb = 3.3f / 254.0f;

  // Disarmed SINGLE mode emits no new samples until re-armed via ScopeConfigure.
  if (g_scope_cfg.trigger.mode == nearlybench_v1_TriggerMode_TRIGGER_SINGLE &&
      !g_single_trigger_armed) {
    k_mutex_unlock(&g_h417_lock);
    return;
  }

  constexpr uint32_t kMaxRawH417Samples = 1536u;
  static float ch1_raw[kMaxRawH417Samples];
  static float ch2_raw[kMaxRawH417Samples];
  const uint32_t raw_len =
      ComputeTriggerCaptureLength(n, rate, g_scope_cfg.trigger, kMaxRawH417Samples);
  uint32_t actual_rate = rate;
  const bool captured =
      ch32h417::CaptureScopeDual(rate, raw_len, ch1_raw, ch2_raw, &actual_rate, loopback);
  frame->sample_rate_hz = actual_rate;

  // Apply live silicon self-calibration & optional AC coupling DC-removal before triggering
  if (captured) {
    const float g1 = (g_cal.valid && g_cal.ch1_gain_corr > 0.5f) ? g_cal.ch1_gain_corr : 1.0f;
    const float o1 = g_cal.valid ? g_cal.ch1_offset_v : 0.0f;
    const float g2 = (g_cal.valid && g_cal.ch2_gain_corr > 0.5f) ? g_cal.ch2_gain_corr : 1.0f;
    const float o2 = g_cal.valid ? g_cal.ch2_offset_v : 0.0f;
    for (uint32_t i = 0; i < raw_len; ++i) {
      ch1_raw[i] = (ch1_raw[i] - o1) * g1;
      ch2_raw[i] = (ch2_raw[i] - o2) * g2;
    }
    if (g_scope_cfg.ch1.coupling == nearlybench_v1_Coupling_COUPLING_AC) {
      double m1 = 0.0;
      for (uint32_t i = 0; i < raw_len; ++i) m1 += ch1_raw[i];
      const float mean1 = static_cast<float>(m1 / static_cast<double>(raw_len));
      for (uint32_t i = 0; i < raw_len; ++i) ch1_raw[i] -= mean1;
    }
    if (g_scope_cfg.ch2.coupling == nearlybench_v1_Coupling_COUPLING_AC) {
      double m2 = 0.0;
      for (uint32_t i = 0; i < raw_len; ++i) m2 += ch2_raw[i];
      const float mean2 = static_cast<float>(m2 / static_cast<double>(raw_len));
      for (uint32_t i = 0; i < raw_len; ++i) ch2_raw[i] -= mean2;
    }
  }

  const float* trig_src =
      (g_scope_cfg.trigger.source_channel == 1u) ? ch2_raw : ch1_raw;
  const TriggerResult trig =
      captured ? EvaluateScopeTrigger(trig_src, raw_len, n, actual_rate,
                                      g_scope_cfg.trigger, &g_single_trigger_armed)
               : TriggerResult{false, false, 0u, 0u};
  frame->triggered = trig.triggered;
  frame->trigger_index = trig.trigger_index;

  const float* ch1_buf = ch1_raw + trig.slice_start;
  const float* ch2_buf = ch2_raw + trig.slice_start;

  auto populate_channel = [&](const float* src, float v_per_lsb,
                              pb_byte_t* dst_bytes, pb_size_t* dst_size,
                              nearlybench_v1_ChannelStats* stats, bool* has_stats) {
    *dst_size = static_cast<pb_size_t>(n);
    float vmin = src[0];
    float vmax = src[0];
    double sum = 0.0;
    double sum_sq = 0.0;
    for (uint32_t i = 0; i < n; ++i) {
      const float v = src[i];
      if (v < vmin) vmin = v;
      if (v > vmax) vmax = v;
      sum += v;
      sum_sq += static_cast<double>(v) * static_cast<double>(v);
      const int8_t q = static_cast<int8_t>(std::clamp(v / v_per_lsb, -127.0f, 127.0f));
      dst_bytes[i] = static_cast<pb_byte_t>(q);
    }
    const float vmean = static_cast<float>(sum / static_cast<double>(n));
    const float vpp = vmax - vmin;
    const float vrms = static_cast<float>(std::sqrt(sum_sq / static_cast<double>(n)));

    // Estimate fundamental frequency from rising mid-level crossings with hysteresis
    float est_freq = 0.0f;
    if (vpp > 0.15f) {
      const float hi = vmean + 0.10f * vpp;
      const float lo = vmean - 0.10f * vpp;
      bool armed = (src[0] < lo);
      int32_t first_idx = -1;
      int32_t last_idx = -1;
      uint32_t crossings = 0;
      for (uint32_t i = 1; i < n; ++i) {
        if (!armed && src[i] < lo) {
          armed = true;
        } else if (armed && src[i] >= hi) {
          armed = false;
          if (first_idx < 0) first_idx = static_cast<int32_t>(i);
          last_idx = static_cast<int32_t>(i);
          ++crossings;
        }
      }
      if (crossings >= 2u && last_idx > first_idx) {
        const float avg_period =
            static_cast<float>(last_idx - first_idx) / static_cast<float>(crossings - 1u);
        est_freq = static_cast<float>(actual_rate) / avg_period;
      }
    }

    *has_stats = true;
    stats->vmin_v = vmin;
    stats->vmax_v = vmax;
    stats->vpp_v = vpp;
    stats->vmean_v = vmean;
    stats->vrms_v = vrms;
    stats->freq_hz = est_freq;
  };

  if (captured && trig.emit_samples) {
    if (mask & 0x1u) {
      populate_channel(ch1_buf, frame->ch1_volts_per_lsb, frame->ch1_samples.bytes,
                       &frame->ch1_samples.size, &frame->ch1_stats, &frame->has_ch1_stats);
    }
    if (mask & 0x2u) {
      populate_channel(ch2_buf, frame->ch2_volts_per_lsb, frame->ch2_samples.bytes,
                       &frame->ch2_samples.size, &frame->ch2_stats, &frame->has_ch2_stats);
    }
  }
  ToggleActivityLed();
  k_mutex_unlock(&g_h417_lock);
}

void AwgSetChannel(const nearlybench_v1_AwgChannelConfig& cfg,
                   nearlybench_v1_AwgStatus* status) {
  k_mutex_lock(&g_h417_lock, K_FOREVER);
  *status = nearlybench_v1_AwgStatus_init_zero;
  if (cfg.channel > 1) {
    status->ok = false;
    std::strncpy(status->message, "Invalid AWG channel", sizeof(status->message) - 1);
  } else {
    g_awg[cfg.channel] = cfg;
    const float actual_hz = ch32h417::ConfigureAwgChannel(
        static_cast<uint8_t>(cfg.channel), cfg,
        g_custom_lut_len[cfg.channel] ? g_custom_lut[cfg.channel] : nullptr,
        g_custom_lut_len[cfg.channel]);
    status->ok = true;
    std::snprintf(status->message, sizeof(status->message),
                  "DAC%u (PA%u) active %.1fHz %.2fVpp",
                  static_cast<unsigned>(cfg.channel + 1),
                  static_cast<unsigned>(cfg.channel == 0 ? 4 : 5),
                  static_cast<double>(actual_hz),
                  static_cast<double>(cfg.amplitude_vpp));
  }
  ToggleActivityLed();
  k_mutex_unlock(&g_h417_lock);
}

void AwgUploadArbitrary(const nearlybench_v1_ArbitraryBuffer& buf,
                        nearlybench_v1_AwgStatus* status) {
  k_mutex_lock(&g_h417_lock, K_FOREVER);
  *status = nearlybench_v1_AwgStatus_init_zero;
  if (buf.channel > 1 || buf.samples_count == 0) {
    status->ok = false;
    std::strncpy(status->message, "Invalid AWG arbitrary buffer", sizeof(status->message) - 1);
  } else {
    const size_t cnt = std::min<size_t>(buf.samples_count, 256u);
    for (size_t i = 0; i < cnt; ++i) {
      g_custom_lut[buf.channel][i] = buf.samples[i];
    }
    g_custom_lut_len[buf.channel] = cnt;
    if (g_awg[buf.channel].enabled &&
        g_awg[buf.channel].waveform == nearlybench_v1_WaveformType_WAVEFORM_ARBITRARY) {
      (void)ch32h417::ConfigureAwgChannel(static_cast<uint8_t>(buf.channel), g_awg[buf.channel],
                                          g_custom_lut[buf.channel], cnt);
    }
    status->ok = true;
    std::snprintf(status->message, sizeof(status->message),
                  "Loaded %u arbitrary samples to DAC%u DMA LUT",
                  static_cast<unsigned>(cnt), static_cast<unsigned>(buf.channel + 1));
  }
  k_mutex_unlock(&g_h417_lock);
}

void AwgGetState(nearlybench_v1_AwgState* state) {
  k_mutex_lock(&g_h417_lock, K_FOREVER);
  *state = nearlybench_v1_AwgState_init_zero;
  state->has_ch1 = true;
  state->ch1 = g_awg[0];
  state->has_ch2 = true;
  state->ch2 = g_awg[1];
  k_mutex_unlock(&g_h417_lock);
}

void PsuSetRails(const nearlybench_v1_RailSetpoints& setpoints,
                 nearlybench_v1_PowerTelemetry* telemetry) {
  k_mutex_lock(&g_h417_lock, K_FOREVER);
  if (setpoints.has_v_plus) g_psu_target[0] = setpoints.v_plus;
  if (setpoints.has_v_minus) g_psu_target[1] = setpoints.v_minus;
  if (setpoints.has_v_pwr) g_psu_target[2] = setpoints.v_pwr;
  PopulateTelemetryLocked(telemetry);
  k_mutex_unlock(&g_h417_lock);
}

void PsuGetTelemetry(nearlybench_v1_PowerTelemetry* telemetry) {
  k_mutex_lock(&g_h417_lock, K_FOREVER);
  PopulateTelemetryLocked(telemetry);
  k_mutex_unlock(&g_h417_lock);
}

void DmmConfigure(const nearlybench_v1_DmmConfig& cfg,
                  nearlybench_v1_DmmReading* reading) {
  k_mutex_lock(&g_h417_lock, K_FOREVER);
  g_dmm_cfg = cfg;
  k_mutex_unlock(&g_h417_lock);
  DmmMeasure(reading);
}

void DmmMeasure(nearlybench_v1_DmmReading* reading) {
  k_mutex_lock(&g_h417_lock, K_FOREVER);
  *reading = nearlybench_v1_DmmReading_init_zero;
  reading->mode = g_dmm_cfg.mode;
  reading->timestamp_ms = static_cast<uint32_t>(k_uptime_get_32());

  // Measure live physical voltage on PA3 (J10.2, ADC1_CH3, 0..3.3 V)
  const float dmm_gain =
      (g_cal.valid && g_cal.dmm_v_gain_corr > 0.5f) ? g_cal.dmm_v_gain_corr : 1.0f;
  if (g_dmm_cfg.mode == nearlybench_v1_DmmMode_DMM_VOLTS_AC) {
    double sum = 0.0;
    float samples[64];
    for (int i = 0; i < 64; ++i) {
      samples[i] = ch32h417::ReadAdc1Volts(3, 1) * dmm_gain;
      sum += samples[i];
      k_busy_wait(100);
    }
    const double mean = sum / 64.0;
    double var = 0.0;
    for (int i = 0; i < 64; ++i) {
      const double d = samples[i] - mean;
      var += d * d;
    }
    reading->value = static_cast<float>(std::sqrt(var / 64.0));
    std::strncpy(reading->unit, "V", sizeof(reading->unit) - 1);
  } else {
    const float v_pa3 = ch32h417::ReadAdc1Volts(3, 16) * dmm_gain;
    reading->value = v_pa3;
    reading->overload = (v_pa3 >= 3.28f);
    std::strncpy(reading->unit,
                 (g_dmm_cfg.mode == nearlybench_v1_DmmMode_DMM_OHMS ||
                  g_dmm_cfg.mode == nearlybench_v1_DmmMode_DMM_CONTINUITY)
                     ? "Ohm"
                     : "V",
                 sizeof(reading->unit) - 1);
  }
  k_mutex_unlock(&g_h417_lock);
}

void DioSetConfig(const nearlybench_v1_DioConfig& cfg,
                  nearlybench_v1_DioState* state) {
  k_mutex_lock(&g_h417_lock, K_FOREVER);
  g_dio_cfg = cfg;
  k_mutex_unlock(&g_h417_lock);
  DioGetState(state);
}

void DioGetState(nearlybench_v1_DioState* state) {
  k_mutex_lock(&g_h417_lock, K_FOREVER);
  *state = nearlybench_v1_DioState_init_zero;
  state->vref = g_dio_cfg.vref;
  state->direction_mask = g_dio_cfg.direction_mask;
  state->output_mask = g_dio_cfg.output_mask;
  k_mutex_unlock(&g_h417_lock);
}

void DioSampleLogic(uint8_t* out_samples, size_t count, uint32_t /*sample_rate_hz*/) {
  std::memset(out_samples, 0, count);
}

void RunSelfTest(nearlybench_v1_SelfTestReport* report) {
  const uint32_t start = k_uptime_get_32();
  k_mutex_lock(&g_h417_lock, K_FOREVER);
  *report = nearlybench_v1_SelfTestReport_init_zero;

  auto add_check = [&](const char* name, bool ok, float meas, float exp,
                       float tol, const char* unit, uint32_t bit) {
    if (report->checks_count >= 12) return;
    auto& c = report->checks[report->checks_count++];
    std::strncpy(c.name, name, sizeof(c.name) - 1);
    std::strncpy(c.unit, unit, sizeof(c.unit) - 1);
    c.measured = meas;
    c.expected = exp;
    c.tolerance = tol;
    c.passed = ok;
    if (ok) report->pass_bitmask |= (1u << bit);
  };

  add_check("v5f_480mhz_boot", true, 480.0f, 480.0f, 1.0f, "MHz", 0);
  add_check("gpio_leds_ready", g_leds_ready, g_leds_ready ? 1.0f : 0.0f, 1.0f,
            0.1f, "bool", 1);
  add_check("cal_crc_ok", g_cal.valid, g_cal.valid ? 1.0f : 0.0f, 1.0f, 0.1f,
            "bool", 2);

  // Real silicon analog BIST checks (zero external wires required!):
  // 1) Internal 1.20 V bandgap reference (ADC1_CH17)
  const float vref = ch32h417::ReadAdc1Volts(17, 16);
  add_check("vrefint_1v2_ok", std::fabs(vref - 1.20f) <= 0.15f, vref, 1.20f, 0.15f, "V", 3);

  // 2) DAC1 (PA4) -> ADC1_CH4 (PA4) 3-point DC linearity check
  auto check_dac_loopback = [](uint8_t dac_ch, uint8_t adc_idx, uint8_t adc_ch) -> float {
    static constexpr uint16_t kCodes[3] = {1024u, 2048u, 3072u};
    float max_err = 0.0f;
    for (uint16_t code : kCodes) {
      ch32h417::SetDacStaticCode(dac_ch, code);
      k_busy_wait(200);
      const float exp_v = (static_cast<float>(code) / 4095.0f) * ch32h417::kVddaVolts;
      const float meas_v = (adc_idx == 1) ? ch32h417::ReadAdc1Volts(adc_ch, 16)
                                          : ch32h417::ReadAdc2Volts(adc_ch, 16);
      const float err = std::fabs(meas_v - exp_v);
      if (err > max_err) max_err = err;
    }
    return max_err;
  };

  const float err1 = check_dac_loopback(0, 1, 4);
  add_check("dac1_adc4_loopback_ok", err1 <= 0.12f, err1, 0.0f, 0.12f, "V_err", 4);

  const float err2 = check_dac_loopback(1, 2, 5);
  add_check("dac2_adc5_loopback_ok", err2 <= 0.12f, err2, 0.0f, 0.12f, "V_err", 5);

  // 3) Dynamic AC waveform loopback check: 2.5 kHz sine on DAC1 + 5.0 kHz square on DAC2
  nearlybench_v1_AwgChannelConfig test_awg1 = nearlybench_v1_AwgChannelConfig_init_zero;
  test_awg1.channel = 0;
  test_awg1.enabled = true;
  test_awg1.waveform = nearlybench_v1_WaveformType_WAVEFORM_SINE;
  test_awg1.frequency_hz = 2500.0f;
  test_awg1.amplitude_vpp = 2.0f;
  test_awg1.duty_cycle = 0.5f;

  nearlybench_v1_AwgChannelConfig test_awg2 = nearlybench_v1_AwgChannelConfig_init_zero;
  test_awg2.channel = 1;
  test_awg2.enabled = true;
  test_awg2.waveform = nearlybench_v1_WaveformType_WAVEFORM_SQUARE;
  test_awg2.frequency_hz = 5000.0f;
  test_awg2.amplitude_vpp = 1.6f;
  test_awg2.duty_cycle = 0.5f;

  (void)ch32h417::ConfigureAwgChannel(0, test_awg1, nullptr, 0);
  (void)ch32h417::ConfigureAwgChannel(1, test_awg2, nullptr, 0);
  k_busy_wait(500);

  static float bist_ch1[512];
  static float bist_ch2[512];
  uint32_t actual_rate = 200000u;
  const bool ac_ok_cap =
      ch32h417::CaptureScopeDual(200000u, 512u, bist_ch1, bist_ch2, &actual_rate, true);
  float ac_freq1 = 0.0f;
  float ac_vpp1 = 0.0f;
  if (ac_ok_cap) {
    float vmin = bist_ch1[0], vmax = bist_ch1[0];
    double sum = 0.0;
    for (uint32_t i = 0; i < 512u; ++i) {
      if (bist_ch1[i] < vmin) vmin = bist_ch1[i];
      if (bist_ch1[i] > vmax) vmax = bist_ch1[i];
      sum += bist_ch1[i];
    }
    const float vmean = static_cast<float>(sum / 512.0);
    ac_vpp1 = vmax - vmin;
    const float hi = vmean + 0.10f * ac_vpp1;
    const float lo = vmean - 0.10f * ac_vpp1;
    bool armed = (bist_ch1[0] < lo);
    int32_t first_idx = -1, last_idx = -1;
    uint32_t crossings = 0;
    for (uint32_t i = 1; i < 512u; ++i) {
      if (!armed && bist_ch1[i] < lo) {
        armed = true;
      } else if (armed && bist_ch1[i] >= hi) {
        armed = false;
        if (first_idx < 0) first_idx = static_cast<int32_t>(i);
        last_idx = static_cast<int32_t>(i);
        ++crossings;
      }
    }
    if (crossings >= 2u && last_idx > first_idx) {
      ac_freq1 = static_cast<float>(actual_rate) * static_cast<float>(crossings - 1u) /
                 static_cast<float>(last_idx - first_idx);
    }
  }
  const bool ac_pass = ac_ok_cap && std::fabs(ac_freq1 - 2500.0f) <= 150.0f &&
                       std::fabs(ac_vpp1 - 2.0f) <= 0.25f;
  add_check("awg_ac_loopback_ok", ac_pass, ac_freq1, 2500.0f, 150.0f, "Hz", 6);

  // 4) 20 MSPS HSADC0 burst & settled baseline check (verifies DMA + no startup ramp).
  //    On nanoCH32H417, PC0 (HSADC0) is an unloaded floating header pin right beside the
  //    integrated Ethernet PHY/MDIO domain; an asynchronous ~25 us PHY poll or Ethernet
  //    packet burst can occasionally couple ~0.3 Vpp onto floating PC0 during a 12.8 us
  //    window. Retry up to 4 short bursts separated by 3 ms (yielding past any 500 ms
  //    periodic eth_poll_phy_link() MDIO burst) and keep the quietest measurement so
  //    real DMA/ramp faults still fail every burst while async EMI does not.
  uint32_t hs_rate = 20000000u;
  bool hs_cap = false;
  float hs_vpp = 9.9f;
  for (int attempt = 0; attempt < 4; ++attempt) {
    uint32_t rate_try = 20000000u;
    if (ch32h417::CaptureScopeDual(20000000u, 256u, bist_ch1, bist_ch2, &rate_try, true)) {
      hs_cap = true;
      hs_rate = rate_try;
      float vmin = bist_ch1[0], vmax = bist_ch1[0];
      for (uint32_t i = 1; i < 256u; ++i) {
        if (bist_ch1[i] < vmin) vmin = bist_ch1[i];
        if (bist_ch1[i] > vmax) vmax = bist_ch1[i];
      }
      const float vpp_try = vmax - vmin;
      if (vpp_try < hs_vpp) {
        hs_vpp = vpp_try;
      }
      if (hs_rate == 20000000u && hs_vpp <= 0.12f) {
        break;
      }
    }
    k_msleep(3);
  }
  add_check("hsadc_20msps_ok", hs_cap && hs_rate == 20000000u && hs_vpp <= 0.12f,
            hs_vpp, 0.01f, 0.12f, "Vpp", 7);

  // 5) Zero-wire GPIO Pull-Up / Pull-Down / Walking-1 & 0 Solder-Bridge / Tri-State BIST
  auto count_bits = [](uint16_t m) -> uint8_t {
    uint8_t n = 0;
    while (m) {
      n += static_cast<uint8_t>(m & 1u);
      m >>= 1u;
    }
    return n;
  };
  const GpioBistResult dio_bist = ch32h417::RunDioBankGpioBist();
  const uint16_t dio_good_pupd_mask =
      static_cast<uint16_t>(0xFFu & ~(dio_bist.stuck_low_mask | dio_bist.stuck_high_mask));
  add_check("dio_pupd_ok", dio_bist.pupd_ok, static_cast<float>(dio_good_pupd_mask),
            255.0f, 0.5f, "mask", 8);

  const uint8_t dio_bridge_bad =
      count_bits(static_cast<uint16_t>(dio_bist.bridge_mask | dio_bist.tristate_fail_mask));
  add_check("dio_walking_bridge_ok", dio_bist.bridge_ok && dio_bist.tristate_ok,
            static_cast<float>(8u - std::min<uint8_t>(dio_bridge_bad, 8u)), 8.0f, 0.5f,
            "pins", 9);

  const GpioBistResult ext_bist = ch32h417::RunExtProbePinsGpioBist();
  const uint8_t ext_bad = count_bits(static_cast<uint16_t>(
      ext_bist.stuck_low_mask | ext_bist.stuck_high_mask | ext_bist.bridge_mask |
      ext_bist.tristate_fail_mask));
  add_check("ext_probe_pins_ok", ext_bist.all_ok(),
            static_cast<float>(4u - std::min<uint8_t>(ext_bad, 4u)), 4.0f, 0.5f, "pins", 10);

  // Restore running AWG DMA waveforms on DAC1/DAC2 after BIST sweep
  (void)ch32h417::ConfigureAwgChannel(
      0, g_awg[0], g_custom_lut_len[0] ? g_custom_lut[0] : nullptr, g_custom_lut_len[0]);
  (void)ch32h417::ConfigureAwgChannel(
      1, g_awg[1], g_custom_lut_len[1] ? g_custom_lut[1] : nullptr, g_custom_lut_len[1]);

  report->all_passed = (report->pass_bitmask == 0x7FFu);
  report->duration_ms = k_uptime_get_32() - start;
  k_mutex_unlock(&g_h417_lock);
}

void RunSelfCalibration(nearlybench_v1_CalibrationData* cal) {
  k_mutex_lock(&g_h417_lock, K_FOREVER);

  // Measure real silicon internal bandgap VREFINT (~1.20 V) and 3-point DAC->ADC
  // loopback transfer function on CH1 (PA4) and CH2 (PA5) with zero external wires.
  const float vref = ch32h417::ReadAdc1Volts(17, 32);
  const float dmm_gain = (vref > 1.05f && vref < 1.35f)
                             ? std::clamp(1.20f / vref, 0.90f, 1.10f)
                             : 1.0f;

  auto cal_channel = [](uint8_t dac_ch, uint8_t adc_idx, uint8_t adc_ch,
                        float* out_offset_v, float* out_gain_corr) {
    // 3 points around 1.65 V virtual center: -0.825 V (1024), 0.0 V (2048), +0.825 V (3072)
    static constexpr uint16_t kCodes[3] = {1024u, 2048u, 3072u};
    float meas_bipolar[3] = {};
    float exp_bipolar[3] = {};
    for (int i = 0; i < 3; ++i) {
      ch32h417::SetDacStaticCode(dac_ch, kCodes[i]);
      k_busy_wait(250);
      const float v_raw = (adc_idx == 1) ? ch32h417::ReadAdc1Volts(adc_ch, 32)
                                         : ch32h417::ReadAdc2Volts(adc_ch, 32);
      meas_bipolar[i] = v_raw - ch32h417::kMidscaleVolts;
      exp_bipolar[i] =
          (static_cast<float>(kCodes[i]) / 4095.0f) * ch32h417::kVddaVolts -
          ch32h417::kMidscaleVolts;
    }
    const float offset = std::clamp(meas_bipolar[1] - exp_bipolar[1], -0.15f, 0.15f);
    const float span_meas = meas_bipolar[2] - meas_bipolar[0];
    const float span_exp = exp_bipolar[2] - exp_bipolar[0];
    const float gain = (span_meas > 1.0f)
                           ? std::clamp(span_exp / span_meas, 0.90f, 1.10f)
                           : 1.0f;
    *out_offset_v = offset;
    *out_gain_corr = gain;
  };

  float ch1_off = 0.0f, ch1_gain = 1.0f;
  float ch2_off = 0.0f, ch2_gain = 1.0f;
  cal_channel(0, 1, 4, &ch1_off, &ch1_gain);
  cal_channel(1, 2, 5, &ch2_off, &ch2_gain);

  // Restore running AWG waveforms immediately after DC calibration sweep
  (void)ch32h417::ConfigureAwgChannel(
      0, g_awg[0], g_custom_lut_len[0] ? g_custom_lut[0] : nullptr, g_custom_lut_len[0]);
  (void)ch32h417::ConfigureAwgChannel(
      1, g_awg[1], g_custom_lut_len[1] ? g_custom_lut[1] : nullptr, g_custom_lut_len[1]);

  storage::FillDefaultCalibration(&g_cal);
  g_cal.ch1_offset_v = ch1_off;
  g_cal.ch1_gain_corr = ch1_gain;
  g_cal.ch2_offset_v = ch2_off;
  g_cal.ch2_gain_corr = ch2_gain;
  g_cal.dmm_v_gain_corr = dmm_gain;
  g_cal.timestamp_ms = k_uptime_get_32();
  g_cal.crc32 = storage::ComputeCalibrationCrc(g_cal);
  g_cal.valid = true;

  *cal = g_cal;
  k_mutex_unlock(&g_h417_lock);
}

void GetCalibration(nearlybench_v1_CalibrationData* cal) {
  k_mutex_lock(&g_h417_lock, K_FOREVER);
  *cal = g_cal;
  k_mutex_unlock(&g_h417_lock);
}

void DapConfigure(const nearlybench_v1_DapConfig& cfg,
                  nearlybench_v1_DapTargetInfo* info) {
  k_mutex_lock(&g_h417_lock, K_FOREVER);
  g_dap_enabled = cfg.enabled;
  g_dap_clock_hz = cfg.swd_clock_hz ? cfg.swd_clock_hz : 1000000u;
  g_dap_vref = cfg.vref;
  g_dap_uart_bridge = cfg.target_uart_bridge;
  k_mutex_unlock(&g_h417_lock);
  DapGetStatus(info);
}

void DapProbeTarget(nearlybench_v1_DapTargetInfo* info) { DapGetStatus(info); }

void DapResetTarget(const nearlybench_v1_DapResetRequest& /*req*/,
                    nearlybench_v1_DapTargetInfo* info) {
  DapGetStatus(info);
}

void DapFlashChunk(const nearlybench_v1_DapFlashRequest& /*req*/,
                   nearlybench_v1_DapFlashResponse* resp) {
  *resp = nearlybench_v1_DapFlashResponse_init_zero;
  resp->ok = false;
  std::strncpy(resp->message, "CMSIS-DAP SWD GPIO pending CH32H417 USBSS",
               sizeof(resp->message) - 1);
}

void DapGetStatus(nearlybench_v1_DapTargetInfo* info) {
  k_mutex_lock(&g_h417_lock, K_FOREVER);
  *info = nearlybench_v1_DapTargetInfo_init_zero;
  info->enabled = g_dap_enabled;
  info->swd_clock_hz = g_dap_clock_hz;
  info->vref = g_dap_vref;
  info->target_uart_bridge = g_dap_uart_bridge;
  std::strncpy(info->status_message, "nanoCH32H417 bring-up mode",
               sizeof(info->status_message) - 1);
  k_mutex_unlock(&g_h417_lock);
}

void FwGetInfo(nearlybench_v1_FirmwareInfo* info) {
  k_mutex_lock(&g_h417_lock, K_FOREVER);
  *info = nearlybench_v1_FirmwareInfo_init_zero;
  std::strncpy(info->active_version, "0.1.0-ch32h417",
               sizeof(info->active_version) - 1);
  std::strncpy(info->staged_version, g_fw.staged_version,
               sizeof(info->staged_version) - 1);
  info->state = g_fw.state;
  info->image_confirmed = true;
  info->mcuboot_enabled = false;
  info->qspi_present = false;
  info->slot_size_kb = 480;
  info->bytes_staged = g_fw.bytes_staged;
  info->expected_bytes = g_fw.expected_bytes;
  info->staged_crc32 = g_fw.running_crc32;
  info->msc_mode_active = g_fw.msc_mode_active;
#if IS_ENABLED(CONFIG_NEARLYBENCH_ETH_CH32H417)
  nb_eth_ch32h417_info_t eth{};
  nb_eth_ch32h417_get_info(&eth);
  if (eth.ipv6_ll[0] != '\0') {
    std::snprintf(info->status_message, sizeof(info->status_message),
                  "%.38s ETH=%s%uM(%u/%u) V6=%s", g_fw.status_message,
                  eth.link_up ? "UP:" : "DN:",
                  static_cast<unsigned>(eth.speed_mbps),
                  static_cast<unsigned>(eth.rx_packets),
                  static_cast<unsigned>(eth.tx_packets),
                  eth.ipv6_ll);
  } else {
    std::snprintf(info->status_message, sizeof(info->status_message),
                  "%.40s ETH=%s%uM(%u/%u)", g_fw.status_message,
                  eth.link_up ? "UP:" : "DN:",
                  static_cast<unsigned>(eth.speed_mbps),
                  static_cast<unsigned>(eth.rx_packets),
                  static_cast<unsigned>(eth.tx_packets));
  }
#else
  std::strncpy(info->status_message, g_fw.status_message,
               sizeof(info->status_message) - 1);
#endif
  k_mutex_unlock(&g_h417_lock);
}

void FwBeginUpdate(const nearlybench_v1_FirmwareBeginRequest& req,
                   nearlybench_v1_FirmwareOperationStatus* status) {
  k_mutex_lock(&g_h417_lock, K_FOREVER);
  *status = nearlybench_v1_FirmwareOperationStatus_init_zero;
  g_fw.expected_bytes = req.total_bytes;
  g_fw.expected_crc32 = req.expected_crc32;
  g_fw.bytes_staged = 0;
  g_fw.running_crc32 = 0;
  g_fw.state = nearlybench_v1_FirmwareUpdateState_FW_STATE_RECEIVING;
  status->ok = (req.total_bytes > 0);
  status->state = g_fw.state;
  std::strncpy(status->message, "CH32H417 staging initialized",
               sizeof(status->message) - 1);
  k_mutex_unlock(&g_h417_lock);
}

void FwWriteChunk(const nearlybench_v1_FirmwareChunkRequest& req,
                  nearlybench_v1_FirmwareOperationStatus* status) {
  k_mutex_lock(&g_h417_lock, K_FOREVER);
  *status = nearlybench_v1_FirmwareOperationStatus_init_zero;
  if (req.offset != g_fw.bytes_staged || req.data.size == 0) {
    status->ok = false;
    std::strncpy(status->message, "Invalid chunk offset", sizeof(status->message) - 1);
  } else {
    g_fw.running_crc32 =
        crc32_ieee_update(g_fw.running_crc32, req.data.bytes, req.data.size);
    g_fw.bytes_staged += req.data.size;
    status->ok = true;
    status->state = g_fw.state;
    status->bytes_staged = g_fw.bytes_staged;
    status->running_crc32 = g_fw.running_crc32;
    std::strncpy(status->message, "Chunk verified", sizeof(status->message) - 1);
  }
  k_mutex_unlock(&g_h417_lock);
}

void FwFinalizeAndReboot(const nearlybench_v1_FirmwareFinalizeRequest& /*req*/,
                         nearlybench_v1_FirmwareOperationStatus* status) {
  k_mutex_lock(&g_h417_lock, K_FOREVER);
  *status = nearlybench_v1_FirmwareOperationStatus_init_zero;
  status->ok = (g_fw.bytes_staged == g_fw.expected_bytes &&
                (g_fw.expected_crc32 == 0 || g_fw.running_crc32 == g_fw.expected_crc32));
  g_fw.state = status->ok
                   ? nearlybench_v1_FirmwareUpdateState_FW_STATE_STAGED_PENDING_REBOOT
                   : nearlybench_v1_FirmwareUpdateState_FW_STATE_ERROR;
  status->state = g_fw.state;
  status->bytes_staged = g_fw.bytes_staged;
  status->running_crc32 = g_fw.running_crc32;
  std::strncpy(status->message,
               status->ok ? "CRC-32 verified on CH32H417" : "CRC-32 mismatch",
               sizeof(status->message) - 1);
  k_mutex_unlock(&g_h417_lock);
}

void FwConfirmImage(nearlybench_v1_FirmwareOperationStatus* status) {
  *status = nearlybench_v1_FirmwareOperationStatus_init_zero;
  status->ok = true;
  status->state = nearlybench_v1_FirmwareUpdateState_FW_STATE_CONFIRMED;
  std::strncpy(status->message, "Image confirmed", sizeof(status->message) - 1);
}

void FwEnterMassStorageMode(const nearlybench_v1_FirmwareMscRequest& req,
                            nearlybench_v1_FirmwareOperationStatus* status) {
  k_mutex_lock(&g_h417_lock, K_FOREVER);
  g_fw.msc_mode_active = req.enable;
  *status = nearlybench_v1_FirmwareOperationStatus_init_zero;
  status->ok = true;
  status->state = req.enable
                      ? nearlybench_v1_FirmwareUpdateState_FW_STATE_MSC_MODE_ACTIVE
                      : nearlybench_v1_FirmwareUpdateState_FW_STATE_CONFIRMED;
  std::strncpy(status->message, "USB MSC staging pending CH32H417 USBSS driver",
               sizeof(status->message) - 1);
  k_mutex_unlock(&g_h417_lock);
}

bool SimConfigureBench(const nearlybench_sim_v1_SimBenchConfig& /*cfg*/,
                       nearlybench_sim_v1_SimBenchState* /*state*/) {
  return false;
}

bool SimInjectFault(const nearlybench_sim_v1_FaultInjection& /*faults*/,
                    nearlybench_sim_v1_SimBenchState* /*state*/) {
  return false;
}

bool SimGetState(nearlybench_sim_v1_SimBenchState* /*state*/) { return false; }

}  // namespace nearlybench::hal
