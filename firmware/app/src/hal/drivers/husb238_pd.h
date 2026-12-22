// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Hiseeu HUSB238 USB-C PD Sink I2C Driver (Address 0x08 across ISO1640).

#pragma once

#include <zephyr/device.h>

#include <cstdint>

namespace nearlybench::drivers {

struct Husb238Status {
  bool present = false;
  bool attached = false;
  uint32_t negotiated_mv = 5000;
  uint32_t max_current_ma = 1500;
  uint32_t negotiated_mw = 7500;
  uint32_t isolated_brick_budget_mw = 26000;  // 30W isolated DC-DC @ ~87% eff
};

class Husb238Pd {
 public:
  static constexpr uint8_t kI2cAddr = 0x08;

  // Initializes the driver on `i2c_dev` and attempts to negotiate the highest
  // supported PD contract up to `max_mv` (typically 20000 mV or 15000 mV).
  bool Init(const struct device* i2c_dev, uint32_t max_mv = 20000);

  // Queries live PD contract status from PD_STATUS0 / PD_STATUS1 registers.
  bool ReadStatus(Husb238Status* out) const;

  // Requests a specific PDO voltage (5000, 9000, 12000, 15000, 18000, 20000 mV).
  bool RequestVoltageMv(uint32_t target_mv) const;

 private:
  const struct device* i2c_ = nullptr;
  bool present_ = false;
};

}  // namespace nearlybench::drivers
