// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

#include "hal/drivers/ina219_mon.h"

#include <zephyr/drivers/i2c.h>
#include <zephyr/logging/log.h>
#include <zephyr/sys/byteorder.h>

#include <cmath>

LOG_MODULE_REGISTER(nb_ina219, LOG_LEVEL_INF);

namespace nearlybench::drivers {

namespace {

constexpr uint8_t kRegConfig = 0x00;
constexpr uint8_t kRegShuntVoltage = 0x01;
constexpr uint8_t kRegBusVoltage = 0x02;

// 32V range, ±320mV PGA (/8), 12-bit bus & shunt ADC, continuous shunt+bus
constexpr uint16_t kDefaultConfig = 0x399Fu;

bool ReadReg16Be(const struct device* i2c, uint8_t addr, uint8_t reg, uint16_t* out) {
  uint8_t raw[2] = {0, 0};
  if (i2c_burst_read(i2c, addr, reg, raw, sizeof(raw)) != 0) {
    return false;
  }
  *out = sys_get_be16(raw);
  return true;
}

bool WriteReg16Be(const struct device* i2c, uint8_t addr, uint8_t reg, uint16_t val) {
  uint8_t buf[3];
  buf[0] = reg;
  sys_put_be16(val, &buf[1]);
  return i2c_write(i2c, buf, sizeof(buf), addr) == 0;
}

}  // namespace

bool Ina219Monitor::Init(const struct device* i2c_dev, uint8_t i2c_addr,
                         float shunt_ohms) {
  i2c_ = i2c_dev;
  addr_ = i2c_addr;
  shunt_ohms_ = (shunt_ohms > 0.001f) ? shunt_ohms : 0.1f;
  present_ = false;

  if (!i2c_ || !device_is_ready(i2c_)) {
    return false;
  }
  if (!WriteReg16Be(i2c_, addr_, kRegConfig, kDefaultConfig)) {
    LOG_WRN("INA219 not detected at 0x%02x", addr_);
    return false;
  }
  present_ = true;
  LOG_INF("INA219 online at 0x%02x (Rshunt=%.3f Ohm)", addr_,
          static_cast<double>(shunt_ohms_));
  return true;
}

bool Ina219Monitor::Read(Ina219Sample* out) const {
  *out = Ina219Sample{};
  if (!present_ || !i2c_) return false;

  uint16_t raw_shunt = 0;
  uint16_t raw_bus = 0;
  if (!ReadReg16Be(i2c_, addr_, kRegShuntVoltage, &raw_shunt) ||
      !ReadReg16Be(i2c_, addr_, kRegBusVoltage, &raw_bus)) {
    return false;
  }

  // Shunt LSB = 10 uV (signed 16-bit); Bus LSB = 4 mV (bits 15..3)
  float shunt_v = static_cast<float>(static_cast<int16_t>(raw_shunt)) * 10e-6f;
  float bus_v = static_cast<float>(raw_bus >> 3) * 0.004f;
  float current_ma = (shunt_v / shunt_ohms_) * 1000.0f;

  out->valid = true;
  out->bus_voltage_v = bus_v;
  out->current_ma = current_ma;
  out->power_mw = std::fabs(bus_v * current_ma);
  return true;
}

}  // namespace nearlybench::drivers
