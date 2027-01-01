// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Zephyr ztest suite running on native_sim/native/64 with ASan + UBSan:
//   - HUSB238 USB-C PD sink I2C driver (emulated register map & PDO negotiation)
//   - INA219 high-side V/I/P monitor I2C driver (signed shunt + bus voltage math)
//   - MCP4251 dual SPI digipot driver (9-bit wiper framing & bounds clamping)
//   - Zephyr NVS CalibrationData persistence & CRC-32 corruption rejection
//   - Virtual circuit plant HAL safety, 30W isolated brick power-budgeting,
//     foldback breakers, DMM PTC trip, BIST, AWG arbitrary LUT, AC coupling
//   - Bus Pirate CLI command parser & buffer-truncation safety

#include <zephyr/device.h>
#include <zephyr/drivers/flash.h>
#include <zephyr/drivers/i2c.h>
#include <zephyr/drivers/spi.h>
#include <zephyr/storage/flash_map.h>
#include <zephyr/sys/crc.h>
#include <zephyr/ztest.h>

#include <cmath>
#include <cstdint>
#include <cstring>

#include "bus_pirate/bp_cli.h"
#include "hal/gpio_bist.h"
#include "hal/scope_trigger.h"
#include "hal/drivers/husb238_pd.h"
#include "hal/drivers/ina219_mon.h"
#include "hal/drivers/mcp4251_psu.h"
#include "hal/nb_hal.h"
#include "storage/cal_storage.h"

namespace {

// ============================================================================
// Deterministic In-Memory Mock I2C Controller (for HUSB238 & INA219 drivers)
// ============================================================================

struct MockI2cState {
  bool husb_present = true;
  uint8_t husb_regs[16] = {};
  uint8_t husb_last_select = 0;
  uint8_t husb_go_count = 0;

  bool ina_present = true;
  uint8_t ina_addr = 0x40;
  uint16_t ina_config_written = 0;
  int16_t ina_shunt_raw = 0;
  uint16_t ina_bus_raw = 0;
};

MockI2cState g_i2c;

int MockI2cConfigure(const struct device* /*dev*/, uint32_t /*cfg*/) { return 0; }

int MockI2cTransfer(const struct device* /*dev*/, struct i2c_msg* msgs,
                    uint8_t num_msgs, uint16_t addr) {
  if (addr == nearlybench::drivers::Husb238Pd::kI2cAddr) {
    if (!g_i2c.husb_present) return -EIO;
    // Write single register: [reg, val]
    if (num_msgs == 1 && (msgs[0].flags & I2C_MSG_READ) == 0 && msgs[0].len == 2) {
      uint8_t reg = msgs[0].buf[0];
      uint8_t val = msgs[0].buf[1];
      if (reg < sizeof(g_i2c.husb_regs)) {
        g_i2c.husb_regs[reg] = val;
      }
      if (reg == 0x08) g_i2c.husb_last_select = val;
      if (reg == 0x09 && val == 0x01) g_i2c.husb_go_count++;
      return 0;
    }
    // Write-then-read burst: msg0=[reg], msg1=read[len]
    if (num_msgs == 2 && (msgs[0].flags & I2C_MSG_READ) == 0 &&
        (msgs[1].flags & I2C_MSG_READ) != 0 && msgs[0].len >= 1) {
      uint8_t reg = msgs[0].buf[0];
      for (uint32_t i = 0; i < msgs[1].len; ++i) {
        uint8_t idx = static_cast<uint8_t>(reg + i);
        msgs[1].buf[i] = (idx < sizeof(g_i2c.husb_regs)) ? g_i2c.husb_regs[idx] : 0;
      }
      return 0;
    }
    return -EINVAL;
  }

  if (addr == g_i2c.ina_addr) {
    if (!g_i2c.ina_present) return -EIO;
    // Write 16-bit BE register: [reg, hi, lo]
    if (num_msgs == 1 && (msgs[0].flags & I2C_MSG_READ) == 0 && msgs[0].len == 3) {
      if (msgs[0].buf[0] == 0x00) {
        g_i2c.ina_config_written =
            static_cast<uint16_t>((msgs[0].buf[1] << 8) | msgs[0].buf[2]);
      }
      return 0;
    }
    // Write-then-read 16-bit BE register
    if (num_msgs == 2 && (msgs[0].flags & I2C_MSG_READ) == 0 &&
        (msgs[1].flags & I2C_MSG_READ) != 0 && msgs[0].len == 1 && msgs[1].len == 2) {
      uint16_t val = 0;
      if (msgs[0].buf[0] == 0x01) {
        val = static_cast<uint16_t>(g_i2c.ina_shunt_raw);
      } else if (msgs[0].buf[0] == 0x02) {
        val = g_i2c.ina_bus_raw;
      }
      msgs[1].buf[0] = static_cast<uint8_t>((val >> 8) & 0xFFu);
      msgs[1].buf[1] = static_cast<uint8_t>(val & 0xFFu);
      return 0;
    }
    return -EINVAL;
  }

  return -EIO;
}

static DEVICE_API(i2c, g_mock_i2c_api) = {
    .configure = MockI2cConfigure,
    .transfer = MockI2cTransfer,
};

DEVICE_DEFINE(mock_i2c_dev, "MOCK_I2C", nullptr, nullptr, nullptr, nullptr,
              POST_KERNEL, 50, &g_mock_i2c_api);

// ============================================================================
// Deterministic In-Memory Mock SPI Controller (for MCP4251 Digipot driver)
// ============================================================================

struct MockSpiState {
  int tx_count = 0;
  uint8_t last_tx[2] = {};
  uint8_t history[8][2] = {};
};

MockSpiState g_spi;

int MockSpiTransceive(const struct device* /*dev*/,
                      const struct spi_config* /*config*/,
                      const struct spi_buf_set* tx_bufs,
                      const struct spi_buf_set* /*rx_bufs*/) {
  if (!tx_bufs || tx_bufs->count < 1 || tx_bufs->buffers[0].len != 2) {
    return -EINVAL;
  }
  const uint8_t* p = static_cast<const uint8_t*>(tx_bufs->buffers[0].buf);
  g_spi.last_tx[0] = p[0];
  g_spi.last_tx[1] = p[1];
  if (g_spi.tx_count < 8) {
    g_spi.history[g_spi.tx_count][0] = p[0];
    g_spi.history[g_spi.tx_count][1] = p[1];
  }
  g_spi.tx_count++;
  return 0;
}

int MockSpiRelease(const struct device* /*dev*/,
                   const struct spi_config* /*config*/) {
  return 0;
}

static DEVICE_API(spi, g_mock_spi_api) = {
    .transceive = MockSpiTransceive,
    .release = MockSpiRelease,
};

DEVICE_DEFINE(mock_spi_dev, "MOCK_SPI", nullptr, nullptr, nullptr, nullptr,
              POST_KERNEL, 50, &g_mock_spi_api);

}  // namespace

// ============================================================================
// Suite 1: MCX N947 Peripheral Drivers (HUSB238, INA219, MCP4251)
// ============================================================================

ZTEST_SUITE(nb_drivers, nullptr, nullptr, nullptr, nullptr, nullptr);

ZTEST(nb_drivers, test_husb238_pdo_negotiation_and_status) {
  g_i2c = MockI2cState{};
  g_i2c.husb_present = true;
  // Advertise 5V (0x02), 15V (0x05), and 20V (0x07) PDOs with bit7=detected
  g_i2c.husb_regs[0x02] = 0x80 | 0x04;  // 5V @ 1500mA
  g_i2c.husb_regs[0x05] = 0x80 | 0x0A;  // 15V @ 3000mA
  g_i2c.husb_regs[0x07] = 0x80 | 0x08;  // 20V @ 2500mA
  // Simulate negotiated status: 15V (code 0x04 << 4) @ 3000mA (code 0x0A), attached=1 (0x40)
  g_i2c.husb_regs[0x00] = 0x4A;
  g_i2c.husb_regs[0x01] = 0x40;

  nearlybench::drivers::Husb238Pd pd;
  // Cap at 15000 mV so it picks 15V (0x80) instead of 20V (0xA0)
  zassert_true(pd.Init(DEVICE_GET(mock_i2c_dev), 15000), "HUSB238 Init failed");
  zassert_equal(g_i2c.husb_last_select, 0x80, "Expected 15V PDO select (0x80)");
  zassert_equal(g_i2c.husb_go_count, 1, "Expected GO command");

  nearlybench::drivers::Husb238Status st{};
  zassert_true(pd.ReadStatus(&st), "ReadStatus failed");
  zassert_true(st.present);
  zassert_true(st.attached);
  zassert_equal(st.negotiated_mv, 15000u);
  zassert_equal(st.max_current_ma, 3000u);
  zassert_equal(st.negotiated_mw, 45000u);
  zassert_equal(st.isolated_brick_budget_mw, 26000u);

  // Verify absent chip fails gracefully
  g_i2c.husb_present = false;
  zassert_false(pd.Init(DEVICE_GET(mock_i2c_dev), 20000),
                "Missing HUSB238 must return false");
}

ZTEST(nb_drivers, test_ina219_voltage_current_and_signed_shunt) {
  g_i2c = MockI2cState{};
  g_i2c.ina_present = true;
  g_i2c.ina_addr = 0x40;
  // Bus = 5.000V -> 5.000 / 0.004 = 1250 -> shifted left 3 = 10000
  g_i2c.ina_bus_raw = static_cast<uint16_t>(1250u << 3);
  // Shunt = +25 mV across 0.1 Ohm -> 250 mA -> 25 mV / 10 uV = 2500
  g_i2c.ina_shunt_raw = 2500;

  nearlybench::drivers::Ina219Monitor mon;
  zassert_true(mon.Init(DEVICE_GET(mock_i2c_dev), 0x40, 0.1f));
  zassert_equal(g_i2c.ina_config_written, 0x399Fu, "Unexpected INA219 config word");

  nearlybench::drivers::Ina219Sample s{};
  zassert_true(mon.Read(&s));
  zassert_true(s.valid);
  zassert_true(std::fabs(s.bus_voltage_v - 5.0f) < 0.01f);
  zassert_true(std::fabs(s.current_ma - 250.0f) < 0.5f);
  zassert_true(std::fabs(s.power_mw - 1250.0f) < 5.0f);

  // Verify negative current (sinking / V- rail) decodes signed 16-bit properly
  g_i2c.ina_shunt_raw = -1500;  // -15 mV / 0.1 Ohm = -150 mA
  zassert_true(mon.Read(&s));
  zassert_true(std::fabs(s.current_ma - (-150.0f)) < 0.5f);
  zassert_true(s.power_mw > 0.0f, "Power magnitude must stay non-negative");

  // Absent monitor NACKs cleanly
  g_i2c.ina_present = false;
  zassert_false(mon.Init(DEVICE_GET(mock_i2c_dev), 0x40, 0.1f));
}

ZTEST(nb_drivers, test_mcp4251_wiper_framing_and_clamping) {
  g_spi = MockSpiState{};
  nearlybench::drivers::Mcp4251Digipot pot;
  zassert_true(pot.Init(DEVICE_GET(mock_spi_dev)));
  // Safe startup zeroes both wiper 0 and wiper 1
  zassert_equal(g_spi.tx_count, 2);
  zassert_equal(g_spi.history[0][0], 0x00);
  zassert_equal(g_spi.history[0][1], 0x00);
  zassert_equal(g_spi.history[1][0], 0x10);
  zassert_equal(g_spi.history[1][1], 0x00);

  // Wiper 0 = 128 (0x00, 0x80)
  zassert_true(pot.SetWiper(0, 128));
  zassert_equal(g_spi.last_tx[0], 0x00);
  zassert_equal(g_spi.last_tx[1], 0x80);

  // Wiper 1 = 999 clamps to 256 -> D8=1 (0x11, 0x00)
  zassert_true(pot.SetWiper(1, 999));
  zassert_equal(g_spi.last_tx[0], 0x11);
  zassert_equal(g_spi.last_tx[1], 0x00);

  // Invalid channel rejected
  zassert_false(pot.SetWiper(2, 50));
}

// ============================================================================
// Suite 2: Real Zephyr NVS Calibration Persistence & CRC Corruption Rejection
// ============================================================================

ZTEST_SUITE(nb_nvs_storage, nullptr, nullptr, nullptr, nullptr, nullptr);

ZTEST(nb_nvs_storage, test_cal_storage_save_load_and_crc_tamper_detection) {
  zassert_true(nearlybench::storage::CalStorageInit(),
               "CalStorageInit must succeed on native_sim flash_simulator");

  nearlybench_v1_CalibrationData cal{};
  nearlybench::storage::FillDefaultCalibration(&cal);
  cal.ch1_gain_corr = 1.0125f;
  cal.ch2_offset_v = -0.0042f;
  cal.dmm_ohm_ref_corr = 0.9981f;

  zassert_true(nearlybench::storage::CalStorageSave(&cal), "CalStorageSave failed");
  uint32_t saved_crc = cal.crc32;
  zassert_not_equal(saved_crc, 0u);

  nearlybench_v1_CalibrationData loaded{};
  zassert_true(nearlybench::storage::CalStorageLoad(&loaded), "CalStorageLoad failed");
  zassert_true(loaded.valid);
  zassert_equal(loaded.crc32, saved_crc);
  zassert_true(std::fabs(loaded.ch1_gain_corr - 1.0125f) < 1e-6f);
  zassert_true(std::fabs(loaded.ch2_offset_v - (-0.0042f)) < 1e-6f);
  zassert_true(std::fabs(loaded.dmm_ohm_ref_corr - 0.9981f) < 1e-6f);

  // Verify ComputeCalibrationCrc detects any single-field bit flip
  loaded.v_pwr_gain_corr += 0.01f;
  zassert_not_equal(nearlybench::storage::ComputeCalibrationCrc(loaded), saved_crc);
}

// ============================================================================
// Suite 3: Virtual Bench HAL Safety, Power Budget, AWG LUT & Bus Pirate CLI
// ============================================================================

static void* HalSetup() {
  nearlybench::hal::Init();
  return nullptr;
}

ZTEST_SUITE(nb_hal_and_cli, nullptr, HalSetup, nullptr, nullptr, nullptr);

ZTEST(nb_hal_and_cli, test_30w_isolated_brick_power_cap_across_pd_contracts) {
  const uint32_t pd_watts[] = {15, 30, 45, 65};
  for (uint32_t w : pd_watts) {
    nearlybench_sim_v1_SimBenchConfig scfg = nearlybench_sim_v1_SimBenchConfig_init_zero;
    scfg.dut = nearlybench_sim_v1_VirtualDutType_DUT_RC_LOWPASS;
    scfg.r_ohms = 1000.0f;
    scfg.c_farads = 100e-9f;
    scfg.usb_pd_wattage_w = w;
    nearlybench_sim_v1_SimBenchState st{};
    zassert_true(nearlybench::hal::SimConfigureBench(scfg, &st));

    nearlybench_v1_PowerTelemetry tel{};
    nearlybench::hal::PsuGetTelemetry(&tel);
    zassert_true(tel.has_usb_pd);
    // Effective V_PWR budget must NEVER exceed the 26W net isolated DC-DC brick ceiling
    zassert_true(tel.usb_pd.effective_vpwr_budget_mw <= 26000u,
                 "V_PWR budget exceeded 26W isolated brick limit for %uW PD", w);
    if (w == 15) {
      zassert_true(tel.usb_pd.effective_vpwr_budget_mw <= 15000u,
                   "15W PD charger must cap V_PWR below 15W");
    }
  }
}

ZTEST(nb_hal_and_cli, test_awg_arbitrary_lut_and_ac_coupling) {
  // Switch to loopback DUT so CH1 and CH2 see AWG1 directly
  nearlybench_sim_v1_SimBenchConfig scfg = nearlybench_sim_v1_SimBenchConfig_init_zero;
  scfg.dut = nearlybench_sim_v1_VirtualDutType_DUT_LOOPBACK;
  scfg.usb_pd_wattage_w = 45;
  nearlybench_sim_v1_SimBenchState st{};
  zassert_true(nearlybench::hal::SimConfigureBench(scfg, &st));

  // Upload a constant high arbitrary LUT and verify Scope sees positive offset in DC
  // vs ~0V mean in AC coupling
  nearlybench_v1_ArbitraryBuffer arb = nearlybench_v1_ArbitraryBuffer_init_zero;
  arb.channel = 0;
  arb.samples_count = 64;
  for (int i = 0; i < 64; ++i) {
    arb.samples[i] = 1000;  // +1.0 V normalized arbitrary level
  }
  nearlybench_v1_AwgStatus awg_st{};
  nearlybench::hal::AwgUploadArbitrary(arb, &awg_st);
  zassert_true(awg_st.ok);

  nearlybench_v1_AwgChannelConfig awg_cfg = nearlybench_v1_AwgChannelConfig_init_zero;
  awg_cfg.channel = 0;
  awg_cfg.enabled = true;
  awg_cfg.waveform = nearlybench_v1_WaveformType_WAVEFORM_SINE;
  awg_cfg.frequency_hz = 1000.0f;
  awg_cfg.amplitude_vpp = 2.0f;
  awg_cfg.offset_v = 2.0f;  // Large +2V DC offset
  nearlybench::hal::AwgSetChannel(awg_cfg, &awg_st);

  // Configure CH1=DC coupling, CH2=AC coupling
  nearlybench_v1_ScopeConfig scope_cfg = nearlybench_v1_ScopeConfig_init_zero;
  scope_cfg.sample_rate_hz = 100000;
  scope_cfg.record_length = 256;
  scope_cfg.has_ch1 = true;
  scope_cfg.ch1.enabled = true;
  scope_cfg.ch1.coupling = nearlybench_v1_Coupling_COUPLING_DC;
  scope_cfg.ch1.vertical_scale_v_per_div = 1.0f;
  scope_cfg.has_ch2 = true;
  scope_cfg.ch2.enabled = true;
  scope_cfg.ch2.coupling = nearlybench_v1_Coupling_COUPLING_AC;
  scope_cfg.ch2.vertical_scale_v_per_div = 1.0f;
  nearlybench_v1_ScopeStatus scope_st{};
  nearlybench::hal::ScopeConfigure(scope_cfg, &scope_st);

  nearlybench_v1_CaptureRequest req = nearlybench_v1_CaptureRequest_init_zero;
  req.channel_mask = 3;
  req.num_samples = 256;
  nearlybench_v1_ScopeFrame frame{};
  nearlybench::hal::ScopeCaptureFrame(req, &frame);
  zassert_true(frame.has_ch1_stats && frame.has_ch2_stats);
  zassert_true(frame.ch1_stats.vmean_v > 1.5f, "DC-coupled CH1 should preserve +2V offset");
  zassert_true(std::fabs(frame.ch2_stats.vmean_v) < 0.35f,
               "AC-coupled CH2 should strip DC offset");
}

ZTEST(nb_hal_and_cli, test_internal_loopback_bypasses_dut_filter) {
  // Load heavily attenuating RC low-pass DUT (fc ~ 1.59 kHz)
  nearlybench_sim_v1_SimBenchConfig bcfg = nearlybench_sim_v1_SimBenchConfig_init_zero;
  bcfg.dut = nearlybench_sim_v1_VirtualDutType_DUT_RC_LOWPASS;
  bcfg.r_ohms = 1000.0f;
  bcfg.c_farads = 100e-9f;
  bcfg.noise_mv_rms = 1.0f;
  bcfg.usb_pd_wattage_w = 45;
  nearlybench_sim_v1_SimBenchState bst{};
  zassert_true(nearlybench::hal::SimConfigureBench(bcfg, &bst));

  // Drive AWG1 = 10 kHz 4 Vpp Sine (attenuated by RC DUT), AWG2 = 2 kHz 2 Vpp Triangle
  nearlybench_v1_AwgStatus awg_st{};
  nearlybench_v1_AwgChannelConfig a1 = nearlybench_v1_AwgChannelConfig_init_zero;
  a1.channel = 0;
  a1.enabled = true;
  a1.waveform = nearlybench_v1_WaveformType_WAVEFORM_SINE;
  a1.frequency_hz = 10000.0f;
  a1.amplitude_vpp = 4.0f;
  nearlybench::hal::AwgSetChannel(a1, &awg_st);

  nearlybench_v1_AwgChannelConfig a2 = nearlybench_v1_AwgChannelConfig_init_zero;
  a2.channel = 1;
  a2.enabled = true;
  a2.waveform = nearlybench_v1_WaveformType_WAVEFORM_TRIANGLE;
  a2.frequency_hz = 2000.0f;
  a2.amplitude_vpp = 2.0f;
  nearlybench::hal::AwgSetChannel(a2, &awg_st);

  nearlybench_v1_ScopeConfig scfg = nearlybench_v1_ScopeConfig_init_zero;
  scfg.sample_rate_hz = 200000;
  scfg.record_length = 256;
  scfg.has_ch1 = true;
  scfg.ch1.enabled = true;
  scfg.ch1.vertical_scale_v_per_div = 1.0f;
  scfg.has_ch2 = true;
  scfg.ch2.enabled = true;
  scfg.ch2.vertical_scale_v_per_div = 1.0f;
  scfg.internal_loopback = false;

  nearlybench_v1_ScopeStatus sst{};
  nearlybench::hal::ScopeConfigure(scfg, &sst);
  zassert_false(sst.internal_loopback);

  nearlybench_v1_CaptureRequest req = nearlybench_v1_CaptureRequest_init_zero;
  req.channel_mask = 3;
  req.num_samples = 256;
  nearlybench_v1_ScopeFrame ext_frame{};
  nearlybench::hal::ScopeCaptureFrame(req, &ext_frame);
  zassert_false(ext_frame.internal_loopback);
  zassert_true(ext_frame.ch2_stats.vpp_v < 1.1f,
               "External DUT mode must attenuate 10 kHz through 1.59 kHz RC lowpass");

  // Flip Internal Loopback ON -> CH2 must bypass RC filter and receive AWG2 (2 Vpp) directly
  scfg.internal_loopback = true;
  nearlybench::hal::ScopeConfigure(scfg, &sst);
  zassert_true(sst.internal_loopback);
  nearlybench_v1_ScopeFrame lb_frame{};
  nearlybench::hal::ScopeCaptureFrame(req, &lb_frame);
  zassert_true(lb_frame.internal_loopback);
  zassert_true(lb_frame.ch2_stats.vpp_v > 1.7f && lb_frame.ch2_stats.vpp_v < 2.3f,
               "Internal loopback must bypass DUT and capture AWG2 2.0 Vpp directly");

  // Restore external mode for subsequent tests
  scfg.internal_loopback = false;
  nearlybench::hal::ScopeConfigure(scfg, &sst);
}

ZTEST(nb_hal_and_cli, test_bist_and_fault_injection_isolation) {
  // Clean state -> all 11 BIST checks pass (incl. GPIO PU/PD, Walking-Bridge, Ext-Probe)
  nearlybench_sim_v1_FaultInjection no_faults = nearlybench_sim_v1_FaultInjection_init_zero;
  nearlybench_sim_v1_SimBenchState st{};
  zassert_true(nearlybench::hal::SimInjectFault(no_faults, &st));

  nearlybench_v1_SelfTestReport rep{};
  nearlybench::hal::RunSelfTest(&rep);
  zassert_true(rep.all_passed, "Clean BIST should pass all checks");
  zassert_equal(rep.checks_count, 11);

  // Inject damaged DIO polyfuse -> BIST must catch it
  nearlybench_sim_v1_FaultInjection bad_dio = nearlybench_sim_v1_FaultInjection_init_zero;
  bad_dio.dio_damaged_ptc = true;
  zassert_true(nearlybench::hal::SimInjectFault(bad_dio, &st));
  nearlybench::hal::RunSelfTest(&rep);
  zassert_false(rep.all_passed, "Damaged DIO PTC must fail BIST");

  // Clear faults
  zassert_true(nearlybench::hal::SimInjectFault(no_faults, &st));
}

ZTEST(nb_hal_and_cli, test_bus_pirate_cli_commands_and_small_buffer_safety) {
  char out[256] = {};
  zassert_true(nearlybench::bus_pirate::ExecuteLine("?", out, sizeof(out)));
  zassert_true(std::strstr(out, "Commands") != nullptr || std::strlen(out) > 10);

  zassert_true(nearlybench::bus_pirate::ExecuteLine("m i2c", out, sizeof(out)));
  zassert_true(nearlybench::bus_pirate::ExecuteLine("[0x08 r:2]", out, sizeof(out)));
  zassert_true(std::strstr(out, "HUSB238") != nullptr);

  zassert_true(nearlybench::bus_pirate::ExecuteLine("vref 1.8", out, sizeof(out)));
  zassert_true(nearlybench::bus_pirate::ExecuteLine("vref 3.3", out, sizeof(out)));

  // Unknown command must return false cleanly
  zassert_false(nearlybench::bus_pirate::ExecuteLine("nonexistent_cmd_xyz", out, sizeof(out)));

  // Tiny buffer must safely truncate with null terminator (verified under ASan)
  char tiny[8] = {};
  (void)nearlybench::bus_pirate::ExecuteLine("?", tiny, sizeof(tiny));
  zassert_equal(tiny[sizeof(tiny) - 1], '\0');
}

ZTEST(nb_hal_and_cli, test_cmsis_dap_probe_reset_flash_and_fault_detection) {
  // Enable CMSIS-DAP mode on DIO0-2
  nearlybench_v1_DapConfig dcfg = nearlybench_v1_DapConfig_init_zero;
  dcfg.enabled = true;
  dcfg.swd_clock_hz = 2000000;
  dcfg.vref = nearlybench_v1_VrefLevel_VREF_3V3;
  dcfg.target_uart_bridge = true;
  nearlybench_v1_DapTargetInfo info{};
  nearlybench::hal::DapConfigure(dcfg, &info);
  zassert_true(info.enabled);
  zassert_true(info.connected);
  zassert_equal(info.dpidr, 0x2BA01477u);
  zassert_equal(info.flash_size_kb, 128u);

  // Reset & halt target
  nearlybench_v1_DapResetRequest rreq = nearlybench_v1_DapResetRequest_init_zero;
  rreq.halt_after_reset = true;
  nearlybench::hal::DapResetTarget(rreq, &info);
  zassert_true(info.halted);
  zassert_false(info.in_reset);

  // Flash chunk with CRC-32 verification
  nearlybench_v1_DapFlashRequest freq = nearlybench_v1_DapFlashRequest_init_zero;
  freq.address = 0x08000000u;
  freq.erase_first = true;
  freq.verify = true;
  freq.data.size = 8;
  for (uint8_t i = 0; i < 8; ++i) freq.data.bytes[i] = static_cast<uint8_t>(0xA0u + i);
  nearlybench_v1_DapFlashResponse fresp{};
  nearlybench::hal::DapFlashChunk(freq, &fresp);
  zassert_true(fresp.ok);
  zassert_equal(fresp.bytes_written, 8u);
  zassert_not_equal(fresp.crc32, 0u);

  // Inject damaged DIO PTC -> SWD probe must detect fault cleanly
  nearlybench_sim_v1_FaultInjection bad_dio = nearlybench_sim_v1_FaultInjection_init_zero;
  bad_dio.dio_damaged_ptc = true;
  nearlybench_sim_v1_SimBenchState st{};
  zassert_true(nearlybench::hal::SimInjectFault(bad_dio, &st));
  nearlybench::hal::DapProbeTarget(&info);
  zassert_false(info.connected);

  // Restore clean state & disable CMSIS-DAP
  nearlybench_sim_v1_FaultInjection clean = nearlybench_sim_v1_FaultInjection_init_zero;
  zassert_true(nearlybench::hal::SimInjectFault(clean, &st));
  dcfg.enabled = false;
  nearlybench::hal::DapConfigure(dcfg, &info);
  zassert_false(info.enabled);
}

ZTEST(nb_hal_and_cli, test_usb_5v_reduced_power_mode_lockout_and_recovery) {
  // Simulate plugging into a 5V-only student laptop port (5W)
  nearlybench_sim_v1_SimBenchConfig scfg = nearlybench_sim_v1_SimBenchConfig_init_zero;
  scfg.dut = nearlybench_sim_v1_VirtualDutType_DUT_RC_LOWPASS;
  scfg.r_ohms = 1000.0f;
  scfg.c_farads = 100e-9f;
  scfg.usb_pd_wattage_w = 5;
  nearlybench_sim_v1_SimBenchState st{};
  zassert_true(nearlybench::hal::SimConfigureBench(scfg, &st));

  // Attempting to enable PSU rails must be locked out safely
  nearlybench_v1_RailSetpoints sp = nearlybench_v1_RailSetpoints_init_zero;
  sp.has_v_plus = true;
  sp.v_plus = {true, 5.0f, 200.0f};
  sp.has_v_pwr = true;
  sp.v_pwr = {true, 12.0f, 1000.0f};
  nearlybench_v1_PowerTelemetry tel{};
  nearlybench::hal::PsuSetRails(sp, &tel);
  zassert_equal(tel.usb_pd.power_mode,
                nearlybench_v1_PowerMode_POWER_MODE_USB_5V_REDUCED);
  zassert_false(tel.usb_pd.rail_24v_present);
  zassert_true(tel.usb_pd.high_power_rails_locked);
  zassert_equal(tel.usb_pd.effective_vpwr_budget_mw, 0u);
  zassert_false(tel.v_plus.enabled, "V+ must stay locked OFF in 5V USB mode");
  zassert_false(tel.v_pwr.enabled, "V_PWR must stay locked OFF in 5V USB mode");

  // AWG ±5V enable must also report locked in 5V mode
  nearlybench_v1_AwgChannelConfig awg_cfg = nearlybench_v1_AwgChannelConfig_init_zero;
  awg_cfg.channel = 0;
  awg_cfg.enabled = true;
  awg_cfg.amplitude_vpp = 2.0f;
  nearlybench_v1_AwgStatus awg_st{};
  nearlybench::hal::AwgSetChannel(awg_cfg, &awg_st);
  zassert_false(awg_st.ok, "AWG enable should be rejected in 5V USB reduced mode");

  // Meanwhile Scope, DMM, and FirmwareService remain fully operational!
  nearlybench_v1_DmmReading dmm{};
  nearlybench::hal::DmmMeasure(&dmm);
  zassert_true(dmm.unit[0] != '\0');
  nearlybench_v1_FirmwareInfo fw{};
  nearlybench::hal::FwGetInfo(&fw);
  zassert_true(fw.qspi_present);
  zassert_equal(fw.qspi_size_kb, 8192u);

  // Restore 45W USB-PD -> full power mode resumes
  scfg.usb_pd_wattage_w = 45;
  zassert_true(nearlybench::hal::SimConfigureBench(scfg, &st));
  nearlybench::hal::PsuGetTelemetry(&tel);
  zassert_equal(tel.usb_pd.power_mode,
                nearlybench_v1_PowerMode_POWER_MODE_PD_FULL);
  zassert_true(tel.usb_pd.rail_24v_present);
  zassert_false(tel.usb_pd.high_power_rails_locked);
  zassert_true(tel.v_plus.enabled, "V+ should unlock once USB-PD >=12V is present");
}

ZTEST(nb_hal_and_cli, test_firmware_ota_rpc_mcuboot_flow_and_qspi_msc) {
  nearlybench_v1_FirmwareInfo info{};
  nearlybench::hal::FwGetInfo(&info);
  zassert_true(info.mcuboot_enabled);
  zassert_true(info.qspi_present);
  zassert_equal(info.slot_size_kb, 960u);

  // Build 16-byte mock signed image and compute expected CRC-32
  uint8_t img[16];
  for (uint8_t i = 0; i < sizeof(img); ++i) img[i] = static_cast<uint8_t>(0x30u + i);
  uint32_t expected_crc = crc32_ieee(img, sizeof(img));

  nearlybench_v1_FirmwareBeginRequest breq = nearlybench_v1_FirmwareBeginRequest_init_zero;
  breq.total_bytes = sizeof(img);
  breq.expected_crc32 = expected_crc;
  std::strncpy(breq.target_version, "0.2.0-test", sizeof(breq.target_version) - 1);
  breq.target = nearlybench_v1_FirmwareStagingTarget_STAGING_INTERNAL_SLOT1;
  nearlybench_v1_FirmwareOperationStatus fst{};
  nearlybench::hal::FwBeginUpdate(breq, &fst);
  zassert_true(fst.ok);
  zassert_equal(fst.state, nearlybench_v1_FirmwareUpdateState_FW_STATE_RECEIVING);

  // Out-of-order offset must be rejected
  nearlybench_v1_FirmwareChunkRequest bad_chunk = nearlybench_v1_FirmwareChunkRequest_init_zero;
  bad_chunk.offset = 8;
  bad_chunk.data.size = 8;
  nearlybench::hal::FwWriteChunk(bad_chunk, &fst);
  zassert_false(fst.ok);

  // Stream two contiguous 8-byte chunks
  for (uint32_t off = 0; off < sizeof(img); off += 8) {
    nearlybench_v1_FirmwareChunkRequest ch = nearlybench_v1_FirmwareChunkRequest_init_zero;
    ch.offset = off;
    ch.data.size = 8;
    std::memcpy(ch.data.bytes, img + off, 8);
    nearlybench::hal::FwWriteChunk(ch, &fst);
    zassert_true(fst.ok);
  }
  zassert_equal(fst.bytes_staged, sizeof(img));
  zassert_equal(fst.running_crc32, expected_crc);

  // Finalize with MCUboot test swap -> enters TEST_BOOT_UNCONFIRMED
  nearlybench_v1_FirmwareFinalizeRequest fin = nearlybench_v1_FirmwareFinalizeRequest_init_zero;
  fin.reboot_immediately = true;
  fin.test_upgrade = true;
  nearlybench::hal::FwFinalizeAndReboot(fin, &fst);
  zassert_true(fst.ok);
  zassert_equal(fst.state,
                nearlybench_v1_FirmwareUpdateState_FW_STATE_TEST_BOOT_UNCONFIRMED);

  // Confirm image -> disarms rollback
  nearlybench::hal::FwConfirmImage(&fst);
  zassert_true(fst.ok);
  zassert_equal(fst.state, nearlybench_v1_FirmwareUpdateState_FW_STATE_CONFIRMED);
  nearlybench::hal::FwGetInfo(&info);
  zassert_true(info.image_confirmed);
  zassert_str_equal(info.active_version, "0.2.0-test");

  // Toggle QSPI USB Mass Storage staging mode on and back off
  nearlybench_v1_FirmwareMscRequest msc = nearlybench_v1_FirmwareMscRequest_init_zero;
  msc.enable = true;
  nearlybench::hal::FwEnterMassStorageMode(msc, &fst);
  zassert_true(fst.ok);
  zassert_equal(fst.state, nearlybench_v1_FirmwareUpdateState_FW_STATE_MSC_MODE_ACTIVE);
  msc.enable = false;
  nearlybench::hal::FwEnterMassStorageMode(msc, &fst);
  zassert_true(fst.ok);
  zassert_equal(fst.state, nearlybench_v1_FirmwareUpdateState_FW_STATE_CONFIRMED);
}

ZTEST(nb_hal_and_cli, test_scope_trigger_edges_hysteresis_and_holdoff) {
  // 1. Rising, Falling, and Either edge accuracy with 25% pre-trigger on 64-sample output
  float wave[256];
  for (int i = 0; i < 256; ++i) {
    // Low (-1V) for [0..39], High (+1V) for [40..79], Low (-1V) for [80..119], High (+1V) [120..255]
    wave[i] = ((i >= 40 && i < 80) || i >= 120) ? 1.0f : -1.0f;
  }

  nearlybench_v1_TriggerSettings cfg = nearlybench_v1_TriggerSettings_init_zero;
  cfg.mode = nearlybench_v1_TriggerMode_TRIGGER_NORMAL;
  cfg.edge = nearlybench_v1_TriggerEdge_TRIGGER_RISING;
  cfg.level_v = 0.0f;
  cfg.pre_trigger_percent = 25.0f;  // 16 samples pre-trigger
  bool armed = true;

  auto r = nearlybench::hal::EvaluateScopeTrigger(wave, 256, 64, 100000, cfg, &armed);
  zassert_true(r.triggered && r.emit_samples);
  zassert_equal(r.trigger_index, 16u);
  zassert_equal(r.slice_start, 40u - 16u);

  cfg.edge = nearlybench_v1_TriggerEdge_TRIGGER_FALLING;
  auto f = nearlybench::hal::EvaluateScopeTrigger(wave, 256, 64, 100000, cfg, &armed);
  zassert_true(f.triggered && f.emit_samples);
  zassert_equal(f.trigger_index, 16u);
  zassert_equal(f.slice_start, 80u - 16u);

  // Waveform that drops first at i=45 then rises at i=90 -> EITHER catches i=45
  for (int i = 0; i < 256; ++i) {
    wave[i] = (i < 45 || i >= 90) ? 1.0f : -1.0f;
  }
  cfg.edge = nearlybench_v1_TriggerEdge_TRIGGER_EITHER;
  auto e = nearlybench::hal::EvaluateScopeTrigger(wave, 256, 64, 100000, cfg, &armed);
  zassert_true(e.triggered && e.emit_samples);
  zassert_equal(e.slice_start, 45u - 16u);

  // 2. Schmitt hysteresis rejects small noise (+/-0.015 V) hovering across level_v=0.0 V
  for (int i = 0; i < 256; ++i) {
    wave[i] = (i % 2 == 0) ? -0.015f : 0.015f;
  }
  cfg.edge = nearlybench_v1_TriggerEdge_TRIGGER_RISING;
  cfg.hysteresis_v = 0.030f;
  auto noisy = nearlybench::hal::EvaluateScopeTrigger(wave, 256, 64, 100000, cfg, &armed);
  zassert_false(noisy.triggered, "Schmitt hysteresis must reject sub-threshold noise");
  zassert_false(noisy.emit_samples);

  // 3. Holdoff burst-start locking: burst1 pulses at i=20,40,60; quiet gap; burst2 at i=180
  for (int i = 0; i < 256; ++i) wave[i] = -1.0f;
  const int pulses[] = {20, 40, 60, 180, 200};
  for (int p : pulses) {
    for (int k = 0; k < 6; ++k) wave[p + k] = 1.0f;
  }
  cfg.hysteresis_v = 0.05f;
  cfg.holdoff_s = 0.0008f;  // 80 samples @ 100 kSPS
  auto h = nearlybench::hal::EvaluateScopeTrigger(wave, 256, 64, 100000, cfg, &armed);
  zassert_true(h.triggered && h.emit_samples);
  zassert_equal(h.slice_start, 180u - 16u, "Holdoff must lock onto burst 2 start at i=180");
}

ZTEST(nb_hal_and_cli, test_scope_trigger_modes_auto_normal_single_and_source) {
  // Drive AWG1 = 2 kHz 2 Vpp Sine, AWG2 = 2 kHz 2 Vpp Square in internal loopback
  nearlybench_v1_AwgStatus awg_st{};
  nearlybench_v1_AwgChannelConfig a1 = nearlybench_v1_AwgChannelConfig_init_zero;
  a1.channel = 0;
  a1.enabled = true;
  a1.waveform = nearlybench_v1_WaveformType_WAVEFORM_SINE;
  a1.frequency_hz = 2000.0f;
  a1.amplitude_vpp = 2.0f;
  nearlybench::hal::AwgSetChannel(a1, &awg_st);

  nearlybench_v1_AwgChannelConfig a2 = nearlybench_v1_AwgChannelConfig_init_zero;
  a2.channel = 1;
  a2.enabled = true;
  a2.waveform = nearlybench_v1_WaveformType_WAVEFORM_SQUARE;
  a2.frequency_hz = 2000.0f;
  a2.amplitude_vpp = 2.0f;
  nearlybench::hal::AwgSetChannel(a2, &awg_st);

  auto make_cfg = [](nearlybench_v1_TriggerMode mode, nearlybench_v1_TriggerEdge edge,
                     uint32_t src, float level_v) {
    nearlybench_v1_ScopeConfig c = nearlybench_v1_ScopeConfig_init_zero;
    c.sample_rate_hz = 100000;
    c.record_length = 128;
    c.internal_loopback = true;
    c.has_ch1 = true;
    c.ch1.enabled = true;
    c.ch1.vertical_scale_v_per_div = 1.0f;
    c.has_ch2 = true;
    c.ch2.enabled = true;
    c.ch2.vertical_scale_v_per_div = 1.0f;
    c.has_trigger = true;
    c.trigger.mode = mode;
    c.trigger.edge = edge;
    c.trigger.source_channel = src;
    c.trigger.level_v = level_v;
    c.trigger.pre_trigger_percent = 25.0f;  // idx = 32 of 128
    return c;
  };

  nearlybench_v1_ScopeStatus sst{};
  nearlybench_v1_CaptureRequest req = nearlybench_v1_CaptureRequest_init_zero;
  req.channel_mask = 3;
  req.num_samples = 128;
  nearlybench_v1_ScopeFrame fr{};

  // AUTO out-of-range (+3.0 V > +1.0 V peak) -> triggered=false, emits 128 samples
  nearlybench::hal::ScopeConfigure(
      make_cfg(nearlybench_v1_TriggerMode_TRIGGER_AUTO,
               nearlybench_v1_TriggerEdge_TRIGGER_RISING, 0, 3.0f),
      &sst);
  nearlybench::hal::ScopeCaptureFrame(req, &fr);
  zassert_false(fr.triggered);
  zassert_equal(fr.ch1_samples.size, 128u);

  // NORMAL out-of-range -> triggered=false, emits 0 samples (WAIT)
  nearlybench::hal::ScopeConfigure(
      make_cfg(nearlybench_v1_TriggerMode_TRIGGER_NORMAL,
               nearlybench_v1_TriggerEdge_TRIGGER_RISING, 0, 3.0f),
      &sst);
  nearlybench::hal::ScopeCaptureFrame(req, &fr);
  zassert_false(fr.triggered);
  zassert_equal(fr.ch1_samples.size, 0u);

  // NORMAL valid rising on CH1 @ 0V -> triggered=true, trigger_index=32, positive slope
  nearlybench::hal::ScopeConfigure(
      make_cfg(nearlybench_v1_TriggerMode_TRIGGER_NORMAL,
               nearlybench_v1_TriggerEdge_TRIGGER_RISING, 0, 0.0f),
      &sst);
  nearlybench::hal::ScopeCaptureFrame(req, &fr);
  zassert_true(fr.triggered);
  zassert_equal(fr.trigger_index, 32u);
  zassert_equal(fr.ch1_samples.size, 128u);
  const float v_before = static_cast<int8_t>(fr.ch1_samples.bytes[30]) * fr.ch1_volts_per_lsb;
  const float v_after = static_cast<int8_t>(fr.ch1_samples.bytes[34]) * fr.ch1_volts_per_lsb;
  zassert_true(v_after > v_before, "Rising trigger must produce positive slope across t=0");

  // NORMAL valid falling on CH2 @ 0V -> negative slope on CH2
  nearlybench::hal::ScopeConfigure(
      make_cfg(nearlybench_v1_TriggerMode_TRIGGER_NORMAL,
               nearlybench_v1_TriggerEdge_TRIGGER_FALLING, 1, 0.0f),
      &sst);
  nearlybench::hal::ScopeCaptureFrame(req, &fr);
  zassert_true(fr.triggered);
  zassert_equal(fr.trigger_index, 32u);
  const float c2_before = static_cast<int8_t>(fr.ch2_samples.bytes[30]) * fr.ch2_volts_per_lsb;
  const float c2_after = static_cast<int8_t>(fr.ch2_samples.bytes[34]) * fr.ch2_volts_per_lsb;
  zassert_true(c2_after < c2_before, "CH2 falling trigger must produce negative slope across t=0");

  // SINGLE: 1st capture locks & disarms; 2nd capture returns 0 samples; re-arm locks again
  auto single_cfg = make_cfg(nearlybench_v1_TriggerMode_TRIGGER_SINGLE,
                             nearlybench_v1_TriggerEdge_TRIGGER_RISING, 0, 0.0f);
  nearlybench::hal::ScopeConfigure(single_cfg, &sst);
  nearlybench::hal::ScopeCaptureFrame(req, &fr);
  zassert_true(fr.triggered);
  zassert_equal(fr.ch1_samples.size, 128u);

  nearlybench::hal::ScopeCaptureFrame(req, &fr);
  zassert_false(fr.triggered);
  zassert_equal(fr.ch1_samples.size, 0u);

  nearlybench::hal::ScopeConfigure(single_cfg, &sst);  // Re-arm
  nearlybench::hal::ScopeCaptureFrame(req, &fr);
  zassert_true(fr.triggered);
  zassert_equal(fr.ch1_samples.size, 128u);
}

ZTEST(nb_hal_and_cli, test_gpio_bist_clean_stuck_bridge_tristate_and_level_shifter) {
  struct MockPinBank {
    nearlybench::hal::GpioPinMode mode[8]{};
    uint8_t float_charge = 0;
    uint8_t stuck_gnd = 0;
    uint8_t stuck_vcc = 0;
    uint8_t leak_low_float = 0;  // Simulates pin that fails tri-state high charge-hold
    int8_t bridge_a = -1;
    int8_t bridge_b = -1;
    bool oe_tristate = true;
    bool bside_pullup = false;
    uint8_t bside_open_mask = 0;  // Simulates broken SN74LVC4T245 / open PTC on B-side
  };

  auto make_ops = [](MockPinBank* b) {
    nearlybench::hal::LevelShifterBistOps ls{};
    ls.a_side.ctx = b;
    ls.a_side.set_mode = [](void* ctx, uint8_t pin, nearlybench::hal::GpioPinMode m) {
      auto* s = static_cast<MockPinBank*>(ctx);
      if (pin >= 8u) return;
      if (m == nearlybench::hal::GpioPinMode::kOutputHigh) {
        s->float_charge |= static_cast<uint8_t>(1u << pin);
      } else if (m == nearlybench::hal::GpioPinMode::kOutputLow) {
        s->float_charge &= static_cast<uint8_t>(~(1u << pin));
      }
      s->mode[pin] = m;
    };
    ls.a_side.read_all = [](void* ctx) -> uint16_t {
      auto* s = static_cast<MockPinBank*>(ctx);
      // When SN74LVC4T245 is enabled (OE#=LOW, B->A), B-side 4.7k/100k drives A-side
      if (!s->oe_tristate) {
        uint16_t bval = s->bside_pullup ? static_cast<uint16_t>(0xFFu & ~s->bside_open_mask) : 0u;
        return static_cast<uint16_t>((bval & ~s->stuck_gnd) | s->stuck_vcc);
      }
      uint16_t out = 0u;
      for (uint8_t i = 0; i < 8u; ++i) {
        bool hi = false;
        switch (s->mode[i]) {
          case nearlybench::hal::GpioPinMode::kOutputHigh:
          case nearlybench::hal::GpioPinMode::kInputPullUp:
            hi = true;
            break;
          case nearlybench::hal::GpioPinMode::kOutputLow:
          case nearlybench::hal::GpioPinMode::kInputPullDown:
            hi = false;
            break;
          case nearlybench::hal::GpioPinMode::kInputFloating:
            hi = (((s->float_charge >> i) & 1u) != 0u) && (((s->leak_low_float >> i) & 1u) == 0u);
            break;
        }
        if ((s->stuck_gnd >> i) & 1u) hi = false;
        if ((s->stuck_vcc >> i) & 1u) hi = true;
        if (hi) out |= static_cast<uint16_t>(1u << i);
      }
      // Apply resistive/direct solder bridge between bridge_a and bridge_b (strong output wins)
      if (s->bridge_a >= 0 && s->bridge_b >= 0) {
        const uint8_t a = static_cast<uint8_t>(s->bridge_a);
        const uint8_t bb = static_cast<uint8_t>(s->bridge_b);
        const bool a_out = (s->mode[a] == nearlybench::hal::GpioPinMode::kOutputHigh ||
                            s->mode[a] == nearlybench::hal::GpioPinMode::kOutputLow);
        const bool b_out = (s->mode[bb] == nearlybench::hal::GpioPinMode::kOutputHigh ||
                            s->mode[bb] == nearlybench::hal::GpioPinMode::kOutputLow);
        if (a_out && !b_out) {
          const bool v = (s->mode[a] == nearlybench::hal::GpioPinMode::kOutputHigh);
          if (v) out |= static_cast<uint16_t>(1u << bb);
          else out &= static_cast<uint16_t>(~(1u << bb));
        } else if (b_out && !a_out) {
          const bool v = (s->mode[bb] == nearlybench::hal::GpioPinMode::kOutputHigh);
          if (v) out |= static_cast<uint16_t>(1u << a);
          else out &= static_cast<uint16_t>(~(1u << a));
        }
      }
      return out;
    };
    ls.set_oe_tristate = [](void* ctx, bool tri) {
      static_cast<MockPinBank*>(ctx)->oe_tristate = tri;
    };
    ls.set_bside_pullup = [](void* ctx, bool en) {
      static_cast<MockPinBank*>(ctx)->bside_pullup = en;
    };
    return ls;
  };

  // 1. Healthy 8-pin bank + healthy Rev1 SN74LVC4T245 level shifter -> 100% PASS
  MockPinBank clean{};
  auto ls_clean = nearlybench::hal::RunLevelShifterBist(make_ops(&clean), 8u);
  zassert_true(ls_clean.all_ok());
  zassert_equal(ls_clean.a_side.pullup_read, 0xFFu);
  zassert_equal(ls_clean.a_side.pulldown_read, 0x00u);
  zassert_equal(ls_clean.b_side_low_read, 0x00u);
  zassert_equal(ls_clean.b_side_high_read, 0xFFu);

  // 2. Pin 3 shorted to GND -> stuck_low_mask == (1 << 3)
  MockPinBank gnd_short{};
  gnd_short.stuck_gnd = (1u << 3);
  auto r_gnd = nearlybench::hal::RunGpioPinBankBist(make_ops(&gnd_short).a_side, 8u);
  zassert_false(r_gnd.pupd_ok);
  zassert_equal(r_gnd.stuck_low_mask, (1u << 3));

  // 3. Pin 5 shorted to VCC -> stuck_high_mask == (1 << 5)
  MockPinBank vcc_short{};
  vcc_short.stuck_vcc = (1u << 5);
  auto r_vcc = nearlybench::hal::RunGpioPinBankBist(make_ops(&vcc_short).a_side, 8u);
  zassert_false(r_vcc.pupd_ok);
  zassert_equal(r_vcc.stuck_high_mask, (1u << 5));

  // 4. Solder bridge between Pin 2 and Pin 3 -> PU/PD passes, Walking-1/0 pinpoints 2<->3!
  MockPinBank bridged{};
  bridged.bridge_a = 2;
  bridged.bridge_b = 3;
  auto r_br = nearlybench::hal::RunGpioPinBankBist(make_ops(&bridged).a_side, 8u);
  zassert_true(r_br.pupd_ok);
  zassert_false(r_br.bridge_ok);
  zassert_equal(r_br.bridge_pin_a, 2);
  zassert_equal(r_br.bridge_pin_b, 3);

  // 5. Leaky/clamped tri-state pin 6 -> tristate_fail_mask == (1 << 6)
  MockPinBank leaky{};
  leaky.leak_low_float = (1u << 6);
  auto r_leak = nearlybench::hal::RunGpioPinBankBist(make_ops(&leaky).a_side, 8u);
  zassert_true(r_leak.pupd_ok && r_leak.bridge_ok);
  zassert_false(r_leak.tristate_ok);
  zassert_equal(r_leak.tristate_fail_mask, (1u << 6));

  // 6. Open B-side PTC on DIO1 -> A-side passes, B-side switchable 4.7k pull-up catches DIO1!
  MockPinBank open_ptc{};
  open_ptc.bside_open_mask = (1u << 1);
  auto ls_ptc = nearlybench::hal::RunLevelShifterBist(make_ops(&open_ptc), 8u);
  zassert_true(ls_ptc.a_side.all_ok());
  zassert_false(ls_ptc.b_side_ok);
  zassert_equal(ls_ptc.b_side_high_read, 0xFDu);
}
