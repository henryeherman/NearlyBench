// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

#include "hal/drivers/mcp4251_psu.h"

#include <zephyr/drivers/spi.h>
#include <zephyr/logging/log.h>

#include <algorithm>

LOG_MODULE_REGISTER(nb_mcp4251, LOG_LEVEL_INF);

namespace nearlybench::drivers {

bool Mcp4251Digipot::Init(const struct device* spi_dev) {
  spi_ = spi_dev;
  ready_ = (spi_ != nullptr && device_is_ready(spi_));
  if (!ready_) {
    LOG_WRN("MCP4251 SPI bus not ready");
    return false;
  }
  // Safe startup: zero both wipers
  (void)SetWiper(0, 0);
  (void)SetWiper(1, 0);
  LOG_INF("MCP4251 SPI digipot initialized");
  return true;
}

bool Mcp4251Digipot::SetWiper(uint8_t channel, uint16_t step) const {
  if (!ready_ || !spi_ || channel > 1) return false;

  uint16_t clamped = std::min<uint16_t>(step, 256u);
  // MCP4251 16-bit write frame: [AAAA CC 0 D8] [D7..D0], addr 0x00=Wiper0, 0x01=Wiper1
  uint8_t tx[2] = {
      static_cast<uint8_t>((channel << 4) | ((clamped >> 8) & 0x01u)),
      static_cast<uint8_t>(clamped & 0xFFu),
  };

  struct spi_config cfg{};
  cfg.frequency = 2000000;  // 2 MHz
  cfg.operation = SPI_OP_MODE_MASTER | SPI_WORD_SET(8) | SPI_TRANSFER_MSB;
  cfg.slave = 0;

  struct spi_buf buf = {.buf = tx, .len = sizeof(tx)};
  struct spi_buf_set tx_set = {.buffers = &buf, .count = 1};
  return spi_write(spi_, &cfg, &tx_set) == 0;
}

}  // namespace nearlybench::drivers
