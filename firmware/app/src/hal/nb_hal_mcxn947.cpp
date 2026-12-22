// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// NXP FRDM-MCXN947 / NearlyBench Rev1 Hardware Backend (Bring-up Skeleton).
// Compiles cleanly against Zephyr `frdm_mcxn947/mcxn947/cpu0` today so
// board devicetree, Kconfig, and Pigweed RPC integration stay verified
// ahead of hardware arrival (Feb 2027).

#include "hal/nb_hal.h"

#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>

#include <cstring>

LOG_MODULE_REGISTER(nb_hal_mcxn947, LOG_LEVEL_INF);

namespace nearlybench::hal {

namespace {
nearlybench_v1_ScopeConfig g_scope_cfg = nearlybench_v1_ScopeConfig_init_zero;
nearlybench_v1_AwgChannelConfig g_awg[2] = {
    nearlybench_v1_AwgChannelConfig_init_zero,
    nearlybench_v1_AwgChannelConfig_init_zero,
};
nearlybench_v1_DmmConfig g_dmm_cfg = nearlybench_v1_DmmConfig_init_zero;
nearlybench_v1_DioConfig g_dio_cfg = nearlybench_v1_DioConfig_init_zero;
nearlybench_v1_CalibrationData g_cal = nearlybench_v1_CalibrationData_init_zero;
}  // namespace

void Init() {
  // TODO(bring-up): Initialize FlexIO0/SmartDMA (AD9288), DAC0/DAC1 DMA rings,
  // LPI2C1 (HUSB238 @ 0x08 via ISO1640, INA219/INA226 @ 0x40/0x41/0x44),
  // LPSPI1 (MCP4251), ADC0 (DMM SAR), and Zephyr NVS calibration partition.
  g_scope_cfg.sample_rate_hz = 1000000;
  g_scope_cfg.record_length = 256;
  LOG_INF("NearlyBench MCX N947 HAL initialized (FRDM bring-up mode)");
}

void GetDeviceInfo(nearlybench_v1_DeviceInfo* out) {
  *out = nearlybench_v1_DeviceInfo_init_zero;
  std::strncpy(out->firmware_version, "0.1.0-mcxn947", sizeof(out->firmware_version) - 1);
  std::strncpy(out->board_name, CONFIG_BOARD, sizeof(out->board_name) - 1);
  std::strncpy(out->mcu_name, "NXP MCX N947VDF (Dual Cortex-M33)", sizeof(out->mcu_name) - 1);
  std::strncpy(out->serial_number, "NB-HW-BRINGUP", sizeof(out->serial_number) - 1);
  out->is_simulator = false;
  out->uptime_ms = static_cast<uint32_t>(k_uptime_get_32());
  out->max_scope_sample_rate_hz = 40000000;
  out->max_burst_samples = 512;
  out->max_stream_sample_rate_hz = 15000000;
}

void ScopeConfigure(const nearlybench_v1_ScopeConfig& cfg,
                    nearlybench_v1_ScopeStatus* status) {
  g_scope_cfg = cfg;
  *status = nearlybench_v1_ScopeStatus_init_zero;
  status->ok = true;
  status->actual_sample_rate_hz = cfg.sample_rate_hz ? cfg.sample_rate_hz : 1000000u;
  status->actual_record_length = cfg.record_length ? cfg.record_length : 256u;
  status->mode = cfg.mode;
  std::strncpy(status->message, "MCXN947 FlexIO/SmartDMA pending bring-up",
               sizeof(status->message) - 1);
}

void ScopeCaptureFrame(const nearlybench_v1_CaptureRequest& req,
                       nearlybench_v1_ScopeFrame* frame) {
  *frame = nearlybench_v1_ScopeFrame_init_zero;
  frame->timestamp_ms = static_cast<uint32_t>(k_uptime_get_32());
  frame->sample_rate_hz = g_scope_cfg.sample_rate_hz;
  frame->channel_mask = req.channel_mask ? req.channel_mask : 0x3u;
}

void AwgSetChannel(const nearlybench_v1_AwgChannelConfig& cfg,
                   nearlybench_v1_AwgStatus* status) {
  *status = nearlybench_v1_AwgStatus_init_zero;
  if (cfg.channel <= 1) {
    g_awg[cfg.channel] = cfg;
    status->ok = true;
    std::strncpy(status->message, "DAC0/1 DMA bring-up stub", sizeof(status->message) - 1);
  }
}

void AwgUploadArbitrary(const nearlybench_v1_ArbitraryBuffer& /*buf*/,
                        nearlybench_v1_AwgStatus* status) {
  *status = nearlybench_v1_AwgStatus_init_zero;
  status->ok = true;
  std::strncpy(status->message, "LUT staged", sizeof(status->message) - 1);
}

void AwgGetState(nearlybench_v1_AwgState* state) {
  *state = nearlybench_v1_AwgState_init_zero;
  state->has_ch1 = true;
  state->ch1 = g_awg[0];
  state->has_ch2 = true;
  state->ch2 = g_awg[1];
}

void PsuSetRails(const nearlybench_v1_RailSetpoints& /*setpoints*/,
                 nearlybench_v1_PowerTelemetry* telemetry) {
  PsuGetTelemetry(telemetry);
}

void PsuGetTelemetry(nearlybench_v1_PowerTelemetry* telemetry) {
  *telemetry = nearlybench_v1_PowerTelemetry_init_zero;
  telemetry->timestamp_ms = static_cast<uint32_t>(k_uptime_get_32());
  telemetry->has_v_plus = true;
  telemetry->has_v_minus = true;
  telemetry->has_v_pwr = true;
  telemetry->has_usb_pd = true;
}

void DmmConfigure(const nearlybench_v1_DmmConfig& cfg,
                  nearlybench_v1_DmmReading* reading) {
  g_dmm_cfg = cfg;
  DmmMeasure(reading);
}

void DmmMeasure(nearlybench_v1_DmmReading* reading) {
  *reading = nearlybench_v1_DmmReading_init_zero;
  reading->mode = g_dmm_cfg.mode;
  reading->timestamp_ms = static_cast<uint32_t>(k_uptime_get_32());
  std::strncpy(reading->unit, "V", sizeof(reading->unit) - 1);
}

void DioSetConfig(const nearlybench_v1_DioConfig& cfg,
                  nearlybench_v1_DioState* state) {
  g_dio_cfg = cfg;
  DioGetState(state);
}

void DioGetState(nearlybench_v1_DioState* state) {
  *state = nearlybench_v1_DioState_init_zero;
  state->vref = g_dio_cfg.vref;
  state->direction_mask = g_dio_cfg.direction_mask;
  state->output_mask = g_dio_cfg.output_mask;
}

void DioSampleLogic(uint8_t* out_samples, size_t count, uint32_t /*sample_rate_hz*/) {
  std::memset(out_samples, 0, count);
}

void RunSelfTest(nearlybench_v1_SelfTestReport* report) {
  *report = nearlybench_v1_SelfTestReport_init_zero;
}

void RunSelfCalibration(nearlybench_v1_CalibrationData* cal) {
  *cal = g_cal;
}

void GetCalibration(nearlybench_v1_CalibrationData* cal) {
  *cal = g_cal;
}

bool SimConfigureBench(const nearlybench_sim_v1_SimBenchConfig& /*cfg*/,
                       nearlybench_sim_v1_SimBenchState* /*state*/) {
  return false;
}

bool SimInjectFault(const nearlybench_sim_v1_FaultInjection& /*faults*/,
                    nearlybench_sim_v1_SimBenchState* /*state*/) {
  return false;
}

bool SimGetState(nearlybench_sim_v1_SimBenchState* /*state*/) {
  return false;
}

}  // namespace nearlybench::hal
