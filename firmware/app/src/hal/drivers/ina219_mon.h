// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// TI INA219 High-Side Voltage/Current/Power Monitor I2C Driver
// (0x40 = V+, 0x41 = V-, 0x44 = V_PWR).

#pragma once

#include <zephyr/device.h>

#include <cstdint>

namespace nearlybench::drivers {

struct Ina219Sample {
  bool valid = false;
  float bus_voltage_v = 0.0f;
  float current_ma = 0.0f;
  float power_mw = 0.0f;
};

class Ina219Monitor {
 public:
  bool Init(const struct device* i2c_dev, uint8_t i2c_addr, float shunt_ohms);
  bool Read(Ina219Sample* out) const;
  bool IsPresent() const { return present_; }

 private:
  const struct device* i2c_ = nullptr;
  uint8_t addr_ = 0x40;
  float shunt_ohms_ = 0.1f;
  bool present_ = false;
};

}  // namespace nearlybench::drivers
