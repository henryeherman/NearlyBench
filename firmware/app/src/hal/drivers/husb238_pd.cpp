// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

#include "hal/drivers/husb238_pd.h"

#include <zephyr/drivers/i2c.h>
#include <zephyr/logging/log.h>

LOG_MODULE_REGISTER(nb_husb238, LOG_LEVEL_INF);

namespace nearlybench::drivers {

namespace {

// HUSB238 register map (per Hynetek HUSB238 datasheet / Adafruit PID 5807)
constexpr uint8_t kRegPdStatus0 = 0x00;
constexpr uint8_t kRegPdStatus1 = 0x01;
constexpr uint8_t kRegSrcPdo5v = 0x02;
constexpr uint8_t kRegSrcPdo9v = 0x03;
constexpr uint8_t kRegSrcPdo12v = 0x04;
constexpr uint8_t kRegSrcPdo15v = 0x05;
constexpr uint8_t kRegSrcPdo18v = 0x06;
constexpr uint8_t kRegSrcPdo20v = 0x07;
constexpr uint8_t kRegSrcPdoSelect = 0x08;
constexpr uint8_t kRegGoCommand = 0x09;

constexpr uint8_t kGoRequestPdo = 0x01;
constexpr uint8_t kPdoDetectedBit = 0x80;

// Current lookup table (mA) indexed by 4-bit SRC_CURRENT field
constexpr uint16_t kCurrentTableMa[16] = {
    500,  700,  1000, 1250, 1500, 1750, 2000, 2250,
    2500, 2750, 3000, 3250, 3500, 4000, 4500, 5000,
};

uint32_t DecodePdVoltageMv(uint8_t code) {
  switch (code) {
    case 0x01: return 5000;
    case 0x02: return 9000;
    case 0x03: return 12000;
    case 0x04: return 15000;
    case 0x05: return 18000;
    case 0x06: return 20000;
    default: return 5000;
  }
}

uint8_t VoltageMvToPdoSelect(uint32_t mv) {
  switch (mv) {
    case 20000: return 0xA0;
    case 18000: return 0x90;
    case 15000: return 0x80;
    case 12000: return 0x30;
    case 9000: return 0x20;
    default: return 0x10;
  }
}

}  // namespace

bool Husb238Pd::Init(const struct device* i2c_dev, uint32_t max_mv) {
  i2c_ = i2c_dev;
  present_ = false;
  if (!i2c_ || !device_is_ready(i2c_)) {
    LOG_WRN("HUSB238 I2C bus not ready");
    return false;
  }

  uint8_t st0 = 0;
  int rc = i2c_reg_read_byte(i2c_, kI2cAddr, kRegPdStatus0, &st0);
  if (rc != 0) {
    LOG_WRN("HUSB238 not detected at 0x%02x (rc=%d); defaulting to 5V budget",
            kI2cAddr, rc);
    return false;
  }
  present_ = true;

  // Probe advertised PDOs from highest to lowest and request best fit <= max_mv
  struct PdoEntry {
    uint8_t reg;
    uint32_t mv;
  };
  constexpr PdoEntry kCandidates[] = {
      {kRegSrcPdo20v, 20000}, {kRegSrcPdo18v, 18000}, {kRegSrcPdo15v, 15000},
      {kRegSrcPdo12v, 12000}, {kRegSrcPdo9v, 9000},   {kRegSrcPdo5v, 5000},
  };
  for (const auto& c : kCandidates) {
    if (c.mv > max_mv) continue;
    uint8_t val = 0;
    if (i2c_reg_read_byte(i2c_, kI2cAddr, c.reg, &val) == 0 &&
        (val & kPdoDetectedBit) != 0) {
      LOG_INF("HUSB238 selecting %u mV PDO (max %u mA)",
              static_cast<unsigned>(c.mv),
              static_cast<unsigned>(kCurrentTableMa[val & 0x0F]));
      (void)RequestVoltageMv(c.mv);
      break;
    }
  }
  return true;
}

bool Husb238Pd::RequestVoltageMv(uint32_t target_mv) const {
  if (!present_ || !i2c_) return false;
  uint8_t sel = VoltageMvToPdoSelect(target_mv);
  if (i2c_reg_write_byte(i2c_, kI2cAddr, kRegSrcPdoSelect, sel) != 0) {
    return false;
  }
  return i2c_reg_write_byte(i2c_, kI2cAddr, kRegGoCommand, kGoRequestPdo) == 0;
}

bool Husb238Pd::ReadStatus(Husb238Status* out) const {
  *out = Husb238Status{};
  if (!present_ || !i2c_) {
    return false;
  }

  uint8_t st[2] = {0, 0};
  if (i2c_burst_read(i2c_, kI2cAddr, kRegPdStatus0, st, sizeof(st)) != 0) {
    return false;
  }

  out->present = true;
  out->attached = (st[1] & 0x40) != 0;
  uint8_t v_code = (st[0] >> 4) & 0x0F;
  uint8_t c_code = st[0] & 0x0F;
  out->negotiated_mv = DecodePdVoltageMv(v_code);
  out->max_current_ma = kCurrentTableMa[c_code];
  out->negotiated_mw = (out->negotiated_mv / 1000u) * out->max_current_ma;
  return true;
}

}  // namespace nearlybench::drivers
