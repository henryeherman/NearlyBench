// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Microchip MCP4251 Dual 8-Bit SPI Digital Potentiometer Driver (LPSPI1)
// steering the OPA2544 bipolar ±10V and V_PWR buck voltage setpoints.

#pragma once

#include <zephyr/device.h>

#include <cstdint>

namespace nearlybench::drivers {

class Mcp4251Digipot {
 public:
  bool Init(const struct device* spi_dev);

  // Writes wiper `channel` (0 or 1) to `step` (0..256).
  bool SetWiper(uint8_t channel, uint16_t step) const;

 private:
  const struct device* spi_ = nullptr;
  bool ready_ = false;
};

}  // namespace nearlybench::drivers
