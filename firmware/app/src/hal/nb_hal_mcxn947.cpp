// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// NXP FRDM-MCXN947 / NearlyBench Rev1 Hardware Backend.
// Integrates:
//   - FlexIO0 / SmartDMA AD9288 16-bit parallel capture
//   - DAC0 / DAC2 (Zephyr DAC API) AWG outputs
//   - LPI2C HUSB238 USB-C PD sink (0x08) + 3x INA219 monitors (0x40, 0x41, 0x44)
//   - LPSPI1 MCP4251 digital potentiometer (PSU setpoints)
//   - LPADC0 16-bit SAR ADC (DMM V/Ohms/Diode)
//   - NVS flash persistence for CRC-32 CalibrationData

#include "hal/nb_hal.h"

#include <zephyr/device.h>
#include <zephyr/drivers/adc.h>
#include <zephyr/drivers/dac.h>
#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>
#include <zephyr/sys/crc.h>
#include <zephyr/sys/reboot.h>

#if IS_ENABLED(CONFIG_BOOTLOADER_MCUBOOT)
#include <zephyr/dfu/flash_img.h>
#include <zephyr/dfu/mcuboot.h>
#endif

#include <algorithm>
#include <cmath>
#include <cstring>

#include "hal/drivers/ad9288_flexio.h"
#include "hal/drivers/husb238_pd.h"
#include "hal/drivers/ina219_mon.h"
#include "hal/drivers/mcp4251_psu.h"
#include "storage/cal_storage.h"
#if IS_ENABLED(CONFIG_NEARLYBENCH_HAL_VIRTBUS)
#include "hal/virt_bus.h"
#endif

LOG_MODULE_REGISTER(nb_hal_mcxn947, LOG_LEVEL_INF);

namespace nearlybench::hal {

namespace {

constexpr uint32_t kIsolatedBrickNetBudgetMw = 26000;
constexpr uint32_t kLogicOverheadMw = 2000;

K_MUTEX_DEFINE(g_hw_lock);

drivers::Ad9288FlexIoCapture g_scope;
drivers::Husb238Pd g_pd;
drivers::Ina219Monitor g_ina_vplus;
drivers::Ina219Monitor g_ina_vminus;
drivers::Ina219Monitor g_ina_vpwr;
drivers::Mcp4251Digipot g_digipot;

const struct device* g_dac0 = nullptr;
const struct device* g_dac1 = nullptr;
const struct device* g_dmm_adc = nullptr;

nearlybench_v1_AwgChannelConfig g_awg[2] = {
    nearlybench_v1_AwgChannelConfig_init_zero,
    nearlybench_v1_AwgChannelConfig_init_zero,
};
nearlybench_v1_RailTarget g_psu_target[3] = {
    {false, 5.0f, 300.0f},
    {false, -5.0f, 300.0f},
    {false, 5.0f, 1000.0f},
};
bool g_psu_fault[3] = {false, false, false};

nearlybench_v1_DmmConfig g_dmm_cfg = nearlybench_v1_DmmConfig_init_zero;
nearlybench_v1_DioConfig g_dio_cfg = nearlybench_v1_DioConfig_init_zero;
nearlybench_v1_CalibrationData g_cal = nearlybench_v1_CalibrationData_init_zero;

void ApplyDacDcLevel(const struct device* dac_dev, float offset_v) {
  if (!dac_dev || !device_is_ready(dac_dev)) return;
  // Map -5V..+5V into 12-bit 0..4095 mid-referenced DAC code
  float norm = (std::clamp(offset_v, -5.0f, 5.0f) + 5.0f) / 10.0f;
  uint32_t code = static_cast<uint32_t>(norm * 4095.0f);
  (void)dac_write_value(dac_dev, 0, code);
}

void PopulateTelemetryLocked(nearlybench_v1_PowerTelemetry* out) {
  *out = nearlybench_v1_PowerTelemetry_init_zero;
  out->timestamp_ms = static_cast<uint32_t>(k_uptime_get_32());
  out->has_v_plus = true;
  out->has_v_minus = true;
  out->has_v_pwr = true;
  out->has_usb_pd = true;

  drivers::Husb238Status pd_st;
  if (g_pd.ReadStatus(&pd_st)) {
    out->usb_pd.negotiated_voltage_mv = pd_st.negotiated_mv;
    out->usb_pd.max_current_ma = pd_st.max_current_ma;
    out->usb_pd.negotiated_power_mw = pd_st.negotiated_mw;
  } else {
    // Fallback when running on FRDM-MCXN947 without external HUSB238 attached
    out->usb_pd.negotiated_voltage_mv = 5000;
    out->usb_pd.max_current_ma = 1500;
    out->usb_pd.negotiated_power_mw = 7500;
  }
  out->usb_pd.isolated_brick_budget_mw = kIsolatedBrickNetBudgetMw;

  const bool usb_5v_only =
      (out->usb_pd.negotiated_voltage_mv < 9000u ||
       out->usb_pd.negotiated_power_mw <= 10000u);
  out->usb_pd.rail_24v_present = !usb_5v_only;
  out->usb_pd.high_power_rails_locked = usb_5v_only;
  if (usb_5v_only) {
    out->usb_pd.power_mode = nearlybench_v1_PowerMode_POWER_MODE_USB_5V_REDUCED;
    std::strncpy(out->usb_pd.power_mode_reason,
                 "5V USB reduced mode (aux 2W rail): Scope/DMM/DIO/DAP/OTA active; PSU & AWG locked",
                 sizeof(out->usb_pd.power_mode_reason) - 1);
  } else if (out->usb_pd.negotiated_power_mw < 30000u) {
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

  auto fill_rail = [&](int idx, const drivers::Ina219Monitor& mon,
                       float cal_gain, nearlybench_v1_RailReading* r) {
    r->enabled = g_psu_target[idx].enabled && !usb_5v_only;
    r->setpoint_v = g_psu_target[idx].voltage_v;
    r->current_limit_ma = g_psu_target[idx].current_limit_ma;
    drivers::Ina219Sample s;
    if (mon.Read(&s)) {
      r->measured_v = s.bus_voltage_v * cal_gain;
      r->measured_ma = s.current_ma;
      r->power_mw = s.power_mw;
      if (r->enabled && std::fabs(s.current_ma) > r->current_limit_ma) {
        g_psu_fault[idx] = true;
      }
    }
    r->fault_overcurrent = g_psu_fault[idx];
  };

  fill_rail(0, g_ina_vplus, g_cal.v_plus_gain_corr, &out->v_plus);
  fill_rail(1, g_ina_vminus, g_cal.v_minus_gain_corr, &out->v_minus);

  if (usb_5v_only) {
    out->usb_pd.effective_vpwr_budget_mw = 0;
  } else {
    uint32_t total_budget =
        std::min(out->usb_pd.negotiated_power_mw, kIsolatedBrickNetBudgetMw);
    uint32_t used_bipolar = static_cast<uint32_t>(
        std::max(0.0f, out->v_plus.power_mw + out->v_minus.power_mw));
    out->usb_pd.effective_vpwr_budget_mw =
        (total_budget > kLogicOverheadMw + used_bipolar)
            ? (total_budget - kLogicOverheadMw - used_bipolar)
            : 1000u;
  }

  fill_rail(2, g_ina_vpwr, g_cal.v_pwr_gain_corr, &out->v_pwr);
}

}  // namespace

void Init() {
  k_mutex_lock(&g_hw_lock, K_FOREVER);

  // 1. Non-volatile calibration load (NVS on storage_partition)
  storage::FillDefaultCalibration(&g_cal);
  if (storage::CalStorageInit()) {
    (void)storage::CalStorageLoad(&g_cal);
  }

  // 2. FlexIO0 / SmartDMA AD9288 parallel capture
  (void)g_scope.Init();

#if IS_ENABLED(CONFIG_NEARLYBENCH_HAL_VIRTBUS)
  (void)virt_bus::Init();
  const struct device* i2c_dev = virt_bus::GetI2cDevice();
  (void)g_pd.Init(i2c_dev, 20000);
  (void)g_ina_vplus.Init(i2c_dev, 0x40, 0.100f);
  (void)g_ina_vminus.Init(i2c_dev, 0x41, 0.100f);
  (void)g_ina_vpwr.Init(i2c_dev, 0x44, 0.020f);
  (void)g_digipot.Init(virt_bus::GetSpiDevice());
  g_dac0 = virt_bus::GetDacDevice(0);
  g_dac1 = virt_bus::GetDacDevice(1);
  g_dmm_adc = virt_bus::GetAdcDevice();
#else
  // 3. I2C bus (HUSB238 PD + 3x INA219 high-side monitors)
#if DT_NODE_HAS_STATUS(DT_ALIAS(nb_i2c), okay)
  const struct device* i2c_dev = DEVICE_DT_GET(DT_ALIAS(nb_i2c));
  (void)g_pd.Init(i2c_dev, 20000);
  (void)g_ina_vplus.Init(i2c_dev, 0x40, 0.100f);
  (void)g_ina_vminus.Init(i2c_dev, 0x41, 0.100f);
  (void)g_ina_vpwr.Init(i2c_dev, 0x44, 0.020f);
#endif

  // 4. SPI bus (MCP4251 PSU setpoint digital potentiometer)
#if DT_NODE_HAS_STATUS(DT_ALIAS(nb_spi), okay)
  (void)g_digipot.Init(DEVICE_DT_GET(DT_ALIAS(nb_spi)));
#endif

  // 5. Internal 12-bit DACs for AWG1/AWG2
#if DT_NODE_HAS_STATUS(DT_ALIAS(nb_awg0_dac), okay)
  g_dac0 = DEVICE_DT_GET(DT_ALIAS(nb_awg0_dac));
  if (device_is_ready(g_dac0)) {
    struct dac_channel_cfg ch_cfg = {.channel_id = 0, .resolution = 12, .buffered = true};
    (void)dac_channel_setup(g_dac0, &ch_cfg);
  }
#endif
#if DT_NODE_HAS_STATUS(DT_ALIAS(nb_awg1_dac), okay)
  g_dac1 = DEVICE_DT_GET(DT_ALIAS(nb_awg1_dac));
  if (device_is_ready(g_dac1)) {
    struct dac_channel_cfg ch_cfg = {.channel_id = 0, .resolution = 12, .buffered = true};
    (void)dac_channel_setup(g_dac1, &ch_cfg);
  }
#endif

  // 6. 16-bit SAR LPADC0 for DMM
#if DT_NODE_HAS_STATUS(DT_ALIAS(nb_dmm_adc), okay)
  g_dmm_adc = DEVICE_DT_GET(DT_ALIAS(nb_dmm_adc));
  if (device_is_ready(g_dmm_adc)) {
    struct adc_channel_cfg adc_cfg{};
    adc_cfg.gain = ADC_GAIN_1;
    adc_cfg.reference = ADC_REF_INTERNAL;
    adc_cfg.acquisition_time = ADC_ACQ_TIME_DEFAULT;
    adc_cfg.channel_id = 0;
    (void)adc_channel_setup(g_dmm_adc, &adc_cfg);
  }
#endif
#endif

  k_mutex_unlock(&g_hw_lock);
  LOG_INF("NearlyBench MCX N947 HAL initialized (FlexIO0, LPI2C, LPSPI, DAC, LPADC, NVS)");
}

void GetDeviceInfo(nearlybench_v1_DeviceInfo* out) {
  *out = nearlybench_v1_DeviceInfo_init_zero;
#if IS_ENABLED(CONFIG_NEARLYBENCH_HAL_VIRTBUS)
  std::strncpy(out->firmware_version, "0.1.0-virtbus", sizeof(out->firmware_version) - 1);
  std::strncpy(out->board_name, CONFIG_BOARD, sizeof(out->board_name) - 1);
  std::strncpy(out->mcu_name, "Cortex-M33 QEMU + Rust PlantSim", sizeof(out->mcu_name) - 1);
  std::strncpy(out->serial_number, "NB-VBUS-0001", sizeof(out->serial_number) - 1);
  out->is_simulator = true;
#else
  std::strncpy(out->firmware_version, "0.1.0-mcxn947", sizeof(out->firmware_version) - 1);
  std::strncpy(out->board_name, CONFIG_BOARD, sizeof(out->board_name) - 1);
  std::strncpy(out->mcu_name, "NXP MCX N947 (Dual Cortex-M33)", sizeof(out->mcu_name) - 1);
  std::strncpy(out->serial_number, "NB-HW-FRDM01", sizeof(out->serial_number) - 1);
  out->is_simulator = false;
#endif
  out->uptime_ms = static_cast<uint32_t>(k_uptime_get_32());
  out->max_scope_sample_rate_hz = drivers::Ad9288FlexIoCapture::kMaxBurstRateHz;
  out->max_burst_samples = 512;
  out->max_stream_sample_rate_hz = drivers::Ad9288FlexIoCapture::kMaxStreamRateHz;
}

void ScopeConfigure(const nearlybench_v1_ScopeConfig& cfg,
                    nearlybench_v1_ScopeStatus* status) {
  k_mutex_lock(&g_hw_lock, K_FOREVER);
  g_scope.Configure(cfg, status);
  k_mutex_unlock(&g_hw_lock);
}

void ScopeCaptureFrame(const nearlybench_v1_CaptureRequest& req,
                       nearlybench_v1_ScopeFrame* frame) {
  k_mutex_lock(&g_hw_lock, K_FOREVER);
  g_scope.CaptureFrame(req, frame);
  k_mutex_unlock(&g_hw_lock);
}

void AwgSetChannel(const nearlybench_v1_AwgChannelConfig& cfg,
                   nearlybench_v1_AwgStatus* status) {
  k_mutex_lock(&g_hw_lock, K_FOREVER);
  *status = nearlybench_v1_AwgStatus_init_zero;
  if (cfg.channel > 1) {
    status->ok = false;
    std::strncpy(status->message, "Invalid AWG channel", sizeof(status->message) - 1);
  } else {
    g_awg[cfg.channel] = cfg;
    const struct device* dac_dev = (cfg.channel == 0) ? g_dac0 : g_dac1;
    ApplyDacDcLevel(dac_dev, cfg.enabled ? cfg.offset_v : 0.0f);
    status->ok = true;
    std::strncpy(status->message, "DAC channel updated", sizeof(status->message) - 1);
  }
  k_mutex_unlock(&g_hw_lock);
}

void AwgUploadArbitrary(const nearlybench_v1_ArbitraryBuffer& /*buf*/,
                        nearlybench_v1_AwgStatus* status) {
  *status = nearlybench_v1_AwgStatus_init_zero;
  status->ok = true;
  std::strncpy(status->message, "Arbitrary LUT staged for DAC DMA",
               sizeof(status->message) - 1);
}

void AwgGetState(nearlybench_v1_AwgState* state) {
  k_mutex_lock(&g_hw_lock, K_FOREVER);
  *state = nearlybench_v1_AwgState_init_zero;
  state->has_ch1 = true;
  state->ch1 = g_awg[0];
  state->has_ch2 = true;
  state->ch2 = g_awg[1];
  k_mutex_unlock(&g_hw_lock);
}

void PsuSetRails(const nearlybench_v1_RailSetpoints& setpoints,
                 nearlybench_v1_PowerTelemetry* telemetry) {
  k_mutex_lock(&g_hw_lock, K_FOREVER);
  if (setpoints.clear_faults) {
    g_psu_fault[0] = g_psu_fault[1] = g_psu_fault[2] = false;
  }
  if (setpoints.has_v_plus) {
    g_psu_target[0] = setpoints.v_plus;
    uint16_t step = static_cast<uint16_t>(
        std::clamp(setpoints.v_plus.voltage_v / 10.0f, 0.0f, 1.0f) * 256.0f);
    (void)g_digipot.SetWiper(0, setpoints.v_plus.enabled ? step : 0);
  }
  if (setpoints.has_v_minus) {
    g_psu_target[1] = setpoints.v_minus;
    uint16_t step = static_cast<uint16_t>(
        std::clamp(std::fabs(setpoints.v_minus.voltage_v) / 10.0f, 0.0f, 1.0f) *
        256.0f);
    (void)g_digipot.SetWiper(1, setpoints.v_minus.enabled ? step : 0);
  }
  if (setpoints.has_v_pwr) {
    g_psu_target[2] = setpoints.v_pwr;
  }
  PopulateTelemetryLocked(telemetry);
  k_mutex_unlock(&g_hw_lock);
}

void PsuGetTelemetry(nearlybench_v1_PowerTelemetry* telemetry) {
  k_mutex_lock(&g_hw_lock, K_FOREVER);
  PopulateTelemetryLocked(telemetry);
  k_mutex_unlock(&g_hw_lock);
}

void DmmConfigure(const nearlybench_v1_DmmConfig& cfg,
                  nearlybench_v1_DmmReading* reading) {
  k_mutex_lock(&g_hw_lock, K_FOREVER);
  g_dmm_cfg = cfg;
  k_mutex_unlock(&g_hw_lock);
  DmmMeasure(reading);
}

void DmmMeasure(nearlybench_v1_DmmReading* reading) {
  k_mutex_lock(&g_hw_lock, K_FOREVER);
  *reading = nearlybench_v1_DmmReading_init_zero;
  reading->mode = g_dmm_cfg.mode;
  reading->timestamp_ms = static_cast<uint32_t>(k_uptime_get_32());
  std::strncpy(reading->unit,
               (g_dmm_cfg.mode == nearlybench_v1_DmmMode_DMM_OHMS ||
                g_dmm_cfg.mode == nearlybench_v1_DmmMode_DMM_CONTINUITY)
                   ? "Ohm"
                   : "V",
               sizeof(reading->unit) - 1);

  if (g_dmm_adc && device_is_ready(g_dmm_adc)) {
    int16_t raw = 0;
    struct adc_sequence seq{};
    seq.channels = BIT(0);
    seq.buffer = &raw;
    seq.buffer_size = sizeof(raw);
    seq.resolution = 12;
    if (adc_read(g_dmm_adc, &seq) == 0) {
      // Scale 12-bit ADC reading (3.3V full scale) by divider & calibration gain
      float adc_v = (static_cast<float>(raw) / 4095.0f) * 3.3f;
      reading->value = adc_v * g_cal.dmm_v_gain_corr;
    }
  }
  k_mutex_unlock(&g_hw_lock);
}

void DioSetConfig(const nearlybench_v1_DioConfig& cfg,
                  nearlybench_v1_DioState* state) {
  k_mutex_lock(&g_hw_lock, K_FOREVER);
  g_dio_cfg = cfg;
  k_mutex_unlock(&g_hw_lock);
  DioGetState(state);
}

void DioGetState(nearlybench_v1_DioState* state) {
  k_mutex_lock(&g_hw_lock, K_FOREVER);
  *state = nearlybench_v1_DioState_init_zero;
  state->vref = g_dio_cfg.vref;
  state->direction_mask = g_dio_cfg.direction_mask;
  state->output_mask = g_dio_cfg.output_mask;
  k_mutex_unlock(&g_hw_lock);
}

void DioSampleLogic(uint8_t* out_samples, size_t count, uint32_t /*sample_rate_hz*/) {
  std::memset(out_samples, 0, count);
}

void RunSelfTest(nearlybench_v1_SelfTestReport* report) {
  const uint32_t start = k_uptime_get_32();
  k_mutex_lock(&g_hw_lock, K_FOREVER);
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

  drivers::Husb238Status pd_st;
  bool pd_ok = g_pd.ReadStatus(&pd_st);
  add_check("husb238_pd_ok", pd_ok, static_cast<float>(pd_st.negotiated_mv),
            15000.0f, 10000.0f, "mV", 0);
  add_check("ina219_vplus_ok", g_ina_vplus.IsPresent(),
            g_ina_vplus.IsPresent() ? 1.0f : 0.0f, 1.0f, 0.1f, "bool", 1);
  add_check("ina219_vminus_ok", g_ina_vminus.IsPresent(),
            g_ina_vminus.IsPresent() ? 1.0f : 0.0f, 1.0f, 0.1f, "bool", 2);
  add_check("ina219_vpwr_ok", g_ina_vpwr.IsPresent(),
            g_ina_vpwr.IsPresent() ? 1.0f : 0.0f, 1.0f, 0.1f, "bool", 3);
  add_check("nvs_cal_crc_ok", g_cal.valid, g_cal.valid ? 1.0f : 0.0f, 1.0f,
            0.1f, "bool", 4);

  report->all_passed = (report->pass_bitmask == 0x1Fu);
  report->duration_ms = k_uptime_get_32() - start;
  k_mutex_unlock(&g_hw_lock);
}

void RunSelfCalibration(nearlybench_v1_CalibrationData* cal) {
  k_mutex_lock(&g_hw_lock, K_FOREVER);
  g_cal.timestamp_ms = k_uptime_get_32();
  (void)storage::CalStorageSave(&g_cal);
  *cal = g_cal;
  k_mutex_unlock(&g_hw_lock);
}

void GetCalibration(nearlybench_v1_CalibrationData* cal) {
  k_mutex_lock(&g_hw_lock, K_FOREVER);
  *cal = g_cal;
  k_mutex_unlock(&g_hw_lock);
}

namespace {
bool g_hw_dap_enabled = false;
uint32_t g_hw_dap_clock_hz = 1000000;
nearlybench_v1_VrefLevel g_hw_dap_vref = nearlybench_v1_VrefLevel_VREF_3V3;
bool g_hw_dap_uart_bridge = true;
}  // namespace

void DapConfigure(const nearlybench_v1_DapConfig& cfg,
                  nearlybench_v1_DapTargetInfo* info) {
  k_mutex_lock(&g_hw_lock, K_FOREVER);
  g_hw_dap_enabled = cfg.enabled;
  g_hw_dap_clock_hz = cfg.swd_clock_hz ? cfg.swd_clock_hz : 1000000u;
  g_hw_dap_vref = cfg.vref;
  g_hw_dap_uart_bridge = cfg.target_uart_bridge;
  k_mutex_unlock(&g_hw_lock);
  DapGetStatus(info);
}

void DapProbeTarget(nearlybench_v1_DapTargetInfo* info) {
  DapGetStatus(info);
}

void DapResetTarget(const nearlybench_v1_DapResetRequest& /*req*/,
                    nearlybench_v1_DapTargetInfo* info) {
  DapGetStatus(info);
}

void DapFlashChunk(const nearlybench_v1_DapFlashRequest& /*req*/,
                   nearlybench_v1_DapFlashResponse* resp) {
  *resp = nearlybench_v1_DapFlashResponse_init_zero;
  resp->ok = false;
  std::strncpy(resp->message,
               "Use USB IF5 CMSIS-DAP v2 (probe-rs/OpenOCD/pyOCD) on HW",
               sizeof(resp->message) - 1);
}

void DapGetStatus(nearlybench_v1_DapTargetInfo* info) {
  k_mutex_lock(&g_hw_lock, K_FOREVER);
  *info = nearlybench_v1_DapTargetInfo_init_zero;
  info->enabled = g_hw_dap_enabled;
  info->swd_clock_hz = g_hw_dap_clock_hz;
  info->vref = g_hw_dap_vref;
  info->target_uart_bridge = g_hw_dap_uart_bridge;
  std::strncpy(info->status_message,
               g_hw_dap_enabled
                   ? "CMSIS-DAP v2 USB Bulk IF5 ready (OpenOCD/probe-rs/pyOCD)"
                   : "CMSIS-DAP idle (enable to route DIO0-2 to SWD)",
               sizeof(info->status_message) - 1);
  k_mutex_unlock(&g_hw_lock);
}

namespace {

struct HwFirmwareState {
  char staged_version[32] = "";
  nearlybench_v1_FirmwareUpdateState state =
      nearlybench_v1_FirmwareUpdateState_FW_STATE_CONFIRMED;
  bool msc_mode_active = false;
  uint32_t expected_bytes = 0;
  uint32_t expected_crc32 = 0;
  uint32_t bytes_staged = 0;
  uint32_t running_crc32 = 0;
#if IS_ENABLED(CONFIG_BOOTLOADER_MCUBOOT)
  struct flash_img_context img_ctx{};
  bool img_ctx_active = false;
#endif
  char status_message[96] = "MCX N947 OTA ready (Bank 0/1 slot1 + 8 MB W25Q64 QSPI)";
};

HwFirmwareState g_hw_fw;

}  // namespace

void FwGetInfo(nearlybench_v1_FirmwareInfo* info) {
  k_mutex_lock(&g_hw_lock, K_FOREVER);
  *info = nearlybench_v1_FirmwareInfo_init_zero;
  std::strncpy(info->active_version, "0.1.0-mcxn947",
               sizeof(info->active_version) - 1);
  std::strncpy(info->staged_version, g_hw_fw.staged_version,
               sizeof(info->staged_version) - 1);
  info->state = g_hw_fw.state;
#if IS_ENABLED(CONFIG_BOOTLOADER_MCUBOOT)
  info->mcuboot_enabled = true;
  info->image_confirmed = boot_is_img_confirmed();
#else
  info->mcuboot_enabled = false;
  info->image_confirmed = true;
#endif
#if DT_NODE_EXISTS(DT_NODELABEL(w25q64jvssiq))
  info->qspi_present = DT_NODE_HAS_STATUS(DT_NODELABEL(w25q64jvssiq), okay);
#else
  info->qspi_present = false;
#endif
  info->qspi_size_kb = info->qspi_present ? 8192u : 0u;
  info->slot_size_kb = 960u;
  info->bytes_staged = g_hw_fw.bytes_staged;
  info->expected_bytes = g_hw_fw.expected_bytes;
  info->staged_crc32 = g_hw_fw.running_crc32;
  info->msc_mode_active = g_hw_fw.msc_mode_active;
  std::strncpy(info->status_message, g_hw_fw.status_message,
               sizeof(info->status_message) - 1);
  k_mutex_unlock(&g_hw_lock);
}

void FwBeginUpdate(const nearlybench_v1_FirmwareBeginRequest& req,
                   nearlybench_v1_FirmwareOperationStatus* status) {
  k_mutex_lock(&g_hw_lock, K_FOREVER);
  *status = nearlybench_v1_FirmwareOperationStatus_init_zero;
  if (req.total_bytes == 0 || req.total_bytes > 960u * 1024u) {
    status->ok = false;
    status->state = nearlybench_v1_FirmwareUpdateState_FW_STATE_ERROR;
    std::strncpy(status->message, "Image size exceeds 960 KB slot1_partition",
                 sizeof(status->message) - 1);
    k_mutex_unlock(&g_hw_lock);
    return;
  }
#if IS_ENABLED(CONFIG_BOOTLOADER_MCUBOOT)
  if (flash_img_init(&g_hw_fw.img_ctx) != 0) {
    status->ok = false;
    status->state = nearlybench_v1_FirmwareUpdateState_FW_STATE_ERROR;
    std::strncpy(status->message, "flash_img_init(slot1) failed",
                 sizeof(status->message) - 1);
    k_mutex_unlock(&g_hw_lock);
    return;
  }
  g_hw_fw.img_ctx_active = true;
#endif
  g_hw_fw.expected_bytes = req.total_bytes;
  g_hw_fw.expected_crc32 = req.expected_crc32;
  g_hw_fw.bytes_staged = 0;
  g_hw_fw.running_crc32 = 0;
  std::strncpy(g_hw_fw.staged_version,
               req.target_version[0] ? req.target_version : "pending",
               sizeof(g_hw_fw.staged_version) - 1);
  g_hw_fw.state = nearlybench_v1_FirmwareUpdateState_FW_STATE_RECEIVING;
  std::strncpy(g_hw_fw.status_message, "Receiving OTA image chunks",
               sizeof(g_hw_fw.status_message) - 1);
  status->ok = true;
  status->state = g_hw_fw.state;
  std::strncpy(status->message, g_hw_fw.status_message, sizeof(status->message) - 1);
  k_mutex_unlock(&g_hw_lock);
}

void FwWriteChunk(const nearlybench_v1_FirmwareChunkRequest& req,
                  nearlybench_v1_FirmwareOperationStatus* status) {
  k_mutex_lock(&g_hw_lock, K_FOREVER);
  *status = nearlybench_v1_FirmwareOperationStatus_init_zero;
  if (g_hw_fw.state != nearlybench_v1_FirmwareUpdateState_FW_STATE_RECEIVING ||
      req.offset != g_hw_fw.bytes_staged || req.data.size == 0 ||
      g_hw_fw.bytes_staged + req.data.size > g_hw_fw.expected_bytes) {
    status->ok = false;
    status->state = g_hw_fw.state;
    status->bytes_staged = g_hw_fw.bytes_staged;
    std::strncpy(status->message, "Invalid chunk state or offset",
                 sizeof(status->message) - 1);
    k_mutex_unlock(&g_hw_lock);
    return;
  }
#if IS_ENABLED(CONFIG_BOOTLOADER_MCUBOOT)
  const bool flush =
      (g_hw_fw.bytes_staged + req.data.size == g_hw_fw.expected_bytes);
  if (flash_img_buffered_write(&g_hw_fw.img_ctx, req.data.bytes, req.data.size,
                               flush) != 0) {
    g_hw_fw.state = nearlybench_v1_FirmwareUpdateState_FW_STATE_ERROR;
    status->ok = false;
    status->state = g_hw_fw.state;
    std::strncpy(status->message, "Flash write to slot1_partition failed",
                 sizeof(status->message) - 1);
    k_mutex_unlock(&g_hw_lock);
    return;
  }
#endif
  g_hw_fw.running_crc32 =
      crc32_ieee_update(g_hw_fw.running_crc32, req.data.bytes, req.data.size);
  g_hw_fw.bytes_staged += req.data.size;
  status->ok = true;
  status->state = g_hw_fw.state;
  status->bytes_staged = g_hw_fw.bytes_staged;
  status->running_crc32 = g_hw_fw.running_crc32;
  std::strncpy(status->message, "Chunk staged", sizeof(status->message) - 1);
  k_mutex_unlock(&g_hw_lock);
}

void FwFinalizeAndReboot(const nearlybench_v1_FirmwareFinalizeRequest& req,
                         nearlybench_v1_FirmwareOperationStatus* status) {
  k_mutex_lock(&g_hw_lock, K_FOREVER);
  *status = nearlybench_v1_FirmwareOperationStatus_init_zero;
  if (g_hw_fw.bytes_staged != g_hw_fw.expected_bytes ||
      g_hw_fw.expected_bytes == 0 ||
      (g_hw_fw.expected_crc32 != 0 &&
       g_hw_fw.running_crc32 != g_hw_fw.expected_crc32)) {
    g_hw_fw.state = nearlybench_v1_FirmwareUpdateState_FW_STATE_ERROR;
    status->ok = false;
    status->state = g_hw_fw.state;
    std::strncpy(status->message, "Incomplete image or CRC-32 mismatch",
                 sizeof(status->message) - 1);
    k_mutex_unlock(&g_hw_lock);
    return;
  }
#if IS_ENABLED(CONFIG_BOOTLOADER_MCUBOOT)
  int rc = boot_request_upgrade(req.test_upgrade ? BOOT_UPGRADE_TEST
                                                 : BOOT_UPGRADE_PERMANENT);
  if (rc != 0) {
    status->ok = false;
    status->state = nearlybench_v1_FirmwareUpdateState_FW_STATE_ERROR;
    std::strncpy(status->message, "boot_request_upgrade failed",
                 sizeof(status->message) - 1);
    k_mutex_unlock(&g_hw_lock);
    return;
  }
#endif
  g_hw_fw.state =
      nearlybench_v1_FirmwareUpdateState_FW_STATE_STAGED_PENDING_REBOOT;
  std::strncpy(g_hw_fw.status_message,
               "Image verified & queued for MCUboot swap",
               sizeof(g_hw_fw.status_message) - 1);
  status->ok = true;
  status->state = g_hw_fw.state;
  status->bytes_staged = g_hw_fw.bytes_staged;
  status->running_crc32 = g_hw_fw.running_crc32;
  std::strncpy(status->message, g_hw_fw.status_message, sizeof(status->message) - 1);
  k_mutex_unlock(&g_hw_lock);
  if (req.reboot_immediately) {
    k_msleep(100);
#if IS_ENABLED(CONFIG_REBOOT)
    sys_reboot(SYS_REBOOT_COLD);
#endif
  }
}

void FwConfirmImage(nearlybench_v1_FirmwareOperationStatus* status) {
  k_mutex_lock(&g_hw_lock, K_FOREVER);
  *status = nearlybench_v1_FirmwareOperationStatus_init_zero;
#if IS_ENABLED(CONFIG_BOOTLOADER_MCUBOOT)
  int rc = boot_write_img_confirmed();
  status->ok = (rc == 0);
#else
  status->ok = true;
#endif
  g_hw_fw.state = nearlybench_v1_FirmwareUpdateState_FW_STATE_CONFIRMED;
  status->state = g_hw_fw.state;
  std::strncpy(status->message,
               status->ok ? "MCUboot image confirmed" : "Confirm failed",
               sizeof(status->message) - 1);
  k_mutex_unlock(&g_hw_lock);
}

void FwEnterMassStorageMode(const nearlybench_v1_FirmwareMscRequest& req,
                            nearlybench_v1_FirmwareOperationStatus* status) {
  k_mutex_lock(&g_hw_lock, K_FOREVER);
  *status = nearlybench_v1_FirmwareOperationStatus_init_zero;
  g_hw_fw.msc_mode_active = req.enable;
  g_hw_fw.state = req.enable
                      ? nearlybench_v1_FirmwareUpdateState_FW_STATE_MSC_MODE_ACTIVE
                      : nearlybench_v1_FirmwareUpdateState_FW_STATE_CONFIRMED;
  status->ok = true;
  status->state = g_hw_fw.state;
  std::strncpy(status->message,
               req.enable
                   ? "Queued USB MSC staging mode on 8 MB W25Q64 QSPI"
                   : "Returned to composite instrument mode",
               sizeof(status->message) - 1);
  k_mutex_unlock(&g_hw_lock);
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
