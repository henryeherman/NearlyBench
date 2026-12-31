// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Zephyr Virtual Bus Bridge Driver (I2C, SPI, ADC, DAC -> UART -> Rust plantsim).
// Frame format matches `host/rust/crates/nearlybench-plantsim/src/protocol.rs`:
//   [0x4E, 0x42, op, seq, len_lo, len_hi, payload[len], crc8]

#include "hal/virt_bus.h"

#include <zephyr/device.h>
#include <zephyr/drivers/adc.h>
#include <zephyr/drivers/dac.h>
#include <zephyr/drivers/i2c.h>
#include <zephyr/drivers/spi.h>
#include <zephyr/drivers/uart.h>
#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>

#include <cstdint>
#include <cstring>

LOG_MODULE_REGISTER(nb_virt_bus, LOG_LEVEL_INF);

namespace {

constexpr uint8_t kSync0 = 0x4E;
constexpr uint8_t kSync1 = 0x42;

constexpr uint8_t kOpI2cWriteRead = 0x01;
constexpr uint8_t kOpSpiTransceive = 0x02;
constexpr uint8_t kOpAdcRead = 0x03;
constexpr uint8_t kOpDacWrite = 0x04;
constexpr uint8_t kOpPing = 0x7F;

K_MUTEX_DEFINE(g_vb_lock);
const struct device* g_vb_uart = nullptr;
uint8_t g_vb_seq = 0;

uint8_t Crc8Ccitt(const uint8_t* data, size_t len) {
  uint8_t crc = 0x00;
  for (size_t i = 0; i < len; ++i) {
    crc ^= data[i];
    for (int b = 0; b < 8; ++b) {
      if (crc & 0x80u) {
        crc = static_cast<uint8_t>((crc << 1) ^ 0x07u);
      } else {
        crc = static_cast<uint8_t>(crc << 1);
      }
    }
  }
  return crc;
}

bool ReadByteTimeout(uint8_t* out, int64_t deadline_ms) {
  unsigned char ch = 0;
  while (k_uptime_get() < deadline_ms) {
    if (uart_poll_in(g_vb_uart, &ch) == 0) {
      *out = static_cast<uint8_t>(ch);
      return true;
    }
    k_usleep(200);
  }
  return false;
}

bool TransactLocked(uint8_t op, const uint8_t* req_payload, uint16_t req_len,
                    uint8_t* resp_payload, uint16_t resp_cap,
                    uint16_t* resp_len_out) {
  if (!g_vb_uart || !device_is_ready(g_vb_uart)) return false;

  const uint8_t seq = ++g_vb_seq;
  uint8_t hdr[6] = {
      kSync0,
      kSync1,
      op,
      seq,
      static_cast<uint8_t>(req_len & 0xFFu),
      static_cast<uint8_t>((req_len >> 8) & 0xFFu),
  };

  // Compute CRC over [op, seq, len_lo, len_hi, payload...]
  uint8_t crc = Crc8Ccitt(&hdr[2], 4);
  for (uint16_t i = 0; i < req_len; ++i) {
    uint8_t b = req_payload[i];
    crc ^= b;
    for (int bit = 0; bit < 8; ++bit) {
      crc = (crc & 0x80u) ? static_cast<uint8_t>((crc << 1) ^ 0x07u)
                          : static_cast<uint8_t>(crc << 1);
    }
  }

  for (size_t i = 0; i < sizeof(hdr); ++i) uart_poll_out(g_vb_uart, hdr[i]);
  for (uint16_t i = 0; i < req_len; ++i) uart_poll_out(g_vb_uart, req_payload[i]);
  uart_poll_out(g_vb_uart, crc);

  const int64_t deadline = k_uptime_get() + 800;
  // Resynchronize on [0x4E, 0x42]
  uint8_t b = 0;
  bool got_sync0 = false;
  while (true) {
    if (!ReadByteTimeout(&b, deadline)) return false;
    if (!got_sync0) {
      if (b == kSync0) got_sync0 = true;
    } else {
      if (b == kSync1) break;
      got_sync0 = (b == kSync0);
    }
  }

  uint8_t r_hdr[4] = {};
  for (int i = 0; i < 4; ++i) {
    if (!ReadByteTimeout(&r_hdr[i], deadline)) return false;
  }
  const uint8_t r_op = r_hdr[0];
  const uint8_t r_seq = r_hdr[1];
  const uint16_t r_len =
      static_cast<uint16_t>(r_hdr[2]) | (static_cast<uint16_t>(r_hdr[3]) << 8);
  if (r_len > resp_cap) return false;

  for (uint16_t i = 0; i < r_len; ++i) {
    if (!ReadByteTimeout(&resp_payload[i], deadline)) return false;
  }
  uint8_t r_crc = 0;
  if (!ReadByteTimeout(&r_crc, deadline)) return false;

  uint8_t calc = Crc8Ccitt(r_hdr, 4);
  for (uint16_t i = 0; i < r_len; ++i) {
    calc ^= resp_payload[i];
    for (int bit = 0; bit < 8; ++bit) {
      calc = (calc & 0x80u) ? static_cast<uint8_t>((calc << 1) ^ 0x07u)
                            : static_cast<uint8_t>(calc << 1);
    }
  }
  if (calc != r_crc || r_op != op || r_seq != seq) return false;
  *resp_len_out = r_len;
  return true;
}

// ---- Zephyr Virtual I2C Driver ----

int VirtI2cConfigure(const struct device* /*dev*/, uint32_t /*cfg*/) { return 0; }

int VirtI2cTransfer(const struct device* /*dev*/, struct i2c_msg* msgs,
                    uint8_t num_msgs, uint16_t addr) {
  if (!msgs || num_msgs == 0 || num_msgs > 2) return -EINVAL;

  const uint8_t* wbuf = nullptr;
  uint8_t wlen = 0;
  uint8_t* rbuf = nullptr;
  uint8_t rlen = 0;

  if (num_msgs == 1) {
    if ((msgs[0].flags & I2C_MSG_READ) == 0) {
      wbuf = msgs[0].buf;
      wlen = static_cast<uint8_t>(msgs[0].len);
    } else {
      rbuf = msgs[0].buf;
      rlen = static_cast<uint8_t>(msgs[0].len);
    }
  } else {
    if ((msgs[0].flags & I2C_MSG_READ) != 0 || (msgs[1].flags & I2C_MSG_READ) == 0) {
      return -EINVAL;
    }
    wbuf = msgs[0].buf;
    wlen = static_cast<uint8_t>(msgs[0].len);
    rbuf = msgs[1].buf;
    rlen = static_cast<uint8_t>(msgs[1].len);
  }

  if (wlen > 64 || rlen > 64) return -EINVAL;
  uint8_t req[3 + 64] = {};
  req[0] = static_cast<uint8_t>(addr & 0x7Fu);
  req[1] = wlen;
  req[2] = rlen;
  if (wlen > 0 && wbuf) std::memcpy(&req[3], wbuf, wlen);

  uint8_t resp[2 + 64] = {};
  uint16_t resp_len = 0;
  k_mutex_lock(&g_vb_lock, K_FOREVER);
  bool ok = TransactLocked(kOpI2cWriteRead, req, static_cast<uint16_t>(3 + wlen),
                           resp, sizeof(resp), &resp_len);
  k_mutex_unlock(&g_vb_lock);

  if (!ok || resp_len < 2) return -EIO;
  if (resp[0] != 0) return -static_cast<int>(resp[0]);
  if (rlen > 0 && rbuf) {
    uint8_t avail = resp[1];
    if (avail < rlen || resp_len < static_cast<uint16_t>(2 + rlen)) return -EIO;
    std::memcpy(rbuf, &resp[2], rlen);
  }
  return 0;
}

static DEVICE_API(i2c, g_virt_i2c_api) = {
    .configure = VirtI2cConfigure,
    .transfer = VirtI2cTransfer,
};

DEVICE_DEFINE(nb_virt_i2c, "NB_VIRT_I2C", nullptr, nullptr, nullptr, nullptr,
              POST_KERNEL, 50, &g_virt_i2c_api);

// ---- Zephyr Virtual SPI Driver ----

int VirtSpiTransceive(const struct device* /*dev*/,
                      const struct spi_config* /*config*/,
                      const struct spi_buf_set* tx_bufs,
                      const struct spi_buf_set* rx_bufs) {
  if (!tx_bufs || tx_bufs->count < 1) return -EINVAL;
  size_t len = tx_bufs->buffers[0].len;
  if (len == 0 || len > 64) return -EINVAL;

  uint8_t req[2 + 64] = {};
  req[0] = 0;  // CS0
  req[1] = static_cast<uint8_t>(len);
  std::memcpy(&req[2], tx_bufs->buffers[0].buf, len);

  uint8_t resp[2 + 64] = {};
  uint16_t resp_len = 0;
  k_mutex_lock(&g_vb_lock, K_FOREVER);
  bool ok = TransactLocked(kOpSpiTransceive, req, static_cast<uint16_t>(2 + len),
                           resp, sizeof(resp), &resp_len);
  k_mutex_unlock(&g_vb_lock);

  if (!ok || resp_len < 2 || resp[0] != 0) return -EIO;
  if (rx_bufs && rx_bufs->count > 0 && rx_bufs->buffers[0].buf) {
    size_t copy_n = (resp[1] < rx_bufs->buffers[0].len)
                        ? resp[1]
                        : rx_bufs->buffers[0].len;
    std::memcpy(rx_bufs->buffers[0].buf, &resp[2], copy_n);
  }
  return 0;
}

int VirtSpiRelease(const struct device* /*dev*/, const struct spi_config* /*cfg*/) {
  return 0;
}

static DEVICE_API(spi, g_virt_spi_api) = {
    .transceive = VirtSpiTransceive,
    .release = VirtSpiRelease,
};

DEVICE_DEFINE(nb_virt_spi, "NB_VIRT_SPI", nullptr, nullptr, nullptr, nullptr,
              POST_KERNEL, 50, &g_virt_spi_api);

// ---- Zephyr Virtual ADC Driver ----

int VirtAdcChannelSetup(const struct device* /*dev*/,
                        const struct adc_channel_cfg* /*cfg*/) {
  return 0;
}

int VirtAdcRead(const struct device* /*dev*/, const struct adc_sequence* seq) {
  if (!seq || !seq->buffer || seq->buffer_size < sizeof(int16_t)) return -EINVAL;
  uint8_t ch = 0;
  uint8_t resp[4] = {};
  uint16_t resp_len = 0;
  k_mutex_lock(&g_vb_lock, K_FOREVER);
  bool ok = TransactLocked(kOpAdcRead, &ch, 1, resp, sizeof(resp), &resp_len);
  k_mutex_unlock(&g_vb_lock);
  if (!ok || resp_len < 3 || resp[0] != 0) return -EIO;
  uint16_t raw =
      static_cast<uint16_t>(resp[1]) | (static_cast<uint16_t>(resp[2]) << 8);
  *static_cast<int16_t*>(seq->buffer) = static_cast<int16_t>(raw);
  return 0;
}

static DEVICE_API(adc, g_virt_adc_api) = {
    .channel_setup = VirtAdcChannelSetup,
    .read = VirtAdcRead,
};

DEVICE_DEFINE(nb_virt_adc, "NB_VIRT_ADC", nullptr, nullptr, nullptr, nullptr,
              POST_KERNEL, 50, &g_virt_adc_api);

// ---- Zephyr Virtual DAC Driver (AWG1 / AWG2) ----

struct VirtDacCfg {
  uint8_t channel;
};

int VirtDacChannelSetup(const struct device* /*dev*/,
                        const struct dac_channel_cfg* /*cfg*/) {
  return 0;
}

int VirtDacWriteValue(const struct device* dev, uint8_t /*channel*/,
                      uint32_t value) {
  const auto* cfg = static_cast<const VirtDacCfg*>(dev->config);
  uint8_t req[3] = {
      cfg->channel,
      static_cast<uint8_t>(value & 0xFFu),
      static_cast<uint8_t>((value >> 8) & 0xFFu),
  };
  uint8_t resp[2] = {};
  uint16_t resp_len = 0;
  k_mutex_lock(&g_vb_lock, K_FOREVER);
  bool ok = TransactLocked(kOpDacWrite, req, sizeof(req), resp, sizeof(resp),
                           &resp_len);
  k_mutex_unlock(&g_vb_lock);
  return (ok && resp_len >= 1 && resp[0] == 0) ? 0 : -EIO;
}

static DEVICE_API(dac, g_virt_dac_api) = {
    .channel_setup = VirtDacChannelSetup,
    .write_value = VirtDacWriteValue,
};

const VirtDacCfg g_virt_dac0_cfg = {.channel = 0};
const VirtDacCfg g_virt_dac1_cfg = {.channel = 1};

DEVICE_DEFINE(nb_virt_dac0, "NB_VIRT_DAC0", nullptr, nullptr, nullptr,
              &g_virt_dac0_cfg, POST_KERNEL, 50, &g_virt_dac_api);
DEVICE_DEFINE(nb_virt_dac1, "NB_VIRT_DAC1", nullptr, nullptr, nullptr,
              &g_virt_dac1_cfg, POST_KERNEL, 50, &g_virt_dac_api);

}  // namespace

namespace nearlybench::virt_bus {

bool Init() {
#if DT_NODE_HAS_STATUS(DT_ALIAS(nb_virtbus_uart), okay)
  g_vb_uart = DEVICE_DT_GET(DT_ALIAS(nb_virtbus_uart));
  if (!device_is_ready(g_vb_uart)) {
    LOG_ERR("Virtual bus UART not ready!");
    return false;
  }
  // Wait briefly for host Rust VirtualHardwarePlant bridge to attach & respond to Ping
  for (int attempt = 0; attempt < 25; ++attempt) {
    uint8_t resp[4] = {};
    uint16_t rlen = 0;
    k_mutex_lock(&g_vb_lock, K_FOREVER);
    bool ok = TransactLocked(kOpPing, nullptr, 0, resp, sizeof(resp), &rlen);
    k_mutex_unlock(&g_vb_lock);
    if (ok && rlen >= 1 && resp[0] == 0) {
      LOG_INF("Zephyr Virtual Bus Bridge connected to Rust VirtualHardwarePlant!");
      return true;
    }
    k_msleep(100);
  }
  LOG_WRN("Virtual bus Ping timed out; continuing with degraded bus");
  return true;
#else
  return false;
#endif
}

const struct device* GetI2cDevice() { return DEVICE_GET(nb_virt_i2c); }
const struct device* GetSpiDevice() { return DEVICE_GET(nb_virt_spi); }
const struct device* GetAdcDevice() { return DEVICE_GET(nb_virt_adc); }
const struct device* GetDacDevice(int ch) {
  return (ch == 0) ? DEVICE_GET(nb_virt_dac0) : DEVICE_GET(nb_virt_dac1);
}

}  // namespace nearlybench::virt_bus
